//! Lire un schéma de kyfRev, formats 1 à 4.
//!
//! Sont repris : le titre, les équipements (type, nom, place, taille, adresse, interfaces), les câbles (bouts, support,
//! tracé, débit), les agrégats, les VLAN et ce qui s'écrit sur le plan. Le reste est compté dans un [`Report`]. D'un
//! schéma à plusieurs pages, [`read`] ne reprend que la première ; [`read_with`] les reprend toutes, pour l'import.

mod labels;
mod pages;
mod raw;
mod unread;

use kyf_model::{
    Aggregate, CableShape, Cabling, Device, DeviceSize, Document, End, Interface, LabelSettings, Landing,
    LineStyle, Link, MAX_ALL_INTERFACES, MAX_ALL_WAYPOINTS, MAX_BEND, MAX_ID, MAX_INTERFACES, MAX_KIND,
    MAX_LANDING, MAX_NAME, MAX_OBJECTS, MAX_SHORT_TEXT, MAX_TITLE, Medium, ModelError, ObjectId, PortKind,
    PortNature, Position, Vlan,
};
use labels::{Losses, Ports};
use pages::Plan;
pub use pages::read_with;
use raw::{Loose, Probe, Raw, RawAxis, RawDevice, RawEnd, RawLanding, RawPoint, RawPoints};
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
    /// Relations logiques, liaisons sans fil et tunnels compris.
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
        (Omission::Relations, raw.relations.0),
        (Omission::Zones, raw.groupes.0 + raw.zones.0),
        (Omission::Annotations, raw.annotations.0 + raw.notes.0),
        (Omission::HardwareModels, raw.modeles.0),
        (Omission::Groupings, raw.ensembles.0),
    ] {
        report.add(omission, count);
    }

    if first_format {
        let (devices, links) = read_format_1(&mut raw, &mut report)?;
        let document = Document::new(title, devices, links).map_err(ImportError::Model)?;
        return Ok(Import { document, report });
    }
    let plan = Plan::of(&mut raw)?;
    let count = |page: Option<usize>, all: usize| all - page.unwrap_or(0);
    let mut left = Left::default();
    let document = read_page(&mut raw, &plan, 0, title, &mut left, &mut report)?;
    report.join(&plan.report);
    report.add(Omission::Aggregates, left.empty.len());
    let first = plan.pages.first();
    report.add(
        Omission::DevicesOnOtherPages,
        count(first.map(|page| page.devices.len()), raw.equipements.items.len()),
    );
    report.add(
        Omission::LinksToOtherPages,
        count(first.map(|page| page.links.len()), raw.liens.items.len())
            - plan.report.count(Omission::BrokenLinks),
    );
    let aggregates = raw.agregats.items.iter();
    let elsewhere = aggregates.filter(|aggregate| {
        let device = aggregate.equipement.as_deref().map(ObjectId::new);
        device.is_none_or(|device| document.device(&device).is_none())
    });
    report.add(Omission::Aggregates, elsewhere.count());
    let ids = object_ids(&document);
    let shared = Shared::read(&mut raw, ids, &mut report);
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
    fn read(raw: &mut Raw, ids: HashSet<ObjectId>, report: &mut Report) -> Self {
        let mut wrong = false;
        let vlans = std::mem::take(&mut raw.vlans);
        let vlans = labels::vlans(vlans.take(&mut wrong).unwrap_or_default(), ids, report);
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

    fn put_on(&self, document: Document) -> Result<Document, ImportError> {
        let document = document
            .with_vlans(self.vlans.clone())
            .map_err(ImportError::Model)?;
        Ok(document.with_cabling(self.cabling).with_labels(self.labels))
    }
}

/// Ce que les pages peuvent encore prendre, à elles toutes, et ce qui n'est sur aucune.
struct Left {
    ports: usize,
    points: usize,
    /// Les agrégats dont aucun port n'existe, par leur rang : chacun est sur toutes les pages de son équipement, et ne se compte qu'une
    /// fois.
    empty: HashSet<usize>,
}

impl Default for Left {
    fn default() -> Self {
        Self {
            ports: MAX_ALL_INTERFACES,
            points: MAX_ALL_WAYPOINTS,
            empty: HashSet::new(),
        }
    }
}

/// Une page des formats 2 à 4, sans ce qui vaut pour toutes. Les pages se lisent dans l'ordre : ce qui ne sert plus est rendu.
fn read_page(
    raw: &mut Raw,
    plan: &Plan,
    here: usize,
    title: String,
    left: &mut Left,
    report: &mut Report,
) -> Result<Document, ImportError> {
    let (devices, links) = read_formats_2_to_4(raw, plan, here, left, report)?;
    let document = Document::new(title, devices, links).map_err(ImportError::Model)?;
    let aggregates = read_aggregates(raw, plan, here, &document, &mut left.empty, report)?;
    document.with_aggregates(aggregates).map_err(ImportError::Model)
}

/// Les agrégats d'une page. Comme dans kyfRev, un agrégat sans équipement ou sans interface ne compte pas.
/// Celui dont l'équipement n'est pas ici n'est pas compté ; le rang de celui dont aucun port n'existe va dans `empty`.
fn read_aggregates(
    raw: &mut Raw,
    plan: &Plan,
    here: usize,
    document: &Document,
    empty: &mut HashSet<usize>,
    report: &mut Report,
) -> Result<Vec<Aggregate>, ImportError> {
    let mut aggregates = Vec::new();
    // Les interfaces des équipements qui ont un agrégat, et d'eux seulement.
    let mut ports: HashMap<ObjectId, HashSet<&ObjectId>> = HashMap::new();
    for (own_rank, aggregate) in raw.agregats.items.iter_mut().enumerate() {
        // Son équipement n'a pas plus de ports ici que sur les pages d'avant : inutile d'y rechercher les siens.
        if empty.contains(&own_rank) {
            continue;
        }
        let device = aggregate.equipement.as_deref().map(ObjectId::new);
        let rank = device.as_ref().and_then(|device| plan.ranks.get(device)).copied();
        let Some(device) = device.and_then(|device| document.device(&device)) else {
            continue;
        };
        let listed = &aggregate.membres;
        let mut members: Vec<ObjectId> = Vec::new();
        let ports = ports
            .entry(device.id.clone())
            .or_insert_with(|| device.interfaces.iter().map(|port| &port.id).collect());
        for member in &listed.items {
            // Comme dans kyfRev, un port que l'équipement n'a pas ou plus ne compte pas. Ici, cela se dit.
            if let Loose::Read(member) = member
                && let Some(id) = interface_id(member)
                && ports.contains(&id)
                && !members.contains(&id)
            {
                members.push(id);
            }
        }
        if members.is_empty() {
            empty.insert(own_rank);
            continue;
        }
        // Un agrégat est sur toutes les pages de son équipement : la place prise en trop le serait autant de fois.
        members.shrink_to_fit();
        report.add(Omission::LostMembers, listed.items.len() - members.len());
        report.add(
            Omission::ShortenedAggregates,
            usize::from(listed.total > listed.items.len()),
        );
        let mut losses = Losses::default();
        let is_last = rank.is_none_or(|rank| plan.is_last(rank, here));
        let name = given(&mut aggregate.nom, is_last).take(&mut losses.wrong);
        let name = losses.line(&name.unwrap_or_default(), MAX_SHORT_TEXT);
        let vlans = losses.port_vlans(given(&mut aggregate.vlan, is_last));
        let mode = given(&mut aggregate.mode, is_last);
        let lacp = losses.negotiation(mode, given(&mut aggregate.lacp, is_last));
        report.add_losses(losses);
        aggregates.push(Aggregate {
            id: object_id(aggregate.id.as_deref())?,
            device: device.id.clone(),
            name: if name.is_empty() {
                "Agrégat".to_owned()
            } else {
                name
            },
            members,
            vlans,
            lacp,
        });
    }
    Ok(aggregates)
}

/// Une valeur du fichier : elle-même pour la dernière page qui s'en sert, sinon une copie.
fn given<T: Clone + Default>(value: &mut T, is_last: bool) -> T {
    if is_last {
        std::mem::take(value)
    } else {
        value.clone()
    }
}

/// Ce qu'un équipement garde de ses interfaces. `left` : combien les pages peuvent encore en prendre. Seules celles-là sont copiées : sur
/// deux cents pages, celles de trop prendraient des gigaoctets.
fn read_ports(
    ports: &mut Loose<Ports>,
    is_last: bool,
    left: &mut usize,
    report: &mut Report,
) -> Vec<Interface> {
    report.add(Omission::LabelDetails, usize::from(matches!(ports, Loose::Wrong)));
    let Loose::Read(ports) = ports else {
        return Vec::new();
    };
    let count = ports.kept.len().min(*left);
    let kept = if is_last {
        first(std::mem::take(&mut ports.kept), count)
    } else {
        ports.kept.iter().take(count).cloned().collect()
    };
    *left -= count;
    report.add(Omission::Ports, ports.total - count);
    report.add(Omission::LabelDetails, ports.wrong);
    report.add(Omission::ShortenedTexts, ports.cut);
    kept
}

/// Les premières interfaces. La place des autres est rendue.
fn first(mut ports: Vec<Interface>, count: usize) -> Vec<Interface> {
    ports.truncate(count);
    ports.shrink_to_fit();
    ports
}

fn read_formats_2_to_4(
    raw: &mut Raw,
    plan: &Plan,
    here: usize,
    left: &mut Left,
    report: &mut Report,
) -> Result<(Vec<Device>, Vec<Link>), ImportError> {
    let Some(page) = plan.pages.get(here) else {
        return Ok((Vec::new(), Vec::new()));
    };
    let mut devices = Vec::with_capacity(page.devices.len());
    for (rank, position) in &page.devices {
        let Some(device) = raw.equipements.items.get_mut(*rank) else {
            continue;
        };
        let id = object_id(device.id.as_deref())?;
        let is_last = plan.is_last(*rank, here);
        let interfaces = read_ports(&mut device.interfaces, is_last, &mut left.ports, report);
        let mut losses = Losses::default();
        let sizes = [
            ("petit", DeviceSize::Small),
            ("normal", DeviceSize::Normal),
            ("grand", DeviceSize::Large),
        ];
        let size = losses.word(device.taille.as_deref(), &sizes);
        let management = given(&mut device.gestion, is_last).take(&mut losses.wrong);
        let address = management.and_then(|management| losses.address(management.adresse, Loose::Missing));
        report.add_losses(losses);
        report.add(Omission::PlacedNames, usize::from(device.pose.is_set(false)));
        let kind = device.kind.as_deref().unwrap_or_default();
        let position = position_of(position, 1e6, report);
        devices.push(Device {
            address,
            interfaces,
            locked: matches!(device.verrou, Loose::Read(true)),
            size: size.unwrap_or_default(),
            ..new_device(id, kind, device, position, report)
        });
    }
    let known: HashSet<(&ObjectId, &ObjectId)> = devices
        .iter()
        .flat_map(|device| device.interfaces.iter().map(move |port| (&device.id, &port.id)))
        .collect();
    let mut links = Vec::with_capacity(page.links.len());
    for (rank, is_own) in &page.links {
        let Some(link) = raw.liens.items.get(*rank) else {
            continue;
        };
        let id = object_id(link.id.as_deref())?;
        let (a, b) = (end(&link.a)?, end(&link.b)?);
        // Le tracé noté dans le câble peut être celui d'une autre page : celui d'ici est alors rangé à part.
        let trace = if *is_own {
            Some((&link.points, link.palier, link.courbure, link.poses))
        } else {
            let mut elsewhere = link.ailleurs.items.iter();
            elsewhere
                .find(|trace| trace.page.as_deref().and_then(|page| plan.page(page)) == Some(here))
                .map(|trace| (&trace.points, trace.palier, trace.courbure, trace.poses))
        };
        let placed = trace.map_or(0, |(.., placed)| placed);
        let mut altered = false;
        let (mut points, landing, bend) =
            trace.map_or((Vec::new(), None, None), |(points, landing, bend, _)| {
                (
                    read_points(points, &mut altered),
                    read_landing(landing, &mut altered),
                    bend.take(&mut altered)
                        .map(|bend| round(bounded(bend, MAX_BEND, &mut altered), 10.0)),
                )
            });
        // Trop de points en tout : ce câble prend la route que le plan lui trouve.
        if points.len() > left.points {
            points = Vec::new();
            altered = true;
        }
        left.points -= points.len();
        // kyfRev accepte un câble entre deux ports du même équipement : sans point de passage, il serait invisible.
        if a.device == b.device && points.is_empty() {
            report.add(Omission::LoopLinks, 1);
            continue;
        }
        let line = link.line.as_ref().take(&mut altered);
        let shape = link.forme.as_ref().take(&mut altered);
        report.add(Omission::ShortenedRoutes, usize::from(altered));
        report.add(Omission::CableColors, usize::from(is_filled(&link.couleur)));
        report.add(Omission::PlacedLabels, usize::from(placed));
        report.add(Omission::CableNames, usize::from(is_named(&link.nom)));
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
        links.push(Link {
            style,
            shape,
            waypoints: points,
            landing,
            bend,
            speed,
            shows_ports,
            ..Link::new(id, a, b, medium.unwrap_or_default())
        });
    }
    // Les ports des câbles qui ne sont pas d'ici : ils restent pris.
    let mut wired: HashMap<&str, HashSet<&str>> = HashMap::new();
    for link in plan.links_elsewhere(here) {
        let Some(link) = raw.liens.items.get(link) else {
            continue;
        };
        for end in [&link.a, &link.b].into_iter().flatten() {
            if let (Some(device), Loose::Read(port)) = (&end.equipement, &end.interface) {
                wired.entry(device).or_default().insert(port);
            }
        }
    }
    for device in &mut devices {
        if let Some(wired) = wired.get(device.id.as_str()) {
            for port in &mut device.interfaces {
                port.wired_elsewhere = wired.contains(port.id.as_str());
            }
        }
    }
    Ok((devices, links))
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

/// Le format 1 vient des fiches : ses équipements portent leur place, ses câbles n'ont pas d'identifiant et ne nomment que leurs ports.
fn read_format_1(raw: &mut Raw, report: &mut Report) -> Result<(Vec<Device>, Vec<Link>), ImportError> {
    let mut devices = Vec::with_capacity(raw.equipements.items.len());
    let mut places = HashMap::with_capacity(raw.equipements.items.len());
    let mut holders = Vec::with_capacity(raw.equipements.items.len());
    let mut ports_left = MAX_ALL_INTERFACES;
    for (rank, device) in raw.equipements.items.iter().enumerate() {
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
        if count > ports_left {
            ports = first(ports, ports_left);
        }
        ports_left -= ports.len();
        report.add(Omission::Ports, count - ports.len());
        holders.push(Holder {
            taken: vec![false; ports.len()],
            ports,
        });
        devices.push(new_device(id, kind, device, position, report));
    }

    let mut links = Vec::with_capacity(raw.liens.items.len());
    // kyfRev compte aussi les liaisons qui deviennent des relations.
    let mut number = 0;
    for (rank, link) in raw.liens.items.iter().enumerate() {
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
        let medium = match link.style.as_deref() {
            Some("vpn") => {
                report.add(Omission::Relations, 1);
                continue;
            }
            Some("sans-fil") if [*kind_a, *kind_b].contains(&"point-acces") => {
                report.add(Omission::Relations, 1);
                continue;
            }
            Some("sans-fil") => Medium::Radio,
            Some("fibre") => Medium::MultiModeFiber,
            style => {
                let is_unknown = style.is_some_and(|style| !["", "filaire"].contains(&style.trim()));
                report.add(Omission::UnknownMedia, usize::from(is_unknown));
                Medium::Copper
            }
        };
        report.add(Omission::CableNames, usize::from(is_named(&link.libelle)));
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
            let interface = holder.and_then(|holder| holder.plug(new, number, &mut ports_left));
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
        links.push(Link {
            waypoints: waypoint.into_iter().collect(),
            ..Link::new(ObjectId::new(format!("lien-{rank}")), ends.0, ends.1, medium)
        });
    }
    for (device, holder) in devices.iter_mut().zip(holders) {
        device.interfaces = holder.ports;
    }
    Ok((devices, links))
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
