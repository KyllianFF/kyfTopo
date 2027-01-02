//! Les points de la revue que l'on ne veut plus voir. Ici, rien ne dit ce qu'est un point : la liste arrive faite.

use crate::view::replaced;
use crate::{Refusal, Transaction};
use kyf_model::{Document, Ignored, MAX_IGNORED, Settings};

/// La liste devient celle-ci. Rien d'autre ne change.
pub fn plan(document: &Document, points: &[Ignored]) -> Result<Transaction, Refusal> {
    let before = Settings::of(document);
    // Un fichier n'en a jamais plus, mais en retirer reste permis.
    if points.len() > MAX_IGNORED {
        return Err(Refusal::TooManyIgnored);
    }
    let after = Settings {
        ignored: points.to_vec(),
        ..before.clone()
    };
    Ok(replaced(before, after))
}
