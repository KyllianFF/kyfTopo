//! Ce qui retire un fichier : la Corbeille de Windows, son retour, et l'effacement.
//!
//! Un fichier n'est désigné ici que par ce qu'on en a lu juste avant ([`Doomed`]) : ni un dossier, ni un lien, ni un motif, ni un chemin
//! sans racine ne peuvent l'être.

use super::jobs::Hidden;
use super::shelf::is_far;
use super::{Failure, Work, shown_name};
use crate::file_texts;
use crate::plan::Version;
use kyf_storage::{Binned, Identity, Look};
use std::fmt;
use std::path::{Path, PathBuf};

/// Un fichier que l'on propose de retirer. Seul le fil des fichiers en fait un, après l'avoir vu.
#[derive(Clone, PartialEq, Eq)]
pub struct Doomed {
    pub(crate) work: Work,
    pub(crate) path: PathBuf,
    /// Lequel c'est, avec sa taille et sa date : un autre programme a pu écrire dedans, sans le remplacer. `None` : il n'est sûrement plus à
    /// sa place, et il ne reste à effacer que ce que ce poste en garde.
    pub(crate) found: Option<(Identity, Look)>,
    pub(crate) versions: usize,
    pub(crate) has_other_name: bool,
    pub(crate) has_draft: bool,
    pub(crate) has_leftover: bool,
    pub(crate) has_unsaved: bool,
    pub(crate) has_preview: bool,
    pub(crate) is_open: bool,
    /// Combien de copies de reprise ne se lisent pas : on ne sait pas de quel schéma elles sont.
    pub(crate) unreadable: usize,
    /// Ses onglets, avec l'état de leur schéma.
    pub(crate) states: Vec<(Work, Version)>,
}

impl Doomed {
    /// Ce que le fil des fichiers en sait. Le reste, les onglets l'ajoutent.
    pub(super) fn new(work: Work, path: PathBuf, found: Option<(Identity, Look)>, versions: usize) -> Self {
        Self {
            work,
            path,
            found,
            versions,
            has_other_name: false,
            has_draft: false,
            has_leftover: false,
            has_unsaved: false,
            has_preview: false,
            is_open: false,
            unreadable: 0,
            states: Vec::new(),
        }
    }

    /// Vrai si la question posée pour l'un dit la même chose que pour l'autre. `is_whole` : celle de « Supprimer pour de bon ».
    pub(crate) fn asks_like(&self, other: &Self, is_whole: bool) -> bool {
        let asked = if is_whole {
            file_texts::erase
        } else {
            file_texts::no_bin
        };
        asked(self) == asked(other)
    }

    /// Le travail de son onglet, ou un travail neuf s'il n'est pas ouvert.
    pub fn work(&self) -> Work {
        self.work
    }

    /// Son vrai chemin.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Son nom, sans l'extension.
    pub fn name(&self) -> String {
        shown_name(&self.path)
    }

    /// Vrai si le fichier n'est plus à sa place.
    pub fn is_gone(&self) -> bool {
        self.found.is_none()
    }

    /// Combien de versions ce poste en garde.
    pub fn versions(&self) -> usize {
        self.versions
    }

    /// Vrai si un brouillon existe.
    pub fn has_draft(&self) -> bool {
        self.has_draft
    }

    /// Vrai si le fichier porte aussi un autre nom, qui gardera son contenu.
    pub fn has_other_name(&self) -> bool {
        self.has_other_name
    }

    /// Vrai si un autre lancement a laissé une copie de reprise dont le travail n'est pas dans le fichier.
    pub fn has_leftover(&self) -> bool {
        self.has_leftover
    }

    /// Combien de copies de reprise ne se lisent pas. Elles restent.
    pub fn unreadable(&self) -> usize {
        self.unreadable
    }

    /// Vrai si le travail d'un de ses onglets n'est pas dans le fichier : l'effacer le perdrait aussi.
    pub fn has_unsaved(&self) -> bool {
        self.has_unsaved
    }

    /// Vrai s'il est ouvert dans un onglet, qui se fermera.
    pub fn is_open(&self) -> bool {
        self.is_open
    }

    /// Vrai si un aperçu existe.
    pub fn has_preview(&self) -> bool {
        self.has_preview
    }

    /// Vrai s'il est sur un partage.
    pub fn is_far(&self) -> bool {
        is_far(&self.path)
    }
}

/// Sans chemin entier : il porte le nom de l'utilisateur.
impl fmt::Debug for Doomed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Doomed")
            .field("work", &self.work)
            .field("path", &Hidden(&self.path))
            .field("versions", &self.versions)
            .field("has_draft", &self.has_draft)
            .field("has_leftover", &self.has_leftover)
            .field("has_unsaved", &self.has_unsaved)
            .field("has_preview", &self.has_preview)
            .finish_non_exhaustive()
    }
}

/// Un fichier à la Corbeille, pour « Annuler ».
#[derive(Clone, PartialEq, Eq)]
pub struct Recycled {
    /// D'où il vient.
    pub(crate) path: PathBuf,
    pub(crate) binned: Binned,
}

impl Recycled {
    /// D'où il vient.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Pour un essai de la fenêtre, qui a sa Corbeille à lui : celle de Windows n'en sait rien, et ne le rendrait pas.
    pub fn pretend(path: PathBuf) -> Self {
        let binned = Binned::new(
            PathBuf::new(),
            Identity {
                volume: 0,
                file: [0; 16],
            },
        );
        Self { path, binned }
    }
}

/// Une demande au fil de l'emplacement de ce fichier.
pub enum Removal {
    /// Le mettre à la Corbeille, une version gardée avant. Sans Corbeille à cet endroit, rien ne bouge.
    Recycle(PathBuf),
    /// Le remettre à sa place.
    Restore(Recycled),
    /// Voir ce que « Supprimer pour de bon » effacerait. Rien ne bouge.
    Weigh(PathBuf),
    /// L'effacer, s'il est encore celui-là, et si la question posée dirait encore la même chose. Ses versions restent. Vrai : ce poste va
    /// effacer aussi tout ce qu'il en garde, même si kyfTopo s'arrête entre les deux.
    Erase(Doomed, bool),
}

/// Ce qu'il est devenu.
pub enum Removed {
    /// Il est à la Corbeille.
    Recycled(Recycled),
    /// Pas de Corbeille à cet endroit. Il est toujours là.
    NoBin(Doomed),
    /// Il est revenu.
    Restored(PathBuf),
    /// Ce qui serait effacé.
    Weighed(Doomed),
    /// Il est effacé, ou il était déjà parti. Vrai : si une copie gardée ici résiste ensuite, le lancement suivant s'en chargera.
    Erased(PathBuf, bool),
    /// Rien n'a bougé.
    Failed(Failure),
}
