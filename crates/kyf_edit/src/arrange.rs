//! Aligner et espacer des équipements choisis.

use crate::{Refusal, Transaction, shift};
use kyf_model::{Change, Device, DeviceSize, Document, ObjectId, Patch, Position, Relation};
use std::collections::{HashMap, HashSet};

/// Comment ranger ce qui est choisi.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Arrange {
    /// Sur une même ligne : celle de l'équipement du milieu, ou de celui qui est verrouillé.
    Row,
    /// Sur une même colonne, de la même façon.
    Column,
    /// À écarts égaux, dans le sens où ils s'étendent le plus. Les deux du bout ne bougent pas.
    Spread,
}

impl Arrange {
    /// Combien d'équipements il faut choisir, au moins.
    pub fn least(self) -> usize {
        match self {
            Self::Row | Self::Column => 2,
            Self::Spread => 3,
        }
    }
}

/// Un sens du plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Axis {
    X,
    Y,
}

impl Axis {
    fn of(self, place: Position) -> f64 {
        match self {
            Self::X => place.x,
            Self::Y => place.y,
        }
    }

    /// La même place, à `to` dans ce sens.
    fn at(self, place: Position, to: f64) -> Position {
        match self {
            Self::X => Position { x: to, ..place },
            Self::Y => Position { y: to, ..place },
        }
    }

    fn other(self) -> Self {
        match self {
            Self::X => Self::Y,
            Self::Y => Self::X,
        }
    }
}

/// Un équipement choisi, et son rang dans le document.
type Chosen<'a> = (usize, &'a Device);

/// Côté du dessin d'un équipement, dans l'unité du plan. Le dessin a les mêmes : un essai de l'application le vérifie.
pub fn side(size: DeviceSize) -> f64 {
    match size {
        DeviceSize::Small => 56.0 * 24.0 / 38.0,
        DeviceSize::Normal => 56.0,
        DeviceSize::Large => WIDEST,
    }
}

/// Le plus grand de ces côtés.
const WIDEST: f64 = 56.0 * 52.0 / 38.0;

pub fn plan(document: &Document, chosen: &HashSet<&ObjectId>, how: Arrange) -> Result<Transaction, Refusal> {
    if let Some(done) = crate::areas::arrange(document, chosen, how)? {
        return Ok(done);
    }
    let devices = document.devices().iter().enumerate();
    let devices: Vec<Chosen<'_>> = devices
        .filter(|(_, device)| chosen.contains(&device.id))
        .collect();
    if devices.len() < how.least() {
        return Err(Refusal::TooFew { least: how.least() });
    }
    let places = match how {
        Arrange::Row => aligned(devices, Axis::Y, how)?,
        Arrange::Column => aligned(devices, Axis::X, how)?,
        Arrange::Spread => spread(devices)?,
    };
    let moved: HashMap<usize, Position> = places
        .into_iter()
        .filter(|((_, device), place)| device.position != *place)
        .map(|((rank, _), place)| (rank, place))
        .collect();
    if let Some([one, other]) = touching(document, &moved) {
        return Err(Refusal::Touching {
            devices: [one.name.clone(), other.name.clone()],
        });
    }
    Ok(Transaction {
        patch: patch(document, &moved),
        ..Transaction::default()
    })
}

/// Tous à la même place dans ce sens.
fn aligned(
    mut devices: Vec<Chosen<'_>>,
    axis: Axis,
    how: Arrange,
) -> Result<Vec<(Chosen<'_>, Position)>, Refusal> {
    let locked: Vec<&Device> = devices
        .iter()
        .filter(|(_, device)| device.locked)
        .map(|(_, device)| *device)
        .collect();
    let to = if let Some(first) = locked.first() {
        let to = axis.of(first.position);
        if locked.iter().any(|one| axis.of(one.position) != to) {
            return Err(Refusal::LockedApart {
                how,
                devices: locked.iter().map(|one| one.name.clone()).collect(),
            });
        }
        to
    } else {
        sort(&mut devices, axis);
        // De deux, le plus haut ; en colonne, le plus à gauche.
        let middle = devices.get((devices.len() - 1) / 2);
        middle.map_or(0.0, |(_, device)| axis.of(device.position))
    };
    // Un verrouillé y est déjà.
    let place = |device: &Device| axis.at(device.position, to);
    Ok(devices.into_iter().map(|own| (own, place(own.1))).collect())
}

/// À écarts égaux entre leurs centres.
fn spread(mut devices: Vec<Chosen<'_>>) -> Result<Vec<(Chosen<'_>, Position)>, Refusal> {
    let extent = |axis: Axis| {
        let places = devices.iter().map(|(_, device)| axis.of(device.position));
        let (low, high) = places.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), place| {
            (low.min(place), high.max(place))
        });
        high - low
    };
    let axis = if extent(Axis::X) >= extent(Axis::Y) {
        Axis::X
    } else {
        Axis::Y
    };
    sort(&mut devices, axis);
    let (Some(first), Some(last)) = (devices.first().copied(), devices.last().copied()) else {
        return Ok(Vec::new());
    };
    let (from, to) = (axis.of(first.1.position), axis.of(last.1.position));
    if from == to {
        // Tous au même endroit : rien à partager.
        return Err(Refusal::Touching {
            devices: [first.1.name.clone(), last.1.name.clone()],
        });
    }
    let count = devices.len() - 1;
    let step = (to - from) / count as f64;
    let inner = 1..count;
    let places: Vec<(Chosen<'_>, Position)> = devices
        .iter()
        .enumerate()
        .map(|(rank, own)| {
            let place = own.1.position;
            let is_inner = inner.contains(&rank);
            let place = if is_inner {
                // Au millionième, comme à la lecture d'un fichier, et jamais de zéro négatif.
                let to = from + step * rank as f64;
                axis.at(place, (to * 1e6).round() / 1e6 + 0.0)
            } else {
                place
            };
            (*own, place)
        })
        .collect();
    let is_done = places
        .iter()
        .all(|((_, device), place)| device.position == *place);
    let held = places.iter().enumerate();
    let held = held.filter(|(rank, ((_, device), _))| inner.contains(rank) && device.locked);
    let held: Vec<String> = held.map(|(_, ((_, device), _))| device.name.clone()).collect();
    if !is_done && !held.is_empty() {
        return Err(Refusal::LockedBetween { devices: held });
    }
    Ok(places)
}

/// Dans l'ordre de ce sens. À égalité, l'autre sens, puis l'ordre du document : le résultat est toujours le même.
fn sort(devices: &mut [Chosen<'_>], axis: Axis) {
    devices.sort_by(|(rank, one), (other_rank, other)| {
        let by = |axis: Axis| axis.of(one.position).total_cmp(&axis.of(other.position));
        by(axis).then(by(axis.other())).then(rank.cmp(other_rank))
    });
}

/// Le premier équipement déplacé qui en toucherait un autre, choisi ou non, et celui-ci.
fn touching<'a>(document: &'a Document, moved: &HashMap<usize, Position>) -> Option<[&'a Device; 2]> {
    if moved.is_empty() {
        return None;
    }
    let devices = document.devices();
    let place = |rank: usize, device: &Device| moved.get(&rank).copied().unwrap_or(device.position);
    // Des cases du côté du plus grand : un voisin qui touche est dans une des neuf autour.
    let cell = |place: Position| [place.x, place.y].map(|place| (place / WIDEST).floor() as i64);
    let mut cells: HashMap<[i64; 2], Vec<usize>> = HashMap::new();
    for (rank, device) in devices.iter().enumerate() {
        cells.entry(cell(place(rank, device))).or_default().push(rank);
    }
    let touches = |rank: usize, one: &Device, other_rank: usize, other: &Device| {
        let (here, there) = (place(rank, one), place(other_rank, other));
        let least = f64::midpoint(side(one.size), side(other.size));
        rank != other_rank && (here.x - there.x).abs() <= least && (here.y - there.y).abs() <= least
    };
    let ranks = devices.iter().enumerate();
    ranks
        .filter(|(rank, _)| moved.contains_key(rank))
        .find_map(|(rank, device)| {
            let [x, y] = cell(place(rank, device));
            let around = (x - 1..=x + 1).flat_map(|x| (y - 1..=y + 1).map(move |y| [x, y]));
            let near = around.filter_map(|cell| cells.get(&cell)).flatten();
            let near = near.filter_map(|other| Some((*other, devices.get(*other)?)));
            let near = near.filter(|(other_rank, other)| touches(rank, device, *other_rank, other));
            let (_, other) = near.min_by_key(|(other_rank, _)| *other_rank)?;
            Some([device, other])
        })
}

/// Les équipements déplacés, et les câbles pliés à la main dont les deux bouts ont bougé d'autant : leur tracé suit, comme à la souris. Les
/// autres gardent leurs coudes où ils sont.
fn patch(document: &Document, moved: &HashMap<usize, Position>) -> Patch {
    let devices = document.devices().iter().enumerate();
    let devices = devices.filter_map(|(rank, device)| {
        let after = Device {
            position: *moved.get(&rank)?,
            ..device.clone()
        };
        Some(Change::replaced(rank, device.clone(), after))
    });
    let by = |id: &ObjectId| {
        let rank = document.rank(id)?;
        let (from, to) = (document.devices().get(rank)?.position, moved.get(&rank)?);
        Some(shift::between(from, *to))
    };
    let links = document.links().iter().enumerate();
    let links = links
        .filter(|(_, link)| !link.waypoints.is_empty() || link.landing.is_some())
        .filter_map(|(rank, link)| {
            let own = by(&link.a.device)?;
            let after = shift::route(link, own);
            let follows = by(&link.b.device) == Some(own) && after != *link;
            follows.then(|| Change::replaced(rank, link.clone(), after))
        });
    let relations = document.relations().iter().enumerate();
    let relations = relations.filter_map(|(rank, own)| {
        let shift = by(&own.a).filter(|shift| !own.waypoints.is_empty() && by(&own.b) == Some(*shift))?;
        let after = Relation {
            waypoints: shift::points(&own.waypoints, shift),
            ..own.clone()
        };
        Some(Change::replaced(rank, own.clone(), after))
    });
    Patch {
        devices: devices.collect(),
        links: links.collect(),
        relations: relations.collect(),
        ..Patch::default()
    }
}
