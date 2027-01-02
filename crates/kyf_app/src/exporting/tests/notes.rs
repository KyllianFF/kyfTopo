//! Les notes d'un schéma de plusieurs pages : chacune à sa place dans sa page, et rien de celles d'une page laissée.

use super::*;
use kyf_exchange::kyfrev;
use kyf_model::{Extent, Note, NoteKind, Page};

const PAGES: [&str; 3] = ["Accueil", "Étage", "Coffre"];
/// La note de chaque page : un mot à elle, puis le nom d'un équipement d'une autre page et une adresse.
const TEXTS: [&str; 3] = [
    "Tapir\nprès de SW-Fennec 192.0.2.71",
    "Ocelot\nprès de SW-Lyrane 192.0.2.72",
    "Wombat\nprès de SW-Quokka 192.0.2.73",
];
const WORDS: [&str; 3] = ["Tapir", "Ocelot", "Wombat"];
const KINDS: [NoteKind; 3] = [NoteKind::Info, NoteKind::Text, NoteKind::Routing];
/// Chacune ailleurs : une note dessinée à la place de celle d'une autre page se voit.
const PLACES: [Position; 3] = [
    Position { x: 120.0, y: -260.0 },
    Position { x: -340.0, y: 180.0 },
    Position { x: 260.0, y: 320.0 },
];

fn note(page: usize) -> Note {
    Note {
        page: Some(id(PAGES[page])),
        size: Some(Extent {
            width: 280.0,
            height: 60.0,
        }),
        ..Note::new(
            id(&format!("note {page}")),
            KINDS[page],
            TEXTS[page],
            PLACES[page],
        )
    }
}

/// Deux équipements par page, et ces notes.
fn noted(notes: Vec<Note>) -> Document {
    let device = |name: &str, page: usize, x: f64| Device {
        page: Some(id(PAGES[page])),
        ..Device::new(id(name), "switch", name, Position { x, y: 0.0 })
    };
    let devices = vec![
        device("SW-Lyrane", 0, 0.0),
        device("SW-Lynxes", 0, 600.0),
        device("SW-Quokka", 1, 0.0),
        device("SW-Quolls", 1, 600.0),
        device("SW-Fennec", 2, 0.0),
        device("SW-Ferret", 2, 600.0),
    ];
    let pages = PAGES.map(|name| Page {
        id: id(name),
        name: name.to_owned(),
    });
    Document::paged("Agence", pages.into(), devices, Vec::new())
        .and_then(|made| made.with_notes(notes))
        .unwrap()
}

fn of(document: &Document, format: Format, hidden: Hidden, apart: &[usize]) -> Made {
    let mut wish = wish(format, hidden);
    if format.has_pages() {
        wish.sheets.apart = apart.iter().copied().collect();
    }
    make(&subject(document.clone()), wish).unwrap_or_else(|why| panic!("{why:?}"))
}

/// Dans un PDF, chaque feuille a la note de sa page et aucune autre, là où le plan la met par rapport à ses équipements.
#[test]
fn chaque_feuille_du_pdf_a_sa_note_a_sa_place() {
    let file = of(&noted((0..3).map(note).collect()), Format::Pdf, NOTHING, &[]);
    let pdf = reader::Reader::open(&file.bytes);
    let sheets = pdf.pages();
    for (page, [left, right]) in [
        ["SW-Lyrane", "SW-Lynxes"],
        ["SW-Quokka", "SW-Quolls"],
        ["SW-Fennec", "SW-Ferret"],
    ]
    .into_iter()
    .enumerate()
    {
        let said = pdf.texts(sheets[page]);
        let at = |text: &str| {
            let found = said.iter().find(|said| said.text == text);
            found.map(|said| said.signs[0].at)
        };
        for (other, word) in WORDS.iter().enumerate() {
            assert_eq!(at(word).is_some(), other == page, "{word}, feuille {page}");
        }
        let [left, right, own] = [left, right, WORDS[page]].map(|text| at(text).unwrap());
        // 600 unités du plan séparent les deux équipements ; un nom est centré sous le sien.
        let scale = (right.0 - left.0) / 600.0;
        let (x, y) = ((own.0 - left.0) / scale, (own.1 - left.1) / scale);
        let place = PLACES[page];
        assert!(
            (x - place.x).abs() < 90.0 && (y - place.y).abs() < 90.0,
            "{x} {y}, et non {place:?}"
        );
    }
}

/// Le fichier est le même, octet pour octet, que si les notes de la page décochée n'existaient pas, et rien n'en est dit : ni celles que
/// l'on écrit, ni une flèche, qui ne se dessine pas encore.
#[test]
fn les_notes_d_une_page_decochee_ne_laissent_rien() {
    let arrow = Note {
        id: id("flèche"),
        kind: NoteKind::Arrow,
        tip: Some(Position { x: 500.0, y: 500.0 }),
        ..note(2)
    };
    let (whole, without) = (
        noted(vec![note(0), note(1), note(2), arrow]),
        noted(vec![note(0), note(1)]),
    );
    let told = |made: &Made| {
        let counts = (made.addresses, made.names, made.numbers, made.warns);
        let said = (&made.changes, &made.lacks, &made.left);
        format!("{counts:?} {said:?} {:?} {:?}", made.stays, made.stays_whole)
    };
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
            assert!(own.bytes == bare.bytes, "{case} : le fichier les trahit");
            assert_eq!(told(&own), told(&bare), "{case}");
            if format.has_pages() {
                // Cochée, elle y est : l'essai sait voir.
                let (own, bare) = (of(&whole, format, hidden, &[]), of(&without, format, hidden, &[]));
                assert!(own.bytes != bare.bytes, "{case}");
                assert_ne!(told(&own), told(&bare), "{case}");
            }
        }
    }
}

/// Dans les huit formats, masqué : ni nom, ni adresse écrits dans une note, de quelque page qu'elle soit. Le reste du texte est là.
#[test]
fn les_notes_se_masquent_dans_les_huit_formats() {
    let whole = noted((0..3).map(note).collect());
    assert_eq!(Format::ALL.len(), 8);
    for format in Format::ALL {
        // Une image n'a que la page regardée, un tableau n'a pas de notes, et une image PNG ne se lit pas.
        let shown = match format {
            Format::Csv | Format::Png => 0,
            Format::Svg => 1,
            _ => 3,
        };
        let (clear, masked) = (of(&whole, format, NOTHING, &[]), of(&whole, format, BOTH, &[]));
        for (page, word) in WORDS.iter().enumerate() {
            for made in [&clear, &masked] {
                assert_eq!(holds(&made.bytes, word), page < shown, "{format:?} : {word}");
            }
            let address = format!("192.0.2.7{}", page + 1);
            assert_eq!(holds(&clear.bytes, &address), page < shown, "{format:?}");
            assert!(!holds(&masked.bytes, &address), "{format:?} : {address}");
        }
        for name in ["Fennec", "Lyrane", "Quokka"] {
            assert!(!holds(&masked.bytes, name), "{format:?} : {name}");
            for note in masked.session.document().notes() {
                assert!(!note.text.contains(name), "{format:?} : {}", note.text);
            }
        }
        assert!(masked.left.is_empty(), "{format:?} : {:?}", masked.left);
    }
}

/// Un fichier ne dit que les notes n'y sont pas que si c'est vrai : le tableau seulement.
#[test]
fn seul_le_tableau_dit_que_les_notes_n_y_sont_pas() {
    let whole = noted((0..3).map(note).collect());
    for format in Format::ALL {
        let made = of(&whole, format, NOTHING, &[]);
        let lacks = made.lacks.as_ref().map_or("", |lacks| &*lacks.whole);
        let said = format!("{} {lacks}", made.changes.join(" "));
        assert_eq!(
            lacks.contains("notes"),
            format == Format::Csv,
            "{format:?} : {said}"
        );
        for word in ["formes", "flèche", "les notes", "note vide"] {
            assert!(!said.contains(word), "{format:?} : {said}");
        }
    }
}

/// Relues par kyfRev, les notes sont les mêmes : page, sorte, texte, place et largeur. Une sans largeur n'en reçoit pas.
#[test]
fn kyfrev_relit_les_notes_de_chaque_page_a_l_identique() {
    let kinds = [
        NoteKind::Text,
        NoteKind::Note,
        NoteKind::Info,
        NoteKind::Warning,
        NoteKind::Routing,
    ];
    let more = kinds.iter().enumerate().map(|(rank, kind)| Note {
        id: id(&format!("autre {rank}")),
        kind: *kind,
        text: format!("  Réseau   Via\n\n10.8.{rank}.0/16\u{a0}: « & <b> » 交換"),
        size: (rank % 2 == 0).then_some(Extent {
            width: 171.25,
            height: 44.5,
        }),
        ..note(rank % 3)
    });
    let document = noted((0..3).map(note).chain(more).collect());
    let made = of(&document, Format::KyfRev, NOTHING, &[]);
    let read = kyfrev::read_with(&made.bytes, |_| true).unwrap().document;
    assert_eq!(read.notes().len(), document.notes().len());
    for (read, own) in read.notes().iter().zip(document.notes()) {
        assert_eq!(read, own);
    }
}
