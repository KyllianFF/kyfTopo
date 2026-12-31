//! Écrire un schéma dans un dessin de Visio, tel qu'il se voit sur le plan : un fichier `.vsdx`.
//!
//! Mêmes règles, mêmes choix et même compte rendu que pour draw.io : [`crate::to_drawio`] décide de ce qui s'écrit, et ce module ne fait
//! que le dessiner. Rien d'autre n'est dans le fichier : ni schéma joint, ni date, ni auteur, ni chemin, ni lien.
//!
//! **Aucun fichier n'a encore été ouvert dans Visio** : seule notre lecture les a vérifiés.

mod icon;
mod ink;
mod zip;

pub use crate::to_drawio::{Leak, Leaks, Loss, MASK, Options, Place, Report, Shown, WriteError, leaks};

use crate::to_drawio::write_masked;
use kyf_layout::Layout;
use kyf_model::Document;
use std::fmt;

/// Un schéma écrit. `Debug` ne montre que sa taille : un journal ne doit rien citer du schéma.
#[derive(Clone)]
pub struct Export {
    /// Le fichier `.vsdx`.
    pub bytes: Vec<u8>,
    /// Ce qu'il montre, et ce qu'il ne porte pas.
    pub report: Report,
}

impl fmt::Debug for Export {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut shown = f.debug_struct("Export");
        shown.field("bytes", &self.bytes.len());
        shown.field("report", &self.report).finish()
    }
}

/// Écrit un schéma. `layout` est son tracé, celui de l'écran.
///
/// # Errors
/// Voir [`WriteError`].
pub fn write(document: &Document, layout: &Layout, options: &Options) -> Result<Export, WriteError> {
    let (bytes, report) = write_masked(document, layout, options, ink::write)?;
    Ok(Export { bytes, report })
}

#[cfg(test)]
mod tests;
