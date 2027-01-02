//! Plusieurs pages dans un même fichier.

use super::*;
use crate::to_drawio::tests::sheets::{LOOK, Ready, odd};
use crate::to_kyfrev::tests::agency;
use kyf_model::{End, Page, Position, Presence};

fn check_sheets(name: &str, document: &Document, ranks: &[usize]) -> Export {
    let ready = Ready::of(document, ranks);
    let sheets = ready.sheets();
    let export = write_pages(&sheets, LOOK).unwrap();
    check_syntax(name, &export.bytes);
    let import = visio::read(&export.bytes).unwrap();
    let pages = import.split();
    assert_eq!(pages.len(), sheets.len(), "{name}");
    for (sheet, page) in sheets.iter().zip(&pages) {
        let alone = write_pages(&[*sheet], LOOK).unwrap();
        if sheet.document.devices().is_empty() {
            assert!(page.document.devices().is_empty(), "{name}");
            continue;
        }
        check_read(name, sheet.document, &LOOK.options(), &alone.report, page, true);
        assert!(page.report.unsure().is_empty(), "{name}");
        // Le lien d'un renvoi est le nôtre : il ne passe pas pour un ajout.
        assert_eq!(page.report.count(Reason::Hyperlink), 0, "{name}");
    }
    export
}

#[test]
fn chaque_page_se_relit_comme_a_l_ecran() {
    let report = check_sheets("agence", &agency(), &[0, 1, 2]).report;
    assert_eq!((report.shown.devices, report.shown.links), (4, 3));
    assert_eq!(
        (report.count(Loss::SharedDevice), report.count(Loss::Exit)),
        (1, 1)
    );
    assert_eq!((report.count(Loss::Title), report.count(Loss::TitleOff)), (0, 1));
    check_sheets("signes", &odd(), &[0, 1, 2]);
}

fn page_names(files: &BTreeMap<String, String>) -> Vec<String> {
    let xml = roxmltree::Document::parse(&files["visio/pages/pages.xml"]).unwrap();
    let pages = xml.descendants().filter(|node| node.has_tag_name("Page"));
    pages
        .map(|page| page.attribute("Name").unwrap().to_owned())
        .collect()
}

/// Visio ne connaît une page que par son nom : ils sont courts, tous différents, et chaque lien en cite un.
#[test]
fn un_renvoi_mene_a_sa_page_par_son_nom() {
    let ready = Ready::of(&odd(), &[0, 1, 2]);
    let export = write_pages(&ready.sheets(), LOOK).unwrap();
    let files = files(&export.bytes);
    let names = page_names(&files);
    assert_eq!(
        names,
        [
            "A & \"B\" <c>",
            "a & \"b\" <C> (2)",
            "Une page dont le nom est vraime"
        ]
    );
    assert_eq!(export.report.count(Loss::PageName), 2);
    let mut targets = Vec::new();
    for rank in 1..=3 {
        let xml = roxmltree::Document::parse(&files[&format!("visio/pages/page{rank}.xml")]).unwrap();
        let links = xml
            .descendants()
            .filter(|node| node.attribute("N") == Some("SubAddress"));
        targets.extend(links.map(|node| node.attribute("V").unwrap().to_owned()));
    }
    assert!(
        targets.len() >= 6 && targets.iter().all(|target| names.contains(target)),
        "{targets:?}"
    );
    let one = Ready::of(&odd(), &[2]);
    let export = write_pages(&one.sheets(), LOOK).unwrap();
    assert!(!self::files(&export.bytes)["visio/pages/page1.xml"].contains("SubAddress"));
    assert!(export.report.count(Loss::DeadExit) > 0);
}

/// Un lien que quelqu'un pose à côté du nôtre se compte encore.
#[test]
fn un_lien_ajoute_sur_un_renvoi_se_dit() {
    let ready = Ready::of(&odd(), &[0, 1, 2]);
    let bytes = write_pages(&ready.sheets(), LOOK).unwrap().bytes;
    let mut files: Vec<(String, String)> = files(&bytes).into_iter().collect();
    for (name, text) in &mut files {
        if name == "visio/pages/page1.xml" {
            *text = text.replacen(
                "<Section N=\"Hyperlink\">",
                "<Section N=\"Hyperlink\"><Row N=\"Row_1\"><Cell N=\"Address\" V=\"https://exemple.test\"/></Row>",
                1,
            );
        }
    }
    let import = visio::read(&zip::pack(&files).unwrap()).unwrap();
    assert_eq!(import.pages[0].report.count(Reason::Hyperlink), 1);
}

#[test]
fn une_page_seule_a_les_memes_octets() {
    for (name, document) in samples() {
        let layout = kyf_layout::layout(&document);
        let sheet = Sheet {
            document: &document,
            layout: &layout,
            id: &id("p1"),
            name: document.title(),
        };
        let pages = write_pages(&[sheet], LOOK).unwrap();
        assert_eq!(
            export(&document, &Options::default()).bytes,
            pages.bytes,
            "{name}"
        );
    }
}

/// Un câble en tirets dont les deux bouts sont sur deux pages s'y dessine deux fois, et ne compte qu'une fois.
#[test]
fn un_cable_en_tirets_sur_deux_pages_compte_une_fois() {
    let pages = ["p1", "p2"].map(|own| Page {
        id: id(own),
        name: own.to_owned(),
    });
    let device = |name: &str, x: f64| Device {
        page: Some(id("p1")),
        elsewhere: vec![Presence {
            page: id("p2"),
            position: Position { x, y: 0.0 },
        }],
        ..Device::new(id(name), "switch", name, Position { x, y: 0.0 })
    };
    let radio = |own: &str| Link::new(id(own), End::from(id("A")), End::from(id("B")), Medium::Radio);
    let devices = vec![device("A", 0.0), device("B", 400.0)];
    let links = vec![radio("l1"), radio("l2")];
    let document = Document::paged("", pages.into(), devices, links).unwrap();
    for (ranks, wanted) in [(&[0][..], 2), (&[0, 1], 2)] {
        let ready = Ready::of(&document, ranks);
        let report = write_pages(&ready.sheets(), LOOK).unwrap().report;
        assert_eq!(report.count(Loss::Dash), wanted, "{ranks:?}");
    }
}

/// Chaque page a ses deux zones, à leur place, sous le renvoi et l'équipement.
#[test]
fn chaque_page_a_ses_zones_dessous_et_dans_l_ordre() {
    use crate::to_drawio::tests::areas::{check_order, zoned_pages};
    let document = zoned_pages();
    let ready = Ready::of(&document, &[0, 1, 2]);
    let files = files(&write_pages(&ready.sheets(), LOOK).unwrap().bytes);
    let marks = [
        ("V=\"zone\"", 'z'),
        ("V=\"titre\"", 't'),
        ("V=\"renvoi\"", 'r'),
        ("Master=\"", 'd'),
        // Le trait du renvoi.
        ("N=\"BeginX\"", 'l'),
    ];
    for (rank, expected) in ["zzlttdr", "zzlttdr", "zzttd"].into_iter().enumerate() {
        let body = &files[&format!("visio/pages/page{}.xml", rank + 1)];
        check_order(&format!("p{}", rank + 1), body, &marks, expected);
        let xml = roxmltree::Document::parse(body).unwrap();
        let frames = xml.descendants().filter(|node| {
            let is_mark = |own: Xml| own.attribute("V") == Some("zone");
            node.has_tag_name("Shape") && node.descendants().any(is_mark)
        });
        let frames: Vec<Xml> = frames.collect();
        let device = xml
            .descendants()
            .find(|node| node.attribute("Master").is_some())
            .unwrap();
        for name in ["PinX", "PinY"] {
            // Ces zones et cet équipement ont le même centre.
            let centre = value(device, name).unwrap();
            assert!(
                frames
                    .iter()
                    .all(|own| (value(*own, name).unwrap() - centre).abs() < 1e-6),
                "{name}"
            );
        }
        let wide: Vec<f64> = frames.iter().map(|own| value(*own, "Width").unwrap()).collect();
        assert!((wide[0] / wide[1] - 7.0 / 3.0).abs() < 1e-6, "{wide:?}");
    }
}
