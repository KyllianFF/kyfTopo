//! Ce que l'installateur apporte.

use crate::Version;
use std::fmt;

/// Les fichiers de kyfTopo. Rien d'autre n'est jamais écrit dans son dossier, ni effacé.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Item {
    /// Le désinstallateur : le premier en place, le dernier retiré.
    Uninstaller,
    /// Les avis de licence.
    Notices,
    /// Le programme.
    Program,
}

impl Item {
    /// Tous, dans l'ordre où ils se posent.
    pub const ALL: [Self; 3] = [Self::Uninstaller, Self::Notices, Self::Program];

    /// Son nom de fichier.
    pub fn name(self) -> &'static str {
        match self {
            Self::Uninstaller => "desinstaller.exe",
            Self::Notices => "AVIS-DE-LICENCE.txt",
            Self::Program => "kyftopo.exe",
        }
    }

    pub(crate) fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|item| item.name() == name)
    }
}

/// Une version à installer. Son contenu est dans l'installateur lui-même : il va droit à sa place, sans passer par un dossier temporaire.
#[derive(Clone, Copy)]
pub struct Package<'a> {
    /// Sa version.
    pub version: Version,
    /// `desinstaller.exe`.
    pub uninstaller: &'a [u8],
    /// `AVIS-DE-LICENCE.txt`.
    pub notices: &'a [u8],
    /// `kyftopo.exe`.
    pub program: &'a [u8],
}

impl Package<'_> {
    pub(crate) fn content(&self, item: Item) -> &[u8] {
        match item {
            Item::Uninstaller => self.uninstaller,
            Item::Notices => self.notices,
            Item::Program => self.program,
        }
    }

    /// La place que prend cette version, en octets.
    pub fn size(&self) -> u64 {
        Item::ALL
            .into_iter()
            .map(|item| self.content(item).len() as u64)
            .sum()
    }
}

/// Sans son contenu.
impl fmt::Debug for Package<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Package({}, {} octets)", self.version, self.size())
    }
}
