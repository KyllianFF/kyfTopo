//! Régler ce que montre le plan : ce qui s'y écrit, et la forme de ses câbles.

use crate::{Transaction, ViewSetting};
use kyf_model::{Cabling, Document, Patch, Settings};

/// Rien d'autre ne change : ni un équipement, ni un câble qui a sa forme, ni un tracé posé à la main, ni le rangement en peigne.
pub fn plan(document: &Document, setting: ViewSetting) -> Transaction {
    let before = Settings::of(document);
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
    Transaction {
        patch: Patch {
            settings: (before != after).then(|| Box::new((before, after))),
            ..Patch::default()
        },
        ..Transaction::default()
    }
}
