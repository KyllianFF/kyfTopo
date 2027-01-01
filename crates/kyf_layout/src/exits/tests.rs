use super::*;
use crate::{Texts, layout};
use kyf_model::{
    Device, End, Interface, Link, ObjectId, Page, PortMode, PortVlans, Position, Presence, VlanId,
};
use kyf_scene::{Scene, Shape, View};
use std::sync::Arc;

fn id(text: impl AsRef<str>) -> ObjectId {
    ObjectId::new(text)
}

fn vlans(untagged: u16) -> PortVlans {
    PortVlans {
        mode: PortMode::Access,
        untagged: VlanId::new(untagged),
        tagged: None,
        voice: None,
    }
}

/// Un équipement posé sur la page « 1 » s'il a une place, et sinon seulement sur la sienne.
fn device(name: &str, kind: &str, page: &str, at: Option<(f64, f64)>) -> Device {
    let place = |(x, y)| Position { x, y };
    let port = |name: &str| Interface {
        vlans: Some(vlans(10)),
        ..Interface::new(id(name), name)
    };
    let others = at.filter(|_| page != "1").map(|at| Presence {
        page: id("1"),
        position: place(at),
    });
    Device {
        page: Some(id(page)),
        elsewhere: others.into_iter().collect(),
        interfaces: vec![port("1"), port("2")],
        ..Device::new(id(name), kind, name, at.map_or(Position::default(), place))
    }
}

fn sheet(devices: Vec<Device>, links: &[(&str, &str)]) -> Arc<Document> {
    let end = |device: &str| End {
        device: id(device),
        interface: Some(id("1")),
    };
    let links = links
        .iter()
        .enumerate()
        .map(|(rank, (a, b))| Link::new(id(format!("l{rank}")), end(a), end(b), Medium::Copper));
    let page = |name: &str| Page {
        id: id(name),
        name: format!("Étage {name}"),
    };
    let pages = ["1", "2", "3", "4"].map(page).to_vec();
    Arc::new(Document::paged("Essai", pages, devices, links.collect()).unwrap()).on_page(0)
}

fn exits(document: &Document) -> Vec<Exit> {
    place(document, &layout(document).cables, &Texts::of(document))
}

fn scene(document: &Document) -> Scene {
    layout(document).write(document, &Texts::of(document)).scene
}

#[test]
fn le_cote_suit_la_hauteur_de_l_autre_bout_puis_la_place() {
    let core = || device("SW-Core", "switch-coeur", "2", None);
    let access = || device("SW-1", "switch", "1", Some((0.0, 0.0)));
    let pc = |name, at: Option<(f64, f64)>| device(name, "pc", if at.is_none() { "3" } else { "1" }, at);
    let free = sheet(
        vec![core(), access(), pc("PC-1", None)],
        &[("SW-Core", "SW-1"), ("SW-1", "PC-1")],
    );
    let found = exits(&free);
    assert_eq!(
        found.iter().map(|exit| exit.up).collect::<Vec<_>>(),
        [true, false]
    );
    // Un câble avec son étiquette de VLAN est plus long.
    assert!(
        found
            .iter()
            .all(|exit| exit.length == 100.0 && exit.shift == 0.0 && exit.tag.is_some())
    );
    assert_eq!(found[0].name.text(), "SW-Core");
    assert_eq!(found[0].page.text(), "Étage 2");
    // Un câble de cette page part déjà vers le bas : le renvoi se met ailleurs.
    let taken = sheet(
        vec![access(), pc("PC-1", Some((0.0, 200.0))), pc("PC-2", None)],
        &[("SW-1", "PC-1"), ("SW-1", "PC-2")],
    );
    assert!(exits(&taken)[0].up);
    // Un équipement est au-dessus et l'autre dessous : il se décale.
    let tight = sheet(
        vec![
            access(),
            pc("PC-1", Some((0.0, 110.0))),
            pc("PC-3", Some((0.0, -110.0))),
            pc("PC-2", None),
        ],
        &[("SW-1", "PC-2")],
    );
    let own = &exits(&tight)[0];
    assert!(own.shift != 0.0);
    let bodies = tight
        .devices()
        .iter()
        .skip(1)
        .map(|device| Body::new(device).extent);
    for body in bodies {
        assert!(!own.area(Form::Full, 1.0).intersects(&body));
    }
}

#[test]
fn plusieurs_cables_vers_une_page_font_un_renvoi_et_plusieurs_pages_un_peigne() {
    let far = |name: &str, page| device(name, "pc", page, None);
    let document = sheet(
        vec![
            device("SW-1", "switch", "1", Some((0.0, 0.0))),
            far("a", "2"),
            far("b", "2"),
            far("c", "3"),
            far("d", "4"),
            far("e", "4"),
        ],
        &[
            ("SW-1", "a"),
            ("b", "SW-1"),
            ("SW-1", "c"),
            ("SW-1", "d"),
            ("SW-1", "e"),
        ],
    );
    let found = exits(&document);
    let names: Vec<&str> = found.iter().map(|exit| exit.name.text()).collect();
    assert_eq!(names, ["2 équipements", "c", "2 équipements"]);
    // Une étiquette de VLAN seulement pour un câble seul.
    assert_eq!(
        found.iter().map(|exit| exit.tag.is_some()).collect::<Vec<_>>(),
        [false, true, false]
    );
    for zoom in [0.15, 0.34, 0.5, 0.55, 0.7, 1.0, 3.0] {
        let view = View {
            zoom,
            origin: Point::default(),
        };
        let frames: Vec<Rect> = found
            .iter()
            .filter_map(|exit| view.exit(exit, true).frame)
            .collect();
        assert_eq!(frames.len(), 3, "{zoom}");
        for pair in frames.windows(2) {
            let [a, b] = pair else { continue };
            assert!(b.min.x - a.max.x >= BETWEEN - 1e-6, "{zoom} {a:?} {b:?}");
        }
    }
}

/// Aucun texte du plan n'est sous le cadre d'un renvoi, et aucun cadre n'en touche un autre, à aucun zoom.
#[test]
fn rien_ne_se_recouvre() {
    let mut devices = Vec::new();
    let mut links: Vec<(String, String)> = Vec::new();
    for rank in 0..30 {
        let name = format!("SW-Étage-{rank}");
        let at = (f64::from(rank % 6) * 150.0, f64::from(rank / 6) * 170.0);
        devices.push(device(
            &name,
            if rank % 3 == 0 { "pc" } else { "switch" },
            "1",
            Some(at),
        ));
        for page in 2..2 + rank % 4 {
            let other = format!("X-{rank}-{page}");
            let kind = if page == 3 { "pare-feu" } else { "pc" };
            devices.push(device(&other, kind, &page.to_string(), None));
            links.push((name.clone(), other));
        }
        if rank > 0 && rank % 2 == 0 {
            links.push((name, format!("SW-Étage-{}", rank - 1)));
        }
    }
    let links: Vec<(&str, &str)> = links.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let document = sheet(devices, &links);
    let scene = scene(&document);
    let mut written = 0;
    for zoom in [0.16, 0.25, 0.34, 0.45, 0.55, 0.7, 0.85, 1.0, 1.3, 2.0, 3.0] {
        let view = View {
            zoom,
            origin: Point::default(),
        };
        let mut frames: Vec<Rect> = Vec::new();
        let mut labels: Vec<Rect> = Vec::new();
        for item in &scene.items {
            match &item.shape {
                Shape::Exit(exit) => frames.extend(view.exit(exit, true).frame),
                Shape::Label(label) => labels.extend(view.label(label).map(|placed| placed.place)),
                _ => {}
            }
        }
        written += frames.len();
        for (rank, frame) in frames.iter().enumerate() {
            let inside = frame.expand(-0.5);
            assert!(!labels.iter().any(|label| label.intersects(&inside)), "{zoom}");
            if zoom < 2.0 {
                assert!(
                    !frames[..rank].iter().any(|other| other.intersects(&inside)),
                    "{zoom}"
                );
            }
        }
    }
    assert!(written > 100, "{written}");
}

#[test]
fn une_page_seule_n_a_pas_de_renvoi() {
    let devices = vec![device("a", "pc", "1", Some((0.0, 0.0)))];
    let alone = Document::new(
        "Seule",
        vec![Device {
            page: None,
            ..devices[0].clone()
        }],
        Vec::new(),
    )
    .unwrap();
    assert!(exits(&alone).is_empty());
    assert!(exits(&sheet(devices, &[])).is_empty());
}
