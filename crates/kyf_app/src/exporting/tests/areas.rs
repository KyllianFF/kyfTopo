//! Les zones d'un schéma de plusieurs pages : celles d'une page qui sort sont dans le fichier, celles d'une autre n'y laissent rien.

use super::*;
use kyf_exchange::kyfrev;
use kyf_model::{Area, AreaKind, AreaShape, Color, Extent, MAX_COORDINATE, Note, NoteKind, Page};

const PAGES: [&str; 3] = ["Accueil", "Étage", "Coffre"];
/// La zone de chaque page, avec le nom d'un équipement d'une autre page dedans.
const NAMES_OF_AREAS: [&str; 3] = [
    "Salle Tapir près de SW-Fennec",
    "Baie Ocelot de SW-Lyrane",
    "Chambre Wombat de SW-Quokka",
];

fn area(name: &str, page: usize, kind: AreaKind, color: Option<Color>) -> Area {
    let size = Extent {
        width: 700.0,
        height: 300.0,
    };
    Area {
        name: name.to_owned(),
        page: Some(id(PAGES[page])),
        kind,
        shape: AreaShape::Rounded,
        color,
        ..Area::new(id(&format!("zone {page}")), Position { x: 150.0, y: 0.0 }, size)
    }
}

/// Un équipement par page, un câble de la première à la dernière, et ces zones.
fn zoned(areas: Vec<Area>) -> Document {
    let device = |name: &str, page: usize| Device {
        page: Some(id(PAGES[page])),
        ..Device::new(id(name), "switch", name, Position::default())
    };
    let devices = vec![
        device("SW-Lyrane", 0),
        device("SW-Quokka", 1),
        device("SW-Fennec", 2),
    ];
    let link = Link {
        page: Some(id(PAGES[0])),
        ..Link::new(id("l"), id("SW-Lyrane"), id("SW-Fennec"), Medium::Copper)
    };
    let pages = PAGES.map(|name| Page {
        id: id(name),
        name: name.to_owned(),
    });
    Document::paged("Agence", pages.into(), devices, vec![link])
        .and_then(|made| made.with_areas(areas))
        .unwrap()
}

fn all() -> Vec<Area> {
    vec![
        area(NAMES_OF_AREAS[0], 0, AreaKind::Room, None),
        area(NAMES_OF_AREAS[1], 1, AreaKind::Site, None),
        // Ni sa sorte ni sa couleur ne servent ailleurs.
        area(
            NAMES_OF_AREAS[2],
            2,
            AreaKind::Building,
            Some(Color([200, 40, 40])),
        ),
    ]
}

fn of(document: &Document, format: Format, hidden: Hidden, apart: &[usize]) -> Made {
    let mut wish = wish(format, hidden);
    if format.has_pages() {
        wish.sheets.apart = apart.iter().copied().collect();
    }
    make(&subject(document.clone()), wish).unwrap_or_else(|why| panic!("{why:?}"))
}

/// Tout ce que la fenêtre en dit.
fn told(made: &Made) -> String {
    let counts = (made.addresses, made.names, made.numbers, made.warns);
    let said = (
        &made.changes,
        &made.lacks,
        &made.left,
        &made.stays,
        &made.stays_whole,
    );
    format!("{counts:?} {said:?} {:?}", made.name)
}

/// Le fichier est le même, octet pour octet, que si la zone de la page décochée n'existait pas : ni son nom, ni sa sorte, ni sa couleur,
/// ni la légende, ni ce que l'on compte ou dit perdu ne la trahit. Une image n'a que la page regardée, ici la première.
#[test]
fn la_zone_d_une_page_decochee_ne_laisse_rien() {
    let whole = zoned(all());
    let without = zoned(all()[..2].to_vec());
    for format in [
        Format::DrawIo,
        Format::Visio,
        Format::Pdf,
        Format::Svg,
        Format::Png,
    ] {
        for hidden in [NOTHING, NAMES, BOTH] {
            let case = format!("{format:?} {hidden:?}");
            let (own, bare) = (
                of(&whole, format, hidden, &[2]),
                of(&without, format, hidden, &[2]),
            );
            assert!(own.bytes == bare.bytes, "{case} : le fichier la trahit");
            assert_eq!(told(&own), told(&bare), "{case}");
            if format.has_pages() {
                // Cochée, elle y est : l'essai sait voir.
                let (own, bare) = (of(&whole, format, hidden, &[]), of(&without, format, hidden, &[]));
                assert!(own.bytes != bare.bytes, "{case}");
            }
        }
    }
}

/// Masqué, un nom d'équipement ne reste dans la zone d'aucune page, même si l'équipement est sur une page décochée.
#[test]
fn le_nom_d_une_zone_se_masque_sur_chaque_page() {
    let whole = zoned(all());
    for format in [Format::DrawIo, Format::Visio, Format::Pdf] {
        for apart in [&[][..], &[2], &[0, 1]] {
            let case = format!("{format:?} sans {apart:?}");
            let has = |made: &Made, word: &str| all_of(&made.bytes).iter().any(|own| own.contains(word));
            let (clear, masked) = (
                of(&whole, format, NOTHING, apart),
                of(&whole, format, NAMES, apart),
            );
            for (page, word) in ["Tapir", "Ocelot", "Wombat"].into_iter().enumerate() {
                let is_there = !apart.contains(&page);
                assert_eq!(has(&clear, word), is_there, "{case} : {word}");
                assert_eq!(has(&masked, word), is_there, "{case} : {word}");
            }
            for name in ["Fennec", "Lyrane", "Quokka"] {
                assert!(!has(&masked, name), "{case} : {name}");
            }
            assert!(masked.left.is_empty(), "{case} : {:?}", masked.left);
            assert!(masked.stays_whole.contains("de zones"), "{case}");
        }
    }
}

/// kyfRev a les zones et les notes de toutes les pages, et rien ne dit le contraire. Une seule zone n'y va pas : trop loin, elle se compte.
#[test]
fn kyfrev_a_les_zones_de_chaque_page() {
    let note = Note {
        page: Some(id(PAGES[1])),
        ..Note::new(
            id("n"),
            NoteKind::Note,
            "Ne pas couper.",
            Position { x: 0.0, y: 400.0 },
        )
    };
    let document = zoned(all()).with_notes(vec![note]).unwrap();
    let made = of(&document, Format::KyfRev, NOTHING, &[]);
    let read = kyfrev::read_with(&made.bytes, |_| true).unwrap().document;
    assert_eq!(read.areas(), document.areas());
    assert_eq!(read.notes(), document.notes());
    let said = told(&made);
    for word in ["zones et", "zone trop", "notes et", "les notes", "les zones"] {
        assert!(!said.contains(word), "{said}");
    }

    let mut areas = all();
    areas[1].position.x = -MAX_COORDINATE;
    let made = of(&zoned(areas), Format::KyfRev, NOTHING, &[]);
    let read = kyfrev::read_with(&made.bytes, |_| true).unwrap().document;
    assert_eq!(read.areas().len(), 2);
    let lost = "1 zone trop loin du centre du plan n'y est pas".to_owned();
    assert!(made.changes.contains(&lost), "{:?}", made.changes);
}
