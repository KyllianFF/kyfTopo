//! Lire un schéma de kyfRev, formats 1 à 4.
//!
//! Sont repris : le titre, les équipements (type, nom, place, taille, adresse, interfaces), les câbles (bouts, support,
//! tracé, débit), les agrégats, les VLAN et ce qui s'écrit sur le plan. Le reste est compté dans un [`Report`]. D'un
//! schéma à plusieurs pages, seule la première est reprise.

mod labels;
mod raw;

use kyf_model::{
    Aggregate, CableShape, Cabling, Device, DeviceSize, Document, End, Interface, Landing, LineStyle, Link,
    MAX_ALL_INTERFACES, MAX_ALL_WAYPOINTS, MAX_BEND, MAX_ID, MAX_INTERFACES, MAX_KIND, MAX_LANDING, MAX_NAME,
    MAX_OBJECTS, MAX_SHORT_TEXT, MAX_TITLE, Medium, ModelError, ObjectId, PortKind, PortNature, Position,
};
use labels::{Losses, Ports};
use raw::{Loose, Raw, RawAxis, RawDevice, RawEnd, RawLanding, RawPoint, RawPoints};
use std::collections::{HashMap, HashSet};
use std::fmt;

/// Taille maximale d'un fichier, en octets.
pub const MAX_BYTES: usize = 32 * 1024 * 1024;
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
    /// Câbles sans tracé possible : un bout absent (format 1), ou les deux au même équipement sans point de passage.
    BrokenLinks,
    /// Interfaces sans identifiant à elles, ou de trop.
    Ports,
    /// VLAN de trop, ou qui ne se lisent pas en entier.
    Vlans,
    /// Objets dont une valeur à écrire sur le plan ne se lit pas : une adresse, un débit, un VLAN, un choix d'affichage, ou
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
    /// Agrégats de trop de ports : seuls les premiers sont repris.
    ShortenedAggregates,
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
    /// Textes raccourcis, parce que trop longs.
    ShortenedTexts,
    /// Positions trop lointaines, ramenées au bord.
    ClampedPositions,
}

/// Le compte de ce qui n'a pas été repris. Les propriétés d'un objet repris (description, statut, numéro de
/// série…) n'y figurent pas.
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

    fn add_losses(&mut self, losses: Losses) {
        self.add(Omission::LabelDetails, usize::from(losses.wrong));
        self.add(Omission::ShortenedTexts, losses.cut);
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

/// Pourquoi un fichier est refusé.
#[derive(Debug)]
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
            Self::Model(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for ImportError {}

/// Lit un schéma de kyfRev.
///
/// # Errors
/// Un fichier trop gros, illisible, d'un format inconnu, ou incohérent.
pub fn read(bytes: &[u8]) -> Result<Import, ImportError> {
    if bytes.len() > MAX_BYTES {
        return Err(ImportError::TooLarge);
    }
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let mut raw: Raw = serde_json::from_slice(bytes).map_err(|error| ImportError::Unreadable {
        line: error.line(),
        column: error.column(),
        // Le message, lui, peut citer le fichier, donc un secret qui y est écrit.
        detail: format!("{:?}", error.classify()),
    })?;
    let first_format = match (raw.format, raw.version) {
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

    let mut report = Report::default();
    let title = shorten(raw.titre.as_deref().unwrap_or_default(), MAX_TITLE, &mut report);
    let title = if title.is_empty() {
        "Schéma réseau".to_owned()
    } else {
        title
    };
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
    let (devices, links) = read_formats_2_to_4(&mut raw, &mut report)?;
    let document = Document::new(title, devices, links).map_err(ImportError::Model)?;
    let aggregates = read_aggregates(&mut raw, &document, &mut report)?;
    let document = document.with_aggregates(aggregates).map_err(ImportError::Model)?;
    let mut wrong = false;
    let (vlans, lost, cut) = labels::vlans(raw.vlans.take(&mut wrong).unwrap_or_default(), &document);
    report.add(Omission::Vlans, lost + usize::from(wrong));
    report.add(Omission::ShortenedTexts, cut);
    let mut wrong = false;
    let settings = labels::settings(raw.affichage, raw.vue, &mut wrong);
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
    let document = document.with_vlans(vlans).map_err(ImportError::Model)?;
    Ok(Import {
        document: document.with_cabling(cabling).with_labels(settings),
        report,
    })
}

/// Les agrégats de la première page. Comme dans kyfRev, un agrégat sans équipement ou sans interface ne compte pas.
fn read_aggregates(
    raw: &mut Raw,
    document: &Document,
    report: &mut Report,
) -> Result<Vec<Aggregate>, ImportError> {
    let mut aggregates = Vec::with_capacity(raw.agregats.items.len());
    // Les interfaces des équipements qui ont un agrégat, et d'eux seulement.
    let mut ports: HashMap<ObjectId, HashSet<&ObjectId>> = HashMap::new();
    for aggregate in std::mem::take(&mut raw.agregats.items) {
        let device = aggregate.equipement.as_deref().map(ObjectId::new);
        let device = device.and_then(|device| document.device(&device));
        let listed = &aggregate.membres;
        report.add(
            Omission::ShortenedAggregates,
            usize::from(listed.total > listed.items.len()),
        );
        let mut members: Vec<ObjectId> = Vec::with_capacity(listed.items.len());
        if let Some(device) = device {
            let ports = ports
                .entry(device.id.clone())
                .or_insert_with(|| device.interfaces.iter().map(|port| &port.id).collect());
            for member in &listed.items {
                // Comme dans kyfRev, un port que l'équipement n'a pas ou plus ne compte pas.
                if let Loose::Read(member) = member
                    && let Some(id) = interface_id(member)
                    && ports.contains(&id)
                    && !members.contains(&id)
                {
                    members.push(id);
                }
            }
        }
        match device {
            Some(device) if !members.is_empty() => {
                let mut losses = Losses::default();
                let name = aggregate.nom.take(&mut losses.wrong).unwrap_or_default();
                let name = losses.line(&name, MAX_SHORT_TEXT);
                let vlans = losses.port_vlans(aggregate.vlan);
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
                });
            }
            _ => report.add(Omission::Aggregates, 1),
        }
    }
    Ok(aggregates)
}

/// Ce qu'un équipement garde de ses interfaces. `left` : combien le document peut encore en prendre.
fn read_ports(ports: &mut Loose<Ports>, left: &mut usize, report: &mut Report) -> Vec<Interface> {
    let mut wrong = false;
    let ports = std::mem::take(ports).take(&mut wrong).unwrap_or_default();
    let mut kept = ports.kept;
    kept.truncate(*left);
    *left -= kept.len();
    report.add(Omission::Ports, ports.total - kept.len());
    report.add(Omission::LabelDetails, ports.wrong + usize::from(wrong));
    report.add(Omission::ShortenedTexts, ports.cut);
    kept
}

fn read_formats_2_to_4(raw: &mut Raw, report: &mut Report) -> Result<(Vec<Device>, Vec<Link>), ImportError> {
    let pages: HashSet<&str> = raw.pages.items.iter().map(|page| page.id.as_str()).collect();
    let first_page = raw.pages.items.first().map(|page| page.id.as_str());
    let mut devices = Vec::with_capacity(raw.equipements.items.len());
    let mut elsewhere = HashSet::new();
    let mut ports_left = MAX_ALL_INTERFACES;
    for device in &mut raw.equipements.items {
        let id = object_id(device.id.as_deref())?;
        // Comme dans kyfRev, un équipement sans page connue est sur la première.
        let page = device.page.as_deref().filter(|page| pages.contains(page));
        let position = if page.is_none() || page == first_page {
            device.position
        } else if let Some(presence) = device
            .ailleurs
            .items
            .iter()
            .find(|presence| Some(presence.page.as_str()) == first_page)
        {
            presence.position
        } else {
            elsewhere.insert(id);
            continue;
        };
        let interfaces = read_ports(&mut device.interfaces, &mut ports_left, report);
        let mut losses = Losses::default();
        let management = std::mem::take(&mut device.gestion).take(&mut losses.wrong);
        let address = management.and_then(|management| losses.address(management.adresse, Loose::Missing));
        report.add_losses(losses);
        report.add(Omission::PlacedNames, usize::from(device.pose.is_set(false)));
        let kind = device.kind.as_deref().unwrap_or_default();
        let position = position_of(&position, 1e6, report);
        devices.push(Device {
            address,
            interfaces,
            locked: matches!(device.verrou, Loose::Read(true)),
            ..new_device(id, kind, device, position, report)
        });
    }
    report.add(Omission::DevicesOnOtherPages, elsewhere.len());

    // Seul un équipement dessiné sur plusieurs pages peut donner un autre tracé au même câble.
    let shared: HashMap<&str, &RawDevice> = raw
        .equipements
        .items
        .iter()
        .filter(|device| device.ailleurs.total > 0)
        .filter_map(|device| device.id.as_deref().map(|id| (id, device)))
        .collect();
    let known: HashSet<(&ObjectId, &ObjectId)> = devices
        .iter()
        .flat_map(|device| device.interfaces.iter().map(move |port| (&device.id, &port.id)))
        .collect();
    let mut links = Vec::with_capacity(raw.liens.items.len());
    let mut points_left = MAX_ALL_WAYPOINTS;
    // Les ports des câbles écartés : ils restent pris.
    let mut wired_elsewhere = HashSet::new();
    for link in &raw.liens.items {
        let id = object_id(link.id.as_deref())?;
        let (a, b) = (end(&link.a)?, end(&link.b)?);
        if elsewhere.contains(&a.device) || elsewhere.contains(&b.device) {
            report.add(Omission::LinksToOtherPages, 1);
            wired_elsewhere.extend(
                [a, b]
                    .into_iter()
                    .filter_map(|end| Some((end.device, end.interface?))),
            );
            continue;
        }
        let drawn = |device: &ObjectId, page: &str| {
            shared.get(device.as_str()).is_some_and(|device| {
                device.page.as_deref() == Some(page)
                    || device.ailleurs.items.iter().any(|presence| presence.page == page)
            })
        };
        let other = link
            .page_du_trace
            .as_deref()
            .filter(|page| Some(*page) != first_page && pages.contains(page))
            .is_some_and(|page| drawn(&a.device, page) && drawn(&b.device, page));
        // Le tracé noté dans le câble est celui d'une autre page : celui de la première est rangé à part.
        let trace = if other {
            let mut elsewhere = link.ailleurs.iter();
            elsewhere
                .find(|trace| trace.page.as_deref() == first_page)
                .map(|trace| (&trace.points, trace.palier, trace.courbure, trace.poses))
        } else {
            Some((&link.points, link.palier, link.courbure, link.poses))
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
        if points.len() > points_left {
            points = Vec::new();
            altered = true;
        }
        points_left -= points.len();
        // kyfRev accepte un câble entre deux ports du même équipement : sans point de passage, il serait invisible.
        if a.device == b.device && points.is_empty() {
            report.add(Omission::BrokenLinks, 1);
            continue;
        }
        let line = link.line.as_ref().take(&mut altered);
        let shape = link.forme.as_ref().take(&mut altered);
        report.add(Omission::ShortenedRoutes, usize::from(altered));
        report.add(Omission::CableColors, usize::from(link.couleur.is_some()));
        report.add(Omission::PlacedLabels, usize::from(placed));
        report.add(Omission::CableNames, usize::from(is_named(&link.nom)));
        let mut losses = Losses::default();
        let speed = losses.speed(link.debit);
        let choice = link.libelles.as_ref().take(&mut losses.wrong);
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
            style: match line.map(String::as_str) {
                Some("tirets") => Some(LineStyle::Dashed),
                Some("points") => Some(LineStyle::Dotted),
                _ => None,
            },
            shape: match shape.map(String::as_str) {
                Some("droite") => Some(CableShape::Straight),
                Some("coudee") => Some(CableShape::Angled),
                Some("courbe") => Some(CableShape::Curved),
                _ => None,
            },
            waypoints: points,
            landing,
            bend,
            speed,
            shows_ports: match choice.map(|choice| &**choice) {
                Some("ports" | "tout") => Some(true),
                Some("aucun" | "nom") => Some(false),
                _ => None,
            },
            ..Link::new(id, a, b, medium(link.support.as_deref()))
        });
    }
    if !wired_elsewhere.is_empty() {
        for device in &mut devices {
            for port in &mut device.interfaces {
                port.wired_elsewhere = wired_elsewhere.contains(&(device.id.clone(), port.id.clone()));
            }
        }
    }
    Ok((devices, links))
}

/// Vrai si un câble porte un nom.
fn is_named(name: &Loose<Box<str>>) -> bool {
    matches!(name, Loose::Read(name) if !name.trim().is_empty())
}

/// Les supports de kyfRev. Comme chez lui, un support absent ou inconnu est du cuivre.
pub(crate) fn medium(support: Option<&str>) -> Medium {
    match support.unwrap_or_default() {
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
        _ => Medium::Copper,
    }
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
        let kind = kind_of_format_1(device.kind.as_deref().unwrap_or_default());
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
        ports.truncate(ports_left);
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
            report.add(Omission::BrokenLinks, 1);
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
            _ => Medium::Copper,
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
    Device {
        size: match device.taille.as_deref() {
            Some("petit") => DeviceSize::Small,
            Some("grand") => DeviceSize::Large,
            _ => DeviceSize::Normal,
        },
        ..Device::new(id, kind, name, position)
    }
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
