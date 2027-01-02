//! Les relations sur le plan : ce qui se dessine, et de quelle taille.

use super::*;
use kyf_app::model::{Device, Document, Link, Medium, Page, Position, Relation, RelationKind, Status};
use kyf_app::session::relations::Relations;

pub(crate) fn id(text: &str) -> ObjectId {
    ObjectId::new(text)
}

fn device(kind: &str, name: &str, [x, y]: [f64; 2], rank: usize) -> Device {
    Device {
        address: Some(format!("10.0.20.{}/24", rank + 10)),
        ..Device::new(id(name), kind, name, Position { x, y })
    }
}

/// Un petit réseau de serveurs, avec ses câbles.
fn network() -> (Vec<Device>, Vec<Link>) {
    let places = [
        ("pare-feu", "FW-Siege", [480.0, 80.0]),
        ("switch", "SW-Serveurs", [480.0, 260.0]),
        ("serveur", "SRV-Web", [160.0, 460.0]),
        ("serveur", "SRV-Base", [480.0, 460.0]),
        ("serveur", "SRV-Annuaire", [800.0, 460.0]),
        ("nas", "NAS-Sauvegarde", [480.0, 680.0]),
    ];
    let devices = places.iter().enumerate();
    let devices = devices.map(|(rank, (kind, name, at))| device(kind, name, *at, rank));
    let links = places.iter().skip(2).take(3).map(|(_, name, _)| *name);
    let links = [("FW-Siege", "SW-Serveurs")]
        .into_iter()
        .chain(links.map(|name| ("SW-Serveurs", name)));
    let links = links
        .enumerate()
        .map(|(rank, (a, b))| Link::new(id(&format!("l{rank}")), id(a), id(b), Medium::Copper));
    (devices.collect(), links.collect())
}

pub(crate) fn with(all: &[(&str, &str, RelationKind, &str, Status)]) -> Document {
    let (devices, links) = network();
    let all = all
        .iter()
        .enumerate()
        .map(|(rank, (a, b, kind, name, status))| Relation {
            name: (*name).to_owned(),
            status: *status,
            ..Relation::new(id(&format!("r{rank}")), *kind, id(a), id(b))
        });
    let document = Document::new("Serveurs", devices, links).unwrap();
    document.with_relations(all.collect()).unwrap()
}

use RelationKind::{Authentication, DataFlow, Dependency, Management, Storage, Vpn};

/// Une relation ; un aller et un retour ; trois entre les deux mêmes ; et une réciproque.
pub(crate) fn mixed() -> Document {
    with(&[
        ("SRV-Web", "SRV-Base", Dependency, "SQL", Status::Active),
        ("SRV-Annuaire", "SRV-Base", DataFlow, "", Status::Active),
        ("SRV-Base", "SRV-Annuaire", Authentication, "", Status::Active),
        ("SRV-Base", "NAS-Sauvegarde", Storage, "", Status::Active),
        (
            "SRV-Base",
            "NAS-Sauvegarde",
            DataFlow,
            "Sauvegarde",
            Status::Active,
        ),
        ("NAS-Sauvegarde", "SRV-Base", Management, "", Status::Active),
        ("SRV-Web", "FW-Siege", Vpn, "", Status::Planned),
        (
            "SRV-Annuaire",
            "NAS-Sauvegarde",
            DataFlow,
            "Archives",
            Status::Down,
        ),
    ])
}

/// Le montre, sans rien toucher.
pub(crate) fn put_at(window: &mut Window, document: Document) {
    *window.state_mut().session_mut() = Session::new(document);
    settle(window);
}

/// Soixante-quatre relations entre ces équipements et dix-huit autres.
pub(crate) fn many() -> Document {
    let devices = (0..24).map(|rank| {
        let at = [f64::from(rank % 6) * 210.0, f64::from(rank / 6) * 210.0];
        let kind = ["serveur", "nas", "switch", "pare-feu"][rank as usize % 4];
        device(kind, &format!("SRV-{:02}", rank + 1), at, rank as usize)
    });
    let links = (1..24).map(|rank| {
        let (a, b) = (format!("SRV-{rank:02}"), format!("SRV-{:02}", rank + 1));
        Link::new(id(&format!("l{rank}")), id(&a), id(&b), Medium::Copper)
    });
    let all = (0..64_usize).map(|rank| {
        let a = rank * 5 % 24;
        let b = (a + 1 + rank * 3 % 11) % 24;
        let (a, b) = (format!("SRV-{:02}", a + 1), format!("SRV-{:02}", b + 1));
        let kinds = [Dependency, DataFlow, Management, Storage, Vpn];
        Relation {
            name: ["", "", "SQL", "Sauvegarde"][rank % 4].to_owned(),
            ..Relation::new(id(&format!("r{rank}")), kinds[rank % 5], id(&a), id(&b))
        }
    });
    let document = Document::new("", devices.collect(), links.collect()).unwrap();
    document.with_relations(all.collect()).unwrap()
}

/// SRV-Web est au siège ; ce dont il a besoin, à l'autre page.
pub(crate) fn pages() -> Document {
    let (mut devices, links) = network();
    let pages = ["Siège", "Site de secours"].map(|name| Page {
        id: id(name),
        name: name.to_owned(),
    });
    for device in &mut devices {
        device.page = Some(pages[0].id.clone());
    }
    for (rank, name) in ["SRV-Comptes", "SRV-Paie"].into_iter().enumerate() {
        let at = [rank as f64 * 300.0, 0.0];
        let other = device("serveur", name, at, 50 + rank);
        devices.push(Device {
            page: Some(pages[1].id.clone()),
            ..other
        });
    }
    let document = Document::paged("", pages.to_vec(), devices, links).unwrap();
    let all = [
        ("SRV-Web", "SRV-Comptes"),
        ("SRV-Paie", "SRV-Web"),
        ("SRV-Web", "SRV-Base"),
    ];
    let all = all.iter().enumerate();
    let all = all.map(|(rank, (a, b))| Relation::new(id(&format!("r{rank}")), Dependency, id(a), id(b)));
    document.with_relations(all.collect()).unwrap()
}

pub(crate) fn put(window: &mut Window, document: Document) {
    put_at(window, document);
    window.get_by_label("Tout voir").click();
    settle(window);
}

/// Les traits de cette épaisseur : leur nombre, et leur longueur moyenne.
fn lines(window: &Window, width: f32) -> (usize, f32) {
    let all = window.output().shapes.iter().filter_map(|own| match &own.shape {
        Shape::Path(path) if (path.stroke.width - width).abs() < 1e-3 && !path.closed => Some(
            path.points
                .windows(2)
                .map(|ends| ends[0].distance(ends[1]))
                .sum::<f32>(),
        ),
        _ => None,
    });
    let all: Vec<f32> = all.collect();
    (all.len(), all.iter().sum::<f32>() / all.len().max(1) as f32)
}

/// Les textes du plan.
pub(crate) fn words(window: &Window) -> Vec<String> {
    let texts = window.output().shapes.iter().filter_map(|own| match &own.shape {
        Shape::Text(text) => Some(text.galley.text().to_owned()),
        _ => None,
    });
    texts.collect()
}

fn zoomed(window: &mut Window, zoom: f64) {
    let session = window.state_mut().session_mut();
    let size = session.size();
    session.zoom_to(zoom, Point::new(size.x / 2.0, size.y / 2.0));
    settle(window);
}

/// Le trait, les tirets et la flèche ont la même taille à tous les zooms ; de loin, le mot part, puis la flèche.
#[test]
fn un_arc_garde_son_trait_a_tous_les_zooms() {
    let one = with(&[("SRV-Web", "NAS-Sauvegarde", Dependency, "", Status::Active)]);
    let mut window = build(builder(Theme::Light, [1280.0, 800.0], 1.0), Sample::Siege);
    put(&mut window, one);
    for (zoom, has_word, has_arrow) in [
        (0.3, false, false),
        (0.5, false, true),
        (0.8, true, true),
        (1.0, true, true),
    ] {
        zoomed(&mut window, zoom);
        let (dashes, length) = lines(&window, 1.5);
        assert!(
            dashes > 5 && length > 2.5 && length <= 4.01,
            "{zoom} {dashes} {length}"
        );
        let (arrows, length) = lines(&window, 1.75);
        assert_eq!(arrows, usize::from(has_arrow), "{zoom}");
        assert!(!has_arrow || (length - 18.0).abs() < 0.1, "{zoom} {length}");
        assert_eq!(
            words(&window).iter().any(|text| text == "utilise"),
            has_word,
            "{zoom}"
        );
    }
}

/// Un équipement choisi épaissit les siennes ; rien ne se dessine quand on n'en veut aucune.
#[test]
fn le_choix_epaissit_et_le_reglage_cache() {
    let mut window = build(builder(Theme::Dark, [1280.0, 800.0], 1.0), Sample::Siege);
    put(&mut window, mixed());
    let strong = lines(&window, 2.0).0;
    window.state_mut().session_mut().select(Some(id("SRV-Web")));
    settle(&mut window);
    assert!(lines(&window, 2.0).0 > strong + 10);
    assert!(lines(&window, 1.5).0 > 10);
    window.state_mut().session_mut().show_relations(Relations::Hidden);
    settle(&mut window);
    assert_eq!(lines(&window, 1.75).0 + lines(&window, 2.25).0, 0);
    assert!(!words(&window).iter().any(|text| text == "SQL"));
}

/// 2 000 équipements et 20 000 relations, toutes visibles : l'image se fait en un temps borné.
#[test]
fn vingt_mille_relations_ne_ralentissent_pas_l_image() {
    let devices = (0..2_000).map(|rank| {
        let at = [f64::from(rank % 50) * 160.0, f64::from(rank / 50) * 150.0];
        device("serveur", &format!("SRV-{rank}"), at, rank as usize % 200)
    });
    let all = (0..20_000).map(|rank| {
        let (a, b) = (rank * 7 % 2_000, (rank * 7 + 1 + rank % 53) % 2_000);
        let (a, b) = (id(&format!("SRV-{a}")), id(&format!("SRV-{b}")));
        Relation::new(id(&format!("r{rank}")), Dependency, a, b)
    });
    let document = Document::new("", devices.collect(), vec![]).unwrap();
    let document = document.with_relations(all.collect()).unwrap();
    let mut window = build(builder(Theme::Light, [1280.0, 800.0], 1.0), Sample::Siege);
    put(&mut window, document);
    let time = |window: &mut Window| {
        let start = Instant::now();
        for _ in 0..5 {
            window.step();
        }
        start.elapsed() / 5
    };
    assert_eq!(window.state().session().relations(), Relations::Chosen);
    let without = time(&mut window);
    window.state_mut().session_mut().show_relations(Relations::All);
    settle(&mut window);
    let with = time(&mut window);
    println!("une image : {without:?} sans, {with:?} avec 20 000 relations");
    // Sans optimisation, et sur une machine chargée.
    assert!(
        with < without + Duration::from_millis(1_500),
        "{without:?} {with:?}"
    );
}

/// La légende a les deux lignes des relations, seulement si le plan en montre.
#[test]
fn la_legende_suit_les_relations_que_l_on_voit() {
    let mut window = build(builder(Theme::Light, [1280.0, 800.0], 1.0), Sample::Siege);
    put(&mut window, mixed());
    super::legend::open_legend(&mut window);
    // La barre a aussi un bouton « Relation ».
    let has = |window: &Window| {
        let names = kyf_app::legend::RELATIONS.into_iter().zip([1, 0]);
        let seen = names.map(|(name, others)| window.query_all_by_label(name).count() > others);
        seen.collect::<Vec<_>>()
    };
    assert_eq!(has(&window), [true, true]);
    for (wanted, name, seen) in [
        (Relations::Chosen, None, [false, false]),
        (Relations::Chosen, Some("SRV-Base"), [true, false]),
        (Relations::Hidden, Some("SRV-Base"), [false, false]),
    ] {
        let session = window.state_mut().session_mut();
        session.select(name.map(id));
        session.show_relations(wanted);
        settle(&mut window);
        assert_eq!(has(&window), seen, "{wanted:?}, {name:?}");
    }
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::path::PathBuf;
    use std::sync::PoisonError;

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_les_relations() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        fn choose(window: &mut Window, name: &str) {
            window.state_mut().session_mut().select(Some(id(name)));
        }
        type Act = fn(&mut Window);
        let scenes: [(&str, Act); 8] = [
            ("r1-toutes", |window| put(window, mixed())),
            ("r2-choisi", |window| {
                put(window, mixed());
                choose(window, "SRV-Base");
            }),
            ("r3-deux-pages", |window| {
                put(window, pages());
                choose(window, "SRV-Web");
            }),
            ("r4-64-depart", |window| put(window, many())),
            ("r5-64-du-choisi", |window| {
                put(window, many());
                choose(window, "SRV-09");
            }),
            ("r6-64-toutes", |window| {
                put(window, many());
                window.state_mut().session_mut().show_relations(Relations::All);
            }),
            ("r7-64-toutes-choisi", |window| {
                put(window, many());
                window.state_mut().session_mut().show_relations(Relations::All);
                choose(window, "SRV-09");
            }),
            ("r8-legende", |window| {
                put(window, mixed());
                crate::legend::open_legend(window);
            }),
        ];
        for (tone, theme, is_high) in [
            ("clair", Theme::Light, false),
            ("fonce", Theme::Dark, false),
            ("contraste", Theme::Dark, true),
        ] {
            for size in [[470.0, 540.0], [900.0, 700.0], [1280.0, 800.0]] {
                for (name, act) in scenes {
                    let mut window = build(builder(theme, size, 1.0).wgpu(), Sample::Siege);
                    window.state_mut().draw_window(true);
                    if is_high {
                        theme::set_contrast(&window.ctx, true);
                    }
                    settle(&mut window);
                    act(&mut window);
                    settle(&mut window);
                    window.event(Event::PointerGone);
                    settle(&mut window);
                    let image = window.render().unwrap();
                    let file = format!("{name}-{:.0}-{tone}.png", size[0]);
                    image.save(folder.join(file)).unwrap();
                }
            }
        }
    }
}
