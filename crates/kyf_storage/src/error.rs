//! Ce qui peut échouer, et pourquoi.

use crate::Fingerprint;
use std::{fmt, io};

/// La cause d'un échec. C'est elle qui décide de la suite, et du message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    /// Le disque, ou le quota, est plein.
    Full,
    /// Un autre programme tient le fichier. Il le rendra.
    Held,
    /// Windows refuse : un droit manque.
    Refused,
    /// Le fichier n'est plus là. Il n'est jamais recréé.
    Missing,
    /// Le dossier, le disque ou le partage ne répond plus.
    Unreachable,
    /// Le fichier a changé ailleurs. Il n'est pas remplacé. L'empreinte est celle de ce qu'il contient.
    Changed(Fingerprint),
    /// Un fichier porte déjà ce nom. Il n'est pas touché.
    Exists,
    /// Le fichier est en lecture seule.
    ReadOnly,
    /// Les droits du fichier, ou son chiffrement, ne se recopient pas ici : le remplacer l'ouvrirait à d'autres, ou le leur fermerait.
    /// Reste à enregistrer une copie.
    RightsLost,
    /// Le contenu dépasse [`crate::MAX_FILE`].
    TooLarge,
    /// Autre chose. Le code du système le dit.
    Other,
    /// Windows écrirait sous un autre nom, ou ailleurs : point ou espace final, deux-points, CON…
    Name,
    /// Le système ne chiffre pas ce fichier, alors qu'il chiffrait ce travail : l'écrire ici l'ouvrirait à d'autres.
    Exposed,
}

impl Cause {
    /// Code stable, à traduire par l'interface.
    pub fn code(self) -> &'static str {
        match self {
            Self::Full => "STO-001",
            Self::Held => "STO-002",
            Self::Refused => "STO-003",
            Self::Missing => "STO-004",
            Self::Unreachable => "STO-005",
            Self::Changed(_) => "STO-006",
            Self::Exists => "STO-007",
            Self::ReadOnly => "STO-008",
            Self::RightsLost => "STO-009",
            Self::TooLarge => "STO-010",
            Self::Other => "STO-011",
            Self::Name => "STO-012",
            Self::Exposed => "STO-013",
        }
    }
}

/// Où cela s'est passé.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Trouver le vrai fichier, et lire ses droits.
    Locate,
    /// Garder l'état d'avant dans les versions.
    Keep,
    /// Créer le temporaire. Un refus ici vise le dossier, pas le fichier.
    Create,
    /// Lui donner les droits du fichier.
    Dress,
    /// Écrire.
    Write,
    /// Vider sur le disque.
    Flush,
    /// Relire le fichier, juste avant de le remplacer.
    Compare,
    /// Le remplacer.
    Replace,
    /// Le relire après. Le fichier a sans doute le nouveau contenu, mais ce n'est pas certain.
    Verify,
    /// Lire un fichier.
    Read,
    /// Lire un dossier.
    List,
    /// Prendre le verrou d'une fenêtre.
    Lock,
    /// Retirer un fichier à nous.
    Remove,
}

/// L'échec d'une seule opération du disque.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fault {
    /// Sa cause.
    pub cause: Cause,
    /// Le code du système, s'il y en a un.
    pub system: Option<u32>,
}

impl Fault {
    /// Une cause constatée ici, sans code du système.
    pub fn new(cause: Cause) -> Self {
        Self { cause, system: None }
    }

    /// Ce que dit un code de Windows. Le code 5 reste un refus : Windows le rend aussi pour un fichier tenu, et seul un autre
    /// essai d'ouverture peut les distinguer.
    pub fn windows(code: u32) -> Self {
        let cause = match code {
            2 => Cause::Missing,
            // Disque plein à l'écriture, au vidage, ou par quota.
            39 | 112 | 1295 => Cause::Full,
            // Partage, verrou, suppression en cours, fichier projeté en mémoire, fichier d'un nuage occupé.
            32 | 33 | 303 | 391 | 1224 => Cause::Held,
            // Accès, support protégé en écriture, réseau, droit manquant, règle de l'entreprise, nuage.
            5 | 19 | 65 | 395 | 1260 | 1314 => Cause::Refused,
            80 | 183 => Cause::Exists,
            // Dossier ou lecteur disparu, support retiré, réseau coupé, nuage arrêté.
            3 | 15 | 21 | 51 | 53 | 54 | 55 | 59 | 64 | 67 | 121 | 362 | 388 | 404 | 426 | 433 | 1112
            | 1167 | 1203 | 1222 | 1225 | 1231 | 1232 | 1236 | 1617 | 4319 => Cause::Unreachable,
            _ => Cause::Other,
        };
        Self {
            cause,
            system: Some(code),
        }
    }

    /// Vrai si le même geste peut réussir dans un instant : un antivirus ou une synchronisation tient souvent un fichier un moment.
    pub(crate) fn may_pass(self) -> bool {
        matches!(self.cause, Cause::Held | Cause::Refused)
    }

    /// Vrai si le système ne connaît pas ce qu'on lui demande : fonction, demande, paramètre ou niveau inconnus.
    pub fn is_unknown(self) -> bool {
        matches!(self.system, Some(1 | 50 | 87 | 124))
    }

    /// La même panne, avec ce que l'on faisait.
    pub fn at(self, step: Step) -> StorageError {
        StorageError {
            cause: self.cause,
            step,
            system: self.system,
        }
    }
}

impl From<io::Error> for Fault {
    fn from(error: io::Error) -> Self {
        use io::ErrorKind as Kind;
        let system = error.raw_os_error().and_then(|code| u32::try_from(code).ok());
        if cfg!(windows)
            && let Some(code) = system
        {
            return Self::windows(code);
        }
        let cause = match error.kind() {
            Kind::NotFound => Cause::Missing,
            Kind::StorageFull | Kind::QuotaExceeded | Kind::FileTooLarge => Cause::Full,
            Kind::PermissionDenied | Kind::ReadOnlyFilesystem => Cause::Refused,
            Kind::AlreadyExists => Cause::Exists,
            Kind::ResourceBusy | Kind::WouldBlock => Cause::Held,
            Kind::NotADirectory
            | Kind::NetworkUnreachable
            | Kind::HostUnreachable
            | Kind::NetworkDown
            | Kind::StaleNetworkFileHandle
            | Kind::TimedOut => Cause::Unreachable,
            _ => Cause::Other,
        };
        Self { cause, system }
    }
}

/// Une écriture ou une lecture qui n'a pas abouti. Aucun chemin n'y figure : elle peut aller dans un journal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StorageError {
    /// Pourquoi.
    pub cause: Cause,
    /// À quelle étape.
    pub step: Step,
    /// Le code du système, s'il y en a un.
    pub system: Option<u32>,
}

impl StorageError {
    /// Code stable de la cause.
    pub fn code(&self) -> &'static str {
        self.cause.code()
    }
}

impl fmt::Display for StorageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let cause = match self.cause {
            Cause::Full => "disque plein",
            Cause::Held => "fichier tenu par un autre programme",
            Cause::Refused => "accès refusé",
            Cause::Missing => "fichier introuvable",
            Cause::Unreachable => "dossier injoignable",
            Cause::Changed(_) => "fichier changé ailleurs",
            Cause::Exists => "nom déjà pris",
            Cause::ReadOnly => "fichier en lecture seule",
            Cause::RightsLost => "droits du fichier impossibles à recopier",
            Cause::TooLarge => "fichier trop grand",
            Cause::Other => "échec du disque",
            Cause::Name => "nom que Windows changerait",
            Cause::Exposed => "fichier moins protégé que ce travail",
        };
        let step = match self.step {
            Step::Locate => "recherche",
            Step::Keep => "version d'avant",
            Step::Create => "temporaire",
            Step::Dress => "droits",
            Step::Write => "écriture",
            Step::Flush => "vidage",
            Step::Compare => "comparaison",
            Step::Replace => "remplacement",
            Step::Verify => "relecture",
            Step::Read => "lecture",
            Step::List => "dossier",
            Step::Lock => "verrou",
            Step::Remove => "retrait",
        };
        write!(f, "{} : {cause} ({step}", self.code())?;
        match self.system {
            Some(code) => write!(f, ", code {code})"),
            None => f.write_str(")"),
        }
    }
}

impl std::error::Error for StorageError {}

#[cfg(test)]
mod tests {
    use super::*;

    /// Les codes que demande la note de sécurité (S19), et ceux que kyfRev a déjà rencontrés.
    #[test]
    fn chaque_code_de_windows_donne_sa_cause() {
        for (codes, cause) in [
            (&[39, 112, 1295][..], Cause::Full),
            (&[32, 33], Cause::Held),
            (&[5], Cause::Refused),
            (&[2], Cause::Missing),
            (&[3, 21, 53, 55, 59, 64, 67, 1167, 1231, 1232], Cause::Unreachable),
            (&[80, 183], Cause::Exists),
            (&[1, 9999], Cause::Other),
        ] {
            for code in codes {
                assert_eq!(
                    Fault::windows(*code),
                    Fault {
                        cause,
                        system: Some(*code)
                    }
                );
            }
        }
    }

    #[test]
    fn une_erreur_se_dit_avec_son_code_et_son_etape() {
        let error = Fault::windows(112).at(Step::Write);
        assert_eq!(error.to_string(), "STO-001 : disque plein (écriture, code 112)");
        let error = Fault::new(Cause::ReadOnly).at(Step::Locate);
        assert_eq!(
            error.to_string(),
            "STO-008 : fichier en lecture seule (recherche)"
        );
    }
}
