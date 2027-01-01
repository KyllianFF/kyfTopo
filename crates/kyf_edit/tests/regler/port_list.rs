//! Les ports que l'on ajoute et que l'on retire, et les VLAN que l'on déclare.

use crate::{done, id, idle, office, port, refused, set_ports, vlan};
use kyf_edit::{Command, Counted, History, Ids, PortSetting, PortUse, Refusal, VlanSetting, plan, port_use};
use kyf_model::{Color, Device, Document, Interface, MAX_INTERFACES, MAX_SHORT_TEXT, PortKind, Position};

fn add(device: &str) -> Command {
    Command::AddPort { device: id(device) }
}

fn remove(device: &str, port: &str) -> Command {
    Command::RemovePort {
        device: id(device),
        port: id(port),
    }
}

fn declare(number: u16, name: &str) -> Command {
    Command::DeclareVlan {
        number: vlan(number).unwrap(),
        name: name.to_owned(),
        color: Some(Color([1, 2, 3])),
    }
}

fn with(kinds: &[PortKind]) -> Document {
    let ports = kinds.iter().enumerate().map(|(rank, kind)| Interface {
        kind: *kind,
        ..Interface::new(id(&format!("p{rank}")), format!("if{rank}"))
    });
    let device = Device {
        interfaces: ports.collect(),
        ..Device::new(id("a"), "switch", "A", Position { x: 0.0, y: 0.0 })
    };
    Document::new("Bureau", vec![device], Vec::new()).unwrap()
}

#[test]
fn un_port_ajoute_est_libre_et_le_dernier() {
    let start = office();
    let planned = plan(&start, &add("b"), &mut Ids::seeded(1)).unwrap();
    let next = start.apply(&planned.patch).unwrap();
    let ports = &next.device(&id("b")).unwrap().interfaces;
    let new = ports.last().unwrap();
    assert_eq!((ports.len(), &*new.name), (5, "p5"));
    assert_eq!(planned.report.port.as_ref(), Some(&new.id));
    assert_eq!(port_use(&next, &id("b"), new), None);
    assert_eq!(next.apply(&planned.patch.reversed()).unwrap(), start);
    // Un second a le nom suivant ; le retirer rend le schéma d'avant.
    let more = plan(&next, &add("b"), &mut Ids::seeded(2)).unwrap();
    let more = next.apply(&more.patch).unwrap();
    let last = more.device(&id("b")).unwrap().interfaces.last().unwrap();
    assert_eq!(last.name, "p6");
    let back = plan(&more, &remove("b", last.id.as_str()), &mut Ids::seeded(3)).unwrap();
    assert_eq!(more.apply(&back.patch).unwrap(), next);
    assert!(matches!(refused(&start, &add("z")), Refusal::UnknownObject(_)));
}

#[test]
fn un_port_ajoute_est_du_genre_des_autres() {
    use PortKind::{Copper, Fiber, Radio};
    for (kinds, wanted) in [
        (&[][..], Copper),
        (&[Radio, Radio, Radio], Copper),
        (&[Copper, Fiber, Fiber, Radio, Radio, Radio], Fiber),
        (&[Fiber, Copper], Fiber),
    ] {
        let start = with(kinds);
        let planned = plan(&start, &add("a"), &mut Ids::seeded(1)).unwrap();
        let next = start.apply(&planned.patch).unwrap();
        assert_eq!(
            next.devices()[0].interfaces.last().unwrap().kind,
            wanted,
            "{kinds:?}"
        );
    }
    let full = with(&[PortKind::Copper; MAX_INTERFACES]);
    assert_eq!(
        refused(&full, &add("a")),
        Refusal::TooMany {
            what: Counted::Interfaces,
            most: MAX_INTERFACES
        }
    );
}

#[test]
fn un_port_qui_sert_reste_et_dit_pourquoi() {
    let start = office();
    let why = |start: &Document, device: &str, port: &str| match refused(start, &remove(device, port)) {
        Refusal::PortInUse { port: name, by } => {
            assert_eq!(name, port);
            by
        }
        other => panic!("{other:?}"),
    };
    assert_eq!(why(&start, "b", "p3"), PortUse::Cable("a".to_owned()));
    // Le câble passe avant l'agrégat : c'est lui qu'il faut retirer d'abord.
    assert_eq!(why(&start, "a", "p1"), PortUse::Cable("b".to_owned()));
    // Sans ses câbles, il est encore dans l'agrégat.
    let bare = Command::Delete {
        objects: vec![id("l1"), id("l2")],
    };
    let planned = plan(&start, &bare, &mut Ids::seeded(1)).unwrap();
    let bare = start.apply(&planned.patch).unwrap();
    assert_eq!(why(&bare, "a", "p1"), PortUse::Bundle("Po1".to_owned()));
    let mut devices = start.devices().to_vec();
    devices[2].interfaces[1].wired_elsewhere = true;
    let away = Document::new("Bureau", devices, Vec::new()).unwrap();
    assert_eq!(why(&away, "c", "p2"), PortUse::OtherPage);
    let next = done_once(&start, &remove("c", "p2"));
    assert_eq!(next.device(&id("c")).unwrap().interfaces.len(), 3);
    assert!(matches!(
        refused(&start, &remove("c", "p9")),
        Refusal::UnknownPort { .. }
    ));
}

/// Retirer deux fois le même port n'a pas de sens : seulement le pas, et son retour.
fn done_once(document: &Document, command: &Command) -> Document {
    let patch = plan(document, command, &mut Ids::seeded(1)).unwrap().patch;
    let next = document.apply(&patch).unwrap();
    assert_eq!(next.apply(&patch.reversed()).unwrap(), *document);
    next
}

/// Le port et son VLAN s'annulent ensemble, et rien d'autre ne se joint.
#[test]
fn une_declaration_se_joint_au_pas_du_port() {
    let start = office();
    let apply = |document: &Document, command: &Command| {
        let patch = plan(document, command, &mut Ids::seeded(1)).unwrap().patch;
        (document.apply(&patch).unwrap(), patch)
    };
    let mut history: History = History::default();
    let (_, alone) = apply(&start, &declare(42, "Vidéo"));
    assert!(history.join(alone.clone()).is_err(), "aucun pas");
    let access = set_ports("b", "p1", PortSetting::Vlans(VlanSetting::Untagged(vlan(42))));
    let (wired, patch) = apply(&start, &access);
    history.push(patch.clone());
    assert_eq!(
        history.join(patch.clone()),
        Err(Box::new(patch)),
        "un objet ne se joint pas"
    );
    let (one, patch) = apply(&wired, &declare(42, "Vidéo"));
    let before = history.weight();
    assert_eq!(history.join(patch), Ok(()));
    let (two, patch) = apply(&one, &declare(7, "Sept"));
    assert_eq!(history.join(patch), Ok(()));
    assert!(history.weight() > before);
    let back = history.undo(&two).unwrap().unwrap().document;
    assert_eq!(back, start);
    assert!(!history.can_undo());
    assert!(history.join(alone).is_err(), "le pas est annulé");
    assert_eq!(history.redo(&back).unwrap().unwrap().document, two);
}

#[test]
fn un_vlan_se_declare_une_fois() {
    let start = office();
    let next = done(&start, &declare(42, " Vidéo\u{202e}\n"));
    let [own] = next.vlans() else { panic!() };
    assert_eq!(
        (own.number.number(), &*own.name, own.color),
        (42, "Vidéo", Some(Color([1, 2, 3])))
    );
    assert_eq!(port(&next, "b", "p1"), port(&start, "b", "p1"));
    // Déjà là sous un autre nom : il garde le sien.
    idle(&next, &declare(42, "Autre"));
    let two = done(&next, &declare(7, ""));
    let numbers: Vec<u16> = two.vlans().iter().map(|vlan| vlan.number.number()).collect();
    assert_eq!(numbers, [42, 7]);
    done(&start, &declare(1, &"é".repeat(MAX_SHORT_TEXT)));
    assert_eq!(
        refused(&start, &declare(1, &"é".repeat(MAX_SHORT_TEXT + 1))),
        Refusal::VlanNameTooLong
    );
}

/// Un port de plus sur un switch continue sa série ; sans série, il a le nom que l'on donne partout.
#[test]
fn un_port_ajoute_continue_la_serie_des_noms() {
    for (names, wanted) in [
        (&["1/1", "1/2", "Mgmt"][..], "1/3"),
        (&["port1", "port2"][..], "port3"),
        (&["1/2", "1/3", "1/1"][..], "1/4"),
        (&["Gi1/0/09", "eth"][..], "Gi1/0/10"),
        (&["WAN", "LAN"][..], "if1"),
        (&["18446744073709551615"][..], "if1"),
        (&[][..], "if1"),
    ] {
        let ports = names.iter().map(|name| Interface::new(id(name), *name));
        let own = Device {
            interfaces: ports.collect(),
            ..Device::new(id("sw"), "switch", "SW", Position { x: 0.0, y: 0.0 })
        };
        let document = Document::new("Série", vec![own], Vec::new()).unwrap();
        let planned = plan(&document, &add("sw"), &mut Ids::seeded(1)).unwrap();
        let document = document.apply(&planned.patch).unwrap();
        let last = document.devices()[0].interfaces.last().unwrap();
        assert_eq!(last.name, wanted, "{names:?}");
    }
}

/// Un VLAN déclaré ne touche à aucun autre réglage du schéma.
#[test]
fn un_vlan_declare_garde_la_description_du_schema() {
    let document = with(&[]).with_description("Siège, deux étages").unwrap();
    let after = done(&document, &declare(42, "Vidéo"));
    assert_eq!(after.vlans().len(), document.vlans().len() + 1);
    assert_eq!(after.description(), "Siège, deux étages");
}
