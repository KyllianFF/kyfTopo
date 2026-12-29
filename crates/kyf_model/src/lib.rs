//! Le document : des équipements posés sur un plan, et les câbles qui les relient.
//!
//! Ce crate ne connaît ni fichier, ni dessin, ni interface.

use std::collections::{HashMap, HashSet};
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

/// Plus grande coordonnée, en valeur absolue.
pub const MAX_COORDINATE: f64 = 100_000.0;

impl Position {
    /// Vrai si les deux nombres sont finis et dans le plan.
    fn is_valid(self) -> bool {
        // Un nombre illisible n'est inférieur à rien.
        self.x.abs() <= MAX_COORDINATE && self.y.abs() <= MAX_COORDINATE
    }
}

/// La taille du dessin d'un équipement.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DeviceSize {
    /// Un peu plus de la moitié de la taille normale.
    Small,
    /// La taille courante.
    #[default]
    Normal,
    /// Un gros tiers de plus.
    Large,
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
    /// Taille de son dessin. Le nom garde la sienne.
    pub size: DeviceSize,
}

impl Device {
    /// Un équipement de taille normale.
    pub fn new(id: ObjectId, kind: impl Into<Arc<str>>, name: impl Into<String>, position: Position) -> Self {
        Self {
            id,
            kind: kind.into(),
            name: name.into(),
            position,
            size: DeviceSize::Normal,
        }
    }
}

/// Le support d'un câble.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Medium {
    /// Paire torsadée. Un support absent du document en est aussi.
    #[default]
    Copper,
    /// Fibre monomode.
    SingleModeFiber,
    /// Fibre multimode.
    MultiModeFiber,
    /// Câble DAC : du cuivre, modules compris.
    Dac,
    /// Câble AOC : de la fibre, modules compris.
    Aoc,
    /// Liaison radio point à point.
    Radio,
    /// Réseau cellulaire.
    Cellular,
    /// Fibre Channel.
    FibreChannel,
    /// USB.
    Usb,
    /// Port console.
    Console,
    /// Connexion virtuelle.
    Virtual,
    /// Liaison d'opérateur.
    Wan,
    /// Lien entre les deux membres d'une paire.
    HighAvailability,
    /// Support nommé par l'auteur du schéma.
    Custom,
}

/// Un trait choisi à la main, à la place de celui du support.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LineStyle {
    /// En tirets.
    Dashed,
    /// En pointillés.
    Dotted,
}

/// La forme d'un câble.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CableShape {
    /// D'un bout à l'autre, tout droit.
    #[default]
    Straight,
    /// En segments horizontaux et verticaux.
    Angled,
    /// En courbe.
    Curved,
}

/// Le segment du milieu d'un câble à angle, placé à la main.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Landing {
    /// Un segment horizontal, à cette hauteur.
    Horizontal(f64),
    /// Un segment vertical, à cette abscisse.
    Vertical(f64),
}

/// Points de passage d'un câble, au plus.
pub const MAX_WAYPOINTS: usize = 64;
/// Plus grande courbure, en valeur absolue.
pub const MAX_BEND: f64 = 2_000.0;
/// Position la plus lointaine d'un palier, en valeur absolue.
pub const MAX_LANDING: f64 = 1_000_000.0;
/// Interfaces d'un agrégat, au plus.
pub const MAX_MEMBERS: usize = 64;

/// Un bout de câble.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct End {
    /// L'équipement.
    pub device: ObjectId,
    /// Son interface, si elle est connue. Son identifiant n'est unique que dans l'équipement.
    pub interface: Option<ObjectId>,
}

impl From<ObjectId> for End {
    fn from(device: ObjectId) -> Self {
        Self {
            device,
            interface: None,
        }
    }
}

/// Un câble entre deux équipements.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    /// Identifiant unique dans le document.
    pub id: ObjectId,
    /// Premier bout.
    pub a: End,
    /// Second bout.
    pub b: End,
    /// Support du câble.
    pub medium: Medium,
    /// Trait propre au câble ; sinon celui de son support.
    pub style: Option<LineStyle>,
    /// Forme propre au câble ; sinon celle du schéma.
    pub shape: Option<CableShape>,
    /// Les points par où il passe, du premier bout au second. [`MAX_WAYPOINTS`] au plus.
    pub waypoints: Vec<Position>,
    /// Son palier, s'il a été placé à la main. Il ne compte que sans point de passage.
    pub landing: Option<Landing>,
    /// Écart du milieu d'une courbe à la droite, compté à gauche du premier bout vers le second.
    pub bend: Option<f64>,
}

impl Link {
    /// Un câble sans réglage : sa forme est celle du schéma.
    pub fn new(id: ObjectId, a: impl Into<End>, b: impl Into<End>, medium: Medium) -> Self {
        Self {
            id,
            a: a.into(),
            b: b.into(),
            medium,
            style: None,
            shape: None,
            waypoints: Vec::new(),
            landing: None,
            bend: None,
        }
    }

    fn is_valid(&self) -> bool {
        self.waypoints.len() <= MAX_WAYPOINTS
            && self.waypoints.iter().all(|point| point.is_valid())
            && self.bend.is_none_or(|bend| bend.abs() <= MAX_BEND)
            && self
                .landing
                .is_none_or(|(Landing::Horizontal(place) | Landing::Vertical(place))| {
                    place.abs() <= MAX_LANDING
                })
    }
}

/// Des interfaces d'un équipement réunies en une seule. Un câble qui part de l'une d'elles vaut pour toutes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Aggregate {
    /// Identifiant unique dans le document.
    pub id: ObjectId,
    /// L'équipement.
    pub device: ObjectId,
    /// Ses interfaces : au moins une, [`MAX_MEMBERS`] au plus.
    pub members: Vec<ObjectId>,
}

/// Comment les câbles d'un schéma sont tracés.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cabling {
    /// Forme d'un câble qui n'a pas la sienne.
    pub shape: CableShape,
    /// Câbles à angle rangés en peignes : les paliers d'une rangée sont étagés juste sous elle.
    pub combed: bool,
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
    /// Une position n'est pas un nombre fini, ou est hors du plan.
    InvalidPosition(ObjectId),
    /// Le tracé d'un câble dépasse les bornes, ou contient un nombre illisible.
    InvalidRoute(ObjectId),
    /// Un agrégat n'a pas d'équipement, pas d'interface, ou en a trop.
    InvalidAggregate(ObjectId),
}

impl ModelError {
    /// Code stable, à traduire par l'interface.
    pub fn code(&self) -> &'static str {
        match self {
            Self::DuplicateId(_) => "MDL-001",
            Self::MissingDevice { .. } => "MDL-002",
            Self::InvalidPosition(_) => "MDL-003",
            Self::InvalidRoute(_) => "MDL-004",
            Self::InvalidAggregate(_) => "MDL-005",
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
            Self::InvalidRoute(id) => write!(f, "{} : tracé illisible pour {id}", self.code()),
            Self::InvalidAggregate(id) => write!(
                f,
                "{} : agrégat {id} sans équipement ou sans interface",
                self.code()
            ),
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
    aggregates: Vec<Aggregate>,
    cabling: Cabling,
    index: HashMap<ObjectId, usize>,
}

impl Document {
    /// Vérifie les objets, puis crée le document : câbles droits, aucun agrégat.
    ///
    /// # Errors
    /// Un identifiant en double, un câble sans équipement, une position ou un tracé hors des bornes.
    pub fn new(title: impl Into<String>, devices: Vec<Device>, links: Vec<Link>) -> Result<Self, ModelError> {
        let mut index = HashMap::with_capacity(devices.len());
        for (rank, device) in devices.iter().enumerate() {
            if !device.position.is_valid() {
                return Err(ModelError::InvalidPosition(device.id.clone()));
            }
            if index.insert(device.id.clone(), rank).is_some() {
                return Err(ModelError::DuplicateId(device.id.clone()));
            }
        }
        let mut seen = HashSet::with_capacity(links.len());
        for link in &links {
            if index.contains_key(&link.id) || !seen.insert(link.id.clone()) {
                return Err(ModelError::DuplicateId(link.id.clone()));
            }
            if !link.is_valid() {
                return Err(ModelError::InvalidRoute(link.id.clone()));
            }
            for device in [&link.a.device, &link.b.device] {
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
            aggregates: Vec::new(),
            cabling: Cabling::default(),
            index,
        })
    }

    /// Le même document, avec ces agrégats.
    ///
    /// # Errors
    /// Un identifiant en double, un équipement absent, aucune interface ou plus de [`MAX_MEMBERS`].
    pub fn with_aggregates(mut self, aggregates: Vec<Aggregate>) -> Result<Self, ModelError> {
        let mut seen: HashSet<&ObjectId> = self.links.iter().map(|link| &link.id).collect();
        for aggregate in &aggregates {
            if self.index.contains_key(&aggregate.id) || !seen.insert(&aggregate.id) {
                return Err(ModelError::DuplicateId(aggregate.id.clone()));
            }
            if !self.index.contains_key(&aggregate.device)
                || !(1..=MAX_MEMBERS).contains(&aggregate.members.len())
            {
                return Err(ModelError::InvalidAggregate(aggregate.id.clone()));
            }
        }
        self.aggregates = aggregates;
        Ok(self)
    }

    /// Le même document, avec ce réglage des câbles.
    #[must_use]
    pub fn with_cabling(mut self, cabling: Cabling) -> Self {
        self.cabling = cabling;
        self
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

    /// Les agrégats, dans l'ordre du document.
    pub fn aggregates(&self) -> &[Aggregate] {
        &self.aggregates
    }

    /// Comment les câbles sont tracés.
    pub fn cabling(&self) -> Cabling {
        self.cabling
    }

    /// Un équipement par son identifiant.
    pub fn device(&self, id: &ObjectId) -> Option<&Device> {
        self.rank(id).and_then(|rank| self.devices.get(rank))
    }

    /// La place d'un équipement dans [`Document::devices`].
    pub fn rank(&self, id: &ObjectId) -> Option<usize> {
        self.index.get(id).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(id: &str) -> Device {
        Device::new(ObjectId::new(id), "switch", id, Position::default())
    }

    fn link(id: &str, a: &str, b: &str) -> Link {
        Link::new(
            ObjectId::new(id),
            ObjectId::new(a),
            ObjectId::new(b),
            Medium::Copper,
        )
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
    fn une_position_hors_du_plan_est_refusee() {
        for x in [f64::NAN, f64::INFINITY, -1.0e300, MAX_COORDINATE + 1.0] {
            let mut broken = device("a");
            broken.position.x = x;
            let error = Document::new("Essai", vec![broken], vec![]).unwrap_err();
            assert_eq!(error.code(), "MDL-003", "{x}");
        }
    }

    #[test]
    fn un_trace_hors_des_bornes_est_refuse() {
        let far = Position { x: 0.0, y: f64::NAN };
        let breaks: [fn(&mut Link, Position); 6] = [
            |link, _| link.waypoints = vec![Position::default(); MAX_WAYPOINTS + 1],
            |link, far| link.waypoints = vec![far],
            |link, _| link.bend = Some(MAX_BEND + 1.0),
            |link, _| link.bend = Some(f64::NAN),
            |link, _| link.landing = Some(Landing::Vertical(f64::NEG_INFINITY)),
            |link, _| link.landing = Some(Landing::Horizontal(f64::NAN)),
        ];
        for (rank, spoil) in breaks.into_iter().enumerate() {
            let mut broken = link("l", "a", "b");
            spoil(&mut broken, far);
            let error = Document::new("Essai", vec![device("a"), device("b")], vec![broken]).unwrap_err();
            assert_eq!(error.code(), "MDL-004", "cas {rank}");
        }
    }

    #[test]
    fn un_agregat_a_un_equipement_et_des_interfaces() {
        let document =
            Document::new("Essai", vec![device("a"), device("b")], vec![link("l", "a", "b")]).unwrap();
        let aggregate = |id: &str, device: &str, count: usize| Aggregate {
            id: ObjectId::new(id),
            device: ObjectId::new(device),
            members: (0..count).map(|rank| ObjectId::new(format!("i{rank}"))).collect(),
        };
        let code = |aggregates| document.clone().with_aggregates(aggregates).unwrap_err().code();
        assert!(
            document
                .clone()
                .with_aggregates(vec![aggregate("p", "a", 2)])
                .is_ok()
        );
        assert_eq!(code(vec![aggregate("p", "z", 2)]), "MDL-005");
        assert_eq!(code(vec![aggregate("p", "a", 0)]), "MDL-005");
        assert_eq!(code(vec![aggregate("p", "a", MAX_MEMBERS + 1)]), "MDL-005");
        assert_eq!(
            code(vec![aggregate("p", "a", 1), aggregate("p", "b", 1)]),
            "MDL-001"
        );
        assert_eq!(code(vec![aggregate("l", "a", 1)]), "MDL-001");
    }
}
