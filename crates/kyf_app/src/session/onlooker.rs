//! Regarder le même schéma sans y toucher : ce que montre « Présenter ». Une session à part, sans historique ni fichier, où rien ne se
//! modifie. La première ne sait rien de ce que l'on y fait, et garde sa vue et son choix.

use super::Session;
use crate::plan::{Draft, Version};
use kyf_layout::Hints;
use kyf_model::{Document, VlanId};
use std::sync::Arc;

impl Session {
    /// La page que l'on voit, avec le plan déjà calculé : elle se montre tout de suite, et pareille.
    pub(crate) fn onlooker(&self) -> Self {
        let plan = Arc::clone(&self.plan);
        // Le plan peut être en retard d'une action : son document est alors celui d'avant, et les rangs restent les siens.
        let mut own = Self::with_plan(plan);
        own.freeze(true);
        own.whole.clone_from(&self.whole);
        own.follow(self.followed());
        own
    }

    /// Une page de ce schéma, avec le VLAN suivi. `memory` : les routes déjà choisies. Long : à faire sur un autre fil.
    pub(crate) fn page_of(
        whole: &Arc<Document>,
        page: usize,
        memory: &Arc<Hints>,
        vlan: Option<VlanId>,
    ) -> Self {
        let first = Draft {
            version: Version::next(),
            document: whole.on_page(page),
            memory: Arc::clone(memory),
            following: None,
        };
        let mut own = Self::with_plan(Arc::new(first.compute()));
        own.freeze(true);
        own.whole = Some(Arc::clone(whole));
        own.follow(vlan);
        if let Some(draft) = own.draft() {
            own.receive(draft.compute());
        }
        own
    }

    /// Le schéma avec toutes ses pages, et les routes que son plan a choisies.
    pub(crate) fn pages_and_routes(&self) -> (Arc<Document>, Arc<Hints>) {
        let whole = self.whole.as_ref().unwrap_or(&self.document);
        (Arc::clone(whole), Arc::clone(&self.memory))
    }
}
