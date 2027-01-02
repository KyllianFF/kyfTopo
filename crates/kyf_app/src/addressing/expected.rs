//! Dans quel VLAN est une adresse, d'après les câbles du schéma.
//!
//! Un port d'accès le dit, à un bout ou à l'autre du câble. Une interface de VLAN et une sous-interface le disent elles-mêmes. Un trunk, lui,
//! en porte plusieurs, et ne dit rien de celui de l'adresse.

use super::Holder;
use crate::addresses::is_outside;
use crate::legend::Ends;
use crate::review::voice;
use kyf_model::{Document, Interface, PortMode, PortNature, PortVlans, VlanId};
use std::collections::HashMap;

/// Le VLAN d'un port, et celui de la voix, qui y passe aussi.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Own {
    pub vlan: VlanId,
    pub voice: Option<VlanId>,
    /// Vrai si c'est l'interface elle-même qui le dit.
    pub is_inside: bool,
}

/// Le VLAN de chaque endroit où une adresse peut s'écrire, quand le schéma le dit.
#[derive(Debug, Default)]
pub(super) struct Expected(HashMap<Holder, Own>);

impl Expected {
    pub(super) fn new(document: &Document) -> Self {
        let ends = Ends::new(document);
        let mut all: HashMap<Holder, Own> = HashMap::new();
        // Pour l'adresse de gestion : ce que disent tous les câbles de l'équipement, s'ils disent la même chose.
        let mut whole: HashMap<usize, Option<Own>> = HashMap::new();
        for link in document.links() {
            for (near, far) in [(&link.a, &link.b), (&link.b, &link.a)] {
                let Some(device) = document.rank(&near.device) else {
                    continue;
                };
                if is_outside(&document.devices()[device]) {
                    continue;
                }
                let own = ends.of(near).or_else(|| ends.of(far)).and_then(access);
                let said = whole.entry(device).or_insert(own);
                if *said != own {
                    *said = None;
                }
                let ports = &document.devices()[device].interfaces;
                let port = near.interface.as_ref();
                let port = port.and_then(|port| ports.iter().position(|own| own.id == *port));
                if let (Some(port), Some(own)) = (port, own) {
                    let port = Some(port);
                    all.entry(Holder { device, port }).or_insert(own);
                }
            }
        }
        for (device, own) in whole {
            if let Some(own) = own {
                all.insert(Holder { device, port: None }, own);
            }
        }
        for (device, own) in document.devices().iter().enumerate() {
            let ports = own.interfaces.iter().enumerate();
            for (port, own) in ports.filter(|_| !is_outside(own)) {
                if let Some(own) = inside(own) {
                    let port = Some(port);
                    all.insert(Holder { device, port }, own);
                }
            }
        }
        Self(all)
    }

    pub(super) fn of(&self, holder: Holder) -> Option<Own> {
        self.0.get(&holder).copied()
    }
}

/// Le VLAN d'un port d'accès.
fn access(vlans: &PortVlans) -> Option<Own> {
    let vlan = vlans.untagged.filter(|_| vlans.mode == PortMode::Access)?;
    Some(Own {
        vlan,
        voice: voice(vlans),
        is_inside: false,
    })
}

/// Celui d'une interface de VLAN, ou d'une sous-interface qui n'en a qu'un.
fn inside(port: &Interface) -> Option<Own> {
    let vlans = port.vlans.as_ref()?;
    let vlan = match port.nature {
        PortNature::Vlan => vlans.untagged?,
        PortNature::SubInterface => match (vlans.untagged, &vlans.tagged) {
            (Some(own), None) => own,
            (None, Some(list)) => {
                let set = crate::review::VlanSet::new(list);
                let mut all = (!set.is_all()).then(|| set.numbers())?;
                let first = all.next()?;
                all.next().is_none().then(|| VlanId::new(first))??
            }
            _ => return None,
        },
        _ => return None,
    };
    Some(Own {
        vlan,
        voice: None,
        is_inside: true,
    })
}
