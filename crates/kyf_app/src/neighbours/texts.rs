//! Ce que dit « Voisinage » (planche 2U) : son bouton, le pied, les câbles cachés, et le lecteur d'écran.

use super::{Neighbours, Why};
use crate::texts::{Notice, count};
use kyf_model::shorten;

/// Le bouton.
pub const NAME: &str = "Voisinage";
/// Ce que dit un lecteur d'écran quand on en sort.
pub const LEFT: &str = "Tout le plan.";

/// Lettres du nom d'un équipement dans une phrase, au plus.
const MAX_NAME: usize = 40;

fn cut(name: &str) -> String {
    let (text, is_cut) = shorten(name, MAX_NAME);
    if is_cut { format!("{text}…") } else { text }
}

impl Why {
    /// La phrase de la bulle, et la description du bouton grisé.
    pub fn text(&self) -> String {
        match self {
            Self::NoDevice => "Choisissez d'abord un équipement.".to_owned(),
            Self::Several => "Choisissez un seul équipement.".to_owned(),
            Self::NoCable(name) => {
                format!("{} n'a aucun câble sur cette page.", cut(name))
            }
        }
    }

    /// La même, en message : la touche n'a rien fait.
    pub fn notice(&self) -> Notice {
        Notice {
            before: "",
            name: None,
            text: self.text(),
            undoes: None,
            removes: false,
        }
    }
}

impl Neighbours {
    /// La phrase du pied : « SW-Etage2 et 3 voisins, sur 13 ».
    pub fn line(&self) -> String {
        let name = cut(&self.name);
        let total = count(self.total);
        match self.count {
            0 => format!("{name}, sans voisin, sur {total}"),
            1 => format!("{name} et 1 voisin, sur {total}"),
            number => format!("{name} et {} voisins, sur {total}", count(number)),
        }
    }

    /// Ce que dit un lecteur d'écran en y entrant : « Voisinage de SW-Etage2 : 4 équipements sur 13. »
    pub fn spoken(&self) -> String {
        let name = cut(&self.name);
        let (shown, total) = (self.devices.len(), count(self.total));
        let what = if shown == 1 { "équipement" } else { "équipements" };
        format!("Voisinage de {name}\u{a0}: {} {what} sur {total}.", count(shown))
    }
}

/// À côté d'un voisin : combien de ses câbles sont cachés.
pub fn more(cables: usize) -> String {
    format!("+\u{a0}{}", count(cables))
}

/// Sa bulle : « 4 autres câbles ».
pub fn others(cables: usize) -> String {
    let what = if cables == 1 {
        "autre câble"
    } else {
        "autres câbles"
    };
    format!("{} {what}", count(cables))
}

/// À la suite de « SW-Core retiré, avec 5 câbles. » : combien l'on n'en voyait pas.
pub(crate) fn gone(cables: usize) -> String {
    if cables == 1 {
        " 1 câble était caché.".to_owned()
    } else {
        format!(" {} câbles étaient cachés.", count(cables))
    }
}

/// Ce qu'en dit un lecteur d'écran : « SW-Core, 4 autres câbles : passer à son voisinage ».
pub fn spoken_more(name: &str, cables: usize) -> String {
    let name = cut(name);
    format!("{name}, {}\u{a0}: passer à son voisinage", others(cables))
}
