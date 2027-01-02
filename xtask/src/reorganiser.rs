//! Des réseaux inventés avant et après « Ranger par rôle » et « Redresser », et le temps du calcul. Aucune fenêtre.

use kyf_app::samples::{self, Template};
use kyf_app::session::{Insets, Session};
use kyf_app::tidy::{Order, Tidy};
use kyf_layout::tiers::{self, Held};
use kyf_layout::{Hints, Texts};
use kyf_model::{CableShape, Cabling, Device, Document, Link, Medium, ObjectId, Position};
use kyf_scene::theme::Theme;
use std::collections::HashMap;
use std::error::Error;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

const SIZE: (u32, u32) = (1600, 1000);

/// Un réseau qui se décrit en quelques lignes, posé n'importe comment.
struct Sketch {
    devices: Vec<Device>,
    links: Vec<Link>,
    dice: u64,
}

impl Sketch {
    fn new() -> Self {
        Self {
            devices: Vec::new(),
            links: Vec::new(),
            dice: 0x9e37_79b9_7f4a_7c15,
        }
    }

    fn roll(&mut self, count: u64) -> f64 {
        self.dice ^= self.dice << 13;
        self.dice ^= self.dice >> 7;
        self.dice ^= self.dice << 17;
        (self.dice % count) as f64
    }

    fn add(&mut self, kind: &str, name: &str) -> ObjectId {
        let id = ObjectId::new(format!("d{}", self.devices.len()));
        let width = 1_400;
        let place = Position {
            x: self.roll(width),
            y: self.roll(width * 2 / 3),
        };
        self.devices.push(Device::new(id.clone(), kind, name, place));
        id
    }

    fn link(&mut self, a: &ObjectId, b: &ObjectId, medium: Medium) {
        let id = ObjectId::new(format!("l{}", self.links.len()));
        self.links.push(Link::new(id, a.clone(), b.clone(), medium));
    }

    fn hosts(&mut self, kind: &str, prefix: &str, count: usize, above: &[&ObjectId]) -> Vec<ObjectId> {
        (1..=count)
            .map(|rank| {
                let host = self.add(kind, &format!("{prefix}-{rank:02}"));
                for one in above {
                    self.link(one, &host, Medium::Copper);
                }
                host
            })
            .collect()
    }

    fn build(self, title: &str, shape: CableShape) -> Result<Document, Box<dyn Error>> {
        let document = Document::new(title, self.devices, self.links)?;
        Ok(document.with_cabling(Cabling { shape, combed: false }))
    }
}

fn star() -> Sketch {
    let mut net = Sketch::new();
    let internet = net.add("internet", "Internet");
    let wall = net.add("pare-feu", "FW-01");
    let switch = net.add("switch", "SW-01");
    net.link(&internet, &wall, Medium::Wan);
    net.link(&wall, &switch, Medium::Copper);
    net.hosts("pc", "PC", 7, &[&switch]);
    net.hosts("imprimante", "IMP", 2, &[&switch]);
    net.hosts("nas", "NAS", 1, &[&switch]);
    net.hosts("point-acces", "WIFI", 2, &[&switch]);
    net
}

fn double_core() -> Sketch {
    let mut net = Sketch::new();
    let internet = net.add("internet", "Internet");
    let walls = net.hosts("pare-feu", "FW", 2, &[&internet]);
    net.link(&walls[0], &walls[1], Medium::HighAvailability);
    let cores = net.hosts("switch-coeur", "COEUR", 2, &[&walls[0], &walls[1]]);
    net.link(&cores[0], &cores[1], Medium::Dac);
    for floor in 1..=5 {
        let switch = net.add("switch", &format!("SW-ETAGE-{floor}"));
        net.link(&cores[0], &switch, Medium::MultiModeFiber);
        net.link(&cores[1], &switch, Medium::MultiModeFiber);
        net.hosts("pc", &format!("PC-{floor}"), 4, &[&switch]);
        net.hosts("telephone-ip", &format!("TEL-{floor}"), 2, &[&switch]);
    }
    net.hosts("serveur", "SRV", 4, &[&cores[0], &cores[1]]);
    net
}

fn ring() -> Sketch {
    let mut net = Sketch::new();
    let router = net.add("routeur", "RTR-01");
    let core = net.add("switch-coeur", "COEUR-01");
    net.link(&router, &core, Medium::Copper);
    let mut last = core.clone();
    for rank in 1..=6 {
        let switch = net.add("switch", &format!("SW-{rank}"));
        net.link(&last, &switch, Medium::SingleModeFiber);
        net.hosts("pc", &format!("PC-{rank}"), 3, &[&switch]);
        last = switch;
    }
    net.link(&last, &core, Medium::SingleModeFiber);
    net
}

fn stack() -> Sketch {
    let mut net = Sketch::new();
    let wall = net.add("pare-feu", "FW-01");
    let core = net.add("switch-coeur", "COEUR-01");
    net.link(&wall, &core, Medium::Copper);
    let switches = net.hosts("switch", "PILE", 4, &[&core]);
    for pair in switches.windows(2) {
        net.link(&pair[0], &pair[1], Medium::Dac);
    }
    for (rank, switch) in switches.iter().enumerate() {
        net.hosts("pc", &format!("PC-{}", rank + 1), 6, &[switch]);
    }
    net
}

fn two_sites() -> Sketch {
    let mut net = Sketch::new();
    let internet = net.add("internet", "Internet");
    for (site, floors) in [("LYON", 3), ("NANTES", 2)] {
        let wall = net.add("pare-feu", &format!("FW-{site}"));
        net.link(&internet, &wall, Medium::Wan);
        let core = net.add("switch-coeur", &format!("COEUR-{site}"));
        net.link(&wall, &core, Medium::Copper);
        net.hosts("serveur", &format!("SRV-{site}"), 2, &[&core]);
        for floor in 1..=floors {
            let switch = net.add("switch", &format!("SW-{site}-{floor}"));
            net.link(&core, &switch, Medium::MultiModeFiber);
            net.hosts("pc", &format!("PC-{site}-{floor}"), 4, &[&switch]);
            net.hosts("point-acces", &format!("AP-{site}-{floor}"), 1, &[&switch]);
        }
    }
    net
}

fn crowd(count: usize) -> Sketch {
    let mut net = Sketch::new();
    let wall = net.add("pare-feu", "FW-01");
    let switch = net.add("switch", "SW-01");
    net.link(&wall, &switch, Medium::Copper);
    net.hosts("pc", "POSTE", count, &[&switch]);
    net
}

/// Un étage bien plus large qu'un écran : 60 switchs, six postes chacun.
fn floors() -> Sketch {
    let mut net = Sketch::new();
    let core = net.add("switch-coeur", "COEUR-01");
    for floor in 1..=60 {
        let switch = net.add("switch", &format!("SW-{floor:02}"));
        net.link(&core, &switch, Medium::MultiModeFiber);
        net.hosts("pc", &format!("PC-{floor:02}"), 6, &[&switch]);
    }
    net
}

/// Un réseau d'un seul site, de la taille d'une école ou d'une mairie : deux cœurs, dix étages, des serveurs et leur stockage.
fn campus() -> Sketch {
    let mut net = Sketch::new();
    let internet = net.add("internet", "Internet");
    let walls = net.hosts("pare-feu", "FW-SIEGE", 2, &[&internet]);
    net.link(&walls[0], &walls[1], Medium::HighAvailability);
    let cores = net.hosts("switch-coeur", "COEUR-SIEGE", 2, &[&walls[0], &walls[1]]);
    net.link(&cores[0], &cores[1], Medium::Dac);
    let servers = net.hosts("serveur", "SRV-SIEGE", 8, &[&cores[0], &cores[1]]);
    net.hosts("nas", "SAUVEGARDE", 1, &[&servers[0], &servers[1]]);
    for floor in 1..=10 {
        let switch = net.add("switch", &format!("SW-ETAGE-{floor:02}"));
        for core in &cores {
            net.link(core, &switch, Medium::MultiModeFiber);
        }
        net.hosts("pc", &format!("PC-{floor:02}"), 12, &[&switch]);
        net.hosts("point-acces", &format!("AP-{floor:02}"), 2, &[&switch]);
        net.hosts("telephone-ip", &format!("TEL-{floor:02}"), 4, &[&switch]);
    }
    net
}

/// Des équipements que rien ne relie, ou presque.
fn loose() -> Sketch {
    let mut net = Sketch::new();
    net.hosts("serveur", "SRV-RESERVE", 3, &[]);
    net.hosts("switch", "SW-STOCK", 2, &[]);
    let switch = net.add("switch", "SW-ATELIER");
    net.hosts("pc", "PC-ATELIER", 2, &[&switch]);
    net
}

/// Une copie aux places changées.
fn placed(document: &Document, places: Vec<(ObjectId, Position)>) -> Result<Document, Box<dyn Error>> {
    let places: HashMap<ObjectId, Position> = places.into_iter().collect();
    let devices = document.devices().iter().map(|device| Device {
        position: places.get(&device.id).copied().unwrap_or(device.position),
        ..device.clone()
    });
    let plain = |link: &Link| Link {
        waypoints: Vec::new(),
        landing: None,
        bend: None,
        ..link.clone()
    };
    let links = document.links().iter().map(plain).collect();
    Ok(Document::new(document.title(), devices.collect(), links)?.with_cabling(document.cabling()))
}

/// Écrit les images dans ce dossier : un chemin entier, ou un sous-dossier de `artifacts`.
pub fn run(folder: Option<String>) -> Result<(), Box<dyn Error>> {
    let folder = crate::images::root()
        .join("artifacts")
        .join(folder.unwrap_or_default());
    std::fs::create_dir_all(&folder)?;
    let angled = CableShape::Angled;
    let mut all = vec![
        ("etoile", star().build("Étoile", angled)?),
        ("etoile-droite", star().build("Étoile", CableShape::Straight)?),
        ("double-coeur", double_core().build("Double cœur", angled)?),
        (
            "double-coeur-droit",
            double_core().build("Double cœur", CableShape::Straight)?,
        ),
        ("anneau", ring().build("Anneau", angled)?),
        ("pile", stack().build("Pile", angled)?),
        ("deux-sites", two_sites().build("Deux sites", angled)?),
        ("foule", crowd(200).build("200 postes", angled)?),
        ("campus", campus().build("Campus", angled)?),
        ("etages", floors().build("60 switchs", angled)?),
        ("anneau-droit", ring().build("Anneau", CableShape::Straight)?),
        ("pile-droite", stack().build("Pile", CableShape::Straight)?),
        (
            "deux-sites-droits",
            two_sites().build("Deux sites", CableShape::Straight)?,
        ),
        (
            "foule-droite",
            crowd(200).build("200 postes", CableShape::Straight)?,
        ),
        ("campus-droit", campus().build("Campus", CableShape::Straight)?),
        ("isoles", loose().build("Isolés", angled)?),
        ("siege", samples::siege()?),
        ("datacenter", samples::template(Template::DataCenter)?),
        ("site-distant", samples::template(Template::RemoteSite)?),
    ];
    for (name, count) in [("500", 500), ("2000", 2_000)] {
        all.push((name, samples::generated(count)?));
    }
    for (name, document) in all {
        if std::env::var("KYFTOPO_SCENE").is_ok_and(|only| !only.split(',').any(|own| own == name)) {
            continue;
        }
        let stop = AtomicBool::new(false);
        let texts = Texts::of(&document);
        let start = Instant::now();
        let ranged = tiers::by_role(&document, &texts, &[], &Held::default(), &stop);
        let ranged = ranged.unwrap_or_default().devices;
        let (time, count) = (start.elapsed(), ranged.len());
        let start = Instant::now();
        let order = Order::new(&Session::new(document.clone()), Tidy::Straighten)?;
        let straight = order.compute(&stop)?.ok_or("arrêté")?;
        let straightened = start.elapsed();
        // Tout ce que l'aperçu demande : les places, puis le plan et ses câbles.
        let order = Order::new(&Session::new(document.clone()), Tidy::ByRole)?;
        let start = Instant::now();
        let preview = order.compute(&stop)?.ok_or("arrêté")?;
        println!(
            "{name} : {} équipements ; rangés {count} en {:.1} ms ; aperçu prêt en {:.1} ms, ou en {:.1} ms pour en redresser {}",
            document.devices().len(),
            time.as_secs_f64() * 1e3,
            start.elapsed().as_secs_f64() * 1e3,
            straightened.as_secs_f64() * 1e3,
            straight.moves().len(),
        );
        println!("    {}", preview.said(false).1);
        let after = placed(&document, ranged)?;
        let moved = document.devices().iter().map(|device| &device.id).collect();
        let routes = tiers::routes(&after, &texts, &moved, |_| None, &stop).unwrap_or_default();
        let memory = Hints::from_routes(&after, |id| routes.get(id).copied());
        println!("{}", said(&document, None));
        println!("{}", said(&after, Some(&memory)));
        let [_, straight] = straight.looks();
        let [before, ranged] = preview.looks();
        for (state, session) in [("avant", before), ("apres", ranged), ("redresse", straight)] {
            write(&folder.join(format!("{name}-{state}.png")), session)?;
        }
    }
    Ok(())
}

/// Ce qui gêne la lecture de ce plan à 100 %, et sa taille.
fn said(document: &Document, memory: Option<&Hints>) -> String {
    let layout = match memory {
        Some(memory) => kyf_layout::layout_after(document, memory),
        None => kyf_layout::layout(document),
    };
    let drawing = layout.clone().write(document, &Texts::of(document));
    let flaws = tiers::flaws(
        document,
        &layout,
        tiers::Written::new(&drawing.labels, &drawing.scene),
        1.0,
    );
    let extent = |own: fn(&Device) -> f64| {
        let places = || document.devices().iter().map(own);
        places().fold(f64::MIN, f64::max) - places().fold(f64::MAX, f64::min)
    };
    // Le plan vu en entier, dans une fenêtre ordinaire.
    let whole = drawing.scene.bounds().map_or(1.0, |all| {
        let (width, height) = (f64::from(SIZE.0) - 48.0, f64::from(SIZE.1) - 48.0);
        (width / all.width()).min(height / all.height()).min(1.0)
    });
    let far = tiers::flaws(
        document,
        &layout,
        tiers::Written::new(&drawing.labels, &drawing.scene),
        whole,
    );
    format!(
        "    câbles sur icônes {}, noms cachés {}, coupés {}, traversés {}, câbles confondus {} ; vu en entier à {:.0} % : \
         {} cachés, {} coupés ; {:.0} × {:.0}",
        flaws.covered,
        flaws.hidden,
        flaws.shortened,
        flaws.crossed,
        flaws.merged,
        whole * 100.0,
        far.hidden,
        far.shortened,
        extent(|device| device.position.x),
        extent(|device| device.position.y),
    )
}

fn write(path: &Path, mut session: Session) -> Result<(), Box<dyn Error>> {
    session.resize(f64::from(SIZE.0), f64::from(SIZE.1));
    session.fit(Insets {
        left: 24.0,
        right: 24.0,
        top: 24.0,
        bottom: 24.0,
    });
    let png = kyf_render::to_png(session.scene(), &session.view(), SIZE, Theme::Light)?;
    Ok(std::fs::write(path, png)?)
}
