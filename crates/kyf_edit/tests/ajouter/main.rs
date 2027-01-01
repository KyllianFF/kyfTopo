//! Poser, copier, coller, dupliquer et renommer, sans fenêtre.
#![cfg(test)]

mod add;
mod attach;
mod connect;
mod office;
mod paste;
mod random;
mod reconnect;
mod rename;

use kyf_edit::{Clip, Command, Ids, Plug, PlugPort, Refusal, Report, plan};
use kyf_model::{
    Aggregate, Device, Document, End, Interface, Landing, Link, Medium, ObjectId, PortVlans, Position, VlanId,
};
use std::sync::Arc;

fn id(text: &str) -> ObjectId {
    ObjectId::new(text)
}

fn ids(texts: &str) -> Vec<ObjectId> {
    texts.split_whitespace().map(id).collect()
}

fn at(x: f64, y: f64) -> Position {
    Position { x, y }
}

fn empty() -> Document {
    Document::new("Essai", vec![], vec![]).unwrap()
}

/// Un équipement par nom, tous au même endroit.
fn named(names: &[&str]) -> Document {
    let devices = names.iter().enumerate();
    let devices =
        devices.map(|(rank, name)| Device::new(id(&format!("n{rank}")), "switch", *name, at(0.0, 0.0)));
    Document::new("Essai", devices.collect(), vec![]).unwrap()
}

/// Quatre équipements en ligne, tous réglés : adresses, VLAN, tracés, un verrou, un agrégat dont un seul port est câblé.
fn line() -> Document {
    let devices = ["a", "b", "c", "d"].iter().enumerate().map(|(rank, name)| {
        let port = |port: &str| Interface {
            address: Some(format!("10.0.{rank}.1/24")),
            vlans: Some(PortVlans {
                untagged: VlanId::new(20),
                ..PortVlans::default()
            }),
            ..Interface::new(id(port), port)
        };
        Device {
            address: Some(format!("192.168.0.{rank}")),
            interfaces: vec![port("i1"), port("i2")],
            locked: *name == "b",
            ..Device::new(
                id(name),
                "switch",
                format!("SW {}", rank + 1),
                at(100.0 * rank as f64, 0.0),
            )
        }
    });
    let cable = |name: &str, a: (&str, &str), b: (&str, &str)| {
        let end = |(device, port): (&str, &str)| End {
            device: id(device),
            interface: Some(id(port)),
        };
        Link::new(id(name), end(a), end(b), Medium::MultiModeFiber)
    };
    let mut ab = cable("ab", ("a", "i1"), ("b", "i1"));
    ab.waypoints = vec![at(50.0, 47.3)];
    ab.landing = Some(Landing::Vertical(60.0));
    let cd = cable("cd", ("c", "i1"), ("d", "i1"));
    let mut group = Aggregate::new(id("po"), id("c"), "Po1", ids("i1 i2"));
    group.vlans = Some(PortVlans::default());
    Document::new("Essai", devices.collect(), vec![ab, cd])
        .unwrap()
        .with_aggregates(vec![group])
        .unwrap()
}

fn add(kind: &str, x: f64, y: f64) -> Command {
    Command::Add {
        kind: kind.to_owned(),
        at: at(x, y),
    }
}

fn rename(device: &str, name: &str) -> Command {
    Command::Rename {
        device: id(device),
        name: name.to_owned(),
    }
}

/// Le bout d'un câble sur un port, tous deux donnés par leurs noms.
fn plug(document: &Document, device: &str, port: &str) -> Plug {
    let device = document.devices().iter().find(|one| one.name == device).unwrap();
    let port = device.interfaces.iter().find(|one| one.name == port).unwrap();
    Plug {
        device: device.id.clone(),
        port: PlugPort::Existing(port.id.clone()),
    }
}

fn connect(a: Plug, b: Plug, medium: Option<Medium>) -> Command {
    Command::Connect { a, b, medium }
}

/// Un support, tel que kyfRev l'écrit.
fn medium(text: &str) -> Medium {
    match text {
        "cuivre" => Medium::Copper,
        "fibre-monomode" => Medium::SingleModeFiber,
        "fibre-multimode" => Medium::MultiModeFiber,
        "aoc" => Medium::Aoc,
        "dac" => Medium::Dac,
        "fibre-channel" => Medium::FibreChannel,
        "operateur" => Medium::Wan,
        "virtuel" => Medium::Virtual,
        "console" => Medium::Console,
        "usb" => Medium::Usb,
        other => panic!("{other}"),
    }
}

fn copy(document: &Document, objects: &str) -> Arc<Clip> {
    Arc::new(Clip::copy(document, &ids(objects)).unwrap().unwrap())
}

/// Le document d'après, et le compte rendu. Annuler rend toujours celui d'avant.
fn done(document: &Document, command: &Command, ids: &mut Ids) -> (Document, Report) {
    let transaction = plan(document, command, ids).unwrap();
    let next = document.apply(&transaction.patch).unwrap();
    assert_eq!(next.apply(&transaction.patch.reversed()).unwrap(), *document);
    (next, transaction.report)
}

fn refused(document: &Document, command: &Command) -> Refusal {
    plan(document, command, &mut Ids::seeded(1)).unwrap_err()
}

fn names(document: &Document) -> Vec<&str> {
    document.devices().iter().map(|device| &*device.name).collect()
}
