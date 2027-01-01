//! Ce que le tiroir dit des VLAN d'un port en agrégat : ils sont ceux de tout l'agrégat.

use super::{device_named, quoted};
use kyf_edit::vlan_owner;
use kyf_model::{Aggregate, Document, Interface, Link, ObjectId};

/// À dire avant la frappe, sous les VLAN de ces ports : pour quels agrégats ils valent, et ce que des ports gardent sans effet. Vide si
/// aucun n'est dans un agrégat.
pub fn port_notes(document: &Document, device: &ObjectId, ports: &[ObjectId]) -> Vec<String> {
    let mut owners: Vec<&Aggregate> = Vec::new();
    for owner in ports.iter().filter_map(|port| vlan_owner(document, device, port)) {
        if !owners.iter().any(|one| one.id == owner.id) {
            owners.push(owner);
        }
    }
    let notes = owners.iter().map(|one| match &*quoted(&one.name) {
        "" => "Vaut pour tout l'agrégat.".to_owned(),
        name => format!("Vaut pour tout l'agrégat {name}."),
    });
    notes.chain(kept(document, &owners)).collect()
}

/// La même chose pour un câble, dont chaque bout peut être dans un agrégat.
pub(super) fn cable_notes(document: &Document, link: &Link, owners: [Option<&Aggregate>; 2]) -> Vec<String> {
    let whole = |one: &Aggregate, device: &ObjectId| {
        let device = document.device(device).map_or("", |device| &device.name);
        let whose = match &*quoted(device) {
            "" => "d'un équipement sans nom".to_owned(),
            _ => format!("de {}", quoted(&device_named(device))),
        };
        format!("{} {whose}", quoted(&one.name)).trim_start().to_owned()
    };
    let (a, b) = (&link.a.device, &link.b.device);
    let note = match owners {
        [None, None] => return Vec::new(),
        [Some(one), None] => format!("Vaut pour tout l'agrégat {}.", whole(one, a)),
        [None, Some(one)] => format!("Vaut pour tout l'agrégat {}.", whole(one, b)),
        [Some(one), Some(two)] => format!("Vaut pour les agrégats {} et {}.", whole(one, a), whole(two, b)),
    };
    let owners: Vec<&Aggregate> = owners.into_iter().flatten().collect();
    [note].into_iter().chain(kept(document, &owners)).collect()
}

/// Les VLAN que des ports gardent, et que leur agrégat remplace.
fn kept(document: &Document, owners: &[&Aggregate]) -> Option<String> {
    let mut ports = owners.iter().flat_map(|owner| {
        let ports = document
            .device(&owner.device)
            .into_iter()
            .flat_map(|device| &device.interfaces);
        ports.filter(|port| {
            owner.members.contains(&port.id)
                && vlan_owner(document, &owner.device, &port.id).is_some_and(|one| one.id == owner.id)
        })
    });
    let mut ports = ports.by_ref().filter_map(|port| Some((port, numbers(port)?)));
    let (port, numbers) = ports.next()?;
    Some(if ports.next().is_some() {
        "Des ports gardent leurs propres VLAN, sans effet tant qu'ils sont dans l'agrégat.".to_owned()
    } else {
        format!(
            "Le port {} garde ses propres VLAN ({numbers}), sans effet tant qu'il est dans l'agrégat.",
            super::port_named(&port.name)
        )
    })
}

/// Tous les numéros d'un port, le non tagué d'abord. `None` : il n'en a aucun.
fn numbers(port: &Interface) -> Option<String> {
    let vlans = port.vlans.as_ref()?;
    let untagged = vlans.untagged.map(|own| own.to_string());
    let tagged = vlans.tagged.as_ref().map(|own| own.to_string());
    let all: Vec<String> = untagged.into_iter().chain(tagged).collect();
    (!all.is_empty()).then(|| quoted(&all.join(",")))
}
