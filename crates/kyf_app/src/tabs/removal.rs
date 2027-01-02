//! Mettre un fichier à la Corbeille de Windows, l'en sortir, ou l'effacer.
//!
//! Un onglet de ce fichier écrit d'abord ce qui attend. Il est ensuite mis de côté, le temps de la demande : si elle échoue, il revient
//! à sa place, tel quel.

use super::{Notice, Question, Tab, Tabs};
use crate::files::{
    Demand, Doomed, Errand, Failure, FileJob, FileReply, Leftover, RecentId, RecoveryJob, Recycled, Removal,
    Removed, ShelfJob, Work, shown_name,
};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Le temps laissé à un onglet pour écrire ce qui attend.
const SETTLING: Duration = Duration::from_secs(5);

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
    /// Les questions qui attendent, la première posée en tête : une autre ne prend jamais sa place sous le doigt de l'utilisateur.
    questions: VecDeque<Question>,
    /// Ce qui se fait.
    running: Vec<Running>,
    /// Les fichiers effacés dont les copies s'effacent encore.
    clearing: Vec<Clearing>,
    /// Le dernier mis à la Corbeille, pour « Annuler ».
    last: Option<(Work, Recycled)>,
}

struct Running {
    path: PathBuf,
    step: Step,
    /// Ses onglets, mis de côté.
    away: Vec<Away>,
}

enum Step {
    /// Ses onglets écrivent ce qui attend, depuis ce moment.
    Settling(Then, Duration),
    /// Le disque répondra à cette demande.
    Asked(Errand, Then),
}

/// Ce que l'on veut de ce fichier.
#[derive(Clone)]
enum Then {
    Recycle,
    Weigh,
    Restore(Recycled),
    /// L'effacer seul.
    Erase,
    /// L'effacer avec tout ce que ce poste en garde. Vrai : il est déjà parti.
    EraseAll(bool),
}

struct Away {
    tab: Tab,
    /// Son rang, parmi les ouverts ou parmi les fermés.
    rank: usize,
    /// Le rang qu'il avait ouvert, s'il est fermé.
    closed: Option<usize>,
    was_shown: bool,
}

struct Clearing {
    work: Work,
    path: PathBuf,
    name: String,
    /// Ce qui a résisté au fil des reprises, puis à celui des versions.
    left: [usize; 2],
    /// Les versions se sont recomptées : l'autre fil les efface aussi, et il a pu finir après.
    is_recounted: bool,
    /// Combien de fils n'ont pas encore répondu.
    waits: u8,
    /// Le fichier était déjà parti.
    was_gone: bool,
    /// Le lancement suivant s'occupera de ce qui résiste.
    will_finish: bool,
    /// Tout est effacé : reste la marque qui disait de finir.
    is_last: bool,
}

impl Removing {
    pub fn question(&self) -> Option<&Question> {
        self.questions.front()
    }

    /// Vrai si cette demande est à nous.
    pub fn waits_for(&self, errand: &Errand) -> bool {
        self.running.iter().any(|one| one.is(errand))
    }

    /// Les onglets mis de côté : une réponse en route leur parvient encore.
    pub fn tabs(&mut self) -> impl Iterator<Item = &mut Tab> {
        let away = self.running.iter_mut().flat_map(|one| &mut one.away);
        away.map(|one| &mut one.tab)
    }

    pub fn wake(&self) -> Option<Duration> {
        let settling = self.running.iter().filter_map(|one| match one.step {
            Step::Settling(_, since) => Some(since + SETTLING),
            Step::Asked(..) => None,
        });
        settling.min()
    }

    fn is_busy_with(&self, path: &Path) -> bool {
        self.running.iter().any(|one| is_same(&one.path, path))
    }
}

impl Running {
    fn is(&self, errand: &Errand) -> bool {
        matches!(&self.step, Step::Asked(own, _) if own == errand)
    }
}

fn is_same(a: &Path, b: &Path) -> bool {
    RecentId::of(a) == RecentId::of(b)
}

fn is_of(tab: &Tab, path: &Path) -> bool {
    tab.keeping.path().is_some_and(|own| is_same(own, path))
}

fn is_left_by(left: &Leftover, path: &Path) -> bool {
    left.note.path.as_deref().is_some_and(|own| is_same(own, path))
}

impl Tabs {
    /// « Mettre à la Corbeille », sans question. Une version est gardée avant, et l'onglet se ferme. La suite : [`Notice::Recycled`],
    /// [`super::Question::NoBin`], [`Notice::NotRecycled`] ou [`Notice::NotRemoved`].
    pub fn recycle(&mut self, which: Which, now: Duration) {
        self.settle(which, Then::Recycle, now);
    }

    /// « Annuler », sur [`Notice::Recycled`] : le fichier revient à sa place, avec sa ligne. Pas l'onglet.
    pub fn restore(&mut self, _now: Duration) {
        if let Some((work, recycled)) = self.removing.last.take() {
            let path = recycled.path.clone();
            self.ask(
                work,
                path,
                Then::Restore(recycled.clone()),
                Vec::new(),
                Removal::Restore(recycled),
            );
        }
    }

    /// « Supprimer pour de bon… » : pose [`super::Question::Erase`], une fois lu ce qui partirait. Rien n'est encore effacé.
    pub fn ask_erase(&mut self, which: Which, now: Duration) {
        self.settle(which, Then::Weigh, now);
    }

    /// Oui à [`super::Question::Erase`] : le fichier, ses versions, son brouillon et son aperçu sont effacés. Oui à
    /// [`super::Question::NoBin`] : le fichier seul ; ses versions restent. Dans les deux cas, seulement s'il est encore celui que la
    /// question a montré, et si elle dirait encore la même chose. Sinon rien ne s'efface, et elle se repose.
    pub fn erase(&mut self, now: Duration) {
        let (doomed, is_whole) = match self.removing.questions.pop_front() {
            Some(Question::Erase(doomed)) => (doomed, true),
            Some(Question::NoBin(doomed)) => (doomed, false),
            _ => return,
        };
        self.tell_all(&doomed.path, now);
        // Du travail est venu depuis, même enregistré, un onglet, ou des versions en route : la question ne le disait pas.
        let present = self.known(doomed.clone());
        let is_moving = is_whole && self.is_moving(RecentId::of(&doomed.path));
        if is_moving || present.states != doomed.states || !present.asks_like(&doomed, is_whole) {
            let then = if is_whole { Then::Weigh } else { Then::Recycle };
            self.settle_at(doomed.work, doomed.path, then, now);
            return;
        }
        let away = self.set_away(&doomed.path, now);
        let path = doomed.path.clone();
        let then = if is_whole {
            Then::EraseAll(doomed.is_gone())
        } else {
            Then::Erase
        };
        self.ask(doomed.work, path, then, away, Removal::Erase(doomed, is_whole));
    }

    /// « Annuler », ou « Garder le fichier » : rien ne bouge.
    pub fn spare(&mut self) {
        self.removing.questions.pop_front();
    }

    fn settle(&mut self, which: Which, then: Then, now: Duration) {
        let found = match which {
            Which::Recent(id) => self.recents.get(id).map(|line| line.path.clone()),
            Which::Tab(work) => self
                .get(work)
                .and_then(|tab| tab.keeping.path())
                .map(Path::to_owned),
        };
        let Some(path) = found else { return };
        let work = self.all.iter().find(|tab| is_of(tab, &path)).map(Tab::work);
        self.settle_at(work.unwrap_or_else(Work::start), path, then, now);
    }

    fn settle_at(&mut self, work: Work, path: PathBuf, then: Then, now: Duration) {
        // Un second clic n'y change rien.
        if self.removing.is_busy_with(&path) {
            return;
        }
        self.end_history(work);
        self.tell_all(&path, now);
        for tab in self.tabs_of(&path) {
            tab.leave();
            tab.keeping.flush();
        }
        self.removing.running.push(Running {
            path,
            step: Step::Settling(then, now),
            away: Vec::new(),
        });
    }

    fn tabs_of(&mut self, path: &Path) -> impl Iterator<Item = &mut Tab> {
        let closed = self.closed.iter_mut().map(|(_, tab)| tab);
        let all = self.all.iter_mut().chain(closed);
        all.filter(move |tab| is_of(tab, path))
    }

    /// Les travaux de ce fichier que le disque est en train d'écarter. Ils ne s'enregistrent plus : ce sont bientôt des versions.
    fn aside_of(&self, path: &Path) -> impl Iterator<Item = &Tab> {
        let aside = self.going_aside.iter().map(|(_, tab)| tab);
        aside.filter(move |tab| is_of(tab, path))
    }

    /// Vrai si le disque est en train d'écarter un travail de ce fichier, ou ce qu'un autre lancement en a laissé.
    fn is_putting_aside(&self, path: &Path) -> bool {
        self.aside_of(path).next().is_some() || self.leaving.iter().any(|left| is_left_by(left, path))
    }

    fn tell_all(&mut self, path: &Path, now: Duration) {
        for tab in self.tabs_of(path) {
            tab.tell(now);
        }
    }

    fn has_unsaved(&mut self, path: &Path) -> bool {
        self.tabs_of(path).any(|tab| tab.keeping.has_unsaved())
            || self.aside_of(path).any(|tab| tab.keeping.has_unsaved())
    }

    /// Envoie au disque ce qui n'attend plus d'onglet.
    pub(super) fn tend_removals(&mut self, now: Duration) {
        let mut rank = 0;
        while let Some(one) = self.removing.running.get(rank) {
            let Step::Settling(then, since) = &one.step else {
                rank += 1;
                continue;
            };
            let (then, path, is_late) = (then.clone(), one.path.clone(), now >= *since + SETTLING);
            let is_stuck = |tab: &mut Tab| {
                let keeping = &tab.keeping;
                keeping.has_unsaved() && (keeping.failure().is_some() || keeping.lock().is_some())
            };
            let is_settled =
                !self.is_putting_aside(&path) && self.tabs_of(&path).all(|tab| tab.keeping.is_settled());
            let is_blocked = !is_settled && (is_late || self.tabs_of(&path).any(is_stuck));
            let is_moving = self.is_moving(RecentId::of(&path));
            let is_ready = (is_settled || is_blocked) && (is_late || !is_moving);
            if !is_ready && !self.is_leaving {
                rank += 1;
                continue;
            }
            self.removing.running.remove(rank);
            // kyfTopo se ferme : rien n'est retiré sans que l'utilisateur le voie.
            if self.is_leaving {
                continue;
            }
            let open = self.all.iter().find(|tab| is_of(tab, &path)).map(Tab::work);
            let work = open.unwrap_or_else(Work::start);
            match then {
                Then::Recycle if is_blocked => {
                    // Le disque peut tarder sans rien devoir : un contrôle sans réponse, une copie qui s'efface encore.
                    let notice = if self.has_unsaved(&path) {
                        Notice::NotRecycled(shown_name(&path), open.is_some())
                    } else {
                        Notice::NotRemoved(shown_name(&path), Failure::Late)
                    };
                    self.say(work, notice);
                }
                Then::Recycle => {
                    let away = self.set_away(&path, now);
                    self.ask(work, path.clone(), then, away, Removal::Recycle(path));
                }
                // La question ne saurait pas ce qui partirait.
                _ if is_moving => self.say(work, Notice::NotRemoved(shown_name(&path), Failure::Moving)),
                // Un travail qui ne s'écrit pas : la question le dira.
                _ => self.ask(work, path.clone(), then, Vec::new(), Removal::Weigh(path)),
            }
        }
    }

    fn ask(&mut self, work: Work, path: PathBuf, then: Then, away: Vec<Away>, removal: Removal) {
        let errand = Errand::new(work, &path);
        self.out
            .push(Demand::File(errand.clone(), FileJob::Remove(removal)));
        self.removing.running.push(Running {
            path,
            step: Step::Asked(errand, then),
            away,
        });
    }

    /// Met de côté les onglets de ce fichier, ouverts ou fermés.
    fn set_away(&mut self, path: &Path, now: Duration) -> Vec<Away> {
        let mut away = Vec::new();
        while let Some(rank) = self.closed.iter().position(|(_, tab)| is_of(tab, path)) {
            let (place, tab) = self.closed.remove(rank);
            away.push(Away {
                tab,
                rank,
                closed: Some(place),
                was_shown: false,
            });
        }
        while let Some(rank) = self.all.iter().position(|tab| is_of(tab, path)) {
            let work = self.all[rank].work();
            self.end_history(work);
            let mut tab = self.all.remove(rank);
            tab.leave();
            away.push(Away {
                tab,
                rank,
                closed: None,
                was_shown: self.shown == Some(work),
            });
            self.show_neighbour(rank, work, now);
        }
        away
    }

    /// Les remet à leur place.
    fn give_back(&mut self, away: Vec<Away>, now: Duration) {
        for one in away.into_iter().rev() {
            let work = one.tab.work();
            if let Some(place) = one.closed {
                self.closed
                    .insert(one.rank.min(self.closed.len()), (place, one.tab));
                continue;
            }
            self.all.insert(one.rank.min(self.all.len()), one.tab);
            if one.was_shown {
                self.show(work, now);
            }
        }
    }

    /// Le disque a répondu.
    pub(super) fn removed(&mut self, errand: &Errand, reply: FileReply, now: Duration) {
        let Some(rank) = self.removing.running.iter().position(|one| one.is(errand)) else {
            return;
        };
        let Running { path, step, away } = self.removing.running.remove(rank);
        let Step::Asked(_, then) = step else { return };
        let (work, id, name) = (errand.work(), RecentId::of(&path), shown_name(&path));
        let was_open = away.iter().any(|one| one.closed.is_none());
        let reply = match reply {
            FileReply::Removed(reply) => reply,
            FileReply::Failed(failure) => Removed::Failed(failure),
            _ => Removed::Failed(Failure::Crash),
        };
        match (reply, then) {
            (Removed::Recycled(recycled), _) => {
                self.let_go(&away);
                self.bin_recent(id);
                self.removing.last = Some((work, recycled));
                self.say(work, Notice::Recycled(name, was_open));
            }
            (Removed::Restored(_), _) => {
                self.unbin_recent(id);
                self.say(work, Notice::Restored(name));
            }
            (Removed::NoBin(doomed), _) => {
                self.give_back(away, now);
                let doomed = self.known(doomed);
                self.removing.questions.push_back(Question::NoBin(doomed));
            }
            (Removed::Weighed(doomed), _) => {
                self.give_back(away, now);
                let doomed = self.known(doomed);
                self.removing.questions.push_back(Question::Erase(doomed));
            }
            (Removed::Erased(path, will_finish), Then::EraseAll(was_gone)) => {
                self.let_go(&away);
                let mut works: Vec<Work> = away.iter().map(|one| one.tab.work()).collect();
                // Ceux qui s'écartent encore partent aussi : la réponse du disque n'en ramènera aucun.
                let aside = self.going_aside.extract_if(.., |(_, tab)| is_of(tab, &path));
                for (_, tab) in aside.collect::<Vec<_>>() {
                    works.push(tab.work());
                    self.forget(&tab);
                }
                self.leaving.retain(|left| !is_left_by(left, &path));
                self.clear(
                    works,
                    Clearing {
                        work,
                        path,
                        name,
                        left: [0, 0],
                        is_recounted: false,
                        waits: 2,
                        was_gone,
                        will_finish,
                        is_last: false,
                    },
                );
            }
            (Removed::Erased(..), _) => {
                self.let_go(&away);
                self.recents.erased(id);
                self.out.push(Demand::Shelf(ShelfJob::Forget(id)));
                self.say(work, Notice::Erased(name));
            }
            (Removed::Failed(failure), Then::Restore(recycled)) => {
                // Il est toujours là : le geste peut se refaire, sauf si un autre fichier est parti depuis.
                self.removing.last.get_or_insert((work, recycled));
                self.say(work, Notice::NotRestored(name, failure));
            }
            (Removed::Failed(Failure::Taken(other)), _) => {
                self.give_back(away, now);
                self.say(other, Notice::OpenElsewhere(name));
            }
            (Removed::Failed(failure), _) => {
                self.give_back(away, now);
                self.say(work, Notice::NotRemoved(name, failure));
            }
        }
    }

    fn let_go(&mut self, away: &[Away]) {
        for one in away {
            self.forget(&one.tab);
        }
    }

    /// Ajoute ce que le fil des fichiers ne sait pas.
    fn known(&mut self, doomed: Doomed) -> Doomed {
        let path = doomed.path.clone();
        let mut left = self.leftovers.iter().chain(&self.leaving);
        let has_left = left.any(|left| is_left_by(left, &path));
        let mut states: Vec<_> = self.tabs_of(&path).map(|tab| (tab.work(), tab.told)).collect();
        states.extend(self.aside_of(&path).map(|tab| (tab.work(), tab.told)));
        let has_aside = self.aside_of(&path).any(|tab| tab.keeping.has_copy());
        Doomed {
            has_draft: has_left || has_aside || self.tabs_of(&path).any(|tab| tab.keeping.has_copy()),
            has_leftover: has_left,
            has_unsaved: self.has_unsaved(&path),
            has_preview: self.recents.has_drawing(RecentId::of(&path)),
            is_open: self.all.iter().any(|tab| is_of(tab, &path)),
            unreadable: self.unreadable,
            states,
            ..doomed
        }
    }

    /// Le fichier n'est plus là : efface tout ce que ce poste en garde.
    fn clear(&mut self, works: Vec<Work>, clearing: Clearing) {
        let (work, path) = (clearing.work, clearing.path.clone());
        self.recents.erasing(RecentId::of(&path));
        self.leftovers.retain(|left| !is_left_by(left, &path));
        self.removing.clearing.push(clearing);
        self.out
            .push(Demand::Recovery(work, RecoveryJob::Erase(path.clone(), works)));
        self.out.push(Demand::Shelf(ShelfJob::Erase(work, path)));
    }

    /// Un des deux fils a fini. `left` : ce qui a résisté à celui des reprises, puis à celui des versions.
    pub(super) fn cleared(&mut self, work: Work, left: [usize; 2]) {
        let all = &mut self.removing.clearing;
        let Some(rank) = all.iter().position(|one| one.work == work) else {
            return;
        };
        let one = &mut all[rank];
        for (all, more) in one.left.iter_mut().zip(left) {
            *all += more;
        }
        one.waits -= 1;
        if one.waits > 0 {
            return;
        }
        if one.left[1] > 0 && !one.is_recounted {
            (one.waits, one.is_recounted, one.is_last) = (1, true, false);
            one.left[1] = 0;
            self.out
                .push(Demand::Shelf(ShelfJob::Erase(work, one.path.clone())));
            return;
        }
        let left: usize = one.left.iter().sum();
        if left == 0 && !one.is_last {
            (one.waits, one.is_last) = (1, true);
            let job = ShelfJob::Finished(work, one.path.clone());
            self.out.push(Demand::Shelf(job));
            return;
        }
        // Ce qui résiste s'effacera au lancement suivant : sa marque reste.
        let one = all.remove(rank);
        self.recents.cleared(RecentId::of(&one.path));
        let notice = match (left, one.was_gone) {
            (0, false) => Notice::Erased(one.name),
            (0, true) => Notice::Cleared(one.name),
            (left, false) => Notice::PartlyErased(one.name, left, one.will_finish),
            (left, true) => Notice::PartlyCleared(one.name, left, one.will_finish),
        };
        self.say(work, notice);
    }
}
