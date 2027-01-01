//! Les PNG d'exemple, et le temps qu'ils prennent. Aucune fenêtre : tout passe par `kyf_render`.

use kyf_app::samples::{self, Template};
use kyf_app::session::{Insets, Session};
use kyf_model::{
    Aggregate, CableShape, Cabling, Device, Document, End, Link, Medium, ModelError, ObjectId, Position,
};
use kyf_scene::theme::Theme;
use kyf_scene::{Point, View};
use std::error::Error;
use std::hint::black_box;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const SIZE: (u32, u32) = (1920, 1200);
const REPEATS: usize = 9;

/// La racine du dépôt.
pub fn root() -> PathBuf {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    here.parent().unwrap_or(here).to_path_buf()
}

/// Écrit chaque exemple en clair et en foncé, vu en entier, puis des câbles vus de près. `folder` : un sous-dossier
/// de `artifacts`.
pub fn run(folder: Option<String>) -> Result<(), Box<dyn Error>> {
    let folder = root().join("artifacts").join(folder.unwrap_or_default());
    std::fs::create_dir_all(&folder)?;
    if cfg!(debug_assertions) {
        println!("Temps sans valeur : ajouter --release (cargo run --release -p xtask -- images).");
    }
    let mut examples: Vec<(String, Document)> = vec![("siege".to_owned(), samples::siege()?)];
    for (template, name) in Template::ALL.into_iter().zip([
        "petit-bureau",
        "etage-type",
        "site-distant",
        "lab-tp",
        "datacenter",
    ]) {
        examples.push((name.to_owned(), samples::template(template)?));
    }
    for count in [50, 500, 2_000] {
        let document = samples::generated(count)?;
        let combed = Cabling {
            combed: true,
            ..document.cabling()
        };
        examples.push((count.to_string(), document.clone()));
        examples.push((format!("{count}-peigne"), document.with_cabling(combed)));
    }
    for (name, document) in examples {
        let (devices, links) = (document.devices().len(), document.links().len());
        let (_, scene_time) = median(|| Ok(black_box(kyf_layout::build_scene(&document))))?;
        let mut session = Session::new(document);
        session.resize(f64::from(SIZE.0), f64::from(SIZE.1));
        session.fit(Insets {
            left: 24.0,
            right: 24.0,
            top: 24.0,
            bottom: 24.0,
        });
        for (suffix, theme) in [("clair", Theme::Light), ("fonce", Theme::Dark)] {
            let (png, png_time) =
                median(|| Ok(kyf_render::to_png(session.scene(), &session.view(), SIZE, theme)?))?;
            let path = folder.join(format!("{name}-{suffix}.png"));
            std::fs::write(&path, png)?;
            println!(
                "{} : {devices} équipements, {links} câbles, zoom {:.0} %, scène {:.3} ms, PNG {:.0} ms",
                path.display(),
                session.view().zoom * 100.0,
                scene_time.as_secs_f64() * 1e3,
                png_time.as_secs_f64() * 1e3
            );
        }
    }
    for (name, zoom, center) in [
        ("pont", 4.0, Point::new(0.0, 0.0)),
        ("coin", 4.0, Point::new(385.0, 25.0)),
        ("agregat", 4.0, Point::new(700.0, 0.0)),
        ("eventail", 4.0, Point::new(1200.0, -100.0)),
        ("ensemble", 0.9, Point::new(620.0, 0.0)),
    ] {
        let size = if zoom > 1.0 { (900, 700) } else { SIZE };
        let half = |pixels: u32| f64::from(pixels) / 2.0 / zoom;
        let view = View {
            zoom,
            origin: Point::new(center.x - half(size.0), center.y - half(size.1)),
        };
        let scene = kyf_layout::build_scene(&details()?);
        for (suffix, theme) in [("clair", Theme::Light), ("fonce", Theme::Dark)] {
            let path = folder.join(format!("detail-{name}-{suffix}.png"));
            std::fs::write(&path, kyf_render::to_png(&scene, &view, size, theme)?)?;
            println!("{}", path.display());
        }
    }
    let scene = kyf_layout::build_scene(&patterns()?);
    for (percent, zoom) in [(30, 0.3), (50, 0.5), (100, 1.0), (250, 2.5)] {
        let view = View {
            zoom,
            origin: Point::new(60.0, -40.0),
        };
        for (suffix, theme) in [("clair", Theme::Light), ("fonce", Theme::Dark)] {
            let path = folder.join(format!("tirets-{percent}-{suffix}.png"));
            std::fs::write(&path, kyf_render::to_png(&scene, &view, (900, 750), theme)?)?;
            println!("{}", path.display());
        }
    }
    crossings(&folder)
}

/// De près, là où des câbles en tirets se croisent, se superposent et tournent : sous DIST-20.
fn crossings(folder: &Path) -> Result<(), Box<dyn Error>> {
    let document = samples::generated(2_000)?;
    let device = document.devices().iter().find(|device| device.name == "DIST-20");
    let place = device.ok_or("DIST-20 a disparu")?.position;
    let scene = kyf_layout::build_scene(&document);
    for (percent, zoom) in [(30, 0.3), (50, 0.5), (100, 1.0), (400, 4.0)] {
        let view = View {
            zoom,
            origin: Point::new(
                place.x - f64::from(SIZE.0) / 2.0 / zoom,
                place.y + 192.0 - f64::from(SIZE.1) / 2.0 / zoom,
            ),
        };
        for (suffix, theme) in [("clair", Theme::Light), ("fonce", Theme::Dark)] {
            let path = folder.join(format!("croisements-{percent}-{suffix}.png"));
            std::fs::write(&path, kyf_render::to_png(&scene, &view, SIZE, theme)?)?;
            println!("{}", path.display());
        }
    }
    Ok(())
}

/// Chaque support en tirets : il enjambe trois câbles, dont deux proches, puis tourne.
fn patterns() -> Result<Document, ModelError> {
    let place = |x: f64, y: f64| Position { x, y };
    let device = |id: String, at: Position| Device::new(ObjectId::new(id), "pc", "", at);
    let mut devices = Vec::new();
    let mut links = Vec::new();
    for (rank, x) in [150.0, 170.0, 260.0].into_iter().enumerate() {
        devices.push(device(format!("h{rank}"), place(x, -80.0)));
        devices.push(device(format!("b{rank}"), place(x, 330.0)));
        let [a, b] = ["h", "b"].map(|side| ObjectId::new(format!("{side}{rank}")));
        links.push(Link::new(ObjectId::new(format!("v{rank}")), a, b, Medium::Copper));
    }
    let media = [
        Medium::MultiModeFiber,
        Medium::FibreChannel,
        Medium::Radio,
        Medium::Virtual,
        Medium::Wan,
        Medium::HighAvailability,
        Medium::Console,
    ];
    for (rank, medium) in media.into_iter().enumerate() {
        let (y, x) = (rank as f64 * 30.0, 400.0 - rank as f64 * 12.0);
        devices.push(device(format!("g{rank}"), place(0.0, y)));
        devices.push(device(format!("d{rank}"), place(x, 330.0)));
        let [a, b] = ["g", "d"].map(|side| ObjectId::new(format!("{side}{rank}")));
        let mut link = Link::new(ObjectId::new(format!("l{rank}")), a, b, medium);
        link.waypoints = vec![place(x, y)];
        links.push(link);
    }
    Ok(Document::new("Tirets", devices, links)?.with_cabling(Cabling {
        shape: CableShape::Angled,
        combed: false,
    }))
}

/// Un croisement, un coin, un agrégat de six ports et un éventail de six câbles, côte à côte.
fn details() -> Result<Document, ModelError> {
    let device =
        |id: &str, kind: &str, x: f64, y: f64| Device::new(ObjectId::new(id), kind, id, Position { x, y });
    let devices = vec![
        device("gauche", "switch", -200.0, 0.0),
        device("droite", "switch", 200.0, 0.0),
        device("haut", "serveur", 0.0, -200.0),
        device("bas", "serveur", 0.0, 200.0),
        device("coin", "pare-feu", 320.0, -200.0),
        device("bureau", "pc", 450.0, 250.0),
        device("cœur 1", "switch-coeur", 700.0, -200.0),
        device("cœur 2", "switch-coeur", 700.0, 200.0),
        device("accès 1", "switch", 1200.0, -200.0),
        device("accès 2", "switch", 1200.0, 200.0),
    ];
    let mut links = Vec::new();
    let mut link = |a: End, b: End, medium| {
        let id = ObjectId::new(format!("l{}", links.len()));
        links.push(Link::new(id, a, b, medium));
    };
    let plain = |id: &str| End::from(ObjectId::new(id));
    link(plain("gauche"), plain("droite"), Medium::MultiModeFiber);
    link(plain("haut"), plain("bas"), Medium::Copper);
    link(plain("coin"), plain("bureau"), Medium::SingleModeFiber);
    let port = |id: &str| End {
        device: ObjectId::new(id),
        interface: Some(ObjectId::new("p0")),
    };
    link(port("cœur 1"), port("cœur 2"), Medium::Dac);
    for medium in [
        Medium::Copper,
        Medium::FibreChannel,
        Medium::Virtual,
        Medium::Wan,
        Medium::HighAvailability,
        Medium::Radio,
    ] {
        link(plain("accès 1"), plain("accès 2"), medium);
    }
    let aggregates = ["cœur 1", "cœur 2"].map(|id| {
        Aggregate::new(
            ObjectId::new(format!("agrégat {id}")),
            ObjectId::new(id),
            "Po1",
            (0..6).map(|rank| ObjectId::new(format!("p{rank}"))).collect(),
        )
    });
    let document = Document::new("Détails", devices, links)?.with_aggregates(aggregates.into())?;
    Ok(document.with_cabling(Cabling {
        shape: CableShape::Angled,
        combed: false,
    }))
}

/// Le dernier résultat, et la durée médiane de [`REPEATS`] passages.
fn median<T>(mut work: impl FnMut() -> Result<T, Box<dyn Error>>) -> Result<(T, Duration), Box<dyn Error>> {
    let mut durations = Vec::with_capacity(REPEATS);
    loop {
        let start = Instant::now();
        let result = work()?;
        durations.push(start.elapsed());
        if durations.len() == REPEATS {
            durations.sort_unstable();
            return Ok((result, durations[REPEATS / 2]));
        }
    }
}
