//! Les fichiers témoins du format 1. Ils ont été écrits une fois et ne le seront plus : toute version de kyfTopo doit les ouvrir
//! ainsi. Voir `testdata/format/README.md`.

use super::*;
use kyf_format::{Access, Newer, Route, RouteShape};
use kyf_model::*;

const WITNESS: &[u8] = include_bytes!("../../../../testdata/format/format-1.kyftopo");
const PAGES: &[u8] = include_bytes!("../../../../testdata/format/format-1-pages.kyftopo");
const NEWER: &[u8] = include_bytes!("../../../../testdata/format/plus-recent.kyftopo");

fn id(text: impl AsRef<str>) -> ObjectId {
    ObjectId::new(text)
}

/// Le schéma du témoin : chaque champ, et chaque mot de chaque liste.
fn expected() -> (Document, Routes) {
    let kinds = [
        PortKind::Copper,
        PortKind::Fiber,
        PortKind::Radio,
        PortKind::Virtual,
        PortKind::Console,
        PortKind::Storage,
        PortKind::Usb,
        PortKind::Other,
    ];
    let natures = [
        PortNature::Physical,
        PortNature::SubInterface,
        PortNature::Vlan,
        PortNature::Virtual,
        PortNature::Loopback,
    ];
    let roles = [
        PortRole::Access,
        PortRole::Uplink,
        PortRole::Management,
        PortRole::Wan,
        PortRole::Lan,
        PortRole::Storage,
        PortRole::Console,
    ];
    let modes = [PortMode::Access, PortMode::Trunk, PortMode::Hybrid];
    let port = |rank: usize| Interface {
        kind: kinds[rank],
        shared: rank == 2,
        nature: natures[rank % 5],
        role: roles.get(rank).copied(),
        disabled: rank == 3,
        wired_elsewhere: rank == 4,
        speed: Speed::from_mbits(if rank == 0 { 1 } else { 10_000 * rank as u32 }),
        vlans: modes.get(rank).map(|mode| PortVlans {
            mode: *mode,
            untagged: VlanId::new(10),
            tagged: VlanList::parse("20,30-40"),
        }),
        address: (rank == 0).then(|| "192.0.2.1/24".to_owned()),
        ..Interface::new(id(format!("i{rank}")), format!("1/{rank}"))
    };
    let at = |x: f64, y: f64| Position { x, y };
    let sizes = [DeviceSize::Small, DeviceSize::Normal, DeviceSize::Large];
    let mut devices: Vec<Device> = (0..3)
        .map(|rank| Device {
            size: sizes[rank],
            ..Device::new(
                id(format!("d{rank}")),
                "switch",
                format!("SW « {rank} »"),
                at(300.0 * rank as f64, -0.5),
            )
        })
        .collect();
    devices[0].interfaces = (0..8).map(port).collect();
    devices[1].address = Some("2001:db8::1".to_owned());
    devices[1].locked = true;
    let media = [
        Medium::Copper,
        Medium::SingleModeFiber,
        Medium::MultiModeFiber,
        Medium::Dac,
        Medium::Aoc,
        Medium::Radio,
        Medium::Cellular,
        Medium::FibreChannel,
        Medium::Usb,
        Medium::Console,
        Medium::Virtual,
        Medium::Wan,
        Medium::HighAvailability,
        Medium::Custom,
    ];
    let mut links: Vec<Link> = (0..14)
        .map(|rank| {
            Link::new(
                id(format!("l{rank}")),
                id("d0"),
                id(format!("d{}", 1 + rank % 2)),
                media[rank],
            )
        })
        .collect();
    links[0].a.interface = Some(id("i0"));
    links[1].a.interface = Some(id("i1"));
    links[4].waypoints = vec![at(10.0, 20.5), at(-1e5, 1e-7)];
    links[5].landing = Some(Landing::Horizontal(40.0));
    links[6].landing = Some(Landing::Vertical(-12.25));
    links[7].bend = Some(-3.5);
    links[7].shape = Some(CableShape::Curved);
    links[8].shape = Some(CableShape::Straight);
    links[9].shape = Some(CableShape::Angled);
    links[10].style = Some(LineStyle::Dashed);
    links[11].style = Some(LineStyle::Dotted);
    links[12].speed = Speed::from_mbits(2_500);
    links[13].shows_ports = Some(false);
    let shapes = [
        RouteShape::VerticalZ,
        RouteShape::HorizontalZ,
        RouteShape::VerticalL,
        RouteShape::HorizontalL,
    ];
    let route = |rank: usize| Route {
        shape: shapes[rank],
        start: 12.0,
        end: -12.0,
        middle: 0.5 * rank as f64,
        landing: (rank == 3).then_some(80.0),
    };
    let routes = (0..4).map(|rank| (links[rank].id.clone(), route(rank))).collect();
    let aggregate = Aggregate {
        vlans: Some(PortVlans {
            mode: PortMode::Trunk,
            untagged: None,
            tagged: VlanList::parse("1-4094"),
        }),
        ..Aggregate::new(id("p"), id("d0"), "Po1", vec![id("i0"), id("i1")])
    };
    let vlan = |number: u16, color: Option<Color>| Vlan {
        id: id(format!("v{number}")),
        number: VlanId::new(number).unwrap(),
        name: format!("VLAN {number}"),
        color,
    };
    let document = Document::new("Témoin du format 1", devices, links)
        .unwrap()
        .with_aggregates(vec![aggregate])
        .unwrap()
        .with_vlans(vec![vlan(10, Some(Color([0xa3, 0x5a, 0]))), vlan(20, None)])
        .unwrap()
        .with_cabling(Cabling {
            shape: CableShape::Angled,
            combed: true,
        })
        .with_labels(LabelSettings {
            ports: false,
            vlans: VlanLabels::All,
            addresses: false,
            bundle_speeds: true,
            compact: true,
        });
    (document, routes)
}

#[test]
fn le_temoin_du_format_1_s_ouvre_toujours() {
    let opened = kyf_format::read(WITNESS).unwrap();
    let (document, routes) = expected();
    assert_eq!(
        (opened.document.clone(), opened.routes.clone()),
        (document, routes)
    );
    assert_eq!((opened.access.clone(), opened.format), (Access::Write, 1));
    assert_eq!(opened.kept.entries().collect::<Vec<_>>(), ["images/plan.txt"]);
    // Réécrit, il dit la même chose, à la version près de celui qui écrit.
    let again = rewrite(&opened);
    assert_eq!(text_of(&again), text_of(WITNESS));
    assert_eq!(
        entry(&again, "images/plan.txt"),
        entry(WITNESS, "images/plan.txt")
    );
    let manifest = String::from_utf8(entry(&again, "manifest.json")).unwrap();
    assert!(manifest.contains(r#""note":"gardez-moi""#), "{manifest}");
}

/// Le schéma du témoin à plusieurs pages : chaque champ des pages, et chaque façon d'y être.
fn expected_pages() -> (Document, Routes) {
    let at = |x: f64, y: f64| Position { x, y };
    let page = |rank: usize, name: &str| Page {
        id: id(format!("g{rank}")),
        name: name.to_owned(),
    };
    let pages = vec![page(0, "Vue d'ensemble"), page(1, "Étage « 1 »"), page(2, "")];
    let device = |name: &str, place: Position, home: Option<&str>, others: &[(&str, Position)]| {
        let others = others.iter().map(|(page, position)| Presence {
            page: id(page),
            position: *position,
        });
        Device {
            page: home.map(id),
            elsewhere: others.collect(),
            ..Device::new(id(name), "switch", name.to_uppercase(), place)
        }
    };
    let devices = vec![
        device(
            "coeur",
            at(0.0, 0.0),
            None,
            &[("g2", at(-10.5, 1e-7)), ("g1", at(40.0, -60.0))],
        ),
        device("etage", at(300.0, 0.0), Some("g1"), &[("g0", at(200.0, 120.0))]),
        device("salle", at(0.0, 250.0), Some("g2"), &[]),
        device("accueil", at(-300.0, 0.0), Some("g0"), &[]),
    ];
    let link = |name: &str, a: &str, b: &str, home: Option<&str>| Link {
        page: home.map(id),
        ..Link::new(id(name), id(a), id(b), Medium::Copper)
    };
    let trace = |page: &str| Trace {
        page: id(page),
        waypoints: Vec::new(),
        landing: None,
        bend: None,
    };
    let mut links = vec![
        link("l0", "coeur", "etage", None),
        link("l1", "coeur", "etage", Some("g1")),
        link("l2", "coeur", "etage", Some("g1")),
        link("l3", "coeur", "etage", None),
        link("l4", "coeur", "salle", Some("g2")),
        link("l5", "accueil", "salle", None),
    ];
    links[0].waypoints = vec![at(100.0, 0.0)];
    links[0].elsewhere = vec![Trace {
        waypoints: vec![at(60.0, 20.5), at(-1e5, 1e-7)],
        landing: Some(Landing::Vertical(12.5)),
        bend: Some(-3.5),
        ..trace("g1")
    }];
    links[1].landing = Some(Landing::Horizontal(40.0));
    links[1].elsewhere = vec![Trace {
        landing: Some(Landing::Horizontal(-8.0)),
        ..trace("g0")
    }];
    links[2].bend = Some(2.0);
    links[2].elsewhere = vec![Trace {
        bend: Some(7.0),
        ..trace("g0")
    }];
    let document = Document::paged("Témoin du format 1, avec des pages", pages, devices, links).unwrap();
    let route = |middle: f64| Route {
        shape: RouteShape::VerticalZ,
        start: 12.0,
        end: 0.0,
        middle,
        landing: None,
    };
    let mut routes = Routes::new();
    // À côté d'une courbure, seule sur une autre page, et sur la page du câble.
    routes.set(0, id("l2"), route(1.0));
    routes.set(1, id("l3"), route(2.0));
    routes.set(2, id("l4"), route(3.0));
    (document, routes)
}

#[test]
fn le_temoin_a_plusieurs_pages_s_ouvre_toujours() {
    let opened = kyf_format::read(PAGES).unwrap();
    let (document, routes) = expected_pages();
    assert_eq!((&opened.document, &opened.routes), (&document, &routes));
    assert_eq!((opened.access.clone(), opened.format), (Access::Write, 1));
    // Écrit avant que chaque objet ne dise sa page, il la gagne en se réécrivant, et rien d'autre ne change.
    let again = rewrite(&opened);
    let text = text_of(&again);
    assert_ne!(text, text_of(PAGES));
    let is_said = |line: &str| line.contains(r#""at":"#) || line.contains(r#""a":"#);
    let mut lines = text
        .lines()
        .zip(text_of(PAGES).lines().map(str::to_owned).collect::<Vec<_>>());
    assert!(lines.all(|(new, old)| {
        let own = new.replacen(r#""page":"g0","#, "", 1);
        let last = new.replacen(r#","page":"g0""#, "", 1);
        (new == old || own == old || last == old) && (!is_said(new) || new.contains(r#","page":"g"#))
    }));
    assert_eq!(text.lines().count(), text_of(PAGES).lines().count());
    assert_eq!(kyf_format::read(&again).unwrap(), said(&opened));
    for kept in [
        r#""background":"grille""#,
        r#""angle":90"#,
        r#""landing":{"diagonal":3}"#,
        r#""gauge":[1,2]"#,
    ] {
        assert!(text.contains(kept), "{kept}");
    }
    let manifest = String::from_utf8(entry(&again, "manifest.json")).unwrap();
    assert!(manifest.contains(r#""requires":["pages"]"#), "{manifest}");
}

#[test]
fn le_temoin_plus_recent_se_regarde_sans_se_modifier() {
    let opened = kyf_format::read(NEWER).unwrap();
    assert_eq!(opened.access, Access::Newer(Newer::Format(2)));
    assert_eq!(opened.document.devices().len(), 2);
}

#[test]
fn les_exemples_de_la_documentation_s_ouvrent() {
    let page = include_str!("../../../../docs/format/README.md").replace("\r\n", "\n");
    let mut examples = page
        .split("```json\n")
        .skip(1)
        .map(|rest| rest.split("```").next().unwrap());
    let (manifest, document) = (examples.next().unwrap(), examples.next().unwrap());
    let opened = kyf_format::read(&file(manifest, document, &[])).unwrap();
    assert_eq!((opened.document.links().len(), opened.routes.len()), (1, 1));
    assert!(opened.kept.is_empty());

    let (manifest, document) = (examples.next().unwrap(), examples.next().unwrap());
    let opened = kyf_format::read(&file(manifest, document, &[])).unwrap();
    assert_eq!(opened.access, Access::Write);
    let document = &opened.document;
    assert_eq!(document.pages().len(), 2);
    assert_eq!(document.links()[0].elsewhere.len(), 1);
    assert!(document.shows(&document.links()[0], 1) && opened.kept.is_empty());
    assert!(examples.next().is_none());
}
