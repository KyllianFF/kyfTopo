//! Ce qu'un schéma dit de ses objets, rangé par sorte : ce qui se lit encore dans un fichier de kyfTopo malgré ses masques, et ce qu'un
//! dessin d'un autre programme n'a pas.

use super::texts;
use crate::details;
use crate::texts::count;
use kyf_model::{Document, PortVlans, Status};
use std::collections::BTreeSet;

/// Les sortes que la phrase cite d'abord, au plus. Le reste se compte, et se lit en entier au survol.
const MOST: usize = 4;

/// Une sorte de détail. Dans l'ordre : ce qui dit le plus de chez qui l'on est passe en premier.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Sort {
    Contact,
    Place,
    Link,
    Serial,
    AssetTag,
    Notes,
    Description,
    Machine,
    Tags,
    Status,
    Criticality,
    Length,
    Own,
    Other,
}

impl Sort {
    fn name(self) -> &'static str {
        match self {
            Self::Contact => "les contacts",
            Self::Place => "les lieux",
            Self::Link => "les liens",
            Self::Serial => "les numéros de série",
            Self::AssetTag => "les numéros d'inventaire",
            Self::Notes => "les notes d'équipements et de câbles",
            Self::Description => "les descriptions",
            Self::Machine => "les fabricants, modèles et systèmes",
            Self::Tags => "les étiquettes d'équipements",
            Self::Status => "les statuts",
            Self::Criticality => "les criticités",
            Self::Length => "les longueurs de câbles",
            Self::Own => "les champs ajoutés",
            Self::Other => "les autres détails",
        }
    }

    /// Celle d'un texte, d'après le nom de son champ. `None` : il est masqué ou compté ailleurs.
    fn of(key: &str) -> Option<Self> {
        Some(match key {
            "hostname" | "gateway" | "dns" => return None,
            "contact" => Self::Contact,
            "site" | "room" | "rack" | "rackUnit" => Self::Place,
            "documentation" => Self::Link,
            "serial" => Self::Serial,
            "assetTag" => Self::AssetTag,
            "notes" => Self::Notes,
            "description" => Self::Description,
            "vendor" | "model" | "system" => Self::Machine,
            _ => Self::Other,
        })
    }
}

/// Les détails de ce schéma, par sorte, sans rien dire de ceux qu'il n'a pas.
pub(super) fn readable(document: &Document) -> Vec<&'static str> {
    let mut all: BTreeSet<Sort> = BTreeSet::new();
    let mut add = |sort: Option<Sort>, text: &str| {
        if !text.trim().is_empty() {
            all.extend(sort);
        }
    };
    add(Some(Sort::Description), document.description());
    for device in document.devices() {
        if let Some(own) = &device.details {
            for (key, _, text) in own.texts() {
                add(Sort::of(key), text);
            }
            // « En service » est ce que tout équipement est sans qu'on le dise.
            if own.status != Status::Active {
                add(Some(Sort::Status), details::status_name(own.status));
            }
            if own.criticality.is_some() {
                add(
                    Some(Sort::Criticality),
                    details::criticality_name(own.criticality),
                );
            }
            for member in &own.members {
                // Son nom vaut celui d'un équipement.
                add(Some(Sort::Machine), &member.model);
                add(Some(Sort::Serial), &member.serial);
            }
            for text in &own.tags {
                add(Some(Sort::Tags), text);
            }
            for own in &own.properties {
                add(Some(Sort::Own), &own.name);
            }
        }
        for own in device.interfaces.iter().flat_map(|port| &port.details) {
            for (key, _, text) in own.texts() {
                add(Sort::of(key), text);
            }
        }
    }
    for own in document.links().iter().flat_map(|link| &link.details) {
        for (key, _, text) in own.texts() {
            add(Sort::of(key), text);
        }
        if own.status != Status::Active {
            add(Some(Sort::Status), details::status_name(own.status));
        }
        if let Some(length) = own.length {
            add(Some(Sort::Length), &length.to_string());
        }
    }
    for own in document.vlans().iter().flat_map(|vlan| &vlan.details) {
        for (key, _, text) in own.texts() {
            add(Sort::of(key), text);
        }
    }
    for own in document.ignored() {
        add(Some(Sort::Other), &own.rule);
    }
    all.into_iter().map(Sort::name).collect()
}

/// Les mêmes, en plus court s'il y en a trop : « 3 autres sortes de détails » pour finir.
pub(super) fn shortened(all: &[&str]) -> Vec<String> {
    let most = if all.len() > MOST + 1 { MOST } else { all.len() };
    let mut short: Vec<String> = all[..most].iter().map(|one| (*one).to_owned()).collect();
    if most < all.len() {
        short.push(format!("{} autres sortes de détails", count(all.len() - most)));
    }
    short
}

/// Ce qu'un dessin d'un autre programme n'a pas.
pub(super) fn missing(document: &Document) -> Vec<String> {
    let has_ports = |device: &kyf_model::Device| device.interfaces.iter().any(|port| port.details.is_some());
    let mut devices = document.devices().iter();
    let has_details = devices.any(|device| device.details.is_some() || has_ports(device))
        || document.links().iter().any(|link| link.details.is_some())
        || document.vlans().iter().any(|vlan| vlan.details.is_some())
        || !document.description().is_empty();
    let ports = document.devices().iter().flat_map(|device| &device.interfaces);
    let bundled = document.aggregates().iter().filter_map(|own| own.vlans.as_ref());
    let vlans = ports.filter_map(|port| port.vlans.as_ref()).chain(bundled);
    let has_voice = vlans.into_iter().any(|own: &PortVlans| own.voice.is_some());
    let has_lacp = document.aggregates().iter().any(|own| own.lacp.is_some());
    let all = [
        (has_details, texts::NO_DETAILS),
        (has_voice, texts::NO_VOICE),
        (has_lacp, texts::NO_LACP),
    ];
    all.into_iter()
        .filter(|(is, _)| *is)
        .map(|(_, text)| text.to_owned())
        .collect()
}
