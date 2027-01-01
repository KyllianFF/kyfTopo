//! Les ports d'un équipement, vus par un câble en main : lesquels sont libres, et lequel proposer.

use crate::{Refusal, Side, connect, device};
use kyf_model::{
    Aggregate, Device, Document, End, Interface, Medium, ObjectId, PortKind, PortNature, PortRole, Speed,
};
use std::collections::{HashMap, HashSet};

/// Pourquoi un port ne prend pas de câble de plus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PortBlock {
    /// Un câble y est déjà.
    Taken,
    /// L'agrégat de ce nom est déjà câblé par un autre de ses ports.
    InAggregate(String),
    /// Il est dans l'agrégat de ce nom, câblé ou non : un câble n'y entre pas et n'en sort pas en changeant de port.
    Bundled(String),
    /// L'autre bout du même câble y est.
    OtherEnd,
    /// Un câble vers une autre page y est : ce schéma ne le montre pas.
    OnOtherPage,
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
    /// Il est libre, et dans l'agrégat de ce nom : un câble branché là y entre, et en prend les VLAN.
    pub joins: Option<String>,
    /// Vrai si le bout de câble à rebrancher y est déjà. Il se choisit toujours : c'est ne rien changer.
    pub is_own: bool,
}

/// Le menu des ports d'un équipement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortMenu {
    /// Tous ses ports. Les séries gardent l'ordre de l'équipement ; dans chacune, 1/2 vient avant 1/10.
    pub ports: Vec<PortChoice>,
    /// Combien sont libres.
    pub free: usize,
    /// Celui à proposer. `None` : aucun ne va, il faut en ajouter un.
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
    menu(document, id, medium, other, None, None)
}

/// Le menu des ports de l'équipement où est le bout `side` de `link`, pour en changer : voir [`crate::Command::ChangePort`]. Les ports
/// d'un autre agrégat et celui de l'autre bout ne s'y choisissent pas.
///
/// # Errors
/// Un câble ou un équipement inconnu.
pub fn port_changes(document: &Document, link: &ObjectId, side: Side) -> Result<PortMenu, Refusal> {
    let (_, held) = connect::link(document, link)?;
    let (own, other) = connect::ends(held, side);
    let port = port_of(document, other);
    menu(
        document,
        &own.device,
        Some(held.medium),
        port.map(|port| port.kind),
        Some((link, own)),
        Some(other),
    )
}

/// L'agrégat où est ce bout de câble, et son rang.
pub fn aggregate_of<'a>(document: &'a Document, end: &End) -> Option<(usize, &'a Aggregate)> {
    let port = end.interface.as_ref()?;
    let mut all = document.aggregates().iter().enumerate();
    all.find(|(_, one)| one.device == end.device && one.members.contains(port))
}

/// Le nom de l'agrégat où est ce bout de câble.
pub fn bundle_of<'a>(document: &'a Document, end: &End) -> Option<&'a str> {
    aggregate_of(document, end).map(|(_, one)| one.name.as_str())
}

/// Le port de ce bout de câble.
pub fn port_of<'a>(document: &'a Document, end: &End) -> Option<&'a Interface> {
    let mut ports = document.device(&end.device)?.interfaces.iter();
    ports.find(|port| Some(&port.id) == end.interface.as_ref())
}

/// Le menu des ports d'un équipement pour le bout `side` de `link`, détaché : les ports de ce câble y sont libres, et le menu dit lequel
/// il quitte. Son support et le port de l'autre bout choisissent celui à proposer.
///
/// # Errors
/// Un équipement ou un câble inconnu.
pub fn reconnect_ports(
    document: &Document,
    id: &ObjectId,
    link: &ObjectId,
    side: Side,
) -> Result<PortMenu, Refusal> {
    let (_, held) = connect::link(document, link)?;
    let (own, other) = connect::ends(held, side);
    let port = port_of(document, other);
    menu(
        document,
        id,
        Some(held.medium),
        port.map(|port| port.kind),
        Some((link, own)),
        None,
    )
}

/// `stays` : l'autre bout, quand le câble change de port sans changer d'équipement.
fn menu(
    document: &Document,
    id: &ObjectId,
    medium: Option<Medium>,
    other: Option<PortKind>,
    held: Option<(&ObjectId, &End)>,
    stays: Option<&End>,
) -> Result<PortMenu, Refusal> {
    let (_, device) = device(document, id)?;
    Ok(menu_of(document, device, medium, other, held, stays))
}

/// Le même menu, pour un équipement que le document n'a pas encore : aucun de ses ports n'est pris.
pub fn menu_of(
    document: &Document,
    device: &Device,
    medium: Option<Medium>,
    other: Option<PortKind>,
    held: Option<(&ObjectId, &End)>,
    stays: Option<&End>,
) -> PortMenu {
    let id = &device.id;
    let held_in = |(link, end)| Held {
        link,
        bundle: stays
            .and_then(|_| aggregate_of(document, end))
            .map(|(rank, _)| rank),
    };
    let state = Usage::new(document, device, held.map(held_in));
    let own = held.map(|(_, end)| end).filter(|end| end.device == *id);
    let own = own.and_then(|end| end.interface.as_ref());
    let block = |port: &Interface| {
        if let Some(other) = stays {
            if other.device == *id && other.interface.as_ref() == Some(&port.id) {
                return Some(PortBlock::OtherEnd);
            }
            if let Some(name) = state.bundle(&port.id).filter(|_| !state.is_mine(&port.id)) {
                return Some(PortBlock::Bundled(name.to_owned()));
            }
        }
        state.block(port).filter(|_| own != Some(&port.id))
    };
    let blocks: Vec<Option<PortBlock>> = device.interfaces.iter().map(block).collect();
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
    let wanted = medium.and_then(kind_for);
    let fits = |kind| match (medium, other) {
        (Some(medium), _) => suits(medium, kind),
        (None, Some(other)) => go_together(other, kind),
        (None, None) => true,
    };
    let proposed = first(&|kind| Some(kind) == wanted)
        .or_else(|| first(&|kind| Some(kind) == other && fits(kind)))
        .or_else(|| first(&fits))
        // « Automatique » s'adapte : un port libre vaut mieux qu'un port de plus.
        .or_else(|| candidates.first().filter(|_| medium.is_none()));
    // Un port radio ajouté ne prendrait pas de câble.
    let new_kind = wanted.or(other.filter(|kind| *kind != PortKind::Radio));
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
            joins: state
                .bundle(&port.id)
                .filter(|_| blocks[rank].is_none() && !state.is_mine(&port.id))
                .map(str::to_owned),
            is_own: own == Some(&port.id),
        }
    };
    PortMenu {
        ports: natural(&device.interfaces).into_iter().map(choice).collect(),
        free: blocks.iter().filter(|block| block.is_none()).count(),
        proposed: proposed.map(|port| port.id.clone()),
        new_kind: new_kind.unwrap_or_default(),
    }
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

/// Faux si ce support ne va pas sur ce port : de la fibre sur du cuivre, du cuivre sur de la fibre ou du stockage.
fn suits(medium: Medium, kind: PortKind) -> bool {
    match medium {
        Medium::SingleModeFiber | Medium::MultiModeFiber | Medium::Aoc | Medium::FibreChannel => {
            kind != PortKind::Copper
        }
        Medium::Copper => !matches!(kind, PortKind::Fiber | PortKind::Storage),
        _ => true,
    }
}

/// Vrai si le câble « Automatique » entre ces deux ports va sur l'un comme sur l'autre.
pub fn go_together(a: PortKind, b: PortKind) -> bool {
    let medium = medium_between(Some(a), Some(b));
    suits(medium, a) && suits(medium, b)
}

/// Un câble en main, ou dont un bout change de port : il n'occupe plus rien.
#[derive(Clone, Copy)]
pub struct Held<'a> {
    pub link: &'a ObjectId,
    /// Le rang de l'agrégat où il reste, quel que soit le port choisi.
    pub bundle: Option<usize>,
}

/// Ce qui occupe les ports d'un équipement.
pub struct Usage<'a> {
    /// Par port, l'équipement au bout de chacun de ses câbles.
    cables: HashMap<&'a ObjectId, Vec<&'a ObjectId>>,
    /// Par port, le rang et le nom de son premier agrégat, et s'il est câblé.
    aggregates: HashMap<&'a ObjectId, (usize, &'a str, bool)>,
    /// Le rang de l'agrégat où reste le câble en main.
    mine: Option<usize>,
}

impl<'a> Usage<'a> {
    pub fn new(document: &'a Document, device: &Device, held: Option<Held<'_>>) -> Self {
        let mut cables: HashMap<_, Vec<_>> = HashMap::new();
        let own = held.map(|held| held.link);
        for link in document.links().iter().filter(|link| Some(&link.id) != own) {
            for (end, other) in [(&link.a, &link.b), (&link.b, &link.a)] {
                if end.device == device.id
                    && let Some(port) = &end.interface
                {
                    cables.entry(port).or_default().push(&other.device);
                }
            }
        }
        let elsewhere = device.interfaces.iter().filter(|port| port.wired_elsewhere);
        let elsewhere: HashSet<&ObjectId> = elsewhere.map(|port| &port.id).collect();
        let mut aggregates = HashMap::new();
        for (rank, aggregate) in document.aggregates().iter().enumerate() {
            if aggregate.device == device.id {
                let is_wired = |port| cables.contains_key(port) || elsewhere.contains(port);
                let is_wired = aggregate.members.iter().any(is_wired);
                for port in &aggregate.members {
                    aggregates
                        .entry(port)
                        .or_insert((rank, aggregate.name.as_str(), is_wired));
                }
            }
        }
        Self {
            cables,
            aggregates,
            mine: held.and_then(|held| held.bundle),
        }
    }

    /// Le nom de l'agrégat de ce port.
    pub fn bundle(&self, port: &ObjectId) -> Option<&'a str> {
        self.aggregates.get(port).map(|(_, name, _)| *name)
    }

    /// Vrai si ce port est dans l'agrégat où reste le câble en main.
    pub fn is_mine(&self, port: &ObjectId) -> bool {
        self.mine.is_some() && self.aggregates.get(port).map(|(rank, ..)| *rank) == self.mine
    }

    /// Vrai si un autre câble du schéma est sur ce port.
    pub fn has_cable(&self, port: &ObjectId) -> bool {
        self.cables.contains_key(port)
    }

    /// Combien de câbles du schéma sont sur ce port.
    pub fn cable_count(&self, port: &ObjectId) -> usize {
        self.cables.get(port).map_or(0, Vec::len)
    }

    /// Les raisons viennent dans l'ordre de kyfRev.
    pub fn block(&self, port: &Interface) -> Option<PortBlock> {
        // Un port partagé qui entre dans l'agrégat donnerait les VLAN de l'agrégat à ses autres câbles.
        let enters = self.mine.is_some() && !self.is_mine(&port.id);
        if port.shared && !(enters && (self.has_cable(&port.id) || port.wired_elsewhere)) {
            return None;
        }
        if port.kind == PortKind::Radio {
            return Some(PortBlock::Radio);
        }
        if matches!(port.nature, PortNature::Vlan | PortNature::Loopback) {
            return Some(PortBlock::Logical);
        }
        if self.has_cable(&port.id) {
            return Some(PortBlock::Taken);
        }
        if port.wired_elsewhere {
            return Some(PortBlock::OnOtherPage);
        }
        match self.aggregates.get(&port.id) {
            Some((_, name, true)) if !self.is_mine(&port.id) => {
                Some(PortBlock::InAggregate((*name).to_owned()))
            }
            _ => None,
        }
    }
}

/// Les rangs des ports, série par série : « 1/1 » et « 1/10 » sont de la même, « WAN1 » et « LAN1 » non.
pub fn natural(ports: &[Interface]) -> Vec<usize> {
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
