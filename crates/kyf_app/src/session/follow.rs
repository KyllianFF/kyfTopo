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
    /// [`Session::draft`].
    pub fn follow(&mut self, vlan: Option<VlanId>) {
        if vlan != self.followed() {
            self.following = vlan
                .and_then(|vlan| Passing::of(self.all_pages(), &self.document, vlan))
                .map(Arc::new);
        }
    }

    /// Le schéma avec toutes ses pages. GARDE : on n'en voit que la première, mais un VLAN d'une autre se suit aussi.
    fn all_pages(&self) -> &Document {
        self.whole.as_deref().unwrap_or(&self.document)
    }

    /// Les VLAN que l'on peut suivre ici : voir [`known`].
    pub fn vlans(&self) -> Vec<Known> {
        known(self.all_pages(), &self.document)
    }

    /// Le VLAN suivi.
    pub fn followed(&self) -> Option<VlanId> {
        self.following().map(|own| own.vlan.number)
    }

    /// Le document vient de changer : par où passe-t-il maintenant ? S'il n'y est plus, on revient à la vue physique.
    pub(super) fn follow_again(&mut self) {
        let vlan = self.followed();
        self.following = vlan
            .and_then(|vlan| Passing::of(self.all_pages(), &self.document, vlan))
            .map(Arc::new);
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
                Target::Cables(set) => {
                    let mut cables = self.plan.ties.set(set).iter();
                    cables.any(|rank| focus.is_chosen_cable(*rank))
                }
            }
        };
        !stands_out
    }
}

#[cfg(test)]
mod tests;
