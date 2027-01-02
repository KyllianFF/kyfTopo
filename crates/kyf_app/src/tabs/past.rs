//! « Versions précédentes » : les regarder, y revenir, en ouvrir une à côté.
//!
//! Une version que l'on regarde prend la place du schéma dans [`super::Tab::session`] : la fenêtre la dessine comme lui, avec sa propre
//! vue. Elle ne se modifie pas, et rien d'elle ne s'enregistre.

use super::{Notice, Tab, Tabs, busy};
use crate::file_texts::Moment;
use crate::files::{Demand, Failure, Moved, Past, Proof, RecentId, Seen, ShelfJob, VersionId, Work};
use crate::plan::Version;
use crate::session::Session;
use kyf_storage::{Erased, Reason, Secrecy, Weight};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::time::Duration;

/// Combien de versions se comptent à la fois : entre deux, celle que l'on choisit s'ouvre.
const BATCH: usize = 8;

/// Le travail qui mérite une version de plus.
const WORK: Duration = Duration::from_secs(10 * 60);

/// Le panneau des versions d'un schéma.
pub struct History {
    work: Work,
    /// Le fichier dont ce sont les versions.
    path: PathBuf,
    lines: Vec<Past>,
    is_known: bool,
    is_unreadable: bool,
    /// Celles dont les équipements restent à compter.
    uncounted: VecDeque<VersionId>,
    /// Celle que l'on regarde, ou qui s'ouvre.
    chosen: Option<VersionId>,
    /// Celle qui est à l'écran.
    seen: Option<VersionId>,
    /// Sa protection.
    secrecy: Secrecy,
    /// « Revenir à cette version » attend que cet état-là soit gardé.
    leaving: Option<Version>,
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

    /// Vrai si leur dossier n'a pas pu être lu : ne pas dire alors qu'il n'y en a aucune.
    pub fn is_unreadable(&self) -> bool {
        self.is_unreadable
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
        self.chosen != self.seen
    }

    /// Vrai entre « Revenir à cette version » et sa réponse : le choix ne change plus.
    pub fn is_going_back(&self) -> bool {
        self.leaving.is_some()
    }

    /// Les suivantes à compter.
    fn next_batch(&mut self) -> Option<Demand> {
        let count = self.uncounted.len().min(BATCH);
        let ids: Vec<VersionId> = self.uncounted.drain(..count).collect();
        let job = ShelfJob::Count(self.work, self.path.clone(), ids);
        (count > 0).then_some(Demand::Shelf(job))
    }
}

impl Tabs {
    /// Vrai si « Versions précédentes » a un sens : elles se rangent par fichier, un schéma sans fichier n'en a pas.
    pub fn has_history(&self, work: Work) -> bool {
        self.get(work).is_some_and(|tab| tab.keeping().path().is_some())
    }

    /// Ouvre le panneau, pour ce schéma. Sans effet s'il n'a pas de fichier.
    pub fn show_history(&mut self, work: Work, now: Duration) {
        let path = self.get(work).and_then(|tab| tab.keeping().path());
        let Some(path) = path.map(ToOwned::to_owned) else {
            return;
        };
        self.hide_history(now);
        self.history = Some(History {
            work,
            path,
            lines: Vec::new(),
            is_known: false,
            is_unreadable: false,
            uncounted: VecDeque::new(),
            chosen: None,
            seen: None,
            secrecy: Secrecy::Ordinary,
            leaving: None,
        });
        self.seek_versions();
    }

    /// « Chercher le fichier… » l'a retrouvé là. S'il n'y avait aucune version à cette heure-là, les siennes y vont. Sinon, ou si elles
    /// ne le peuvent pas, elles restent où elles sont, et [`Notice::VersionsStayed`] le dit.
    pub(super) fn move_versions(&mut self, work: Work, old: PathBuf, new: PathBuf, since: Option<Duration>) {
        // Celles que l'on regarde et qui restent se lisent encore à l'ancienne place.
        let history = self.history.as_mut();
        let history = history.filter(|history| since.is_some() && history.path == old);
        let is_shown = history.map(|history| history.path.clone_from(&new)).is_some();
        self.lead(ShelfJob::Move {
            work,
            old,
            new,
            proof: Proof::Given(since),
            was_open: false,
        });
        if is_shown {
            self.seek_versions();
        }
    }

    /// Envoie un [`ShelfJob::Move`]. Aucun de ses deux fichiers ne s'efface avant la réponse.
    pub(super) fn lead(&mut self, job: ShelfJob) {
        if let ShelfJob::Move { old, new, .. } = &job {
            self.moving.push((RecentId::of(old), RecentId::of(new)));
        }
        self.out.push(Demand::Shelf(job));
    }

    /// Les versions ont suivi, ou non.
    pub(super) fn moved(&mut self, moved: Moved) {
        let way = (moved.old, moved.new);
        if let Some(rank) = self.moving.iter().position(|one| *one == way) {
            self.moving.remove(rank);
        }
        if let Some(lines) = moved.lines {
            self.recents.arrived(lines);
            if !moved.has_stayed {
                self.recents.drop_drawing(moved.old);
            }
        }
        // Son message est là où il s'est ouvert ; fermé depuis, il n'y a plus rien à dire.
        if moved.has_stayed
            && let Some(tab) = self.get(moved.work)
        {
            let name = tab.name();
            self.say(
                moved.work,
                Notice::VersionsStayed(name, moved.was_open, moved.old),
            );
        }
    }

    /// Vrai si des versions arrivent à cette place, ou la quittent.
    pub(super) fn is_moving(&self, id: RecentId) -> bool {
        self.moving.iter().any(|(old, new)| *old == id || *new == id)
    }

    fn seek_versions(&mut self) {
        if let Some(history) = &self.history {
            let job = ShelfJob::Versions(history.work, history.path.clone());
            self.out.push(Demand::Shelf(job));
        }
    }

    /// Le panneau, s'il est ouvert et si son schéma est celui que l'on regarde.
    pub fn history(&self) -> Option<&History> {
        self.history
            .as_ref()
            .filter(|history| self.shown == Some(history.work))
    }

    /// Ferme le panneau. Le schéma revient tel qu'il était, avec sa vue.
    pub fn hide_history(&mut self, _now: Duration) {
        if let Some(history) = self.history.take()
            && let Some(tab) = self.tab(Some(history.work))
        {
            tab.viewed = None;
        }
    }

    /// Ferme le panneau de ce schéma, s'il est ouvert.
    pub(super) fn end_history(&mut self, work: Work) {
        if self.history.as_ref().is_some_and(|history| history.work == work) {
            self.hide_history(Duration::ZERO);
        }
    }

    /// Remet le panneau d'accord avec son schéma : il a pu se fermer, ou changer de fichier.
    pub(super) fn tend_history(&mut self) {
        let Some(history) = &mut self.history else { return };
        let Some(tab) = self.all.iter().find(|tab| tab.work() == history.work) else {
            self.history = None;
            return;
        };
        // Son fichier a disparu : ses versions sont toujours là. On en regarde une : elle reste à l'écran.
        let path = tab.keeping.path().filter(|path| **path != history.path);
        if let Some(path) = path.filter(|_| history.chosen.is_none()) {
            history.path = path.to_owned();
            history.is_known = false;
            history.lines.clear();
            history.uncounted.clear();
            self.seek_versions();
        }
    }

    /// Regarde cette version ; `None` : « Maintenant ». Si elle ne s'ouvre pas, [`Notice::VersionLost`] le dit et rien ne change.
    pub fn look_at(&mut self, version: Option<VersionId>, now: Duration) {
        let Some(history) = self.history.as_mut().filter(|history| history.leaving.is_none()) else {
            return;
        };
        let is_known = |id: &VersionId| history.lines.iter().any(|line| line.id == *id);
        if version == history.chosen || !version.as_ref().is_none_or(is_known) {
            return;
        }
        history.chosen = version;
        let (work, path) = (history.work, history.path.clone());
        match version {
            None => {
                history.seen = None;
                if let Some(tab) = self.tab(Some(work)) {
                    tab.viewed = None;
                }
            }
            Some(id) if history.seen != Some(id) => {
                if let Some(tab) = self.tab(Some(work)) {
                    tab.leave();
                    tab.tell(now);
                }
                self.out.push(Demand::Shelf(ShelfJob::Look(work, path, id)));
            }
            Some(_) => {}
        }
    }

    pub(super) fn listed(&mut self, work: Work, lines: Result<Vec<Past>, Failure>) {
        let Some(history) = self.history.as_mut().filter(|history| history.work == work) else {
            return;
        };
        history.is_known = true;
        history.is_unreadable = lines.is_err();
        // Celles que l'on connaissait restent.
        let Ok(mut lines) = lines else { return };
        let counts: HashMap<VersionId, Option<usize>> =
            history.lines.iter().map(|line| (line.id, line.devices)).collect();
        for line in &mut lines {
            let known = counts.get(&line.id).copied().flatten();
            line.devices = line.devices.or(known);
        }
        let uncounted = lines.iter().filter(|line| line.devices.is_none());
        history.uncounted = uncounted.map(|line| line.id).collect();
        // Celle que l'on regarde a pu être retirée depuis : sa ligne reste tant qu'on la regarde.
        let chosen = history
            .chosen()
            .filter(|chosen| lines.iter().all(|line| line.id != chosen.id));
        if let Some(chosen) = chosen {
            let rank = lines.partition_point(|line| line.taken >= chosen.taken);
            lines.insert(rank, chosen.clone());
        }
        history.lines = lines;
        self.out.extend(history.next_batch());
    }

    pub(super) fn counted(&mut self, work: Work, counts: &[(VersionId, usize)]) {
        let Some(history) = self.history.as_mut().filter(|history| history.work == work) else {
            return;
        };
        for line in &mut history.lines {
            let count = counts.iter().find(|(id, _)| *id == line.id);
            line.devices = count.map(|(_, count)| *count).or(line.devices);
        }
        self.out.extend(history.next_batch());
    }

    pub(super) fn looked(
        &mut self,
        work: Work,
        id: VersionId,
        found: Result<Box<(Session, Secrecy)>, Failure>,
    ) {
        let Some(history) = self.history.as_mut().filter(|history| history.work == work) else {
            return;
        };
        let Some(tab) = self.all.iter_mut().find(|tab| tab.work() == work) else {
            return;
        };
        if history.chosen != Some(id) || history.seen == Some(id) {
            // On a choisi autre chose depuis.
            return;
        }
        match found {
            Ok(found) => {
                let (mut session, secrecy) = *found;
                session.look_like(tab.session());
                // Une version se regarde en entier.
                session.leave_near();
                tab.viewed = Some(Box::new(session));
                (history.seen, history.secrecy) = (Some(id), secrecy);
            }
            Err(_) => {
                history.chosen = history.seen;
                let name = tab.name();
                self.say(work, Notice::VersionLost(name));
            }
        }
    }

    /// Vrai si l'on peut revenir à la version que l'on regarde : elle est à l'écran, et le schéma peut changer.
    pub fn can_go_back(&self) -> bool {
        let Some(history) = &self.history else {
            return false;
        };
        let tab = self.get(history.work);
        let past = tab.and_then(|tab| Some((tab, tab.viewed.as_deref()?)));
        !history.is_opening()
            && !history.is_going_back()
            && past.is_some_and(|(tab, past)| tab.session.can_go_back_to(past))
    }

    /// « Revenir à cette version », celle que l'on regarde. L'état présent est gardé d'abord ; s'il ne l'est pas,
    /// [`Notice::NotGoneBack`] le dit et rien ne change. Puis le panneau se ferme, et Ctrl+Z défait. Sans effet si
    /// [`Tabs::can_go_back`] est faux.
    pub fn go_back(&mut self, now: Duration) {
        if !self.can_go_back() {
            return;
        }
        let Some(history) = &mut self.history else { return };
        let Some(tab) = self.all.iter_mut().find(|tab| tab.work() == history.work) else {
            return;
        };
        tab.tell(now);
        history.leaving = Some(tab.session.version());
        // Il a pu changer de fichier pendant qu'on regardait : c'est avec celui d'aujourd'hui que cet état se cherchera.
        let path = tab.keeping.path().unwrap_or(&history.path).to_owned();
        let saving = tab.session.saving();
        let secrecy = tab.keeping.secrecy();
        let job = ShelfJob::Keep(history.work, path, Reason::GoingBack, saving, secrecy);
        self.out.push(Demand::Shelf(job));
    }

    /// Le fichier vient de s'écrire : après dix minutes de travail, cet état-là se garde.
    pub(super) fn keep_working(&mut self, work: Work, seen: &Seen, now: Duration) {
        let Some(tab) = self.tab(Some(work)) else { return };
        if tab
            .worked_since
            .is_some_and(|since| now.saturating_sub(since) >= WORK)
        {
            tab.worked_since = None;
            let (path, saving) = (seen.path.clone(), seen.saving.clone());
            let keep = ShelfJob::Keep(work, path, Reason::Working, saving, seen.secrecy);
            self.out.push(Demand::Shelf(keep));
        }
    }

    /// `state` : l'état du schéma dont parle la réponse.
    pub(super) fn kept(
        &mut self,
        work: Work,
        reason: Reason,
        state: Version,
        kept: Result<(), Failure>,
        now: Duration,
    ) {
        if kept.is_ok() {
            self.trim_versions();
        }
        match (reason, kept) {
            (Reason::GoingBack, kept) => self.gone_back(work, state, kept, now),
            (Reason::Working, Err(_)) => {
                // Au prochain enregistrement.
                if let Some(tab) = self.tab(Some(work)) {
                    tab.worked_since = Some(Duration::ZERO);
                }
            }
            (_, Ok(())) if self.history.as_ref().is_some_and(|history| history.work == work) => {
                self.seek_versions();
            }
            _ => {}
        }
    }

    pub(super) fn trim_versions(&mut self) {
        let local = self.local.unwrap_or(Moment::utc);
        self.out
            .push(Demand::Shelf(ShelfJob::Trim(self.kept_versions, local)));
    }

    /// Combien de versions de chaque schéma se gardent : le réglage. Jamais moins de 50. Rien ne s'efface avant le prochain ménage.
    pub fn set_kept_versions(&mut self, count: usize) {
        self.kept_versions = count;
    }

    /// Le même. Sans réglage, 50.
    pub fn kept_versions(&self) -> usize {
        self.kept_versions.max(kyf_storage::LAST_VERSIONS)
    }

    /// Pèse les versions de ce poste : voir [`Tabs::weight`].
    pub fn weigh_versions(&mut self) {
        self.weight = None;
        self.out.push(Demand::Shelf(ShelfJob::Weigh));
    }

    /// Ce que pèsent les versions de ce poste. `None` : elles se pèsent encore, ou personne ne l'a demandé.
    pub fn weight(&self) -> Option<Weight> {
        self.weight
    }

    /// « Effacer des versions… », une fois confirmé : chaque schéma ne garde que sa dernière. [`Notice::Thinned`] dit ce qui est parti.
    pub fn thin_versions(&mut self) {
        self.weight = None;
        self.out.push(Demand::Shelf(ShelfJob::Thin));
    }

    pub(super) fn weighed(&mut self, weight: Weight, erased: Option<Erased>) {
        self.weight = Some(weight);
        if let Some(erased) = erased {
            self.say(Work::start(), Notice::Thinned(erased));
            // Le panneau des versions est peut-être ouvert dessous.
            self.seek_versions();
        }
    }

    fn gone_back(&mut self, work: Work, state: Version, kept: Result<(), Failure>, now: Duration) {
        let Some(history) = self.history.as_mut().filter(|history| history.work == work) else {
            return;
        };
        // La réponse à un retour abandonné ne vaut pas pour le suivant.
        if history.leaving.take_if(|leaving| *leaving == state).is_none() {
            return;
        }
        let secrecy = history.secrecy;
        let Some(tab) = self.all.iter_mut().find(|tab| tab.work() == work) else {
            return;
        };
        let name = tab.name();
        if let Err(failure) = kept {
            return self.say(work, Notice::NotGoneBack(name, failure));
        }
        if !self.can_go_back() {
            // Son fichier vient d'être pris ailleurs : il ne se modifie plus.
            return self.say(work, Notice::NotGoneBack(name, Failure::Storage(busy())));
        }
        if self.get(work).is_some_and(|tab| tab.session.version() != state) {
            // Il vient d'être relu : cet état-là n'est pas gardé.
            return self.go_back(now);
        }
        if let Some(tab) = self.tab(Some(work)) {
            tab.go_back(secrecy, now);
        }
        self.history = None;
    }

    /// « Ouvrir à côté », celle que l'on regarde : un onglet de plus, sans fichier. Rend le sien. Le schéma, lui, revient à « Maintenant ».
    pub fn open_beside(&mut self, now: Duration) -> Option<Work> {
        let history = self.history.as_mut()?;
        if history.is_opening() || history.is_going_back() {
            return None;
        }
        let tab = self.all.iter_mut().find(|tab| tab.work() == history.work)?;
        let mut session = *tab.viewed.take()?;
        (history.chosen, history.seen) = (None, None);
        let (name, secrecy) = (tab.name(), history.secrecy);
        session.freeze(false);
        let title = self.unique(&name);
        Some(self.add_work(session, &title, secrecy, now))
    }
}

impl Tab {
    /// Devient la version que l'on regarde, sans que l'image bouge.
    fn go_back(&mut self, secrecy: Secrecy, now: Duration) {
        if let Some(past) = self.viewed.take()
            && self.session.go_back_to(&past).is_ok()
        {
            self.session.look_like(&past);
            self.keeping.protect(secrecy);
            // Sans attendre un autre événement : il reste à l'enregistrer.
            self.tell(now);
        }
    }
}
