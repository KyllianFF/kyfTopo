//! Lire un schéma de kyfRev, formats 1 à 4.
//!
//! Sont repris : le titre, les équipements (type, nom, place, taille, adresse, interfaces), les câbles (bouts, support,
//! tracé, débit), les agrégats, les VLAN et ce qui s'écrit sur le plan. Le reste est compté dans un [`Report`]. D'un
//! schéma à plusieurs pages, [`read`] ne reprend que la première, sans ce qui y est noté ; [`read_with`] les reprend toutes, avec
//! l'inventaire, les zones et les notes, pour l'import.

mod details;
mod drawn;
mod labels;
mod pages;
mod raw;
mod relations;
mod unread;

use kyf_model::{
    Aggregate, CableShape, Cabling, Device, DeviceSize, Document, End, Interface, LabelSettings, Landing,
    LineStyle, Link, MAX_ALL_INTERFACES, MAX_ALL_WAYPOINTS, MAX_BEND, MAX_ID, MAX_INTERFACES, MAX_KIND,
    MAX_LANDING, MAX_NAME, MAX_OBJECTS, MAX_RELATION_NAME, MAX_SHORT_TEXT, MAX_TITLE, Medium, ModelError,
    ObjectId, PortKind, PortNature, PortVlans, Position, Relation, RelationKind, Vlan,
};
use labels::{Losses, Ports};
use pages::Plan;
pub use pages::read_with;
use raw::{
    Loose, Probe, Raw, RawAggregate, RawAxis, RawDevice, RawEnd, RawLanding, RawLink, RawPoint, RawPoints,
    RawTrace,
};
pub(crate) use relations::KINDS as RELATIONS;
use std::collections::{HashMap, HashSet};
use std::fmt;

/// Taille maximale d'un fichier, en octets.
pub const MAX_BYTES: usize = 32 * 1024 * 1024;
/// Le titre d'un schéma qui n'en a pas, comme dans kyfRev.
pub const DEFAULT_TITLE: &str = "Schéma réseau";
/// Pages d'un schéma, au plus. C'est la limite de kyfRev : un objet n'a pas plus de places ni de tracés.
pub const MAX_PAGES: usize = 200;
/// Plus grande coordonnée, en valeur absolue. C'est la limite de kyfRev, qui y ramène ce qui dépasse.
pub const MAX_COORDINATE: f64 = kyf_model::MAX_COORDINATE;

/// Un schéma lu, et ce qui n'en a pas été repris.
#[derive(Clone, Debug)]
pub struct Import {
    /// Le schéma.
    pub document: Document,
    /// Ce qui manque par rapport au fichier.
    pub report: Report,
}

/// Une sorte de contenu qui n'est pas reprise, ou pas telle quelle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Omission {
    /// Pages après la première.
    Pages,
    /// Équipements d'une autre page que la première.
    DevicesOnOtherPages,
    /// Câbles dont un bout est sur une autre page.
    LinksToOtherPages,
    /// Câbles dont un bout manque, ou mène à un équipement que le schéma n'a pas.
    BrokenLinks,
    /// Câbles d'un équipement à lui-même, sans point de passage : ils seraient invisibles.
    LoopLinks,
    /// Interfaces sans identifiant à elles, ou de trop.
    Ports,
    /// VLAN de trop, ou sans numéro lisible.
    Vlans,
    /// VLAN repris, dont le nom ou la couleur ne se lit pas.
    HalfReadVlans,
    /// Objets dont une valeur ne se lit pas, ou est un mot inconnu : une adresse, un débit, un VLAN, un choix d'affichage, ou
    /// l'interface d'un câble que son équipement n'a pas.
    LabelDetails,
    /// Noms de câbles.
    CableNames,
    /// Étiquettes de câbles placées ou tournées à la main : le plan leur trouve une place.
    PlacedLabels,
    /// Noms d'équipements placés ou tournés à la main : ils restent sous leur équipement.
    PlacedNames,
    /// Relations sans place, d'un genre inconnu ou sans leurs deux équipements.
    Relations,
    /// Agrégats sans équipement sur la première page, ou dont aucune interface n'existe.
    Aggregates,
    /// Ports d'un agrégat repris, en double ou que son équipement n'a pas.
    LostMembers,
    /// Agrégats de trop de ports : seuls les premiers sont repris.
    ShortenedAggregates,
    /// Agrégats en LACP dont le sens ne se lit pas, notés actifs.
    GuessedNegotiations,
    /// Agrégats « statiques », ce que kyfRev écrit d'office : leur négociation n'est pas dite.
    UnsaidNegotiations,
    /// Zones et cadres.
    Zones,
    /// Notes, textes, formes et images.
    Annotations,
    /// Modèles de matériel.
    HardwareModels,
    /// Éléments groupés.
    Groupings,
    /// Câbles dont le tracé n'est pas repris tel quel : trop long, trop lointain, ou en partie illisible.
    ShortenedRoutes,
    /// Couleurs choisies pour un câble : le plan garde celle du support.
    CableColors,
    /// Câbles d'un support inconnu, repris en cuivre.
    UnknownMedia,
    /// Objets d'une page que le schéma n'a pas, posés sur la première.
    StrayObjects,
    /// Places d'équipements et tracés de câbles sans page connue, ou en double.
    StrayPlaces,
    /// Tracés de câbles sur une page où leurs deux équipements ne sont pas dessinés.
    StrayRoutes,
    /// Câbles et agrégats sans identifiant valable.
    Nameless,
    /// Textes raccourcis, parce que trop longs.
    ShortenedTexts,
    /// Listes trop longues, dont seuls les premiers éléments sont repris.
    ShortenedLists,
    /// Positions trop lointaines, ramenées au bord.
    ClampedPositions,
}

/// Le compte de ce qui n'a pas été repris. Les propriétés d'un objet repris (description, statut, numéro de
/// série…) n'y figurent pas : seul [`read_with`] les compte.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    entries: Vec<(Omission, usize)>,
}

impl Report {
    /// Ce qui manque, avec le nombre d'objets, toujours au moins un.
    pub fn entries(&self) -> &[(Omission, usize)] {
        &self.entries
    }

    /// Nombre d'objets d'une sorte qui n'ont pas été repris.
    pub fn count(&self, omission: Omission) -> usize {
        self.entries
            .iter()
            .find_map(|(kind, count)| (*kind == omission).then_some(*count))
            .unwrap_or(0)
    }

    fn join(&mut self, other: &Self) {
        for (omission, count) in &other.entries {
            self.add(*omission, *count);
        }
    }

    fn add_losses(&mut self, losses: Losses) {
        self.add(Omission::LabelDetails, usize::from(losses.wrong));
        self.add(Omission::ShortenedTexts, losses.cut);
        self.add(Omission::ShortenedLists, losses.short_lists);
        self.add(Omission::GuessedNegotiations, usize::from(losses.guessed));
        self.add(Omission::UnsaidNegotiations, usize::from(losses.unsaid));
    }

    fn add(&mut self, omission: Omission, count: usize) {
        if count == 0 {
            return;
        }
        match self.entries.iter_mut().find(|(kind, _)| *kind == omission) {
            Some((_, total)) => *total += count,
            None => self.entries.push((omission, count)),
        }
    }
}

/// Pourquoi un fichier est refusé. Aucune forme de son texte ne cite le fichier.
#[derive(PartialEq)]
pub enum ImportError {
    /// Plus de [`MAX_BYTES`].
    TooLarge,
    /// Ce n'est pas du JSON, ou il n'a pas la forme attendue.
    Unreadable {
        /// Ligne du fichier, à partir de 1.
        line: usize,
        /// Colonne, à partir de 1.
        column: usize,
        /// La sorte d'erreur, en anglais, pour un journal : `Syntax`, `Data` ou `Eof`. Jamais un mot du fichier.
        detail: String,
    },
    /// Du JSON, mais pas un schéma de kyfRev.
    NotASchema,
    /// Un format plus récent que ceux connus.
    TooRecent(u64),
    /// Plus de [`MAX_OBJECTS`] équipements, câbles ou agrégats.
    TooManyObjects(usize),
    /// Plus de [`MAX_PAGES`] pages. Seulement pour [`read_with`].
    TooManyPages(usize),
    /// Arrêté par l'utilisateur. Seulement pour [`read_with`].
    Stopped,
    /// Un identifiant vide, trop long, ou avec des caractères de contrôle.
    InvalidId,
    /// Le contenu ne tient pas debout : identifiant en double, câble sans équipement.
    Model(ModelError),
}

impl ImportError {
    /// Code stable, à traduire par l'interface.
    pub fn code(&self) -> &'static str {
        match self {
            Self::TooLarge => "XCH-001",
            Self::Unreadable { .. } => "XCH-002",
            Self::NotASchema => "XCH-003",
            Self::TooRecent(_) => "XCH-004",
            Self::TooManyObjects(_) => "XCH-005",
            Self::InvalidId => "XCH-006",
            Self::TooManyPages(_) => "XCH-009",
            Self::Stopped => "XCH-013",
            Self::Model(error) => error.code(),
        }
    }
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let code = self.code();
        match self {
            Self::TooLarge => write!(f, "{code} : fichier de plus de {} Mo", MAX_BYTES / 1024 / 1024),
            Self::Unreadable { line, column, detail } => {
                write!(
                    f,
                    "{code} : fichier illisible, ligne {line}, colonne {column} ({detail})"
                )
            }
            Self::NotASchema => write!(f, "{code} : ce n'est pas un schéma de kyfRev"),
            Self::TooRecent(format) => write!(f, "{code} : format {format}, plus récent que cette version"),
            Self::TooManyObjects(count) => write!(f, "{code} : {count} objets, plus que {MAX_OBJECTS}"),
            Self::InvalidId => write!(f, "{code} : identifiant vide, trop long ou illisible"),
            Self::TooManyPages(count) => write!(f, "{code} : {count} pages, plus que {MAX_PAGES}"),
            Self::Stopped => write!(f, "{code} : lecture arrêtée"),
            Self::Model(error @ (ModelError::TooMany(_) | ModelError::TooLarge)) => error.fmt(f),
            // Les autres citent l'identifiant d'un objet.
            Self::Model(_) => write!(f, "{code} : schéma incohérent"),
        }
    }
}

impl fmt::Debug for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl std::error::Error for ImportError {}

/// Le fichier, et s'il est au format 1.
fn parse(bytes: &[u8]) -> Result<(Raw, bool), ImportError> {
    if bytes.len() > MAX_BYTES {
        return Err(ImportError::TooLarge);
    }
    let bytes = without_mark(bytes);
    labels::make_room();
    let raw: Raw = serde_json::from_slice(bytes).map_err(|error| refused(bytes, &error))?;
    let first_format = match (raw.format, raw.version) {
        // « version » 1, sans un objet : c'est le réglage d'un autre programme.
        (None, Some(1)) if raw.is_empty() => return Err(ImportError::NotASchema),
        (None, Some(1)) => true,
        (Some(2..=4), _) => false,
        (Some(format), _) if format > 4 => return Err(ImportError::TooRecent(format)),
        _ => return Err(ImportError::NotASchema),
    };
    for total in [raw.equipements.total, raw.liens.total, raw.agregats.total] {
        if total > MAX_OBJECTS {
            return Err(ImportError::TooManyObjects(total));
        }
    }
    Ok((raw, first_format))
}

/// Pourquoi un fichier ne se lit pas. Du JSON dont les champs n'ont pas la forme attendue n'est un schéma abîmé que s'il a les marques
/// d'un schéma ; sinon il vient d'ailleurs.
fn refused(bytes: &[u8], error: &serde_json::Error) -> ImportError {
    if error.is_data()
        && let Ok(probe) = serde_json::from_slice::<Loose<Probe>>(bytes)
    {
        match probe.take(&mut false).map(|probe| probe.format()) {
            None | Some(None) => return ImportError::NotASchema,
            Some(Some(format)) if format > 4 => return ImportError::TooRecent(format),
            Some(Some(_)) => {}
        }
    }
    unreadable(error)
}

fn unreadable(error: &serde_json::Error) -> ImportError {
    ImportError::Unreadable {
        line: error.line(),
        column: error.column(),
        // Le message, lui, peut citer le fichier, donc un secret qui y est écrit.
        detail: format!("{:?}", error.classify()),
    }
}

/// Sans la marque que Windows met parfois devant un texte.
fn without_mark(bytes: &[u8]) -> &[u8] {
    bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes)
}

fn title(raw: &Raw, report: &mut Report) -> String {
    let title = shorten(raw.titre.as_deref().unwrap_or_default(), MAX_TITLE, report);
    if title.is_empty() {
        DEFAULT_TITLE.to_owned()
    } else {
        title
    }
}

/// Lit la première page d'un schéma de kyfRev.
///
/// # Errors
/// Un fichier trop gros, illisible, d'un format inconnu, ou incohérent.
pub fn read(bytes: &[u8]) -> Result<Import, ImportError> {
    let (mut raw, first_format) = parse(bytes)?;
    let mut report = Report::default();
    let title = title(&raw, &mut report);
    for (omission, count) in [
        (Omission::Pages, raw.pages.total.saturating_sub(1)),
        (Omission::Relations, drawn::count(&raw.relations)),
        (Omission::Zones, drawn::count(&raw.groupes) + raw.zones.0),
        (
            Omission::Annotations,
            drawn::count(&raw.annotations) + raw.notes.0,
        ),
        (Omission::HardwareModels, raw.modeles.0),
        (Omission::Groupings, raw.ensembles.0),
    ] {
        report.add(omission, count);
    }

    let mut left = Left::default();
    if first_format {
        let (devices, links, relations) = read_format_1(&mut raw, &mut left, &mut report)?;
        report.add(Omission::Relations, relations.len());
        let document = Document::new(title, devices, links).map_err(ImportError::Model)?;
        return Ok(Import { document, report });
    }
    let plan = Plan::of(&mut raw)?;
    let document = read_first(&mut raw, &plan, title, &mut left, &mut report)?;
    report.join(&plan.report);
    report.add(
        Omission::DevicesOnOtherPages,
        plan.places.len() - document.devices().len(),
    );
    let drawn = plan.links.iter().filter(|link| link.pages.contains(&0)).count();
    report.add(
        Omission::LinksToOtherPages,
        plan.links.len() - drawn - plan.report.count(Omission::BrokenLinks),
    );
    let ids = object_ids(&document);
    let shared = Shared::read(&mut raw, ids, left.with_details, &mut report);
    let document = shared.put_on(document)?;
    Ok(Import { document, report })
}

fn object_ids(document: &Document) -> HashSet<ObjectId> {
    let devices = document.devices().iter().map(|device| &device.id);
    let links = document.links().iter().map(|link| &link.id);
    let aggregates = document.aggregates().iter().map(|aggregate| &aggregate.id);
    devices.chain(links).chain(aggregates).cloned().collect()
}

/// Ce qui vaut pour toutes les pages.
struct Shared {
    vlans: Vec<Vlan>,
    labels: LabelSettings,
    cabling: Cabling,
}

impl Shared {
    /// `ids` : les identifiants déjà pris.
    fn read(raw: &mut Raw, ids: HashSet<ObjectId>, with_details: bool, report: &mut Report) -> Self {
        let mut wrong = false;
        let vlans = std::mem::take(&mut raw.vlans);
        let mut vlans = labels::vlans(vlans.take(&mut wrong).unwrap_or_default(), ids, report);
        if !with_details {
            vlans.iter_mut().for_each(|vlan| vlan.details = None);
        }
        report.add(Omission::Vlans, usize::from(wrong));
        let mut wrong = false;
        let labels = labels::settings(
            std::mem::take(&mut raw.affichage),
            std::mem::take(&mut raw.vue),
            &mut wrong,
        );
        report.add(Omission::LabelDetails, usize::from(wrong));
        let on = |setting: Option<bool>| setting == Some(true);
        let cabling = Cabling {
            shape: if on(raw.cables_courbes) {
                CableShape::Curved
            } else if on(raw.cables_coudes) {
                CableShape::Angled
            } else {
                CableShape::Straight
            },
            combed: on(raw.cables_en_peigne),
        };
        Self {
            vlans,
            labels,
            cabling,
        }
    }

    fn put_on(self, document: Document) -> Result<Document, ImportError> {
        let document = document.with_vlans(self.vlans).map_err(ImportError::Model)?;
        Ok(document.with_cabling(self.cabling).with_labels(self.labels))
    }
}

/// Ce que le schéma peut encore prendre, toutes pages réunies.
struct Left {
    ports: usize,
    points: usize,
    /// Vrai pour reprendre aussi ce qui est noté sur chaque objet, et le VLAN de voix.
    with_details: bool,
}

impl Default for Left {
    fn default() -> Self {
        Self {
            ports: MAX_ALL_INTERFACES,
            points: MAX_ALL_WAYPOINTS,
            with_details: false,
        }
    }
}

impl Left {
    /// L'équipement, avec ce qui est noté dessus. `raw` : ce qu'il en reste à lire.
    fn noted_device(&self, mut device: Device, raw: RawDevice, report: &mut Report) -> Device {
        if self.with_details {
            let mut losses = Losses::default();
            device.details = details::of_device(raw, &mut losses);
            report.add_losses(losses);
        } else {
            for port in &mut device.interfaces {
                port.details = None;
                self.without_voice(&mut port.vlans);
            }
        }
        device
    }

    fn noted_link(&self, mut link: Link, raw: RawLink, report: &mut Report) -> Link {
        if self.with_details {
            let mut losses = Losses::default();
            link.details = details::of_link(raw, &mut losses);
            report.add_losses(losses);
        } else {
            let names = [&raw.nom, &raw.libelle];
            report.add(Omission::CableNames, usize::from(names.into_iter().any(is_named)));
        }
        link
    }

    fn without_voice(&self, vlans: &mut Option<PortVlans>) {
        if let Some(vlans) = vlans.as_mut().filter(|_| !self.with_details) {
            vlans.voice = None;
        }
    }
}

/// La première page des formats 2 à 4.
fn read_first(
    raw: &mut Raw,
    plan: &Plan,
    title: String,
    left: &mut Left,
    report: &mut Report,
) -> Result<Document, ImportError> {
    let mut devices = Vec::new();
    for (places, device) in plan.places.iter().zip(&mut raw.equipements.items) {
        if let Some((_, position)) = places.iter().find(|(page, _)| *page == 0) {
            devices.push(read_device(device, *position, left, report)?);
        }
    }
    let mut links = Vec::new();
    let mut wired: HashMap<Box<str>, HashSet<Box<str>>> = HashMap::new();
    let known = known_ports(&devices);
    for (drawn, link) in plan.links.iter().zip(&mut raw.liens.items) {
        if drawn.pages.contains(&0) {
            let mut routes = drawn.take_routes(link, plan).into_iter();
            let routes = [routes.find_map(|(page, route)| (page == 0).then_some(route))];
            let read = read_link(link, &routes, &known, left, report)?;
            links.extend(read.map(|(made, _)| made));
        } else if !drawn.is_broken {
            // Les ports des câbles qui ne sont pas d'ici restent pris.
            for end in [&link.a, &link.b].into_iter().flatten() {
                if let (Some(device), Loose::Read(port)) = (&end.equipement, &end.interface) {
                    wired
                        .entry(device.as_str().into())
                        .or_default()
                        .insert(port.clone());
                }
            }
        }
    }
    drop(known);
    for device in &mut devices {
        if let Some(wired) = wired.get(device.id.as_str()) {
            for port in &mut device.interfaces {
                port.wired_elsewhere = wired.contains(port.id.as_str());
            }
        }
    }
    let document = Document::new(title, devices, links).map_err(ImportError::Model)?;
    let mut aggregates = Vec::new();
    let known = known_ports(document.devices());
    for aggregate in std::mem::take(&mut raw.agregats.items) {
        let device = aggregate.equipement.as_deref().and_then(interface_id);
        let device = device.filter(|device| document.device(device).is_some());
        let read = device.and_then(|device| read_aggregate(aggregate, &device, &known, left));
        match read {
            Some((aggregate, lost)) => {
                report.join(&lost);
                aggregates.push(aggregate);
            }
            None => report.add(Omission::Aggregates, 1),
        }
    }
    drop(known);
    document.with_aggregates(aggregates).map_err(ImportError::Model)
}

/// Un agrégat, et ce qu'il perd. Comme dans kyfRev, `None` si aucun de ses ports n'existe. `known` : les interfaces de tous les
/// équipements.
fn read_aggregate(
    raw: RawAggregate,
    device: &ObjectId,
    known: &HashSet<(&ObjectId, &ObjectId)>,
    left: &Left,
) -> Option<(Aggregate, Report)> {
    let mut report = Report::default();
    let listed = raw.membres;
    let mut members: Vec<ObjectId> = Vec::new();
    for member in listed.items.iter().filter_map(read_text) {
        // Comme dans kyfRev, un port que l'équipement n'a pas ou plus ne compte pas. Ici, cela se dit.
        let member = interface_id(member).filter(|member| known.contains(&(device, member)));
        members.extend(member.filter(|member| !members.contains(member)));
    }
    if members.is_empty() {
        return None;
    }
    members.shrink_to_fit();
    report.add(Omission::LostMembers, listed.items.len() - members.len());
    report.add(
        Omission::ShortenedAggregates,
        usize::from(listed.total > listed.items.len()),
    );
    let mut losses = Losses::default();
    let name = raw.nom.take(&mut losses.wrong).unwrap_or_default();
    let name = losses.line(&name, MAX_SHORT_TEXT);
    let mut vlans = losses.port_vlans(raw.vlan);
    left.without_voice(&mut vlans);
    let lacp = losses.negotiation(raw.mode, raw.lacp);
    report.add_losses(losses);
    let aggregate = Aggregate {
        // Contrôlé en rangeant les pages.
        id: raw.id.as_deref().and_then(interface_id)?,
        device: device.clone(),
        name: if name.is_empty() {
            "Agrégat".to_owned()
        } else {
            name
        },
        members,
        vlans,
        lacp,
    };
    Some((aggregate, report))
}

fn read_text(value: &Loose<Box<str>>) -> Option<&str> {
    match value {
        Loose::Read(text) => Some(text),
        _ => None,
    }
}

/// Ce qu'un équipement garde de ses interfaces. `left` : combien le schéma peut encore en prendre.
fn read_ports(ports: Loose<Ports>, left: &mut usize, report: &mut Report) -> Vec<Interface> {
    report.add(Omission::LabelDetails, usize::from(matches!(ports, Loose::Wrong)));
    let Loose::Read(ports) = ports else {
        return Vec::new();
    };
    let count = ports.kept.len().min(*left);
    *left -= count;
    report.add(Omission::Ports, ports.total - count);
    report.add(Omission::LabelDetails, ports.wrong);
    report.add(Omission::ShortenedTexts, ports.cut);
    report.add(Omission::ShortenedLists, ports.short_lists);
    first(ports.kept, count)
}

/// Les premières interfaces. La place des autres est rendue.
fn first(mut ports: Vec<Interface>, count: usize) -> Vec<Interface> {
    ports.truncate(count);
    ports.shrink_to_fit();
    ports
}

/// Un équipement des formats 2 à 4, à cette place. Ce qui en est lu quitte `device`.
fn read_device(
    device: &mut RawDevice,
    position: RawPoint,
    left: &mut Left,
    report: &mut Report,
) -> Result<Device, ImportError> {
    let id = object_id(device.id.as_deref())?;
    let interfaces = read_ports(std::mem::take(&mut device.interfaces), &mut left.ports, report);
    let mut losses = Losses::default();
    let sizes = [
        ("petit", DeviceSize::Small),
        ("normal", DeviceSize::Normal),
        ("grand", DeviceSize::Large),
    ];
    let size = losses.word(device.taille.as_deref(), &sizes);
    let management = std::mem::take(&mut device.gestion).take(&mut losses.wrong);
    let address = management.and_then(|management| losses.address(management.adresse, Loose::Missing));
    report.add_losses(losses);
    report.add(Omission::PlacedNames, usize::from(device.pose.is_set(false)));
    let kind = device.kind.as_deref().unwrap_or_default();
    let position = position_of(&position, 1e6, report);
    let made = Device {
        address,
        interfaces,
        locked: matches!(device.verrou, Loose::Read(true)),
        size: size.unwrap_or_default(),
        ..new_device(id, kind, device, position, report)
    };
    Ok(left.noted_device(made, std::mem::take(device), report))
}

/// Les interfaces de ces équipements.
fn known_ports(devices: &[Device]) -> HashSet<(&ObjectId, &ObjectId)> {
    let ports = devices
        .iter()
        .flat_map(|device| device.interfaces.iter().map(move |port| (&device.id, &port.id)));
    ports.collect()
}

/// Le tracé d'un câble sur une page, tel que le fichier le dit.
struct RawRoute {
    points: RawPoints,
    landing: Loose<RawLanding>,
    bend: Loose<f64>,
    /// Combien de ses étiquettes y sont placées à la main.
    placed: u8,
}

impl From<RawTrace> for RawRoute {
    fn from(trace: RawTrace) -> Self {
        Self {
            points: trace.points,
            landing: trace.palier,
            bend: trace.courbure,
            placed: trace.poses,
        }
    }
}

/// Le même, lu.
#[derive(Default)]
struct Route {
    waypoints: Vec<Position>,
    landing: Option<Landing>,
    bend: Option<f64>,
}

impl Route {
    fn read(raw: &RawRoute, left: &mut usize, altered: &mut bool) -> Self {
        let mut route = Self {
            waypoints: read_points(&raw.points, altered),
            landing: read_landing(raw.landing, altered),
            bend: raw
                .bend
                .take(altered)
                .map(|bend| round(bounded(bend, MAX_BEND, altered), 10.0)),
        };
        // Trop de points en tout : ce câble prend la route que le plan lui trouve.
        if route.waypoints.len() > *left {
            route.waypoints = Vec::new();
            *altered = true;
        }
        *left -= route.waypoints.len();
        route
    }
}

/// Un câble des formats 2 à 4, avec le premier de ces tracés, et les suivants. `None` s'il serait invisible. Ce qui en est lu quitte
/// `link`.
fn read_link(
    link: &mut RawLink,
    routes: &[Option<RawRoute>],
    known: &HashSet<(&ObjectId, &ObjectId)>,
    left: &mut Left,
    report: &mut Report,
) -> Result<Option<(Link, Vec<Route>)>, ImportError> {
    let id = object_id(link.id.as_deref())?;
    let (a, b) = (end(&link.a)?, end(&link.b)?);
    let mut altered = false;
    let placed = routes
        .iter()
        .flatten()
        .map(|route| usize::from(route.placed))
        .sum();
    let mut read = routes.iter().map(|route| {
        let route = route.as_ref();
        route.map_or_else(Route::default, |route| {
            Route::read(route, &mut left.points, &mut altered)
        })
    });
    let own = read.next().unwrap_or_default();
    let others: Vec<Route> = read.collect();
    // kyfRev accepte un câble entre deux ports du même équipement : sans point de passage, il serait invisible.
    let is_bent = |route: &Route| !route.waypoints.is_empty();
    if a.device == b.device && !is_bent(&own) && !others.iter().any(is_bent) {
        report.add(Omission::LoopLinks, 1);
        return Ok(None);
    }
    let line = link.line.as_ref().take(&mut altered);
    let shape = link.forme.as_ref().take(&mut altered);
    report.add(Omission::ShortenedRoutes, usize::from(altered));
    report.add(Omission::CableColors, usize::from(is_filled(&link.couleur)));
    report.add(Omission::PlacedLabels, placed);
    let support = link.support.as_deref().unwrap_or_default();
    let medium = known_medium(support);
    report.add(
        Omission::UnknownMedia,
        usize::from(medium.is_none() && !support.trim().is_empty()),
    );
    let mut losses = Losses::default();
    let lines = [
        ("plein", None),
        ("tirets", Some(LineStyle::Dashed)),
        ("points", Some(LineStyle::Dotted)),
    ];
    let style = losses.word(line.map(String::as_str), &lines).flatten();
    let shapes = [
        ("droite", CableShape::Straight),
        ("coudee", CableShape::Angled),
        ("courbe", CableShape::Curved),
    ];
    let shape = losses.word(shape.map(String::as_str), &shapes);
    let speed = losses.speed(link.debit);
    let choice = link.libelles.as_ref().take(&mut losses.wrong);
    let choices = [("ports", true), ("tout", true), ("aucun", false), ("nom", false)];
    let shows_ports = losses.word(choice.map(|choice| &**choice), &choices);
    for (raw, end) in [(&link.a, &a), (&link.b, &b)] {
        let named = |raw: &RawEnd| match &raw.interface {
            Loose::Read(interface) => !interface.is_empty(),
            Loose::Wrong => true,
            Loose::Missing => false,
        };
        // Illisible, d'un identifiant trop long, ou absente de son équipement.
        let found = end
            .interface
            .as_ref()
            .is_some_and(|port| known.contains(&(&end.device, port)));
        losses.wrong |= raw.as_ref().is_some_and(named) && !found;
    }
    report.add_losses(losses);
    let made = Link {
        style,
        shape,
        waypoints: own.waypoints,
        landing: own.landing,
        bend: own.bend,
        speed,
        shows_ports,
        ..Link::new(id, a, b, medium.unwrap_or_default())
    };
    Ok(Some((
        left.noted_link(made, std::mem::take(link), report),
        others,
    )))
}

/// Vrai si un câble porte un nom.
fn is_named(name: &Loose<Box<str>>) -> bool {
    matches!(name, Loose::Read(name) if !name.trim().is_empty())
}

/// Vrai si une valeur dit quelque chose, même illisible.
fn is_filled(value: &Loose<Box<str>>) -> bool {
    matches!(value, Loose::Wrong) || is_named(value)
}

/// Les supports de kyfRev. Comme chez lui, un support absent ou inconnu (`None`) est du cuivre.
pub(crate) fn known_medium(support: &str) -> Option<Medium> {
    Some(match support {
        "cuivre" => Medium::Copper,
        "fibre-monomode" => Medium::SingleModeFiber,
        "fibre-multimode" => Medium::MultiModeFiber,
        "dac" => Medium::Dac,
        "aoc" => Medium::Aoc,
        "radio" => Medium::Radio,
        "cellulaire" => Medium::Cellular,
        "fibre-channel" => Medium::FibreChannel,
        "usb" => Medium::Usb,
        "console" => Medium::Console,
        "virtuel" => Medium::Virtual,
        "operateur" => Medium::Wan,
        "haute-disponibilite" => Medium::HighAvailability,
        "personnalise" => Medium::Custom,
        _ => return None,
    })
}

fn end(end: &Option<RawEnd>) -> Result<End, ImportError> {
    let end = end.as_ref();
    Ok(End {
        device: object_id(end.and_then(|end| end.equipement.as_deref()))?,
        interface: end.and_then(|end| match &end.interface {
            Loose::Read(interface) => interface_id(interface),
            _ => None,
        }),
    })
}

/// Les points de passage. `altered` passe à `true` s'il en manque, ou si l'un d'eux est déplacé.
fn read_points(points: &RawPoints, altered: &mut bool) -> Vec<Position> {
    *altered |= points.wrong;
    let mut place = |value: f64| round(bounded(value, MAX_COORDINATE, altered), 1e6);
    let points = points.places.iter();
    points
        .map(|(x, y)| Position {
            x: place(*x),
            y: place(*y),
        })
        .collect()
}

fn read_landing(landing: Loose<RawLanding>, altered: &mut bool) -> Option<Landing> {
    let landing = landing.take(altered)?;
    let axis = landing.axe.take(altered)?;
    let place = bounded(landing.position.take(altered)?, MAX_LANDING, altered);
    Some(match axis {
        RawAxis::Y => Landing::Horizontal(place),
        RawAxis::X => Landing::Vertical(place),
    })
}

/// Ramène un nombre entre `-most` et `most`. `altered` passe à `true` s'il en sortait.
fn bounded(value: f64, most: f64, altered: &mut bool) -> f64 {
    let bounded = value.clamp(-most, most);
    *altered |= bounded != value;
    bounded
}

/// Les interfaces d'un équipement du format 1, et celles qu'un câble occupe déjà.
struct Holder {
    ports: Vec<Interface>,
    taken: Vec<bool>,
}

impl Holder {
    /// Branche un câble, comme `boutDeLien` de kyfRev : sur l'interface libre de ce nom ; sans nom, sur la première du bon genre ;
    /// sinon sur `new`, ajoutée. `None` s'il n'y a plus de place. `left` : combien le document peut encore en prendre.
    fn plug(&mut self, mut new: Interface, number: usize, left: &mut usize) -> Option<ObjectId> {
        let fits = |port: &Interface| {
            if new.name.is_empty() {
                port.kind == new.kind && port.nature == PortNature::Physical
            } else {
                port.name == new.name
            }
        };
        let is_free = |(port, taken): (&Interface, &bool)| {
            fits(port) && (port.shared || (!taken && port.kind != PortKind::Radio))
        };
        if let Some(rank) = self.ports.iter().zip(&self.taken).position(is_free) {
            self.taken[rank] = true;
            return Some(self.ports[rank].id.clone());
        }
        if self.ports.len() >= MAX_INTERFACES || *left == 0 {
            return None;
        }
        *left -= 1;
        if new.name.is_empty() {
            new.name = format!("port {number}");
        }
        new.shared = self.ports.iter().any(|port| port.shared);
        let id = new.id.clone();
        self.ports.push(new);
        self.taken.push(true);
        Some(id)
    }
}

/// Les identifiants des équipements : une liaison n'en a pas dans ce format, et la sienne ne doit être à aucun d'eux.
struct Free(HashSet<ObjectId>);

impl Free {
    /// « lien-3 », ou « lien-3- » si un équipement s'appelle ainsi.
    fn of(&self, start: &str, rank: usize) -> ObjectId {
        let mut text = format!("{start}-{rank}");
        loop {
            let id = ObjectId::new(&*text);
            if !self.0.contains(&id) {
                return id;
            }
            text.push('-');
        }
    }
}

/// Les équipements, les câbles et les relations d'un schéma sans pages.
type Flat = (Vec<Device>, Vec<Link>, Vec<Relation>);

/// Le format 1 vient des fiches : ses équipements portent leur place, ses câbles n'ont pas d'identifiant et ne nomment que leurs ports.
fn read_format_1(raw: &mut Raw, left: &mut Left, report: &mut Report) -> Result<Flat, ImportError> {
    let mut devices = Vec::with_capacity(raw.equipements.items.len());
    let mut places = HashMap::with_capacity(raw.equipements.items.len());
    let mut holders = Vec::with_capacity(raw.equipements.items.len());
    for (rank, device) in raw.equipements.items.iter_mut().enumerate() {
        let id = match device.id.as_deref() {
            Some(text) => object_id(Some(text))?,
            None => ObjectId::new(format!("equipement-{rank}")),
        };
        let word = device.kind.as_deref().unwrap_or_default().trim();
        let kind = kind_of_format_1(word);
        let is_unknown = kind == "generique" && !["", "generique"].contains(&word);
        report.add(Omission::LabelDetails, usize::from(is_unknown));
        let position = RawPoint {
            x: device.x,
            y: device.y,
        };
        // kyfRev arrondit au pixel les places de ce format.
        let position = position_of(&position, 1.0, report);
        places.insert(id.clone(), (kind, position, rank));
        // Le fichier ne dit pas les interfaces : ce sont celles du type.
        let mut port = 0;
        let mut ports = kyf_catalog::find_or_generic(kind).interfaces(|| {
            port += 1;
            ObjectId::new(format!("port-{port}"))
        });
        let count = ports.len();
        if count > left.ports {
            ports = first(ports, left.ports);
        }
        left.ports -= ports.len();
        report.add(Omission::Ports, count - ports.len());
        holders.push(Holder {
            taken: vec![false; ports.len()],
            ports,
        });
        let made = new_device(id, kind, device, position, report);
        devices.push(left.noted_device(made, std::mem::take(device), report));
    }

    let mut links = Vec::with_capacity(raw.liens.items.len());
    let mut relations = Vec::new();
    let ids = Free(places.keys().cloned().collect());
    // kyfRev compte aussi les liaisons qui deviennent des relations.
    let mut number = 0;
    for (rank, link) in raw.liens.items.iter_mut().enumerate() {
        let ends = link.de.as_deref().zip(link.vers.as_deref());
        let Some((a, b)) = ends.map(|(a, b)| (ObjectId::new(a), ObjectId::new(b))) else {
            report.add(Omission::BrokenLinks, 1);
            continue;
        };
        let (Some((kind_a, from, rank_a)), Some((kind_b, to, rank_b))) = (places.get(&a), places.get(&b))
        else {
            report.add(Omission::BrokenLinks, 1);
            continue;
        };
        if a == b {
            report.add(Omission::LoopLinks, 1);
            continue;
        }
        number += 1;
        // Un tunnel et une liaison à une borne ne sont pas des câbles.
        let relation = match link.style.as_deref() {
            Some("vpn") => Some(RelationKind::Vpn),
            Some("sans-fil") if [*kind_a, *kind_b].contains(&"point-acces") => Some(RelationKind::Wifi),
            _ => None,
        };
        if let Some(kind) = relation {
            let mut losses = Losses::default();
            let name = std::mem::take(&mut link.libelle).take(&mut losses.wrong);
            relations.push(Relation {
                name: losses.line(&name.unwrap_or_default(), MAX_RELATION_NAME),
                status: losses.status(std::mem::take(&mut link.statut)),
                ..Relation::new(ids.of("relation", rank), kind, a, b)
            });
            report.add_losses(losses);
            continue;
        }
        let medium = match link.style.as_deref() {
            Some("sans-fil") => Medium::Radio,
            Some("fibre") => Medium::MultiModeFiber,
            style => {
                let is_unknown = style.is_some_and(|style| !["", "filaire"].contains(&style.trim()));
                report.add(Omission::UnknownMedia, usize::from(is_unknown));
                Medium::Copper
            }
        };
        // Comme dans kyfRev, le genre d'un port suit son câble.
        let (kind, nature) = match medium {
            Medium::MultiModeFiber => (PortKind::Fiber, PortNature::Physical),
            Medium::Radio => (PortKind::Virtual, PortNature::Virtual),
            _ => (PortKind::Copper, PortNature::Physical),
        };
        let mut losses = Losses::default();
        let mut dropped = 0;
        let mut end = |device: &ObjectId, holder: usize, side: char, port: &Loose<Box<str>>| {
            let port = port.as_ref().take(&mut losses.wrong);
            let new = Interface {
                kind,
                nature,
                ..Interface::new(
                    ObjectId::new(format!("port-{rank}-{side}")),
                    losses.line(port.map_or("", |port| port), MAX_SHORT_TEXT),
                )
            };
            let holder: Option<&mut Holder> = holders.get_mut(holder);
            let interface = holder.and_then(|holder| holder.plug(new, number, &mut left.ports));
            dropped += usize::from(interface.is_none());
            End {
                device: device.clone(),
                interface,
            }
        };
        let ends = (
            end(&a, *rank_a, 'a', &link.port_de),
            end(&b, *rank_b, 'b', &link.port_vers),
        );
        report.add(Omission::Ports, dropped);
        report.add_losses(losses);
        // Son seul coude est noté depuis le milieu du câble, et ne compte pas pour un trait droit.
        let mut altered = false;
        let shape = link.forme.as_ref().take(&mut altered);
        let bent = shape.is_some_and(|shape| !["", "ligne"].contains(&shape.as_str()));
        let waypoint = link.coude.as_ref().filter(|_| bent).map(|corner| {
            let mut place = |from: f64, to: f64, corner: Option<f64>| {
                let corner = round(bounded(corner.unwrap_or(0.0), MAX_COORDINATE, &mut altered), 1.0);
                round(
                    bounded((from + to) / 2.0 + corner, MAX_COORDINATE, &mut altered),
                    1.0,
                )
            };
            Position {
                x: place(from.x, to.x, corner.x),
                y: place(from.y, to.y, corner.y),
            }
        });
        report.add(Omission::ShortenedRoutes, usize::from(altered));
        let made = Link {
            waypoints: waypoint.into_iter().collect(),
            ..Link::new(ids.of("lien", rank), ends.0, ends.1, medium)
        };
        links.push(left.noted_link(made, std::mem::take(link), report));
    }
    for (device, holder) in devices.iter_mut().zip(holders) {
        device.interfaces = holder.ports;
    }
    Ok((devices, links, relations))
}

/// Les types du format 1 dans le catalogue, comme kyfRev les convertit.
fn kind_of_format_1(kind: &str) -> &'static str {
    match kind {
        "routeur" => "routeur",
        "switch" => "switch",
        "concentrateur" | "ips" | "ids" => "equipement-reseau",
        "point-acces" => "point-acces",
        "modem" => "modem",
        "pare-feu" => "pare-feu",
        "serveur" => "serveur",
        "nas" => "nas",
        "san" => "san",
        "ordinateur" => "pc",
        "mobile" => "mobile",
        "imprimante" => "imprimante",
        "telephone-ip" => "telephone-ip",
        "camera-ip" => "camera-ip",
        "objet-connecte" => "iot",
        "internet" => "internet",
        "cloud" => "cloud",
        "machine-virtuelle" => "machine-virtuelle",
        "conteneur" => "conteneur",
        _ => "generique",
    }
}

fn new_device(
    id: ObjectId,
    kind: &str,
    device: &RawDevice,
    position: Position,
    report: &mut Report,
) -> Device {
    let kind = shorten(kind, MAX_KIND, report);
    let name = shorten(device.nom.as_deref().unwrap_or_default(), MAX_NAME, report);
    let kind = if kind.is_empty() { "generique" } else { &kind };
    let name = if name.is_empty() {
        "Équipement".to_owned()
    } else {
        name
    };
    Device::new(id, kind, name, position)
}

/// Un point ramené dans le plan, puis arrondi à une fraction de pixel comme le fait kyfRev : deux places alignées
/// chez lui le restent ici. Ce qui dépasse est compté.
fn position_of(point: &RawPoint, per_unit: f64, report: &mut Report) -> Position {
    let mut clamped = false;
    let mut place = |value: Option<f64>| {
        round(
            bounded(value.unwrap_or(0.0), MAX_COORDINATE, &mut clamped),
            per_unit,
        )
    };
    let position = Position {
        x: place(point.x),
        y: place(point.y),
    };
    report.add(Omission::ClampedPositions, usize::from(clamped));
    position
}

/// Arrondit à `1 / per_unit` près, les demis vers le haut, même négatifs.
pub(crate) fn round(value: f64, per_unit: f64) -> f64 {
    let scaled = value * per_unit;
    let floor = scaled.floor();
    let rounded = if scaled - floor >= 0.5 { floor + 1.0 } else { floor };
    rounded / per_unit
}

/// Un identifiant est repris tel quel : le raccourcir pourrait en confondre deux.
fn object_id(text: Option<&str>) -> Result<ObjectId, ImportError> {
    text.and_then(interface_id).ok_or(ImportError::InvalidId)
}

/// L'identifiant d'une interface. Absent ou illisible, il manque seulement : le câble reste.
fn interface_id(text: &str) -> Option<ObjectId> {
    // Un texte d'un mégaoctet ne se copie pas pour rien.
    let id = (text.len() <= MAX_ID).then(|| ObjectId::new(text))?;
    id.is_valid().then_some(id)
}

/// Un texte sur une seule ligne, coupé à `max` caractères. Ce qui est coupé est compté.
fn shorten(text: &str, max: usize, report: &mut Report) -> String {
    let mut losses = Losses::default();
    let line = losses.line(text, max);
    report.add_losses(losses);
    line
}

#[cfg(test)]
mod tests;
