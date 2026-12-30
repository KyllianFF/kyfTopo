//! Les ports d'un équipement, vus par un câble en main : lesquels sont libres, et lequel proposer.

use crate::{Refusal, connect, device};
use kyf_model::{Device, Document, Interface, Medium, ObjectId, PortKind, PortNature, PortRole, Speed};
use std::collections::HashMap;

/// Pourquoi un port ne prend pas de câble de plus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PortBlock {
    /// Un câble y est déjà.
    Taken,
    /// L'agrégat de ce nom est déjà câblé par un autre de ses ports.
    InAggregate(String),
    /// Le Wi-Fi n'a pas de câble.
    Radio,
    /// Une adresse dans un VLAN, une boucle locale : aucune prise.
    Logical,
}

/// Un port, tel que le menu le montre.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortChoice {
    /// Son identifiant, unique dans l'équipement.
    pub id: ObjectId,
    /// Son nom.
    pub name: String,
    /// Son genre.
    pub kind: PortKind,
    /// Son débit.
    pub speed: Option<Speed>,
    /// Vrai s'il accepte plusieurs câbles.
    pub shared: bool,
    /// Les équipements au bout de ses câbles. Un port partagé peut en avoir et rester libre.
    pub towards: Vec<String>,
    /// Pourquoi il ne se choisit pas ; `None` s'il est libre.
    pub block: Option<PortBlock>,
}

/// Le menu des ports d'un équipement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortMenu {
    /// Tous ses ports. Les séries gardent l'ordre de l'équipement ; dans chacune, 1/2 vient avant 1/10.
    pub ports: Vec<PortChoice>,
    /// Combien sont libres.
    pub free: usize,
    /// Celui à proposer. `None` : aucun ne va, mieux vaut en ajouter un.
    pub proposed: Option<ObjectId>,
    /// Le genre d'un port ajouté.
    pub new_kind: PortKind,
}

/// Le menu des ports d'un équipement pour un câble en main. `medium` : son support, ou `None` en « Automatique ». `other` : le genre du
/// port déjà choisi à l'autre bout.
///
/// # Errors
/// Un équipement inconnu.
pub fn ports(
    document: &Document,
    id: &ObjectId,
    medium: Option<Medium>,
    other: Option<PortKind>,
) -> Result<PortMenu, Refusal> {
    menu(document, id, medium, other, None)
}

/// Le menu des ports d'un équipement pour un bout détaché de `link` : les ports de ce câble y sont libres, et son support choisit
/// celui à proposer.
///
/// # Errors
/// Un équipement ou un câble inconnu.
pub fn reconnect_ports(document: &Document, id: &ObjectId, link: &ObjectId) -> Result<PortMenu, Refusal> {
    let (_, held) = connect::link(document, link)?;
    menu(document, id, Some(held.medium), None, Some(link))
}

fn menu(
    document: &Document,
    id: &ObjectId,
    medium: Option<Medium>,
    other: Option<PortKind>,
    held: Option<&ObjectId>,
) -> Result<PortMenu, Refusal> {
    let (_, device) = device(document, id)?;
    let state = Usage::new(document, device, held);
    let blocks: Vec<Option<PortBlock>> = device.interfaces.iter().map(|port| state.block(port)).collect();
    let mut candidates: Vec<&Interface> = device
        .interfaces
        .iter()
        .zip(&blocks)
        .filter(|(port, block)| block.is_none() && is_ordinary(port))
        .map(|(port, _)| port)
        .collect();
    // À rang égal, le tri garde l'ordre de l'équipement.
    candidates.sort_by_key(|port| (port.vlans.is_some(), port.role == Some(PortRole::Management)));
    let first = |fits: &dyn Fn(PortKind) -> bool| candidates.iter().find(|port| fits(port.kind));
    let proposed = match (medium, other) {
        (Some(medium), _) => {
            let wanted = kind_for(medium);
            first(&|kind| wanted.is_none_or(|wanted| kind == wanted))
        }
        (None, None) => candidates.first(),
        (None, Some(other)) => {
            first(&|kind| kind == other).or_else(|| first(&|kind| go_together(other, kind)))
        }
    };
    let new_kind = match medium {
        Some(medium) => kind_for(medium),
        // Un port radio ajouté ne prendrait pas de câble.
        None => other.filter(|kind| *kind != PortKind::Radio),
    };
    let choice = |rank: usize| {
        let port = &device.interfaces[rank];
        let ends = state.cables.get(&port.id).into_iter().flatten();
        PortChoice {
            id: port.id.clone(),
            name: port.name.clone(),
            kind: port.kind,
            speed: port.speed,
            shared: port.shared,
            towards: ends
                .map(|end| {
                    document
                        .device(end)
                        .map_or_else(String::new, |device| device.name.clone())
                })
                .collect(),
            block: blocks[rank].clone(),
        }
    };
    Ok(PortMenu {
        ports: natural(&device.interfaces).into_iter().map(choice).collect(),
        free: blocks.iter().filter(|block| block.is_none()).count(),
        proposed: proposed.map(|port| port.id.clone()),
        new_kind: new_kind.unwrap_or_default(),
    })
}

/// Un port où un câble se branche sans rien demander.
fn is_ordinary(port: &Interface) -> bool {
    matches!(port.nature, PortNature::Physical | PortNature::Virtual)
        && !port.disabled
        && port.role != Some(PortRole::Console)
        && !matches!(port.kind, PortKind::Console | PortKind::Usb | PortKind::Radio)
}

/// Le genre de port qu'il faut à un support ; `None` s'il va sur tous.
fn kind_for(medium: Medium) -> Option<PortKind> {
    match medium {
        Medium::Copper => Some(PortKind::Copper),
        Medium::SingleModeFiber | Medium::MultiModeFiber | Medium::Aoc => Some(PortKind::Fiber),
        Medium::FibreChannel => Some(PortKind::Storage),
        _ => None,
    }
}

/// Le support d'un câble « Automatique », d'après ses deux ports. L'ordre compte. Un bout sans port ne dit rien.
pub fn medium_between(a: Option<PortKind>, b: Option<PortKind>) -> Medium {
    let has = |kind| a == Some(kind) || b == Some(kind);
    if has(PortKind::Storage) {
        Medium::FibreChannel
    } else if has(PortKind::Fiber) {
        Medium::MultiModeFiber
    } else if has(PortKind::Virtual) {
        if a == b { Medium::Virtual } else { Medium::Wan }
    } else if has(PortKind::Console) {
        Medium::Console
    } else if has(PortKind::Usb) {
        Medium::Usb
    } else {
        Medium::Copper
    }
}

/// Vrai si le câble « Automatique » entre ces deux ports va sur l'un comme sur l'autre.
fn go_together(a: PortKind, b: PortKind) -> bool {
    let fits = |kind| match medium_between(Some(a), Some(b)) {
        Medium::MultiModeFiber | Medium::FibreChannel => kind != PortKind::Copper,
        Medium::Copper => !matches!(kind, PortKind::Fiber | PortKind::Storage),
        _ => true,
    };
    fits(a) && fits(b)
}

/// Ce qui occupe les ports d'un équipement.
pub struct Usage<'a> {
    /// Par port, l'équipement au bout de chacun de ses câbles.
    cables: HashMap<&'a ObjectId, Vec<&'a ObjectId>>,
    /// Par port, le nom de son premier agrégat, et s'il est câblé.
    aggregates: HashMap<&'a ObjectId, (&'a str, bool)>,
}

impl<'a> Usage<'a> {
    /// `held` : un câble en main, qui n'occupe rien.
    pub fn new(document: &'a Document, device: &Device, held: Option<&ObjectId>) -> Self {
        let mut cables: HashMap<_, Vec<_>> = HashMap::new();
        for link in document.links().iter().filter(|link| Some(&link.id) != held) {
            for (end, other) in [(&link.a, &link.b), (&link.b, &link.a)] {
                if end.device == device.id
                    && let Some(port) = &end.interface
                {
                    cables.entry(port).or_default().push(&other.device);
                }
            }
        }
        let mut aggregates = HashMap::new();
        for aggregate in document.aggregates() {
            if aggregate.device == device.id {
                let is_wired = aggregate.members.iter().any(|port| cables.contains_key(port));
                for port in &aggregate.members {
                    aggregates
                        .entry(port)
                        .or_insert((aggregate.name.as_str(), is_wired));
                }
            }
        }
        Self { cables, aggregates }
    }

    /// Les raisons viennent dans l'ordre de kyfRev.
    pub fn block(&self, port: &Interface) -> Option<PortBlock> {
        if port.shared {
            return None;
        }
        if port.kind == PortKind::Radio {
            return Some(PortBlock::Radio);
        }
        if matches!(port.nature, PortNature::Vlan | PortNature::Loopback) {
            return Some(PortBlock::Logical);
        }
        if self.cables.contains_key(&port.id) {
            return Some(PortBlock::Taken);
        }
        match self.aggregates.get(&port.id) {
            Some((name, true)) => Some(PortBlock::InAggregate((*name).to_owned())),
            _ => None,
        }
    }
}

/// Les rangs des ports, série par série : « 1/1 » et « 1/10 » sont de la même, « WAN1 » et « LAN1 » non.
fn natural(ports: &[Interface]) -> Vec<usize> {
    let mut series: HashMap<String, usize> = HashMap::new();
    let mut order: Vec<_> = ports
        .iter()
        .enumerate()
        .map(|(rank, port)| {
            let (mut shape, mut numbers) = (String::new(), Vec::new());
            let mut rest = port.name.as_str();
            while let Some(start) = rest.find(|one: char| one.is_ascii_digit()) {
                let (text, after) = rest.split_at(start);
                let end = after
                    .find(|one: char| !one.is_ascii_digit())
                    .unwrap_or(after.len());
                let (number, after) = after.split_at(end);
                shape.push_str(text);
                shape.push('0');
                // Le plus long est le plus grand, sans borne sur le nombre de chiffres.
                let number = number.trim_start_matches('0');
                numbers.push((number.len(), number));
                rest = after;
            }
            shape.push_str(rest);
            let series = *series.entry(shape).or_insert(rank);
            (series, numbers, rank)
        })
        .collect();
    order.sort_unstable();
    order.into_iter().map(|(_, _, rank)| rank).collect()
}
