//! Ce que disent le menu des vues et le bandeau du VLAN suivi (planche 2P).

use super::{Known, Passing, cables};
use kyf_model::{VlanId, fold};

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
/// Le bandeau.
pub const BAND: &str = "VLAN suivi";
/// Son premier bouton.
pub const PREVIOUS: &str = "VLAN précédent";
/// Le deuxième.
pub const NEXT: &str = "VLAN suivant";
/// Celui qui le ferme.
pub const LEAVE: &str = "Revenir à la vue physique";
/// Pourquoi les flèches ne vont nulle part.
pub const ALONE: &str = "Aucun autre VLAN n'a de câble";

/// Ce que dit le bouton du menu, et son nom au lecteur d'écran.
pub fn button(followed: Option<VlanId>) -> (String, String) {
    let shown = followed.map_or_else(|| PHYSICAL.to_owned(), |vlan| format!("VLAN {vlan}"));
    (format!("{VIEW}\u{a0}: {shown}"), shown)
}

/// La même chose, dans « ··· » : « Vue physique », ou « Vue VLAN 30 ».
pub fn line(followed: Option<VlanId>) -> String {
    followed.map_or_else(|| "Vue physique".to_owned(), |vlan| format!("Vue VLAN {vlan}"))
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
    /// « VLAN 30, Téléphonie, 4 câbles, 5 équipements ».
    pub fn line(&self) -> String {
        let (number, name) = (self.vlan.number, self.vlan.shown_name());
        format!("VLAN {number}, {name}, {}", self.summary(false))
    }
}
