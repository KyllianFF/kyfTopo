//! L'accueil : les récents et leurs aperçus.

use super::Tabs;
use crate::files::{Demand, Drawing, Recent, RecentId, ShelfJob};
use std::collections::HashMap;
use std::path::PathBuf;

/// Un aperçu.
pub enum Preview<'a> {
    /// Pas encore demandé, ou pas encore là.
    Waiting,
    /// Le dernier dessin connu, et sa date.
    Known(&'a Drawing),
    /// Il n'y en a pas sur ce poste, ou le schéma est protégé.
    Absent,
}

/// La liste des récents, telle que ce poste la garde.
#[derive(Default)]
pub struct Recents {
    pub(super) lines: Vec<Recent>,
    pub(super) is_known: bool,
    /// Les derniers aperçus lus.
    pub(super) drawings: HashMap<RecentId, Option<Box<Drawing>>>,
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
        match self.drawings.get(&id) {
            Some(Some(drawing)) => Preview::Known(drawing),
            Some(None) => Preview::Absent,
            None if self.get(id).is_some_and(|line| line.is_protected) => Preview::Absent,
            None => Preview::Waiting,
        }
    }
}

impl Tabs {
    /// Les récents.
    pub fn recents(&self) -> &Recents {
        &self.recents
    }

    /// Relit la liste, qu'une autre fenêtre a pu changer : au lancement, et quand l'accueil se montre. Ne va sur aucun partage.
    pub fn seek_recents(&mut self) {
        self.out.push(Demand::Shelf(ShelfJob::Recents));
    }

    /// Demande un aperçu, une demi-seconde après l'arrivée sur sa ligne. Il est lu sur ce poste : ni le fichier ni le réseau ne le sont.
    pub fn seek_preview(&mut self, id: RecentId) {
        if matches!(self.recents.preview(id), Preview::Waiting) {
            self.out.push(Demand::Shelf(ShelfJob::Preview(id)));
        }
    }

    /// Un clic sur une ligne. C'est le premier accès au fichier d'un partage. S'il n'est plus là, la ligne le dit
    /// ([`Recent::is_missing`]) ; tout autre refus est un [`super::Event::NotOpened`].
    pub fn open_recent(&mut self, id: RecentId) {
        let path = self.recents.get(id).map(|line| line.path.clone());
        self.open(path);
    }

    /// « Chercher le fichier… » : cette ligne suit maintenant ce fichier-là, qui s'ouvre.
    pub fn find_recent(&mut self, id: RecentId, path: PathBuf) {
        self.forget_recent(id);
        self.open([path]);
    }

    /// « Épingler », ou non.
    pub fn pin_recent(&mut self, id: RecentId, is_pinned: bool) {
        self.out.push(Demand::Shelf(ShelfJob::Pin(id, is_pinned)));
    }

    /// « Retirer de la liste », avec son aperçu. Le fichier reste, et ses versions aussi.
    pub fn forget_recent(&mut self, id: RecentId) {
        self.recents.lines.retain(|line| line.id() != id);
        self.recents.drawings.remove(&id);
        self.out.push(Demand::Shelf(ShelfJob::Forget(id)));
    }
}
