//! L'accueil : les récents et leurs aperçus.

use super::Tabs;
use crate::files::{Demand, Drawing, Proof, Recent, RecentId, Seen, ShelfJob, Whereabouts, Work};
use kyf_storage::{Secrecy, StorageError};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Les aperçus gardés en mémoire, au plus. Les autres se relisent, sur ce poste.
const DRAWINGS: usize = 8;

/// Un aperçu.
pub enum Preview<'a> {
    /// Pas encore demandé, ou pas encore là.
    Waiting,
    /// Le dernier dessin connu, et sa date.
    Known(&'a Drawing),
    /// Il n'y en a pas sur ce poste, ou le schéma est protégé.
    Absent,
}

/// D'où vient l'ouverture d'un fichier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum From {
    /// Un clic sur cette ligne.
    Line(RecentId),
    /// « Chercher le fichier… », pour cette ligne.
    Sought(RecentId),
}

/// La liste des récents, telle que ce poste la garde.
#[derive(Default)]
pub struct Recents {
    lines: Vec<Recent>,
    is_known: bool,
    /// Les derniers aperçus lus, le plus récent à la fin.
    drawings: Vec<(RecentId, Option<Box<Drawing>>)>,
    /// Les aperçus demandés, qui n'ont pas répondu.
    sought: HashSet<RecentId>,
    /// Ce qu'un clic a appris. Vaut jusqu'à la lecture suivante de la liste.
    marks: HashMap<RecentId, Mark>,
    /// Les lignes que l'on vient de retirer, tant que « Annuler » les rend.
    hidden: Vec<Recent>,
    /// Les fichiers mis à la Corbeille depuis le lancement : leur ligne ne se montre pas, même si la liste se relit.
    binned: HashSet<RecentId>,
    /// Ceux qui s'effacent : une liste demandée avant les rendrait.
    erasing: HashSet<RecentId>,
    /// Le dernier effacé.
    erased: Option<RecentId>,
}

#[derive(Clone, Copy)]
struct Mark {
    whereabouts: Whereabouts,
    /// La liste le disait sur un partage.
    is_shared: bool,
}

impl Recents {
    /// Faux tant que la liste n'a pas été lue : ne pas dire alors « Aucun schéma pour l'instant ».
    pub fn is_known(&self) -> bool {
        self.is_known
    }

    /// Les lignes : les épinglés d'abord, puis le plus récent.
    pub fn all(&self) -> &[Recent] {
        &self.lines
    }

    /// Une ligne.
    pub fn get(&self, id: RecentId) -> Option<&Recent> {
        self.lines.iter().find(|line| line.id() == id)
    }

    /// Vrai si ce fichier n'existe sûrement plus à sa place : un disque fixe de ce poste le dit, ou son partage a répondu, sans lui. Une
    /// clé débranchée, ou une autre branchée à sa place, ne prouve rien.
    pub fn is_surely_missing(&self, id: RecentId) -> bool {
        let Some(line) = self.get(id).filter(|line| line.is_missing()) else {
            return false;
        };
        let answered = line.whereabouts == Whereabouts::Missing(false);
        self.marks.get(&id).is_none_or(|mark| mark.is_shared && answered)
    }

    /// Celles dont le nom ou le dossier contient ce texte, dans le même ordre. Toutes, s'il est vide.
    pub fn search(&self, text: &str) -> Vec<&Recent> {
        let text = text.trim().to_lowercase();
        let has = |line: &&Recent| {
            line.name().to_lowercase().contains(&text) || line.folder().to_lowercase().contains(&text)
        };
        self.lines.iter().filter(has).collect()
    }

    /// Son aperçu. Ne lit rien : voir [`Tabs::seek_preview`].
    pub fn preview(&self, id: RecentId) -> Preview<'_> {
        match self.drawings.iter().find(|(one, _)| *one == id) {
            Some((_, Some(drawing))) => Preview::Known(drawing),
            Some((_, None)) => Preview::Absent,
            None if self.get(id).is_some_and(|line| line.is_protected) => Preview::Absent,
            None => Preview::Waiting,
        }
    }

    /// Vrai si l'on a demandé soi-même que cette ligne s'en aille : retirée, à la Corbeille, ou effacée.
    pub fn is_dismissed(&self, id: RecentId) -> bool {
        self.is_hidden(id) || self.binned.contains(&id) || self.erased == Some(id)
    }

    /// Vrai si cette ligne vient d'être retirée, et peut encore se rendre.
    pub fn is_hidden(&self, id: RecentId) -> bool {
        self.hidden.iter().any(|line| line.id() == id)
    }

    pub(super) fn arrived(&mut self, lines: Vec<Recent>) {
        (self.lines, self.is_known) = (lines, true);
        let is_hidden = |line: &Recent, all: &[Recent]| all.iter().any(|gone| gone.id() == line.id());
        let hidden = &self.hidden;
        let erasing = &self.erasing;
        self.lines
            .retain(|line| !is_hidden(line, hidden) && !erasing.contains(&line.id()));
        // Un autre kyfTopo a remis celle que l'on avait effacée.
        self.erased
            .take_if(|erased| self.lines.iter().any(|line| line.id() == *erased));
        // Une ligne arrivée après son fichier à la Corbeille : « Annuler » la rendra comme les autres.
        let binned = &self.binned;
        let late = self.lines.extract_if(.., |line| binned.contains(&line.id()));
        self.hidden.extend(late);
        for line in &mut self.lines {
            let mark = self.marks.get(&line.id());
            // Ce que le disque de ce poste vient de dire l'emporte.
            if let Some(mark) = mark
                && matches!(line.whereabouts, Whereabouts::Here | Whereabouts::Shared)
            {
                line.whereabouts = mark.whereabouts;
            } else {
                self.marks.remove(&line.id());
            }
        }
    }

    pub(super) fn drew(&mut self, id: RecentId, drawing: Option<Box<Drawing>>) {
        // Le schéma a pu s'enregistrer depuis la demande : ce dessin-là ne vaut plus.
        if !self.sought.remove(&id) {
            return;
        }
        self.drawings.retain(|(one, _)| *one != id);
        self.drawings.push((id, drawing));
        let excess = self.drawings.len().saturating_sub(DRAWINGS);
        self.drawings.drain(..excess);
    }

    /// Ce fichier vient d'être ouvert ou enregistré.
    pub(super) fn saw(&mut self, seen: &Seen) {
        let id = RecentId::of(&seen.path);
        self.drop_drawing(id);
        self.marks.remove(&id);
        // Sa ligne revient : l'oublier maintenant retirerait le fichier que l'on regarde.
        self.hidden.retain(|line| line.id() != id);
        self.binned.remove(&id);
        self.erasing.remove(&id);
        self.erased.take_if(|erased| *erased == id);
        // En tête tout de suite, comme la liste le dira : revenir à l'accueil ne doit pas la montrer deux fois, dans deux ordres.
        if let Some(rank) = self.lines.iter().position(|line| line.id() == id) {
            let mut line = self.lines.remove(rank);
            if let Some(last) = self.lines.iter().map(|line| line.seen).max() {
                line.seen = line.seen.max(last + Duration::from_millis(1));
            }
            self.insert(line);
        }
        if let Some(line) = self.lines.iter_mut().find(|line| line.id() == id) {
            line.is_protected = seen.secrecy == Secrecy::Encrypted;
            line.devices = (!line.is_protected).then(|| seen.saving.document().devices().len());
            line.modified = seen.modified;
            if matches!(line.whereabouts, Whereabouts::Missing(_) | Whereabouts::Silent) {
                line.whereabouts = Whereabouts::Here;
            }
        }
    }

    /// Ce qu'un clic a appris de ce fichier. Faux si cela ne dit rien de sa place.
    pub(super) fn mark(&mut self, id: RecentId, error: &StorageError) -> bool {
        let Some(found) = Whereabouts::after(error) else {
            return false;
        };
        let Some(line) = self.lines.iter_mut().find(|line| line.id() == id) else {
            return false;
        };
        let mark = self.marks.get(&id).copied();
        let is_shared = line.whereabouts == Whereabouts::Shared || mark.is_some_and(|mark| mark.is_shared);
        line.whereabouts = found;
        let mark = Mark {
            whereabouts: found,
            is_shared,
        };
        self.marks.insert(id, mark);
        true
    }

    pub(super) fn drop_drawing(&mut self, id: RecentId) {
        self.drawings.retain(|(one, _)| *one != id);
        self.sought.remove(&id);
    }

    /// Vrai si ce poste a sans doute un dessin de lui.
    pub(super) fn has_drawing(&self, id: RecentId) -> bool {
        let mut all = self.lines.iter().chain(&self.hidden);
        all.any(|line| line.id() == id && !line.is_protected)
    }

    /// Son fichier n'est plus là, le reste s'efface : aucune liste ne rend sa ligne avant [`Recents::cleared`].
    pub(super) fn erasing(&mut self, id: RecentId) {
        self.erased(id);
        self.erasing.insert(id);
    }

    /// Tout est effacé, ou ce qui résiste se dit.
    pub(super) fn cleared(&mut self, id: RecentId) {
        self.erasing.remove(&id);
    }

    /// Il est effacé : plus rien ici n'en parle.
    pub(super) fn erased(&mut self, id: RecentId) {
        self.erased = Some(id);
        self.drop_drawing(id);
        self.lines.retain(|line| line.id() != id);
        self.hidden.retain(|line| line.id() != id);
        self.marks.remove(&id);
        self.binned.remove(&id);
    }

    /// Remet une ligne à sa place dans l'ordre.
    fn insert(&mut self, line: Recent) {
        self.lines.push(line);
        self.lines
            .sort_by_key(|line| (!line.is_pinned, std::cmp::Reverse(line.seen)));
    }
}

impl Tabs {
    /// Les récents.
    pub fn recents(&self) -> &Recents {
        &self.recents
    }

    /// Relit la liste, qu'une autre fenêtre a pu changer : au lancement, et chaque fois que l'accueil se montre. Ne va sur aucun partage.
    pub fn seek_recents(&mut self) {
        self.recents.marks.clear();
        self.out.push(Demand::Shelf(ShelfJob::Recents));
        if !self.recents.is_known {
            // Une fois par lancement, après la liste : l'accueil l'attend.
            self.trim_versions();
        }
    }

    /// Demande un aperçu, une demi-seconde après l'arrivée sur sa ligne. Il est lu sur ce poste : ni le fichier ni le réseau ne le sont.
    /// Peut se redemander à chaque image.
    pub fn seek_preview(&mut self, id: RecentId) {
        if matches!(self.recents.preview(id), Preview::Waiting) && self.recents.sought.insert(id) {
            self.out.push(Demand::Shelf(ShelfJob::Preview(id)));
        }
    }

    /// Un clic sur une ligne. C'est le premier accès au fichier d'un partage. S'il n'est plus là, ou si sa place ne répond pas, la ligne
    /// le dit : [`Recent::whereabouts`]. Tout autre refus est un [`super::Event::NotOpened`].
    pub fn open_recent(&mut self, id: RecentId) {
        if self.is_opening_recent(id) {
            return;
        }
        let path = self.recents.get(id).map(|line| line.path.clone());
        self.open_from(path, Some(From::Line(id)));
    }

    /// « Chercher le fichier… » : ouvre celui-là, et la ligne le suit s'il s'ouvre. Elle garde son épingle.
    pub fn find_recent(&mut self, id: RecentId, path: PathBuf) {
        self.open_from([path], Some(From::Sought(id)));
    }

    /// `print` : l'empreinte de ce fichier. Les versions ne suivent que s'il a le contenu que l'on connaissait. La ligne part quand elles
    /// ont suivi. `was_open` : ce travail l'avait déjà.
    pub(super) fn follow_recent(
        &mut self,
        id: RecentId,
        work: Work,
        place: &Path,
        print: Option<String>,
        was_open: bool,
    ) {
        let mut all = self.recents.lines.iter().chain(&self.recents.hidden);
        let line = all.find(|line| line.id() == id);
        if let Some(line) = line.filter(|_| RecentId::of(place) != id) {
            self.lead(ShelfJob::Move {
                work,
                old: line.path.clone(),
                new: place.to_owned(),
                // Sans empreinte, rien ne prouve que c'est le même.
                proof: Proof::Content(print.unwrap_or_default()),
                was_open,
            });
        }
    }

    /// « Épingler », ou non.
    pub fn pin_recent(&mut self, id: RecentId, is_pinned: bool) {
        if let Some(rank) = self.recents.lines.iter().position(|line| line.id() == id) {
            let line = self.recents.lines.remove(rank);
            self.recents.insert(Recent { is_pinned, ..line });
        }
        self.out.push(Demand::Shelf(ShelfJob::Pin(id, is_pinned)));
    }

    /// « Retirer de la liste ». La ligne s'en va tout de suite, mais rien n'est encore effacé : [`Tabs::unhide_recent`] la rend. Quand
    /// son message part, appeler [`Tabs::forget_recent`] ; la fermeture de kyfTopo le fait aussi.
    pub fn hide_recent(&mut self, id: RecentId) {
        if let Some(rank) = self.recents.lines.iter().position(|line| line.id() == id) {
            let line = self.recents.lines.remove(rank);
            self.recents.hidden.push(line);
        }
    }

    /// « Annuler », sur le retrait d'une ligne.
    pub fn unhide_recent(&mut self, id: RecentId) {
        if let Some(rank) = self.recents.hidden.iter().position(|line| line.id() == id) {
            let line = self.recents.hidden.remove(rank);
            self.recents.insert(line);
        }
    }

    /// Son fichier est à la Corbeille : la ligne se cache, avec son épingle et son aperçu, jusqu'à [`Tabs::unbin_recent`] ou la fermeture
    /// de kyfTopo.
    pub(super) fn bin_recent(&mut self, id: RecentId) {
        self.recents.binned.insert(id);
        self.hide_recent(id);
    }

    /// Son fichier est revenu.
    pub(super) fn unbin_recent(&mut self, id: RecentId) {
        self.recents.binned.remove(&id);
        self.unhide_recent(id);
    }

    /// Retire la ligne pour de bon, avec son aperçu. Le fichier reste, et ses versions aussi. Sans effet si elle est revenue.
    pub fn forget_recent(&mut self, id: RecentId) {
        if let Some(rank) = self.recents.hidden.iter().position(|line| line.id() == id) {
            self.recents.hidden.remove(rank);
            self.recents.drop_drawing(id);
            self.out.push(Demand::Shelf(ShelfJob::Forget(id)));
        }
    }

    /// Oublie toutes les lignes retirées : kyfTopo se ferme.
    pub(super) fn forget_hidden(&mut self) {
        let gone: Vec<RecentId> = self.recents.hidden.iter().map(Recent::id).collect();
        for id in gone {
            self.forget_recent(id);
            self.recents.binned.remove(&id);
        }
        // Celles que la liste n'avait pas encore données.
        for id in std::mem::take(&mut self.recents.binned) {
            self.out.push(Demand::Shelf(ShelfJob::Forget(id)));
        }
    }

    /// Vrai si cette ligne s'ouvre : un second clic n'y change rien.
    pub fn is_opening_recent(&self, id: RecentId) -> bool {
        let from = Some(From::Line(id));
        self.opening.iter().any(|one| one.from == from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Effacé ici, remis par un autre kyfTopo : s'il part de nouveau, on ne l'a pas demandé.
    #[test]
    fn un_efface_qui_revient_n_est_plus_ecarte() {
        let path = PathBuf::from(r"C:\Schémas\Plan.kyftopo");
        let line = Recent {
            id: RecentId::of(&path),
            path,
            devices: None,
            modified: None,
            seen: Duration::ZERO,
            is_pinned: false,
            is_protected: false,
            whereabouts: Whereabouts::Here,
        };
        let (id, mut recents) = (line.id(), Recents::default());
        recents.erasing(id);
        // Une liste lue avant : elle ne la rend pas.
        recents.arrived(vec![line.clone()]);
        assert!(recents.is_dismissed(id) && recents.get(id).is_none());
        recents.cleared(id);
        recents.arrived(Vec::new());
        assert!(recents.is_dismissed(id));
        recents.arrived(vec![line]);
        assert!(!recents.is_dismissed(id) && recents.get(id).is_some());
    }
}
