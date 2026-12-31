//! Ce qui se demande au disque, et ce qu'il répond. Rien de cela ne porte d'octets : une demande ne coûte rien à la fenêtre.

use super::{Foreign, Note, Saving};
use crate::plan::Version;
use crate::session::Session;
use kyf_format::{Access, FormatError};
pub use kyf_storage::Work;
use kyf_storage::{Cause, Fingerprint, OpenFile, Outside, Saved, Secrecy, Step, StorageError};
use std::path::{Component, Path, PathBuf, Prefix};
use std::time::Duration;

/// Où est le fichier d'un schéma, et ce qu'il contenait la dernière fois.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// Son vrai chemin.
    pub path: PathBuf,
    /// L'empreinte de son contenu.
    pub fingerprint: Fingerprint,
    /// S'il est chiffré par le système : sa copie de reprise doit l'être aussi.
    pub secrecy: Secrecy,
    /// Sa date, depuis le 1er janvier 1970, si on la connaît.
    pub modified: Option<Duration>,
}

impl Place {
    pub(crate) fn of(file: &OpenFile) -> Self {
        Self {
            path: file.target().to_owned(),
            fingerprint: file.fingerprint(),
            secrecy: file.secrecy(),
            modified: file.modified(),
        }
    }

    /// Vrai s'il est sur un partage : on n'y va pas sans raison. Un lecteur réseau a lui aussi un vrai chemin de partage.
    pub fn is_far(&self) -> bool {
        let first = self.path.components().next();
        matches!(first, Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::UNC(..) | Prefix::VerbatimUNC(..)))
    }
}

/// Pourquoi un schéma ouvert ne se modifie pas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lock {
    /// Le fichier porte l'attribut « lecture seule ».
    Attribute,
    /// Windows interdit d'y écrire.
    Right,
    /// Il vient d'une version plus récente, ou contient trop de choses inconnues : le réécrire en perdrait.
    Newer,
}

impl Lock {
    pub(crate) fn of(access: &Access, obstacle: Option<Cause>) -> Option<Self> {
        match (access, obstacle) {
            (Access::Write, None) => None,
            (Access::Write, Some(Cause::ReadOnly)) => Some(Self::Attribute),
            (Access::Write, Some(_)) => Some(Self::Right),
            _ => Some(Self::Newer),
        }
    }
}

/// Pourquoi une demande a échoué.
#[derive(Clone, Debug, PartialEq)]
pub enum Failure {
    /// Le disque.
    Storage(StorageError),
    /// Le schéma ne s'est pas laissé écrire. Ce serait un défaut du programme.
    Format(FormatError),
    /// Un défaut du programme, arrêté avant de gêner les autres schémas.
    Crash,
}

impl Failure {
    /// Code stable, à montrer quand rien d'autre n'explique l'échec.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Storage(error) => error.code(),
            Self::Format(error) => error.code(),
            Self::Crash => "APP-002",
        }
    }

    /// La cause, si c'est le disque.
    pub fn cause(&self) -> Option<Cause> {
        match self {
            Self::Storage(error) => Some(error.cause),
            _ => None,
        }
    }

    /// Vrai si le fichier a peut-être reçu le nouveau contenu quand même.
    pub(crate) fn is_doubtful(&self) -> bool {
        match self {
            Self::Storage(error) => matches!(error.step, Step::Replace | Step::Verify),
            Self::Format(_) => false,
            Self::Crash => true,
        }
    }
}

impl From<StorageError> for Failure {
    fn from(error: StorageError) -> Self {
        Self::Storage(error)
    }
}

impl From<FormatError> for Failure {
    fn from(error: FormatError) -> Self {
        Self::Format(error)
    }
}

/// Ce qu'on fait si « Enregistrer sous » trouve déjà un fichier à ce nom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overwrite {
    /// Rien : la réponse est [`FileReply::Exists`], et kyfTopo pose la question.
    Ask,
    /// Le remplacer s'il a encore ce contenu, celui pour lequel l'utilisateur a dit oui. Sinon, la question revient.
    Only(Fingerprint),
    /// Le remplacer : la fenêtre de Windows vient de poser la question. Son contenu va d'abord dans les versions.
    Confirmed,
}

/// Une demande au fil des fichiers.
pub enum FileJob {
    /// Ouvrir un fichier.
    Open(PathBuf),
    /// Remplacer le fichier de ce travail.
    Save(Saving),
    /// Donner un autre fichier à ce travail. En cas d'échec, il garde le sien.
    SaveAs {
        /// Où.
        path: PathBuf,
        /// Quoi.
        saving: Saving,
        /// Si ce nom est pris.
        overwrite: Overwrite,
    },
    /// « Enregistrer la mienne à côté » : « X (2) », ou le premier nom libre ensuite.
    SaveBeside(Saving),
    /// « Garder la mienne » : remplacer ce contenu venu d'ailleurs, qui va dans les versions.
    KeepMine(Fingerprint, Saving),
    /// Lire ce que le fichier contient maintenant. `Some` : la version de cette fenêtre va d'abord dans les versions. Rien ne change
    /// pour ce travail avant [`FileJob::Adopt`].
    ReadTheirs(Option<Saving>),
    /// Repartir du contenu que [`FileJob::ReadTheirs`] vient de rendre.
    Adopt(Fingerprint),
    /// Rattacher ce travail à un fichier choisi, ou à celui d'où vient une copie de reprise. Le texte est l'empreinte qu'il doit avoir.
    Find(PathBuf, Option<String>),
    /// Regarder si le fichier a changé ailleurs.
    Check,
    /// Le schéma est revenu à ce que contient le fichier : le vérifier, pour retirer la copie de reprise.
    Confirm(Version),
    /// L'onglet se ferme, mais peut encore se rouvrir : son fichier peut s'ouvrir dans un autre.
    Hide,
    /// Il se rouvre : comme [`FileJob::Check`], sauf si un autre onglet a maintenant ce fichier.
    Show,
    /// Il ne se rouvrira plus. Sans réponse.
    Forget,
}

/// Ce que répond le fil des fichiers.
pub enum FileReply {
    /// Le fichier est ouvert.
    Opened(Box<Found>),
    /// Il l'était déjà, pour ce travail-là. Rien n'est fait.
    TakenBy(Work),
    /// Il ne s'ouvre pas.
    NotOpened(Box<NotOpened>),
    /// Écrit, vidé sur le disque et relu.
    Saved(Saved, Place),
    /// Un fichier porte déjà ce nom : rien n'est écrit.
    Exists(PathBuf, Fingerprint),
    /// Rien n'est enregistré.
    Failed(Failure),
    /// Le fichier a un autre contenu que le nôtre, à cette date : rien n'est enregistré.
    Changed(Fingerprint, Option<Duration>),
    /// Ce que contient le fichier maintenant.
    Theirs(Box<Found>),
    /// Le fichier choisi suit maintenant ce travail. `Some` : il a un autre contenu, à départager.
    Attached(Place, Option<Lock>, Option<Fingerprint>),
    /// Ce qu'est devenu le fichier.
    Outside(Outside),
    /// Le fichier a toujours le contenu connu.
    Confirmed(Saved),
}

/// Un schéma lu dans un fichier.
pub struct Found {
    /// Le schéma, prêt à se montrer.
    pub session: Session,
    /// D'où il vient.
    pub place: Place,
    /// S'il ne se modifie pas.
    pub lock: Option<Lock>,
}

/// Un fichier qui ne s'ouvre pas. Il n'a pas été changé.
pub struct NotOpened {
    /// Pourquoi.
    pub why: Unopened,
    /// La dernière version qu'on en garde sur ce poste, si elle s'ouvre.
    pub spare: Option<Spare>,
}

/// Pourquoi un fichier ne s'ouvre pas.
#[derive(Clone, Debug, PartialEq)]
pub enum Unopened {
    /// Le disque refuse.
    Storage(StorageError),
    /// Son contenu.
    Format(FormatError),
    /// C'est un schéma d'un autre programme.
    Foreign(Foreign),
    /// Le lire a fait échouer le programme, sans gêner les autres schémas.
    Crash,
}

/// Une version gardée sur ce poste.
pub struct Spare {
    /// Le schéma. Il s'ouvre à côté, sans fichier.
    pub session: Session,
    /// Sa date, depuis le 1er janvier 1970.
    pub taken: Duration,
}

/// Une demande au fil des reprises. Il ne touche que les données de ce poste.
pub enum RecoveryJob {
    /// Écrire la copie de reprise de ce travail, à la place de la précédente.
    Write(Saving, Note, Secrecy),
    /// La retirer, si cet enregistrement prouve qu'elle ne sert plus.
    Retire(Saved),
    /// Chercher ce qu'un autre lancement a laissé.
    Leftovers,
    /// « Reprendre » : ce reste devient la copie de ce travail.
    Take(LeftoverId, Saving),
    /// « Écarter », ou la corbeille : ce reste va dans les versions.
    SetAside(LeftoverId),
}

/// Désigne un reste, tant que kyfTopo est ouvert.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LeftoverId(pub(crate) u64);

/// Un travail laissé par un autre lancement.
pub struct Leftover {
    /// Pour le reprendre ou l'écarter.
    pub id: LeftoverId,
    /// D'où il vient.
    pub note: Note,
    /// Le schéma, prêt à se montrer.
    pub session: Session,
    /// S'il est chiffré par le système.
    pub secrecy: Secrecy,
}

/// Ce que répond le fil des reprises.
pub enum RecoveryReply {
    /// La copie est écrite, vidée et relue ; ou elle ne l'est pas, et la précédente est intacte.
    Written(Version, Result<(), Failure>),
    /// Le reste est devenu la copie de ce travail, ou non : il est alors toujours là.
    Taken(Result<(), Failure>),
    /// Vrai si la copie n'est plus là.
    Retired(bool),
    /// Les restes, le plus récent d'abord, et combien n'ont pas pu être lus. Ceux-là restent en place.
    Leftovers(Vec<Leftover>, usize),
    /// Un reste est écarté, ou n'a pas pu l'être : il est alors toujours là.
    SetAside(LeftoverId, Result<(), Failure>),
}

/// Une demande, pour un travail.
pub enum Demand {
    /// Au fil des fichiers.
    File(Work, FileJob),
    /// Au fil des reprises.
    Recovery(Work, RecoveryJob),
}

/// Une réponse, pour un travail.
pub enum Reply {
    /// Du fil des fichiers.
    File(Work, FileReply),
    /// Du fil des reprises.
    Recovery(Work, RecoveryReply),
}

/// Le nom à montrer pour un fichier : sans son extension, si c'est la nôtre.
pub fn shown_name(path: &Path) -> String {
    let is_ours = path
        .extension()
        .is_some_and(|end| end.eq_ignore_ascii_case(EXTENSION));
    let name = if is_ours {
        path.file_stem()
    } else {
        path.file_name()
    };
    name.unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}

/// Un chemin comme l'utilisateur le connaît, sans la marque des vrais chemins de Windows.
pub fn shown_path(path: &Path) -> PathBuf {
    let Some(text) = path.to_str() else {
        return path.to_owned();
    };
    if let Some(share) = text.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{share}").into();
    }
    text.strip_prefix(r"\\?\").unwrap_or(text).into()
}

/// L'extension d'un schéma.
pub const EXTENSION: &str = "kyftopo";

/// Le chemin où enregistrer, son extension ajoutée si elle manque, et vrai si elle manquait : Windows a alors posé sa question sur un
/// autre nom que celui-ci.
pub fn with_extension(path: &Path) -> (PathBuf, bool) {
    if path
        .extension()
        .is_some_and(|end| end.eq_ignore_ascii_case(EXTENSION))
    {
        return (path.to_owned(), false);
    }
    let mut name = path.as_os_str().to_owned();
    name.push(".");
    name.push(EXTENSION);
    (name.into(), true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_extension_s_ajoute_si_elle_manque() {
        for (typed, whole, added) in [
            ("/d/plan", "/d/plan.kyftopo", true),
            ("/d/plan.kyftopo", "/d/plan.kyftopo", false),
            ("/d/plan.KyfTopo", "/d/plan.KyfTopo", false),
            ("/d/plan v1.2", "/d/plan v1.2.kyftopo", true),
        ] {
            assert_eq!(with_extension(Path::new(typed)), (whole.into(), added));
        }
        assert_eq!(shown_name(Path::new("/d/Site.nord.kyftopo")), "Site.nord");
        assert_eq!(shown_name(Path::new("/d/Agence nord.json")), "Agence nord.json");
    }

    #[test]
    fn un_chemin_se_montre_sans_sa_marque() {
        for (path, shown) in [
            (r"\\?\C:\schemas\a.kyftopo", r"C:\schemas\a.kyftopo"),
            (
                r"\\?\UNC\serveur\partage\a.kyftopo",
                r"\\serveur\partage\a.kyftopo",
            ),
            ("/schemas/a.kyftopo", "/schemas/a.kyftopo"),
        ] {
            assert_eq!(shown_path(Path::new(path)), Path::new(shown));
        }
    }

    #[cfg(windows)]
    #[test]
    fn un_partage_se_reconnait_a_son_chemin() {
        let at = |path: &str| Place {
            path: path.into(),
            fingerprint: Fingerprint::of(b""),
            secrecy: Secrecy::Ordinary,
            modified: None,
        };
        assert!(at(r"\\?\UNC\serveur\partage\a.kyftopo").is_far());
        assert!(at(r"\\serveur\partage\a.kyftopo").is_far());
        assert!(!at(r"\\?\C:\schemas\a.kyftopo").is_far());
    }
}
