//! « Sous-réseaux », dans la fiche d'un VLAN (planche 2S, vue 7) : ce que son champ montre, ce qu'il écrit, et ce qu'il faut en dire.
//!
//! Rien ne s'y corrige. Comme une adresse d'équipement, ce qui étonne se garde tel quel et s'annonce sous le champ. Ce qui compte, et ce
//! qui se chevauche, c'est l'adressage qui le dit : voir [`crate::addressing`].

use super::quoted;
use crate::addresses::{Unread, read};
use crate::addressing::{Addressing, Overlap, Range, Subnet};
use crate::texts::count;
use kyf_edit::VlanChange;
use kyf_model::{Document, MAX_SHORT_TEXT, MAX_SUBNETS, VlanId, one_line};
use std::sync::Arc;

/// Le libellé du champ.
pub const SUBNETS: &str = "Sous-réseaux";
/// Ce que le champ accepte de caractères : tous, aussi longs qu'ils peuvent l'être.
pub const MOST_SUBNETS: usize = MAX_SUBNETS * (MAX_SHORT_TEXT + 2);

/// Les remarques, au plus. Les autres se comptent.
const MOST_NOTES: usize = 3;

/// Ce que l'adressage ne compte pas.
const UNCOUNTED: &str = "il ne compte pas dans l'adressage.";

/// Les sous-réseaux d'un VLAN, pour sa fiche.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SubnetField {
    /// Le texte du champ : « 10.0.30.0/24, 2001:db8:30::/64 ».
    pub text: String,
    /// Ce qui est à savoir, une phrase chacune.
    pub notes: Vec<String>,
}

/// Ceux de ce VLAN.
pub fn subnets(document: &Document, number: VlanId) -> SubnetField {
    let own = written(document, number);
    SubnetField {
        text: own.join(", "),
        notes: notes(document, number, &own),
    }
}

/// Ce que ce texte écrit dans un VLAN. Les sous-réseaux y sont séparés par une virgule, un point-virgule, ou un retour à la ligne. Entre
/// parenthèses, « 10.0.20.0/24 (bureaux, wifi) », rien ne sépare.
pub fn subnets_change(text: &str) -> VlanChange {
    let (mut all, mut start, mut closes) = (Vec::new(), 0, 0);
    for (at, sign) in text.char_indices().chain([(text.len(), ',')]) {
        if at < closes {
            continue;
        }
        if sign == '(' {
            closes = closing(&text[at..]).map_or(closes, |size| at + size);
        } else if matches!(sign, ',' | ';') || is_line_end(sign) {
            all.push(one_line(&text[start..at]));
            start = at + sign.len_utf8();
        }
    }
    all.retain(|one| !one.is_empty());
    VlanChange::Subnets(all)
}

/// Où se ferme la parenthèse qui commence ce texte. `None` si elle ne se ferme pas : elle n'entoure alors rien.
fn closing(text: &str) -> Option<usize> {
    let mut depth = 0_usize;
    let mut signs = text.char_indices();
    signs.find_map(|(at, sign)| {
        match sign {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        (depth == 0).then_some(at)
    })
}

fn is_line_end(sign: char) -> bool {
    matches!(
        sign,
        '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

/// Un texte à coller dans le champ. Il n'a qu'une ligne : chaque retour y devient une virgule.
pub fn pasted_subnets(text: &str) -> String {
    if !text.contains(is_line_end) {
        return text.to_owned();
    }
    let mut own = String::new();
    for (rank, line) in text.split(is_line_end).map(str::trim).enumerate() {
        if rank > 0 {
            let is_apart = own.trim_end().ends_with([',', ';']);
            own.push_str(if !is_apart {
                ", "
            } else if own.ends_with(' ') {
                ""
            } else {
                " "
            });
        }
        own.push_str(line);
    }
    own
}

/// Le VLAN dont la fiche s'ouvre quand l'adressage est vide : celui où un sous-réseau est déjà écrit, et ne se lit pas ; sinon le
/// premier. `None` si le schéma n'en déclare aucun.
pub fn first_to_note(document: &Document) -> Option<VlanId> {
    let all = document.vlans().iter().map(|vlan| vlan.number);
    all.min_by_key(|number| (written(document, *number).is_empty(), *number))
}

/// Ce qui est écrit dans ce VLAN, chacun sur une ligne. De deux du même numéro, c'est le premier qui compte : c'est lui qui se règle.
fn written(document: &Document, number: VlanId) -> Vec<String> {
    let vlan = document.vlans().iter().find(|vlan| vlan.number == number);
    let all = vlan.and_then(|vlan| vlan.details.as_ref());
    let all = all.iter().flat_map(|own| &own.subnets).map(|text| one_line(text));
    all.filter(|text| !text.is_empty()).collect()
}

fn notes(document: &Document, number: VlanId, all: &[String]) -> Vec<String> {
    let mut notes = Vec::new();
    let mut known: Vec<(Subnet, bool)> = Vec::new();
    for text in all {
        let own = match read(text) {
            Ok(own) => own,
            Err(why) => {
                let text = quoted(text);
                notes.push(match why {
                    Unread::NotAnAddress => format!("« {text} » n'est pas un sous-réseau : {UNCOUNTED}"),
                    Unread::WrongPrefix { .. } => no_such_mask(&text),
                });
                continue;
            }
        };
        let Some(prefix) = own.prefix else {
            notes.push(format!("« {} » n'a pas de masque : {UNCOUNTED}", quoted(text)));
            continue;
        };
        let Some(subnet) = Subnet::of(own.address, prefix) else {
            notes.push(no_such_mask(&quoted(text)));
            continue;
        };
        if let Some((_, is_told)) = known.iter_mut().find(|(other, _)| *other == subnet) {
            if !std::mem::replace(is_told, true) {
                notes.push(format!("{subnet} est écrit plusieurs fois."));
            }
            continue;
        }
        known.push((subnet, false));
        if format!("{}/{prefix}", own.address) != subnet.to_string() {
            notes.push(format!("{} compte pour {subnet}.", quoted(text)));
        }
    }
    notes.extend(overlaps(document, number, &known));
    let more = notes.len().saturating_sub(MOST_NOTES);
    // « Et 1 autre remarque » prendrait la place de la remarque.
    if more > 1 {
        notes.truncate(MOST_NOTES);
        notes.push(format!("Et {} autres remarques.", count(more)));
    }
    notes
}

fn no_such_mask(text: &str) -> String {
    format!("« {text} » : ce masque n'existe pas. I{}", &UNCOUNTED[1..])
}

/// Les plages de ce VLAN qui en chevauchent une autre. C'est le calcul de l'adressage, pour les VLAN seuls : les équipements n'y font rien.
fn overlaps(document: &Document, number: VlanId, known: &[(Subnet, bool)]) -> Vec<String> {
    if known.is_empty() {
        return Vec::new();
    }
    let alone = Document::new("", Vec::new(), Vec::new());
    let Ok(alone) = alone.and_then(|own| own.with_vlans(document.vlans().to_vec())) else {
        return Vec::new();
    };
    let own = Addressing::new(&Arc::new(alone));
    let is_own = |range: &&Range| {
        range.vlan.as_ref().is_some_and(|vlan| vlan.number == number)
            && known.iter().any(|(subnet, _)| *subnet == range.subnet)
    };
    let all = own.ranges.iter().filter(is_own).filter_map(|range| {
        let overlap = range.overlap?;
        let other = own.ranges.get(overlap.with)?;
        Some(overlapping(number, range.subnet, other, overlap))
    });
    all.collect()
}

fn overlapping(number: VlanId, subnet: Subnet, other: &Range, overlap: Overlap) -> String {
    let at = other.vlan.as_ref().map(|vlan| vlan.number);
    let place = match at.filter(|own| *own != number) {
        Some(own) => format!("du VLAN {own}"),
        None => "du même VLAN".to_owned(),
    };
    let start = if other.subnet == subnet {
        format!("{subnet} est aussi une plage {place}")
    } else {
        format!("{subnet} chevauche {}, {place}", other.subnet)
    };
    match overlap.others {
        0 => format!("{start}."),
        1 => format!("{start}. Une autre aussi la chevauche."),
        more => format!("{start}. {} autres aussi la chevauchent.", count(more)),
    }
}

#[cfg(test)]
mod tests;
