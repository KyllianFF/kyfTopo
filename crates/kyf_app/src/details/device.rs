//! Un équipement dans le tiroir : « Général » et « Réseau ».

use super::{device_named, port_named, quoted};
use kyf_model::{Device, DeviceSize, Document, ObjectId, fold, one_line};
use std::collections::HashSet;
use std::net::IpAddr;

/// Ce que le tiroir montre d'un équipement.
#[derive(Clone, Debug, PartialEq)]
pub struct DeviceDetails<'a> {
    /// Son nom, ou ce qui en tient lieu : pour l'en-tête. Le champ prend [`Device::name`].
    pub title: &'a str,
    /// Le nom de son type.
    pub kind: &'static str,
    /// Il est verrouillé. Tous ses champs se règlent quand même.
    pub locked: bool,
    /// Sa taille.
    pub size: DeviceSize,
    /// L'adresse de gestion, telle qu'écrite.
    pub address: Option<&'a str>,
    /// Les ports qui ont une adresse, dans l'ordre de l'équipement.
    pub port_addresses: Vec<PortAddress<'a>>,
    /// « Ports 28 ».
    pub ports: usize,
    /// « Réseau 1 » : les adresses différentes. La même en gestion et sur un port ne compte qu'une fois.
    pub addresses: usize,
    /// Sous l'adresse de gestion : ce que le plan montre à sa place, ou qu'il ne montre rien.
    pub address_note: Option<String>,
    /// Sous les adresses des ports, s'il y en a.
    pub ports_note: Option<&'static str>,
}

/// L'adresse d'un port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PortAddress<'a> {
    /// Le port.
    pub port: &'a ObjectId,
    /// Son nom, peut-être vide.
    pub name: &'a str,
    /// Son adresse, telle qu'écrite.
    pub address: &'a str,
}

/// Une adresse vide ou blanche, venue d'un fichier, n'en est pas une.
fn written(address: &Option<String>) -> Option<&str> {
    address.as_deref().filter(|text| !one_line(text).is_empty())
}

/// Ce que le tiroir montre de cet équipement. `None` s'il n'est pas dans le schéma.
pub fn device<'a>(document: &'a Document, id: &ObjectId) -> Option<DeviceDetails<'a>> {
    let device: &Device = document.device(id)?;
    let with_address = device.interfaces.iter().filter_map(|port| {
        Some(PortAddress {
            port: &port.id,
            name: &port.name,
            address: written(&port.address)?,
        })
    });
    let port_addresses: Vec<PortAddress> = with_address.collect();
    let address = written(&device.address);
    let all = address
        .into_iter()
        .chain(port_addresses.iter().map(|one| one.address));
    let different: HashSet<Same> = all.filter_map(same).collect();
    let is_shown = document.labels().addresses;
    let address_note = match (address, port_addresses.first()) {
        (None, None) => None,
        _ if !is_shown => Some("Ce plan ne montre pas les adresses.".to_owned()),
        // Une adresse blanche venue d'un fichier cache les suivantes sur le plan : la phrase serait fausse.
        (None, Some(first)) => (device.shown_address() == Some(first.address)).then(|| {
            format!(
                "Le plan montre {}, du port {}.",
                quoted(first.address),
                port_named(first.name)
            )
        }),
        (Some(_), _) => None,
    };
    let is_silent = address.is_some() && is_shown && !port_addresses.is_empty();
    Some(DeviceDetails {
        title: device_named(&device.name),
        kind: kyf_catalog::find_or_generic(&device.kind).name,
        locked: device.locked,
        size: device.size,
        address,
        port_addresses,
        ports: device.interfaces.len(),
        addresses: different.len(),
        address_note,
        ports_note: is_silent.then_some("Gardées dans le fichier, pas écrites sur le plan."),
    })
}

/// Une adresse, pour les compter : `::1` et `0:0::1` sont la même. Le préfixe compte.
#[derive(PartialEq, Eq, Hash)]
enum Same {
    Ip(IpAddr, Option<u32>),
    Text(String),
}

fn same(text: &str) -> Option<Same> {
    let line = one_line(text);
    if line.is_empty() {
        return None;
    }
    Some(match read(&line) {
        Some((ip, prefix)) => Same::Ip(ip, prefix),
        None => Same::Text(fold(&line)),
    })
}

/// Une adresse et son préfixe, même trop grand.
fn read(line: &str) -> Option<(IpAddr, Option<u32>)> {
    let Some((ip, prefix)) = line.split_once('/') else {
        return Some((line.parse().ok()?, None));
    };
    let is_number = !prefix.is_empty() && prefix.bytes().all(|digit| digit.is_ascii_digit());
    let prefix = is_number.then(|| prefix.parse().unwrap_or(u32::MAX))?;
    Some((ip.parse().ok()?, Some(prefix)))
}

/// Ce qui étonne dans une adresse. Ce n'est jamais un refus : elle se garde telle quelle. Vide ou « DHCP » : rien à dire.
pub fn address_doubt(text: &str) -> Option<String> {
    let line = one_line(text);
    if line.is_empty() || fold(&line) == "dhcp" {
        return None;
    }
    match read(&line) {
        None => Some("Ne ressemble pas à une adresse IP.".to_owned()),
        Some((ip, Some(prefix))) => {
            let most = if ip.is_ipv4() { 32 } else { 128 };
            let written = line.rsplit(['/', ' ']).next().unwrap_or_default();
            (prefix > most).then(|| format!("/{} : le préfixe va de 0 à {most}.", quoted(written)))
        }
        Some((_, None)) => None,
    }
}
