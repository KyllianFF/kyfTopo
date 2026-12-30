//! Les schémas d'exemple, tous inventés.

mod bundles;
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

/// Les modèles intégrés à kyfRev, tels qu'il les ouvre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Template {
    /// Une box, un switch et quelques postes.
    SmallOffice,
    /// Un étage de bureaux.
    Floor,
    /// Un site relié au siège.
    RemoteSite,
    /// Un réseau d'exercice.
    Lab,
    /// Une salle serveurs.
    DataCenter,
}

impl Template {
    /// Dans l'ordre de kyfRev.
    pub const ALL: [Self; 5] = [
        Self::SmallOffice,
        Self::Floor,
        Self::RemoteSite,
        Self::Lab,
        Self::DataCenter,
    ];

    const fn bytes(self) -> &'static [u8] {
        match self {
            Self::SmallOffice => include_bytes!("../../../assets/samples/petit-bureau.json"),
            Self::Floor => include_bytes!("../../../assets/samples/etage-type.json"),
            Self::RemoteSite => include_bytes!("../../../assets/samples/site-distant.json"),
            Self::Lab => include_bytes!("../../../assets/samples/lab-tp.json"),
            Self::DataCenter => include_bytes!("../../../assets/samples/datacenter.json"),
        }
    }
}

/// Un modèle intégré à kyfRev.
///
/// # Errors
/// Jamais en pratique : ils sont livrés avec le programme, et un essai les lit.
pub fn template(template: Template) -> Result<Document, ImportError> {
    kyfrev::read(template.bytes()).map(|import| import.document)
}

/// Un réseau inventé de `count` équipements, rangé par rôle, toujours le même pour un même nombre.
///
/// Il est fait de sites. De haut en bas, un site a son arrivée, ses pare-feu, son cœur, sa distribution, ses
/// accès, puis ses serveurs et ses postes. Ses câbles sont à angle ; certains sont parallèles, d'autres en agrégat.
///
/// # Errors
/// Jamais en pratique : le document produit est cohérent.
pub fn generated(count: usize) -> Result<Document, ModelError> {
    generator::generate(count)
}

/// Des câbles qui vont ensemble, par paires d'équipements : un agrégat, des câbles parallèles à un puis à plusieurs
/// réglages, et un trunk à longue liste.
///
/// # Errors
/// Jamais en pratique : le document produit est cohérent.
pub fn bundles() -> Result<Document, ModelError> {
    bundles::build()
}

#[cfg(test)]
mod tests;
