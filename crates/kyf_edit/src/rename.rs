//! Renommer.

use crate::{Refusal, Report, Transaction};
use kyf_model::{Change, Device, Document, MAX_NAME, ObjectId, Patch, one_line};

pub fn plan(document: &Document, id: &ObjectId, name: &str) -> Result<Transaction, Refusal> {
    let place = document
        .rank(id)
        .and_then(|rank| Some((rank, document.devices().get(rank)?)));
    let Some((rank, device)) = place else {
        return Err(Refusal::UnknownObject(id.clone()));
    };
    let name = one_line(name);
    if name.is_empty() {
        return Err(Refusal::EmptyName);
    }
    if name.chars().nth(MAX_NAME).is_some() {
        return Err(Refusal::NameTooLong);
    }
    if name == device.name {
        return Ok(Transaction::default());
    }
    let after = Device {
        name: name.clone(),
        ..device.clone()
    };
    Ok(Transaction {
        patch: Patch {
            devices: vec![Change::replaced(rank, device.clone(), after)],
            ..Patch::default()
        },
        report: Report {
            renamed: Some(name),
            ..Report::default()
        },
    })
}
