//! Le VLAN que l'on suit sur le plan. C'est une façon de regarder : le document, son fichier et l'historique n'y changent pas, et un
//! schéma en lecture seule se suit aussi.

use super::Session;
use crate::focus::Target;
use crate::following::{Known, Passing, known};
use kyf_model::{Document, VlanId};
use std::sync::Arc;

impl Session {
    /// Par où passe le VLAN suivi, dans le document de maintenant. `None` : on regarde tout.
    pub fn following(&self) -> Option<&Passing> {
        self.following.as_deref()
    }

    /// Suit ce VLAN, ou revient à la vue physique. Un VLAN que le schéma n'a pas ne se suit pas. Le plan suit un instant plus tard : voir
    /// [`Session::draft`]. Aller à une autre page le garde : on voit alors par où il y passe.
    pub fn follow(&mut self, vlan: Option<VlanId>) {
        if vlan != self.followed() {
            let document = Arc::clone(&self.document);
            self.follow_in(&document, vlan);
        }
    }

    /// Comme [`Session::follow`], pour un schéma qui n'est qu'une page de `document` : un VLAN d'une autre page se suit aussi.
    pub(crate) fn follow_in(&mut self, document: &Document, vlan: Option<VlanId>) {
        let passing = vlan.and_then(|vlan| Passing::of(document, &self.sheet, vlan));
        self.following = passing.map(Arc::new);
    }

    /// Les VLAN que l'on peut suivre ici : voir [`known`].
    pub fn vlans(&self) -> Vec<Known> {
        known(&self.document, &self.sheet)
    }

    /// Le VLAN suivi.
    pub fn followed(&self) -> Option<VlanId> {
        self.following().map(|own| own.vlan.number)
    }

    /// Le document vient de changer, ou la page que l'on regarde : par où passe-t-il maintenant ? S'il n'y est plus, on revient à la vue
    /// physique.
    pub(super) fn follow_again(&mut self) {
        if let Some(vlan) = self.followed() {
            let document = Arc::clone(&self.document);
            self.follow_in(&document, Some(vlan));
        }
    }

    /// Vrai si le plan à l'écran pâlit ceci : le VLAN suivi n'y passe pas. Ce qui ressort parce qu'on le survole ou qu'on l'a choisi ne
    /// pâlit pas.
    pub fn is_pale(&self, target: Option<Target>) -> bool {
        let Some(target) = target.filter(|target| !self.plan.carries(*target)) else {
            return false;
        };
        let focus = self.focus();
        let stands_out = if focus.fades() {
            focus.keeps(target)
        } else {
            match target {
                Target::Device(rank) => focus.mark(rank).is_some(),
                // Choisir un équipement épaissit ses câbles : ceux où le VLAN ne passe pas restent pâles.
                Target::Cable(rank) => focus.is_chosen_cable(rank),
                Target::Exit(rank) => focus.is_chosen_exit(rank),
                Target::Relation(_) => true,
                Target::Cables(set) => {
                    let mut cables = self.plan.ties.set(set).iter();
                    cables.any(|rank| focus.is_chosen_cable(*rank))
                }
                // Le plan les porte toujours : elles n'arrivent pas ici.
                Target::Area(_) | Target::Note(_) => true,
            }
        };
        !stands_out
    }
}

#[cfg(test)]
mod tests;
