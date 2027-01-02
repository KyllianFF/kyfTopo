//! Les textes et les notes, dans draw.io et Visio : au-dessus des câbles, à leur place, et dits à la relecture.

use super::*;
use crate::{to_visio, visio};
use kyf_model::{Extent, Note, NoteKind};
use kyf_scene::theme::Theme;

/// Les deux équipements et leur câble, un texte et trois notes, puis une flèche, qui ne se dessine pas encore.
pub(crate) fn noted() -> Document {
    let note = |name: &str, kind, text: &str, y| Note {
        size: Some(Extent {
            width: 300.0,
            height: 40.0,
        }),
        ..Note::new(id(&format!("Note-{name}")), kind, text, Position { x: 100.0, y })
    };
    let notes = vec![
        note("a", NoteKind::Text, "Site <b>nord</b> & co", -200.0),
        note("b", NoteKind::Info, "Une\n\nTrois", -20.0),
        note("c", NoteKind::Warning, "Ne pas couper", 100.0),
        note(
            "d",
            NoteKind::Routing,
            "Réseau       Via\n10.8.0.0/16  192.0.2.1",
            200.0,
        ),
        Note {
            tip: Some(at(50.0)),
            ..note("e", NoteKind::Arrow, "vers", 0.0)
        },
    ];
    let devices = [("a", 0.0), ("b", 500.0)].map(|(name, x)| Device::new(id(name), "switch", name, at(x)));
    let link = Link::new(id("l"), id("a"), id("b"), Medium::Copper);
    Document::new("Notes", devices.to_vec(), vec![link])
        .unwrap()
        .with_notes(notes)
        .unwrap()
}

fn visio_of(document: &Document) -> Vec<u8> {
    let layout = kyf_layout::layout(document);
    to_visio::write(document, &layout, &Options::default())
        .unwrap()
        .bytes
}

#[test]
fn les_notes_sont_au_dessus_des_cables_et_gardent_leur_texte_dans_draw_io() {
    let text = export(&noted(), &Options::default()).text;
    check_syntax("notes", &text);
    let xml = roxmltree::Document::parse(&text).unwrap();
    let objects = xml.descendants().filter(|node| node.has_tag_name("object"));
    let own: Vec<_> = objects
        .filter(|node| node.attribute("decor") == Some("note"))
        .collect();
    let labels: Vec<&str> = own.iter().filter_map(|node| node.attribute("label")).collect();
    assert_eq!(
        labels,
        [
            "Site &lt;b&gt;nord&lt;/b&gt; &amp; co",
            "Une<br><br>Trois",
            "Ne pas couper",
            "Réseau&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp; Via<br>10.8.0.0/16&nbsp; 192.0.2.1",
        ]
    );
    let style = |rank: usize| {
        own[rank]
            .first_element_child()
            .unwrap()
            .attribute("style")
            .unwrap()
    };
    assert!(
        style(0).contains("strokeColor=none;fillColor=none;"),
        "{}",
        style(0)
    );
    assert!(style(3).contains("fontFamily=monospace;"), "{}", style(3));
    // Une autre police ne coupe pas une route en deux.
    assert!(style(3).contains("whiteSpace=nowrap;") && style(1).contains("whiteSpace=wrap;"));
    let warning = xml::Color(Theme::Light.color(kyf_scene::Token::Warning)).to_string();
    assert!(
        style(2).contains(&format!("strokeColor={warning};")),
        "{}",
        style(2)
    );
    let place = own[1].descendants().find(|node| node.has_tag_name("mxGeometry"));
    let value = |name: &str| place.unwrap().attribute(name).unwrap();
    assert_eq!(["x", "y", "width"].map(value), ["100", "-20", "300"]);
    // Le signe de chaque note tient à elle : la déplacer l'emmène.
    for rank in [2, 3, 4] {
        assert!(text.contains(&format!("parent=\"n{rank}\"")), "{rank}");
    }
    assert!(text.find("edge=\"1\"") < text.find("id=\"n1\""));
    assert!(text.find("id=\"n4\"") < text.find("id=\"d1\""));
    assert!(!text.contains("vers"), "une flèche ne s'écrit pas");
}

#[test]
fn les_notes_relues_ne_sont_pas_des_equipements_et_cela_se_dit() {
    use drawio::Reason::{CableColor, FreeText, KyfrevExtra};
    let document = noted();
    let text = export(&document, &Options::default()).text;
    let bytes = visio_of(&document);
    for page in [read_back(&text), visio::read(&bytes).unwrap().split().remove(0)] {
        assert_eq!(page.document.devices().len(), 2);
        assert_eq!(page.document.links().len(), 1);
        let notes = page.report.notes();
        let free = notes.iter().find(|note| note.reason == FreeText).unwrap();
        assert_eq!(free.count, 4, "{notes:?}");
        assert!(
            free.items.iter().any(|item| item.text.contains("Ne pas couper")),
            "{free:?}"
        );
        assert!(
            notes
                .iter()
                .all(|note| [FreeText, KyfrevExtra, CableColor].contains(&note.reason)),
            "{notes:?}"
        );
    }
}

/// Chaque page a sa note et aucune autre, à la même distance de son équipement qu'à l'écran. La place change d'une page à l'autre.
#[test]
fn chaque_page_a_sa_note_a_sa_place() {
    use drawio::Reason::FreeText;
    let pages = ["p1", "p2", "p3"];
    let places = [(120.0, -260.0), (-340.0, 180.0), (260.0, 320.0)];
    let notes = pages.iter().zip(places).map(|(page, (x, y))| Note {
        page: Some(id(page)),
        ..Note::new(
            id(&format!("note-{page}")),
            NoteKind::Info,
            format!("Note de {page}"),
            Position { x, y },
        )
    });
    let document = areas::zoned_pages().with_notes(notes.collect()).unwrap();
    for ranks in [&[0, 1, 2][..], &[0, 2], &[1]] {
        let ready = sheets::Ready::of(&document, ranks);
        let text = write_pages(&ready.sheets(), sheets::LOOK).unwrap().text;
        let bytes = to_visio::write_pages(&ready.sheets(), sheets::LOOK)
            .unwrap()
            .bytes;
        for import in [
            drawio::read(text.as_bytes()).unwrap(),
            visio::read(&bytes).unwrap(),
        ] {
            let read = import.split();
            assert_eq!(read.len(), ranks.len());
            for (page, rank) in read.iter().zip(ranks) {
                let free = page.report.notes().iter().filter(|note| note.reason == FreeText);
                let free: Vec<_> = free.flat_map(|note| &note.items).collect();
                let [own] = free[..] else {
                    panic!("{ranks:?} : {free:?}")
                };
                assert_eq!(own.text, format!("Note de {}", pages[*rank]));
                let (corner, device) = (own.area.unwrap().corner, page.document.devices()[0].position);
                // L'équipement est au centre du plan.
                let (x, y) = (corner.x - device.x, corner.y - device.y);
                let (left, top) = places[*rank];
                assert!(
                    (x - left).abs() < 0.01 && (y - top).abs() < 0.01,
                    "{rank} : {x} {y}"
                );
            }
        }
    }
}

/// Masquer ne perd pas les notes, et ce qui y reste en clair se compte.
#[test]
fn le_texte_d_une_note_est_cherche_comme_les_autres() {
    let options = Options {
        hide_addresses: true,
        ..Options::default()
    };
    let export = export(&noted(), &options);
    assert_eq!(
        export.report.leaks.count(Place::NoteText),
        1,
        "{:?}",
        export.report.leaks
    );
    assert!(export.text.contains("Ne pas couper"));
}

/// Dans Visio, chaque forme demande plus de lignes : au-delà de quelques milliers, le fichier est refusé, et cela se dit.
#[test]
fn des_milliers_de_notes_s_ecrivent() {
    let many = |count: i32| {
        let notes = (0..count).map(note_of);
        let document = Document::new("", Vec::new(), Vec::new()).unwrap();
        document.with_notes(notes.collect()).unwrap()
    };
    let text = export(&many(5_000), &Options::default()).text;
    assert!(text.contains("Note 4999"));
    assert!(!visio_of(&many(3_000)).is_empty());
    let layout = kyf_layout::layout(&many(5_000));
    assert!(to_visio::write(&many(5_000), &layout, &Options::default()).is_err());
}

fn note_of(rank: i32) -> Note {
    let place = Position {
        x: f64::from(rank % 50) * 260.0,
        y: f64::from(rank / 50) * 60.0,
    };
    Note::new(
        id(&format!("n{rank}")),
        NoteKind::Info,
        format!("Note {rank}"),
        place,
    )
}
