//! Les fichiers témoins du format 1. Ils ont été écrits une fois et ne le seront plus : toute version de kyfTopo doit les ouvrir
//! ainsi. Voir `testdata/format/README.md`.

use super::*;
use kyf_format::{Access, Newer, Route, RouteShape};
use kyf_model::*;

const WITNESS: &[u8] = include_bytes!("../../../../testdata/format/format-1.kyftopo");
const PAGES: &[u8] = include_bytes!("../../../../testdata/format/format-1-pages.kyftopo");
const ZONES: &[u8] = include_bytes!("../../../../testdata/format/format-1-zones.kyftopo");
const DETAILS: &[u8] = include_bytes!("../../../../testdata/format/format-1-details.kyftopo");
const NETWORK: &[u8] = include_bytes!("../../../../testdata/format/format-1-reseau-a-venir.kyftopo");
const TUNNEL: &[u8] = include_bytes!("../../../../testdata/format/format-1-tunnel-a-venir.kyftopo");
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
            voice: None,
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
            voice: None,
        }),
        ..Aggregate::new(id("p"), id("d0"), "Po1", vec![id("i0"), id("i1")])
    };
    let vlan = |number: u16, color: Option<Color>| Vlan {
        id: id(format!("v{number}")),
        number: VlanId::new(number).unwrap(),
        name: format!("VLAN {number}"),
        color,
        details: None,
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

/// L'image du témoin des zones.
const DRAWING: &str = "images/6b81b5c2ee7fbd0972203ef991fbdc9df0a2f2fbbb92e1464d9d49115153c8bc.png";

/// Le schéma du témoin des zones : chaque champ des zones, des notes et des relations, et chaque mot de leurs listes.
fn expected_zones() -> Document {
    let at = |x: f64, y: f64| Position { x, y };
    let home = |is_second: bool| Some(id(if is_second { "g1" } else { "g0" }));
    let page = |name: &str, title: &str| Page {
        id: id(name),
        name: title.to_owned(),
    };
    let device = |name: &str, place: Position, other: Position| Device {
        page: home(false),
        elsewhere: vec![Presence {
            page: id("g1"),
            position: other,
        }],
        ..Device::new(
            id(name),
            if name == "srv" { "serveur" } else { name },
            name.to_uppercase(),
            place,
        )
    };
    let mut devices = vec![
        device("srv", at(0.0, 0.0), at(30.0, 40.0)),
        device("nas", at(200.0, 0.0), at(90.0, 40.0)),
    ];
    devices[0].group = Some(id("lot"));

    let side = |width: f64, height: f64| Extent { width, height };
    let area = |rank: usize| Area {
        page: home(rank == 1),
        kind: random::AREAS[rank],
        name: format!("Zone « {rank} »"),
        ..Area::new(
            id(format!("z{rank}")),
            at(100.0 * rank as f64, -0.5),
            side(400.5, 1.0 + rank as f64),
        )
    };
    let mut areas: Vec<Area> = (0..5).map(area).collect();
    areas[2].shape = AreaShape::Rounded;
    (areas[3].color, areas[3].locked) = (Some(Color([0xa3, 0x5a, 0])), true);
    (areas[4].name, areas[4].group) = (String::new(), Some(id("lot")));
    areas.push(Area {
        page: home(true),
        ..Area::new(id("z5"), at(0.0, 0.0), side(1.0, MAX_SIDE))
    });

    let note = |rank: usize| {
        let text = if rank < 5 {
            format!("Ligne 1\nligne {rank}")
        } else {
            String::new()
        };
        Note {
            page: home(rank == 2),
            size: (5..9).contains(&rank).then(|| side(120.0, 60.5)),
            ..Note::new(
                id(format!("n{rank}")),
                random::NOTES[rank],
                text,
                at(10.0 * rank as f64, 20.25),
            )
        }
    };
    let mut notes: Vec<Note> = (0..11).map(note).collect();
    notes[3].group = Some(id("lot"));
    notes[6].color = Some(Color([0, 0x4b, 0x7c]));
    notes[7].angle = -12.5;
    notes[9].tip = Some(at(-50.0, 1e-7));
    notes[10].image = ImageName::parse(DRAWING);
    let missing = ImageName {
        hash: [0x0f; 32],
        kind: ImageKind::Jpeg,
    };
    // La dernière a des mots que cette version ne connaît pas.
    for (rank, kind, image) in [
        (11, NoteKind::Image, Some(missing)),
        (12, NoteKind::default(), None),
    ] {
        notes.push(Note {
            page: home(false),
            image,
            ..Note::new(id(format!("n{rank}")), kind, "", at(0.0, 0.0))
        });
    }

    let states = [Status::Active, Status::Planned, Status::Maintenance, Status::Down];
    let relation = |rank: usize| {
        let (a, b) = match rank {
            12 => ("nas", "nas"),
            _ if rank % 2 == 1 && rank < 13 => ("srv", "nas"),
            _ => ("nas", "srv"),
        };
        let kind = random::RELATIONS[..13].get(rank).copied().unwrap_or_default();
        Relation {
            page: home(rank == 1),
            status: states.get(rank).copied().unwrap_or_default(),
            ..Relation::new(id(format!("r{rank}")), kind, id(a), id(b))
        }
    };
    let mut relations: Vec<Relation> = (0..14).map(relation).collect();
    for (rank, relation) in relations.iter_mut().take(2).enumerate() {
        relation.name = format!("Lien {rank}");
    }
    for relation in &mut relations[1..3] {
        relation.waypoints = vec![at(10.0, 20.5), at(-1e5, 1e-7)];
    }
    let course = |page: &str, x: f64, y: f64| Course {
        page: id(page),
        waypoints: vec![at(x, y)],
    };
    relations[1].elsewhere = vec![course("g0", 5.0, 5.0)];
    relations[3].elsewhere = vec![course("g1", 7.0, 8.0)];

    let pages = vec![page("g0", "Salle"), page("g1", "Étage")];
    Document::paged("Témoin du format 1, avec des zones", pages, devices, vec![])
        .and_then(|document| document.with_areas(areas))
        .and_then(|document| document.with_notes(notes))
        .and_then(|document| document.with_relations(relations))
        .unwrap()
}

#[test]
fn le_temoin_des_zones_s_ouvre_toujours() {
    let opened = kyf_format::read(ZONES).unwrap();
    assert_eq!(opened.document, expected_zones());
    assert_eq!((opened.access.clone(), opened.format), (Access::Write, 1));
    let again = rewrite(&opened);
    // L'inconnu compris : champs, mots, et le nom d'une image d'une autre sorte.
    assert_eq!(text_of(&again), text_of(ZONES));
    assert_eq!(kyf_format::read(&again).unwrap(), opened);
    assert_eq!(opened.kept.entries().collect::<Vec<_>>(), ["images/croquis.webp"]);
    for name in ["images/croquis.webp", DRAWING] {
        assert_eq!(entry(&again, name), entry(ZONES, name));
    }
    let manifest = String::from_utf8(entry(&again, "manifest.json")).unwrap();
    assert!(
        manifest.contains(r#""requires":["pages","relations"]"#),
        "{manifest}"
    );
    let image = opened.kept.image(&ImageName::parse(DRAWING).unwrap()).unwrap();
    assert_eq!((image.kind, image.width, image.height), (ImageKind::Png, 3, 2));
    assert!(
        opened
            .kept
            .image(&opened.document.notes()[11].image.unwrap())
            .is_none()
    );
}

/// Le schéma du témoin des détails : chaque champ, et chaque mot de leurs listes.
fn expected_details() -> Document {
    let own = |text: &str| text.to_owned();
    let all = |texts: &[&str]| texts.iter().map(|text| own(text)).collect::<Vec<_>>();
    let member = |name: &str, model: &str, serial: &str| Member {
        name: own(name),
        model: own(model),
        serial: own(serial),
    };
    let property = |name: &str, value: &str| Property {
        name: own(name),
        value: own(value),
    };
    let full = DeviceDetails {
        hostname: own("sw-coeur.exemple.lan"),
        role: own("Cœur de réseau"),
        status: Status::Planned,
        criticality: Some(Criticality::Important),
        vendor: own("Constructeur « A »"),
        model: own("M-48"),
        serial: own("SN-0001"),
        asset_tag: own("INV-12"),
        site: own("Site 1"),
        room: own("Salle 2"),
        rack: own("B3"),
        rack_unit: own("U12-U13"),
        system: own("OS 15.2"),
        contact: own("Astreinte réseau"),
        documentation: own("https://exemple.invalid/sw"),
        warranty: own("2030-12-31"),
        gateway: own("192.0.2.254"),
        dns: own("192.0.2.53, 2001:db8::53"),
        vrf: own("GESTION"),
        description: own("Ligne 1\nligne 2"),
        notes: own("Une note\n\n\tindentée"),
        tags: all(&["pile", "à « vérifier »", ""]),
        members: vec![
            member("Membre 1", "M-48", "SN-0001"),
            member("", "", "SN-0002"),
            Member::default(),
        ],
        properties: vec![
            property("Étage", "3"),
            property("Étage", "4"),
            property("Vide", ""),
        ],
    };
    let state = |status: Status, criticality: Criticality| DeviceDetails {
        status,
        criticality: Some(criticality),
        ..DeviceDetails::default()
    };
    // Le quatrième a des mots inconnus, le cinquième un champ inconnu : ils ne disent rien.
    let mut details = vec![
        full,
        state(Status::Maintenance, Criticality::Normal),
        state(Status::Down, Criticality::Critical),
    ];
    details.resize(6, DeviceDetails::default());
    let device = |(rank, details): (usize, DeviceDetails)| {
        let place = Position {
            x: 200.0 * rank as f64,
            y: 0.0,
        };
        let (own, name) = (id(format!("d{rank}")), format!("SW {rank}"));
        Device {
            details: noted(details),
            ..Device::new(own, "switch", name, place)
        }
    };
    let mut devices: Vec<Device> = details.into_iter().enumerate().map(device).collect();
    devices[0].interfaces = vec![
        Interface {
            vlans: Some(PortVlans {
                mode: PortMode::Trunk,
                untagged: VlanId::new(10),
                tagged: VlanList::parse("20,30-40"),
                voice: VlanId::new(50),
            }),
            details: noted(PortDetails {
                description: own("Vers le routeur"),
                poe: own("PoE+, 30 W"),
                macs: all(&["02:00:00:00:00:01", "0200.0000.0002"]),
                more_addresses: all(&["192.0.2.9/24", "2001:db8::9/64"]),
                parent: None,
            }),
            ..Interface::new(id("i0"), "1/0/1")
        },
        Interface {
            nature: PortNature::SubInterface,
            details: noted(PortDetails {
                parent: Some(id("i0")),
                ..PortDetails::default()
            }),
            ..Interface::new(id("i1"), "1/0/1.20")
        },
        Interface {
            vlans: Some(PortVlans {
                voice: VlanId::new(4_094),
                ..PortVlans::default()
            }),
            details: noted(PortDetails {
                parent: Some(id("absente")),
                ..PortDetails::default()
            }),
            ..Interface::new(id("i2"), "1/0/2")
        },
    ];
    let link = |rank: usize, details: LinkDetails| {
        let other = id(format!("d{}", rank + 1));
        Link {
            details: noted(details),
            ..Link::new(id(format!("l{rank}")), id("d0"), other, Medium::Copper)
        }
    };
    let cable = |status: Status, length: f64| LinkDetails {
        status,
        length: Some(length),
        ..LinkDetails::default()
    };
    let mut links = vec![
        link(
            0,
            LinkDetails {
                name: own("Lien 1"),
                category: own("Cat 6A"),
                technology: own("10GBASE-T"),
                medium: own("Cuivre blindé"),
                description: own("Par le faux plafond"),
                notes: own("Ligne 1\nligne 2"),
                ..cable(Status::Down, 12.5)
            },
        ),
        link(1, cable(Status::Planned, 0.0)),
        link(2, cable(Status::Maintenance, MAX_LENGTH)),
        link(3, LinkDetails::default()),
    ];
    links[0].a.interface = Some(id("i0"));
    let ways = [Some(Lacp::Active), Some(Lacp::Passive), None];
    let aggregate = |rank: usize| Aggregate {
        lacp: ways[rank],
        ..Aggregate::new(
            id(format!("p{rank}")),
            id("d0"),
            format!("Po{}", rank + 1),
            vec![id(format!("i{rank}"))],
        )
    };
    let mut aggregates: Vec<Aggregate> = (0..3).map(aggregate).collect();
    aggregates[0].vlans = Some(PortVlans {
        untagged: VlanId::new(10),
        voice: VlanId::new(50),
        ..PortVlans::default()
    });
    let vlan = |(rank, usage): (usize, &str)| {
        let number = VlanId::new(10 * (rank as u16 + 1)).unwrap();
        let is_first = rank == 0;
        Vlan {
            details: noted(VlanDetails {
                usage: own(usage),
                description: own(if is_first { "Les serveurs" } else { "" }),
                subnets: if is_first {
                    all(&["192.0.2.0/24", "2001:db8::/64"])
                } else {
                    Vec::new()
                },
            }),
            ..Vlan::new(id(format!("v{rank}")), number, format!("VLAN {rank}"))
        }
    };
    let usages = USAGES.into_iter().chain(["Caisses"]);
    let cited = |object: &str, port: Option<&str>| Cited {
        object: id(object),
        port: port.map(id),
    };
    let ignored = |rule: &str, objects: Vec<Cited>| Ignored {
        rule: own(rule),
        objects,
    };
    Document::new("Témoin du format 1, avec des détails", devices, links)
        .and_then(|document| document.with_aggregates(aggregates))
        .and_then(|document| document.with_vlans(usages.enumerate().map(vlan).collect()))
        .and_then(|document| document.with_description("Un réseau inventé.\nSur deux lignes."))
        .and_then(|document| {
            document.with_ignored(vec![
                ignored("duplicate-ip", vec![cited("d0", Some("i0")), cited("d1", None)]),
                ignored("no-gateway", vec![]),
                ignored("regle-inconnue", vec![cited("absent", None), cited("v0", None)]),
            ])
        })
        .unwrap()
        .with_view(View::Logical)
}

#[test]
fn le_temoin_des_details_s_ouvre_toujours() {
    let opened = kyf_format::read(DETAILS).unwrap();
    assert_eq!(opened.document, expected_details());
    assert_eq!((opened.access.clone(), opened.format), (Access::Write, 1));
    let again = rewrite(&opened);
    // L'inconnu compris, à chaque niveau.
    assert_eq!(text_of(&again), text_of(DETAILS));
    assert_eq!(kyf_format::read(&again).unwrap(), opened);
    // Aucun de ces champs ne demande de les connaître.
    let manifest = String::from_utf8(entry(&again, "manifest.json")).unwrap();
    assert!(manifest.contains(r#""requires":[],"#), "{manifest}");
}

/// Un fichier qui règle déjà le réseau s'ouvre et se modifie. Ce que cette version n'en comprend pas se réécrit tel quel.
#[test]
fn le_temoin_du_reseau_a_venir_se_garde() {
    let opened = kyf_format::read(NETWORK).unwrap();
    assert_eq!((opened.access.clone(), opened.format), (Access::Write, 1));
    let again = rewrite(&opened);
    assert_eq!(text_of(&again), text_of(NETWORK));
    assert_eq!(kyf_format::read(&again).unwrap(), opened);
    // À la racine, sur deux équipements, six interfaces, deux agrégats, un VLAN et un câble.
    let text = text_of(&again);
    assert_eq!(text.matches(r#""network":{"#).count(), 13, "{text}");
    for part in [
        r#""x-mesure":1.50,"x-grand":12345678901234567890,"x-rien":null"#,
        r#""suivis":[{"port":"p3","baisse":20}]"#,
        r#"{"name":"Membre 2","x-numero":2}"#,
        r#""network":{"x-arbre":{"racine":"d1","secours":"d2"},"x-isole":false}"#,
        r#""network":{"x-role":"entre-les-deux","x-delai":0.50}"#,
    ] {
        assert!(text.contains(part), "{part}\n{text}");
    }
    let document = &opened.document;
    let lacp: Vec<_> = document.aggregates().iter().map(|one| one.lacp).collect();
    assert_eq!(lacp, [Some(Lacp::Static), None]);
    // La convention des VLAN : une interface de VLAN, et une sous-interface.
    let core = &document.devices()[0].interfaces;
    let vlans = |rank: usize| core[rank].vlans.clone().unwrap();
    assert_eq!(core[4].nature, PortNature::Vlan);
    assert_eq!((vlans(4).untagged, vlans(4).tagged), (VlanId::new(10), None));
    assert_eq!(core[3].nature, PortNature::SubInterface);
    assert_eq!(
        (vlans(3).mode, vlans(3).tagged),
        (PortMode::Trunk, VlanList::parse("20"))
    );
}

/// Un tunnel est une relation. Ses réglages se gardent quand elle change, et quand ce qui l'entoure change.
#[test]
fn le_temoin_du_tunnel_a_venir_se_garde() {
    let opened = kyf_format::read(TUNNEL).unwrap();
    assert_eq!((opened.access.clone(), opened.format), (Access::Write, 1));
    assert!(rewrite(&opened) == TUNNEL);
    let network = r#""network":{"x-tunnel":{"sorte":"inventée","bouts":[{"equipement":"d1","port":"p1"},{"equipement":"d2","port":"p1"}],"reseaux":["198.51.100.0/24"],"delai":0.50}}"#;
    assert!(text_of(TUNNEL).contains(network), "{}", text_of(TUNNEL));
    let document = &opened.document;
    let mut relation = document.relations()[0].clone();
    assert_eq!(relation.kind, RelationKind::Vpn);
    (relation.kind, relation.name) = (RelationKind::Carrier, "Autre nom".to_owned());
    (relation.status, relation.waypoints) = (Status::Planned, Vec::new());
    let mut devices = document.devices().to_vec();
    devices[0].name = "RT-CENTRE".to_owned();
    let changed = Document::new("Autre titre", devices, document.links().to_vec()).unwrap();
    let changed = changed.with_relations(vec![relation]).unwrap();
    let bytes = save(&changed, &opened.kept, &opened.routes);
    assert!(text_of(&bytes).contains(network), "{}", text_of(&bytes));
    let again = kyf_format::read(&bytes).unwrap();
    assert_eq!((&again.document, &again.kept), (&changed, &opened.kept));
}

/// `network` est aussi un mot réservé de `requires` : le jour où un fichier le demande, il se regarde sans se modifier.
#[test]
fn un_fichier_qui_demande_le_reseau_se_regarde() {
    let manifest = r#"{"format":1,"requires":["network"],"writer":"9"}"#;
    let opened = kyf_format::read(&file(manifest, &text_of(NETWORK), &[])).unwrap();
    assert!(matches!(opened.access, Access::Newer(_)), "{:?}", opened.access);
    assert_eq!(opened.document, kyf_format::read(NETWORK).unwrap().document);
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
