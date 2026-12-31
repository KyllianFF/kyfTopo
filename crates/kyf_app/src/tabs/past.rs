//! « Versions précédentes » : les regarder, y revenir, en ouvrir une à côté.
//!
//! Une version que l'on regarde prend la place du schéma dans [`super::Tab::session`] : la fenêtre la dessine comme lui, avec sa propre
//! vue. Elle ne se modifie pas, et rien d'elle ne s'enregistre.

use super::Tabs;
use crate::files::{Demand, Past, ShelfJob, VersionId, Work};
use std::time::Duration;

/// Le panneau des versions d'un schéma.
pub struct History {
    pub(super) work: Work,
    pub(super) lines: Vec<Past>,
    pub(super) is_known: bool,
    /// Celle que l'on regarde, ou qui s'ouvre.
    pub(super) chosen: Option<VersionId>,
    pub(super) is_opening: bool,
}

impl History {
    /// Le schéma.
    pub fn work(&self) -> Work {
        self.work
    }

    /// Faux tant que la liste n'a pas été lue.
    pub fn is_known(&self) -> bool {
        self.is_known
    }

    /// Les versions, la plus récente d'abord. « Maintenant » n'y est pas.
    pub fn lines(&self) -> &[Past] {
        &self.lines
    }

    /// La ligne choisie. `None` : « Maintenant ».
    pub fn chosen(&self) -> Option<&Past> {
        let chosen = self.chosen?;
        self.lines.iter().find(|line| line.id == chosen)
    }

    /// Vrai tant que la version choisie n'est pas encore à l'écran : le plan montre encore ce qui précède.
    pub fn is_opening(&self) -> bool {
        self.is_opening
    }
}

impl Tabs {
    /// Vrai si « Versions précédentes » a un sens : elles se rangent par fichier, un schéma sans fichier n'en a pas.
    pub fn has_history(&self, work: Work) -> bool {
        self.get(work).is_some_and(|tab| tab.keeping().path().is_some())
    }

    /// Ouvre le panneau, pour ce schéma. Sans effet s'il n'a pas de fichier.
    pub fn show_history(&mut self, work: Work, _now: Duration) {
        let path = self.get(work).and_then(|tab| tab.keeping().path());
        let Some(path) = path.map(ToOwned::to_owned) else {
            return;
        };
        self.out.push(Demand::Shelf(ShelfJob::Versions(work, path)));
        self.history = Some(History {
            work,
            lines: Vec::new(),
            is_known: false,
            chosen: None,
            is_opening: false,
        });
    }

    /// Le panneau, s'il est ouvert et si son schéma est celui que l'on regarde.
    pub fn history(&self) -> Option<&History> {
        self.history
            .as_ref()
            .filter(|history| self.shown == Some(history.work))
    }

    /// Ferme le panneau. Le schéma revient tel qu'il était, avec sa vue.
    pub fn hide_history(&mut self, now: Duration) {
        self.look_at(None, now);
        self.history = None;
    }

    /// Regarde cette version ; `None` : « Maintenant ». Si elle ne s'ouvre pas, [`super::Notice::VersionLost`] le dit et rien ne change.
    pub fn look_at(&mut self, version: Option<VersionId>, _now: Duration) {
        // En attendant le corps : on ne regarde que « Maintenant ».
        let _ = version;
        if let Some(history) = &mut self.history {
            (history.chosen, history.is_opening) = (None, false);
        }
    }

    /// « Revenir à cette version », celle que l'on regarde. L'état présent est gardé d'abord ; s'il ne l'est pas,
    /// [`super::Notice::NotGoneBack`] le dit et rien ne change. Puis le panneau se ferme, et Ctrl+Z défait.
    pub fn go_back(&mut self, _now: Duration) {}

    /// « Ouvrir à côté », celle que l'on regarde : un onglet de plus, sans fichier. Rend le sien.
    pub fn open_beside(&mut self, _now: Duration) -> Option<Work> {
        None
    }
}
