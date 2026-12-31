//! Ce que l'accueil montre. Provisoire : `kyf_app` donnera les vrais récents, leurs dessins et leurs versions.

use kyf_app::files::LeftoverId;
use kyf_app::session::Session;
use std::path::PathBuf;
use std::time::Duration;

/// Désigne une ligne, d'une image à l'autre.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    /// Un fichier.
    File(u64),
    /// Un schéma resté sans fichier.
    Draft(LeftoverId),
}

/// Ce que l'on sait de l'endroit d'un fichier, sans y toucher.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whereabouts {
    /// Sur ce poste.
    Here,
    /// Dans un dossier partagé : lu seulement au clic.
    Shared,
    /// Dans un dossier en ligne, sans copie sur ce poste.
    Online,
    /// Il n'est plus à sa place. Vrai si son dossier manque aussi.
    Missing(bool),
    /// Son partage n'a pas répondu au dernier clic.
    Silent,
}

/// Un fichier récent.
pub struct Recent {
    /// Ce qui le désigne.
    pub id: u64,
    /// Son nom, sans l'extension.
    pub name: String,
    /// Son dossier, comme il s'écrit sous le nom.
    pub folder: String,
    /// Le fichier.
    pub path: PathBuf,
    /// Ce que l'on sait de cet endroit.
    pub whereabouts: Whereabouts,
    /// Gardé en haut.
    pub is_pinned: bool,
    /// Combien d'équipements, si on le sait.
    pub devices: Option<usize>,
    /// Sa dernière modification, ou la dernière fois qu'on l'a vu.
    pub time: Duration,
    /// Son dernier dessin connu, et sa date.
    pub picture: Option<(Session, Duration)>,
}

/// Les fichiers récents, dans l'ordre où ils se montrent.
#[derive(Default)]
pub struct Shelf {
    all: Vec<Recent>,
}

impl Shelf {
    /// Ces fichiers-là : les épinglés d'abord, puis le plus récent.
    pub fn new(all: Vec<Recent>) -> Self {
        let mut shelf = Self { all };
        shelf.sort();
        shelf
    }

    fn sort(&mut self) {
        self.all
            .sort_by_key(|recent| (!recent.is_pinned, std::cmp::Reverse(recent.time)));
    }

    /// Tous.
    pub fn all(&self) -> &[Recent] {
        &self.all
    }

    /// L'un d'eux.
    pub fn get(&self, id: u64) -> Option<&Recent> {
        self.all.iter().find(|recent| recent.id == id)
    }

    /// Le garde en haut, ou plus.
    pub fn pin(&mut self, id: u64, is_pinned: bool) {
        if let Some(recent) = self.all.iter_mut().find(|recent| recent.id == id) {
            recent.is_pinned = is_pinned;
        }
        self.sort();
    }

    /// Le retire de la liste, et son dessin avec lui. Le fichier ne change pas.
    pub fn forget(&mut self, id: u64) {
        self.all.retain(|recent| recent.id != id);
    }
}
