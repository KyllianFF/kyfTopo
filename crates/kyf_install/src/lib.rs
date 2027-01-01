//! Installer, mettre à jour et retirer kyfTopo, sans fenêtre.
//!
//! - [`Engine::survey`] : ce qu'il y a déjà, et ce qu'il faudrait. Rien ne change.
//! - [`Engine::install`] : installe ou met à jour. Un échec ou « Annuler » remet tout comme avant.
//! - [`Engine::survey_removal`] et [`Engine::remove`] : retire, sans jamais chercher les schémas.
//!
//! Le moteur écrit par deux portes, que les essais remplacent : [`kyf_storage::Disk`] et [`Machine`]. Sous Windows, les vraies sont
//! `SystemDisk` et `SystemMachine`. Chaque étape se dit par [`Progress`]. Rien ne passe par un dossier temporaire du système.
//!
//! Tout peut attendre un disque lent : rien d'ici ne s'appelle depuis le fil de la fenêtre. Voir `docs/adr/0024-moteur-d-installation.md`.

mod data;
mod entries;
mod install;
mod inventory;
mod journal;
mod machine;
mod package;
mod place;
mod remove;
mod report;
mod version;
#[cfg(windows)]
mod windows;

pub use data::{Drafts, PersonalData};
/// Toutes les clés du registre où kyfTopo écrit, et celles qui les contiennent et peuvent manquer à un compte neuf.
pub use entries::KEYS as REGISTRY_KEYS;
pub use install::{Installed, Order, Situation, Survey};
pub use inventory::Choices;
pub use machine::{Data, Machine, Others, Places};
pub use package::{Item, Package};
pub use place::Refusal;
pub use remove::{Farewell, Fate, Removed};
pub use report::{Failure, Flow, Kept, Object, Progress, Step, Stop};
pub use version::{NotAVersion, Version};
#[cfg(windows)]
pub use windows::{RELAY, REMOVE, SystemMachine, keep_own_program, relay, stand_guard};

use kyf_storage::{Cause, Disk, Fault};
use std::time::Duration;

/// Le nom du programme, de son dossier et de ses raccourcis.
pub(crate) const NAME: &str = "kyfTopo";

/// Pour qui kyfTopo est installé.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    /// Pour ce compte. Aucun droit d'administrateur.
    #[default]
    Me,
    /// Pour tous les comptes du poste. Prévu : le moteur sait le reconnaître, pas encore le faire ([`Stop::NotYet`]).
    Everyone,
}

impl Scope {
    pub(crate) fn word(self) -> &'static str {
        match self {
            Self::Me => "moi",
            Self::Everyone => "tous",
        }
    }

    pub(crate) fn named(word: &str) -> Option<Self> {
        [Self::Me, Self::Everyone]
            .into_iter()
            .find(|scope| scope.word() == word)
    }
}

/// Le moteur : un disque et un système.
#[derive(Debug)]
pub struct Engine<'a, D, M> {
    pub(crate) disk: &'a D,
    pub(crate) machine: &'a M,
}

impl<'a, D: Disk, M: Machine> Engine<'a, D, M> {
    /// Sur ce disque et ce système.
    pub fn new(disk: &'a D, machine: &'a M) -> Self {
        Self { disk, machine }
    }

    pub(crate) fn places(&self) -> Result<Places, Stop> {
        self.machine.places().ok_or(Stop::Refused(Refusal::Lost))
    }

    /// Refait ce qu'un antivirus ou une synchronisation peut gêner un instant. Une seconde en tout.
    pub(crate) fn patiently<T>(&self, mut act: impl FnMut() -> Result<T, Fault>) -> Result<T, Fault> {
        let mut tries = 0;
        loop {
            match act() {
                Err(fault) if tries < 10 && matches!(fault.cause, Cause::Held | Cause::Refused) => {
                    tries += 1;
                    self.disk.wait(Duration::from_millis(20) * tries);
                }
                done => return done,
            }
        }
    }
}
