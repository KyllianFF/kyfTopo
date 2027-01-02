//! Ce que disent le menu des vues et le VLAN suivi, dans le pied de page (planches 2P et 2U).

use super::{Known, Passing, cables};
use kyf_model::fold;

/// Le menu des vues.
pub const VIEW: &str = "Vue";
/// Tout le plan.
pub const PHYSICAL: &str = "Physique";
/// Au-dessus des VLAN.
pub const FOLLOW: &str = "Suivre un VLAN";
/// Ce que dit le menu d'un schéma sans VLAN.
pub const NO_VLAN: &str = "Aucun câble ne porte de VLAN.";
/// Le champ qui cherche dans une longue liste.
pub const SEARCH: &str = "Chercher un numéro ou un nom";
/// Ce que dit la liste quand la recherche ne trouve rien.
pub const NOT_FOUND: &str = "Aucun VLAN ne correspond.";
/// Va à celui d'avant.
pub const PREVIOUS: &str = "VLAN précédent";
/// Va au suivant.
pub const NEXT: &str = "VLAN suivant";
/// N'en suit plus.
pub const LEAVE: &str = "Revenir à la vue physique";
/// Pourquoi les flèches ne vont nulle part.
pub const ALONE: &str = "Aucun autre VLAN n'a de câble";

/// Ce que dit un lecteur d'écran du bouton du menu : « Vue : Physique », ou « Vue : VLAN 30, Téléphonie, 4 câbles ».
pub fn spoken(followed: Option<&Passing>) -> String {
    let shown = followed.map_or_else(|| PHYSICAL.to_owned(), |own| own.vlan.line());
    format!("{VIEW}\u{a0}: {shown}")
}

impl Known {
    /// Son nom, ou qu'il n'en a pas.
    pub fn shown_name(&self) -> &str {
        self.name.as_deref().unwrap_or("sans nom")
    }

    /// Combien de câbles le portent, ou pourquoi aucun.
    pub fn note(&self) -> String {
        match (self.cables, self.shut) {
            (0, 0) => "aucun câble".to_owned(),
            (0, _) => "port coupé".to_owned(),
            (number, _) => cables(number),
        }
    }

    /// « VLAN 30, Téléphonie, 4 câbles ».
    pub fn line(&self) -> String {
        format!("VLAN {}, {}, {}", self.number, self.shown_name(), self.note())
    }

    /// Vrai si l'on cherche celui-ci : par le début de son numéro, ou par son nom, sans accents ni majuscules.
    pub fn is_found(&self, text: &str) -> bool {
        let text = fold(text.trim());
        let own = text.strip_prefix("vlan").map_or(&*text, str::trim);
        self.number.to_string().starts_with(own) || fold(self.shown_name()).contains(&text)
    }
}

impl Passing {
    /// Vrai si des câbles ne le portent pas comme il faut : un triangle le montre.
    pub fn is_uneven(&self) -> bool {
        self.one_sided + self.mixed > 0
    }

    /// La bulle de son bouton : son nom, puis tout ce qui se compte.
    pub fn tip(&self) -> String {
        let (number, name) = (self.vlan.number, self.vlan.shown_name());
        format!("VLAN {number}, {name}\n{}", self.detail())
    }

    /// « VLAN 30, Téléphonie, 4 câbles, 5 équipements ».
    pub fn line(&self) -> String {
        let (number, name) = (self.vlan.number, self.vlan.shown_name());
        format!("VLAN {number}, {name}, {}", self.summary(false))
    }
}
