//! « VLAN du schéma » (planche 2M) : ceux qu'il déclare, et ceux qu'un câble porte sans qu'il les déclare.
//!
//! Un câble porte un VLAN si l'un de ses bouts le note, tagué ou non, seul, pour la voix, dans une plage ou par son agrégat. Une liste qui dit « tous »
//! le porte aussi, mais n'en nomme aucun : elle ne donne rien à déclarer.

use super::port_list::{COLORS, shade};
use super::{FieldError, cut, device_named, port_named, quoted, typed};
use crate::legend::{Ends, declared, tagged};
use crate::plan::Version;
use crate::review::{VlanSet, voice};
use crate::texts::{Notice, cables, count, plain};
use kyf_edit::Command;
use kyf_model::{Color, Document, End, ObjectId, PortVlans, VlanId, VlanList, fold, one_line};
use kyf_scene::Token;
use std::collections::HashMap;

/// Le titre du panneau.
pub const SCHEMA_VLANS: &str = "VLAN du schéma";
/// Ce qui l'ouvre.
pub const OPEN_VLANS: &str = "VLAN du schéma…";
/// Sa croix.
pub const CLOSE_VLANS: &str = "Fermer les VLAN du schéma";
/// Le bouton qui ouvre la déclaration.
pub const ADD_VLAN: &str = "Ajouter un VLAN";
/// Ses deux champs.
pub const NUMBER: &str = "Numéro";
/// Le nom d'un VLAN.
pub const VLAN_NAME: &str = "Nom";
/// Retire un VLAN de la liste.
pub const REMOVE_VLAN: &str = "Retirer";
/// Montre sur le plan les câbles où il passe.
pub const SEE_VLAN: &str = "Voir où il passe";
/// Pourquoi ce bouton est grisé.
pub const NOWHERE: &str = "Aucun câble de cette page ne le porte.";
/// Au-dessus des VLAN qu'un câble porte sans que le schéma les déclare.
pub const CARRIED: &str = "Portés par un câble, pas déclarés";
/// Quand il n'en déclare aucun.
pub const EMPTY_VLANS: &str = "Un VLAN se déclare une fois : son nom et sa couleur se retrouvent sur les câbles, dans la légende et \
                               dans la vue VLAN.";
/// Le champ d'une longue liste.
pub const FIND_VLAN: &str = "Chercher un numéro ou un nom";
/// Quand la recherche ne trouve rien.
pub const NO_VLAN_FOUND: &str = "Aucun VLAN ne correspond.";
/// La recherche vient avec plus de VLAN que cela : en dessous, tous se voient.
pub const FEW_VLANS: usize = 12;

/// Combien de câbles se citent pour dire où est un VLAN, et les lettres d'un nom d'équipement.
const PLACES: usize = 3;
const MOST_NAME: usize = 24;

/// Un VLAN de la liste.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VlanLine {
    /// Son numéro.
    pub number: VlanId,
    /// Son nom, sur une ligne. Vide s'il n'en a pas.
    pub name: String,
    /// Sa couleur.
    pub color: Option<Color>,
    /// Combien de câbles le portent.
    pub cables: usize,
}

impl VlanLine {
    /// Son nom, ou qu'il n'en a pas.
    pub fn shown_name(&self) -> &str {
        if self.name.is_empty() {
            "sans nom"
        } else {
            &self.name
        }
    }

    /// « 4 câbles », ou « aucun câble ».
    pub fn note(&self) -> String {
        match self.cables {
            0 => "aucun câble".to_owned(),
            1 => "1 câble".to_owned(),
            number => cables(number),
        }
    }

    /// « VLAN 30, Téléphonie, 4 câbles ».
    pub fn spoken(&self) -> String {
        format!("VLAN {}, {}, {}", self.number, self.shown_name(), self.note())
    }

    /// La teinte que le plan donne à sa couleur.
    pub fn shade(&self) -> Option<Token> {
        self.color.map(shade)
    }

    /// Le rang de sa couleur parmi celles que l'on propose. `None` : il n'en a pas, ou elle vient d'un autre logiciel.
    pub fn rank(&self) -> Option<usize> {
        let own = self.color?;
        COLORS.iter().position(|(color, _)| *color == own)
    }

    /// Vrai si l'on cherche celui-ci : par le début de son numéro, ou par son nom, sans accents ni majuscules.
    pub fn matches(&self, text: &str) -> bool {
        let text = fold(text.trim());
        let number = text.strip_prefix("vlan").map_or(&*text, str::trim);
        self.number.to_string().starts_with(number) || fold(self.shown_name()).contains(&text)
    }
}

/// Les VLAN du schéma, par numéro.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Vlans {
    /// Ceux qu'il déclare.
    pub declared: Vec<VlanLine>,
    /// Ceux qu'un câble nomme, et qu'il ne déclare pas.
    pub carried: Vec<VlanLine>,
}

impl Vlans {
    /// « 5 VLAN · 1 pas déclaré ».
    pub fn summary(&self) -> String {
        match (self.declared.len(), self.carried.len()) {
            (0, _) => "Aucun VLAN".to_owned(),
            (own, 0) => format!("{} VLAN", count(own)),
            (own, 1) => format!("{} VLAN · 1 pas déclaré", count(own)),
            (own, more) => format!("{} VLAN · {} pas déclarés", count(own), count(more)),
        }
    }

    /// « Déclarer les 3 ». `None` s'il n'y en a pas deux.
    pub fn declare_all(&self) -> Option<String> {
        let more = self.carried.len();
        (more > 1).then(|| format!("Déclarer les {}", count(more)))
    }
}

/// Les VLAN de ce document.
pub fn vlans(document: &Document) -> Vlans {
    let ends = Ends::new(document);
    // Beaucoup de câbles disent la même chose : chaque réglage ne se lit qu'une fois.
    type Said<'a> = ([Option<VlanId>; 2], Option<&'a VlanList>);
    let mut settings: HashMap<[Said<'_>; 2], usize> = HashMap::new();
    for link in document.links() {
        let own = [&link.a, &link.b].map(|end| {
            let vlans = ends.of(end);
            vlans.map_or(([None; 2], None), |vlans| {
                ([vlans.untagged, voice(vlans)], tagged(vlans))
            })
        });
        *settings.entry(own).or_default() += 1;
    }
    let size = usize::from(VlanId::MAX) + 1;
    let (mut cables, mut is_named) = (vec![0_usize; size], vec![false; size]);
    for (own, number) in settings {
        let mut carried = VlanSet::default();
        for (alone, list) in own {
            for vlan in alone.into_iter().flatten() {
                carried.put(vlan);
                is_named[usize::from(vlan.number())] = true;
            }
            if let Some(list) = list {
                let set = VlanSet::new(list);
                if !set.is_all() {
                    set.numbers().for_each(|vlan| is_named[usize::from(vlan)] = true);
                }
                carried.add(&set);
            }
        }
        carried
            .numbers()
            .for_each(|vlan| cables[usize::from(vlan)] += number);
    }
    let known = declared(document);
    let mut found = Vlans::default();
    for number in (1..=VlanId::MAX).filter_map(VlanId::new) {
        let (at, own) = (usize::from(number.number()), known.get(&number));
        let line = |name: String, color| VlanLine {
            number,
            name,
            color,
            cables: cables[at],
        };
        if let Some(own) = own {
            found.declared.push(line(one_line(&own.name), own.color));
        } else if is_named[at] {
            found.carried.push(line(String::new(), None));
        }
    }
    found
}

/// Déclare d'un coup tous ceux qu'un câble porte. Chacun prend la couleur la moins prise, comme s'ils venaient l'un après l'autre.
pub fn declare_all(vlans: &Vlans) -> Command {
    let mut used = COLORS.map(|(color, _)| {
        let same = vlans.declared.iter().filter_map(VlanLine::shade);
        same.filter(|own| *own == shade(color)).count()
    });
    let mut next = || {
        let ranks = 0..COLORS.len();
        let rank = ranks.min_by_key(|rank| used[*rank]).unwrap_or_default();
        used[rank] += 1;
        COLORS[rank].0
    };
    let vlans = vlans.carried.iter();
    Command::DeclareVlans {
        vlans: vlans.map(|line| (line.number, Some(next()))).collect(),
    }
}

/// Le numéro que l'on tape pour déclarer un VLAN.
///
/// # Errors
/// Pourquoi il ne va pas : illisible, hors bornes, ou déjà pris.
pub fn new_number(document: &Document, text: &str) -> Result<VlanId, String> {
    let number = typed::untagged(text).map_err(|why: FieldError| why.to_string())?;
    let number = number.ok_or_else(|| format!("Un numéro, de 1 à {}.", VlanId::MAX))?;
    let Some(own) = document.vlans().iter().find(|own| own.number == number) else {
        return Ok(number);
    };
    Err(match &*quoted(&own.name) {
        "" => format!("Le VLAN {number} est déjà déclaré."),
        name => format!("Le VLAN {number} est déjà déclaré : {name}."),
    })
}

/// Où est ce VLAN : « Câbles : SW-Core — SW-Etage1, SW-Core — FW-1 et 2 autres. » Sans câble, les ports qui le notent. `None` s'il n'est
/// nulle part.
pub fn vlan_place<'a>(document: &'a Document, number: VlanId) -> Option<String> {
    let ends = Ends::new(document);
    let mut lists: HashMap<&VlanList, bool> = HashMap::new();
    let mut carries = |vlans: Option<&'a PortVlans>| {
        let is_alone = vlans.is_some_and(|own| [own.untagged, voice(own)].contains(&Some(number)));
        let list = vlans.and_then(tagged);
        // Comme pour le nombre de câbles : « tous » le porte aussi.
        is_alone
            || list.is_some_and(|list| {
                *lists
                    .entry(list)
                    .or_insert_with(|| VlanSet::new(list).has(number))
            })
    };
    let own: Vec<[&End; 2]> = document
        .links()
        .iter()
        .map(|link| [&link.a, &link.b])
        .filter(|pair| pair.iter().any(|end| carries(ends.of(end))))
        .collect();
    let name = |id: &ObjectId| {
        let name = document.device(id).map_or("", |device| &*device.name);
        cut(&device_named(name), MOST_NAME)
    };
    if !own.is_empty() {
        // Deux câbles entre les deux mêmes équipements ne se citent qu'une fois.
        let mut pairs: Vec<([&ObjectId; 2], usize)> = Vec::new();
        let mut ranks: HashMap<[&ObjectId; 2], usize> = HashMap::new();
        for [a, b] in own.iter().copied() {
            let pair = [&a.device, &b.device];
            let back = [pair[1], pair[0]];
            let known = ranks.get(&pair).or_else(|| ranks.get(&back)).copied();
            match known.and_then(|rank| pairs.get_mut(rank)) {
                Some((_, count)) => *count += 1,
                None => {
                    ranks.insert(pair, pairs.len());
                    pairs.push((pair, 1));
                }
            }
        }
        let shown = pairs.iter().take(PLACES);
        let more = own.len() - shown.clone().map(|(_, count)| count).sum::<usize>();
        let shown: Vec<String> = shown
            .map(|([a, b], number)| match number {
                1 => format!("{} — {}", name(a), name(b)),
                _ => format!("{} — {} ({})", name(a), name(b), cables(*number)),
            })
            .collect();
        return Some(listed(
            if own.len() == 1 { "Câble" } else { "Câbles" },
            &shown,
            more,
        ));
    }
    let ports = ports_with(document, number);
    let shown: Vec<String> = ports
        .iter()
        .take(PLACES)
        .map(|(device, port)| format!("{} de {}", port_named(port), name(device)))
        .collect();
    let more = ports.len() - shown.len();
    let what = if ports.len() == 1 { "Port" } else { "Ports" };
    (!shown.is_empty()).then(|| listed(what, &shown, more))
}

/// « Câbles : A, B et 2 autres. »
fn listed(what: &str, shown: &[String], more: usize) -> String {
    let all = shown.join(", ");
    match (shown, more) {
        ([first @ .., last], 0) if !first.is_empty() => format!("{what} : {} et {last}.", first.join(", ")),
        (_, 0) => format!("{what} : {all}."),
        (_, 1) => format!("{what} : {all} et 1 autre."),
        _ => format!("{what} : {all} et {} autres.", count(more)),
    }
}

/// Les ports qui nomment ce VLAN, par eux-mêmes ou par leur agrégat : leur équipement et leur nom. « Tous » n'en nomme aucun.
fn ports_with(document: &Document, number: VlanId) -> Vec<(&ObjectId, &str)> {
    let names = |vlans: &PortVlans| {
        let set = tagged(vlans).map(VlanSet::new);
        [vlans.untagged, voice(vlans)].contains(&Some(number))
            || set.is_some_and(|set| !set.is_all() && set.has(number))
    };
    let mut bundled: HashMap<(&ObjectId, &ObjectId), bool> = HashMap::new();
    for bundle in document.aggregates() {
        let own = bundle.vlans.as_ref().is_some_and(names);
        for port in &bundle.members {
            bundled.entry((&bundle.device, port)).or_insert(own);
        }
    }
    let mut found = Vec::new();
    for device in document.devices() {
        for port in &device.interfaces {
            let own = bundled.get(&(&device.id, &port.id)).copied();
            if own.unwrap_or_else(|| port.vlans.as_ref().is_some_and(names)) {
                found.push((&device.id, &*port.name));
            }
        }
    }
    found
}

/// Après « Retirer » : « VLAN 30 retiré de la liste. 4 câbles le portent encore. » `after` : le schéma sans lui ; `now` : son état, que
/// « Annuler » défait.
pub fn vlan_removed(after: &Document, line: &VlanLine, now: Version) -> Notice {
    let ports = || ports_with(after, line.number).len();
    let still = match line.cables {
        0 => match ports() {
            0 => String::new(),
            1 => " 1 port le note encore.".to_owned(),
            ports => format!(" {} ports le notent encore.", count(ports)),
        },
        1 => " 1 câble le porte encore.".to_owned(),
        number => format!(" {} le portent encore.", cables(number)),
    };
    Notice {
        name: Some(format!("VLAN {}", line.number)),
        undoes: Some(now),
        removes: true,
        ..plain(format!(" retiré de la liste.{still}"))
    }
}

/// Après « Déclarer les 3 », pour le lecteur d'écran.
pub fn vlans_declared(vlans: usize) -> String {
    format!("{} VLAN déclarés.", count(vlans))
}

/// Après « Déclarer », quand le panneau se ferme aussitôt.
pub fn vlan_declared(number: VlanId, now: Version) -> Notice {
    Notice {
        name: Some(format!("VLAN {number}")),
        undoes: Some(now),
        ..plain(" déclaré.".to_owned())
    }
}

#[cfg(test)]
mod tests;
