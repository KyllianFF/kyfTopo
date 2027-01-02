//! Ce que rend chaque programme en s'arrêtant. Ces nombres sont publics (`docs/installation-silencieuse.md`) : aucun ne change de sens.

use kyf_install::Stop;
use std::process::ExitCode;

/// Le code de sortie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Outcome {
    /// Fait.
    Done = 0,
    /// La fenêtre ne s'ouvre pas.
    NoWindow = 1,
    /// Un mot de la ligne de commande n'est pas compris. Rien n'a changé.
    Words = 2,
    /// Arrêté par l'utilisateur. Tout est comme avant.
    Cancelled = 3,
    /// kyfTopo est ouvert. Rien n'a changé.
    Open = 4,
    /// Une version plus récente est déjà là. Rien n'a changé.
    Newer = 5,
    /// Il manque de la place. Rien n'a changé.
    NoRoom = 6,
    /// Ce dossier ne convient pas. Rien n'a changé.
    Refused = 7,
    /// kyfTopo est déjà installé pour tous les comptes. Rien n'a changé.
    ForEveryone = 8,
    /// Un autre installateur de kyfTopo travaille. Rien n'a changé.
    Busy = 9,
    /// L'installation d'avant ne se lit plus, ou son disque n'est pas là. Rien n'a changé.
    Lost = 10,
    /// Un échec ; tout est remis comme avant.
    Failed = 11,
    /// Un échec ; relancer répare.
    Halfway = 12,
    /// Cet installateur ne contient pas kyfTopo, ou son contenu est abîmé. Rien n'a changé.
    Empty = 13,
    /// Lancé en tant qu'administrateur. Rien n'a changé.
    Raised = 14,
    /// Windows refuse de limiter la recherche des bibliothèques. Rien n'a changé.
    Libraries = 15,
    /// kyfTopo n'est pas installé là. Rien n'a changé.
    NotInstalled = 16,
}

impl From<Outcome> for ExitCode {
    fn from(outcome: Outcome) -> Self {
        Self::from(outcome as u8)
    }
}

impl From<&Stop> for Outcome {
    fn from(stop: &Stop) -> Self {
        match stop {
            Stop::Refused(_) | Stop::Unfit(_) => Self::Refused,
            Stop::Newer(_) => Self::Newer,
            Stop::ForEveryone(_) | Stop::NotYet => Self::ForEveryone,
            Stop::Open | Stop::Drafts(_) => Self::Open,
            Stop::Busy => Self::Busy,
            Stop::NoRoom { .. } => Self::NoRoom,
            Stop::Damaged | Stop::Away => Self::Lost,
            Stop::NotInstalled => Self::NotInstalled,
            Stop::Cancelled => Self::Cancelled,
            Stop::Failed(failure) if failure.is_restored => Self::Failed,
            Stop::Failed(_) => Self::Halfway,
        }
    }
}
