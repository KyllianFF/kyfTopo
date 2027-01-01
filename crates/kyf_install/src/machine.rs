//! Ce que l'installateur demande au système en plus du disque. Les essais en ont un faux.

use crate::Scope;
use kyf_storage::{Fault, Identity};
use std::path::{Path, PathBuf};

/// Le système, vu de l'installateur. Ce que l'on y écrit ne vaut que pour ce compte.
pub trait Machine {
    /// Un programme retenu fermé : personne ne peut le lancer tant que ceci vit.
    type Hold;
    /// Un dossier tenu : ni lui ni ceux qui le contiennent ne peuvent devenir autre chose tant que ceci vit.
    type Anchor;
    /// Le tour de cet installateur.
    type Turn;

    /// Les dossiers du système. `None` s'il ne les dit pas tous.
    fn places(&self) -> Option<Places>;

    /// La place libre sur le disque de ce dossier, qui existe.
    ///
    /// # Errors
    /// Le disque ne le dit pas.
    fn free_space(&self, folder: &Path) -> Result<u64, Fault>;

    /// Ce que d'autres comptes peuvent faire de ce dossier.
    ///
    /// # Errors
    /// Il est absent, ou ne se laisse pas lire.
    fn others(&self, folder: &Path) -> Result<Others, Fault>;

    /// Crée un dossier, et lui seul, fermé aux autres comptes dès sa naissance.
    ///
    /// # Errors
    /// Il n'est pas créé. Il existe peut-être déjà.
    fn make_private_folder(&self, folder: &Path) -> Result<(), Fault>;

    /// Tient un vrai dossier à sa place. On y écrit et on y retire toujours des fichiers.
    ///
    /// # Errors
    /// Il est absent, c'est un lien, ou un autre programme est en train de le renommer.
    fn keep_folder(&self, folder: &Path) -> Result<Self::Anchor, Fault>;

    /// Retire la lecture seule d'un fichier, s'il est encore celui-là. Son contenu et sa date restent.
    ///
    /// # Errors
    /// Il est absent, c'en est un autre, ou ce compte n'en a pas le droit.
    fn unlock(&self, path: &Path, known: Identity) -> Result<(), Fault>;

    /// Retient un programme fermé. Il peut encore être remplacé ou retiré. `None` : il tourne.
    ///
    /// # Errors
    /// Il est absent, ou ce compte ne peut pas y écrire.
    fn hold(&self, program: &Path) -> Result<Option<Self::Hold>, Fault>;

    /// Prend le tour. `None` : un autre installateur de kyfTopo travaille.
    ///
    /// # Errors
    /// Le système refuse.
    fn take_turn(&self) -> Result<Option<Self::Turn>, Fault>;

    /// Lit une valeur du registre ; un nom vide est celle par défaut.
    ///
    /// # Errors
    /// Le registre refuse.
    fn value(&self, scope: Scope, key: &str, name: &str) -> Result<Option<Data>, Fault>;

    /// Écrit une valeur de ce compte, et crée sa clé s'il le faut.
    ///
    /// # Errors
    /// Elle n'est pas écrite.
    fn set_value(&self, key: &str, name: &str, data: &Data) -> Result<(), Fault>;

    /// Retire une valeur de ce compte. Absente, il n'y a rien à faire.
    ///
    /// # Errors
    /// Elle y est toujours.
    fn remove_value(&self, key: &str, name: &str) -> Result<(), Fault>;

    /// Vrai si cette clé de ce compte existe.
    ///
    /// # Errors
    /// Le registre refuse.
    fn has_key(&self, key: &str) -> Result<bool, Fault>;

    /// Retire une clé de ce compte, si elle est vide. Faux si elle reste.
    ///
    /// # Errors
    /// Le registre refuse.
    fn remove_empty_key(&self, key: &str) -> Result<bool, Fault>;

    /// Où mène ce raccourci. `None` : ce n'en est pas un, ou il ne mène pas à un fichier.
    fn shortcut_target(&self, shortcut: &Path) -> Option<PathBuf>;

    /// Écrit un raccourci vers ce programme, à un nom libre.
    ///
    /// # Errors
    /// Il n'est pas écrit, ou pas en entier.
    fn write_shortcut(&self, shortcut: &Path, program: &Path) -> Result<(), Fault>;

    /// Dit au système que les fichiers ne s'ouvrent plus avec les mêmes programmes.
    fn announce(&self);
}

/// Les dossiers du système.
#[derive(Clone, PartialEq, Eq)]
pub struct Places {
    /// Les données locales de ce compte.
    pub local_data: PathBuf,
    /// Le dossier de ce compte.
    pub profile: PathBuf,
    /// Ses documents. Un compte peut ne pas en avoir.
    pub documents: Option<PathBuf>,
    /// Windows.
    pub windows: PathBuf,
    /// Les programmes du menu Démarrer de ce compte.
    pub start_menu: PathBuf,
    /// Son Bureau.
    pub desktop: PathBuf,
}

impl Places {
    /// Où vont les programmes de ce compte.
    pub(crate) fn programs(&self) -> PathBuf {
        self.local_data.join("Programs")
    }

    /// Les données de kyfTopo.
    pub(crate) fn data(&self) -> PathBuf {
        self.local_data.join(crate::NAME)
    }
}

/// Sans chemin : ils portent le nom du compte.
impl std::fmt::Debug for Places {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Places(…)")
    }
}

/// Ce que d'autres comptes peuvent faire d'un dossier.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Others {
    /// Y ajouter ou y changer un fichier.
    pub change: bool,
    /// Le retirer, lui donner un autre nom, ou retirer ce qu'il contient.
    pub displace: bool,
}

/// Une valeur du registre, telle quelle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Data {
    /// Sa nature, en nombre.
    pub kind: u32,
    /// Ses octets.
    pub bytes: Vec<u8>,
}

impl Data {
    const TEXT: u32 = 1;
    const NUMBER: u32 = 4;

    /// Un texte (`REG_SZ`).
    pub fn text(text: &str) -> Self {
        Self {
            kind: Self::TEXT,
            bytes: text
                .encode_utf16()
                .chain([0])
                .flat_map(u16::to_le_bytes)
                .collect(),
        }
    }

    /// Un nombre (`REG_DWORD`).
    pub fn number(number: u32) -> Self {
        Self {
            kind: Self::NUMBER,
            bytes: number.to_le_bytes().to_vec(),
        }
    }

    /// Rien : seul le nom de la valeur compte (`REG_NONE`).
    pub fn nothing() -> Self {
        Self {
            kind: 0,
            bytes: Vec::new(),
        }
    }

    /// Ce texte. `None` : ce n'en est pas un.
    pub fn as_text(&self) -> Option<String> {
        if self.kind != Self::TEXT {
            return None;
        }
        let units = self
            .bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair));
        let units: Vec<u16> = units.take_while(|unit| *unit != 0).collect();
        String::from_utf16(&units).ok()
    }
}
