//! Le contenu du tiroir des propriétés, ce qu'on y tape, et ce que le fichier en garde.
#![cfg(test)]

mod bundles;
mod content;
mod files;
mod front;
mod inventory;
mod network;
mod port_list;
mod typed;

use kyf_app::session::Session;
use kyf_edit::Command;
use kyf_model::{
    Aggregate, Device, Document, End, Interface, Link, Medium, ObjectId, PortMode, PortVlans, Position,
    Speed, VlanId, VlanList,
};

fn id(text: &str) -> ObjectId {
    ObjectId::new(text)
}

fn vlans(mode: PortMode, untagged: Option<u16>, tagged: Option<&str>) -> Option<PortVlans> {
    Some(PortVlans {
        mode,
        untagged: untagged.map(|number| VlanId::new(number).unwrap()),
        tagged: tagged.map(|text| VlanList::parse(text).unwrap()),
        voice: None,
    })
}

/// Un port, son débit et ses VLAN.
fn port(name: &str, mbits: u32, vlans: Option<PortVlans>) -> Interface {
    Interface {
        speed: Speed::from_mbits(mbits),
        vlans,
        ..Interface::new(id(name), name)
    }
}

fn device(name: &str, ports: Vec<Interface>) -> Device {
    Device {
        interfaces: ports,
        ..Device::new(id(name), "switch", name, Position { x: 0.0, y: 0.0 })
    }
}

fn link(name: &str, a: (&str, &str), b: (&str, &str)) -> Link {
    let end = |(device, port): (&str, &str)| End {
        device: id(device),
        interface: (!port.is_empty()).then(|| id(port)),
    };
    Link::new(id(name), end(a), end(b), Medium::Copper)
}

fn document(devices: Vec<Device>, links: Vec<Link>, aggregates: Vec<Aggregate>) -> Document {
    let document = Document::new("Bureau", devices, links).unwrap();
    document.with_aggregates(aggregates).unwrap()
}

/// Joue une commande qui change quelque chose.
fn play(session: &mut Session, command: &Command) {
    assert!(session.play(command).unwrap().is_some(), "{command:?}");
}
