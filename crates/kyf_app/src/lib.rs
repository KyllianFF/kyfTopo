//! La session : le schéma ouvert, la vue et la recherche. Aucune bibliothèque d'interface ici.

pub mod focus;
pub mod samples;
pub mod session;
pub mod trial;

/// Les types d'équipement et leurs dessins, tels que la fenêtre les emploie.
pub use kyf_catalog as catalog;
/// Ce qu'un tracé a dû simplifier.
pub use kyf_layout::Shortcuts;
/// Les textes à écrire sur le plan en plus des noms.
pub use kyf_layout::Texts;
/// Côté du dessin d'un équipement, selon sa taille.
pub use kyf_layout::side as device_side;
/// Le document, tel que la fenêtre le lit.
pub use kyf_model as model;
/// Le même schéma dans un fichier.
#[cfg(feature = "export")]
pub use kyf_render as export;
