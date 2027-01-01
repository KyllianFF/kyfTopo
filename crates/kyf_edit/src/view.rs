//! Régler ce que montre le plan : ce qui s'y écrit, la forme de ses câbles, et les VLAN qu'il déclare.

use crate::{Ids, Refusal, Transaction, ViewSetting};
use kyf_model::{Cabling, Color, Document, MAX_SHORT_TEXT, Patch, Settings, Vlan, VlanId, one_line};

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
    let name = one_line(name);
    if name.chars().nth(MAX_SHORT_TEXT).is_some() {
        return Err(Refusal::VlanNameTooLong);
    }
    let before = settings(document);
    let mut after = before.clone();
    after.vlans.push(Vlan {
        id: ids.draw("v", &mut Ids::taken(document)),
        number,
        name,
        color,
    });
    Ok(replaced(before, after))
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
