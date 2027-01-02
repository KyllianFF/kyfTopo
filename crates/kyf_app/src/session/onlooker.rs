//! Regarder le même schéma sans y toucher : ce que montre « Présenter ». Une session à part, sans historique ni fichier, où rien ne se
//! modifie. La première ne sait rien de ce que l'on y fait, et garde sa page, sa vue et son choix.

use super::Session;
use super::pages::Pages;
use crate::following::Passing;
use crate::plan::{Draft, Version};
use kyf_layout::Hints;
use kyf_model::{Document, ObjectId, VlanId};
use std::collections::HashSet;
use std::sync::Arc;

impl Session {
    /// La page que l'on voit, avec le plan déjà calculé : elle se montre tout de suite, et pareille.
    pub(crate) fn onlooker(&self) -> Self {
        // Le plan peut être en retard d'une action : la page est alors celle d'avant, et les rangs restent les siens.
        let mut own = Self::placed(&self.document, self.page(), Arc::clone(&self.plan));
        own.follow(self.followed());
        own.show_relations_like(self.asked_relations());
        own
    }

    /// Une page de ce schéma, avec le VLAN suivi, et les relations d'une sorte inconnue. `memory` : les routes déjà choisies. Long : à faire sur un autre fil.
    pub(crate) fn page_of(
        whole: &Arc<Document>,
        page: usize,
        memory: Arc<Hints>,
        (vlan, newer): (Option<VlanId>, Arc<HashSet<ObjectId>>),
    ) -> Self {
        let sheet = whole.on_page(page);
        let following = vlan
            .and_then(|vlan| Passing::of(whole, &sheet, vlan))
            .map(Arc::new);
        let draft = Draft {
            version: Version::next(),
            document: sheet,
            memory,
            following: following.clone(),
            newer,
        };
        let mut own = Self::placed(whole, page, Arc::new(draft.compute()));
        own.following = following;
        own
    }

    /// Ce schéma entier, à cette page et pour de bon : rien ne s'y modifie.
    pub(crate) fn placed(whole: &Arc<Document>, page: usize, plan: Arc<crate::plan::Plan>) -> Self {
        let mut own = Self::with_plan(Arc::clone(whole), plan, Pages::only(whole, page));
        own.freeze(true);
        own
    }
}
