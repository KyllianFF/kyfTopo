//! La place de chaque texte du plan, choisie une fois pour tous les zooms.
//!
//! Une étiquette a une ancre fixe et une plage de zoom. De plus près, sa place dans le plan rétrécit vers son ancre :
//! il suffit donc de contrôler deux étiquettes au zoom où la seconde apparaît. On les pose palier après palier, du plus
//! loin au plus près : ce qui est posé reste, ce qui attend réessaie. Aucun texte n'en touche un autre.
//!
//! Les noms passent avant les adresses, partout : une adresse évite aussi un nom qui n'apparaît que de plus près. Les
//! VLAN puis les ports suivront, sur le même [`board::Board`].

mod board;
mod names;

#[cfg(test)]
mod tests;

use crate::cables::Cable;
use crate::labels::device_label;
use board::{Board, MAX_WORK};
use kyf_model::Document;
use kyf_scene::label::Label;
use std::sync::Arc;

/// Les zooms où ce qui attend réessaie.
const STEPS: [f64; 12] = [0.34, 0.40, 0.47, 0.55, 0.64, 0.74, 0.85, 1.0, 1.22, 1.5, 2.0, 2.8];
/// Zoom à partir duquel les adresses s'écrivent, sans leur masque.
pub const ADDRESSES_FROM: f64 = 0.55;
/// Zoom à partir duquel elles s'écrivent en entier.
pub const DETAILS_FROM: f64 = 0.85;

/// Les textes du plan que le document ne donne pas tels quels. Ce qui manque ne s'écrit pas.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Texts {
    /// L'adresse de chaque équipement, avec son masque : « 10.0.99.12/24 ». Même ordre que [`Document::devices`].
    pub addresses: Vec<Option<Arc<str>>>,
}

impl Texts {
    /// Ceux que donne le document.
    pub fn of(document: &Document) -> Self {
        let address = |device| device_label(document, device).address.map(Arc::from);
        Self {
            addresses: document.devices().iter().map(address).collect(),
        }
    }
}

/// Les étiquettes placées.
#[derive(Debug, Default)]
pub struct Labels {
    /// Celles de chaque équipement, dans l'ordre du document. Leurs plages de zoom se suivent.
    pub devices: Vec<Vec<Label>>,
    /// Vrai si des textes n'ont pas été essayés à tous les paliers, faute de temps : ils peuvent manquer.
    pub skipped: bool,
}

/// Place les étiquettes d'un document dont les câbles sont tracés.
pub fn place(document: &Document, cables: &[Cable], texts: &Texts) -> Labels {
    place_with(document, cables, texts, MAX_WORK)
}

fn place_with(document: &Document, cables: &[Cable], texts: &Texts, work: usize) -> Labels {
    let mut board = Board::new(document, cables, work);
    let devices = names::place(document, texts, &mut board);
    Labels {
        devices,
        skipped: board.skipped(),
    }
}
