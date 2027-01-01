//! Poser un équipement.

use crate::{Added, Counted, Ids, Refusal, Report, Transaction, shift};
use kyf_model::{Aggregate, Change, Device, Document, Link, MAX_COORDINATE, Patch, Position, one_line};
use std::collections::HashSet;

/// Deux équipements plus proches que cela, en largeur et en hauteur, se gênent.
pub(crate) const ROOM: Position = Position { x: 100.0, y: 90.0 };
/// Pas de la recherche d'une place libre : un nombre entier de cases, pour rester sur la grille.
pub(crate) const STEP: f64 = 120.0;
/// Tours de cette recherche, au plus.
const TURNS: i32 = 6;

pub fn plan(document: &Document, kind: &str, at: Position, ids: &mut Ids) -> Result<Transaction, Refusal> {
    let device = device(document, kind, at, ids)?;
    Ok(arrive(document, vec![device], Vec::new(), Vec::new()))
}

/// Un équipement neuf de ce type, à cette place. Le document a la place de le recevoir. Un refus ne tire aucun identifiant.
pub fn device(document: &Document, kind: &str, at: Position, ids: &mut Ids) -> Result<Device, Refusal> {
    let Some(model) = kyf_catalog::find(kind) else {
        return Err(Refusal::UnknownKind(kind.to_owned()));
    };
    shift::readable(at)?;
    room(
        document,
        &[(Counted::Devices, 1), (Counted::Interfaces, model.port_count())],
    )?;
    let names: HashSet<String> = document
        .devices()
        .iter()
        .map(|device| one_line(&device.name))
        .collect();
    let mut rank = 1;
    let name = loop {
        let name = format!("{} {rank}", model.prefix);
        if !names.contains(&name) {
            break name;
        }
        rank += 1;
    };
    let mut taken = Ids::taken(document);
    Ok(Device {
        interfaces: model.interfaces(|| ids.draw("i", &mut taken)),
        ..Device::new(
            ids.draw("d", &mut taken),
            model.key,
            name,
            shift::place(Position::default(), at),
        )
    })
}

/// Tout ce qui arrive, à la suite de ce qui est déjà là. La place est à vérifier avant : voir [`room`].
pub fn arrive(
    document: &Document,
    devices: Vec<Device>,
    links: Vec<Link>,
    aggregates: Vec<Aggregate>,
) -> Transaction {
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
        devices: after(document.devices().len(), devices),
        links: after(document.links().len(), links),
        aggregates: after(document.aggregates().len(), aggregates),
        ..Patch::default()
    };
    Transaction { patch, report }
}

pub fn ports(devices: &[Device]) -> usize {
    devices.iter().map(|device| device.interfaces.len()).sum()
}

pub fn points(links: &[Link]) -> usize {
    links.iter().map(Link::waypoint_count).sum()
}

/// Refuse ce qui dépasserait les bornes du document.
pub fn room(document: &Document, new: &[(Counted, usize)]) -> Result<(), Refusal> {
    for &(what, new) in new {
        let most = what.most();
        let old = match what {
            Counted::Devices => document.devices().len(),
            Counted::Links => document.links().len(),
            Counted::Aggregates => document.aggregates().len(),
            Counted::Interfaces => ports(document.devices()),
            Counted::Waypoints => points(document.links()),
            Counted::Pages => document.pages().len(),
            Counted::Presences => {
                let others = document.devices().iter().map(|device| device.elsewhere.len());
                document.devices().len() + others.sum::<usize>()
            }
            Counted::Traces => document.links().iter().map(|link| link.elsewhere.len()).sum(),
        };
        if new > 0 && old + new > most {
            return Err(Refusal::TooMany { what, most });
        }
    }
    Ok(())
}

/// Des objets ajoutés après les `count` premiers.
fn after<T>(count: usize, objects: Vec<T>) -> Vec<Change<T>> {
    let ranks = count..;
    ranks
        .zip(objects)
        .map(|(rank, object)| Change::added(rank, object))
        .collect()
}

/// Vrai si deux équipements à ces places se gênent.
pub fn is_near(one: Position, other: Position) -> bool {
    (one.x - other.x).abs() < ROOM.x && (one.y - other.y).abs() < ROOM.y
}

/// Vrai si cette place est dans le plan.
pub fn is_inside(place: Position) -> bool {
    place.x.abs() <= MAX_COORDINATE && place.y.abs() <= MAX_COORDINATE
}

/// Les places autour de `near`, en spirale, de case en case : elle d'abord.
pub fn around(near: Position) -> impl Iterator<Item = Position> {
    (0..=TURNS).flat_map(move |turn| {
        let ring = move |(x, y): &(i32, i32)| x.abs().max(y.abs()) == turn;
        let all = (-turn..=turn).flat_map(move |x| (-turn..=turn).map(move |y| (x, y)));
        all.filter(ring).map(move |(x, y)| Position {
            x: near.x + f64::from(x) * STEP,
            y: near.y + f64::from(y) * STEP,
        })
    })
}

/// Une place libre près de `near`, pour une pose sans pointeur : celle-ci, sinon en spirale autour, comme dans kyfRev. Si tout est
/// pris, `near`. Sur la grille, le résultat y reste.
pub fn free_place(document: &Document, near: Position) -> Position {
    free_place_in(document, near, |_| true).unwrap_or(near)
}

/// Comme [`free_place`], parmi les places que `fits` accepte. `None` s'il n'y en a pas de libre.
pub fn free_place_in(
    document: &Document,
    near: Position,
    fits: impl Fn(&Position) -> bool,
) -> Option<Position> {
    let is_free = |place: &Position| {
        let mut others = document.devices().iter().map(|device| device.position);
        is_inside(*place) && !others.any(|other| is_near(other, *place))
    };
    around(near).find(|place| fits(place) && is_free(place))
}
