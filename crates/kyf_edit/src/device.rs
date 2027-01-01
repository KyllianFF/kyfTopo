//! Régler un équipement : sa taille, son verrou, ses adresses.

use crate::{DeviceSetting, Refusal, Transaction, device};
use kyf_model::{Change, Device, Document, Interface, MAX_SHORT_TEXT, ObjectId, Patch, one_line};
use std::collections::HashSet;

/// Un équipement verrouillé se règle aussi : le verrou ne tient que sa place.
pub fn plan(document: &Document, chosen: &HashSet<&ObjectId>, setting: DeviceSetting) -> Transaction {
    let devices = document.devices().iter().enumerate();
    let devices = devices.filter(|(_, device)| chosen.contains(&device.id));
    let changes = devices.filter_map(|(rank, device)| {
        let mut after = device.clone();
        match setting {
            DeviceSetting::Size(size) => after.size = size,
            DeviceSetting::Locked(locked) => after.locked = locked,
        }
        (after != *device).then(|| Change::replaced(rank, device.clone(), after))
    });
    Transaction {
        patch: Patch {
            devices: changes.collect(),
            ..Patch::default()
        },
        ..Transaction::default()
    }
}

/// Le rang d'un port dans son équipement.
pub fn port(device: &Device, id: &ObjectId) -> Result<usize, Refusal> {
    let rank = device.interfaces.iter().position(|port| port.id == *id);
    rank.ok_or_else(|| Refusal::UnknownPort {
        device: device.id.clone(),
        port: id.clone(),
    })
}

/// Remplace un équipement, s'il a changé.
pub fn replaced(rank: usize, before: &Device, after: Device) -> Transaction {
    if after == *before {
        return Transaction::default();
    }
    Transaction {
        patch: Patch {
            devices: vec![Change::replaced(rank, before.clone(), after)],
            ..Patch::default()
        },
        ..Transaction::default()
    }
}

/// Le port de ce rang. Sans rang, `None` : c'est l'équipement lui-même.
fn holder(device: &Device, port_id: Option<&ObjectId>) -> Result<Option<usize>, Refusal> {
    port_id.map(|id| port(device, id)).transpose()
}

fn address(device: &mut Device, holder: Option<usize>) -> Option<&mut Option<String>> {
    match holder {
        None => Some(&mut device.address),
        Some(rank) => device.interfaces.get_mut(rank).map(|port| &mut port.address),
    }
}

/// Une adresse vide ou blanche, venue d'un fichier, n'en est pas une.
fn is_blank(address: &str) -> bool {
    one_line(address).is_empty()
}

/// Écrit une adresse, telle quelle ; vide, elle s'en va.
pub fn set_address(
    document: &Document,
    id: &ObjectId,
    port: Option<&ObjectId>,
    text: &str,
) -> Result<Transaction, Refusal> {
    let (rank, before) = device(document, id)?;
    let holder = holder(before, port)?;
    let text = one_line(text);
    if text.chars().nth(MAX_SHORT_TEXT).is_some() {
        return Err(Refusal::AddressTooLong);
    }
    let mut after = before.clone();
    if let Some(own) = address(&mut after, holder) {
        let is_kept = own
            .as_deref()
            .is_some_and(|own| !is_blank(own) && one_line(own) == text);
        if !is_kept {
            *own = (!text.is_empty()).then_some(text);
        }
    }
    Ok(replaced(rank, before, after))
}

/// Donne l'adresse d'un port à un autre, ou à l'équipement. Une adresse déjà là n'est jamais écrasée.
pub fn move_address(
    document: &Document,
    id: &ObjectId,
    from: Option<&ObjectId>,
    to: Option<&ObjectId>,
) -> Result<Transaction, Refusal> {
    let (rank, before) = device(document, id)?;
    let (from, to) = (holder(before, from)?, holder(before, to)?);
    let mut after = before.clone();
    let moved = address(&mut after, from).and_then(Option::take);
    let moved = moved.filter(|own| !is_blank(own));
    if from == to || moved.is_none() {
        return Ok(Transaction::default());
    }
    if let Some(place) = address(&mut after, to) {
        if place.as_deref().is_some_and(|own| !is_blank(own)) {
            let name = |port: &Interface| port.name.clone();
            return Err(Refusal::AddressTaken {
                port: to.and_then(|rank| before.interfaces.get(rank)).map(name),
            });
        }
        *place = moved;
    }
    Ok(replaced(rank, before, after))
}
