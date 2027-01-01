//! Le VLAN voix (planche 2S) : celui que le switch envoie tagué au téléphone branché avant le poste. Il ne compte qu'en accès.

use super::cable::{NamedVlan, Shared};
use super::inventory::Known;
use super::typed::{self, FieldError};
use super::{cut, device_named, quoted};
use crate::review::{relays, voice};
use crate::texts::count;
use kyf_edit::{VlanChoice, vlan_owner};
use kyf_model::{Device, Document, Link, ObjectId, PortMode, PortVlans, VlanId, fold, one_line};
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// Le libellé du champ.
pub const VOICE: &str = "VLAN voix";
/// À quoi il sert, quand le clavier y est.
pub const FOR_A_PHONE: &str =
    "Pour un téléphone branché avant le poste : le switch lui envoie ce VLAN tagué.";
/// L'exemple en gris du champ de plusieurs ports.
pub const VOICE_EXAMPLE: &str = "Exemple : 30";
/// Sous un champ refusé.
pub const UNCHANGED: &str = "Rien n'est changé tant que le champ est refusé.";
/// Sous les deux champs de plusieurs ports.
pub const EMPTY_KEEPS: &str =
    "Un champ laissé vide ne change rien. « Aucun », dans la liste, retire le VLAN voix.";
/// Écrit ces deux champs.
pub const SET: &str = "Régler";

/// Combien de VLAN se proposent, et combien d'équipements se citent.
const MOST: usize = 6;
const PLACES: usize = 3;
const MOST_NAME: usize = 24;

/// Un équipement et l'un de ses ports.
pub type PortEnd = (ObjectId, ObjectId);

/// Le VLAN voix d'un câble en accès : celui du bout qui est un switch, ou des deux.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CableVoice {
    /// Où il s'écrit.
    pub ends: Arc<[PortEnd]>,
    /// Ce qui y est noté.
    pub value: Shared<Option<VlanId>>,
    /// De quel côté il se règle, s'il n'y en a qu'un.
    pub side: Option<String>,
    /// Ce qui étonne.
    pub doubt: Option<String>,
    /// Les VLAN déclarés que portent ces ports.
    pub names: Vec<NamedVlan>,
}

/// Ce que vaut ce champ. « Aucun » se prend dans la liste, et se tape aussi.
pub(super) fn read(text: &str) -> Result<Option<VlanId>, FieldError> {
    let line = one_line(text);
    if fold(&line) == fold(super::NONE) {
        return Ok(None);
    }
    let is_list = line.contains([',', ';', '-']) || line.split_whitespace().nth(1).is_some();
    if is_list && line.starts_with(|sign: char| sign.is_ascii_digit()) {
        return Err(FieldError::OnlyOneVlan);
    }
    typed::untagged(&line)
}

/// Ce que devient le VLAN voix de plusieurs ports : vide, il reste.
pub(super) fn choice(text: &str) -> Result<VlanChoice, FieldError> {
    if one_line(text).is_empty() {
        return Ok(VlanChoice::Kept);
    }
    read(text).map(VlanChoice::Is)
}

/// Le téléphone et le poste seraient dans le même.
pub(super) fn same(vlans: &PortVlans) -> Option<String> {
    let is_same = vlans.mode == PortMode::Access && vlans.voice.is_some() && vlans.voice == vlans.untagged;
    is_same.then(|| {
        "Le même que le VLAN du port : le téléphone et le poste ne seraient plus séparés.".to_owned()
    })
}

/// Ce que devient celui d'un port qui n'est plus en accès.
pub(super) fn kept(vlans: &PortVlans) -> Option<String> {
    let mode = match vlans.mode {
        PortMode::Access => return None,
        PortMode::Trunk => "trunk",
        PortMode::Hybrid => "hybride",
    };
    let own = vlans.voice?;
    Some(format!(
        "VLAN voix {own} gardé, sans effet en {mode}. Il revient avec « Accès »."
    ))
}

/// Les VLAN déclarés d'un port d'accès : « 10 Bureaux », « 30 Téléphonie, voix ».
pub(super) fn named(document: &Document, untagged: Option<VlanId>, own: Option<VlanId>) -> Vec<NamedVlan> {
    let find = |number: VlanId| document.vlans().iter().find(|vlan| vlan.number == number);
    let all = [
        (untagged, ""),
        (own.filter(|own| untagged != Some(*own)), ", voix"),
    ];
    let all = all.into_iter().filter_map(|(number, role)| {
        let vlan = find(number?)?;
        let name = format!("{} {}", vlan.number, quoted(&vlan.name));
        Some(NamedVlan {
            text: format!("{}{role}", name.trim_end()),
            color: vlan.color,
        })
    });
    all.collect()
}

/// Le VLAN voix de ce câble. `None` : aucun de ses bouts n'est un switch en accès.
pub(super) fn of_cable(document: &Document, link: &Link) -> Option<CableVoice> {
    let mut ends = Vec::new();
    let (mut values, mut untagged) = (Vec::new(), Vec::new());
    let mut doubt = None;
    let mut name = String::new();
    for end in [&link.a, &link.b] {
        let device = document.device(&end.device)?;
        let id = end.interface.as_ref()?;
        if !relays(device) {
            continue;
        }
        let vlans = of_port(document, device, id)?;
        if vlans.mode != PortMode::Access {
            return None;
        }
        ends.push((end.device.clone(), id.clone()));
        values.push(vlans.voice);
        untagged.push(vlans.untagged);
        doubt = doubt.or_else(|| same(vlans));
        name = cut(&device_named(&device.name), MOST_NAME);
    }
    let value = match values.as_slice() {
        [] => return None,
        [one] => Shared::new(*one, *one),
        [a, b, ..] => Shared::new(*a, *b),
    };
    let differs = value
        .difference()
        .map(|text| format!("VLAN voix, {}", text.replacen('D', "d", 1)));
    let both = |own: &[Option<VlanId>]| match own {
        [a, b] if a != b => None,
        own => own.first().copied().flatten(),
    };
    let side = (ends.len() == 1).then(|| format!("Le VLAN voix se règle sur {name}, côté switch."));
    Some(CableVoice {
        ends: ends.into(),
        value,
        side,
        doubt: differs.or(doubt),
        names: named(document, both(&untagged), both(&values)),
    })
}

/// Les VLAN de ce port, ou de son agrégat.
fn of_port<'a>(document: &'a Document, device: &'a Device, id: &ObjectId) -> Option<&'a PortVlans> {
    let port = device.interfaces.iter().find(|port| port.id == *id)?;
    let owner = vlan_owner(document, &device.id, id);
    owner.map_or(port.vlans.as_ref(), |owner| owner.vlans.as_ref())
}

/// Combien de ports d'accès ont chaque VLAN voix, équipement par équipement, dans l'ordre du schéma.
fn ports_by_voice(document: &Document) -> BTreeMap<VlanId, Vec<(&Device, usize)>> {
    let mut bundled: HashMap<(&ObjectId, &ObjectId), Option<VlanId>> = HashMap::new();
    for bundle in document.aggregates() {
        for port in &bundle.members {
            let own = bundle.vlans.as_ref().and_then(voice);
            bundled.entry((&bundle.device, port)).or_insert(own);
        }
    }
    let mut all: BTreeMap<VlanId, Vec<(&Device, usize)>> = BTreeMap::new();
    for device in document.devices() {
        for port in &device.interfaces {
            let own = bundled.get(&(&device.id, &port.id)).copied();
            let Some(own) = own.unwrap_or_else(|| port.vlans.as_ref().and_then(voice)) else {
                continue;
            };
            let places = all.entry(own).or_default();
            match places.last_mut() {
                Some((last, number)) if last.id == device.id => *number += 1,
                _ => places.push((device, 1)),
            }
        }
    }
    all
}

/// Ce que propose le champ : les VLAN déjà employés en voix, les plus répandus d'abord, puis les autres, puis « Aucun ».
pub fn voices(document: &Document) -> Vec<Known> {
    let used = ports_by_voice(document);
    let mut names: BTreeMap<VlanId, String> = used.keys().map(|own| (*own, own.to_string())).collect();
    // Le premier de ce numéro donne son nom.
    for vlan in document.vlans().iter().rev() {
        let name = format!("{} {}", vlan.number, quoted(&vlan.name));
        names.insert(vlan.number, name.trim_end().to_owned());
    }
    let mut all: Vec<(VlanId, Known)> = names
        .into_iter()
        .map(|(number, name)| {
            let count = used
                .get(&number)
                .into_iter()
                .flatten()
                .map(|(_, count)| count)
                .sum();
            let times = match count {
                0 => String::new(),
                count => format!("déjà sur {}", ports(count)),
            };
            (number, Known::new(number.to_string(), name, times, count))
        })
        .collect();
    all.sort_by_key(|(number, known)| (Reverse(known.count()), *number));
    let none = Known::new(super::NONE.to_owned(), super::NONE.to_owned(), String::new(), 0);
    all.into_iter().map(|(_, known)| known).chain([none]).collect()
}

/// Ceux dont le numéro ou un mot du nom commence par ce qui est tapé. « Aucun » reste au bout, même quand il y en a trop.
pub fn proposed_voices<'a>(known: &'a [Known], typed: &str) -> Vec<&'a Known> {
    let typed = one_line(typed);
    let wanted = fold(&typed);
    let answers = |one: &&Known| {
        fold(&one.name)
            .split([' ', '-', '/'])
            .any(|word| word.starts_with(&wanted))
    };
    let (none, others): (Vec<&Known>, Vec<&Known>) = known
        .iter()
        .filter(answers)
        .partition(|one| one.value == super::NONE);
    let most = MOST - none.len();
    let found: Vec<&Known> = others.into_iter().take(most).chain(none).collect();
    match found.as_slice() {
        [only] if only.value == typed => Vec::new(),
        _ => found,
    }
}

/// Ce que la liste dit au lecteur d'écran.
pub fn voices_said(found: usize, chosen: Option<&Known>) -> String {
    let all = match found {
        0 => return String::new(),
        1 => "1 choix".to_owned(),
        found => format!("{} choix", count(found)),
    };
    match chosen {
        Some(one) if one.times.is_empty() => format!("{all}, {}", one.name),
        Some(one) => format!("{all}, {}, {}", one.name, one.times),
        None => all,
    }
}

/// « 12 ports ».
fn ports(number: usize) -> String {
    match number {
        1 => "1 port".to_owned(),
        number => format!("{} ports", count(number)),
    }
}

/// Dans « VLAN du schéma » : « VLAN voix de 12 ports d'accès, sur SW-Etage2. » Le milieu est en gras. `None` : aucun port.
pub fn voice_place(document: &Document, number: VlanId) -> Option<[String; 3]> {
    let all = ports_by_voice(document).remove(&number)?;
    let total = all.iter().map(|(_, count)| count).sum();
    let shown: Vec<String> = all
        .iter()
        .take(PLACES)
        .map(|(device, _)| cut(&device_named(&device.name), MOST_NAME))
        .collect();
    let more = all.len() - shown.len();
    let places = match (shown.as_slice(), more) {
        ([first @ .., last], 0) if !first.is_empty() => format!("{} et {last}", first.join(", ")),
        (_, 0) => shown.join(", "),
        (_, 1) => format!("{} et 1 autre", shown.join(", ")),
        _ => format!("{} et {} autres", shown.join(", "), count(more)),
    };
    Some([
        "VLAN voix de ".to_owned(),
        ports(total),
        format!(" d'accès, sur {places}."),
    ])
}

#[cfg(test)]
mod tests;
