//! Une zone, une note, une relation et un renvoi ensemble, sur deux pages : chaque export les a tous, et rien de masqué n'y reste.

use super::*;
use kyf_exchange::{drawio, kyfrev};
use kyf_model::{Area, Extent, Note, NoteKind, Page, Relation, RelationKind};

const PAGES: [&str; 2] = ["Salle", "Annexe"];
const SERIAL: &str = "ZK88Q71";
const MAC: &str = "02:5E:77:AA:10:4C";
const SECRETS: [&str; 5] = ["SRV-Ocelot", "SRV-Tapir", "10.91.4.7", MAC, SERIAL];

/// Le même texte pour chaque objet, avec un mot à lui : il dit chaque secret.
fn said(own: &str) -> String {
    format!("{own} {}", SECRETS.join(" "))
}

/// Sur chaque page : deux serveurs, une zone autour, une note au-dessus et une relation. Entre les deux pages, une relation de plus.
fn document() -> Document {
    let pages = PAGES.map(|name| Page {
        id: id(name),
        name: name.to_owned(),
    });
    let device = |own: &str, name: &str, page: usize, x: f64| Device {
        page: Some(id(PAGES[page])),
        ..Device::new(id(own), "serveur", name, Position { x, y: 0.0 })
    };
    let mut devices = vec![
        device("a", "SRV-Ocelot", 0, 0.0),
        device("b", "SRV-Tapir", 0, 600.0),
        device("c", "SRV-Narval", 1, 0.0),
        device("d", "SRV-Morse", 1, 600.0),
    ];
    devices[0].address = Some("10.91.4.7".to_owned());
    devices[0].details = noted(DeviceDetails {
        serial: SERIAL.to_owned(),
        ..DeviceDetails::default()
    });
    devices[1].interfaces = vec![Interface {
        details: noted(PortDetails {
            macs: vec![MAC.to_owned()],
            ..PortDetails::default()
        }),
        ..Interface::new(id("i1"), "eth0")
    }];
    let area = |page: usize| Area {
        page: Some(id(PAGES[page])),
        name: said(["Baobab", "Cactus"][page]),
        ..Area::new(
            id(&format!("zone {page}")),
            Position { x: 300.0, y: -100.0 },
            Extent {
                width: 1000.0,
                height: 800.0,
            },
        )
    };
    let note = |page: usize| Note {
        page: Some(id(PAGES[page])),
        ..Note::new(
            id(&format!("note {page}")),
            NoteKind::Info,
            said(["Fougère", "Lichen"][page]),
            Position { x: 0.0, y: -300.0 },
        )
    };
    let relation = |own: &str, a: &str, b: &str, page: usize, name: &str| Relation {
        page: Some(id(PAGES[page])),
        name: said(name),
        ..Relation::new(id(own), RelationKind::DataFlow, id(a), id(b))
    };
    let relations = vec![
        relation("r1", "a", "b", 0, "Okapi"),
        relation("r2", "c", "d", 1, "Phacochère"),
        relation("r3", "a", "c", 0, "Axolotl"),
    ];
    Document::paged("Plan", pages.into(), devices, Vec::new())
        .and_then(|made| made.with_areas((0..2).map(area).collect()))
        .and_then(|made| made.with_notes((0..2).map(note).collect()))
        .and_then(|made| made.with_relations(relations))
        .unwrap()
}

/// Les mots des objets d'une page : sa zone, sa note, sa relation.
const WORDS: [[&str; 3]; 2] = [["Baobab", "Fougère", "Okapi"], ["Cactus", "Lichen", "Phacochère"]];

/// Un PNG n'a que des pixels : sa scène dit ce qui y est dessiné.
fn text_of(made: &Made) -> String {
    let mut all = all_of(&made.bytes);
    if made.bytes.starts_with(b"\x89PNG") {
        all.push(format!("{:?}", made.session.pictured()));
    }
    all.concat()
}

#[test]
fn chaque_export_a_tout_et_ne_garde_rien_de_masque() {
    for format in Format::ALL {
        for hidden in [NOTHING, NAMES, ADDRESSES, BOTH] {
            let made = made(document(), format, hidden);
            let (text, what) = (text_of(&made), format!("{format:?}, {hidden:?}"));
            let low = text.to_lowercase();
            for (rank, secret) in SECRETS.iter().enumerate() {
                let is_hidden = match rank {
                    0 | 1 => hidden.names,
                    2 | 3 => hidden.addresses,
                    _ => hidden.names || hidden.addresses,
                };
                for form in [
                    (*secret).to_owned(),
                    secret.replace(':', "-"),
                    secret.replace(':', ""),
                ] {
                    let is_there = low.contains(&form.to_lowercase());
                    assert!(!is_hidden || !is_there, "{what} : {form}");
                }
            }
            assert!(made.left.is_empty(), "{what} : {:?}", made.left);
            if format == Format::Csv {
                continue;
            }
            for (page, words) in WORDS.iter().enumerate() {
                // Une image n'a que la page que l'on regarde.
                let is_there = page == 0 || !format.is_picture();
                for word in words {
                    assert_eq!(text.contains(word), is_there, "{what} : {word}");
                }
            }
            // Ni zones, ni notes, ni relations dessinées ne se disent perdues. Celle entre deux pages, si, sauf là où le fichier l'a.
            let whole = made.lacks.as_ref().map_or("", |lacks| &*lacks.whole);
            for word in ["zones", "notes", "relations"] {
                assert!(!whole.contains(word), "{what} : {whole}");
            }
            let lost = made.changes.iter().chain(&made.relations);
            let lost: Vec<_> = lost.filter(|line| line.contains("relation")).collect();
            let has_it = matches!(format, Format::Kyftopo | Format::KyfRev) || format.is_picture();
            assert_eq!(lost.len(), usize::from(!has_it), "{what} : {lost:?}");
        }
    }
}

/// L'adressage en tableau : rien de masqué n'y reste, et il dit ce qu'il n'a pas.
#[test]
fn l_adressage_dit_ses_pertes_et_ne_garde_rien_de_masque() {
    let wish = Wish {
        listing: table::Listing::Addresses,
        ..wish(Format::Csv, BOTH)
    };
    let made = make(&subject(document()), wish).unwrap_or_else(|why| panic!("{why:?}"));
    let low = text_of(&made).to_lowercase();
    for secret in SECRETS {
        assert!(!low.contains(&secret.to_lowercase()), "{secret}");
    }
    assert!(made.left.is_empty(), "{:?}", made.left);
    let whole = made.lacks.unwrap().whole;
    for word in ["zones", "notes", "relations"] {
        assert!(whole.contains(word), "{whole}");
    }
}

/// Une page décochée part avec sa zone, sa note et sa relation.
#[test]
fn une_page_decochee_ne_laisse_rien() {
    for format in Format::ALL.into_iter().filter(|format| format.has_pages()) {
        for apart in 0..2 {
            let mut wish = wish(format, NOTHING);
            wish.sheets.apart.extend([apart]);
            let text = text_of(&make(&subject(document()), wish).unwrap_or_else(|why| panic!("{why:?}")));
            for (page, words) in WORDS.iter().enumerate() {
                for word in words {
                    assert_eq!(
                        text.contains(word),
                        page != apart,
                        "{format:?} sans {apart} : {word}"
                    );
                }
            }
        }
    }
}

/// Ce que l'on reprend d'un fichier a le même nombre de zones, de notes et de relations, page par page.
#[test]
fn un_fichier_repris_a_les_memes_objets() {
    let counts = |own: &Document| [own.areas().len(), own.notes().len(), own.relations().len()];
    let source = document();
    let own = made(source.clone(), Format::Kyftopo, BOTH);
    let again = kyf_format::read(&own.bytes).unwrap();
    assert_eq!(counts(&again.document), counts(&source));
    let own = made(source.clone(), Format::KyfRev, BOTH);
    let again = kyfrev::read_with(&own.bytes, |_| true).unwrap();
    assert_eq!(counts(&again.document), counts(&source));
    // draw.io : la zone sous la relation, la relation sous le reste.
    let own = made(source, Format::DrawIo, NOTHING);
    let text = String::from_utf8_lossy(&own.bytes);
    let at = |word: &str| text.find(word).unwrap_or_else(|| panic!("{word}"));
    assert!(at("Baobab") < at("Okapi") && at("Okapi") < at("Fougère"));
    assert!(drawio::read_with(&own.bytes, |_| true).is_ok());
}
