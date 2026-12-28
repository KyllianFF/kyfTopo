//! Lire un schéma de kyfRev, formats 1 à 4.
//!
//! Sont repris : le titre, les équipements (type, nom, place) et les câbles (leurs bouts et leur support). Le reste
//! est compté dans un [`Report`]. D'un schéma à plusieurs pages, seule la première est reprise.

mod raw;

use kyf_model::{Device, Document, Link, Medium, ModelError, ObjectId, Position};
use raw::{Raw, RawDevice, RawLink};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::Arc;

/// Taille maximale d'un fichier, en octets.
pub const MAX_BYTES: usize = 32 * 1024 * 1024;
/// Nombre maximal d'équipements, et de câbles. C'est la limite de kyfRev.
pub const MAX_OBJECTS: usize = 20_000;
/// Plus grande coordonnée, en valeur absolue. C'est la limite de kyfRev, qui y ramène ce qui dépasse.
pub const MAX_COORDINATE: f64 = 100_000.0;

const MAX_ID: usize = 64;
const MAX_KIND: usize = 64;
const MAX_NAME: usize = 120;
const MAX_TITLE: usize = 200;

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
    /// Câbles sans tracé possible : un bout absent (format 1), ou les deux au même équipement.
    BrokenLinks,
    /// Ports et interfaces.
    Ports,
    /// Adresses de gestion.
    ManagementAddresses,
    /// VLAN.
    Vlans,
    /// Relations logiques, liaisons sans fil et tunnels compris.
    Relations,
    /// Agrégats de câbles.
    Aggregates,
    /// Zones et cadres.
    Zones,
    /// Notes, textes, formes et images.
    Annotations,
    /// Modèles de matériel.
    HardwareModels,
    /// Éléments groupés.
    Groupings,
    /// Tracés de câble réglés à la main.
    CableRoutes,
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
        /// Le détail, en anglais, pour un journal.
        detail: String,
    },
    /// Du JSON, mais pas un schéma de kyfRev.
    NotASchema,
    /// Un format plus récent que ceux connus.
    TooRecent(u64),
    /// Plus de [`MAX_OBJECTS`] équipements ou câbles.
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
    let raw: Raw = serde_json::from_slice(bytes).map_err(|error| ImportError::Unreadable {
        line: error.line(),
        column: error.column(),
        // Le message peut citer le fichier, donc être aussi long que lui.
        detail: error.to_string().chars().take(200).collect(),
    })?;
    let first_format = match (raw.format, raw.version) {
        (None, Some(1)) => true,
        (Some(2..=4), _) => false,
        (Some(format), _) if format > 4 => return Err(ImportError::TooRecent(format)),
        _ => return Err(ImportError::NotASchema),
    };
    for total in [raw.equipements.total, raw.liens.total] {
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
        (Omission::Vlans, raw.vlans.0),
        (Omission::Relations, raw.relations.0),
        (Omission::Aggregates, raw.agregats.0),
        (Omission::Zones, raw.groupes.0 + raw.zones.0),
        (Omission::Annotations, raw.annotations.0 + raw.notes.0),
        (Omission::HardwareModels, raw.modeles.0),
        (Omission::Groupings, raw.ensembles.0),
    ] {
        report.add(omission, count);
    }

    let (devices, links) = if first_format {
        read_format_1(&raw, &mut report)?
    } else {
        read_formats_2_to_4(&raw, &mut report)?
    };
    let document = Document::new(title, devices, links).map_err(ImportError::Model)?;
    Ok(Import { document, report })
}

fn read_formats_2_to_4(raw: &Raw, report: &mut Report) -> Result<(Vec<Device>, Vec<Link>), ImportError> {
    let pages: HashSet<&str> = raw.pages.items.iter().map(|page| page.id.as_str()).collect();
    let first_page = raw.pages.items.first().map(|page| page.id.as_str());
    let mut devices = Vec::with_capacity(raw.equipements.items.len());
    let mut elsewhere = HashSet::new();
    for device in &raw.equipements.items {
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
        report.add(Omission::Ports, device.interfaces.0);
        report.add(
            Omission::ManagementAddresses,
            usize::from(
                device
                    .gestion
                    .as_ref()
                    .is_some_and(|management| management.adresse.is_some()),
            ),
        );
        let kind = device.kind.as_deref().unwrap_or_default();
        devices.push(new_device(
            id,
            kind,
            device,
            (position.x.unwrap_or(0.0), position.y.unwrap_or(0.0)),
            report,
        ));
    }
    report.add(Omission::DevicesOnOtherPages, elsewhere.len());

    let mut links = Vec::with_capacity(raw.liens.items.len());
    for link in &raw.liens.items {
        let id = object_id(link.id.as_deref())?;
        let end =
            |end: &Option<raw::RawEnd>| object_id(end.as_ref().and_then(|end| end.equipement.as_deref()));
        let (a, b) = (end(&link.a)?, end(&link.b)?);
        if elsewhere.contains(&a) || elsewhere.contains(&b) {
            report.add(Omission::LinksToOtherPages, 1);
            continue;
        }
        // kyfRev accepte un câble entre deux ports du même équipement : droit, il serait invisible.
        if a == b {
            report.add(Omission::BrokenLinks, 1);
            continue;
        }
        let routed =
            link.points.0 > 0 || link.palier.is_some() || link.courbure.is_some() || link.forme.is_some();
        report.add(Omission::CableRoutes, usize::from(routed));
        let medium = match link.support.as_deref() {
            // Comme dans kyfRev : un support absent est du cuivre.
            None | Some("cuivre") => Medium::Copper,
            Some("fibre-monomode" | "fibre-multimode") => Medium::Fiber,
            Some("operateur") => Medium::Wan,
            Some(_) => Medium::Other,
        };
        links.push(Link { id, a, b, medium });
    }
    Ok((devices, links))
}

/// Le format 1 vient des fiches : ses équipements portent leur place, ses câbles n'ont ni identifiant ni port.
fn read_format_1(raw: &Raw, report: &mut Report) -> Result<(Vec<Device>, Vec<Link>), ImportError> {
    let mut devices = Vec::with_capacity(raw.equipements.items.len());
    let mut kinds = HashMap::with_capacity(raw.equipements.items.len());
    for (rank, device) in raw.equipements.items.iter().enumerate() {
        let id = match device.id.as_deref() {
            Some(text) => object_id(Some(text))?,
            None => ObjectId::new(format!("equipement-{rank}")),
        };
        let kind = kind_of_format_1(device.kind.as_deref().unwrap_or_default());
        let position = (device.x.unwrap_or(0.0), device.y.unwrap_or(0.0));
        kinds.insert(id.clone(), kind);
        devices.push(new_device(id, kind, device, position, report));
    }

    let mut links = Vec::with_capacity(raw.liens.items.len());
    for (rank, link) in raw.liens.items.iter().enumerate() {
        let ends = link.de.as_deref().zip(link.vers.as_deref());
        let Some((a, b)) = ends.map(|(a, b)| (ObjectId::new(a), ObjectId::new(b))) else {
            report.add(Omission::BrokenLinks, 1);
            continue;
        };
        let (Some(kind_a), Some(kind_b)) = (kinds.get(&a), kinds.get(&b)) else {
            report.add(Omission::BrokenLinks, 1);
            continue;
        };
        if a == b {
            report.add(Omission::BrokenLinks, 1);
            continue;
        }
        let medium = match link.style.as_deref() {
            Some("vpn") => {
                report.add(Omission::Relations, 1);
                continue;
            }
            Some("sans-fil") if [*kind_a, *kind_b].contains(&"point-acces") => {
                report.add(Omission::Relations, 1);
                continue;
            }
            Some("sans-fil") => Medium::Other,
            Some("fibre") => Medium::Fiber,
            _ => Medium::Copper,
        };
        report_format_1_details(link, report);
        links.push(Link {
            id: ObjectId::new(format!("lien-{rank}")),
            a,
            b,
            medium,
        });
    }
    Ok((devices, links))
}

fn report_format_1_details(link: &RawLink, report: &mut Report) {
    let ports = [&link.port_de, &link.port_vers]
        .into_iter()
        .filter(|port| port.as_deref().is_some_and(|port| !port.trim().is_empty()));
    report.add(Omission::Ports, ports.count());
    report.add(Omission::CableRoutes, usize::from(link.coude.is_some()));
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
    (x, y): (f64, f64),
    report: &mut Report,
) -> Device {
    let kind = shorten(kind, MAX_KIND, report);
    let name = shorten(device.nom.as_deref().unwrap_or_default(), MAX_NAME, report);
    let bounded = Position {
        x: x.clamp(-MAX_COORDINATE, MAX_COORDINATE),
        y: y.clamp(-MAX_COORDINATE, MAX_COORDINATE),
    };
    report.add(
        Omission::ClampedPositions,
        usize::from(bounded != Position { x, y }),
    );
    Device {
        id,
        kind: Arc::from(if kind.is_empty() { "generique" } else { &kind }),
        name: if name.is_empty() {
            "Équipement".to_owned()
        } else {
            name
        },
        position: bounded,
    }
}

/// Un identifiant est repris tel quel : le raccourcir pourrait en confondre deux.
fn object_id(text: Option<&str>) -> Result<ObjectId, ImportError> {
    match text {
        Some(text) if !text.is_empty() && text.len() <= MAX_ID && !text.chars().any(char::is_control) => {
            Ok(ObjectId::new(text))
        }
        _ => Err(ImportError::InvalidId),
    }
}

/// Un texte sur une seule ligne, sans caractère de contrôle, coupé à `max` caractères.
fn shorten(text: &str, max: usize, report: &mut Report) -> String {
    let mut characters = text.trim().chars();
    let line: String = characters
        .by_ref()
        .take(max)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    report.add(Omission::ShortenedTexts, usize::from(characters.next().is_some()));
    line
}

#[cfg(test)]
mod tests;
