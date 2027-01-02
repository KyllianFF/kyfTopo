//! Plusieurs pages, et ce que la Revue a ajouté : le VLAN voix des étiquettes, et les points que l'on ignore.

use super::*;
use crate::review::{ignored, review};
use kyf_exchange::kyfrev;
use kyf_model::{Ignored, Page};

const PAGES: [&str; 3] = ["Accueil", "Étage", "Coffre"];

fn device(name: &str, page: usize, x: f64, vlans: Option<PortVlans>) -> Device {
    Device {
        page: Some(id(PAGES[page])),
        interfaces: vec![Interface {
            vlans,
            ..Interface::new(id("i1"), "Gi1/0/1")
        }],
        ..Device::new(id(name), "switch", name, Position { x, y: 0.0 })
    }
}

fn link(name: &str, a: &str, b: &str) -> Link {
    let end = |device: &str| End {
        device: id(device),
        interface: Some(id("i1")),
    };
    Link::new(id(name), end(a), end(b), Medium::Copper)
}

fn paged(devices: Vec<Device>, links: Vec<Link>) -> Document {
    let pages = PAGES.map(|name| Page {
        id: id(name),
        name: name.to_owned(),
    });
    let labels = LabelSettings {
        vlans: VlanLabels::Modes,
        compact: false,
        ..telling().labels()
    };
    let made = Document::paged("Agence", pages.into(), devices, links).unwrap();
    made.with_labels(labels)
}

fn voice(number: u16) -> Option<PortVlans> {
    Some(PortVlans {
        untagged: VlanId::new(10),
        voice: VlanId::new(number),
        ..PortVlans::default()
    })
}

fn of(document: &Document, wish: Wish) -> Made {
    make(&subject(document.clone()), wish).unwrap_or_else(|why| panic!("{why:?}"))
}

fn without(format: Format, hidden: Hidden, apart: &[usize]) -> Wish {
    let mut wish = wish(format, hidden);
    wish.sheets.apart = apart.iter().copied().collect();
    wish
}

/// Ce que ce fichier dit des VLAN voix : qu'ils n'y sont pas, puis qu'ils ne sont que dans les étiquettes.
fn says(made: &Made) -> (bool, bool) {
    let has = |text: &str| made.changes.iter().filter(|line| *line == text).count();
    let (none, only) = (has(texts::NO_VOICE), has(texts::VOICE_ON_PLAN));
    assert!(none + only < 2, "{:?}", made.changes);
    (none > 0, only > 0)
}

/// « Accueil » écrit « voix 30 » près de son câble. « Étage » a un port de voix que rien ne relie, donc que rien ne montre. « Coffre » n'en
/// a pas.
fn voices() -> Document {
    paged(
        vec![
            device("SW-Accueil", 0, 0.0, voice(30)),
            device("Poste-Accueil", 0, 400.0, None),
            device("SW-Étage", 1, 0.0, voice(40)),
            device("SW-Coffre", 2, 0.0, None),
        ],
        vec![Link {
            page: Some(id(PAGES[0])),
            ..link("l1", "SW-Accueil", "Poste-Accueil")
        }],
    )
}

/// La phrase suit ce que les pages cochées écrivent vraiment, masque ou pas. Une page décochée n'en fait rien dire.
#[test]
fn la_voix_se_dit_d_apres_les_pages_cochees() {
    let document = voices();
    for hidden in [NOTHING, NAMES, BOTH] {
        for format in [Format::DrawIo, Format::Visio] {
            for (apart, expected) in [
                (&[][..], (false, true)),
                (&[1], (false, true)),
                (&[0], (true, false)),
                (&[0, 1], (false, false)),
            ] {
                let made = of(&document, without(format, hidden, apart));
                let case = format!("{format:?} {hidden:?} sans {apart:?} : {:?}", made.changes);
                assert_eq!(says(&made), expected, "{case}");
                let all = all_of(&made.bytes);
                let has = |text: &str| all.iter().any(|own| own.contains(text));
                assert_eq!(has("voix 30"), expected.1, "{case}");
                assert!(!has("voix 40"), "{case}");
            }
        }
        // Un PDF montre le plan tel quel, et kyfRev porte ces VLAN : aucun n'a de perte à en dire.
        for apart in [&[][..], &[0], &[0, 1]] {
            let made = of(&document, without(Format::Pdf, hidden, apart));
            assert!(!made.changes.iter().any(|line| line.contains("voix")));
            let made = of(&document, without(Format::KyfRev, hidden, apart));
            assert!(!made.changes.iter().any(|line| line.contains("voix")));
            let read = kyfrev::read_with(&made.bytes, |_| true).unwrap();
            let ports = read.document.devices().iter().flat_map(|own| &own.interfaces);
            let found = ports.filter_map(|port| port.vlans.as_ref()?.voice);
            let found: Vec<u16> = found.map(VlanId::number).collect();
            assert_eq!(found, [30, 40], "{hidden:?}");
        }
    }
}

/// Un renvoi porte aussi l'étiquette de son câble : ce qu'elle dit de la voix est dans le fichier.
#[test]
fn la_voix_d_un_renvoi_compte_aussi() {
    let mut devices = voices().devices().to_vec();
    devices[2].interfaces[0].vlans = None;
    let document = paged(devices, vec![link("l1", "SW-Accueil", "SW-Étage")]);
    for format in [Format::DrawIo, Format::Visio] {
        for apart in [&[][..], &[1], &[1, 2]] {
            let made = of(&document, without(format, NOTHING, apart));
            let is_written = all_of(&made.bytes).iter().any(|own| own.contains("voix 30"));
            assert!(is_written, "{format:?} sans {apart:?}");
            assert_eq!(says(&made), (false, true), "{format:?} : {:?}", made.changes);
        }
    }
}

/// Deux adresses en double, chacune sur sa page et ignorée, et les deux lignes que le fichier en garde.
fn silenced() -> (Document, Vec<Ignored>) {
    let twin = |name: &str, page: usize, x: f64, address: &str| Device {
        address: Some(address.to_owned()),
        details: noted(DeviceDetails {
            serial: format!("SN-{name}"),
            ..DeviceDetails::default()
        }),
        ..device(name, page, x, None)
    };
    let devices = vec![
        twin("SW-Lyrane", 0, 0.0, "192.0.2.7/24"),
        twin("SW-Quokka", 0, 400.0, "192.0.2.7/24"),
        twin("SW-Fennec", 2, 0.0, "192.0.2.9/24"),
        twin("SW-Zorille", 2, 400.0, "192.0.2.9/24"),
    ];
    let mut session = Session::new(paged(devices, Vec::new()));
    for _ in 0..2 {
        let plan = Arc::new(session.document().clone());
        let found = review(&plan).sorted_out(&plan).unwrap_or_else(|| review(&plan));
        let first = found.findings.first().unwrap();
        session.play(&ignored::ignore(&plan, first)).unwrap();
    }
    let all = session.document().ignored().to_vec();
    assert_eq!(all.len(), 2);
    (session.document().clone(), all)
}

const ALL: [Format; 8] = [
    Format::Kyftopo,
    Format::KyfRev,
    Format::DrawIo,
    Format::Visio,
    Format::Svg,
    Format::Png,
    Format::Pdf,
    Format::Csv,
];

/// Un point ignoré n'est que dans notre fichier, entier. Masqué, ou pour un autre programme, rien n'en sort : ni sa règle, ni son
/// empreinte, et aucun nom de page décochée avec lui.
#[test]
fn un_point_ignore_ne_sort_que_dans_notre_fichier() {
    let (document, all) = silenced();
    for format in ALL {
        for (hidden, hides_numbers) in [
            (NOTHING, false),
            (NAMES, false),
            (ADDRESSES, false),
            (BOTH, true),
            (NOTHING, true),
        ] {
            let wish = Wish {
                hides_numbers,
                ..without(format, hidden, if format.has_pages() { &[2] } else { &[] })
            };
            let is_masked = wish.hides();
            let made = of(&document, wish);
            let mut told = all_of(&made.bytes);
            told.push(format!("{:?} {} {:?}", made.changes, made.stays_whole, made.left));
            let case = format!("{format:?} {hidden:?} {hides_numbers}");
            for own in &all {
                let print = own.rule.split_once(':').unwrap().1;
                let is_there = told.iter().any(|text| text.contains(print));
                assert_eq!(is_there, format == Format::Kyftopo && !is_masked, "{case}");
            }
            if format == Format::Kyftopo {
                let read = kyf_format::read(&made.bytes).unwrap().document;
                assert_eq!(read.ignored().len(), if is_masked { 0 } else { 2 }, "{case}");
            } else {
                assert!(!told.iter().any(|text| text.contains("adresse:")), "{case}");
            }
            if format.has_pages() {
                assert!(!told.iter().any(|text| text.contains("Fennec")), "{case}");
            }
        }
    }
}

/// kyfRev n'a pas les points ignorés : leur nombre se dit, sans ceux dont l'objet n'est plus là, que rien ne montre ici non plus.
#[test]
fn kyfrev_dit_combien_de_points_ignores_il_perd() {
    let (document, all) = silenced();
    let said = |document: &Document, hidden| {
        let made = of(document, wish(Format::KyfRev, hidden));
        let mut lines = made.changes.iter().filter(|line| line.contains("Revue"));
        let line = lines.next().cloned();
        assert!(lines.next().is_none(), "{:?}", made.changes);
        line
    };
    let two = "2 points ignorés de la Revue n'y sont pas";
    for hidden in [NOTHING, BOTH] {
        assert_eq!(said(&document, hidden).as_deref(), Some(two), "{hidden:?}");
    }
    let some = |count: usize| {
        let devices = document.devices()[..count].to_vec();
        paged(devices, Vec::new()).with_ignored(all.clone()).unwrap()
    };
    let one = "1 point ignoré de la Revue n'y est pas";
    assert_eq!(said(&some(3), NOTHING).as_deref(), Some(one));
    assert_eq!(said(&some(1), NOTHING), None);
}
