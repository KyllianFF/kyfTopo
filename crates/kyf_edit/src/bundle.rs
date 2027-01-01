//! Réunir des ports en agrégat, le régler, le défaire.
//!
//! Les VLAN d'un agrégat sont sur lui, pas sur ses ports : en entrant, un port lui laisse les siens ; en sortant, il en prend une copie.
//! Rien ne change donc sur le plan quand un agrégat se fait ou se défait entre deux ports pareils. Un agrégat sans VLAN n'en donne ni
//! n'en prend : ses ports gardent les leurs, en entrant comme en sortant.

use crate::port::Edit;
use crate::ports::{Usage, natural};
use crate::{Ids, PortBlock, Refusal, Report, Side, Transaction, add, device, port_of, vlan_owner};
use kyf_model::{
    Aggregate, Change, Counted, Device, Document, End, Interface, Lacp, MAX_MEMBERS, MAX_SHORT_TEXT,
    ObjectId, PortKind, PortNature, one_line,
};
use std::collections::{HashMap, HashSet};

/// Il en faut autant, au moins : un seul port n'est pas un agrégat.
pub const MIN_MEMBERS: usize = 2;

/// Un agrégat à faire, à un bout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BundleEnd {
    /// L'équipement.
    pub device: ObjectId,
    /// Ses ports. L'agrégat prend les VLAN du premier qui en a.
    pub ports: Vec<ObjectId>,
    /// Le nom voulu. Il est mis sur une ligne, sans signe invisible.
    pub name: String,
}

/// Le premier nom libre pour un agrégat de cet équipement : « Po1 ».
pub fn free_bundle_name(document: &Document, device: &ObjectId) -> String {
    let own = document.aggregates().iter().filter(|one| one.device == *device);
    let names: HashSet<String> = own.map(|one| same_name(&one.name)).collect();
    let all = (1_usize..).map(|rank| format!("Po{rank}"));
    all.into_iter()
        .find(|name| !names.contains(&same_name(name)))
        .unwrap_or_default()
}

/// Les deux bouts de ces câbles, prêts à réunir, avec un nom proposé à chacun. Les ports vont dans l'ordre du premier équipement : 1/3
/// avant 1/10.
///
/// # Errors
/// Moins de deux câbles, des câbles qui ne relient pas les deux mêmes équipements, ou un bout sans port.
pub fn bundle_ends(document: &Document, links: &HashSet<&ObjectId>) -> Result<[BundleEnd; 2], Refusal> {
    let links = document.links().iter().filter(|link| links.contains(&link.id));
    let mut pairs: Vec<[&End; 2]> = links.map(|link| [&link.a, &link.b]).collect();
    let &[[a, b], _, ..] = pairs.as_slice() else {
        return Err(Refusal::TooFewMembers);
    };
    if a.device == b.device {
        return Err(Refusal::SameDevice);
    }
    for pair in &mut pairs {
        if pair[0].device == b.device {
            pair.swap(0, 1);
        }
        if pair[0].device != a.device || pair[1].device != b.device {
            return Err(Refusal::LinksApart);
        }
    }
    // Avant de chercher leurs ports et de les ranger : il peut y en avoir des milliers.
    if pairs.len() > MAX_MEMBERS {
        return Err(Refusal::TooManyMembers);
    }
    for (rank, side) in [(0, Side::Source), (1, Side::Destination)] {
        if pairs.iter().any(|pair| port_of(document, pair[rank]).is_none()) {
            return Err(Refusal::NoPort { side });
        }
    }
    let order = order(device(document, &a.device)?.1);
    pairs.sort_by_key(|pair| {
        order
            .iter()
            .position(|port| Some(*port) == pair[0].interface.as_ref())
    });
    let end = |rank: usize, device: &ObjectId| BundleEnd {
        device: device.clone(),
        ports: once(pairs.iter().filter_map(|pair| pair[rank].interface.as_ref())),
        name: free_bundle_name(document, device),
    };
    Ok([end(0, &a.device), end(1, &b.device)])
}

/// Ces ports d'un équipement, prêts à réunir, dans son ordre, avec un nom proposé.
///
/// # Errors
/// Un équipement inconnu.
pub fn bundle_ports(
    document: &Document,
    id: &ObjectId,
    ports: &HashSet<ObjectId>,
) -> Result<BundleEnd, Refusal> {
    let (_, own) = device(document, id)?;
    Ok(BundleEnd {
        device: id.clone(),
        ports: once(order(own).into_iter().filter(|port| ports.contains(*port))),
        name: free_bundle_name(document, id),
    })
}

/// L'autre bout de ces ports, s'il peut se réunir aussi : chacun a un seul câble, tous vers le même autre équipement, sur des ports
/// différents.
pub fn far_end(document: &Document, own: &BundleEnd) -> Option<BundleEnd> {
    let mut ends: Vec<Option<&End>> = vec![None; own.ports.len()];
    for link in document.links() {
        for (here, other) in [(&link.a, &link.b), (&link.b, &link.a)] {
            if here.device != own.device {
                continue;
            }
            let rank = own
                .ports
                .iter()
                .position(|port| Some(port) == here.interface.as_ref());
            if let Some(rank) = rank
                && ends[rank].replace(other).is_some()
            {
                return None;
            }
        }
    }
    let ends: Vec<&End> = ends.into_iter().collect::<Option<_>>()?;
    let device = &ends.first()?.device;
    let is_there = |end: &&End| end.device == *device && port_of(document, end).is_some();
    let ports = once(ends.iter().filter_map(|end| end.interface.as_ref()));
    let is_one = *device != own.device && ends.iter().all(is_there) && ports.len() == ends.len();
    is_one.then(|| BundleEnd {
        device: device.clone(),
        ports,
        name: free_bundle_name(document, device),
    })
}

/// Un agrégat par bout, d'un seul pas.
pub fn create(
    document: &Document,
    ends: &[BundleEnd],
    lacp: Option<Lacp>,
    ids: &mut Ids,
) -> Result<Transaction, Refusal> {
    let mut edit = Edit::new(document);
    let mut taken = Ids::taken(document);
    let mut new: Vec<Aggregate> = Vec::new();
    for end in ends {
        let (rank, own) = device(document, &end.device)?;
        let ports = once(end.ports.iter());
        check_count(ports.len())?;
        let mut vlans = None;
        let gate = Gate::new(document, own);
        for port in &ports {
            let which = gate.enter(port)?;
            if let Some(other) = new
                .iter()
                .find(|one| one.device == own.id && one.members.contains(port))
            {
                return Err(in_bundle(own, &own.interfaces[which], other));
            }
            let after = edit.devices.entry(rank).or_insert_with(|| own.clone());
            let given = after.interfaces[which].vlans.take();
            vlans = vlans.or(given);
        }
        let others = document.aggregates().iter().chain(&new);
        let name = checked_name(&end.name, own, others)?;
        new.push(Aggregate {
            vlans,
            lacp,
            ..Aggregate::new(ids.draw("g", &mut taken), own.id.clone(), name, ports)
        });
    }
    add::room(document, &[(Counted::Aggregates, new.len())])?;
    let mut done = edit.finish();
    done.report.aggregates = new.iter().map(|one| one.name.clone()).collect();
    done.patch.aggregates = add::after(document.aggregates().len(), new);
    Ok(done)
}

pub fn rename(document: &Document, id: &ObjectId, name: &str) -> Result<Transaction, Refusal> {
    let (rank, own) = bundle(document, id)?;
    // Un fichier peut porter un nom vide, ou deux fois le même : le laisser ainsi n'est pas une faute.
    if one_line(name) == one_line(&own.name) {
        return Ok(Transaction::default());
    }
    let (_, whose) = device(document, &own.device)?;
    let others = document.aggregates().iter().filter(|one| one.id != *id);
    let name = checked_name(name, whose, others)?;
    let mut edit = Edit::new(document);
    edit.aggregates.insert(rank, Aggregate { name, ..own.clone() });
    Ok(edit.finish())
}

/// Un seul bout change : l'équipement d'en face se règle chez lui.
pub fn negotiate(document: &Document, id: &ObjectId, lacp: Option<Lacp>) -> Result<Transaction, Refusal> {
    let (rank, own) = bundle(document, id)?;
    if own.lacp == lacp {
        return Ok(Transaction::default());
    }
    let mut edit = Edit::new(document);
    edit.aggregates.insert(rank, Aggregate { lacp, ..own.clone() });
    Ok(edit.finish())
}

/// Ceux qui restent gardent leur ordre, les nouveaux viennent ensuite.
pub fn set_members(document: &Document, id: &ObjectId, ports: &[ObjectId]) -> Result<Transaction, Refusal> {
    let (rank, own) = bundle(document, id)?;
    let (place, whose) = device(document, &own.device)?;
    let stay = own.members.iter().filter(|port| ports.contains(port));
    let members = once(stay.chain(ports));
    if members == own.members {
        return Ok(Transaction::default());
    }
    check_count(members.len())?;
    let mut edit = Edit::new(document);
    let after = edit.devices.entry(place).or_insert_with(|| whose.clone());
    let gate = Gate::new(document, whose);
    for port in members.iter().filter(|port| !own.members.contains(port)) {
        let which = gate.enter(port)?;
        if own.vlans.is_some() {
            after.interfaces[which].vlans = None;
        }
    }
    let gone: Vec<&ObjectId> = own
        .members
        .iter()
        .filter(|port| !members.contains(port))
        .collect();
    leave(document, own, after, &gone);
    edit.aggregates.insert(
        rank,
        Aggregate {
            members,
            ..own.clone()
        },
    );
    Ok(edit.finish())
}

/// L'agrégat s'en va, ses ports restent. L'autre bout de ses câbles garde le sien.
pub fn undo(document: &Document, id: &ObjectId) -> Result<Transaction, Refusal> {
    let (rank, own) = bundle(document, id)?;
    let (place, whose) = device(document, &own.device)?;
    let mut edit = Edit::new(document);
    let after = edit.devices.entry(place).or_insert_with(|| whose.clone());
    leave(document, own, after, &own.members.iter().collect::<Vec<_>>());
    let mut done = edit.finish();
    done.patch.aggregates = vec![Change::removed(rank, own.clone())];
    done.report = Report {
        aggregates: vec![own.name.clone()],
        ..Report::default()
    };
    Ok(done)
}

/// Un agrégat et son rang.
fn bundle<'a>(document: &'a Document, id: &ObjectId) -> Result<(usize, &'a Aggregate), Refusal> {
    let mut all = document.aggregates().iter().enumerate();
    all.find(|(_, one)| one.id == *id)
        .ok_or_else(|| Refusal::UnknownObject(id.clone()))
}

/// Ces ports sortent de cet agrégat : ses VLAN s'écrivent sur eux. S'il n'en a pas, chacun garde les siens. Ceux d'un port qui suit un
/// autre agrégat ne venaient pas de celui-ci.
fn leave(document: &Document, own: &Aggregate, device: &mut Device, ports: &[&ObjectId]) {
    if own.vlans.is_none() {
        return;
    }
    let follows =
        |port: &ObjectId| vlan_owner(document, &own.device, port).is_some_and(|one| one.id == own.id);
    for port in &mut device.interfaces {
        if ports.contains(&&port.id) && follows(&port.id) {
            port.vlans.clone_from(&own.vlans);
        }
    }
}

/// Ce qui laisse un port d'un équipement entrer dans un agrégat. Le schéma ne se parcourt qu'une fois pour tous ses ports.
struct Gate<'a> {
    device: &'a Device,
    usage: Usage<'a>,
    /// L'agrégat que suit chaque port : le premier.
    owners: HashMap<&'a ObjectId, &'a Aggregate>,
}

impl<'a> Gate<'a> {
    fn new(document: &'a Document, device: &'a Device) -> Self {
        let mut owners = HashMap::new();
        for one in document.aggregates().iter().filter(|one| one.device == device.id) {
            for port in &one.members {
                owners.entry(port).or_insert(one);
            }
        }
        Self {
            device,
            usage: Usage::new(document, device, None),
            owners,
        }
    }

    /// Le rang de ce port, s'il peut entrer.
    fn enter(&self, id: &ObjectId) -> Result<usize, Refusal> {
        let which = device::port(self.device, id)?;
        let port = &self.device.interfaces[which];
        self.stop(port).map_or(Ok(which), Err)
    }

    /// Pourquoi ce port n'entre pas.
    fn stop(&self, port: &Interface) -> Option<Refusal> {
        if let Some(other) = self.owners.get(&port.id) {
            return Some(in_bundle(self.device, port, other));
        }
        let cables = self.usage.cable_count(&port.id) + usize::from(port.wired_elsewhere);
        let block = if port.kind == PortKind::Radio {
            PortBlock::Radio
        } else if !matches!(port.nature, PortNature::Physical | PortNature::Virtual) {
            PortBlock::Logical
        } else if cables > 1 {
            // Ses autres câbles prendraient les VLAN de l'agrégat.
            PortBlock::Taken
        } else {
            return None;
        };
        Some(Refusal::NotBundled {
            port: port.name.clone(),
            block,
        })
    }
}

/// Un port de l'équipement d'un agrégat, pour choisir ceux qu'il réunit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemberChoice {
    /// Le port.
    pub id: ObjectId,
    /// Son nom.
    pub name: String,
    /// Il y est.
    pub is_in: bool,
    /// Pourquoi il ne peut ni entrer ni sortir.
    pub block: Option<Refusal>,
}

/// Tous les ports qu'un agrégat réunit ou pourrait réunir, dans l'ordre où ils se lisent.
///
/// # Errors
/// Un agrégat inconnu.
pub fn member_choices(document: &Document, id: &ObjectId) -> Result<Vec<MemberChoice>, Refusal> {
    let (_, own) = bundle(document, id)?;
    let (_, whose) = device(document, &own.device)?;
    let gate = Gate::new(document, whose);
    let members: HashSet<&ObjectId> = own.members.iter().collect();
    let ports = natural(&whose.interfaces).into_iter();
    let ports = ports.filter_map(|rank| whose.interfaces.get(rank));
    let choice = |port: &Interface| {
        let is_in = members.contains(&port.id);
        let block = if is_in {
            (members.len() <= MIN_MEMBERS).then_some(Refusal::TooFewMembers)
        } else {
            let is_full = members.len() >= MAX_MEMBERS;
            gate.stop(port).or(is_full.then_some(Refusal::TooManyMembers))
        };
        MemberChoice {
            id: port.id.clone(),
            name: port.name.clone(),
            is_in,
            block,
        }
    };
    Ok(ports.map(choice).collect())
}

fn in_bundle(device: &Device, port: &Interface, bundle: &Aggregate) -> Refusal {
    Refusal::InBundle {
        device: device.name.clone(),
        port: port.name.clone(),
        bundle: bundle.name.clone(),
    }
}

fn check_count(ports: usize) -> Result<(), Refusal> {
    match ports {
        ..MIN_MEMBERS => Err(Refusal::TooFewMembers),
        MIN_MEMBERS..=MAX_MEMBERS => Ok(()),
        _ => Err(Refusal::TooManyMembers),
    }
}

fn checked_name<'a>(
    name: &str,
    device: &Device,
    mut others: impl Iterator<Item = &'a Aggregate>,
) -> Result<String, Refusal> {
    let name = one_line(name);
    if name.is_empty() {
        return Err(Refusal::EmptyBundleName);
    }
    if name.chars().nth(MAX_SHORT_TEXT).is_some() {
        return Err(Refusal::BundleNameTooLong);
    }
    if others.any(|one| one.device == device.id && same_name(&one.name) == same_name(&name)) {
        return Err(Refusal::BundleNameTaken {
            device: device.name.clone(),
            name,
        });
    }
    Ok(name)
}

/// Un équipement lit « po1 » et « Po1 » comme le même agrégat.
fn same_name(name: &str) -> String {
    one_line(name).to_lowercase()
}

/// Les ports d'un équipement, dans l'ordre où ils se lisent.
fn order(device: &Device) -> Vec<&ObjectId> {
    let ranks = natural(&device.interfaces).into_iter();
    ranks
        .filter_map(|rank| device.interfaces.get(rank))
        .map(|port| &port.id)
        .collect()
}

/// Chacun une seule fois, à sa première place.
fn once<'a>(ports: impl Iterator<Item = &'a ObjectId>) -> Vec<ObjectId> {
    let mut seen = HashSet::new();
    ports.filter(|port| seen.insert(*port)).cloned().collect()
}
