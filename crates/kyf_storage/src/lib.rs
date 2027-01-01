//! Écrire sans rien perdre. Ce crate ne voit que des octets : il ne sait pas ce qu'est un schéma.
//!
//! - [`OpenFile`] : un fichier ouvert. Il est remplacé d'un coup, et seulement s'il n'a pas changé ailleurs.
//! - [`Versions`] : l'état d'ouverture, et celui qu'un conflit écarte.
//! - [`Drawer`] : un dossier de petits fichiers à nous, que plusieurs fenêtres partagent.
//! - [`Recovery`] : les copies de reprise d'une fenêtre, et ce qu'un arrêt brutal a laissé ([`leftovers`]).
//! - [`Post`] : une seule fenêtre par séance, qui reçoit les demandes des suivantes.
//! - [`Pace`] : quand écrire, sans horloge.
//! - [`safe_stem`] : un nom de fichier que Windows accepte.
//!
//! Tout peut attendre un disque lent : rien d'ici ne s'appelle depuis le fil de la fenêtre. Une erreur est un code, une cause et
//! une étape ; elle ne contient aucun chemin.

mod disk;
mod drawer;
mod error;
mod fingerprint;
mod names;
mod open;
mod pace;
mod post;
mod recovery;
mod system;
mod tidy;
mod versions;
mod write;

pub use disk::{Binned, Disk, Entry, Identity, Kind, Look, Secrecy, Whereabouts};
pub use drawer::Drawer;
pub use error::{Cause, Fault, Step, StorageError};
pub use fingerprint::Fingerprint;
pub use names::{is_kept, is_temporary, safe_stem, temporary};
pub use open::{OpenFile, Outside, Saved, Work, openable};
pub use pace::Pace;
pub use post::{Entry as PostEntry, MAX_MESSAGE, Post};
pub use recovery::{Draft, Leftover, Leftovers, Recovery, leftovers};
pub use system::{SystemDisk, give_front, session};
pub use tidy::tidy;
pub use versions::{Erased, LAST_VERSIONS, Owner, Reason, VERSIONS_ROOM, Version, Versions, Weight};
pub use write::Kept;

/// Taille d'un fichier, au plus, en octets : la borne du format. Au-delà, rien n'est lu en entier ni écrit.
pub const MAX_FILE: usize = 136 * 1024 * 1024;
