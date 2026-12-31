//! Le format `.kyftopo` : des octets au document, et retour. `docs/format/` le décrit pour un autre programme.
//!
//! Aucun disque ici, aucun chemin, aucune date. Un fichier s'ouvre en entier, ou il est refusé avec un code : rien n'est coupé. Ce
//! que cette version ne connaît pas revient dans [`Kept`], et se réécrit.

mod archive;
mod error;
mod forgotten;
mod json;
mod kept;
mod manifest;
mod read;
mod words;
mod write;

pub use error::{Excess, FormatError, Newer};
pub use forgotten::Forgotten;
pub use kept::Kept;
pub use write::write;

use kyf_model::{Document, MAX_SIZE, ObjectId};
use std::collections::HashMap;

/// Le format que cette version écrit, et le plus récent qu'elle sache modifier.
pub const FORMAT: u64 = 1;

/// Ce qui n'est pas connu dans `document.json`, au plus, en octets. Au-delà, le fichier s'ouvre en lecture seule.
pub const MAX_KEPT: usize = 8 * 1024 * 1024;
/// Les entrées inconnues, décompressées, au plus. Au-delà, lecture seule.
pub const MAX_KEPT_ENTRIES: usize = 48 * 1024 * 1024;
/// Leur nombre, au plus. Au-delà, lecture seule.
pub const MAX_KEPT_COUNT: usize = 9_000;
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
const _: () = assert!(MAX_ENTRIES * 500 < MAX_FILE - MAX_UNPACKED && MAX_KEPT_COUNT + 4 < MAX_ENTRIES);

/// La forme d'une route : voir [`Route`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RouteShape {
    /// Vertical, horizontal, vertical.
    VerticalZ,
    /// Horizontal, vertical, horizontal.
    HorizontalZ,
    /// Vertical, puis horizontal.
    VerticalL,
    /// Horizontal, puis vertical.
    HorizontalL,
}

/// La route que le plan a trouvée pour un câble à angle, du premier bout au second. Ce n'est qu'un souvenir : sans elle, le
/// schéma s'ouvre, et le câble en choisit une autre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Route {
    /// Sa forme.
    pub shape: RouteShape,
    /// Décalage du premier segment, sur le côté de l'équipement.
    pub start: f64,
    /// Décalage du dernier.
    pub end: f64,
    /// Décalage du segment du milieu.
    pub middle: f64,
    /// Place du segment du milieu, si elle est décidée.
    pub landing: Option<f64>,
}

/// Les routes connues, par câble.
pub type Routes = HashMap<ObjectId, Route>;

/// Ce qu'on peut faire d'un fichier ouvert.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Access {
    /// Le modifier et l'enregistrer.
    Write,
    /// Le regarder seulement : le réécrire perdrait ce qu'il a de plus récent. Le copier à l'octet reste possible.
    Newer(Newer),
    /// Le regarder seulement : il contient trop de choses inconnues pour toutes les garder.
    TooMuchUnknown,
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
