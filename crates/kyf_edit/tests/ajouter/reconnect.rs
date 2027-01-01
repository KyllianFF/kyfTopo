//! Rebrancher un bout de câble et régler des câbles : le critère 8 de « Relier », et ses cas limites.

use crate::{at, done, id, ids, refused};
use kyf_edit::{
    Command, Counted, Ids, LinkSetting, Plug, PlugPort, PortBlock, Refusal, Side, Transaction, plan,
    port_changes, ports, reconnect_ports,
};
use kyf_model::{
    Aggregate, CableShape, Cabling, Device, Document, End, Interface, Landing, Link, MAX_INTERFACES,
    MAX_MEMBERS, Medium, PortKind, PortMode, PortVlans, Speed,
};

/// Trois switchs de quatre ports. « ab » est réglé à la main et tient un agrégat de A ; « bc » occupe un port de B et un de C.
fn net() -> Document {
    let device = |name: &str, x: f64| {
        let mut device = Device::new(id(name), "switch", name, at(x, 0.0));
        let port = |rank: u32| Interface {
            speed: Speed::from_mbits(1_000 * rank),
            ..Interface::new(id(&format!("i{rank}")), format!("1/{rank}"))
        };
        device.interfaces = (1..=4).map(port).collect();
        device
    };
    let end = |device: &str, port: &str| End {
        device: id(device),
        interface: Some(id(port)),
    };
    let mut ab = Link::new(id("ab"), end("A", "i1"), end("B", "i1"), Medium::Aoc);
    ab.waypoints = vec![at(50.0, 47.3), at(60.0, 80.0)];
    ab.landing = Some(Landing::Vertical(55.0));
    ab.bend = Some(12.0);
    ab.speed = Speed::from_mbits(1_000);
    let bc = Link::new(id("bc"), end("B", "i2"), end("C", "i2"), Medium::Copper);
    let devices = vec![device("A", 0.0), device("B", 100.0), device("C", 200.0)];
    Document::new("Essai", devices, vec![ab, bc])
        .unwrap()
        .with_aggregates(vec![
            Aggregate::new(id("po"), id("A"), "Po1", ids("i1 i2")),
            Aggregate::new(id("po2"), id("C"), "Po2", ids("i2 i3")),
        ])
        .unwrap()
}

fn on(device: &str, port: &str) -> Plug {
    Plug {
        device: id(device),
        port: PlugPort::Existing(id(port)),
    }
}

fn elsewhere(link: &str, side: Side, to: Plug) -> Command {
    Command::Reconnect {
        link: id(link),
        side,
        to,
    }
}

/// Critère 8. Un bout suit, tout le reste demeure.
#[test]
fn un_cable_rebranche_garde_tout_le_reste() {
    let start = net();
    for (side, to, devices, ports) in [
        (Side::Destination, on("B", "i3"), ["A", "B"], ["1/1", "1/3"]),
        (Side::Destination, on("C", "i4"), ["A", "C"], ["1/1", "1/4"]),
        (Side::Source, on("A", "i4"), ["A", "B"], ["1/4", "1/1"]),
        // L'autre port du même agrégat : seul ce câble l'occupait.
        (Side::Source, on("A", "i2"), ["A", "B"], ["1/2", "1/1"]),
        (Side::Source, on("C", "i1"), ["C", "B"], ["1/1", "1/1"]),
    ] {
        let (next, report) = done(&start, &elsewhere("ab", side, to.clone()), &mut Ids::seeded(1));
        let linked = report.linked.unwrap();
        assert_eq!((linked.id, linked.medium), (id("ab"), Medium::Aoc));
        assert_eq!(linked.devices, devices);
        assert_eq!(linked.ports, ports.map(|port| Some(port.to_owned())));
        // Identifiant, rang, support, débit et tracé compris.
        let mut expected = start.links()[0].clone();
        let PlugPort::Existing(port) = to.port else {
            panic!()
        };
        let end = End {
            device: to.device,
            interface: Some(port),
        };
        match side {
            Side::Source => expected.a = end,
            Side::Destination => expected.b = end,
        }
        assert_eq!(next.links(), [expected, start.links()[1].clone()]);
        // Les agrégats restent sur leur équipement.
        assert_eq!(
            (next.devices(), next.aggregates()),
            (start.devices(), start.aggregates())
        );
    }
}

#[test]
fn rebrancher_au_meme_endroit_ne_fait_aucun_pas() {
    let start = net();
    let mut ids = Ids::seeded(1);
    for (side, port) in [(Side::Source, on("A", "i1")), (Side::Destination, on("B", "i1"))] {
        let same = plan(&start, &elsewhere("ab", side, port), &mut ids);
        assert_eq!(same, Ok(Transaction::default()));
    }
    // Un bout sans port le reste aussi.
    let unnamed = Plug {
        device: id("A"),
        port: PlugPort::Unnamed,
    };
    let command = elsewhere("ab", Side::Source, unnamed);
    let (next, report) = done(&start, &command, &mut ids);
    assert_eq!(
        (&next.links()[0].a.interface, &report.linked.unwrap().ports[0]),
        (&None, &None)
    );
    assert_eq!(plan(&next, &command, &mut ids), Ok(Transaction::default()));
}

#[test]
fn un_port_ajoute_vient_avec_le_bout_rebranche() {
    let start = net();
    for device in ["B", "C"] {
        let to = Plug {
            device: id(device),
            port: PlugPort::New(PortKind::Fiber),
        };
        let (next, report) = done(
            &start,
            &elsewhere("ab", Side::Destination, to),
            &mut Ids::seeded(1),
        );
        let port = next.device(&id(device)).unwrap().interfaces.last().unwrap();
        assert_eq!((port.name.as_str(), port.kind), ("if1", PortKind::Fiber));
        assert_eq!(next.links()[0].b.interface.as_ref(), Some(&port.id));
        assert_eq!(report.linked.unwrap().ports[1].as_deref(), Some("if1"));
    }
}

/// Les mêmes que pour un câble neuf.
#[test]
fn un_rebranchement_impossible_est_refuse() {
    let start = net();
    let blocked = |side, port: &str, block| Refusal::PortBlocked {
        side,
        port: port.to_owned(),
        block,
    };
    let new = |device: &str, kind| Plug {
        device: id(device),
        port: PlugPort::New(kind),
    };
    let (source, destination) = (Side::Source, Side::Destination);
    let unknown = Refusal::UnknownPort {
        device: id("C"),
        port: id("z"),
    };
    for (link, side, to, refusal) in [
        (
            "ab",
            destination,
            on("C", "i2"),
            blocked(destination, "1/2", PortBlock::Taken),
        ),
        (
            "ab",
            source,
            on("C", "i3"),
            blocked(source, "1/3", PortBlock::InAggregate("Po2".to_owned())),
        ),
        (
            "ab",
            source,
            new("C", PortKind::Radio),
            blocked(source, "if1", PortBlock::Radio),
        ),
        ("ab", source, on("B", "i1"), Refusal::SamePort),
        ("ab", source, on("B", "i4"), Refusal::SameDevice),
        ("ab", destination, new("A", PortKind::Copper), Refusal::SameDevice),
        ("ab", destination, on("C", "z"), unknown),
        ("ab", destination, on("z", "i1"), Refusal::UnknownObject(id("z"))),
        ("A", destination, on("C", "i1"), Refusal::UnknownObject(id("A"))),
        ("z", destination, on("C", "i1"), Refusal::UnknownObject(id("z"))),
    ] {
        assert_eq!(refused(&start, &elsewhere(link, side, to)), refusal);
    }
    let mut devices = start.devices().to_vec();
    let ports = (0..MAX_INTERFACES).map(|rank| Interface::new(id(&format!("p{rank}")), ""));
    devices[2].interfaces = ports.collect();
    let wide = Document::new("", devices, start.links()[..1].to_vec()).unwrap();
    let full = refused(&wide, &elsewhere("ab", destination, new("C", PortKind::Copper)));
    let (what, most) = (Counted::Interfaces, MAX_INTERFACES);
    assert_eq!(full, Refusal::TooMany { what, most });
}

/// Le port que le câble quitte est libre pour lui, et pour lui seul.
#[test]
fn le_menu_d_un_bout_detache_libere_ses_ports() {
    let mut start = net();
    let menu = reconnect_ports(&start, &id("A"), &id("ab"), Side::Source).unwrap();
    assert_eq!((menu.free, menu.new_kind), (4, PortKind::Fiber));
    assert!(menu.ports[0].towards.is_empty() && menu.proposed.is_none());
    assert_eq!(ports(&start, &id("A"), None, None).unwrap().free, 2);
    let cable = Command::SetLink {
        objects: ids("ab"),
        setting: LinkSetting::Medium(Medium::Copper),
    };
    start = done(&start, &cable, &mut Ids::seeded(1)).0;
    let menu = reconnect_ports(&start, &id("A"), &id("ab"), Side::Source).unwrap();
    assert_eq!(menu.proposed, Some(id("i1")));
    let menu = reconnect_ports(&start, &id("B"), &id("ab"), Side::Destination).unwrap();
    assert_eq!(
        (menu.free, menu.ports[1].block.clone()),
        (3, Some(PortBlock::Taken))
    );
    // Un support qui va partout suit le genre de l'autre bout, celui qui reste branché.
    let mut devices = start.devices().to_vec();
    devices[0].interfaces[0].kind = PortKind::Fiber;
    devices[2].interfaces[3].kind = PortKind::Fiber;
    let mut link = start.links()[0].clone();
    link.medium = Medium::Dac;
    let mixed = Document::new("", devices, vec![link]).unwrap();
    for (side, expected, new_kind) in [
        (Side::Destination, "i4", PortKind::Fiber),
        (Side::Source, "i1", PortKind::Copper),
    ] {
        let menu = reconnect_ports(&mixed, &id("C"), &id("ab"), side).unwrap();
        assert_eq!((menu.proposed, menu.new_kind), (Some(id(expected)), new_kind));
    }
    for (device, link) in [("A", "z"), ("z", "ab")] {
        let unknown = reconnect_ports(&start, &id(device), &id(link), Side::Source);
        assert_eq!(unknown, Err(Refusal::UnknownObject(id("z"))));
    }
}

#[test]
fn le_support_et_le_coude_se_reglent_seuls() {
    let start = net();
    let set = |document: &Document, objects: &str, setting| {
        let objects = ids(objects);
        done(
            document,
            &Command::SetLink { objects, setting },
            &mut Ids::seeded(1),
        )
        .0
    };
    let first = &start.links()[0];
    // Un support qui ne va pas à ses ports est accepté ; le débit reste.
    let next = set(&start, "ab", LinkSetting::Medium(Medium::FibreChannel));
    let expected = Link {
        medium: Medium::FibreChannel,
        ..first.clone()
    };
    assert_eq!(next.links()[0], expected);
    // Tous ceux d'une sélection, en un pas ; un équipement choisi avec eux ne change pas.
    let next = set(&start, "bc ab A ab", LinkSetting::Shape(CableShape::Angled));
    assert_eq!(next.devices(), start.devices());
    for (link, before) in next.links().iter().zip(start.links()) {
        let shape = Some(CableShape::Angled);
        assert_eq!(
            *link,
            Link {
                shape,
                ..before.clone()
            }
        );
    }
    // Le tracé posé à la main revient avec la forme.
    let back = set(&next, "ab bc", LinkSetting::Shape(CableShape::Straight));
    assert_eq!(back.links()[0].waypoints, first.waypoints);

    // Déjà réglé, par lui-même ou par le schéma : aucun pas.
    let angled = start.clone().with_cabling(Cabling {
        shape: CableShape::Angled,
        ..start.cabling()
    });
    for (document, setting) in [
        (&start, LinkSetting::Medium(Medium::Aoc)),
        (&start, LinkSetting::Shape(CableShape::Straight)),
        (&angled, LinkSetting::Shape(CableShape::Angled)),
    ] {
        assert_eq!(set(document, "ab A", setting), *document);
    }
    let straight = set(&angled, "ab", LinkSetting::Shape(CableShape::Straight));
    assert_eq!(straight.links()[0].shape, Some(CableShape::Straight));

    let (objects, setting) = (ids("ab z"), LinkSetting::Medium(Medium::Usb));
    let unknown = refused(&start, &Command::SetLink { objects, setting });
    assert_eq!(unknown, Refusal::UnknownObject(id("z")));
}

/// Le menu dit quel port ce bout occupe déjà. Il se choisit toujours : c'est ne rien changer.
#[test]
fn le_menu_montre_le_port_en_place() {
    let start = net();
    let own = |document: &Document, device: &str, side: Side| {
        let menu = reconnect_ports(document, &id(device), &id("ab"), side).unwrap();
        let own = menu.ports.iter().filter(|port| port.is_own);
        let own: Vec<_> = own.map(|port| (port.id.clone(), port.block.clone())).collect();
        (own, menu.free)
    };
    assert_eq!(own(&start, "A", Side::Source), (vec![(id("i1"), None)], 4));
    assert_eq!(own(&start, "B", Side::Destination), (vec![(id("i1"), None)], 3));
    // Un autre équipement n'en a pas, ni l'autre bout, ni un câble en main.
    assert!(own(&start, "C", Side::Source).0.is_empty());
    let menu = ports(&start, &id("A"), None, None).unwrap();
    assert!(!menu.ports.iter().any(|port| port.is_own));
    // Même si un autre câble y est aussi, comme un vieux fichier le permet.
    let mut links = start.links().to_vec();
    let mut twin = links[0].clone();
    twin.id = id("twin");
    links.push(twin);
    let start = Document::new("", start.devices().to_vec(), links).unwrap();
    assert_eq!(own(&start, "A", Side::Source).0, [(id("i1"), None)]);
    let same = elsewhere("ab", Side::Source, on("A", "i1"));
    let nothing = plan(&start, &same, &mut Ids::seeded(1)).unwrap();
    assert_eq!(nothing, Transaction::default());
}

/// Les VLAN d'un câble sont écrits sur ses ports. Sur le même équipement, un port sans réglage prend ceux du port quitté ; un port
/// réglé garde les siens. Un autre équipement ne reçoit rien.
#[test]
fn les_vlan_suivent_le_cable_sur_le_meme_equipement() {
    let start = net();
    let vlans = |mode| PortVlans {
        mode,
        untagged: None,
        tagged: None,
        voice: None,
    };
    let (trunk, access) = (vlans(PortMode::Trunk), vlans(PortMode::Access));
    let mut devices = start.devices().to_vec();
    devices[0].interfaces[0].vlans = Some(trunk.clone());
    devices[0].interfaces[1].vlans = Some(access.clone());
    let start = Document::new("", devices, start.links().to_vec()).unwrap();
    let added = Plug {
        device: id("A"),
        port: PlugPort::New(PortKind::Fiber),
    };
    let unnamed = Plug {
        device: id("A"),
        port: PlugPort::Unnamed,
    };
    for (to, expected) in [
        (on("A", "i3"), Some(&trunk)),
        (added, Some(&trunk)),
        (on("A", "i2"), Some(&access)),
        (on("C", "i1"), None),
        (unnamed, None),
    ] {
        let (next, _) = done(
            &start,
            &elsewhere("ab", Side::Source, to.clone()),
            &mut Ids::seeded(1),
        );
        let end = &next.links()[0].a;
        let device = next.device(&end.device).unwrap();
        let mut ports = device.interfaces.iter();
        let port = ports.find(|port| Some(&port.id) == end.interface.as_ref());
        let port = port.and_then(|port| port.vlans.as_ref());
        assert_eq!(port, expected, "{to:?}");
        // Le port quitté garde les siens, et rien d'autre ne change.
        let left = &next.device(&id("A")).unwrap().interfaces;
        assert_eq!(
            (&left[0], &left[1]),
            (
                &start.devices()[0].interfaces[0],
                &start.devices()[0].interfaces[1]
            )
        );
        assert_eq!(next.devices()[1], start.devices()[1]);
    }
}

fn change(link: &str, side: Side, port: PlugPort) -> Command {
    Command::ChangePort {
        link: id(link),
        side,
        port,
    }
}

fn existing(port: &str) -> PlugPort {
    PlugPort::Existing(id(port))
}

fn trunk() -> PortVlans {
    PortVlans {
        mode: PortMode::Trunk,
        untagged: None,
        tagged: None,
        voice: None,
    }
}

fn bundled(side: Side, port: &str, name: &str) -> Refusal {
    Refusal::PortBlocked {
        side,
        port: port.to_owned(),
        block: PortBlock::Bundled(name.to_owned()),
    }
}

/// Un câble qui n'est pas dans un agrégat n'y entre pas en changeant de port, même si rien n'y est branché. Glisser un bout le peut
/// toujours, sans reprendre de VLAN ni toucher à l'agrégat.
#[test]
fn un_cable_n_entre_pas_dans_un_agregat() {
    let start = net();
    let mut devices = start.devices().to_vec();
    devices[2].interfaces[0].vlans = Some(trunk());
    let lone = |members: &str| {
        let group = Aggregate::new(id("po2"), id("C"), "Po2", ids(members));
        let links = vec![Link::new(
            id("bc"),
            start.links()[1].a.clone(),
            End {
                device: id("C"),
                interface: Some(id("i1")),
            },
            Medium::Copper,
        )];
        let document = Document::new("", devices.clone(), links).unwrap();
        document.with_aggregates(vec![group]).unwrap()
    };
    let outside = lone("i2 i3");
    let menu = port_changes(&outside, &id("bc"), Side::Destination).unwrap();
    let blocks: Vec<_> = menu.ports.iter().map(|port| port.block.clone()).collect();
    let held = Some(PortBlock::Bundled("Po2".to_owned()));
    assert_eq!(blocks, [None, held.clone(), held, None]);
    assert_eq!((menu.free, menu.proposed), (2, Some(id("i4"))));
    let refusal = refused(&outside, &change("bc", Side::Destination, existing("i3")));
    assert_eq!(refusal, bundled(Side::Destination, "1/3", "Po2"));
    assert_eq!(refusal.code(), "EDT-015");

    for (start, port) in [(outside, "i3"), (lone("i1 i2"), "i4")] {
        let command = elsewhere("bc", Side::Destination, on("C", port));
        let (next, _) = done(&start, &command, &mut Ids::seeded(1));
        assert_eq!(next.links()[0].b.interface, Some(id(port)));
        assert_eq!(
            (next.devices(), next.aggregates()),
            (start.devices(), start.aggregates())
        );
    }
}

/// Deux câbles de A à B, en agrégat des deux côtés : « Po1 » a deux ports, « Po7 » trois, dont un sans câble. B a un second agrégat
/// sans câble, sur son port 5, et un câble vers C sur son port 6.
pub fn pair() -> Document {
    let start = net();
    let mut devices = start.devices().to_vec();
    for device in &mut devices[..2] {
        let more = (5..=7).map(|rank| Interface::new(id(&format!("i{rank}")), format!("1/{rank}")));
        device.interfaces.extend(more);
        device.interfaces[0].vlans = Some(trunk());
    }
    let end = |device: &str, port: &str| End {
        device: id(device),
        interface: Some(id(port)),
    };
    let links = [
        ("one", end("A", "i1"), end("B", "i1")),
        // Dans l'autre sens.
        ("two", end("B", "i2"), end("A", "i2")),
        ("bc", end("B", "i6"), end("C", "i2")),
    ];
    let links = links.map(|(name, a, b)| Link::new(id(name), a, b, Medium::Copper));
    let access = PortVlans {
        mode: PortMode::Access,
        ..trunk()
    };
    let group = |name: &str, device: &str, members: &str, vlans| {
        let mut group = Aggregate::new(id(name), id(device), name, ids(members));
        group.vlans = vlans;
        group
    };
    Document::new("", devices, links.to_vec())
        .unwrap()
        .with_aggregates(vec![
            group("Po1", "A", "i1 i2", Some(access)),
            group("Po7", "B", "i1 i2 i3", None),
            group("Po9", "B", "i5", None),
        ])
        .unwrap()
}

/// Le nouveau port prend la place de l'ancien dans l'agrégat. Câble et agrégat vont dans le même pas, et rien d'autre ne change : ni
/// les VLAN de l'agrégat, ni ceux des ports, ni l'autre câble, ni l'autre agrégat.
#[test]
fn le_nouveau_port_entre_dans_l_agregat_et_l_ancien_en_sort() {
    let start = pair();
    for (link, side, port, members) in [
        ("one", Side::Source, existing("i4"), "i4 i2"),
        ("two", Side::Destination, existing("i4"), "i1 i4"),
        ("two", Side::Destination, PlugPort::New(PortKind::Copper), "i1 ?"),
    ] {
        let is_new = matches!(port, PlugPort::New(_));
        let command = change(link, side, port);
        let (next, report) = done(&start, &command, &mut Ids::seeded(1));
        let moved = next.links().iter().find(|one| one.id == id(link)).unwrap();
        let end = match side {
            Side::Source => &moved.a,
            Side::Destination => &moved.b,
        };
        let new = end.interface.clone().unwrap();
        let members = members
            .split(' ')
            .map(|one| if one == "?" { new.clone() } else { id(one) });
        let mut expected = start.aggregates().to_vec();
        expected[0].members = members.collect();
        assert_eq!(next.aggregates(), expected);
        let same = next
            .links()
            .iter()
            .zip(start.links())
            .filter(|(after, before)| after == before);
        assert_eq!(same.count(), 2);
        // Un port ajouté arrive sans VLAN : ceux de l'agrégat valent pour lui.
        let mut devices = next.devices().to_vec();
        if is_new {
            let added = devices[0].interfaces.pop().unwrap();
            assert_eq!((added.id, added.vlans), (new, None));
        }
        assert_eq!(devices, start.devices());
        assert_eq!(report.linked.unwrap().id, id(link));
        // Un seul pas, qui se défait.
        let patch = plan(&start, &command, &mut Ids::seeded(1)).unwrap().patch;
        assert_eq!((patch.links.len(), patch.aggregates.len()), (1, 1));
        assert_eq!(next.apply(&patch.reversed()).unwrap(), start);
    }
}

/// Un port libre du même agrégat prend le câble sans que l'agrégat change, même si les autres sont câblés.
#[test]
fn un_cable_change_de_port_dans_son_agregat() {
    let start = pair();
    let menu = port_changes(&start, &id("one"), Side::Destination).unwrap();
    let blocks: Vec<_> = menu.ports.iter().map(|port| port.block.clone()).collect();
    let (taken, theirs) = (Some(PortBlock::Taken), Some(PortBlock::Bundled("Po9".to_owned())));
    assert_eq!(blocks, [None, taken.clone(), None, None, theirs, taken, None]);
    assert!(menu.ports[0].is_own && menu.free == 4);
    let (next, _) = done(
        &start,
        &change("one", Side::Destination, existing("i3")),
        &mut Ids::seeded(1),
    );
    assert_eq!(next.links()[0].b.interface, Some(id("i3")));
    assert_eq!(next.aggregates(), start.aggregates());
    // Le même port ne fait aucun pas.
    let same = plan(
        &start,
        &change("one", Side::Destination, existing("i1")),
        &mut Ids::seeded(1),
    );
    assert_eq!(same, Ok(Transaction::default()));
}

/// Ce que le menu montre pris, la commande le refuse, pour la même raison.
#[test]
fn un_port_pris_ou_d_un_autre_agregat_se_refuse_au_faisceau() {
    let start = pair();
    let menu = port_changes(&start, &id("one"), Side::Destination).unwrap();
    let mut refusals = 0;
    for port in &menu.ports {
        let command = change("one", Side::Destination, PlugPort::Existing(port.id.clone()));
        let done = plan(&start, &command, &mut Ids::seeded(1));
        match &port.block {
            None => assert!(done.is_ok(), "{}", port.name),
            Some(block) => {
                refusals += 1;
                let refusal = Refusal::PortBlocked {
                    side: Side::Destination,
                    port: port.name.clone(),
                    block: block.clone(),
                };
                assert_eq!(done, Err(refusal));
            }
        }
    }
    assert_eq!(refusals, 3);
    // Sans port, le câble sortirait de l'agrégat.
    let refusal = refused(&start, &change("one", Side::Source, PlugPort::Unnamed));
    assert_eq!(refusal, bundled(Side::Source, "1/1", "Po1"));
}

/// Un agrégat d'un seul port le reste : il ne se vide jamais.
#[test]
fn un_agregat_ne_se_vide_jamais() {
    let start = net();
    let groups = vec![Aggregate::new(id("po"), id("A"), "Po1", ids("i1"))];
    let start = start.with_aggregates(groups).unwrap();
    for port in ["i2", "i3"] {
        let (next, _) = done(
            &start,
            &change("ab", Side::Source, existing(port)),
            &mut Ids::seeded(1),
        );
        assert_eq!(next.aggregates()[0].members, ids(port));
    }
}

/// Un port partagé parle à plusieurs câbles. Il n'entre pas dans un agrégat si un autre câble y est : ce câble en prendrait les VLAN.
/// Et il n'en sort pas tant qu'un autre câble s'en sert.
#[test]
fn un_port_partage_ne_fait_pas_changer_les_autres_cables() {
    let start = pair();
    let mut devices = start.devices().to_vec();
    devices[1].interfaces[5].shared = true;
    devices[1].interfaces[6].shared = true;
    devices[1].interfaces[0].shared = true;
    let mut links = start.links().to_vec();
    let mut third = links[2].clone();
    (third.id, third.a.interface) = (id("third"), Some(id("i1")));
    third.b.interface = Some(id("i4"));
    links.push(third);
    let made = |groups: Vec<Aggregate>| {
        let document = Document::new("", devices.clone(), links.clone()).unwrap();
        document.with_aggregates(groups).unwrap()
    };
    let shared = made(start.aggregates().to_vec());
    // Le port 6 a un câble vers C, le port 7 n'en a pas.
    let taken = refused(&shared, &change("one", Side::Destination, existing("i6")));
    let (side, port, block) = (Side::Destination, "1/6".to_owned(), PortBlock::Taken);
    assert_eq!(taken, Refusal::PortBlocked { side, port, block });
    let command = change("one", Side::Destination, existing("i7"));
    let (next, _) = done(&shared, &command, &mut Ids::seeded(1));
    assert_eq!(next.aggregates()[1].members, ids("i1 i2 i3 i7"));
    // Plein, l'agrégat ne peut pas garder les deux.
    let mut groups = start.aggregates().to_vec();
    groups[1].members = (4..=MAX_MEMBERS).map(|rank| id(&format!("x{rank}"))).collect();
    groups[1].members.extend(ids("i1 i2 i3"));
    assert_eq!(groups[1].members.len(), MAX_MEMBERS);
    let refusal = refused(&made(groups), &command);
    let (port, block) = ("1/1".to_owned(), PortBlock::Taken);
    assert_eq!(refusal, Refusal::PortBlocked { side, port, block });
}

/// Un autre câble lit les VLAN d'un port partagé : on n'y écrit jamais rien.
#[test]
fn un_port_partage_ne_recoit_pas_de_vlan() {
    for is_elsewhere in [false, true] {
        let start = net();
        let mut devices = start.devices().to_vec();
        devices[1].interfaces[0].vlans = Some(trunk());
        // Le port 2 de B porte déjà « bc » ; ou un câble d'une autre page.
        let shared = if is_elsewhere { 2 } else { 1 };
        devices[1].interfaces[shared].shared = true;
        devices[1].interfaces[shared].wired_elsewhere = is_elsewhere;
        // Partagé sans câble, il en attend d'autres.
        devices[1].interfaces[3].shared = true;
        let start = Document::new("", devices, start.links().to_vec()).unwrap();
        for port in [start.devices()[1].interfaces[shared].id.as_str(), "i4"] {
            for command in [
                change("ab", Side::Destination, existing(port)),
                elsewhere("ab", Side::Destination, on("B", port)),
            ] {
                let (next, _) = done(&start, &command, &mut Ids::seeded(1));
                assert_eq!(next.links()[0].b.interface, Some(id(port)));
                assert_eq!(next.devices(), start.devices());
            }
        }
    }
}

/// Un câble qui boucle sur son équipement peut changer de port, sauf pour celui de son autre bout.
#[test]
fn une_boucle_reste_une_boucle() {
    let start = net();
    let mut devices = start.devices().to_vec();
    devices[0].interfaces[0].vlans = Some(trunk());
    let mut link = start.links()[0].clone();
    link.b = End {
        device: id("A"),
        interface: Some(id("i2")),
    };
    let start = Document::new("", devices, vec![link]).unwrap();
    for (side, other, name) in [(Side::Source, "i2", "1/2"), (Side::Destination, "i1", "1/1")] {
        let menu = port_changes(&start, &id("ab"), side).unwrap();
        let blocked: Vec<_> = menu.ports.iter().filter(|port| port.block.is_some()).collect();
        assert_eq!(blocked.len(), 1);
        assert_eq!(
            (&blocked[0].id, &blocked[0].block),
            (&id(other), &Some(PortBlock::OtherEnd))
        );
        let refusal = refused(&start, &change("ab", side, existing(other)));
        let block = PortBlock::OtherEnd;
        let port = name.to_owned();
        assert_eq!(refusal, Refusal::PortBlocked { side, port, block });
        assert_eq!(
            refused(&start, &elsewhere("ab", side, on("A", other))),
            Refusal::SamePort
        );
        for port in [existing("i3"), PlugPort::New(PortKind::Copper)] {
            let (next, report) = done(&start, &change("ab", side, port), &mut Ids::seeded(1));
            let (old, new) = (&start.links()[0], &next.links()[0]);
            let kept = match side {
                Side::Source => (&old.b, &new.b),
                Side::Destination => (&old.a, &new.a),
            };
            assert_eq!(kept.0, kept.1);
            assert!(new.a.device == new.b.device && new.a.interface != new.b.interface);
            assert_eq!(report.linked.unwrap().devices, ["A", "A"]);
        }
    }
    // Une boucle ne se crée toujours pas.
    let to = elsewhere("ab", Side::Destination, on("A", "i4"));
    assert_eq!(refused(&net(), &to), Refusal::SameDevice);
}
