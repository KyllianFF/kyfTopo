//! Les schémas d'exemple, tous inventés.

mod generator;

use kyf_exchange::kyfrev::{self, ImportError};
use kyf_model::{Document, ModelError};

/// Le schéma « Réseau du siège », au format de kyfRev.
const SIEGE: &[u8] = include_bytes!("../../../assets/samples/siege.json");

/// Le réseau d'un siège : deux pare-feu, un cœur, une salle serveurs et deux étages.
///
/// # Errors
/// Jamais en pratique : l'exemple est livré avec le programme, et un essai le lit.
pub fn siege() -> Result<Document, ImportError> {
    kyfrev::read(SIEGE).map(|import| import.document)
}

/// Un réseau inventé de `count` équipements, rangé par rôle, toujours le même pour un même nombre.
///
/// Il est fait de sites. De haut en bas, un site a son arrivée, ses pare-feu, son cœur, sa distribution, ses
/// accès, puis ses serveurs et ses postes.
///
/// # Errors
/// Jamais en pratique : le document produit est cohérent.
pub fn generated(count: usize) -> Result<Document, ModelError> {
    generator::generate(count)
}

#[cfg(test)]
mod tests;
