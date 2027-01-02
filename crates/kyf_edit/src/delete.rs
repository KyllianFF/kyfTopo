//! Supprimer.

use crate::{Related, Report, Transaction};
use kyf_model::{Change, Document, ObjectId, Patch};
use std::collections::HashSet;

/// Un équipement part avec ses câbles, ses agrégats et ses relations, comme dans kyfRev. Un câble part seul : les interfaces et les
/// agrégats de ses deux équipements restent ; une relation aussi. Une zone part sans rien de ce qu'elle contient. Ce qui est verrouillé
/// reste, avec ses câbles.
pub fn plan(document: &Document, chosen: &HashSet<&ObjectId>) -> Transaction {
    removed(document, chosen, true)
}

/// La même chose, même pour ce qui est verrouillé.
pub fn erase(document: &Document, chosen: &HashSet<&ObjectId>) -> Transaction {
    removed(document, chosen, false)
}

fn removed(document: &Document, chosen: &HashSet<&ObjectId>, keeps_locked: bool) -> Transaction {
    let name = |id: &ObjectId| {
        document
            .device(id)
            .map_or_else(String::new, |device| device.name.clone())
    };
    let mut patch = Patch::default();
    let mut report = Report::default();
    let mut gone = HashSet::new();
    for (rank, device) in document.devices().iter().enumerate() {
        if !chosen.contains(&device.id) {
            continue;
        }
        if device.locked && keeps_locked {
            report.locked.push(device.name.clone());
        } else {
            gone.insert(&device.id);
            report.devices.push(device.name.clone());
            patch.devices.push(Change::removed(rank, device.clone()));
        }
    }
    for (rank, link) in document.links().iter().enumerate() {
        if chosen.contains(&link.id) || gone.contains(&link.a.device) || gone.contains(&link.b.device) {
            report.links.push([name(&link.a.device), name(&link.b.device)]);
            patch.links.push(Change::removed(rank, link.clone()));
        }
    }
    // Un agrégat ne réunit que des interfaces de son équipement : sans lui, il n'en a plus aucune.
    for (rank, aggregate) in document.aggregates().iter().enumerate() {
        if gone.contains(&aggregate.device) {
            report.aggregates.push(aggregate.name.clone());
            patch.aggregates.push(Change::removed(rank, aggregate.clone()));
        }
    }
    // Une relation ne tient que par ses deux équipements. Choisie, elle part seule.
    for (rank, relation) in document.relations().iter().enumerate() {
        if chosen.contains(&relation.id) || gone.contains(&relation.a) || gone.contains(&relation.b) {
            report.relations.push(Related::of(document, relation));
            patch.relations.push(Change::removed(rank, relation.clone()));
        }
    }
    for (rank, area) in document.areas().iter().enumerate() {
        if !chosen.contains(&area.id) {
            continue;
        }
        if area.locked && keeps_locked {
            report.locked.push(area.name.clone());
            report.locked_areas += 1;
        } else {
            report.areas.push(area.name.clone());
            patch.areas.push(Change::removed(rank, area.clone()));
        }
    }
    for (rank, note) in document.notes().iter().enumerate() {
        if chosen.contains(&note.id) {
            report.notes += 1;
            patch.notes.push(Change::removed(rank, note.clone()));
        }
    }
    Transaction { patch, report }
}
