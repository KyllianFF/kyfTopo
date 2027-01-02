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
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stop {
    /// Ce dossier ne convient pas. Rien n'a changé.
    Refused(Refusal),
    /// Une version plus récente est déjà là. Rien n'a changé.
    Newer(Version),
    /// kyfTopo est déjà installé pour tous, à cette version s'il la dit. Rien n'a changé : une seconde installation n'est jamais faite.
    ForEveryone(Option<Version>),
    /// kyfTopo est ouvert. Attendre ([`crate::Engine::is_open`]), puis redemander. Rien n'a changé. Au retrait, si l'on efface aussi les
    /// données : une fenêtre s'en sert, même lancée d'ailleurs ([`crate::PersonalData::is_used`]).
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
    /// Les travaux non récupérés ne sont plus ceux que l'utilisateur a vus : les relire ([`crate::Engine::survey_removal`]), puis
    /// redemander. Rien n'a changé. Il y en a maintenant autant.
    Drafts(usize),
    /// kyfTopo est installé, mais son inventaire ne se lit plus : on ne sait plus reconnaître ses fichiers. Rien n'a changé, et une seconde
    /// installation n'est pas faite. Le retrait de ce dossier ([`crate::Engine::location`]) enlève ses raccourcis et son entrée, et laisse
    /// ses fichiers. Ensuite on peut réinstaller, même là : ils y sont gardés à côté ([`Kept::Aside`]).
    Damaged,
    /// kyfTopo est installé dans un dossier que l'on ne peut pas atteindre, sur un disque débranché par exemple. Rien n'a changé, et une
    /// seconde installation n'est pas faite. Le rebrancher ; ou retirer ce dossier ([`crate::Engine::location`]) : ses raccourcis et son
    /// entrée partent, ses fichiers restent sur ce disque, et l'on peut réinstaller ailleurs.
    Away,
    /// kyfTopo est installé dans un dossier qui ne convient plus : un autre compte peut maintenant y changer le programme. Rien n'a changé.
    /// Choisir un autre dossier n'y fait rien : il faut retirer celui-là ([`crate::Engine::location`]), puis réinstaller.
    Unfit(Refusal),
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    /// Pendant quelle étape.
    pub step: Step,
    /// Sur quoi.
    pub object: Object,
    /// Pourquoi.
    pub error: StorageError,
    /// Vrai si tout est comme avant. Sinon, relancer l'installateur répare ; relancer le retrait le finit.
    pub is_restored: bool,
    /// Les fichiers inconnus qui portaient l'un de nos noms et qui n'ont pas pu y revenir : leur place est prise, ou tenue. Aucun n'est
    /// perdu : ils sont gardés à côté, comme le dit [`Kept::Aside`].
    pub aside: Vec<Object>,
}

/// « STO-003 : accès refusé (remplacement, code 5). kyftopo.exe »
impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}. {}", self.error, self.object)?;
        for object in &self.aside {
            write!(f, ". Gardé à côté : {object}")?;
        }
        Ok(())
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
    /// Un fichier que nous n'avions pas posé portait ce nom, cette fois ou à une installation d'avant. Il est toujours dans le même dossier,
    /// sous son nom précédé de `mis-de-cote-` et de six signes. Il peut y en avoir plusieurs.
    Aside(Object),
    /// Au retrait, un fichier de ce nom n'est pas celui que nous avions posé.
    File(Item),
    /// Au retrait, le dossier contient autre chose, ou ne peut pas être atteint ([`Stop::Away`]).
    Folder,
    /// Au retrait, une partie des réglages, versions ou copies de reprise. Tout, si leur dossier est un lien
    /// ([`crate::PersonalData::is_elsewhere`]).
    PersonalData,
}
