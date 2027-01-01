//! Un schéma de plusieurs pages dans un dessin, et le fichier de retour pour kyfRev.

use super::*;
use kyf_exchange::{drawio, kyfrev, visio};
use kyf_model::{Page, Presence, Relation, RelationKind};

/// Trois pages inventées : un cœur sur les deux premières, et un câble de la deuxième à la troisième.
fn three() -> Session {
    let device = |name: &str, x: f64, page: &str| Device {
        page: Some(id(page)),
        address: Some(format!("192.0.2.{}", x as u32 / 10 + 1)),
        interfaces: vec![
            Interface::new(id("i1"), "Gi1/0/1"),
            Interface::new(id("i2"), "Gi1/0/2"),
        ],
        ..Device::new(id(name), "switch", name, Position { x, y: 0.0 })
    };
    let mut core = device("SW-Coeur", 0.0, "p1");
    core.elsewhere = vec![Presence {
        page: id("p2"),
        position: Position { x: 50.0, y: 90.0 },
    }];
    let devices = vec![
        core,
        device("FW-Lyrane", 400.0, "p1"),
        device("SW-Quokka", 400.0, "p2"),
        device("SRV-Ibis", 0.0, "p3"),
    ];
    let link = |own: &str, a: &str, b: &str, page: &str, ports: [&str; 2]| {
        let end = |device: &str, port: &str| End {
            device: id(device),
            interface: Some(id(port)),
        };
        Link {
            page: Some(id(page)),
            ..Link::new(id(own), end(a, ports[0]), end(b, ports[1]), Medium::Copper)
        }
    };
    let links = vec![
        link("l1", "SW-Coeur", "FW-Lyrane", "p1", ["i1", "i1"]),
        link("l2", "SW-Coeur", "SW-Quokka", "p2", ["i2", "i1"]),
        link("l3", "SW-Quokka", "SRV-Ibis", "p2", ["i2", "i1"]),
    ];
    let pages = [("p1", "Accueil"), ("p2", "Étage de FW-Lyrane"), ("p3", "")];
    let pages = pages.map(|(own, name)| Page {
        id: id(own),
        name: name.to_owned(),
    });
    Session::new(Document::paged("Agence", pages.into(), devices, links).unwrap())
}

fn of(session: &Session, format: Format, hidden: Hidden, apart: &[usize]) -> Made {
    let subject = Subject {
        saving: session.saving(),
        name: "Agence".to_owned(),
    };
    let mut wish = wish(format, hidden);
    wish.sheets.apart = apart.iter().copied().collect();
    make(&subject, wish).unwrap_or_else(|why| panic!("{why:?}"))
}

/// Le nom de chaque page d'un dessin, et ses équipements.
fn read(made: &Made) -> Vec<(String, Vec<String>)> {
    let names = |document: &Document| document.devices().iter().map(|own| own.name.clone()).collect();
    if made.wish.format == Format::DrawIo {
        let pages = drawio::read(&made.bytes).unwrap().pages;
        return pages
            .iter()
            .map(|page| (page.name.clone(), names(&page.document)))
            .collect();
    }
    let pages = visio::read(&made.bytes).unwrap().pages;
    pages
        .iter()
        .map(|page| (page.name.clone(), names(&page.document)))
        .collect()
}

#[test]
fn un_dessin_a_toutes_les_pages_choisies() {
    let mut session = three();
    session.go_to_page(1);
    for format in [Format::DrawIo, Format::Visio] {
        let all = of(&session, format, NOTHING, &[]);
        let pages = read(&all);
        let named: Vec<&str> = pages.iter().map(|(name, _)| &**name).collect();
        assert_eq!(named, ["Accueil", "Étage de FW-Lyrane", "Page 3"], "{format:?}");
        assert_eq!(pages[0].1, ["SW-Coeur", "FW-Lyrane"]);
        assert_eq!(pages[1].1, ["SW-Coeur", "SW-Quokka"]);
        // Le cœur ne compte qu'une fois.
        assert_eq!((all.names, all.addresses), (4, 4), "{format:?}");
        assert!(
            all.stays.is_empty() || !all.stays.contains("le titre"),
            "{}",
            all.stays
        );
        assert_eq!(
            all.session.sheet().devices()[1].name,
            "SW-Quokka",
            "l'aperçu suit la page"
        );

        // Sans la page que l'on regarde, l'aperçu montre la première de celles qui sortent.
        let two = of(&session, format, NOTHING, &[1]);
        assert_eq!(read(&two).len(), 2);
        assert_eq!((all.page, two.page), (Some((1, 3)), Some((0, 2))));
        assert_eq!(two.session.sheet().devices()[1].name, "FW-Lyrane");
        // Le cœur et le serveur ont chacun un câble vers un équipement de la page laissée.
        assert!(
            two.changes.iter().any(|line| line.contains("sans lien")),
            "{:?}",
            two.changes
        );
        assert_eq!(two.names, 3 + 1 - 1, "{format:?}");

        // Masqué, un nom ne sort ni d'une page, ni de son nom, ni d'un renvoi.
        let hidden = of(&session, format, NAMES, &[]);
        assert!(
            !holds(&hidden.bytes, "Lyrane") && !holds(&hidden.bytes, "Ibis"),
            "{format:?}"
        );
        assert!(hidden.left.is_empty());
    }
}

/// Une seule page : le dessin est celui d'avant les pages, octet pour octet.
#[test]
fn un_schema_d_une_page_s_ecrit_comme_avant() {
    let document = telling();
    let layout = kyf_layout::layout(&document);
    let options = kyf_exchange::to_drawio::Options::default();
    let drawn = kyf_exchange::to_drawio::write(&document, &layout, &options).unwrap();
    assert_eq!(
        *made(document.clone(), Format::DrawIo, NOTHING).bytes,
        *drawn.text.as_bytes()
    );
    let drawn = kyf_exchange::to_visio::write(&document, &layout, &options).unwrap();
    let visio = made(document, Format::Visio, NOTHING);
    assert_eq!(*visio.bytes, *drawn.bytes);
    assert_eq!(visio.page, None);
}

/// Relu ici, c'est le même schéma, avec ses trois pages.
#[test]
fn le_fichier_pour_kyfrev_a_tout_le_schema() {
    let session = three();
    let made = of(&session, Format::KyfRev, NOTHING, &[]);
    assert_eq!(made.changes, [super::super::back::IMPORTED]);
    let pages = kyfrev::read_with(&made.bytes, |_| true).unwrap().pages;
    assert_eq!(pages.len(), 3);
    let places = |document: &Document| -> Vec<_> {
        let devices = document.devices().iter();
        devices
            .map(|own| (own.name.clone(), own.position, own.address.clone()))
            .collect()
    };
    let whole = std::sync::Arc::new(session.document().clone());
    for (rank, page) in pages.iter().enumerate() {
        let own = whole.on_page(rank);
        assert_eq!(places(&page.document), places(&own), "page {rank}");
        assert_eq!(page.document.links().len(), own.links().len());
    }
    assert_eq!((made.names, made.addresses), (4, 4));
    let text = String::from_utf8(made.bytes.to_vec()).unwrap();
    assert!(text.contains("\"SRV-Ibis\"") && text.contains("\"ailleurs\""));
    // Masqué, tout y est remplacé, identifiants compris.
    let hidden = of(&session, Format::KyfRev, BOTH, &[]);
    for value in ["Lyrane", "Quokka", "Ibis", "192.0.2."] {
        assert!(!holds(&hidden.bytes, value), "{value}");
    }
    assert!(hidden.changes[0].contains("pour de bon"), "{:?}", hidden.changes);
    assert_eq!(kyfrev::read_with(&hidden.bytes, |_| true).unwrap().pages.len(), 3);
}

/// Ce qui n'y tient pas se dit avec son nombre, et ne compte pas parmi ce que le fichier contient.
#[test]
fn ce_que_kyfrev_ne_prend_pas_se_dit() {
    let document = three().document().clone();
    let relation = Relation {
        id: id("r1"),
        kind: RelationKind::default(),
        a: id("SW-Coeur"),
        b: id("FW-Lyrane"),
        name: "vers 198.51.100.7".to_owned(),
        page: Some(id("p1")),
        waypoints: Vec::new(),
        elsewhere: Vec::new(),
        status: Status::Planned,
    };
    let document = document.with_relations(vec![relation]).unwrap();
    let made = of(&Session::new(document), Format::KyfRev, NOTHING, &[]);
    assert_eq!(made.changes[0], "1 relation entre équipements n'y est pas");
    assert!(!holds(&made.bytes, "198.51.100.7"));
    assert_eq!(made.addresses, 4);
    assert!(!made.stays_whole.contains("relations") && !made.stays_whole.contains("statuts"));
}

/// Trop de ports : aucun fichier, et les deux nombres. Le nom est masqué lui aussi.
#[test]
fn un_equipement_de_trop_de_ports_est_refuse_avec_ses_nombres() {
    let mut device = Device::new(id("a"), "switch", "SW-Lyrane", Position::default());
    device.interfaces = (0..300)
        .map(|rank| Interface::new(id(&format!("i{rank}")), format!("P{rank}")))
        .collect();
    let document = Document::new("Plan", vec![device], Vec::new()).unwrap();
    let why = |hidden| {
        let made = make(&subject(document.clone()), wish(Format::KyfRev, hidden));
        texts::unmade(&made.err().unwrap())
    };
    assert_eq!(
        why(NOTHING),
        "«\u{a0}SW-Lyrane\u{a0}» a 300 ports, et kyfRev en accepte 256 au plus. Rien n'est coupé à votre place."
    );
    assert!(!why(NAMES).contains("Lyrane"), "{}", why(NAMES));
}

/// Même après un oui, même avec un dossier de versions.
#[test]
fn l_export_pour_kyfrev_ne_prend_jamais_la_place_d_un_fichier() {
    let folder = Folder::new();
    let order = Order {
        replaces: true,
        is_always_new: true,
        ..folder.order("agence.json")
    };
    std::fs::write(&order.path, b"l'original").unwrap();
    let why = folder.write(&order).unwrap_err();
    assert!(matches!(why, Unwritten::Taken));
    assert_eq!(std::fs::read(&order.path).unwrap(), b"l'original");
    let asked = texts::unwritten(&order.path, &why);
    assert!(asked.text.contains("toujours un nouveau fichier"));
    assert!(!asked.buttons.contains(&crate::file_texts::Button::Replace));
    std::fs::remove_file(&order.path).unwrap();
    folder.write(&order).unwrap();
    assert_eq!(std::fs::read(&order.path).unwrap(), b"nouveau");
}
