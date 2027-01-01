//! Ce qu'un dessin d'un autre programme n'a pas, alors que ce schéma l'a.

use super::texts;
use kyf_model::{Document, PortVlans};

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
