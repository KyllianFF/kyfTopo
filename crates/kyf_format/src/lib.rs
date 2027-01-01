//! Le format `.kyftopo` : des octets au document, et retour. `docs/format/` le décrit pour un autre programme.
//!
//! Aucun disque ici, aucun chemin, aucune date. Un fichier s'ouvre en entier, ou il est refusé avec un code : rien n'est coupé. Ce
//! que cette version ne connaît pas revient dans [`Kept`], et se réécrit.

mod archive;
mod details;
mod error;
mod forgotten;
mod images;
mod json;
mod kept;
mod manifest;
mod read;
mod routes;
mod words;
mod write;

pub use error::{Excess, FormatError, Newer};
pub use forgotten::Forgotten;
pub use images::{Image, MAX_IMAGE, MAX_PIXELS, NoImage, measure};
pub use kept::Kept;
pub use routes::{Route, RouteShape, Routes};
pub use write::write;

use kyf_model::{Document, MAX_PRESENCES, MAX_SIZE, MAX_TRACES};

/// Le format que cette version écrit, et le plus récent qu'elle sache modifier.
pub const FORMAT: u64 = 1;

/// Ce qui n'est pas connu dans `document.json`, au plus, en octets. Au-delà, le fichier s'ouvre en lecture seule.
pub const MAX_KEPT: usize = 8 * 1024 * 1024;
/// Les entrées inconnues et les images, décompressées, au plus. Au-delà, lecture seule.
pub const MAX_KEPT_ENTRIES: usize = 48 * 1024 * 1024;
/// Leur nombre, au plus. Au-delà, lecture seule.
pub const MAX_KEPT_COUNT: usize = 9_000;
/// Les lignes de tous les `elsewhere` d'un fichier, au plus, celles qui ne disent rien comprises. Au-delà, il est refusé. Ce qui s'écrit
/// y tient toujours : une ligne n'y est que pour une place, un tracé, une route, ou de l'inconnu, qui compte alors ce qui l'entoure.
pub const MAX_ELSEWHERE: usize = 1_000_000;
/// `document.json`, au plus : le plus gros document, avec tout ce qui peut y être gardé.
pub const MAX_DOCUMENT: usize = MAX_SIZE + MAX_KEPT;
/// `manifest.json`, au plus.
pub const MAX_MANIFEST: usize = 64 * 1024;
/// `recovery.json`, au plus.
pub const MAX_RECOVERY: usize = 64 * 1024;
/// Toutes les entrées décompressées, au plus. Tout ce qui s'écrit y tient : 72 Mo de document, 48 d'inconnu, et de petites
/// entrées.
pub const MAX_UNPACKED: usize = 128 * 1024 * 1024;
/// Le nombre d'entrées, au plus.
pub const MAX_ENTRIES: usize = 10_000;
/// Le fichier, au plus. Une entrée compressée n'est jamais plus grosse que son contenu ; le reste est pour les titres des
/// [`MAX_ENTRIES`] entrées, qui prennent chacun moins de 500 octets.
pub const MAX_FILE: usize = MAX_UNPACKED + 8 * 1024 * 1024;

const _: () = assert!(MAX_DOCUMENT + MAX_KEPT_ENTRIES + 2 * MAX_MANIFEST + MAX_RECOVERY < MAX_UNPACKED);
const _: () = assert!(MAX_PRESENCES + 2 * MAX_TRACES + MAX_KEPT / 16 < MAX_ELSEWHERE);
const _: () = assert!(MAX_ENTRIES * 500 < MAX_FILE - MAX_UNPACKED && MAX_KEPT_COUNT + 4 < MAX_ENTRIES);

/// Ce qu'on peut faire d'un fichier ouvert.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Access {
    /// Le modifier et l'enregistrer.
    Write,
    /// Le regarder seulement : le réécrire perdrait ce qu'il a de plus récent. Le copier à l'octet reste possible.
    Newer(Newer),
    /// Le regarder seulement : il contient trop de choses inconnues pour toutes les garder.
    TooMuchUnknown,
    /// Le regarder seulement : ce crate sait le réécrire, mais le programme qui l'ouvre ne sait pas encore modifier cela. [`read()`] ne le
    /// rend jamais : c'est à ce programme de le dire, avec [`Kept::lock`].
    NotYet(NotYet),
}

/// Ce que le programme ne sait pas encore modifier : voir [`Access::NotYet`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotYet {
    /// Plusieurs pages.
    Pages,
    /// Des relations entre équipements.
    Relations,
}

/// Un fichier ouvert.
#[derive(Clone, Debug, PartialEq)]
pub struct Opened {
    /// Le schéma.
    pub document: Document,
    /// Ce que cette version ne connaît pas du fichier, à rendre à [`write()`].
    pub kept: Kept,
    /// Les routes des câbles.
    pub routes: Routes,
    /// Ce qu'on peut en faire.
    pub access: Access,
    /// Le format du fichier. Plus petit que [`FORMAT`], garder l'original avant la première réécriture.
    pub format: u64,
    /// `recovery.json`, pour une copie de reprise. Il n'est jamais gardé : enregistré ailleurs, un schéma dirait d'où il vient.
    /// Un fichier ordinaire peut en porter un, écrit par n'importe qui : rien ne doit suivre ce qu'il dit.
    pub recovery: Option<Vec<u8>>,
}

/// Les noms des entrées que cette version connaît.
mod entry {
    pub const MIMETYPE: &str = "mimetype";
    pub const MANIFEST: &str = "manifest.json";
    pub const DOCUMENT: &str = "document.json";
    pub const RECOVERY: &str = "recovery.json";
    pub const ALL: [&str; 4] = [MIMETYPE, MANIFEST, DOCUMENT, RECOVERY];
}

/// Le contenu de `mimetype`.
const MIMETYPE: &str = "application/x-kyftopo";
/// Le même, pour un fichier protégé par un mot de passe.
const PROTECTED: &str = "application/x-kyftopo-protected";

/// Ouvre un fichier.
///
/// # Errors
/// Un fichier d'une autre sorte, abîmé, trop gros, ou dont un champ connu ne se lit pas.
pub fn read(bytes: &[u8]) -> Result<Opened, FormatError> {
    read::read(bytes)
}
