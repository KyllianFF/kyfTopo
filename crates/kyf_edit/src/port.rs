//! Régler des ports : leur nom, leur débit, s'ils sont coupés, et leurs VLAN.

use crate::device::{port, replaced};
use crate::{PortSetting, Refusal, Side, Transaction, VlanSetting, device};
use kyf_model::{
    Aggregate, Change, Device, Document, End, MAX_SHORT_TEXT, ObjectId, Patch, PortMode, PortVlans, one_line,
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
            PortSetting::Vlans(_) => {}
        }
    }
    Ok(edit.finish())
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
struct Edit<'a> {
    document: &'a Document,
    devices: BTreeMap<usize, Device>,
    aggregates: BTreeMap<usize, Aggregate>,
    /// L'agrégat de chaque port.
    owners: HashMap<(&'a ObjectId, &'a ObjectId), usize>,
}

impl<'a> Edit<'a> {
    fn new(document: &'a Document) -> Self {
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

    fn set_vlans(&mut self, (rank, device): (usize, &'a Device), port: usize, setting: &VlanSetting) {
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

    fn finish(self) -> Transaction {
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

/// Ce que le réglage ne dit pas reste : la liste taguée d'un port remis en accès revient avec le trunk.
fn set(vlans: &mut Option<PortVlans>, setting: &VlanSetting) {
    let is_empty = matches!(setting, VlanSetting::Untagged(None) | VlanSetting::Tagged(None));
    if *setting == VlanSetting::Unset || is_empty && vlans.is_none() {
        *vlans = None;
        return;
    }
    let own = vlans.get_or_insert_default();
    match setting {
        VlanSetting::Unset => {}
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
    }
}
