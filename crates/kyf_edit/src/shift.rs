//! Déplacer.

use crate::{Refusal, Transaction};
use kyf_model::{
    Area, Change, Device, Document, Landing, Link, MAX_COORDINATE, MAX_LANDING, Note, ObjectId, Patch,
    Position, Relation,
};
use std::collections::HashSet;

/// Ce qui suit un déplacement, avec son rang.
pub(crate) struct Carried<'a> {
    devices: Vec<(usize, &'a Device)>,
    /// Les câbles dont les deux bouts bougent : leur tracé suit.
    links: Vec<(usize, &'a Link)>,
    /// Les relations pliées à la main, de même.
    relations: Vec<(usize, &'a Relation)>,
    areas: Vec<(usize, &'a Area)>,
    notes: Vec<(usize, &'a Note)>,
}

impl<'a> Carried<'a> {
    fn new(document: &'a Document, chosen: &HashSet<&ObjectId>) -> Self {
        let devices = document.devices().iter().enumerate();
        let devices: Vec<_> = devices
            .filter(|(_, device)| !device.locked && chosen.contains(&device.id))
            .collect();
        let moves: HashSet<&ObjectId> = devices.iter().map(|(_, device)| &device.id).collect();
        let links = document.links().iter().enumerate();
        let relations = document.relations().iter().enumerate();
        let areas = document.areas().iter().enumerate();
        let notes = document.notes().iter().enumerate();
        Self {
            areas: areas
                .filter(|(_, area)| !area.locked && chosen.contains(&area.id))
                .collect(),
            notes: notes.filter(|(_, note)| chosen.contains(&note.id)).collect(),
            devices,
            links: links
                .filter(|(_, link)| !link.waypoints.is_empty() || link.landing.is_some())
                .filter(|(_, link)| moves.contains(&link.a.device) && moves.contains(&link.b.device))
                .collect(),
            relations: relations
                .filter(|(_, own)| !own.waypoints.is_empty())
                .filter(|(_, own)| moves.contains(&own.a) && moves.contains(&own.b))
                .collect(),
        }
    }

    /// Tout ce qui est donné, verrou ou non : une copie n'a pas encore de place à garder.
    pub fn all(
        devices: &'a [Device],
        links: &'a [Link],
        relations: &'a [Relation],
        areas: &'a [Area],
        notes: &'a [Note],
    ) -> Self {
        Self {
            devices: devices.iter().enumerate().collect(),
            links: links.iter().enumerate().collect(),
            relations: relations.iter().enumerate().collect(),
            areas: areas.iter().enumerate().collect(),
            notes: notes.iter().enumerate().collect(),
        }
    }

    /// Le plus grand décalage possible vers `by` : rien ne sort du plan, et tout garde ses écarts.
    pub fn reach(&self, by: Position) -> Position {
        let (x, y) = self.room();
        Position {
            x: x.limit(by.x),
            y: y.limit(by.y),
        }
    }

    /// Le décalage `from`, puis `step` plus loin sur chaque axe. S'il n'y a pas la place, l'axe part de l'autre côté : le groupe ne
    /// se pose pas où il était.
    pub fn aside(&self, from: Position, step: f64) -> Position {
        let (x, y) = self.room();
        Position {
            x: x.aside(x.limit(from.x), step),
            y: y.aside(y.limit(from.y), step),
        }
    }

    fn room(&self) -> (Room, Room) {
        let mut x = Room::default();
        let mut y = Room::default();
        let devices = self.devices.iter().map(|(_, device)| &device.position);
        let points = self.links.iter().flat_map(|(_, link)| &link.waypoints);
        let bends = self.relations.iter().flat_map(|(_, own)| &own.waypoints);
        let areas = self.areas.iter().map(|(_, area)| &area.position);
        let notes = self.notes.iter().map(|(_, note)| note);
        let notes = notes.flat_map(|note| [&note.position].into_iter().chain(&note.tip));
        for place in devices.chain(points).chain(bends).chain(areas).chain(notes) {
            x.keep(place.x, MAX_COORDINATE);
            y.keep(place.y, MAX_COORDINATE);
        }
        for (_, link) in &self.links {
            match link.landing {
                Some(Landing::Vertical(place)) => x.keep(place, MAX_LANDING),
                Some(Landing::Horizontal(place)) => y.keep(place, MAX_LANDING),
                None => {}
            }
        }
        (x, y)
    }
}

/// Ce qui reste de place de chaque côté.
struct Room {
    low: f64,
    high: f64,
}

impl Default for Room {
    fn default() -> Self {
        Self {
            low: f64::NEG_INFINITY,
            high: f64::INFINITY,
        }
    }
}

impl Room {
    fn keep(&mut self, place: f64, most: f64) {
        self.low = self.low.max(-most - place);
        self.high = self.high.min(most - place);
    }

    fn limit(&self, by: f64) -> f64 {
        by.max(self.low).min(self.high)
    }

    /// Sans la place voulue d'aucun côté, le plus loin des deux.
    fn aside(&self, from: f64, step: f64) -> f64 {
        let [ahead, behind] = [from + step, from - step].map(|by| self.limit(by));
        if ahead == from + step || (ahead - from).abs() >= (behind - from).abs() {
            ahead
        } else {
            behind
        }
    }
}

/// Le décalage qu'aurait [`crate::Command::Move`] : le même, sauf au bord du plan, où le groupe s'arrête d'un bloc. Un geste en
/// cours s'en sert pour montrer ce que le lâcher donnera.
///
/// # Errors
/// Un objet inconnu, ou un décalage qui n'est pas un nombre.
pub fn reach(document: &Document, objects: &[ObjectId], by: Position) -> Result<Position, Refusal> {
    readable(by)?;
    Ok(Carried::new(document, &crate::chosen(document, objects)?).reach(by))
}

pub(crate) fn readable(by: Position) -> Result<(), Refusal> {
    if by.x.is_finite() && by.y.is_finite() {
        Ok(())
    } else {
        Err(Refusal::InvalidShift)
    }
}

/// Une place décalée, au millionième, comme à la lecture d'un fichier : 47,3 moins 7,3 donne 40, et pas presque 40.
fn moved(place: f64, by: f64, most: f64) -> f64 {
    let place = ((place + by) * 1e6).round() / 1e6;
    // `+ 0.0` : jamais de zéro négatif.
    place.max(-most).min(most) + 0.0
}

/// Le décalage d'une place à l'autre, au millionième : deux déplacements égaux le restent.
pub(crate) fn between(from: Position, to: Position) -> Position {
    let by = |from: f64, to: f64| ((to - from) * 1e6).round() / 1e6 + 0.0;
    Position {
        x: by(from.x, to.x),
        y: by(from.y, to.y),
    }
}

/// Une place du plan, décalée.
pub(crate) fn place(place: Position, by: Position) -> Position {
    Position {
        x: moved(place.x, by.x, MAX_COORDINATE),
        y: moved(place.y, by.y, MAX_COORDINATE),
    }
}

/// Des points du plan, décalés.
pub(crate) fn points(all: &[Position], by: Position) -> Vec<Position> {
    all.iter().map(|point| place(*point, by)).collect()
}

/// Une note décalée, avec sa pointe si elle en a une.
pub(crate) fn note(note: &Note, by: Position) -> Note {
    Note {
        position: place(note.position, by),
        tip: note.tip.map(|tip| place(tip, by)),
        ..note.clone()
    }
}

/// Un câble dont les deux bouts bougent : son tracé suit.
pub(crate) fn route(link: &Link, by: Position) -> Link {
    Link {
        waypoints: points(&link.waypoints, by),
        landing: link.landing.map(|landing| match landing {
            Landing::Vertical(place) => Landing::Vertical(moved(place, by.x, MAX_LANDING)),
            Landing::Horizontal(place) => Landing::Horizontal(moved(place, by.y, MAX_LANDING)),
        }),
        ..link.clone()
    }
}

pub fn plan(document: &Document, chosen: &HashSet<&ObjectId>, by: Position) -> Result<Transaction, Refusal> {
    readable(by)?;
    let carried = Carried::new(document, chosen);
    let by = carried.reach(by);
    if by == Position::default() {
        return Ok(Transaction::default());
    }
    let devices = carried.devices.iter().filter_map(|(rank, device)| {
        let position = place(device.position, by);
        (position != device.position).then(|| {
            let after = Device {
                position,
                ..(*device).clone()
            };
            Change::replaced(*rank, (*device).clone(), after)
        })
    });
    let links = carried.links.iter().filter_map(|(rank, link)| {
        let after = route(link, by);
        (after != **link).then(|| Change::replaced(*rank, (*link).clone(), after))
    });
    let relations = carried.relations.iter().filter_map(|(rank, own)| {
        let after = Relation {
            waypoints: points(&own.waypoints, by),
            ..(*own).clone()
        };
        (after != **own).then(|| Change::replaced(*rank, (*own).clone(), after))
    });
    let areas = carried.areas.iter().filter_map(|(rank, area)| {
        let after = Area {
            position: place(area.position, by),
            ..(*area).clone()
        };
        (after != **area).then(|| Change::replaced(*rank, (*area).clone(), after))
    });
    let notes = carried.notes.iter().filter_map(|(rank, before)| {
        let after = note(before, by);
        (after != **before).then(|| Change::replaced(*rank, (*before).clone(), after))
    });
    Ok(Transaction {
        patch: Patch {
            devices: devices.collect(),
            links: links.collect(),
            relations: relations.collect(),
            areas: areas.collect(),
            notes: notes.collect(),
            ..Patch::default()
        },
        ..Transaction::default()
    })
}
