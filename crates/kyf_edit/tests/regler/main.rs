//! Régler un équipement, ses ports et ses câbles, sans fenêtre.
#![cfg(test)]

mod arrange;
mod bundles;
mod cables;
mod details;
mod devices;
mod port_list;
mod ports;
mod random;
mod vlans;
mod voice;

use kyf_edit::{Command, Ids, PortSetting, Refusal, Transaction, VlanSetting, plan};
use kyf_model::{
    Aggregate, Device, Document, End, Interface, Link, Medium, ObjectId, PortMode, PortVlans, Position,
    Speed, VlanId, VlanList,
};

fn id(text: &str) -> ObjectId {
    ObjectId::new(text)
}

fn ids(texts: &str) -> Vec<ObjectId> {
    texts.split_whitespace().map(id).collect()
}

fn vlan(number: u16) -> Option<VlanId> {
    Some(VlanId::new(number).unwrap())
}

fn list(text: &str) -> Option<VlanList> {
    Some(VlanList::parse(text).unwrap())
}

fn speed(mbits: u32) -> Option<Speed> {
    Some(Speed::from_mbits(mbits).unwrap())
}

fn trunk(tagged: &str) -> Option<PortVlans> {
    Some(PortVlans {
        mode: PortMode::Trunk,
        untagged: None,
        tagged: list(tagged),
        voice: None,
    })
}

/// Trois switchs de quatre ports. `a` a deux agrégats : `Po1`, avec ses VLAN, sur p1 et p2 ; `Po2`, sans, sur p3. `b` est
/// verrouillé, son port p4 est partagé par deux câbles. Le câble `nu` n'a de port qu'à un bout.
fn office() -> Document {
    let devices = ["a", "b", "c"].map(|name| Device {
        locked: name == "b",
        interfaces: ["p1", "p2", "p3", "p4"]
            .map(|port| Interface {
                shared: name == "b" && port == "p4",
                ..Interface::new(id(port), port)
            })
            .to_vec(),
        ..Device::new(id(name), "switch", name, Position { x: 0.0, y: 0.0 })
    });
    let cable = |name: &str, a: (&str, &str), b: (&str, &str)| {
        let end = |(device, port): (&str, &str)| End {
            device: id(device),
            interface: (!port.is_empty()).then(|| id(port)),
        };
        Link::new(id(name), end(a), end(b), Medium::Copper)
    };
    let links = vec![
        cable("l1", ("a", "p1"), ("b", "p1")),
        cable("l2", ("a", "p2"), ("b", "p2")),
        cable("l3", ("a", "p3"), ("b", "p3")),
        cable("l4", ("a", "p4"), ("b", "p4")),
        cable("l5", ("c", "p4"), ("b", "p4")),
        cable("nu", ("c", "p1"), ("a", "")),
        cable("perdu", ("c", "p9"), ("a", "p4")),
    ];
    let mut one = Aggregate::new(id("po1"), id("a"), "Po1", ids("p1 p2"));
    one.vlans = trunk("10,20");
    let two = Aggregate::new(id("po2"), id("a"), "Po2", ids("p3"));
    Document::new("Bureau", devices.to_vec(), links)
        .unwrap()
        .with_aggregates(vec![one, two])
        .unwrap()
}

fn port<'a>(document: &'a Document, device: &str, port: &str) -> &'a Interface {
    let device = document.device(&id(device)).unwrap();
    device.interfaces.iter().find(|one| one.id == id(port)).unwrap()
}

fn set_ports(device: &str, ports: &str, setting: PortSetting) -> Command {
    Command::SetPorts {
        device: id(device),
        ports: ids(ports),
        setting,
    }
}

fn set_link_vlans(objects: &str, setting: VlanSetting) -> Command {
    Command::SetLinkVlans {
        objects: ids(objects),
        setting,
    }
}

/// Le document d'après. La commande fait un pas, annuler rend tout, et la rejouer ne fait plus rien.
fn done(document: &Document, command: &Command) -> Document {
    let patch = plan(document, command, &mut Ids::seeded(1)).unwrap().patch;
    assert!(!patch.is_empty(), "{command:?}");
    let next = document.apply(&patch).unwrap();
    assert_eq!(next.apply(&patch.reversed()).unwrap(), *document);
    idle(&next, command);
    next
}

/// Aucun pas à annuler.
fn idle(document: &Document, command: &Command) {
    let planned = plan(document, command, &mut Ids::seeded(1)).unwrap();
    assert_eq!(planned, Transaction::default(), "{command:?}");
}

fn refused(document: &Document, command: &Command) -> Refusal {
    plan(document, command, &mut Ids::seeded(1)).unwrap_err()
}
