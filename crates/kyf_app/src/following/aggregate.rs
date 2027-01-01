//! Les câbles d'un même agrégat n'ont qu'une étiquette : elle les lit tous, pas seulement le premier.

use kyf_layout::{Sign, Signs};
use kyf_model::{Document, End, ObjectId};
use std::collections::HashMap;
use std::sync::Arc;

/// Deux équipements, et l'agrégat de chaque bout s'il en a un : dans le même ordre, quel que soit le sens du câble.
type Key<'a> = [(&'a ObjectId, Option<usize>); 2];

/// Les câbles d'un agrégat qui portent le VLAN.
#[derive(Default)]
struct Group<'a> {
    members: Vec<&'a ObjectId>,
    /// Combien ont un port coupé.
    shut: usize,
    /// Ce que dit un câble par où il passe : le premier en désaccord, sinon le premier.
    live: Option<Arc<Sign>>,
}

/// Donne à tous les câbles d'un agrégat la même étiquette. `shut` : pour chaque câble de la page, s'il a un port coupé.
pub(super) fn gather(sheet: &Document, signs: &mut Signs, shut: &[bool]) {
    if sheet.aggregates().is_empty() {
        return;
    }
    let mut owners: HashMap<(&ObjectId, &ObjectId), usize> = HashMap::new();
    for (rank, aggregate) in sheet.aggregates().iter().enumerate() {
        for member in &aggregate.members {
            owners.entry((&aggregate.device, member)).or_insert(rank);
        }
    }
    let side = |end: &'_ End| {
        let port = end.interface.as_ref()?;
        owners.get(&(&end.device, port)).copied()
    };
    let mut groups: HashMap<Key<'_>, Group<'_>> = HashMap::new();
    for (link, is_shut) in sheet.links().iter().zip(shut) {
        let Some(sign) = signs.get(&link.id) else { continue };
        let mut key = [&link.a, &link.b].map(|end| (&end.device, side(end)));
        if key.iter().all(|(_, aggregate)| aggregate.is_none()) {
            continue;
        }
        key.sort_unstable();
        let group = groups.entry(key).or_default();
        group.members.push(&link.id);
        if *is_shut {
            group.shut += 1;
        } else if group.live.as_ref().is_none_or(|live| sign.alert && !live.alert) {
            group.live = Some(Arc::clone(sign));
        }
    }
    for group in groups.into_values() {
        // Tous coupés : chacun le dit déjà.
        let Some(live) = group.live else { continue };
        let said = match group.shut {
            0 => live,
            shut => Arc::new(partly(&live, shut, group.members.len())),
        };
        for member in group.members {
            signs.insert(member.clone(), Arc::clone(&said));
        }
    }
}

/// « T 30, 1 port coupé sur 2 ».
pub(super) fn partly(live: &Sign, shut: usize, all: usize) -> Sign {
    let plural = super::plural(shut);
    let write = |text: &str| format!("{text}, {shut} port{plural} coupé{plural} sur {all}");
    Sign {
        text: write(&live.text),
        full: live.full.as_deref().map(write),
        alert: true,
        ..live.clone()
    }
}
