//! Ce que ce poste garde des schémas, en plus de leurs fichiers : la liste des récents, leur dernier dessin, leurs versions.

use super::jobs::Hidden;
use super::{Failure, Saving, Work, shown_name, shown_path};
use crate::session::Session;
use kyf_storage::{Disk, Fingerprint, Reason, Secrecy, Versions};
use std::fmt;
use std::path::{Component, Path, PathBuf, Prefix};
use std::time::Duration;

/// Les schémas gardés dans la liste, au plus, sans compter ceux qui sont épinglés.
pub const MAX_RECENTS: usize = 30;

/// Désigne une ligne des récents : le même fichier a toujours le même, d'un lancement à l'autre.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RecentId(Fingerprint);

impl RecentId {
    /// Celui de ce fichier. Windows ne distingue pas les majuscules.
    pub fn of(path: &Path) -> Self {
        let path = shown_path(path).to_string_lossy().to_lowercase();
        Self(Fingerprint::of(path.as_bytes()))
    }
}

/// Un schéma ouvert ou enregistré il y a peu, comme on l'a vu la dernière fois.
#[derive(Clone, PartialEq, Eq)]
pub struct Recent {
    /// Son vrai chemin. À montrer par [`Recent::folder`], à copier par [`shown_path`].
    pub path: PathBuf,
    /// Ses équipements. `None` si on ne le sait pas, ou s'il est protégé : le nombre ne s'écrit alors nulle part.
    pub devices: Option<usize>,
    /// La date de son fichier, depuis le 1er janvier 1970.
    pub modified: Option<Duration>,
    /// Il reste en tête, et ne quitte pas la liste seul.
    pub is_pinned: bool,
    /// Windows le réserve à certaines personnes : pas d'aperçu.
    pub is_protected: bool,
    /// Il n'est plus à sa place. Ne se sait, pour un partage, qu'après un clic.
    pub is_missing: bool,
}

/// Sans chemin entier : il porte le nom de l'utilisateur.
impl fmt::Debug for Recent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Recent")
            .field("path", &Hidden(&self.path))
            .field("devices", &self.devices)
            .field("modified", &self.modified)
            .field("is_pinned", &self.is_pinned)
            .field("is_protected", &self.is_protected)
            .field("is_missing", &self.is_missing)
            .finish()
    }
}

impl Recent {
    /// Ce qui le désigne.
    pub fn id(&self) -> RecentId {
        RecentId::of(&self.path)
    }

    /// Son nom, sans l'extension.
    pub fn name(&self) -> String {
        shown_name(&self.path)
    }

    /// Son dossier, tel que l'utilisateur le connaît.
    pub fn folder(&self) -> String {
        let path = shown_path(&self.path);
        path.parent()
            .map_or_else(String::new, |folder| folder.to_string_lossy().into_owned())
    }

    /// Vrai s'il est sur un partage : « Dossier partagé, lu seulement au clic ». Un lecteur réseau a lui aussi un vrai chemin de partage.
    pub fn is_far(&self) -> bool {
        is_far(&self.path)
    }
}

/// Vrai si ce chemin est celui d'un partage.
pub(crate) fn is_far(path: &Path) -> bool {
    let first = path.components().next();
    matches!(first, Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::UNC(..) | Prefix::VerbatimUNC(..)))
}

/// Le dernier dessin connu d'un schéma, gardé sur ce poste.
pub struct Drawing {
    /// De quoi le peindre, dans le thème de la fenêtre. Ne se modifie ni ne s'enregistre.
    pub session: Session,
    /// La date du fichier qu'il montre, depuis le 1er janvier 1970.
    pub taken: Duration,
}

/// Désigne une version, dans la liste de son schéma.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct VersionId(Fingerprint);

impl VersionId {
    /// Celle qui a ce contenu.
    pub fn of(bytes: &[u8]) -> Self {
        Self(Fingerprint::of(bytes))
    }
}

/// Une version d'un schéma.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Past {
    /// Ce qui la désigne.
    pub id: VersionId,
    /// Sa date, depuis le 1er janvier 1970.
    pub taken: Duration,
    /// Pourquoi elle est gardée. `None` : une raison que cette version de kyfTopo ne connaît pas.
    pub reason: Option<Reason>,
    /// Ses équipements. Arrive après la liste : il faut l'ouvrir pour les compter. `None` aussi si elle ne s'ouvre pas.
    pub devices: Option<usize>,
}

/// Ce qui vient d'être ouvert ou enregistré.
pub struct Seen {
    /// Son vrai chemin.
    pub path: PathBuf,
    /// La date de son fichier.
    pub modified: Option<Duration>,
    /// S'il est protégé par le système : il n'a alors ni aperçu, ni nombre d'équipements.
    pub secrecy: Secrecy,
    /// Ce qu'il contient, pour son aperçu.
    pub saving: Saving,
}

/// Une demande au fil des récents et des versions. Il ne touche que les données de ce poste, et ne va jamais sur un partage.
pub enum ShelfJob {
    /// Lire la liste, et regarder si les fichiers des disques fixes de ce poste sont encore là.
    Recents,
    /// Le mettre en tête, et garder son dessin.
    Seen(Box<Seen>),
    /// L'épingler, ou non.
    Pin(RecentId, bool),
    /// Le retirer de la liste, avec son aperçu. Son fichier et ses versions restent.
    Forget(RecentId),
    /// Donner son dernier dessin.
    Preview(RecentId),
    /// Donner la liste des versions du fichier de ce travail, puis leurs équipements.
    Versions(Work, PathBuf),
    /// Ouvrir l'une d'elles, pour la regarder.
    Look(Work, PathBuf, VersionId),
    /// Garder cet état dans les versions.
    Keep(Work, PathBuf, Reason, Saving, Secrecy),
    /// « Supprimer pour de bon » : effacer la ligne, l'aperçu, les versions et les brouillons de ce fichier, qui n'est plus là.
    Erase(Work, PathBuf),
}

impl ShelfJob {
    /// Ce que répond un poste où rien n'est gardé, et où rien ne s'efface.
    pub fn nowhere(self) -> Option<ShelfReply> {
        Some(match self {
            Self::Recents => ShelfReply::Recents(Vec::new()),
            Self::Seen(_) | Self::Pin(..) | Self::Forget(_) => return None,
            Self::Preview(id) => ShelfReply::Preview(id, None),
            Self::Versions(work, _) => ShelfReply::Versions(work, Vec::new()),
            Self::Look(work, _, id) => ShelfReply::Looked(work, id, Err(Failure::Crash)),
            Self::Keep(work, ..) => ShelfReply::Kept(work, Err(Failure::Crash)),
            Self::Erase(work, _) => ShelfReply::Erased(work, 0),
        })
    }
}

/// Ce que répond ce fil.
pub enum ShelfReply {
    /// La liste, les épinglés d'abord, puis le plus récent.
    Recents(Vec<Recent>),
    /// Le dernier dessin. `None` : il n'y en a pas sur ce poste.
    Preview(RecentId, Option<Box<Drawing>>),
    /// Les versions, la plus récente d'abord. Peut venir deux fois : la seconde a les nombres d'équipements.
    Versions(Work, Vec<Past>),
    /// La version demandée, avec sa protection.
    Looked(Work, VersionId, Result<Box<(Session, Secrecy)>, Failure>),
    /// L'état est gardé, ou ne l'est pas : il ne faut alors pas le remplacer.
    Kept(Work, Result<(), Failure>),
    /// Combien de nos fichiers n'ont pas pu être effacés.
    Erased(Work, usize),
}

/// Le guichet des récents et des versions.
pub struct ShelfDesk<D: Disk> {
    disk: D,
    /// La liste et les aperçus.
    recents: PathBuf,
    versions: Versions,
}

impl<D: Disk> ShelfDesk<D> {
    /// `recents` : le dossier de la liste et des aperçus. `versions` : celui des versions.
    pub fn new(disk: D, recents: PathBuf, versions: PathBuf) -> Self {
        Self {
            disk,
            recents,
            versions: Versions::new(versions),
        }
    }

    /// Fait une demande. `None` pour celles qui n'ont pas de réponse.
    pub fn run(&mut self, job: ShelfJob) -> Option<ShelfReply> {
        // En attendant le corps : rien n'est écrit, et rien n'est effacé.
        let _ = (&self.disk, &self.recents, &self.versions);
        job.nowhere()
    }
}
