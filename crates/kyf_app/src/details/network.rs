//! L'onglet « Réseau » d'un équipement (planche 2T) : le masque et la plage sous son adresse, ce qui étonne dans sa passerelle, et les
//! VLAN que disent ses ports.

use super::{address_doubt, quoted};
use crate::addresses::{self, Written};
use crate::addressing::{Addressing, Subnet};
use crate::legend::{declared, tagged};
use crate::review::{VlanSet, voice};
use crate::texts::count;
use kyf_model::{Device, Document, ObjectId, PortVlans, VlanId, one_line};
use kyf_scene::Token;
use std::collections::{BTreeMap, HashMap};
use std::net::{IpAddr, Ipv4Addr};

/// Le titre des VLAN de ses ports.
pub const PORT_VLANS: &str = "VLAN de ses ports";
/// Ce qui s'y lit quand il n'y en a pas.
pub const NO_PORT_VLAN: &str = "Aucun VLAN.";
/// Combien se montrent d'abord.
pub const MOST_PORT_VLANS: usize = 24;

/// Une liste de VLAN plus longue, en signes, ne s'écrit pas dans une phrase.
const MOST_LIST: usize = 30;

/// Sous une adresse : son masque en toutes lettres, et la plage déclarée où elle tombe. Le milieu est le masque. `None` : elle ne se lit
/// pas, ou rien n'est à en dire. Une adresse tapée se lit aussi.
pub fn mask_note(address: &str, addressing: Option<&Addressing>) -> Option<[String; 3]> {
    let Written { address, prefix } = addresses::read(&one_line(address)).ok()?;
    let range = addressing.and_then(|own| {
        let vlan = own.ranges.get(own.range_of(address)?)?.vlan.as_ref()?;
        Some(match &vlan.name {
            Some(name) => format!("dans {}, VLAN {}.", quoted(name), vlan.number),
            None => format!("dans le VLAN {}.", vlan.number),
        })
    });
    let mask = prefix.map(|prefix| match address {
        IpAddr::V4(_) => {
            let bits = u32::MAX.checked_shl(32 - prefix.min(32)).unwrap_or(0);
            ("Masque ", Ipv4Addr::from_bits(bits).to_string(), "")
        }
        IpAddr::V6(_) => ("", prefix.to_string(), " bits de réseau"),
    });
    match (mask, range) {
        (None, None) => None,
        (None, Some(range)) => Some([capital(&range), String::new(), String::new()]),
        (Some((before, mask, after)), None) => Some([before.to_owned(), mask, format!("{after}.")]),
        (Some((before, mask, after)), Some(range)) => {
            Some([before.to_owned(), mask, format!("{after} · {range}")])
        }
    }
}

fn capital(text: &str) -> String {
    let mut signs = text.chars();
    let first = signs.next().into_iter().flat_map(char::to_uppercase);
    first.chain(signs).collect()
}

/// Ce qui étonne dans une passerelle : elle ne se lit pas, ou n'est pas dans le sous-réseau de l'adresse de gestion. Ce n'est jamais un
/// refus. Sans son masque, ou dans l'autre famille, on ne sait pas.
pub fn gateway_doubt(device: &Device, text: &str) -> Option<String> {
    let is_on_link = |own: IpAddr| matches!(own, IpAddr::V6(own) if own.is_unicast_link_local());
    let own = device
        .address
        .as_deref()
        .and_then(|text| addresses::read(&one_line(text)).ok());
    // Une adresse de gestion en `fe80::` ne dit rien du sous-réseau.
    let own = own.filter(|own| !is_on_link(own.address)).and_then(|own| {
        // `/32` et `/128` ne disent que l'équipement lui-même.
        let most = if own.address.is_ipv4() { 32 } else { 128 };
        Subnet::of(own.address, own.prefix.filter(|prefix| *prefix < most)?)
    });
    let line = one_line(text);
    let mut parts = line
        .split([',', ';'])
        .map(str::trim)
        .filter(|part| !part.is_empty());
    parts.find_map(|part| {
        // Une passerelle en `fe80::` est sur le lien, quel que soit le sous-réseau. Elle peut dire sa carte : « fe80::1%eth0 ».
        let bare = part.split('%').next().unwrap_or(part);
        if addresses::read(bare).is_ok_and(|own| is_on_link(own.address)) {
            return None;
        }
        let Ok(Written { address, .. }) = addresses::read(part) else {
            return address_doubt(part);
        };
        let own = own.as_ref().filter(|own| own.is_six() == address.is_ipv6())?;
        (!own.has(address)).then(|| format!("{address} n'est pas dans {own}."))
    })
}

/// Un VLAN que disent des ports de l'équipement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortVlan {
    /// Son numéro.
    pub number: VlanId,
    /// Son nom, peut-être vide. `None` : le schéma ne le déclare pas.
    pub name: Option<String>,
    /// La teinte de sa couleur.
    pub shade: Option<Token>,
    /// Combien de ports le portent.
    pub ports: usize,
}

impl PortVlan {
    /// Ce qui suit le numéro.
    pub fn shown_name(&self) -> &str {
        self.name.as_deref().unwrap_or_default()
    }

    /// « VLAN 10, Bureaux, 12 ports ».
    pub fn spoken(&self) -> String {
        let name = match self.name.as_deref() {
            None => ", pas déclaré".to_owned(),
            Some("") => String::new(),
            Some(name) => format!(", {name}"),
        };
        format!("VLAN {}{name}, {}", self.number, ports(self.ports))
    }
}

/// Les VLAN des ports d'un équipement : ils se déduisent d'eux, et ne peuvent pas les contredire.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PortsVlans {
    /// Par numéro.
    pub all: Vec<PortVlan>,
    /// Combien de ports les portent tous, sans en nommer.
    pub open: usize,
    /// Ceux dont la plage est trop longue pour se nommer numéro par numéro, et n'est pourtant pas « tous » : `2-1001`. Chaque liste, et
    /// combien de ports l'ont.
    pub wide: BTreeMap<String, usize>,
}

impl PortsVlans {
    /// Vrai si aucun port n'en porte.
    pub fn is_empty(&self) -> bool {
        self.all.is_empty() && self.open == 0 && self.wide.is_empty()
    }

    /// « Tous les VLAN passent par 2 ports. Les VLAN 2-1001 passent par 1 port. »
    pub fn open_note(&self) -> Option<String> {
        let whole = (self.open > 0).then(|| format!("Tous les VLAN passent par {}.", ports(self.open)));
        let many = ports(self.wide.values().sum());
        let mut lists = self.wide.keys();
        let wide = match (lists.next(), lists.next()) {
            (None, _) => None,
            (Some(list), None) if list.len() <= MOST_LIST => {
                Some(format!("Les VLAN {list} passent par {many}."))
            }
            _ => Some(format!("De longues plages de VLAN passent par {many}.")),
        };
        let parts: Vec<String> = whole.into_iter().chain(wide).collect();
        (!parts.is_empty()).then(|| parts.join(" "))
    }
}

/// « 1 port », « 12 ports ».
pub(super) fn ports(number: usize) -> String {
    let end = if number == 1 { "" } else { "s" };
    format!("{} port{end}", count(number))
}

/// Ce que dit chaque port : l'agrégat d'abord, même sans VLAN, puis le port lui-même.
pub(super) fn said<'a>(
    document: &'a Document,
    device: &'a Device,
) -> impl Iterator<Item = (&'a ObjectId, Option<&'a PortVlans>)> {
    let mut bundles: HashMap<&ObjectId, Option<&PortVlans>> = HashMap::new();
    for bundle in document.aggregates().iter().filter(|one| one.device == device.id) {
        for port in &bundle.members {
            bundles.entry(port).or_insert(bundle.vlans.as_ref());
        }
    }
    device.interfaces.iter().map(move |port| {
        let own = bundles.get(&port.id).copied();
        (&port.id, own.unwrap_or(port.vlans.as_ref()))
    })
}

/// Les VLAN des ports de cet équipement.
pub fn port_vlans(document: &Document, id: &ObjectId) -> PortsVlans {
    let Some(device) = document.device(id) else {
        return PortsVlans::default();
    };
    let declared = declared(document);
    let mut all: BTreeMap<u16, PortVlan> = BTreeMap::new();
    let (mut open, mut wide) = (0, BTreeMap::new());
    for (_, vlans) in said(document, device) {
        let Some(vlans) = vlans else { continue };
        let mut own = tagged(vlans).map(VlanSet::new).unwrap_or_default();
        if own.is_all() {
            if own.is_whole_with(vlans) {
                open += 1;
            } else if let Some(list) = tagged(vlans) {
                *wide.entry(list.to_string()).or_default() += 1;
            }
            own = VlanSet::default();
        }
        for vlan in [vlans.untagged, voice(vlans)].into_iter().flatten() {
            own.put(vlan);
        }
        for number in own.numbers().filter_map(VlanId::new) {
            let known = all.entry(number.number()).or_insert_with(|| {
                let known = declared.get(&number);
                PortVlan {
                    number,
                    name: known.map(|vlan| one_line(&vlan.name)),
                    shade: known.and_then(|vlan| vlan.color).map(super::shade),
                    ports: 0,
                }
            });
            known.ports += 1;
        }
    }
    PortsVlans {
        all: all.into_values().collect(),
        open,
        wide,
    }
}
