//! Régler des câbles.

use crate::{LinkSetting, Transaction};
use kyf_model::{Change, Document, Link, ObjectId, Patch};
use std::collections::HashSet;

/// Rien d'autre ne change : le tracé posé à la main reste, comme dans kyfRev, et le débit ne suit pas le support.
pub fn plan(document: &Document, chosen: &HashSet<&ObjectId>, setting: LinkSetting) -> Transaction {
    let links = document.links().iter().enumerate();
    let links = links.filter(|(_, link)| chosen.contains(&link.id));
    let changes = links.filter_map(|(rank, link)| {
        let after = match setting {
            LinkSetting::Medium(medium) => (medium != link.medium).then(|| Link {
                medium,
                ..link.clone()
            }),
            // Un câble qui a déjà cette forme par le schéma continue de le suivre.
            LinkSetting::Shape(shape) => {
                (shape != link.shape.unwrap_or(document.cabling().shape)).then(|| Link {
                    shape: Some(shape),
                    ..link.clone()
                })
            }
            LinkSetting::OwnShape(shape) => (shape != link.shape).then(|| Link {
                shape,
                ..link.clone()
            }),
            LinkSetting::Speed(speed) => (speed != link.speed).then(|| Link {
                speed,
                ..link.clone()
            }),
        };
        Some(Change::replaced(rank, link.clone(), after?))
    });
    Transaction {
        patch: Patch {
            links: changes.collect(),
            ..Patch::default()
        },
        ..Transaction::default()
    }
}
