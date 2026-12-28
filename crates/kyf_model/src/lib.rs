//! Le document : des équipements posés sur un plan, et les câbles qui les relient.
//!
//! Ce crate ne connaît ni fichier, ni dessin, ni interface.

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

/// Identifiant stable d'un objet du document. Le copier ne coûte presque rien.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ObjectId(Arc<str>);

impl ObjectId {
    /// Crée un identifiant à partir de son texte.
    pub fn new(text: impl AsRef<str>) -> Self {
        Self(Arc::from(text.as_ref()))
    }

    /// Le texte de l'identifiant.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ObjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Un point du plan. L'unité est le pixel à un zoom de 100 %.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Position {
    /// Vers la droite.
    pub x: f64,
    /// Vers le bas.
    pub y: f64,
}

/// Un équipement. Sa position est celle de son centre.
#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    /// Identifiant unique dans le document.
    pub id: ObjectId,
    /// Clé du type dans le catalogue, par exemple `switch`. Elle peut être inconnue.
    pub kind: Arc<str>,
    /// Nom affiché.
    pub name: String,
    /// Centre de l'équipement.
    pub position: Position,
}

/// Le support d'un câble.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Medium {
    /// Paire torsadée.
    Copper,
    /// Fibre optique, monomode ou multimode.
    Fiber,
    /// Liaison d'opérateur.
    Wan,
    /// Support absent du document ou pas encore distingué.
    #[default]
    Other,
}

/// Un câble entre deux équipements.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    /// Identifiant unique dans le document.
    pub id: ObjectId,
    /// Premier équipement.
    pub a: ObjectId,
    /// Second équipement.
    pub b: ObjectId,
    /// Support du câble.
    pub medium: Medium,
}

/// Pourquoi un document est refusé.
#[derive(Clone, Debug, PartialEq)]
pub enum ModelError {
    /// Deux objets portent le même identifiant.
    DuplicateId(ObjectId),
    /// Un câble mène à un équipement absent.
    MissingDevice {
        /// Le câble fautif.
        link: ObjectId,
        /// L'équipement introuvable.
        device: ObjectId,
    },
    /// Une position n'est pas un nombre fini.
    InvalidPosition(ObjectId),
}

impl ModelError {
    /// Code stable, à traduire par l'interface.
    pub fn code(&self) -> &'static str {
        match self {
            Self::DuplicateId(_) => "MDL-001",
            Self::MissingDevice { .. } => "MDL-002",
            Self::InvalidPosition(_) => "MDL-003",
        }
    }
}

impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateId(id) => write!(f, "{} : identifiant en double, {id}", self.code()),
            Self::MissingDevice { link, device } => {
                write!(f, "{} : le câble {link} mène à {device}, absent", self.code())
            }
            Self::InvalidPosition(id) => write!(f, "{} : position illisible pour {id}", self.code()),
        }
    }
}

impl std::error::Error for ModelError {}

/// Un schéma entier. Il ne se construit que par [`Document::new`], donc il est toujours cohérent.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Document {
    title: String,
    devices: Vec<Device>,
    links: Vec<Link>,
    index: HashMap<ObjectId, usize>,
}

impl Document {
    /// Vérifie les objets, puis crée le document.
    ///
    /// # Errors
    /// Un identifiant en double, un câble sans équipement ou une position illisible.
    pub fn new(title: impl Into<String>, devices: Vec<Device>, links: Vec<Link>) -> Result<Self, ModelError> {
        let mut index = HashMap::with_capacity(devices.len());
        for (rank, device) in devices.iter().enumerate() {
            if !device.position.x.is_finite() || !device.position.y.is_finite() {
                return Err(ModelError::InvalidPosition(device.id.clone()));
            }
            if index.insert(device.id.clone(), rank).is_some() {
                return Err(ModelError::DuplicateId(device.id.clone()));
            }
        }
        let mut seen = std::collections::HashSet::with_capacity(links.len());
        for link in &links {
            if index.contains_key(&link.id) || !seen.insert(link.id.clone()) {
                return Err(ModelError::DuplicateId(link.id.clone()));
            }
            for device in [&link.a, &link.b] {
                if !index.contains_key(device) {
                    return Err(ModelError::MissingDevice {
                        link: link.id.clone(),
                        device: device.clone(),
                    });
                }
            }
        }
        Ok(Self {
            title: title.into(),
            devices,
            links,
            index,
        })
    }

    /// Titre du schéma.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Les équipements, dans l'ordre du document.
    pub fn devices(&self) -> &[Device] {
        &self.devices
    }

    /// Les câbles, dans l'ordre du document.
    pub fn links(&self) -> &[Link] {
        &self.links
    }

    /// Un équipement par son identifiant.
    pub fn device(&self, id: &ObjectId) -> Option<&Device> {
        self.index.get(id).and_then(|rank| self.devices.get(*rank))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(id: &str) -> Device {
        Device {
            id: ObjectId::new(id),
            kind: "switch".into(),
            name: id.to_owned(),
            position: Position::default(),
        }
    }

    fn link(id: &str, a: &str, b: &str) -> Link {
        Link {
            id: ObjectId::new(id),
            a: ObjectId::new(a),
            b: ObjectId::new(b),
            medium: Medium::Copper,
        }
    }

    #[test]
    fn un_document_coherent_se_cree() {
        let document =
            Document::new("Essai", vec![device("a"), device("b")], vec![link("l", "a", "b")]).unwrap();
        assert_eq!(document.device(&ObjectId::new("b")).unwrap().name, "b");
    }

    #[test]
    fn un_identifiant_en_double_est_refuse() {
        let error = Document::new("Essai", vec![device("a"), device("a")], vec![]).unwrap_err();
        assert_eq!(error.code(), "MDL-001");
        let error = Document::new("Essai", vec![device("a")], vec![link("a", "a", "a")]).unwrap_err();
        assert_eq!(error.code(), "MDL-001");
    }

    #[test]
    fn un_cable_sans_equipement_est_refuse() {
        let error = Document::new("Essai", vec![device("a")], vec![link("l", "a", "b")]).unwrap_err();
        assert_eq!(error.code(), "MDL-002");
    }

    #[test]
    fn une_position_infinie_est_refusee() {
        let mut broken = device("a");
        broken.position.x = f64::NAN;
        assert_eq!(
            Document::new("Essai", vec![broken], vec![]).unwrap_err().code(),
            "MDL-003"
        );
    }
}
