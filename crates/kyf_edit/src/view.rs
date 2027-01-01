//! Régler ce que montre le plan : ce qui s'y écrit, la forme de ses câbles, et les VLAN qu'il déclare.

use crate::{Ids, Refusal, Transaction, ViewSetting, VlanChange};
use kyf_model::{
    Cabling, Color, Document, MAX_SHORT_TEXT, MAX_VLANS, Patch, Settings, Vlan, VlanId, one_line,
};
use std::collections::HashSet;

/// Rien d'autre ne change : ni un équipement, ni un câble qui a sa forme, ni un tracé posé à la main, ni le rangement en peigne.
pub fn plan(document: &Document, setting: ViewSetting) -> Transaction {
    let before = settings(document);
    let mut after = before.clone();
    match setting {
        ViewSetting::Labels(labels) => after.labels = labels,
        ViewSetting::Shape(shape) => {
            after.cabling = Cabling {
                shape,
                ..before.cabling
            };
        }
    }
    replaced(before, after)
}

/// Un VLAN de plus. Son numéro déjà là, rien ne change : il garde son nom et sa couleur.
pub fn declare(
    document: &Document,
    number: VlanId,
    name: &str,
    color: Option<Color>,
    ids: &mut Ids,
) -> Result<Transaction, Refusal> {
    if document.vlans().iter().any(|vlan| vlan.number == number) {
        return Ok(Transaction::default());
    }
    add(document, [(number, vlan_name(name)?, color)], ids)
}

/// Des VLAN de plus, sans nom. Ceux qui sont déjà là restent comme ils sont ; cité deux fois, un numéro ne s'ajoute qu'une fois.
pub fn declare_all(
    document: &Document,
    vlans: &[(VlanId, Option<Color>)],
    ids: &mut Ids,
) -> Result<Transaction, Refusal> {
    let mut known: HashSet<VlanId> = document.vlans().iter().map(|vlan| vlan.number).collect();
    let new = vlans.iter().filter(|(number, _)| known.insert(*number));
    let new: Vec<_> = new
        .map(|(number, color)| (*number, String::new(), *color))
        .collect();
    add(document, new, ids)
}

fn add(
    document: &Document,
    new: impl IntoIterator<Item = (VlanId, String, Option<Color>)>,
    ids: &mut Ids,
) -> Result<Transaction, Refusal> {
    let before = settings(document);
    let mut after = before.clone();
    let mut taken = Ids::taken(document);
    after
        .vlans
        .extend(new.into_iter().map(|(number, name, color)| Vlan {
            id: ids.draw("v", &mut taken),
            number,
            name,
            color,
        }));
    // Un fichier peut déclarer deux fois un numéro : la place peut manquer avant les numéros.
    if after.vlans.len() > MAX_VLANS && after != before {
        return Err(Refusal::TooManyVlans);
    }
    Ok(replaced(before, after))
}

/// Le nom ou la couleur d'un VLAN. De deux du même numéro, c'est le premier qui change : c'est lui que montrent le plan et la légende.
pub fn set_vlan(document: &Document, number: VlanId, change: &VlanChange) -> Result<Transaction, Refusal> {
    let before = settings(document);
    let mut after = before.clone();
    let own = after.vlans.iter_mut().find(|vlan| vlan.number == number);
    let own = own.ok_or(Refusal::UnknownVlan(number))?;
    match change {
        VlanChange::Name(name) => own.name = vlan_name(name)?,
        VlanChange::Color(color) => own.color = *color,
    }
    Ok(replaced(before, after))
}

/// Un VLAN de moins dans la liste. Un câble ou un port qui le porte le porte encore.
pub fn remove_vlan(document: &Document, number: VlanId) -> Transaction {
    let before = settings(document);
    let mut after = before.clone();
    after.vlans.retain(|vlan| vlan.number != number);
    replaced(before, after)
}

fn vlan_name(name: &str) -> Result<String, Refusal> {
    let name = one_line(name);
    if name.chars().nth(MAX_SHORT_TEXT).is_some() {
        return Err(Refusal::VlanNameTooLong);
    }
    Ok(name)
}

fn settings(document: &Document) -> Settings {
    Settings {
        title: document.title().to_owned(),
        vlans: document.vlans().to_vec(),
        cabling: document.cabling(),
        labels: document.labels(),
    }
}

fn replaced(before: Settings, after: Settings) -> Transaction {
    Transaction {
        patch: Patch {
            settings: (before != after).then(|| Box::new((before, after))),
            ..Patch::default()
        },
        ..Transaction::default()
    }
}
