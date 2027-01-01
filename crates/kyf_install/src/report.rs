//! Ce que la fenêtre montrera : les étapes, et pourquoi cela s'arrête.

use crate::{Item, Refusal, Version};
use kyf_storage::StorageError;
use std::fmt;

/// Une étape, comme sur la planche.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
    /// « Place vérifiée ».
    Room,
    /// « Copie des fichiers ».
    Files,
    /// « Raccourcis et fichiers .kyftopo ».
    Links,
    /// « Vérification ».
    Check,
    /// Retrait : « Raccourcis retirés ».
    Shortcuts,
    /// Retrait : « Liens avec les fichiers retirés ».
    Associations,
    /// Retrait : « Retrait de kyfTopo ».
    Erase,
}

/// Où l'on en est.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    /// L'étape en cours. Celles d'avant sont finies.
    pub step: Step,
    /// De 0 à 100, pour le tout. Ne recule jamais.
    pub percent: u8,
    /// Vrai si « Annuler » sert encore.
    pub can_cancel: bool,
}

/// Ce que répond la fenêtre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    /// Continuer.
    Go,
    /// « Annuler », la croix, ou la fin de la séance. Sans effet quand [`Progress::can_cancel`] est faux.
    Cancel,
}

/// Pourquoi rien n'est installé, ou retiré.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// Ce dossier ne convient pas. Rien n'a changé.
    Refused(Refusal),
    /// Une version plus récente est déjà là. Rien n'a changé.
    Newer(Version),
    /// kyfTopo est déjà installé pour tous, à cette version s'il la dit. Rien n'a changé : une seconde installation n'est jamais faite.
    ForEveryone(Option<Version>),
    /// kyfTopo est ouvert. Attendre ([`crate::Engine::is_open`]), puis redemander. Rien n'a changé.
    Open,
    /// Un autre installateur de kyfTopo travaille. Rien n'a changé.
    Busy,
    /// Il manque de la place. Rien n'a changé.
    NoRoom {
        /// Ce qu'il faut, en octets.
        needed: u64,
        /// Ce qui est libre.
        free: u64,
    },
    /// Le nombre de travaux non récupérés n'est plus celui que l'utilisateur a vu : redemander. Rien n'a changé.
    Drafts(usize),
    /// kyfTopo n'est pas installé ici.
    NotInstalled,
    /// Pour tous les comptes : pas encore.
    NotYet,
    /// L'utilisateur a annulé, et tout est comme avant.
    Cancelled,
    /// Un échec.
    Failed(Failure),
}

/// Un échec, avec de quoi le comprendre. Aucun chemin : il peut se copier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Failure {
    /// Pendant quelle étape.
    pub step: Step,
    /// Sur quoi.
    pub object: Object,
    /// Pourquoi.
    pub error: StorageError,
    /// Vrai si tout est comme avant. Sinon, relancer l'installateur répare ; relancer le retrait le finit.
    pub is_restored: bool,
}

/// « STO-003 : accès refusé (remplacement, code 5). kyftopo.exe »
impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}. {}", self.error, self.object)
    }
}

impl std::error::Error for Failure {}

/// Ce que touchait une opération.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Object {
    /// Un des fichiers de kyfTopo.
    File(Item),
    /// L'inventaire.
    Inventory,
    /// Le dossier d'installation.
    Folder,
    /// Le registre de Windows.
    Registry,
}

impl fmt::Display for Object {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::File(item) => item.name(),
            Self::Inventory => crate::inventory::INVENTORY,
            Self::Folder => "dossier d'installation",
            Self::Registry => "registre de Windows",
        })
    }
}

/// Ce qui a été laissé comme il était, et qu'il faut peut-être dire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept {
    /// Le raccourci du menu Démarrer : un autre programme a ce nom, ou Windows n'en veut pas.
    StartMenu,
    /// Celui du Bureau, de même.
    Desktop,
    /// Un autre programme ouvre déjà les `.kyftopo`.
    OwnFiles,
    /// Au retrait, un fichier de ce nom n'est pas celui que nous avions posé.
    File(Item),
    /// Au retrait, le dossier contient autre chose.
    Folder,
    /// Au retrait, une partie des réglages, versions ou copies de reprise.
    PersonalData,
}
