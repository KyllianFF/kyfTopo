//! Régler des ports : leur nom, leur débit, s'ils sont coupés, et leurs VLAN.

use crate::device::{port, replaced};
use crate::{
    Ids, PortSetting, PortUse, Refusal, Report, Side, Transaction, VlanChoice, VlanSetting, add, device,
    free_name,
};
use kyf_model::{
    Aggregate, Change, Counted, Device, Document, End, Interface, MAX_DETAIL, MAX_INTERFACES, MAX_SHORT_TEXT,
    ObjectId, Patch, PortKind, PortMode, PortVlans, VlanId, VlanList, noted, one_line,
};
use std::collections::{BTreeMap, HashMap, HashSet};

pub fn rename(
    document: &Document,
    id: &ObjectId,
    port_id: &ObjectId,
    name: &str,
) -> Result<Transaction, Refusal> {
    let (rank, before) = device(document, id)?;
    let which = port(before, port_id)?;
    let name = one_line(name);
    let mut after = before.clone();
    let Some(own) = after.interfaces.get_mut(which) else {
        return Ok(Transaction::default());
    };
    // Un port lu dans un fichier peut n'avoir aucun nom : le laisser ainsi n'est pas une faute.
    if name == one_line(&own.name) {
        return Ok(Transaction::default());
    }
    if name.is_empty() {
        return Err(Refusal::EmptyPortName);
    }
    if name.chars().nth(MAX_SHORT_TEXT).is_some() {
        return Err(Refusal::PortNameTooLong);
    }
    own.name = name;
    Ok(replaced(rank, before, after))
}

/// Un port libre, à la suite des autres.
pub fn add(document: &Document, id: &ObjectId, ids: &mut Ids) -> Result<Transaction, Refusal> {
    let (rank, before) = device(document, id)?;
    if before.interfaces.len() >= MAX_INTERFACES {
        return Err(Refusal::TooMany {
            what: Counted::Interfaces,
            most: MAX_INTERFACES,
        });
    }
    add::room(document, &[(Counted::Interfaces, 1)])?;
    let mut taken = Ids::taken(document);
    taken.extend(before.interfaces.iter().map(|port| port.id.clone()));
    let new = Interface {
        kind: usual_kind(before),
        ..Interface::new(
            ids.draw("i", &mut taken),
            next_name(before).unwrap_or_else(|| free_name(before)),
        )
    };
    let port = Some(new.id.clone());
    let mut after = before.clone();
    after.interfaces.push(new);
    Ok(Transaction {
        report: Report {
            port,
            ..Report::default()
        },
        ..replaced(rank, before, after)
    })
}

/// Le nom qui suit celui du dernier port numéroté : « 1/29 » après « 1/28 ». `None` : aucun ne l'est.
fn next_name(device: &Device) -> Option<String> {
    let (start, number) = device.interfaces.iter().rev().find_map(|port| {
        let start = port.name.trim_end_matches(|sign: char| sign.is_ascii_digit());
        let number: u64 = port.name.get(start.len()..)?.parse().ok()?;
        Some((start, number))
    })?;
    let names: HashSet<&str> = device.interfaces.iter().map(|port| port.name.as_str()).collect();
    let next = (number.checked_add(1)?..=u64::MAX).map(|number| format!("{start}{number}"));
    let mut free = next.filter(|name| !names.contains(name.as_str()));
    free.next().filter(|name| name.chars().count() <= MAX_SHORT_TEXT)
}

/// Le genre de la plupart de ses ports ; à égalité, celui du premier. Le Wi-Fi ne compte pas : il n'a pas de prise.
fn usual_kind(device: &Device) -> PortKind {
    let kinds = || device.interfaces.iter().map(|port| port.kind);
    let count = |kind| kinds().filter(|one| *one == kind).count();
    let mut best = (PortKind::default(), 0);
    let mut seen: Vec<PortKind> = Vec::new();
    for kind in kinds().filter(|kind| *kind != PortKind::Radio) {
        if !seen.contains(&kind) {
            seen.push(kind);
            let count = count(kind);
            if count > best.1 {
                best = (kind, count);
            }
        }
    }
    best.0
}

/// Ce qui retient ce port ; `None` : il peut partir. Le retirer emporterait sinon un bout de câble, ou un port de l'agrégat.
pub fn port_use(document: &Document, device: &ObjectId, port: &Interface) -> Option<PortUse> {
    let is_here = |end: &End| end.device == *device && end.interface.as_ref() == Some(&port.id);
    let other = document.links().iter().find_map(|link| {
        let other = is_here(&link.a).then_some(&link.b);
        other.or_else(|| is_here(&link.b).then_some(&link.a))
    });
    if let Some(other) = other {
        let other = document.device(&other.device);
        return Some(PortUse::Cable(
            other.map_or_else(String::new, |other| other.name.clone()),
        ));
    }
    if port.wired_elsewhere {
        return Some(PortUse::OtherPage);
    }
    vlan_owner(document, device, &port.id).map(|one| PortUse::Bundle(one.name.clone()))
}

pub fn remove(document: &Document, id: &ObjectId, port_id: &ObjectId) -> Result<Transaction, Refusal> {
    let (rank, before) = device(document, id)?;
    let which = port(before, port_id)?;
    let mut after = before.clone();
    let own = after.interfaces.remove(which);
    match port_use(document, id, &own) {
        Some(by) => Err(Refusal::PortInUse { port: own.name, by }),
        None => Ok(replaced(rank, before, after)),
    }
}

/// Le même réglage pour tous ces ports, d'un seul pas.
pub fn plan(
    document: &Document,
    id: &ObjectId,
    ports: &[ObjectId],
    setting: &PortSetting,
) -> Result<Transaction, Refusal> {
    let (rank, before) = device(document, id)?;
    let ranks = before.interfaces.iter().enumerate();
    let ranks: HashMap<&ObjectId, usize> = ranks.map(|(rank, port)| (&port.id, rank)).collect();
    let mut edit = Edit::new(document);
    let note = match setting {
        PortSetting::Description(text) => one_line(text),
        _ => String::new(),
    };
    if note.chars().nth(MAX_DETAIL).is_some() {
        return Err(Refusal::DetailTooLong { most: MAX_DETAIL });
    }
    for id in ports {
        let which = *ranks.get(id).ok_or_else(|| Refusal::UnknownPort {
            device: before.id.clone(),
            port: id.clone(),
        })?;
        if let PortSetting::Vlans(vlans) = setting {
            edit.set_vlans((rank, before), which, vlans);
            continue;
        }
        let after = edit.devices.entry(rank).or_insert_with(|| before.clone());
        let Some(port) = after.interfaces.get_mut(which) else {
            continue;
        };
        match setting {
            PortSetting::Disabled(disabled) => port.disabled = *disabled,
            PortSetting::Speed(speed) => port.speed = *speed,
            PortSetting::Description(_) => describe(port, &note),
            PortSetting::Vlans(_) => {}
        }
    }
    Ok(edit.finish())
}

/// Le reste de ce que l'on en note ne bouge pas. La même à l'œil : ce qu'un autre logiciel a écrit reste tel quel.
fn describe(port: &mut Interface, text: &str) {
    let mut own = port.details.as_deref().cloned().unwrap_or_default();
    if one_line(&own.description) != text {
        text.clone_into(&mut own.description);
        port.details = noted(own);
    }
}

/// Les VLAN de ces câbles : les deux bouts de chacun, d'un seul pas.
pub fn set_link_vlans(
    document: &Document,
    chosen: &HashSet<&ObjectId>,
    setting: &VlanSetting,
) -> Result<Transaction, Refusal> {
    let mut edit = Edit::new(document);
    for link in document.links().iter().filter(|link| chosen.contains(&link.id)) {
        for (
            side,
            End {
                device: id,
                interface,
            },
        ) in [(Side::Source, &link.a), (Side::Destination, &link.b)]
        {
            let (rank, device) = device(document, id)?;
            // Un vieux fichier peut nommer un port que l'équipement n'a plus.
            let interface = interface.as_ref().and_then(|id| port(device, id).ok());
            edit.set_vlans(
                (rank, device),
                interface.ok_or(Refusal::NoPort { side })?,
                setting,
            );
        }
    }
    Ok(edit.finish())
}

/// L'agrégat qui dit les VLAN de ce port, à sa place, même s'il n'en a aucun. `None` : ce sont les siens. Un port de deux agrégats suit
/// le premier, comme sur le plan.
pub fn vlan_owner<'a>(document: &'a Document, device: &ObjectId, port: &ObjectId) -> Option<&'a Aggregate> {
    let mut all = document.aggregates().iter();
    all.find(|one| one.device == *device && one.members.contains(port))
}

/// Ce qui change, et une seule fois : deux câbles peuvent toucher le même équipement, deux ports le même agrégat.
pub struct Edit<'a> {
    document: &'a Document,
    pub devices: BTreeMap<usize, Device>,
    pub aggregates: BTreeMap<usize, Aggregate>,
    /// L'agrégat de chaque port.
    owners: HashMap<(&'a ObjectId, &'a ObjectId), usize>,
}

impl<'a> Edit<'a> {
    pub fn new(document: &'a Document) -> Self {
        let mut owners = HashMap::new();
        for (rank, one) in document.aggregates().iter().enumerate() {
            for port in &one.members {
                owners.entry((&one.device, port)).or_insert(rank);
            }
        }
        Self {
            document,
            devices: BTreeMap::new(),
            aggregates: BTreeMap::new(),
            owners,
        }
    }

    pub fn set_vlans(&mut self, (rank, device): (usize, &'a Device), port: usize, setting: &VlanSetting) {
        let Some(id) = device.interfaces.get(port).map(|port| &port.id) else {
            return;
        };
        let owner = self.owners.get(&(&device.id, id)).copied();
        let owner = owner.and_then(|rank| Some((rank, self.document.aggregates().get(rank)?)));
        // Le plan ne lit que lui, même sans VLAN. Ceux que le port garde ne changent pas.
        if let Some((rank, aggregate)) = owner {
            let after = self.aggregates.entry(rank).or_insert_with(|| aggregate.clone());
            set(&mut after.vlans, setting);
            return;
        }
        let after = self.devices.entry(rank).or_insert_with(|| device.clone());
        if let Some(port) = after.interfaces.get_mut(port) {
            set(&mut port.vlans, setting);
        }
    }

    pub fn finish(self) -> Transaction {
        fn all<T: Clone + PartialEq>(before: &[T], after: BTreeMap<usize, T>) -> Vec<Change<T>> {
            let changes = after.into_iter().filter_map(|(rank, after)| {
                let before = before.get(rank)?;
                (after != *before).then(|| Change::replaced(rank, before.clone(), after))
            });
            changes.collect()
        }
        Transaction {
            patch: Patch {
                devices: all(self.document.devices(), self.devices),
                aggregates: all(self.document.aggregates(), self.aggregates),
                ..Patch::default()
            },
            ..Transaction::default()
        }
    }
}

/// Ce VLAN tagué de plus. Déjà là, ou non tagué, il y passe : rien ne change. Une liste gardée par un port en accès compte de nouveau.
///
/// Un trunk sans liste ne dit pas ce qu'il porte : un oubli, ou tous. Lui en écrire une d'un seul VLAN lui retirerait les autres : il reste.
fn also_tag(vlans: &mut Option<PortVlans>, vlan: VlanId) {
    let own = vlans.clone().unwrap_or_default();
    let counts = vlans.as_ref().is_some_and(|own| own.mode != PortMode::Access);
    let has = own.tagged.as_ref().is_some_and(|list| lists(list, vlan));
    if own.untagged == Some(vlan) || counts && (has || own.tagged.is_none()) {
        return;
    }
    let tagged = if has {
        own.tagged.clone()
    } else {
        joined(own.tagged.as_ref(), vlan)
    };
    if tagged.is_none() {
        return;
    }
    let mode = if counts { own.mode } else { PortMode::Trunk };
    *vlans = Some(PortVlans { mode, tagged, ..own });
}

/// Ce que deviennent ces VLAN avec ce réglage.
pub fn vlans_after(before: Option<&PortVlans>, setting: &VlanSetting) -> Option<PortVlans> {
    let mut after = before.cloned();
    set(&mut after, setting);
    after
}

/// Cette liste avec ce VLAN, à sa place. `None` si elle n'a plus de place.
fn joined(list: Option<&VlanList>, vlan: VlanId) -> Option<VlanList> {
    let text = list.map(ToString::to_string).unwrap_or_default();
    let mut parts: Vec<String> = text
        .split(',')
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect();
    let starts = |part: &String| part.split('-').next().and_then(|first| first.parse::<u16>().ok());
    let after = parts.iter().position(|part| starts(part) > Some(vlan.number()));
    parts.insert(after.unwrap_or(parts.len()), vlan.to_string());
    VlanList::parse(&parts.join(","))
}

/// Vrai si cette liste a ce VLAN.
fn lists(list: &VlanList, vlan: VlanId) -> bool {
    let (text, vlan) = (list.to_string(), vlan.number());
    let mut parts = text.split(',').filter_map(|part| {
        let (first, last) = part.split_once('-').unwrap_or((part, part));
        Some(first.parse::<u16>().ok()?..=last.parse().ok()?)
    });
    parts.any(|part| part.contains(&vlan))
}

/// Ce que le réglage ne dit pas reste : la liste taguée d'un port remis en accès revient avec le trunk.
fn set(vlans: &mut Option<PortVlans>, setting: &VlanSetting) {
    // Sans VLAN pour le port, seule la voix se règle : son mode ne regarde pas ce réglage.
    if let VlanSetting::AccessWith {
        untagged: VlanChoice::Kept,
        voice,
    } = setting
    {
        if let VlanChoice::Is(voice) = voice {
            set(vlans, &VlanSetting::Voice(*voice));
        }
        return;
    }
    if let VlanSetting::AlsoTagged(vlan) = setting {
        also_tag(vlans, *vlan);
        return;
    }
    let is_empty = matches!(
        setting,
        VlanSetting::Untagged(None) | VlanSetting::Tagged(None) | VlanSetting::Voice(None)
    );
    if *setting == VlanSetting::Unset || is_empty && vlans.is_none() {
        *vlans = None;
        return;
    }
    let own = vlans.get_or_insert_default();
    match setting {
        VlanSetting::Unset | VlanSetting::AlsoTagged(_) => {}
        VlanSetting::Mode(mode) => own.mode = *mode,
        VlanSetting::Access(untagged) => (own.mode, own.untagged) = (PortMode::Access, *untagged),
        VlanSetting::Trunk(tagged) => {
            (own.mode, own.tagged) = (PortMode::Trunk, tagged.clone());
        }
        VlanSetting::Untagged(untagged) => own.untagged = *untagged,
        VlanSetting::Tagged(tagged) => {
            // En accès, elle ne compterait pas : rien ne se verrait.
            if tagged.is_some() && own.mode == PortMode::Access {
                own.mode = PortMode::Trunk;
            }
            own.tagged.clone_from(tagged);
        }
        VlanSetting::Voice(voice) => own.voice = *voice,
        VlanSetting::AccessWith { untagged, voice } => {
            own.mode = PortMode::Access;
            for (own, choice) in [(&mut own.untagged, untagged), (&mut own.voice, voice)] {
                if let VlanChoice::Is(vlan) = choice {
                    *own = *vlan;
                }
            }
        }
    }
}
