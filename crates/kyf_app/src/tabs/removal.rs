//! Mettre un fichier à la Corbeille de Windows, l'en sortir, ou l'effacer.

use super::{Notice, Tabs};
use crate::files::{Doomed, Failure, RecentId, Recycled, Work, shown_name};
use std::path::PathBuf;
use std::time::Duration;

/// Quel fichier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    /// Celui d'une ligne des récents.
    Recent(RecentId),
    /// Celui d'un onglet.
    Tab(Work),
}

/// Ce que l'utilisateur est en train de retirer.
#[derive(Default)]
pub(super) struct Removing {
    /// Pas de Corbeille : la question attend.
    pub no_bin: Option<Doomed>,
    /// « Supprimer pour de bon ? » : la question attend.
    pub for_good: Option<Doomed>,
    /// Le dernier mis à la Corbeille, pour « Annuler ».
    pub last: Option<(Work, Recycled)>,
}

impl Tabs {
    /// « Mettre à la Corbeille », sans question. Une version est gardée avant, et l'onglet se ferme. La suite : [`Notice::Recycled`],
    /// [`super::Question::NoBin`] ou [`Notice::NotRemoved`].
    pub fn recycle(&mut self, which: Which, _now: Duration) {
        self.refuse(which);
    }

    /// « Annuler », sur [`Notice::Recycled`] : le fichier revient à sa place, pas l'onglet.
    pub fn restore(&mut self, _now: Duration) {
        let Some((work, recycled)) = &self.removing.last else {
            return;
        };
        let (work, name) = (*work, shown_name(&recycled.path));
        self.say(work, Notice::NotRestored(name, Failure::Crash));
    }

    /// « Supprimer pour de bon… » : pose [`super::Question::Erase`], une fois lu ce qui partirait. Rien n'est encore effacé.
    pub fn ask_erase(&mut self, which: Which, _now: Duration) {
        self.refuse(which);
    }

    /// Oui à [`super::Question::Erase`] : le fichier, ses versions, son brouillon et son aperçu sont effacés. Oui à
    /// [`super::Question::NoBin`] : le fichier seul ; ses versions restent. Dans les deux cas, seulement s'il est encore celui que la
    /// question a montré.
    pub fn erase(&mut self, _now: Duration) {
        let doomed = self.removing.for_good.take().or(self.removing.no_bin.take());
        if let Some(doomed) = doomed {
            self.say(doomed.work(), Notice::NotRemoved(doomed.name(), Failure::Crash));
        }
    }

    /// « Annuler », ou « Garder le fichier » : rien ne bouge.
    pub fn spare(&mut self) {
        (self.removing.for_good, self.removing.no_bin) = (None, None);
    }

    fn path_of(&self, which: Which) -> Option<(Work, PathBuf)> {
        match which {
            Which::Recent(id) => Some((Work::start(), self.recents.get(id)?.path.clone())),
            Which::Tab(work) => Some((work, self.get(work)?.keeping().path()?.to_owned())),
        }
    }

    /// En attendant le corps : rien n'est retiré, et c'est dit.
    fn refuse(&mut self, which: Which) {
        if let Some((work, path)) = self.path_of(which) {
            self.say(work, Notice::NotRemoved(shown_name(&path), Failure::Crash));
        }
    }
}
