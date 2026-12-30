//! Pourquoi un fichier est refusé. Un refus ne coupe rien et ne change rien.

use crate::{MAX_ENTRIES, MAX_FILE, MAX_UNPACKED};
use kyf_model::ModelError;
use std::fmt;

/// Ce qui demande une version plus récente de kyfTopo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Newer {
    /// Le numéro du format, plus grand que [`crate::FORMAT`].
    Format(u64),
    /// Les fonctions que le fichier demande, et que cette version n'a pas.
    Requires(Vec<String>),
}

impl fmt::Display for Newer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Format(format) => write!(f, "format {format}"),
            Self::Requires(names) => {
                let names: Vec<String> = names.iter().take(5).map(|name| short(name)).collect();
                write!(f, "fonctions demandées : {}", names.join(", "))
            }
        }
    }
}

/// Une taille qui dépasse.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Excess {
    /// Le fichier, plus de [`MAX_FILE`] octets.
    File,
    /// Le nombre d'entrées de l'archive, plus de [`MAX_ENTRIES`].
    Entries,
    /// Toutes les entrées décompressées, plus de [`MAX_UNPACKED`] octets.
    Unpacked,
    /// Une entrée.
    Entry(&'static str),
}

/// Pourquoi un fichier est refusé.
#[derive(Clone, Debug, PartialEq)]
pub enum FormatError {
    /// Ce n'est pas un schéma de kyfTopo.
    NotKyftopo,
    /// Un fichier protégé par un mot de passe : une version plus récente saura l'ouvrir.
    Protected,
    /// L'archive est coupée, ou son contenu a changé.
    Damaged,
    /// L'archive est chiffrée.
    Encrypted,
    /// L'archive emploie ce que kyfTopo ne lit pas : une autre compression, ZIP64, plusieurs volumes.
    Unsupported,
    /// Le nom d'une entrée n'a pas une forme simple.
    EntryName(String),
    /// Deux entrées ont le même nom.
    DuplicateEntry(String),
    /// Deux entrées partagent des octets, ou il y en a hors de toute entrée.
    Overlap,
    /// Une taille dépasse sa borne.
    TooLarge(Excess),
    /// Il manque une entrée.
    MissingEntry(&'static str),
    /// Le fichier vient d'une version plus récente, et rien ne peut s'en montrer.
    Newer(Newer),
    /// Une entrée n'est pas du JSON.
    Json {
        /// Son nom.
        entry: &'static str,
        /// La ligne, à partir de 1.
        line: usize,
        /// La colonne, à partir de 1.
        column: usize,
    },
    /// Un objet a deux fois le même champ.
    DuplicateKey {
        /// Son identifiant, ou sa place.
        object: String,
        /// Le champ.
        field: String,
    },
    /// Un champ connu manque, ou ne se lit pas.
    InvalidField {
        /// L'identifiant de l'objet, ou sa place.
        object: String,
        /// Le champ.
        field: String,
    },
    /// Une liste est trop longue.
    TooMany {
        /// L'identifiant de l'objet, ou sa place.
        object: String,
        /// La liste.
        field: &'static str,
        /// Sa borne.
        most: usize,
    },
    /// Le contenu ne tient pas debout, ou sort des bornes d'un document.
    Model(ModelError),
    /// Ce qui vient d'un fichier en lecture seule ne s'écrit pas : il y perdrait ce que cette version ne connaît pas.
    ReadOnly,
    /// L'écriture a échoué. Ne doit pas arriver : c'est un défaut du programme.
    NotWritten,
}

impl FormatError {
    /// Code stable, à traduire par l'interface.
    pub fn code(&self) -> &'static str {
        match self {
            Self::NotKyftopo => "FMT-001",
            Self::Protected => "FMT-002",
            Self::Damaged => "FMT-003",
            Self::Encrypted => "FMT-004",
            Self::Unsupported => "FMT-005",
            Self::EntryName(_) => "FMT-006",
            Self::DuplicateEntry(_) => "FMT-007",
            Self::Overlap => "FMT-008",
            Self::TooLarge(_) => "FMT-009",
            Self::MissingEntry(_) => "FMT-010",
            Self::Newer(_) => "FMT-011",
            Self::Json { .. } => "FMT-012",
            Self::DuplicateKey { .. } => "FMT-013",
            Self::InvalidField { .. } => "FMT-014",
            Self::TooMany { .. } => "FMT-015",
            Self::Model(error) => error.code(),
            Self::ReadOnly => "FMT-016",
            Self::NotWritten => "FMT-017",
        }
    }
}

/// Un texte venu du fichier, assez court pour un message, sans rien d'invisible.
pub fn short(text: &str) -> String {
    kyf_model::shorten(text, 80).0
}

const fn megabytes(bytes: usize) -> usize {
    bytes / 1024 / 1024
}

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Self::Model(error) = self {
            return error.fmt(f);
        }
        write!(f, "{} : ", self.code())?;
        match self {
            Self::NotKyftopo => f.write_str("ce n'est pas un schéma de kyfTopo"),
            Self::Protected => f.write_str("fichier protégé, version plus récente nécessaire"),
            Self::Damaged => f.write_str("fichier abîmé ou incomplet"),
            Self::Encrypted => f.write_str("archive chiffrée"),
            Self::Unsupported => f.write_str("archive d'une sorte que kyfTopo ne lit pas"),
            Self::EntryName(name) => write!(f, "nom refusé dans l'archive, « {name} »"),
            Self::DuplicateEntry(name) => write!(f, "deux fois « {name} » dans l'archive"),
            Self::Overlap => f.write_str("les parties de l'archive ne se suivent pas"),
            Self::TooLarge(Excess::File) => write!(f, "fichier de plus de {} Mo", megabytes(MAX_FILE)),
            Self::TooLarge(Excess::Entries) => write!(f, "plus de {MAX_ENTRIES} entrées dans l'archive"),
            Self::TooLarge(Excess::Unpacked) => {
                write!(f, "plus de {} Mo une fois décompressé", megabytes(MAX_UNPACKED))
            }
            Self::TooLarge(Excess::Entry(name)) => write!(f, "{name} est trop gros"),
            Self::MissingEntry(name) => write!(f, "il manque {name}"),
            Self::Newer(newer) => write!(f, "version plus récente nécessaire ({newer})"),
            Self::Json { entry, line, column } => {
                write!(f, "{entry} illisible, ligne {line}, colonne {column}")
            }
            Self::DuplicateKey { object, field } => write!(f, "deux fois « {field} » dans {object}"),
            Self::InvalidField { object, field } => {
                write!(f, "« {field} » absent ou illisible dans {object}")
            }
            Self::TooMany { object, field, most } => write!(f, "plus de {most} « {field} » dans {object}"),
            Self::Model(_) => Ok(()),
            Self::ReadOnly => f.write_str("fichier en lecture seule"),
            Self::NotWritten => f.write_str("le schéma n'a pas pu s'écrire"),
        }
    }
}

impl std::error::Error for FormatError {}

impl From<ModelError> for FormatError {
    fn from(error: ModelError) -> Self {
        Self::Model(error)
    }
}
