//! Le document : des équipements posés sur un plan, et les câbles qui les relient.
//!
//! Ce crate ne connaît ni fichier, ni dessin, ni interface.

mod areas;
mod beyond;
mod details;
mod notes;
mod pages;
mod patch;
mod ports;
mod relations;
mod size;
mod text;

pub use areas::{Area, AreaKind, AreaShape, Extent, MAX_AREA_NAME, MAX_SIDE, MIN_SIDE};
pub use beyond::{Beyond, Lead};
pub use details::{
    Cited, Criticality, Detail, DetailMut, DeviceDetails, Ignored, Lacp, LinkDetails, MAX_CITED, MAX_DETAIL,
    MAX_IGNORED, MAX_LENGTH, MAX_LONG_DETAIL, MAX_PORT_ADDRESSES, MAX_PROPERTIES, MAX_PROPERTY_NAME,
    MAX_RULE, MAX_STACK, MAX_SUBNETS, MAX_TAG, MAX_TAGS, MAX_USAGE, Member, PortDetails, Property, USAGES,
    View, VlanDetails, noted,
};
pub use notes::{ImageKind, ImageName, MAX_ANGLE, MAX_NOTE, NOTE_WIDTH, Note, NoteKind};
pub use pages::{MAX_PAGE_NAME, MAX_PAGES, MAX_PRESENCES, MAX_TRACES, Page, Presence, Trace};
pub use patch::{Change, Patch, Settings};
pub use ports::{
    Color, Interface, LabelSettings, MAX_ALL_INTERFACES, MAX_INTERFACES, MAX_SHORT_TEXT, MAX_VLAN_RANGES,
    MAX_VLANS, PortKind, PortMode, PortNature, PortRole, PortVlans, Speed, Vlan, VlanId, VlanLabels,
    VlanList,
};
pub use relations::{Course, MAX_RELATION_NAME, Relation, RelationKind, Status};
pub use text::{fold, many_lines, one_line, pasted, shorten};

use details::Checked;
use pages::Recalled;
use ports::is_short;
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

    /// Vrai pour un texte de 1 à [`MAX_ID`] octets, sans caractère de contrôle. Un document n'en accepte pas d'autre.
    pub fn is_valid(&self) -> bool {
        (1..=MAX_ID).contains(&self.0.len()) && !self.0.chars().any(char::is_control)
    }
}

/// Une table rangée par identifiants se lit aussi avec leur texte.
impl std::borrow::Borrow<str> for ObjectId {
    fn borrow(&self) -> &str {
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

/// Caractères du nom d'un équipement, au plus. C'est la seule limite : lecture, collage et saisie s'y tiennent.
pub const MAX_NAME: usize = 120;

/// Octets d'un identifiant, au plus.
pub const MAX_ID: usize = 64;
/// Caractères de la clé d'un type d'équipement, au plus.
pub const MAX_KIND: usize = 64;
/// Caractères du titre, au plus.
pub const MAX_TITLE: usize = 200;
/// Octets d'un document écrit, au plus : voir [`Document::size`].
pub const MAX_SIZE: usize = 64 * 1024 * 1024;

/// Un équipement. Sa position est celle de son centre.
///
/// Il n'existe qu'une fois, même dessiné sur plusieurs pages : ses réglages sont les mêmes partout. Voir [`Page`].
#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    /// Identifiant unique dans le document.
    pub id: ObjectId,
    /// Clé du type dans le catalogue, par exemple `switch`. Elle peut être inconnue.
    pub kind: Arc<str>,
    /// Nom affiché, [`MAX_NAME`] caractères au plus.
    pub name: String,
    /// Sa page ; `None` : la première. Une page qui n'est pas dans le document est refusée.
    pub page: Option<ObjectId>,
    /// Centre de l'équipement, sur sa page.
    pub position: Position,
    /// Ses places sur d'autres pages, une par page au plus.
    pub elsewhere: Vec<Presence>,
    /// Taille de son dessin. Le nom garde la sienne.
    pub size: DeviceSize,
    /// Son adresse de gestion, telle qu'elle a été écrite.
    pub address: Option<String>,
    /// Ses interfaces, [`MAX_INTERFACES`] au plus.
    pub interfaces: Vec<Interface>,
    /// Vrai s'il ne se déplace ni ne se supprime.
    pub locked: bool,
    /// Ce qui porte le même groupe se choisit ensemble : des équipements, des zones et des notes. De la forme d'un identifiant.
    pub group: Option<ObjectId>,
    /// Ce que l'on en note, jamais vide : voir [`noted`].
    pub details: Option<Arc<DeviceDetails>>,
}

impl Device {
    /// Un équipement de taille normale.
    pub fn new(id: ObjectId, kind: impl Into<Arc<str>>, name: impl Into<String>, position: Position) -> Self {
        Self {
            id,
            kind: kind.into(),
            name: name.into(),
            page: None,
            position,
            elsewhere: Vec::new(),
            size: DeviceSize::Normal,
            address: None,
            interfaces: Vec::new(),
            locked: false,
            group: None,
            details: None,
        }
    }

    /// Le champ de ses détails, ou de ceux d'une de ses interfaces, qui sort de ses bornes.
    fn wrong_detail(&self) -> Option<&'static str> {
        let own = self.details.as_ref().and_then(|own| own.wrong_or_empty());
        let mut ports = self.interfaces.iter().filter_map(|port| port.details.as_ref());
        own.or_else(|| ports.find_map(|own| own.wrong_or_empty()))
    }

    /// L'adresse à montrer sous le nom : celle de gestion, sinon la première de ses interfaces.
    pub fn shown_address(&self) -> Option<&str> {
        let own = self.address.as_deref();
        own.or_else(|| self.interfaces.iter().find_map(|port| port.address.as_deref()))
    }

    /// Faux pour une interface sans identifiant à elle, trop d'interfaces ou un texte trop long.
    fn has_valid_interfaces(&self) -> bool {
        let mut seen = HashSet::with_capacity(self.interfaces.len().min(MAX_INTERFACES));
        self.interfaces.len() <= MAX_INTERFACES
            && self.address.as_deref().is_none_or(is_short)
            && self
                .interfaces
                .iter()
                .all(|port| port.is_valid() && port.id.is_valid() && seen.insert(&port.id))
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

/// Équipements d'un document, au plus ; autant de câbles, d'agrégats, de zones, de notes et de relations. C'est la limite de kyfRev.
/// Au-delà, un fichier ne s'ouvre pas : aucune commande ne doit y mener.
pub const MAX_OBJECTS: usize = 20_000;
/// Points de passage d'un document, au plus.
pub const MAX_ALL_WAYPOINTS: usize = 200_000;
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
    /// La page du tracé qui suit ; `None` : la première. Le câble se dessine là où ses deux bouts sont posés, que ce soit sur cette page
    /// ou non.
    pub page: Option<ObjectId>,
    /// Les points par où il passe, du premier bout au second. [`MAX_WAYPOINTS`] au plus.
    pub waypoints: Vec<Position>,
    /// Son palier, s'il a été placé à la main. Il ne compte que sans point de passage.
    pub landing: Option<Landing>,
    /// Écart du milieu d'une courbe à la droite, compté à gauche du premier bout vers le second.
    pub bend: Option<f64>,
    /// Ses tracés sur d'autres pages, un par page au plus, et jamais vide.
    pub elsewhere: Vec<Trace>,
    /// Son débit, s'il est noté ; sinon celui de ses interfaces.
    pub speed: Option<Speed>,
    /// Montre-t-il ses interfaces ? Sans choix à lui, il suit le schéma.
    pub shows_ports: Option<bool>,
    /// Ce que l'on en note, jamais vide : voir [`noted`].
    pub details: Option<Arc<LinkDetails>>,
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
            page: None,
            waypoints: Vec::new(),
            landing: None,
            bend: None,
            elsewhere: Vec::new(),
            speed: None,
            shows_ports: None,
            details: None,
        }
    }

    /// Points de passage de ce câble, toutes pages réunies.
    pub fn waypoint_count(&self) -> usize {
        let others = self.elsewhere.iter().map(|trace| trace.waypoints.len());
        self.waypoints.len() + others.sum::<usize>()
    }
}

/// Vrai pour un tracé dans ses bornes.
fn is_valid_trace(waypoints: &[Position], landing: Option<Landing>, bend: Option<f64>) -> bool {
    waypoints.len() <= MAX_WAYPOINTS
        && waypoints.iter().all(|point| point.is_valid())
        && bend.is_none_or(|bend| bend.abs() <= MAX_BEND)
        && landing
            .is_none_or(|(Landing::Horizontal(place) | Landing::Vertical(place))| place.abs() <= MAX_LANDING)
}

/// Des interfaces d'un équipement réunies en une seule. Un câble qui part de l'une d'elles vaut pour toutes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Aggregate {
    /// Identifiant unique dans le document.
    pub id: ObjectId,
    /// L'équipement.
    pub device: ObjectId,
    /// Son nom, par exemple `Po12`. [`MAX_SHORT_TEXT`] caractères au plus.
    pub name: String,
    /// Ses interfaces : au moins une, [`MAX_MEMBERS`] au plus.
    pub members: Vec<ObjectId>,
    /// Ses VLAN. Ils remplacent ceux de ses interfaces, même s'il n'en a pas.
    pub vlans: Option<PortVlans>,
    /// Comment il se négocie ; `None` : ce n'est pas dit.
    pub lacp: Option<Lacp>,
}

impl Aggregate {
    /// Un agrégat sans réglage de VLAN.
    pub fn new(id: ObjectId, device: ObjectId, name: impl Into<String>, members: Vec<ObjectId>) -> Self {
        Self {
            id,
            device,
            name: name.into(),
            members,
            vlans: None,
            lacp: None,
        }
    }
}

/// Comment les câbles d'un schéma sont tracés.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cabling {
    /// Forme d'un câble qui n'a pas la sienne.
    pub shape: CableShape,
    /// Câbles à angle rangés en peignes : les paliers d'une rangée sont étagés juste sous elle.
    pub combed: bool,
}

/// Ce qui se compte dans un document.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Counted {
    /// Des équipements.
    Devices,
    /// Des câbles.
    Links,
    /// Des agrégats.
    Aggregates,
    /// Des interfaces : tous équipements réunis, ou dans un seul si la borne est la sienne.
    Interfaces,
    /// Des points de passage, toutes pages réunies : ceux des câbles et des relations.
    Waypoints,
    /// Des pages.
    Pages,
    /// Des places d'équipements, toutes pages réunies.
    Presences,
    /// Des tracés de câbles hors de leur propre page.
    Traces,
    /// Des zones.
    Areas,
    /// Des notes.
    Notes,
    /// Des relations.
    Relations,
}

impl Counted {
    /// Combien un document peut en avoir.
    pub const fn most(self) -> usize {
        match self {
            Self::Devices | Self::Links | Self::Aggregates | Self::Areas | Self::Notes | Self::Relations => {
                MAX_OBJECTS
            }
            Self::Interfaces => MAX_ALL_INTERFACES,
            Self::Waypoints => MAX_ALL_WAYPOINTS,
            Self::Pages => MAX_PAGES,
            Self::Presences => MAX_PRESENCES,
            Self::Traces => MAX_TRACES,
        }
    }

    fn allows(self, count: usize) -> Result<(), ModelError> {
        if count > self.most() {
            return Err(ModelError::TooMany(self));
        }
        Ok(())
    }
}

impl fmt::Display for Counted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Devices => "équipements",
            Self::Links => "câbles",
            Self::Aggregates => "agrégats",
            Self::Interfaces => "interfaces",
            Self::Waypoints => "points de passage",
            Self::Pages => "pages",
            Self::Presences => "places d'équipements, toutes pages réunies",
            Self::Traces => "tracés de câbles sur d'autres pages",
            Self::Areas => "zones",
            Self::Notes => "notes",
            Self::Relations => "relations",
        })
    }
}

/// Pourquoi un document est refusé.
#[derive(Clone, Debug, PartialEq)]
pub enum ModelError {
    /// Deux objets portent le même identifiant.
    DuplicateId(ObjectId),
    /// Un câble ou une relation mène à un équipement absent.
    MissingDevice {
        /// Le câble ou la relation.
        link: ObjectId,
        /// L'équipement introuvable.
        device: ObjectId,
    },
    /// Une position n'est pas un nombre fini, ou est hors du plan.
    InvalidPosition(ObjectId),
    /// Le tracé d'un câble ou d'une relation dépasse les bornes, ou contient un nombre illisible.
    InvalidRoute(ObjectId),
    /// Un agrégat n'a pas d'équipement, pas d'interface, ou en a trop.
    InvalidAggregate(ObjectId),
    /// Les interfaces de cet équipement sont trop nombreuses, en double, ou un de leurs textes est trop long.
    InvalidInterfaces(ObjectId),
    /// Trop de VLAN, ou un nom trop long.
    InvalidVlans,
    /// Une différence n'est pas faite pour ce document : cet objet n'y est pas, à ce rang et tel quel.
    PatchMismatch(ObjectId),
    /// Le nom de cet équipement dépasse [`MAX_NAME`].
    InvalidName(ObjectId),
    /// Trop d'objets de cette sorte.
    TooMany(Counted),
    /// Un identifiant vide, de plus de [`MAX_ID`] octets, ou avec un caractère de contrôle.
    InvalidId(ObjectId),
    /// Le type de cet équipement dépasse [`MAX_KIND`].
    InvalidKind(ObjectId),
    /// Le titre dépasse [`MAX_TITLE`].
    InvalidTitle,
    /// Une fois écrit, le document dépasserait [`MAX_SIZE`].
    TooLarge,
    /// Un objet cite une page absente.
    MissingPage {
        /// L'objet.
        object: ObjectId,
        /// La page introuvable.
        page: ObjectId,
    },
    /// Le nom de cette page dépasse [`MAX_PAGE_NAME`].
    InvalidPageName(ObjectId),
    /// Cet équipement ou ce câble est deux fois sur la même page, ou un des tracés de ce câble est vide.
    InvalidPresence(ObjectId),
    /// Le nom de cette zone dépasse [`MAX_AREA_NAME`], ou un de ses côtés sort de ses bornes.
    InvalidArea(ObjectId),
    /// Le texte de cette note dépasse [`MAX_NOTE`], ou un de ses côtés ou son angle sort de ses bornes.
    InvalidNote(ObjectId),
    /// Le nom de cette relation dépasse [`MAX_RELATION_NAME`].
    InvalidRelation(ObjectId),
    /// Le groupe de cet objet n'a pas la forme d'un identifiant.
    InvalidGroup(ObjectId),
    /// Ce que l'on note de cet objet sort de ses bornes, ou ne dit rien.
    InvalidDetails {
        /// L'équipement, même pour une de ses interfaces, le câble ou le VLAN ; `document` pour le schéma lui-même.
        object: ObjectId,
        /// Le champ, tel qu'un fichier le nomme.
        field: &'static str,
    },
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
            Self::InvalidInterfaces(_) => "MDL-006",
            Self::InvalidVlans => "MDL-007",
            Self::PatchMismatch(_) => "MDL-008",
            Self::InvalidName(_) => "MDL-009",
            Self::TooMany(_) => "MDL-010",
            Self::InvalidId(_) => "MDL-011",
            Self::InvalidKind(_) => "MDL-012",
            Self::InvalidTitle => "MDL-013",
            Self::TooLarge => "MDL-014",
            Self::MissingPage { .. } => "MDL-015",
            Self::InvalidPageName(_) => "MDL-016",
            Self::InvalidPresence(_) => "MDL-017",
            Self::InvalidArea(_) => "MDL-018",
            Self::InvalidNote(_) => "MDL-019",
            Self::InvalidRelation(_) => "MDL-020",
            Self::InvalidGroup(_) => "MDL-021",
            Self::InvalidDetails { .. } => "MDL-022",
        }
    }
}

impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Un identifiant vient d'un fichier : coupé, et sans signe qui retournerait le message.
        let plain = |id: &ObjectId| shorten(id.as_str(), MAX_ID).0;
        write!(f, "{} : ", self.code())?;
        match self {
            Self::DuplicateId(id) => write!(f, "identifiant en double, {}", plain(id)),
            Self::MissingDevice { link, device } => {
                write!(f, "{} mène à {}, absent", plain(link), plain(device))
            }
            Self::InvalidPosition(id) => write!(f, "position illisible pour {}", plain(id)),
            Self::InvalidRoute(id) => write!(f, "tracé illisible pour {}", plain(id)),
            Self::InvalidAggregate(id) => {
                write!(f, "agrégat {} sans équipement ou sans interface", plain(id))
            }
            Self::InvalidInterfaces(id) => write!(
                f,
                "interfaces de {} en double, trop nombreuses ou trop longues",
                plain(id)
            ),
            Self::InvalidVlans => f.write_str("VLAN trop nombreux ou trop longs"),
            Self::PatchMismatch(id) => write!(f, "{} n'est pas celui de la différence", plain(id)),
            Self::InvalidName(id) => write!(f, "nom trop long pour {}", plain(id)),
            Self::TooMany(counted) => write!(f, "plus de {} {counted}", counted.most()),
            Self::InvalidId(id) => {
                write!(f, "identifiant vide, trop long ou illisible, « {} »", plain(id))
            }
            Self::InvalidKind(id) => write!(f, "type trop long pour {}", plain(id)),
            Self::InvalidTitle => f.write_str("titre trop long"),
            Self::TooLarge => write!(f, "plus de {} Mo une fois enregistré", MAX_SIZE / 1024 / 1024),
            Self::MissingPage { object, page } => {
                let (object, page) = (plain(object), plain(page));
                write!(f, "{object} est sur la page « {page} », absente")
            }
            Self::InvalidPageName(id) => write!(f, "nom trop long pour la page {}", plain(id)),
            Self::InvalidPresence(id) => {
                write!(
                    f,
                    "{} est deux fois sur la même page, ou y a un tracé vide",
                    plain(id)
                )
            }
            Self::InvalidArea(id) => {
                write!(
                    f,
                    "zone {} au nom trop long, ou trop petite ou trop grande",
                    plain(id)
                )
            }
            Self::InvalidNote(id) => {
                write!(
                    f,
                    "note {} au texte trop long, ou aux mesures hors des bornes",
                    plain(id)
                )
            }
            Self::InvalidRelation(id) => write!(f, "nom trop long pour la relation {}", plain(id)),
            Self::InvalidGroup(id) => {
                write!(f, "groupe vide, trop long ou illisible pour {}", plain(id))
            }
            Self::InvalidDetails { object, field } => {
                write!(f, "« {field} » hors de ses bornes pour {}", plain(object))
            }
        }
    }
}

impl std::error::Error for ModelError {}

/// Une interface citée mais absente. Un vieux fichier peut en avoir : il s'ouvre, et le texte manque au bout du câble.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Dangling {
    /// Le câble ou l'agrégat qui la cite.
    pub from: ObjectId,
    /// L'équipement où elle devrait être.
    pub device: ObjectId,
    /// L'interface absente.
    pub interface: ObjectId,
}

/// Un schéma entier, avec toutes ses pages. Il ne se construit que par [`Document::new`] et [`Document::paged`], donc il est toujours
/// cohérent.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Document {
    title: String,
    pages: Vec<Page>,
    /// Le rang de chaque page.
    page_index: HashMap<ObjectId, usize>,
    devices: Vec<Device>,
    links: Vec<Link>,
    aggregates: Vec<Aggregate>,
    cabling: Cabling,
    vlans: Vec<Vlan>,
    labels: LabelSettings,
    areas: Vec<Area>,
    notes: Vec<Note>,
    relations: Vec<Relation>,
    description: String,
    view: View,
    ignored: Vec<Ignored>,
    /// Ce que montre des autres celui d'une page : voir [`Document::on_page`].
    beyond: Option<Arc<Beyond>>,
    index: HashMap<ObjectId, usize>,
    sizes: Sizes,
}

/// Ce que prend chaque partie d'un document une fois écrite. Compté à la construction, avec les autres contrôles.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Sizes {
    /// Le titre, les pages, les équipements et les câbles.
    objects: usize,
    aggregates: usize,
    vlans: usize,
    areas: usize,
    notes: usize,
    relations: usize,
    description: usize,
    ignored: usize,
}

/// Une liste dont les identifiants se contrôlent quand on la remplace.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Listed {
    Aggregates,
    Vlans,
    Areas,
    Notes,
    Relations,
}

/// Vrai pour un texte de `max` caractères au plus.
fn is_within(text: &str, max: usize) -> bool {
    text.len() <= max || text.chars().nth(max).is_none()
}

fn has_valid_id(id: &ObjectId) -> Result<(), ModelError> {
    if id.is_valid() {
        Ok(())
    } else {
        Err(ModelError::InvalidId(id.clone()))
    }
}

/// Refuse un champ hors de ses bornes.
fn has_valid_details(object: &ObjectId, wrong: Option<&'static str>) -> Result<(), ModelError> {
    match wrong {
        Some(field) => Err(ModelError::InvalidDetails {
            object: object.clone(),
            field,
        }),
        None => Ok(()),
    }
}

/// Un groupe a la forme d'un identifiant.
fn has_valid_group(object: &ObjectId, group: Option<&ObjectId>) -> Result<(), ModelError> {
    if group.is_none_or(ObjectId::is_valid) {
        Ok(())
    } else {
        Err(ModelError::InvalidGroup(object.clone()))
    }
}

impl Document {
    /// Vérifie les objets, puis crée le document : une seule page, câbles droits, aucun agrégat.
    ///
    /// # Errors
    /// Un identifiant en double, un câble sans équipement ; un nombre, un texte, une position, un tracé, des interfaces ou la
    /// taille du tout hors des bornes.
    pub fn new(title: impl Into<String>, devices: Vec<Device>, links: Vec<Link>) -> Result<Self, ModelError> {
        Self::paged(title, Vec::new(), devices, links)
    }

    /// Comme [`Document::new`], avec ces pages.
    ///
    /// # Errors
    /// Les mêmes ; trop de pages, un nom de page trop long, un objet sur une page absente ou deux fois sur la même.
    pub fn paged(
        title: impl Into<String>,
        pages: Vec<Page>,
        devices: Vec<Device>,
        links: Vec<Link>,
    ) -> Result<Self, ModelError> {
        let title = title.into();
        if !is_within(&title, MAX_TITLE) {
            return Err(ModelError::InvalidTitle);
        }
        Counted::Pages.allows(pages.len())?;
        let others = devices.iter().map(|device| device.elsewhere.len());
        Counted::Presences.allows(devices.len() + others.sum::<usize>())?;
        Counted::Traces.allows(links.iter().map(|link| link.elsewhere.len()).sum())?;
        let page_index = pages::index(&pages)?;
        let has_pages = pages.len() > 1;
        // Un fichier de plusieurs pages écrit la sienne à chaque objet, même à celui qui n'en dit rien ici.
        let unsaid = pages.first().filter(|_| has_pages);
        let unsaid = size::own_page(unsaid.map(|page| &page.id));
        let mut recalled = Recalled::default();
        Counted::Devices.allows(devices.len())?;
        Counted::Links.allows(links.len())?;
        Counted::Interfaces.allows(devices.iter().map(|device| device.interfaces.len()).sum())?;
        Counted::Waypoints.allows(links.iter().map(Link::waypoint_count).sum())?;
        let mut size = size::text(&title) + size::pages(&pages);
        let mut index = HashMap::with_capacity(devices.len());
        for (rank, device) in devices.iter().enumerate() {
            has_valid_id(&device.id)?;
            if !device.position.is_valid() {
                return Err(ModelError::InvalidPosition(device.id.clone()));
            }
            if !is_within(&device.name, MAX_NAME) {
                return Err(ModelError::InvalidName(device.id.clone()));
            }
            if !is_within(&device.kind, MAX_KIND) {
                return Err(ModelError::InvalidKind(device.id.clone()));
            }
            if !device.has_valid_interfaces() {
                return Err(ModelError::InvalidInterfaces(device.id.clone()));
            }
            has_valid_group(&device.id, device.group.as_ref())?;
            has_valid_details(&device.id, device.wrong_detail())?;
            let own = pages::of_device(&page_index, device)?;
            if has_pages {
                recalled.device(own);
            }
            if page_index.contains_key(&device.id) || index.insert(device.id.clone(), rank).is_some() {
                return Err(ModelError::DuplicateId(device.id.clone()));
            }
            size += size::device(device) + if device.page.is_none() { unsaid } else { 0 };
        }
        let mut seen = HashSet::with_capacity(links.len());
        for link in &links {
            let ends = [&link.a.interface, &link.b.interface];
            for id in ends.into_iter().flatten().chain([&link.id]) {
                has_valid_id(id)?;
            }
            let is_known = index.contains_key(&link.id) || page_index.contains_key(&link.id);
            if is_known || !seen.insert(link.id.clone()) {
                return Err(ModelError::DuplicateId(link.id.clone()));
            }
            if !is_valid_trace(&link.waypoints, link.landing, link.bend) {
                return Err(ModelError::InvalidRoute(link.id.clone()));
            }
            let details = link.details.as_ref();
            has_valid_details(&link.id, details.and_then(|own| own.wrong_or_empty()))?;
            let mut ends = [0; 2];
            for (end, device) in ends.iter_mut().zip([&link.a.device, &link.b.device]) {
                *end = *index.get(device).ok_or_else(|| ModelError::MissingDevice {
                    link: link.id.clone(),
                    device: device.clone(),
                })?;
            }
            let traced = pages::of_link(&page_index, link)?;
            if has_pages {
                recalled.link(ends, &traced);
            }
            size += size::link(link) + if link.page.is_none() { unsaid } else { 0 };
        }
        size += recalled.size(&pages);
        let document = Self {
            title,
            pages,
            page_index,
            devices,
            links,
            aggregates: Vec::new(),
            cabling: Cabling::default(),
            vlans: Vec::new(),
            labels: LabelSettings::default(),
            areas: Vec::new(),
            notes: Vec::new(),
            relations: Vec::new(),
            description: String::new(),
            view: View::default(),
            ignored: Vec::new(),
            beyond: None,
            index,
            sizes: Sizes {
                objects: size,
                ..Sizes::default()
            },
        };
        document.within_size()
    }

    /// Le même, s'il n'est pas trop gros.
    fn within_size(self) -> Result<Self, ModelError> {
        if self.size() > MAX_SIZE {
            return Err(ModelError::TooLarge);
        }
        Ok(self)
    }

    /// Ce que le document prend une fois écrit dans un fichier, en octets : jamais moins que la réalité, un peu plus en général.
    /// Au-delà de [`MAX_SIZE`], il ne peut pas exister : tout schéma ouvert s'enregistre et se rouvre donc.
    pub fn size(&self) -> usize {
        let Sizes {
            objects,
            aggregates,
            vlans,
            areas,
            notes,
            relations,
            description,
            ignored,
        } = self.sizes;
        let about = size::view(self.view) + description + ignored;
        size::FRAME + objects + aggregates + vlans + areas + notes + relations + about
    }

    /// Refuse une page absente.
    fn has_page(&self, object: &ObjectId, page: Option<&ObjectId>) -> Result<(), ModelError> {
        match page {
            Some(page) if !self.page_index.contains_key(page) => Err(ModelError::MissingPage {
                object: object.clone(),
                page: page.clone(),
            }),
            _ => Ok(()),
        }
    }

    /// Refuse un identifiant déjà porté par un autre objet du document, ou deux fois dans `new`, qui remplace la liste `own`.
    fn has_new_ids<'a>(
        &'a self,
        new: impl Iterator<Item = &'a ObjectId>,
        own: Listed,
    ) -> Result<(), ModelError> {
        let mut seen: HashSet<&ObjectId> = HashSet::new();
        for id in new {
            has_valid_id(id)?;
            let is_known = self.index.contains_key(id) || self.page_index.contains_key(id);
            if is_known || !seen.insert(id) {
                return Err(ModelError::DuplicateId(id.clone()));
            }
        }
        if seen.is_empty() {
            return Ok(());
        }
        let links = self.links.iter().map(|link| &link.id);
        let aggregates = self.aggregates.iter().map(|aggregate| &aggregate.id);
        let vlans = self.vlans.iter().map(|vlan| &vlan.id);
        let areas = self.areas.iter().map(|area| &area.id);
        let notes = self.notes.iter().map(|note| &note.id);
        let relations = self.relations.iter().map(|relation| &relation.id);
        let mut others = links
            .chain(aggregates.filter(|_| own != Listed::Aggregates))
            .chain(vlans.filter(|_| own != Listed::Vlans))
            .chain(areas.filter(|_| own != Listed::Areas))
            .chain(notes.filter(|_| own != Listed::Notes))
            .chain(relations.filter(|_| own != Listed::Relations));
        match others.find(|id| seen.contains(*id)) {
            Some(id) => Err(ModelError::DuplicateId(id.clone())),
            None => Ok(()),
        }
    }

    /// Le même document, avec ces agrégats.
    ///
    /// # Errors
    /// Trop d'agrégats, un identifiant en double, un équipement absent, un nom trop long, aucune interface ou plus de
    /// [`MAX_MEMBERS`] ; ou un document trop gros.
    pub fn with_aggregates(mut self, aggregates: Vec<Aggregate>) -> Result<Self, ModelError> {
        Counted::Aggregates.allows(aggregates.len())?;
        let ids = aggregates.iter().map(|aggregate| &aggregate.id);
        self.has_new_ids(ids, Listed::Aggregates)?;
        for aggregate in &aggregates {
            if !self.index.contains_key(&aggregate.device)
                || !(1..=MAX_MEMBERS).contains(&aggregate.members.len())
                || !is_short(&aggregate.name)
            {
                return Err(ModelError::InvalidAggregate(aggregate.id.clone()));
            }
            aggregate.members.iter().try_for_each(has_valid_id)?;
        }
        self.sizes.aggregates = aggregates.iter().map(size::aggregate).sum();
        self.aggregates = aggregates;
        self.within_size()
    }

    /// Le même document, avec ce réglage des câbles.
    #[must_use]
    pub fn with_cabling(mut self, cabling: Cabling) -> Self {
        self.cabling = cabling;
        self
    }

    /// Le même document, avec ces VLAN.
    ///
    /// # Errors
    /// Plus de [`MAX_VLANS`], un identifiant en double, un nom de plus de [`MAX_SHORT_TEXT`] caractères, des détails hors de leurs bornes ;
    /// ou un document trop gros.
    pub fn with_vlans(mut self, vlans: Vec<Vlan>) -> Result<Self, ModelError> {
        if vlans.len() > MAX_VLANS || !vlans.iter().all(|vlan| is_short(&vlan.name)) {
            return Err(ModelError::InvalidVlans);
        }
        for vlan in &vlans {
            let details = vlan.details.as_ref();
            has_valid_details(&vlan.id, details.and_then(|own| own.wrong_or_empty()))?;
        }
        self.has_new_ids(vlans.iter().map(|vlan| &vlan.id), Listed::Vlans)?;
        self.sizes.vlans = vlans.iter().map(size::vlan).sum();
        self.vlans = vlans;
        self.within_size()
    }

    /// Le même document, avec ce choix de ce qui s'écrit sur le plan.
    #[must_use]
    pub fn with_labels(mut self, labels: LabelSettings) -> Self {
        self.labels = labels;
        self
    }

    /// Le même document, avec cette description.
    ///
    /// # Errors
    /// Plus de [`MAX_LONG_DETAIL`] caractères, ou un document trop gros.
    pub fn with_description(mut self, description: impl Into<String>) -> Result<Self, ModelError> {
        let description = description.into();
        let wrong = (!is_within(&description, MAX_LONG_DETAIL)).then_some("description");
        has_valid_details(&ObjectId::new("document"), wrong)?;
        self.sizes.description = size::description(&description);
        self.description = description;
        self.within_size()
    }

    /// Le même document, vu ainsi.
    #[must_use]
    pub fn with_view(mut self, view: View) -> Self {
        self.view = view;
        self
    }

    /// Le même document, avec ces points de la revue à ne plus montrer. Ce dont ils parlent peut manquer.
    ///
    /// # Errors
    /// Plus de [`MAX_IGNORED`], une règle vide ou trop longue, trop d'objets ou un identifiant illisible ; ou un document trop gros.
    pub fn with_ignored(mut self, ignored: Vec<Ignored>) -> Result<Self, ModelError> {
        let is_valid = ignored.len() <= MAX_IGNORED && ignored.iter().all(Ignored::is_valid);
        has_valid_details(&ObjectId::new("document"), (!is_valid).then_some("reviewIgnored"))?;
        self.sizes.ignored = size::lines("reviewIgnored", &ignored, size::ignored);
        self.ignored = ignored;
        self.within_size()
    }

    /// Ce que le schéma dit de lui-même.
    pub fn description(&self) -> &str {
        &self.description
    }

    /// Comment il se regarde.
    pub fn view(&self) -> View {
        self.view
    }

    /// Les points de la revue à ne plus montrer.
    pub fn ignored(&self) -> &[Ignored] {
        &self.ignored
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

    /// Les VLAN déclarés, dans l'ordre du document.
    pub fn vlans(&self) -> &[Vlan] {
        &self.vlans
    }

    /// Ce qui s'écrit sur le plan.
    pub fn labels(&self) -> LabelSettings {
        self.labels
    }

    /// Un équipement par son identifiant.
    pub fn device(&self, id: &ObjectId) -> Option<&Device> {
        self.rank(id).and_then(|rank| self.devices.get(rank))
    }

    /// La place d'un équipement dans [`Document::devices`].
    pub fn rank(&self, id: &ObjectId) -> Option<usize> {
        self.index.get(id).copied()
    }

    /// Les interfaces que des câbles ou des agrégats citent, et que leur équipement n'a pas. Une commande n'en ajoute jamais.
    pub fn dangling(&self) -> Vec<Dangling> {
        let known: HashSet<(&ObjectId, &ObjectId)> = self
            .devices
            .iter()
            .flat_map(|device| device.interfaces.iter().map(|port| (&device.id, &port.id)))
            .collect();
        let ends = self.links.iter().flat_map(|link| {
            let ends = [&link.a, &link.b].into_iter();
            ends.filter_map(|end| Some((&link.id, &end.device, end.interface.as_ref()?)))
        });
        let members = self.aggregates.iter().flat_map(|aggregate| {
            let members = aggregate.members.iter();
            members.map(|member| (&aggregate.id, &aggregate.device, member))
        });
        ends.chain(members)
            .filter(|(_, device, interface)| !known.contains(&(*device, *interface)))
            .map(|(from, device, interface)| Dangling {
                from: from.clone(),
                device: device.clone(),
                interface: interface.clone(),
            })
            .collect()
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
            name: "Po1".to_owned(),
            vlans: None,
            members: (0..count).map(|rank| ObjectId::new(format!("i{rank}"))).collect(),
            lacp: None,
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
        let mut long = aggregate("p", "a", 1);
        long.name = "x".repeat(MAX_SHORT_TEXT + 1);
        assert_eq!(code(vec![long]), "MDL-005");
    }

    #[test]
    fn un_nom_trop_long_est_refuse() {
        let named = |count: usize| {
            let mut device = device("a");
            device.name = "é".repeat(count);
            Document::new("Essai", vec![device], vec![])
        };
        assert!(named(MAX_NAME).is_ok());
        assert_eq!(named(MAX_NAME + 1).unwrap_err().code(), "MDL-009");
    }

    #[test]
    fn les_interfaces_absentes_sont_dites() {
        let mut a = device("a");
        a.interfaces = vec![Interface::new(ObjectId::new("i1"), "1")];
        let mut cable = link("l", "a", "b");
        cable.a.interface = Some(ObjectId::new("i1"));
        // Du même nom, mais sur l'autre équipement.
        cable.b.interface = Some(ObjectId::new("i1"));
        let members = ["i1", "i2"].map(ObjectId::new).to_vec();
        let aggregate = Aggregate::new(ObjectId::new("p"), ObjectId::new("a"), "Po1", members);
        let document = Document::new("Essai", vec![a, device("b")], vec![cable, link("m", "a", "b")])
            .unwrap()
            .with_aggregates(vec![aggregate])
            .unwrap();
        let missing = |from: &str, device: &str, interface: &str| Dangling {
            from: ObjectId::new(from),
            device: ObjectId::new(device),
            interface: ObjectId::new(interface),
        };
        assert_eq!(
            document.dangling(),
            [missing("l", "b", "i1"), missing("p", "a", "i2")]
        );
    }

    #[test]
    fn des_interfaces_hors_des_bornes_sont_refusees() {
        let port = |id: usize| Interface::new(ObjectId::new(format!("i{id}")), "é".repeat(MAX_SHORT_TEXT));
        let with = |interfaces: Vec<Interface>| {
            let device = Device {
                interfaces,
                ..device("a")
            };
            Document::new("Essai", vec![device], vec![])
        };
        assert!(with((0..MAX_INTERFACES).map(port).collect()).is_ok());
        let mut long = port(0);
        long.address = Some("1".repeat(MAX_SHORT_TEXT + 1));
        for wrong in [
            (0..=MAX_INTERFACES).map(port).collect(),
            vec![port(1), port(1)],
            vec![long],
        ] {
            assert_eq!(with(wrong).unwrap_err().code(), "MDL-006");
        }
        // Chaque équipement est dans ses bornes, mais pas le document.
        let devices = (0..=MAX_ALL_INTERFACES / MAX_INTERFACES).map(|rank| Device {
            interfaces: (0..MAX_INTERFACES)
                .map(|id| Interface::new(ObjectId::new(format!("i{id}")), ""))
                .collect(),
            ..device(&format!("d{rank}"))
        });
        let error = Document::new("Essai", devices.collect(), vec![]).unwrap_err();
        assert_eq!(error, ModelError::TooMany(Counted::Interfaces));
    }

    #[test]
    fn les_vlan_sont_bornes() {
        let document = Document::new("Essai", vec![], vec![]).unwrap();
        let vlan = |id: usize, name: &str| Vlan {
            id: ObjectId::new(format!("v{id}")),
            number: VlanId::new(10).unwrap(),
            name: name.to_owned(),
            color: None,
            details: None,
        };
        let with = |vlans| document.clone().with_vlans(vlans);
        let many = |count: usize| with((0..count).map(|id| vlan(id, "Voix")).collect());
        assert_eq!(many(MAX_VLANS).unwrap().vlans().len(), MAX_VLANS);
        assert_eq!(many(MAX_VLANS + 1).unwrap_err().code(), "MDL-007");
        assert_eq!(
            with(vec![vlan(0, &"x".repeat(MAX_SHORT_TEXT + 1))])
                .unwrap_err()
                .code(),
            "MDL-007"
        );
    }

    #[test]
    fn un_vlan_a_son_propre_identifiant() {
        let vlan = |id: &str| Vlan {
            id: ObjectId::new(id),
            number: VlanId::MIN,
            name: String::new(),
            color: None,
            details: None,
        };
        let members = vec![ObjectId::new("i")];
        let aggregate = |id: &str| Aggregate::new(ObjectId::new(id), ObjectId::new("a"), "", members.clone());
        let document =
            Document::new("Essai", vec![device("a"), device("b")], vec![link("l", "a", "b")]).unwrap();
        let document = document.with_aggregates(vec![aggregate("p")]).unwrap();
        for id in ["a", "l", "p", "v"] {
            let error = document
                .clone()
                .with_vlans(vec![vlan("v"), vlan(id)])
                .unwrap_err();
            assert_eq!(error, ModelError::DuplicateId(ObjectId::new(id)));
        }
        // Dans l'autre ordre aussi.
        let document = document.with_vlans(vec![vlan("v")]).unwrap();
        let error = document.with_aggregates(vec![aggregate("v")]).unwrap_err();
        assert_eq!(error.code(), "MDL-001");
    }

    #[test]
    fn un_identifiant_vide_trop_long_ou_illisible_est_refuse() {
        let long = "x".repeat(MAX_ID + 1);
        assert!(Document::new("", vec![device(&long[1..])], vec![]).is_ok());
        for wrong in ["", &long, "a\nb"] {
            let refused = |devices, links| {
                let error = Document::new("Essai", devices, links).unwrap_err();
                assert_eq!(error.code(), "MDL-011", "{wrong:?}");
            };
            refused(vec![device(wrong)], vec![]);
            refused(vec![device("a")], vec![link(wrong, "a", "a")]);
            let mut cable = link("l", "a", "a");
            cable.b.interface = Some(ObjectId::new(wrong));
            refused(vec![device("a")], vec![cable]);
            let mut holder = device("a");
            holder.interfaces = vec![Interface::new(ObjectId::new(wrong), "")];
            let error = Document::new("Essai", vec![holder], vec![]).unwrap_err();
            assert_eq!(error.code(), "MDL-006");
        }
    }

    #[test]
    fn le_document_porte_ses_nombres_et_ses_longueurs() {
        let devices = |count: usize| {
            (0..count)
                .map(|rank| device(&format!("d{rank}")))
                .collect::<Vec<_>>()
        };
        let links = |count: usize, points: usize| {
            let link = |rank| Link {
                waypoints: vec![Position::default(); points],
                ..link(&format!("l{rank}"), "d0", "d0")
            };
            (0..count).map(link).collect::<Vec<_>>()
        };
        let code = |title: &str, devices, links| match Document::new(title, devices, links) {
            Ok(_) => "",
            Err(error) => error.code(),
        };
        assert_eq!(code("", devices(MAX_OBJECTS), links(MAX_OBJECTS, 1)), "");
        assert_eq!(code("", devices(MAX_OBJECTS + 1), vec![]), "MDL-010");
        assert_eq!(code("", devices(1), links(MAX_OBJECTS + 1, 0)), "MDL-010");
        let full = MAX_ALL_WAYPOINTS / MAX_WAYPOINTS;
        assert_eq!(code("", devices(1), links(full, MAX_WAYPOINTS)), "");
        assert_eq!(code("", devices(1), links(full + 1, MAX_WAYPOINTS)), "MDL-010");
        assert_eq!(code(&"é".repeat(MAX_TITLE), vec![], vec![]), "");
        assert_eq!(code(&"é".repeat(MAX_TITLE + 1), vec![], vec![]), "MDL-013");
        let of_kind = |count: usize| Device {
            kind: "é".repeat(count).into(),
            ..device("a")
        };
        assert_eq!(code("", vec![of_kind(MAX_KIND)], vec![]), "");
        assert_eq!(code("", vec![of_kind(MAX_KIND + 1)], vec![]), "MDL-012");

        let document = Document::new("", devices(1), vec![]).unwrap();
        let aggregate = |rank| {
            let members = vec![ObjectId::new("i")];
            Aggregate::new(
                ObjectId::new(format!("p{rank}")),
                ObjectId::new("d0"),
                "",
                members,
            )
        };
        let error = document
            .with_aggregates((0..=MAX_OBJECTS).map(aggregate).collect())
            .unwrap_err();
        assert_eq!(error, ModelError::TooMany(Counted::Aggregates));
    }

    #[test]
    fn un_document_trop_gros_ne_peut_pas_exister() {
        // Des noms aussi longs que possible à écrire.
        let name = "\u{1}".repeat(MAX_SHORT_TEXT);
        let port = |id: usize| Interface::new(ObjectId::new(format!("i{id}")), name.clone());
        let ports: Vec<Interface> = (0..MAX_INTERFACES).map(port).collect();
        let with = |count: usize| {
            let device = |rank: usize| Device {
                interfaces: ports.clone(),
                ..device(&format!("d{rank}"))
            };
            Document::new("Essai", (0..count).map(device).collect(), vec![])
        };
        let one = with(1).unwrap().size();
        let most = MAX_SIZE / one;
        let full = with(most).unwrap();
        assert!(full.size() <= MAX_SIZE);
        assert_eq!(with(most + 1).unwrap_err(), ModelError::TooLarge);
        // Les agrégats comptent aussi.
        let aggregate = |rank: usize| {
            let members = vec![ObjectId::new("i")];
            Aggregate::new(
                ObjectId::new(format!("p{rank}")),
                ObjectId::new("d0"),
                name.clone(),
                members,
            )
        };
        let count = (MAX_SIZE - full.size()) / 480 + 1;
        let error = full
            .with_aggregates((0..count).map(aggregate).collect())
            .unwrap_err();
        assert_eq!(error.code(), "MDL-014");
    }

    #[test]
    fn l_adresse_montree_est_celle_de_gestion_sinon_la_premiere() {
        let mut one = device("a");
        assert_eq!(one.shown_address(), None);
        for (id, address) in [
            ("i1", None),
            ("i2", Some("10.0.20.11/24")),
            ("i3", Some("10.0.30.11/24")),
        ] {
            one.interfaces.push(Interface {
                address: address.map(str::to_owned),
                ..Interface::new(ObjectId::new(id), id)
            });
        }
        assert_eq!(one.shown_address(), Some("10.0.20.11/24"));
        one.address = Some("10.0.99.11/24".to_owned());
        assert_eq!(one.shown_address(), Some("10.0.99.11/24"));
    }
}
