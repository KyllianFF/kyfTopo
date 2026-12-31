//! Ce que ce poste garde des schémas, en plus de leurs fichiers : la liste des récents, leur dernier dessin, leurs versions.

use super::jobs::Hidden;
use super::recents::Recents;
use super::{Failure, Saving, Work, shown_name, shown_path};
use crate::session::Session;
use kyf_storage::{Cause, Disk, Fingerprint, Reason, Secrecy, StorageError, Versions};
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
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

/// Pour un nom de fichier : 32 chiffres suffisent.
impl fmt::Display for RecentId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:.32}", self.0.to_string())
    }
}

/// Ce que l'on sait de la place d'un fichier récent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whereabouts {
    /// Rien à dire : il est sur ce poste, ou sur un lecteur amovible que l'on n'a pas regardé.
    Here,
    /// Dans un dossier partagé : lu seulement au clic.
    Shared,
    /// Dans un dossier en ligne, sans copie sur ce poste.
    Online,
    /// Il n'est plus à sa place. Vrai si son dossier manque aussi.
    Missing(bool),
    /// Sa place n'a pas répondu au dernier clic : on n'en sait rien.
    Silent,
}

impl Whereabouts {
    pub(super) fn of(found: kyf_storage::Whereabouts) -> Self {
        use kyf_storage::Whereabouts as Found;
        match found {
            Found::Here | Found::Unsure => Self::Here,
            Found::Online => Self::Online,
            Found::Missing(folder) => Self::Missing(folder),
            Found::Far => Self::Shared,
        }
    }

    /// Ce que dit un clic resté sans fichier. `None` : autre chose l'empêche de s'ouvrir.
    pub(crate) fn after(error: &StorageError) -> Option<Self> {
        match (error.cause, error.system) {
            (Cause::Missing, _) => Some(Self::Missing(false)),
            // Windows distingue le dossier absent du partage muet.
            (Cause::Unreachable, Some(3)) => Some(Self::Missing(true)),
            (Cause::Unreachable, _) => Some(Self::Silent),
            _ => None,
        }
    }
}

/// Un schéma ouvert ou enregistré il y a peu, comme on l'a vu la dernière fois.
#[derive(Clone, PartialEq, Eq)]
pub struct Recent {
    /// Ce qui le désigne. Le calculer coûte : il se garde.
    pub id: RecentId,
    /// Son vrai chemin. À montrer par [`Recent::folder`], à copier par [`shown_path`].
    pub path: PathBuf,
    /// Ses équipements. `None` si on ne le sait pas, ou s'il est protégé : le nombre ne s'écrit alors nulle part.
    pub devices: Option<usize>,
    /// La date de son fichier, depuis le 1er janvier 1970.
    pub modified: Option<Duration>,
    /// La dernière fois qu'on l'a ouvert ou enregistré ici : la liste est dans cet ordre.
    pub seen: Duration,
    /// Il reste en tête, et ne quitte pas la liste seul.
    pub is_pinned: bool,
    /// Windows le réserve à certaines personnes : pas d'aperçu.
    pub is_protected: bool,
    /// Où il est. Rien n'est lu sur un partage pour le dire : voir [`crate::tabs::Tabs::open_recent`].
    pub whereabouts: Whereabouts,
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
            .field("seen", &self.seen)
            .field("whereabouts", &self.whereabouts)
            .finish()
    }
}

impl Recent {
    /// Ce qui le désigne.
    pub fn id(&self) -> RecentId {
        self.id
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

    /// Vrai s'il n'est plus à sa place. Pour un partage, ne se sait qu'après un clic.
    pub fn is_missing(&self) -> bool {
        matches!(self.whereabouts, Whereabouts::Missing(_))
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
    /// « Chercher le fichier… » : la première ligne suit maintenant le fichier de la seconde, et lui laisse son épingle.
    Follow(RecentId, RecentId),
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
    /// Le fichier dont elle parle. `None` : la liste.
    pub(crate) fn file(&self) -> Option<RecentId> {
        match self {
            Self::Recents => None,
            Self::Seen(seen) => Some(RecentId::of(&seen.path)),
            Self::Pin(id, _) | Self::Forget(id) | Self::Follow(id, _) | Self::Preview(id) => Some(*id),
            Self::Versions(_, path)
            | Self::Look(_, path, _)
            | Self::Keep(_, path, ..)
            | Self::Erase(_, path) => Some(RecentId::of(path)),
        }
    }

    /// Ce que répond un poste où rien n'est gardé, et où rien ne s'efface.
    pub fn nowhere(&self) -> Option<ShelfReply> {
        Some(match self {
            Self::Recents | Self::Pin(..) | Self::Forget(_) | Self::Follow(..) => {
                ShelfReply::Recents(Vec::new())
            }
            Self::Seen(_) => return None,
            Self::Preview(id) => ShelfReply::Preview(*id, None),
            Self::Versions(work, _) => ShelfReply::Versions(*work, Vec::new()),
            Self::Look(work, _, id) => ShelfReply::Looked(*work, *id, Err(Failure::Crash)),
            Self::Keep(work, ..) => ShelfReply::Kept(*work, Err(Failure::Crash)),
            Self::Erase(work, _) => ShelfReply::Erased(*work, 0),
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
    recents: Recents,
    versions: Versions,
}

impl<D: Disk> ShelfDesk<D> {
    /// `recents` : le dossier de la liste et des aperçus. `versions` : celui des versions.
    pub fn new(disk: D, recents: PathBuf, versions: PathBuf) -> Self {
        Self {
            disk,
            recents: Recents::new(recents),
            versions: Versions::new(versions),
        }
    }

    /// Fait une demande. `None` pour celles qui n'ont pas de réponse.
    pub fn run(&mut self, job: ShelfJob) -> Option<ShelfReply> {
        // Après une faute du programme, mieux vaut la liste d'avant qu'une liste vide.
        let lost = job
            .nowhere()
            .filter(|reply| !matches!(reply, ShelfReply::Recents(_)));
        catch_unwind(AssertUnwindSafe(|| self.answer(job))).unwrap_or(lost)
    }

    fn answer(&mut self, job: ShelfJob) -> Option<ShelfReply> {
        let (disk, recents) = (&self.disk, &self.recents);
        // Un changement qui échoue se voit : la liste rendue est celle du disque, telle qu'elle est.
        let _ = match job {
            ShelfJob::Recents => Ok(()),
            ShelfJob::Seen(seen) => {
                let _ = recents.saw(disk, &seen);
                return None;
            }
            ShelfJob::Pin(id, is_pinned) => recents.pin(disk, id, is_pinned),
            ShelfJob::Forget(id) => recents.forget(disk, id),
            ShelfJob::Follow(id, now) => recents.follow(disk, id, now),
            ShelfJob::Preview(id) => {
                return Some(ShelfReply::Preview(id, recents.drawing(disk, id).map(Box::new)));
            }
            // En attendant le corps : rien n'est écrit, et rien n'est effacé.
            job => {
                let _ = &self.versions;
                return job.nowhere();
            }
        };
        Some(ShelfReply::Recents(recents.list(disk)))
    }
}
