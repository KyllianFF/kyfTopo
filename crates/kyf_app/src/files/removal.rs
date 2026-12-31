//! Ce qui retire un fichier : la Corbeille de Windows, son retour, et l'effacement.
//!
//! Un fichier n'est désigné ici que par ce qu'on en a lu juste avant ([`Doomed`]) : ni un dossier, ni un lien, ni un motif, ni un chemin
//! sans racine ne peuvent l'être.

use super::jobs::Hidden;
use super::shelf::is_far;
use super::{Failure, Work, shown_name};
use kyf_storage::{Binned, Identity, Look};
use std::fmt;
use std::path::{Path, PathBuf};

/// Un fichier que l'on propose de retirer. Seul le fil des fichiers en fait un, après l'avoir vu.
#[derive(Clone, PartialEq, Eq)]
pub struct Doomed {
    pub(crate) work: Work,
    pub(crate) path: PathBuf,
    pub(crate) identity: Identity,
    /// Sa taille et sa date : un autre programme a pu écrire dedans, sans le remplacer.
    pub(crate) look: Look,
    pub(crate) versions: usize,
    pub(crate) has_draft: bool,
    pub(crate) has_unsaved: bool,
    pub(crate) has_preview: bool,
    pub(crate) is_open: bool,
}

impl Doomed {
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

    /// Combien de versions ce poste en garde.
    pub fn versions(&self) -> usize {
        self.versions
    }

    /// Vrai si un brouillon existe.
    pub fn has_draft(&self) -> bool {
        self.has_draft
    }

    /// Vrai si un travail n'est pas dans le fichier : l'effacer le perdrait aussi.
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

/// Une demande au fil de l'emplacement de ce fichier.
pub enum Removal {
    /// Le mettre à la Corbeille, une version gardée avant. Sans Corbeille à cet endroit, rien ne bouge.
    Recycle(PathBuf),
    /// Le remettre à sa place.
    Restore(Recycled),
    /// Voir ce que « Supprimer pour de bon » effacerait. Rien ne bouge.
    Weigh(PathBuf),
    /// L'effacer, s'il est encore celui-là. Ses versions restent.
    Erase(Doomed),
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
    /// Il est effacé.
    Erased(PathBuf),
    /// Rien n'a bougé.
    Failed(Failure),
}
