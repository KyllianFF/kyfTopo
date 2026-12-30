//! Poser un équipement.

use crate::{Added, Counted, Ids, Refusal, Report, Transaction, shift};
use kyf_model::{
    Aggregate, Change, Device, Document, Link, MAX_ALL_INTERFACES, MAX_ALL_WAYPOINTS, MAX_COORDINATE,
    MAX_OBJECTS, Patch, Position,
};
use std::collections::HashSet;

/// Deux équipements plus proches que cela, en largeur et en hauteur, se gênent.
const ROOM: Position = Position { x: 100.0, y: 90.0 };
/// Pas de la recherche d'une place libre : un nombre entier de cases, pour rester sur la grille.
const STEP: f64 = 120.0;
/// Tours de cette recherche, au plus.
const TURNS: i32 = 6;

pub fn plan(document: &Document, kind: &str, at: Position, ids: &mut Ids) -> Result<Transaction, Refusal> {
    let Some(model) = kyf_catalog::find(kind) else {
        return Err(Refusal::UnknownKind(kind.to_owned()));
    };
    shift::readable(at)?;
    let names: HashSet<&str> = document.devices().iter().map(|device| &*device.name).collect();
    let mut rank = 1;
    let name = loop {
        let name = format!("{} {rank}", model.prefix);
        if !names.contains(name.as_str()) {
            break name;
        }
        rank += 1;
    };
    let mut taken = Ids::taken(document);
    let device = Device {
        interfaces: model.interfaces(|| ids.draw("i", &mut taken)),
        ..Device::new(
            ids.draw("d", &mut taken),
            model.key,
            name,
            shift::place(Position::default(), at),
        )
    };
    arrive(document, vec![device], Vec::new(), Vec::new())
}

/// Tout ce qui arrive, à la suite de ce qui est déjà là. Refusé en entier s'il n'y a pas la place.
pub fn arrive(
    document: &Document,
    devices: Vec<Device>,
    links: Vec<Link>,
    aggregates: Vec<Aggregate>,
) -> Result<Transaction, Refusal> {
    let ports = |devices: &[Device]| -> usize { devices.iter().map(|device| device.interfaces.len()).sum() };
    let points = |links: &[Link]| -> usize { links.iter().map(|link| link.waypoints.len()).sum() };
    let (old_devices, old_links, old_aggregates) =
        (document.devices(), document.links(), document.aggregates());
    for (what, old, new, most) in [
        (Counted::Devices, old_devices.len(), devices.len(), MAX_OBJECTS),
        (Counted::Links, old_links.len(), links.len(), MAX_OBJECTS),
        (
            Counted::Aggregates,
            old_aggregates.len(),
            aggregates.len(),
            MAX_OBJECTS,
        ),
        (
            Counted::Interfaces,
            ports(old_devices),
            ports(&devices),
            MAX_ALL_INTERFACES,
        ),
        (
            Counted::Waypoints,
            points(old_links),
            points(&links),
            MAX_ALL_WAYPOINTS,
        ),
    ] {
        // Un schéma déjà trop plein n'empêche pas d'y ajouter autre chose.
        if new > 0 && old + new > most {
            return Err(Refusal::TooMany { what, most });
        }
    }
    let added = devices.iter().map(|device| Added {
        id: device.id.clone(),
        kind: device.kind.clone(),
        name: device.name.clone(),
    });
    let report = Report {
        added: added.collect(),
        ..Report::default()
    };
    let patch = Patch {
        devices: after(old_devices.len(), devices),
        links: after(old_links.len(), links),
        aggregates: after(old_aggregates.len(), aggregates),
    };
    Ok(Transaction { patch, report })
}

/// Des objets ajoutés après les `count` premiers.
fn after<T>(count: usize, objects: Vec<T>) -> Vec<Change<T>> {
    let ranks = count..;
    ranks
        .zip(objects)
        .map(|(rank, object)| Change::added(rank, object))
        .collect()
}

/// Une place libre près de `near`, pour une pose sans pointeur : celle-ci, sinon en spirale autour, comme dans kyfRev. Si tout est
/// pris, `near`. Sur la grille, le résultat y reste.
pub fn free_place(document: &Document, near: Position) -> Position {
    let is_free = |place: &Position| {
        let is_inside = place.x.abs() <= MAX_COORDINATE && place.y.abs() <= MAX_COORDINATE;
        let mut others = document.devices().iter().map(|device| device.position);
        is_inside
            && !others.any(|other| (other.x - place.x).abs() < ROOM.x && (other.y - place.y).abs() < ROOM.y)
    };
    let mut places = (0..=TURNS).flat_map(|turn| {
        let ring = move |(x, y): &(i32, i32)| x.abs().max(y.abs()) == turn;
        let all = (-turn..=turn).flat_map(move |x| (-turn..=turn).map(move |y| (x, y)));
        all.filter(ring).map(|(x, y)| Position {
            x: near.x + f64::from(x) * STEP,
            y: near.y + f64::from(y) * STEP,
        })
    });
    places.find(is_free).unwrap_or(near)
}
