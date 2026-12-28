//! La session : le schéma ouvert, la vue et la recherche. Aucune bibliothèque d'interface ici.

pub mod samples;
pub mod session;
pub mod trial;

/// Les types d'équipement et leurs dessins, tels que la fenêtre les emploie.
pub use kyf_catalog as catalog;
/// Le document, tel que la fenêtre le lit.
pub use kyf_model as model;
