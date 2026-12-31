//! Relier : les critères 1 à 7 de la spécification, sans fenêtre.

use crate::{add, at, connect, done, empty, id, ids, medium, plug, refused};
use kyf_edit::{
    Command, Counted, Ids, Plug, PlugPort, PortBlock, PortMenu, Refusal, Side, medium_between, ports,
};
use kyf_model::{
    Aggregate, Device, Document, Interface, Link, MAX_ALL_INTERFACES, MAX_INTERFACES, MAX_OBJECTS, Medium,
    PortKind, PortNature, PortRole, PortVlans, Speed,
};

/// Ce que `supportPropose` de kyfRev rend pour chaque paire de genres.
const MEDIA: &str = include_str!("supports.tsv");
/// Le port à proposer sur chaque type neuf, pour chaque support, puis selon le genre du premier port. Les règles sont celles de kyfRev,
/// sauf une : en « Automatique », un port libre passe toujours avant un port à ajouter.
const PROPOSED: &str = include_str!("ports.tsv");

fn kind(text: &str) -> PortKind {
    match text {
        "cuivre" => PortKind::Copper,
        "fibre" => PortKind::Fiber,
        "radio" => PortKind::Radio,
        "virtuel" => PortKind::Virtual,
        "console" => PortKind::Console,
        "stockage" => PortKind::Storage,
        "usb" => PortKind::Usb,
        "autre" => PortKind::Other,
        other => panic!("{other}"),
    }
}

/// Des équipements neufs : leur nom, puis leur type.
fn placed(kinds: &[(&str, &str)]) -> Document {
    let mut ids = Ids::seeded(4);
    let mut document = empty();
    for (rank, (name, kind)) in kinds.iter().enumerate() {
        let (next, report) = done(&document, &add(kind, 200.0 * rank as f64, 0.0), &mut ids);
        let rename = crate::rename(report.added[0].id.as_str(), name);
        document = done(&next, &rename, &mut ids).0;
    }
    document
}

fn menu(document: &Document, device: &str, medium: Option<Medium>, other: Option<PortKind>) -> PortMenu {
    let device = document.devices().iter().find(|one| one.name == device).unwrap();
    ports(document, &device.id, medium, other).unwrap()
}

/// Le nom du port proposé, ou « - ».
fn proposed(menu: &PortMenu) -> &str {
    let port = menu
        .ports
        .iter()
        .find(|port| Some(&port.id) == menu.proposed.as_ref());
    port.map_or("-", |port| &port.name)
}

fn new_port(document: &Document, device: &str, kind: PortKind) -> Plug {
    let device = document.devices().iter().find(|one| one.name == device).unwrap();
    Plug {
        device: device.id.clone(),
        port: PlugPort::New(kind),
    }
}

/// Critère 2.
#[test]
fn le_support_automatique_est_celui_de_kyfrev() {
    let mut count = 0;
    for line in MEDIA.lines() {
        let [a, b, expected] = line.split('\t').collect::<Vec<_>>()[..] else {
            panic!("{line}");
        };
        assert_eq!(
            medium_between(Some(kind(a)), Some(kind(b))),
            medium(expected),
            "{line}"
        );
        count += 1;
    }
    assert_eq!(count, 64);
    assert_eq!(medium_between(None, None), Medium::Copper);
    assert_eq!(
        medium_between(None, Some(PortKind::Fiber)),
        Medium::MultiModeFiber
    );
}

/// Critères 1 et 3.
#[test]
fn le_port_propose_est_celui_attendu() {
    let mut lines = PROPOSED.lines().map(|line| line.split('\t').collect::<Vec<_>>());
    let cases = lines.next().unwrap();
    let mut count = 0;
    for line in lines {
        let document = placed(&[("X", line[0])]);
        for (case, expected) in cases.iter().zip(&line).skip(1) {
            let (support, other) = case.split_once('+').unwrap_or((case, ""));
            let wanted = (support != "auto").then(|| medium(support));
            let other = (!other.is_empty()).then(|| kind(other));
            assert_eq!(
                proposed(&menu(&document, "X", wanted, other)),
                *expected,
                "{} {case}",
                line[0]
            );
        }
        count += 1;
    }
    assert_eq!(count, 52);
}

#[test]
fn un_port_regle_ou_de_gestion_vient_en_dernier() {
    let port = |name: &str| Interface::new(id(name), name);
    let mut device = Device::new(id("a"), "switch", "A", at(0.0, 0.0));
    device.interfaces = vec![
        Interface {
            disabled: true,
            ..port("coupé")
        },
        Interface {
            nature: PortNature::SubInterface,
            ..port("part")
        },
        Interface {
            role: Some(PortRole::Console),
            ..port("console")
        },
        Interface {
            role: Some(PortRole::Management),
            vlans: Some(PortVlans::default()),
            ..port("les deux")
        },
        Interface {
            vlans: Some(PortVlans::default()),
            ..port("vlan")
        },
        Interface {
            role: Some(PortRole::Management),
            ..port("gestion")
        },
        port("simple"),
    ];
    // Chaque port proposé est retiré : le suivant vient.
    for expected in ["simple", "gestion", "vlan", "les deux", "-"] {
        let document = Document::new("", vec![device.clone()], vec![]).unwrap();
        let menu = menu(&document, "A", None, None);
        assert_eq!(proposed(&menu), expected);
        // Les autres restent libres, à qui les choisit.
        assert_eq!(menu.free, device.interfaces.len());
        device.interfaces.retain(|port| port.name != expected);
    }
}

/// Le genre d'un port ajouté est celui qui manque.
#[test]
fn un_port_ajoute_a_le_genre_voulu() {
    let document = placed(&[("X", "iot"), ("Baie", "baie")]);
    for (wanted, other, expected) in [
        (None, None, PortKind::Copper),
        (None, Some(PortKind::Fiber), PortKind::Fiber),
        (None, Some(PortKind::Radio), PortKind::Copper),
        (Some(Medium::Aoc), None, PortKind::Fiber),
        (
            Some(Medium::FibreChannel),
            Some(PortKind::Copper),
            PortKind::Storage,
        ),
        (Some(Medium::Dac), None, PortKind::Copper),
        (Some(Medium::Dac), Some(PortKind::Fiber), PortKind::Fiber),
        (Some(Medium::Dac), Some(PortKind::Radio), PortKind::Copper),
        (Some(Medium::Copper), Some(PortKind::Fiber), PortKind::Copper),
    ] {
        for device in ["X", "Baie"] {
            let menu = menu(&document, device, wanted, other);
            assert_eq!((menu.new_kind, menu.free, &menu.proposed), (expected, 0, &None));
        }
    }
    // Critère 3 : un objet qui n'a que du Wi-Fi.
    let menu = menu(&document, "X", None, None);
    assert!(menu.ports.iter().all(|port| port.block == Some(PortBlock::Radio)));
}

/// Le port d'un câble que ce schéma ne montre pas n'est pas libre, ni son agrégat. Un port partagé le reste.
#[test]
fn un_port_cable_sur_une_autre_page_ne_se_propose_pas() {
    let port = |name: &str, wired_elsewhere, shared| Interface {
        wired_elsewhere,
        shared,
        ..Interface::new(id(name), name)
    };
    let mut a = Device::new(id("A"), "switch", "A", at(0.0, 0.0));
    a.interfaces = vec![
        port("ailleurs", true, false),
        port("membre", false, false),
        port("libre", false, false),
        port("partagé", true, true),
    ];
    let b = Device {
        interfaces: vec![port("b", false, false)],
        ..Device::new(id("B"), "switch", "B", at(200.0, 0.0))
    };
    let document = Document::new("", vec![a, b], vec![])
        .unwrap()
        .with_aggregates(vec![Aggregate::new(
            id("po"),
            id("A"),
            "Po1",
            ids("ailleurs membre"),
        )])
        .unwrap();
    let shown = menu(&document, "A", None, None);
    let blocks: Vec<_> = shown.ports.iter().map(|port| port.block.clone()).collect();
    let group = PortBlock::InAggregate("Po1".to_owned());
    assert_eq!(blocks, [Some(PortBlock::OnOtherPage), Some(group), None, None]);
    assert_eq!((proposed(&shown), shown.free), ("libre", 2));
    let on = |port: &str| connect(plug(&document, "A", port), plug(&document, "B", "b"), None);
    let refusal = refused(&document, &on("ailleurs"));
    assert_eq!(refusal.code(), "EDT-014");
    assert!(refusal.to_string().ends_with("câblé sur une autre page"));
    done(&document, &on("partagé"), &mut Ids::seeded(1));
    // La copie n'a pas ce câble.
    let command = Command::Duplicate { objects: ids("A") };
    let copied = done(&document, &command, &mut Ids::seeded(1)).0;
    assert_eq!(menu(&copied, "A copie", None, None).free, 4);
}

#[test]
fn les_ports_se_lisent_dans_l_ordre() {
    let order = |names: &str| {
        let mut device = Device::new(id("a"), "switch", "A", at(0.0, 0.0));
        let ports = names.split(' ').enumerate();
        device.interfaces = ports
            .map(|(rank, name)| Interface::new(id(&format!("i{rank}")), name))
            .collect();
        let document = Document::new("", vec![device], vec![]).unwrap();
        let ports = menu(&document, "A", None, None).ports;
        ports
            .into_iter()
            .map(|port| port.name)
            .collect::<Vec<_>>()
            .join(" ")
    };
    assert_eq!(order("1/10 1/2 1/1 2/1 1/9"), "1/1 1/2 1/9 1/10 2/1");
    // Une série garde sa place.
    assert_eq!(order("WAN2 LAN3 WAN1 MGMT LAN1"), "WAN1 WAN2 LAN1 LAN3 MGMT");
    assert_eq!(
        order("e99999999999999999999999 e08 e7"),
        "e7 e08 e99999999999999999999999"
    );
    assert_eq!(order("é1 é é0"), "é0 é1 é");
}

/// Critères 1, 4 et 7.
#[test]
fn un_cable_prend_ses_ports_et_le_debit_du_plus_lent() {
    let start = placed(&[
        ("SW", "switch"),
        ("Cœur", "switch-coeur"),
        ("Net", "internet"),
        ("Box", "modem"),
    ]);
    assert_eq!(
        proposed(&menu(&start, "SW", Some(Medium::MultiModeFiber), None)),
        "1/25"
    );
    let mut ids = Ids::seeded(1);
    let command = connect(plug(&start, "SW", "1/1"), plug(&start, "Cœur", "1/1"), None);
    let (next, report) = done(&start, &command, &mut ids);
    let linked = report.linked.unwrap();
    let link = &next.links()[0];
    assert_eq!((&linked.id, linked.medium), (&link.id, link.medium));
    assert_eq!(link.speed, Speed::from_mbits(1_000));
    assert_eq!(linked.devices, ["SW", "Cœur"]);
    assert_eq!(linked.ports, [Some("1/1".to_owned()), Some("1/1".to_owned())]);
    // Aucun équipement n'a changé.
    assert_eq!(next.devices(), start.devices());
    let taken = menu(&next, "SW", None, None);
    assert_eq!((proposed(&taken), taken.free, taken.ports.len()), ("1/2", 27, 28));
    assert_eq!(taken.ports[0].block, Some(PortBlock::Taken));
    assert_eq!(taken.ports[0].towards, ["Cœur"]);
    // Un support choisi est gardé, même s'il ne va pas aux ports.
    let command = connect(
        plug(&next, "SW", "1/2"),
        plug(&next, "Cœur", "1/2"),
        Some(Medium::Copper),
    );
    let mut next = done(&next, &command, &mut ids).0;
    assert_eq!(next.links()[1].medium, Medium::Copper);

    // Internet prend autant de câbles qu'on veut, un switch un seul par port.
    for port in ["PON", "LAN1"] {
        let command = connect(plug(&next, "Net", "Internet"), plug(&next, "Box", port), None);
        next = done(&next, &command, &mut ids).0;
    }
    assert_eq!(next.links()[2].medium, Medium::MultiModeFiber);
    assert_eq!(
        (next.links()[3].medium, next.links()[3].speed),
        (Medium::Wan, Speed::from_mbits(1_000))
    );
    let shared = menu(&next, "Net", None, None);
    assert_eq!((shared.free, proposed(&shared)), (1, "Internet"));
    assert!(shared.ports[0].shared && shared.ports[0].block.is_none());
    assert_eq!(shared.ports[0].towards, ["Box", "Box"]);
}

/// Critère 5 : le port et le câble arrivent, et repartent, ensemble.
#[test]
fn un_port_ajoute_arrive_avec_son_cable() {
    let start = placed(&[("Baie", "baie"), ("SW", "switch")]);
    let ends = [
        new_port(&start, "Baie", PortKind::Fiber),
        new_port(&start, "SW", PortKind::Fiber),
    ];
    let [a, b] = ends.clone();
    let mut ids = Ids::seeded(1);
    let (next, report) = done(&start, &connect(a, b, None), &mut ids);
    let port = next.devices()[0].interfaces.last().unwrap();
    assert_eq!(
        (port.name.as_str(), port.kind, port.speed),
        ("if1", PortKind::Fiber, None)
    );
    assert_eq!(next.links()[0].a.interface.as_ref(), Some(&port.id));
    assert_eq!(next.links()[0].medium, Medium::MultiModeFiber);
    assert_eq!(
        report.linked.unwrap().ports,
        [Some("if1".to_owned()), Some("if1".to_owned())]
    );
    assert_eq!(next.devices()[1].interfaces.len(), 29);
    // Le suivant prend le numéro suivant.
    let [a, b] = ends;
    let next = done(&next, &connect(b, a, Some(Medium::Aoc)), &mut ids).0;
    assert_eq!(next.devices()[1].interfaces[29].name, "if2");
    // L'ordre des bouts est celui demandé.
    assert_eq!(next.links()[1].a.device, next.devices()[1].id);
}

#[test]
fn un_cable_peut_ne_dire_aucun_port() {
    let start = placed(&[("Baie", "baie"), ("Cœur", "switch-coeur")]);
    let a = Plug {
        device: start.devices()[0].id.clone(),
        port: PlugPort::Unnamed,
    };
    let (next, report) = done(
        &start,
        &connect(a, plug(&start, "Cœur", "1/3"), None),
        &mut Ids::seeded(1),
    );
    let link = &next.links()[0];
    assert!(link.a.interface.is_none() && link.b.interface.is_some());
    assert_eq!(
        (link.medium, link.speed),
        (Medium::MultiModeFiber, Speed::from_mbits(10_000))
    );
    assert_eq!(report.linked.unwrap().ports, [None, Some("1/3".to_owned())]);
}

/// Critère 6.
#[test]
fn chaque_refus_a_son_code() {
    let port = |name: &str| Interface::new(id(name), name);
    let device = |name: &str| {
        let mut device = Device::new(id(name), "switch", name, at(0.0, 0.0));
        device.interfaces = vec![
            port("libre"),
            port("pris"),
            port("membre"),
            Interface {
                kind: PortKind::Radio,
                nature: PortNature::Vlan,
                ..port("radio")
            },
            Interface {
                nature: PortNature::Vlan,
                ..port("vlan")
            },
            Interface {
                nature: PortNature::Loopback,
                ..port("boucle")
            },
            Interface {
                kind: PortKind::Radio,
                shared: true,
                ..port("partagé")
            },
        ];
        device
    };
    let end = |device: &str| kyf_model::End {
        device: id(device),
        interface: Some(id("pris")),
    };
    let cable = Link::new(id("l"), end("A"), end("B"), Medium::Copper);
    let document = Document::new("", vec![device("A"), device("B")], vec![cable])
        .unwrap()
        .with_aggregates(vec![Aggregate::new(
            id("po"),
            id("B"),
            "Po12",
            ids("pris membre"),
        )])
        .unwrap();
    let on = |device: &str, port: &str| plug(&document, device, port);
    let new = |kind| new_port(&document, "A", kind);
    let blocked = |side, port: &str, block| Refusal::PortBlocked {
        side,
        port: port.to_owned(),
        block,
    };
    let (source, destination) = (Side::Source, Side::Destination);
    let po = PortBlock::InAggregate("Po12".to_owned());
    for (a, b, refusal, code) in [
        (
            on("A", "pris"),
            on("B", "vlan"),
            blocked(source, "pris", PortBlock::Taken),
            "EDT-010",
        ),
        (
            on("A", "libre"),
            on("B", "membre"),
            blocked(destination, "membre", po.clone()),
            "EDT-011",
        ),
        (
            on("A", "libre"),
            on("B", "radio"),
            blocked(destination, "radio", PortBlock::Radio),
            "EDT-012",
        ),
        (
            on("A", "vlan"),
            on("B", "libre"),
            blocked(source, "vlan", PortBlock::Logical),
            "EDT-013",
        ),
        (
            on("A", "boucle"),
            on("B", "libre"),
            blocked(source, "boucle", PortBlock::Logical),
            "EDT-013",
        ),
        (
            new(PortKind::Radio),
            on("B", "libre"),
            blocked(source, "if1", PortBlock::Radio),
            "EDT-012",
        ),
        (on("A", "libre"), on("A", "libre"), Refusal::SamePort, "EDT-007"),
        (on("A", "libre"), on("A", "pris"), Refusal::SameDevice, "EDT-008"),
        (
            new(PortKind::Copper),
            new(PortKind::Copper),
            Refusal::SameDevice,
            "EDT-008",
        ),
    ] {
        assert_eq!(refused(&document, &connect(a, b, None)), refusal);
        assert_eq!(refusal.code(), code);
        assert!(refusal.to_string().starts_with(code));
    }
    let lost = |device: &str, port: &str| Plug {
        device: id(device),
        port: PlugPort::Existing(id(port)),
    };
    let unknown = refused(&document, &connect(lost("A", "z"), lost("B", "libre"), None));
    let (device, port) = (id("A"), id("z"));
    assert_eq!(unknown, Refusal::UnknownPort { device, port });
    for other in ["z", "l", "po"] {
        let command = connect(lost("A", "libre"), lost(other, "libre"), None);
        assert_eq!(refused(&document, &command), Refusal::UnknownObject(id(other)));
        assert_eq!(
            ports(&document, &id(other), None, None),
            Err(Refusal::UnknownObject(id(other)))
        );
    }
    // Le même nom de port sur deux équipements n'est pas le même port, et un port partagé prend tout.
    for port in ["libre", "partagé"] {
        done(
            &document,
            &connect(on("A", port), on("B", port), None),
            &mut Ids::seeded(1),
        );
    }
    let states = menu(&document, "B", None, None)
        .ports
        .into_iter()
        .map(|port| port.block);
    let (logical, radio) = (Some(PortBlock::Logical), Some(PortBlock::Radio));
    let expected = [
        None,
        Some(PortBlock::Taken),
        Some(po),
        radio,
        logical.clone(),
        logical,
        None,
    ];
    assert_eq!(states.collect::<Vec<_>>(), expected);
}

#[test]
fn un_schema_plein_refuse_le_cable_et_son_port() {
    let too_many = |what, most| Refusal::TooMany { what, most };
    let base = placed(&[("A", "switch"), ("B", "switch"), ("C", "switch")]);
    let (a, b) = (base.devices()[0].id.clone(), base.devices()[1].id.clone());
    let cables =
        (0..MAX_OBJECTS).map(|rank| Link::new(id(&format!("c{rank}")), a.clone(), b.clone(), Medium::Copper));
    let full = Document::new("", base.devices().to_vec(), cables.collect()).unwrap();
    let command = connect(plug(&full, "A", "1/1"), plug(&full, "B", "1/1"), None);
    assert_eq!(refused(&full, &command), too_many(Counted::Links, MAX_OBJECTS));

    let filled = |count: usize| {
        (0..count)
            .map(|rank| Interface::new(id(&format!("p{rank}")), ""))
            .collect()
    };
    let mut devices = base.devices().to_vec();
    devices[2].interfaces = filled(MAX_INTERFACES);
    let wide = Document::new("", devices.clone(), vec![]).unwrap();
    let command = connect(
        plug(&wide, "A", "1/1"),
        new_port(&wide, "C", PortKind::Copper),
        None,
    );
    assert_eq!(
        refused(&wide, &command),
        too_many(Counted::Interfaces, MAX_INTERFACES)
    );

    // Une seule interface tient encore : deux ports ajoutés n'entrent pas, un seul si.
    let mut left = MAX_ALL_INTERFACES - 1 - 2 * 28 - MAX_INTERFACES;
    while left > 0 {
        let count = left.min(MAX_INTERFACES);
        left -= count;
        let mut device = Device::new(id(&format!("x{left}")), "switch", "", at(0.0, 0.0));
        device.interfaces = filled(count);
        devices.push(device);
    }
    let full = Document::new("", devices, vec![]).unwrap();
    let new = |device| new_port(&full, device, PortKind::Copper);
    assert_eq!(
        refused(&full, &connect(new("A"), new("B"), None)),
        too_many(Counted::Interfaces, MAX_ALL_INTERFACES)
    );
    done(
        &full,
        &connect(new("A"), plug(&full, "B", "1/1"), None),
        &mut Ids::seeded(1),
    );
}

#[test]
fn un_cable_relie_se_copie_et_se_supprime() {
    let start = placed(&[("A", "switch"), ("B", "switch")]);
    let mut ids = Ids::seeded(1);
    let command = connect(plug(&start, "A", "1/1"), plug(&start, "B", "1/1"), None);
    let (next, report) = done(&start, &command, &mut ids);
    let objects = vec![report.linked.unwrap().id];
    assert_eq!(done(&next, &Command::Delete { objects }, &mut ids).0, start);
    let objects = start.devices().iter().map(|device| device.id.clone()).collect();
    let copied = done(&next, &Command::Duplicate { objects }, &mut ids).0;
    assert_eq!(menu(&copied, "A copie", None, None).ports[0].towards, ["B copie"]);
}
