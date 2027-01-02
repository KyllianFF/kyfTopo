//! La légende du plan : les supports de ses câbles, les VLAN qu'ils portent, et ce que veulent dire « T » et « U ». Aucune bibliothèque
//! d'interface ici.

use crate::details;
use crate::following::Passing;
use crate::review::{VlanSet, voice};
use crate::session::Session;
use crate::texts::{count, short_medium};
use kyf_layout::tint;
use kyf_model::{
    Document, End, Medium, ObjectId, PortMode, PortVlans, Status, Vlan, VlanId, VlanLabels, VlanList,
    one_line,
};
use kyf_scene::Token;
use std::collections::{HashMap, HashSet};

/// Son titre, et le nom de sa case.
pub const NAME: &str = "Légende";
/// Dans le menu « Affichage », quand le schéma ne se modifie pas.
pub const LOCKED: &str = "Lecture seule\u{a0}: ce qui s'écrit et la forme des câbles ne se changent pas.";
/// Quand le plan n'a aucun câble.
pub const EMPTY: &str = "Aucun câble sur ce plan.";
/// En face de « T » et de « U ».
pub const LETTERS: [(&str, &str); 2] = [("T", "VLAN tagués"), ("U", "VLAN non tagué")];
/// En face d'une relation à sens unique, puis d'une réciproque.
pub const RELATIONS: [&str; 2] = ["Relation", "Relation réciproque"];
/// En face d'un câble pâli, quand une feuille suit un VLAN.
pub fn elsewhere(vlan: VlanId) -> String {
    format!("Sans le VLAN {vlan}")
}
/// Referme la liste complète.
pub const FEWER: &str = "Voir moins";
/// Les VLAN que l'on montre d'abord, au plus.
pub const MOST: usize = 10;

/// Un VLAN porté par un câble du plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Carried {
    /// Son numéro.
    pub number: VlanId,
    /// Son nom, sur une ligne. `None` : il n'est pas déclaré, ou n'a pas de nom.
    pub name: Option<String>,
    /// Sa couleur, si une étiquette du plan la montre.
    pub tint: Option<Token>,
    /// Vrai si un câble le porte non tagué.
    pub is_untagged: bool,
    /// Combien de câbles le portent.
    pub cables: usize,
}

impl Carried {
    /// Ce que dit son étiquette : « U 10 », ou « T 40 » s'il n'est que tagué.
    pub fn sign(&self) -> String {
        format!("{} {}", if self.is_untagged { "U" } else { "T" }, self.number)
    }

    /// Sa ligne : « VLAN 10, Bureautique ».
    pub fn line(&self) -> String {
        let name = self.name.as_deref().unwrap_or("sans nom");
        format!("VLAN {}, {name}", self.number)
    }
}

/// Ce que dit la légende d'un plan.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Legend {
    /// Les supports de ses câbles, dans l'ordre des menus.
    pub media: Vec<Medium>,
    /// Les VLAN que ses câbles portent, par numéro. Vide si le plan n'en écrit aucun.
    pub vlans: Vec<Carried>,
    /// S'il y a des VLAN tagués, puis des non tagués : les lettres à expliquer.
    pub letters: [bool; 2],
    /// Les statuts que le plan montre, dans l'ordre du choix. « En service » n'y a pas de signe.
    pub statuses: Vec<Status>,
    /// Si le plan montre des relations à sens unique, puis des réciproques : voir [`Session::relation_kinds`].
    pub relations: [bool; 2],
}

impl Legend {
    /// La légende de ce document. Ses VLAN suivent ce que le plan écrit : aucun s'il n'en montre pas.
    pub fn of(document: &Document) -> Self {
        let used: HashSet<Medium> = document.links().iter().map(|link| link.medium).collect();
        let media = crate::texts::MEDIA.iter().map(|(medium, _)| *medium);
        let media = media
            .chain([Medium::Custom])
            .filter(|medium| used.contains(medium));
        let labels = document.labels();
        let (vlans, letters) = if labels.vlans == VlanLabels::Hidden || labels.compact {
            Default::default()
        } else {
            carried(document)
        };
        Self {
            media: media.collect(),
            vlans,
            letters,
            statuses: statuses(document),
            relations: [false; 2],
        }
    }

    /// La même, avec les sortes de relations que cette page montre en ce moment.
    #[must_use]
    pub fn relating(self, session: &Session) -> Self {
        Self {
            relations: session.relation_kinds(),
            ..self
        }
    }

    /// La même, quand le plan suit un VLAN : il n'écrit plus que celui-là, et elle aussi.
    #[must_use]
    pub fn following(self, own: &Passing) -> Self {
        let letters = own.letters();
        let vlan = own.vlan.is_shown().then(|| Carried {
            number: own.vlan.number,
            name: own.vlan.name.clone(),
            tint: own.vlan.tint,
            is_untagged: letters[1],
            cables: own.vlan.cables + own.vlan.shut,
        });
        Self {
            vlans: vlan.into_iter().collect(),
            letters,
            ..self
        }
    }

    /// Les VLAN à montrer d'abord, par numéro. Au-delà de [`MOST`], ceux dont la couleur se voit passent avant, puis ceux que portent le
    /// plus de câbles.
    pub fn first(&self) -> Vec<&Carried> {
        let mut all: Vec<&Carried> = self.vlans.iter().collect();
        if all.len() > MOST {
            all.sort_by_key(|one| (one.tint.is_none(), std::cmp::Reverse(one.cables), one.number));
            all.truncate(MOST);
            all.sort_by_key(|one| one.number);
        }
        all
    }

    /// Le bouton qui ouvre la liste complète : « et 7 autres ».
    pub fn more(&self) -> Option<String> {
        match self.vlans.len().saturating_sub(MOST) {
            0 => None,
            1 => Some("et 1 autre".to_owned()),
            more => Some(format!("et {} autres", count(more))),
        }
    }
}

/// Les statuts qui ont un signe sur ce plan.
fn statuses(document: &Document) -> Vec<Status> {
    let used: HashSet<Status> = document.devices().iter().map(details::status_of).collect();
    let all = details::STATUSES.iter().map(|(status, _)| *status);
    all.filter(|status| *status != Status::Active && used.contains(status))
        .collect()
}

/// Le nom d'un support dans la légende.
pub fn medium(medium: Medium) -> String {
    short_medium(medium)
}

/// Quels VLAN la légende montre : ceux qu'un câble porte, notés à l'un de ses bouts ou sur son agrégat. Une liste qui dit « tous » n'en
/// nomme aucun, et un VLAN déclaré que rien ne porte n'y est pas.
///
/// Rend aussi si le plan a des VLAN tagués, puis des non tagués.
fn carried(document: &Document) -> (Vec<Carried>, [bool; 2]) {
    let ends = Ends::new(document);
    let mut cables = vec![0_usize; usize::from(VlanId::MAX) + 1];
    let (mut untagged, mut colored) = (HashSet::new(), HashSet::new());
    let mut letters = [false; 2];
    // Beaucoup de câbles ont la même liste.
    let mut lists: HashMap<&VlanList, Vec<u16>> = HashMap::new();
    for link in document.links() {
        let own = [ends.of(&link.a), ends.of(&link.b)];
        let mut numbers: Vec<u16> = Vec::new();
        for vlans in own.into_iter().flatten() {
            if let Some(vlan) = vlans.untagged {
                letters[1] = true;
                untagged.insert(vlan);
                numbers.push(vlan.number());
            }
            if let Some(list) = tagged(vlans) {
                letters[0] = true;
                numbers.extend(lists.entry(list).or_insert_with(|| named(list)).iter());
            }
            if let Some(vlan) = voice(vlans) {
                letters[0] = true;
                numbers.push(vlan.number());
            }
        }
        numbers.sort_unstable();
        numbers.dedup();
        for number in numbers {
            cables[usize::from(number)] += 1;
        }
        colored.extend(shown(document, own));
    }
    let declared = declared(document);
    let all = (1..=VlanId::MAX).filter_map(VlanId::new).filter_map(|number| {
        let cables = cables[usize::from(number.number())];
        let known = declared.get(&number);
        (cables > 0).then(|| Carried {
            number,
            name: known
                .map(|vlan| one_line(&vlan.name).trim().to_owned())
                .filter(|name| !name.is_empty()),
            tint: known
                .and_then(|vlan| vlan.color)
                .filter(|_| colored.contains(&number))
                .map(tint),
            is_untagged: untagged.contains(&number),
            cables,
        })
    });
    (all.collect(), letters)
}

/// Les VLAN déclarés. Deux peuvent avoir le même numéro : le premier donne sa couleur sur le plan, et son nom ici.
pub(crate) fn declared(document: &Document) -> HashMap<VlanId, &Vlan> {
    let mut declared = HashMap::new();
    for vlan in document.vlans() {
        declared.entry(vlan.number).or_insert(vlan);
    }
    declared
}

/// Les VLAN tagués qui comptent : aucun en accès.
pub(crate) fn tagged(vlans: &PortVlans) -> Option<&VlanList> {
    vlans.tagged.as_ref().filter(|_| vlans.mode != PortMode::Access)
}

/// Les numéros d'une liste. Aucun si elle dit « tous ».
fn named(list: &VlanList) -> Vec<u16> {
    let set = VlanSet::new(list);
    if set.is_all() {
        Vec::new()
    } else {
        set.numbers().collect()
    }
}

/// Le VLAN dont l'étiquette de ce câble prend la couleur : la même règle que le plan. Un essai compare les deux.
fn shown(document: &Document, ends: [Option<&PortVlans>; 2]) -> Option<VlanId> {
    let is_trunk = |end: Option<&PortVlans>| end.is_some_and(|end| end.mode == PortMode::Trunk);
    if ends.into_iter().all(is_trunk) {
        return None;
    }
    let mut noted = ends.into_iter().flatten();
    if noted.clone().all(|end| end.mode == PortMode::Access)
        && let Some(vlan) = noted.clone().find_map(|end| end.untagged)
    {
        return Some(vlan);
    }
    if document.labels().vlans != VlanLabels::All {
        return None;
    }
    let first = noted.find(|end| end.untagged.is_some() || tagged(end).is_some())?;
    first.untagged.filter(|_| tagged(first).is_none())
}

/// Les VLAN de chaque bout de câble. Ceux d'un agrégat remplacent ceux de ses interfaces, même s'il n'en a pas.
pub(crate) struct Ends<'a>(HashMap<(&'a ObjectId, &'a ObjectId), Option<&'a PortVlans>>);

impl<'a> Ends<'a> {
    pub(crate) fn new(document: &'a Document) -> Self {
        let mut ends = HashMap::new();
        for aggregate in document.aggregates() {
            for member in &aggregate.members {
                ends.entry((&aggregate.device, member))
                    .or_insert(aggregate.vlans.as_ref());
            }
        }
        for device in document.devices() {
            for port in device.interfaces.iter().filter(|port| port.vlans.is_some()) {
                ends.entry((&device.id, &port.id)).or_insert(port.vlans.as_ref());
            }
        }
        Self(ends)
    }

    pub(crate) fn of(&self, end: &'a End) -> Option<&'a PortVlans> {
        self.0
            .get(&(&end.device, end.interface.as_ref()?))
            .copied()
            .flatten()
    }
}

#[cfg(test)]
mod tests;
