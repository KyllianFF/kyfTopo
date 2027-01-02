//! Ce qu'un fichier ne porte pas, alors que ce schéma l'a. Ce qu'il n'a pas ne se dit pas.

use super::table::Listing;
use super::{Format, Wish, mask};
use crate::note_texts;
use kyf_model::{Device, DeviceDetails, Document, LinkDetails, PortDetails, VlanDetails};

/// Ce que la phrase nomme, au plus : le reste se compte.
const NAMED: usize = 3;

/// Une phrase courte, et la même avec tout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lacks {
    /// « sans câbles, ports, VLAN ni 6 autres informations ».
    pub line: String,
    /// Tout, pour le survol et le lecteur d'écran. Pareille si rien ne manque à la phrase.
    pub whole: String,
}

impl Lacks {
    /// Ce qui manque à une image, à un PDF ou à un tableau de ce schéma. `None` : rien, ou ce format le dit d'une autre façon.
    /// Un tableau de l'adressage dit lui-même les équipements et les adresses qui n'y sont pas ; ici, ce que le plan a de plus.
    /// `closer` : vrai si son plan a des ports, puis des débits, qu'il n'écrit que de plus près.
    pub(super) fn of(document: &Document, wish: &Wish, closer: (bool, bool)) -> Option<Self> {
        let all = match wish.format {
            Format::Svg | Format::Png | Format::Pdf => on_plan(document, closer),
            Format::Csv if wish.listing == Listing::Addresses => marks(document).into(),
            Format::Csv => in_table(document),
            Format::Kyftopo | Format::KyfRev | Format::DrawIo | Format::Visio => return None,
        };
        let all: Vec<&str> = all
            .iter()
            .filter(|(has, _)| *has)
            .map(|(_, name)| *name)
            .collect();
        let mut whole = without(&all)?;
        let near = match closer {
            (true, true) => "les ports et les débits",
            (true, false) => "les ports",
            (false, true) => "les débits",
            (false, false) => "",
        };
        // Une seule de plus se nomme aussi bien qu'elle se compte.
        let line = if all.len() > NAMED + 1 {
            let others = all.len() - NAMED;
            format!("sans {} ni {others} autres informations", all[..NAMED].join(", "))
        } else {
            whole.clone()
        };
        if near.is_empty() {
            return Some(Self { line, whole });
        }
        // Seuls, ils laissent la place de dire où les lire.
        let is_alone = all.len() == usize::from(closer.0) + usize::from(closer.1);
        if is_alone {
            whole.push_str(", que le plan écrit dès 150\u{a0}%");
            return Some(Self {
                line: whole.clone(),
                whole,
            });
        }
        whole = format!("{whole}\u{a0}; le plan écrit {near} dès 150\u{a0}%");
        Some(Self { line, whole })
    }
}

/// « sans zones, notes ni relations ».
fn without(all: &[&str]) -> Option<String> {
    let (last, first) = all.split_last()?;
    Some(if first.is_empty() {
        format!("sans {last}")
    } else {
        format!("sans {} ni {last}", first.join(", "))
    })
}

/// Une information, et vrai si ce schéma l'a.
type Found = (bool, &'static str);

/// Ce qu'aucun plan n'écrit, ou pas à cette taille.
fn on_plan(document: &Document, (has_ports, has_speeds): (bool, bool)) -> Vec<Found> {
    let has = |has: fn(&DeviceDetails) -> bool| details(document).any(has);
    let vlans = document.vlans();
    let mut all = vec![(has_ports, "ports"), (has_speeds, "débits")];
    all.push((note_texts::are_undrawn(document), note_texts::UNDRAWN));
    all.extend([
        (
            document.aggregates().iter().any(|group| group.lacp.is_some()),
            "modes LACP",
        ),
        (has(|own| !own.hostname.is_empty()), "noms d'hôte"),
        (has(|own| !own.role.is_empty()), "rôles"),
        // Les statuts, eux, ont leur signe sur le plan.
        (has(|own| own.criticality.is_some()), "criticités"),
        (has(|own| !own.vendor.is_empty()), "fabricants"),
        (has(|own| !own.model.is_empty()), "modèles"),
        (has(|own| !own.serial.is_empty()), "numéros de série"),
        (has(|own| !own.asset_tag.is_empty()), "numéros d'inventaire"),
        (
            has(|own| {
                [&own.site, &own.room, &own.rack, &own.rack_unit]
                    .iter()
                    .any(|text| !text.is_empty())
            }),
            "lieux",
        ),
        (has(|own| !own.warranty.is_empty()), "fins de garantie"),
        (
            has(|own| !own.description.is_empty()),
            "descriptions d'équipements",
        ),
    ]);
    all.extend(untold(document));
    let ports = || document.devices().iter().flat_map(|device| &device.interfaces);
    let links = || document.links().iter();
    all.extend([
        (
            document.devices().iter().any(has_more_addresses),
            "adresses de ports",
        ),
        (
            ports().any(|port| {
                port.details
                    .as_deref()
                    .is_some_and(|own| *own != PortDetails::default())
            }),
            "détails des ports",
        ),
        (
            links().any(|link| {
                link.details
                    .as_deref()
                    .is_some_and(|own| *own != LinkDetails::default())
            }),
            "détails des câbles",
        ),
        (
            vlans.iter().any(|vlan| {
                vlan.details
                    .as_deref()
                    .is_some_and(|own| *own != VlanDetails::default())
            }),
            "détails des VLAN",
        ),
        (!document.description().trim().is_empty(), "description du schéma"),
    ]);
    all
}

/// Vrai si cet équipement a une adresse de plus que celle que son plan montre.
fn has_more_addresses(device: &Device) -> bool {
    let ports = device.interfaces.iter().filter(|port| port.address.is_some());
    usize::from(device.address.is_some()) + ports.count() > 1
}

/// Ce qu'un tableau des équipements n'écrit pas.
fn in_table(document: &Document) -> Vec<Found> {
    let has_ports = |device: &Device| !device.interfaces.is_empty();
    let mut all = vec![
        (!document.links().is_empty(), "câbles"),
        (document.devices().iter().any(has_ports), "ports"),
        (mask::has_vlan_numbers(document), "VLAN"),
        (!document.aggregates().is_empty(), "agrégats"),
    ];
    all.extend(untold(document));
    all.extend(marks(document));
    all.push((!document.description().trim().is_empty(), "description du schéma"));
    all
}

/// Ce qui se pose sur un plan sans être un équipement ni un câble : aucun tableau ne l'a.
fn marks(document: &Document) -> [Found; 3] {
    [
        (!document.areas().is_empty(), "zones"),
        (!document.notes().is_empty(), "notes du plan"),
        (!document.relations().is_empty(), "relations entre équipements"),
    ]
}

/// Ce que l'on note d'un équipement, et que ni un plan ni un tableau ne portent.
fn untold(document: &Document) -> [Found; 10] {
    let has = |has: fn(&DeviceDetails) -> bool| details(document).any(has);
    [
        (has(|own| !own.contact.is_empty()), "contacts"),
        (has(|own| !own.system.is_empty()), "systèmes"),
        (has(|own| !own.gateway.is_empty()), "passerelles"),
        (has(|own| !own.dns.is_empty()), "serveurs DNS"),
        (has(|own| !own.vrf.is_empty()), "tables de routage"),
        (has(|own| !own.documentation.is_empty()), "documentations"),
        (has(|own| !own.notes.is_empty()), "notes d'équipements"),
        (has(|own| !own.tags.is_empty()), "étiquettes"),
        (has(|own| !own.members.is_empty()), "membres de pile"),
        (has(|own| !own.properties.is_empty()), "autres champs"),
    ]
}

fn details(document: &Document) -> impl Iterator<Item = &DeviceDetails> {
    document
        .devices()
        .iter()
        .filter_map(|device| device.details.as_deref())
}

#[cfg(test)]
mod tests;
