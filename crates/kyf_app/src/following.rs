//! Suivre un VLAN sur le plan (planche 2P) : quels VLAN le schéma a, et par où passe celui que l'on suit.
//!
//! Regarder n'est pas modifier : rien ici ne change le document, son fichier ni l'historique.
//!
//! Un câble porte un VLAN si l'un de ses bouts le note, tagué ou non, seul, dans une plage ou par son agrégat. Une liste qui dit « tous »
//! le porte aussi, mais n'en nomme aucun. Un bout sans rien de noté, ou un trunk sans liste, ne dit rien : ni oui, ni non.

use crate::focus::{Target, Ties};
use crate::legend::{Ends, declared, tagged};
use crate::review::{VlanSet, compares, name, relays};
use crate::texts::count;
use kyf_layout::{Sign, Signs, tint};
use kyf_model::{Document, Link, PortMode, PortVlans, VlanId, VlanList, one_line, shorten};
use kyf_scene::Token;
use std::collections::HashMap;
use std::sync::Arc;

pub mod texts;

/// Lettres du nom d'un équipement dans une étiquette, au plus.
const MAX_NAME: usize = 24;

/// Un VLAN du schéma : déclaré, ou nommé par un câble.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Known {
    /// Son numéro.
    pub number: VlanId,
    /// Son nom, sur une ligne. `None` : il n'est pas déclaré, ou n'a pas de nom.
    pub name: Option<String>,
    /// Sa couleur, s'il en a une.
    pub tint: Option<Token>,
    /// Combien de câbles le portent.
    pub cables: usize,
}

/// Les VLAN du schéma, par numéro : ceux qu'il déclare, et ceux qu'un câble nomme.
pub fn known(document: &Document) -> Vec<Known> {
    let ends = Ends::new(document);
    // Beaucoup de câbles disent la même chose : chaque réglage ne se lit qu'une fois.
    type Said<'a> = (Option<VlanId>, Option<&'a VlanList>);
    let mut settings: HashMap<[Said<'_>; 2], usize> = HashMap::new();
    for link in document.links() {
        let own = [&link.a, &link.b].map(|end| {
            let vlans = ends.of(end);
            vlans.map_or((None, None), |vlans| (vlans.untagged, tagged(vlans)))
        });
        *settings.entry(own).or_default() += 1;
    }
    let size = usize::from(VlanId::MAX) + 1;
    let (mut cables, mut is_named) = (vec![0_usize; size], vec![false; size]);
    for (own, number) in settings {
        let mut carried = VlanSet::default();
        for (untagged, list) in own {
            if let Some(vlan) = untagged {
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
    let declared = declared(document);
    let all = (1..=VlanId::MAX).filter_map(VlanId::new);
    all.filter_map(|number| {
        let (at, own) = (usize::from(number.number()), declared.get(&number));
        (own.is_some() || is_named[at]).then(|| Known {
            number,
            name: own
                .map(|vlan| one_line(&vlan.name).trim().to_owned())
                .filter(|name| !name.is_empty()),
            tint: own.and_then(|vlan| vlan.color).map(tint),
            cables: cables[at],
        })
    })
    .collect()
}

/// Le VLAN suivant ou précédent qu'un câble porte, après celui-ci. Après le dernier vient le premier. `None` s'il n'y en a pas d'autre.
pub fn beside(known: &[Known], from: VlanId, is_back: bool) -> Option<VlanId> {
    let mut all: Vec<VlanId> = known
        .iter()
        .filter(|one| one.cables > 0 && one.number != from)
        .map(|one| one.number)
        .collect();
    if is_back {
        all.reverse();
    }
    let is_after = |one: &&VlanId| if is_back { **one < from } else { **one > from };
    all.iter().find(is_after).or(all.first()).copied()
}

/// Par où passe un VLAN. Ses rangs sont ceux d'un document : celui d'où il vient.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Passing {
    /// Le VLAN.
    pub vlan: Known,
    /// Combien d'équipements sont au bout de ses câbles.
    pub devices: usize,
    /// Combien de ses câbles ne le portent que d'un côté.
    pub one_sided: usize,
    /// Ce que dit chacun de ses câbles.
    signs: Arc<Signs>,
    /// Pour chaque câble du document, s'il le porte.
    cables: Vec<bool>,
    /// Pour chaque équipement, s'il est au bout de l'un d'eux.
    reached: Vec<bool>,
}

impl Passing {
    /// Par où passe ce VLAN. `None` si le schéma ne le déclare pas et qu'aucun câble ne le nomme.
    pub fn of(document: &Document, number: VlanId) -> Option<Self> {
        let declared = declared(document).remove(&number);
        let ends = Ends::new(document);
        let color = declared.and_then(|vlan| vlan.color).map(tint);
        let mut lists: HashMap<&VlanList, List> = HashMap::new();
        let mut cables = vec![false; document.links().len()];
        let mut reached = vec![false; document.devices().len()];
        let (mut signs, mut one_sided, mut is_named) = (Signs::new(), 0, declared.is_some());
        let plain: [Arc<Sign>; 2] = ["T", "U"].map(|letter| Arc::new(sign(letter, number, color)));
        for (rank, link) in document.links().iter().enumerate() {
            let own = [ends.of(&link.a), ends.of(&link.b)];
            let says = own.map(|vlans| {
                let vlans = vlans?;
                let list =
                    tagged(vlans).map(|list| *lists.entry(list).or_insert_with(|| List::new(list, number)));
                is_named |= vlans.untagged == Some(number) || list == Some(List::Names);
                Says::of(vlans, list, number)
            });
            let carries = says.map(|own| own.filter(|own| own.carries()));
            let Some(first) = carries[0].or(carries[1]) else {
                continue;
            };
            cables[rank] = true;
            for end in [&link.a, &link.b] {
                if let Some(device) = document.rank(&end.device) {
                    reached[device] = true;
                }
            }
            // Tagué d'un côté et pas de l'autre, comme un téléphone : il passe tagué sur le câble.
            let is_tagged = carries.contains(&Some(Says::Tagged));
            let letter = usize::from(!is_tagged);
            let side = match (carries, says) {
                ([Some(_), None], [_, Some(other)]) if other.refuses(first) => Some((&link.a, &link.b)),
                ([None, Some(_)], [Some(other), _]) if other.refuses(first) => Some((&link.b, &link.a)),
                _ => None,
            };
            let side = side.filter(|(_, other)| awaits(document, link, other));
            let own = match side {
                Some((side, _)) => {
                    one_sided += 1;
                    let device = document.device(&side.device).map(name).unwrap_or_default();
                    Arc::new(lonely(&plain[letter], &device))
                }
                None => Arc::clone(&plain[letter]),
            };
            signs.insert(link.id.clone(), own);
        }
        is_named.then(|| Self {
            vlan: Known {
                number,
                name: declared
                    .map(|vlan| one_line(&vlan.name).trim().to_owned())
                    .filter(|name| !name.is_empty()),
                tint: color,
                cables: signs.len(),
            },
            devices: reached.iter().filter(|is| **is).count(),
            one_sided,
            signs: Arc::new(signs),
            cables,
            reached,
        })
    }

    /// Ce que dit chacun de ses câbles, pour écrire le plan.
    pub(crate) fn signs(&self) -> &Arc<Signs> {
        &self.signs
    }

    /// « 4 câbles, 5 équipements ». `short` : là où la place manque, les câbles seulement. Un câble qui ne le porte que d'un côté se dit
    /// toujours.
    pub fn summary(&self, short: bool) -> String {
        let cables = cables(self.vlan.cables);
        match (self.vlan.cables, self.one_sided) {
            (0, _) => "Rien sur cette page".to_owned(),
            (_, 0) if short => cables,
            (_, 0) => format!(
                "{cables}, {} équipement{}",
                count(self.devices),
                plural(self.devices)
            ),
            (_, one_sided) => format!("{cables}, {} d'un seul côté", count(one_sided)),
        }
    }
}

/// « 4 câbles ».
pub fn cables(number: usize) -> String {
    format!("{} câble{}", count(number), plural(number))
}

fn plural(number: usize) -> &'static str {
    if number < 2 { "" } else { "s" }
}

/// Par où passe le VLAN suivi, dans un plan : un agrégat n'y est qu'un trait.
pub(crate) struct Shown {
    passing: Arc<Passing>,
    /// Pour le premier câble de chaque agrégat, si l'un d'eux le porte.
    bundles: Vec<bool>,
}

impl Shown {
    pub(crate) fn new(passing: Arc<Passing>, ties: &Ties) -> Self {
        let mut bundles = vec![false; passing.cables.len()];
        for (rank, _) in passing.cables.iter().enumerate().filter(|(_, is)| **is) {
            if let Some(bundle) = ties.bundle(rank).and_then(|bundle| bundles.get_mut(bundle)) {
                *bundle = true;
            }
        }
        Self { passing, bundles }
    }

    pub(crate) fn passing(&self) -> &Arc<Passing> {
        &self.passing
    }

    /// Vrai si le VLAN passe par là.
    pub(crate) fn has(&self, target: Target, ties: &Ties) -> bool {
        let is = |all: &[bool], rank: usize| all.get(rank).copied().unwrap_or(false);
        match target {
            Target::Device(rank) => is(&self.passing.reached, rank),
            Target::Cable(rank) => is(&self.bundles, rank),
            Target::Cables(set) => ties.set(set).iter().any(|rank| is(&self.passing.cables, *rank)),
        }
    }
}

/// Ce que dit une liste du VLAN suivi.
#[derive(Clone, Copy, PartialEq, Eq)]
enum List {
    /// Elle l'a.
    Names,
    /// Elle l'a parce qu'elle dit « tous ».
    All,
    /// Elle dit « tous », sans ceux qu'un switch se réserve, dont lui.
    Spares,
    /// Elle ne l'a pas.
    Lacks,
}

impl List {
    fn new(list: &VlanList, vlan: VlanId) -> Self {
        let set = VlanSet::new(list);
        match (set.has(vlan), set.is_all()) {
            (true, false) => Self::Names,
            (true, true) => Self::All,
            (false, true) => Self::Spares,
            (false, false) => Self::Lacks,
        }
    }
}

/// Ce que dit un bout de câble du VLAN suivi.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Says {
    Tagged,
    Untagged,
    /// Il ne le prend pas tagué. `own` : il a un autre VLAN non tagué.
    Refuses {
        own: bool,
    },
    /// Rien qui en parle.
    Nothing,
}

impl Says {
    fn of(vlans: &PortVlans, list: Option<List>, vlan: VlanId) -> Option<Self> {
        if vlans.untagged == Some(vlan) {
            return Some(Self::Untagged);
        }
        let own = vlans.untagged.is_some();
        Some(match list {
            Some(List::Names | List::All) => Self::Tagged,
            Some(List::Lacks) => Self::Refuses { own },
            // Un port d'accès qui a son VLAN n'en prend pas d'autre.
            None if vlans.mode == PortMode::Access && own => Self::Refuses { own },
            Some(List::Spares) | None => Self::Nothing,
        })
    }

    fn carries(self) -> bool {
        matches!(self, Self::Tagged | Self::Untagged)
    }

    /// Vrai si ce bout arrête ce que l'autre envoie. Un VLAN non tagué ne s'arrête que devant un autre : non noté, c'est un oubli.
    fn refuses(self, sent: Self) -> bool {
        match self {
            Self::Refuses { own } => own || sent == Self::Tagged,
            _ => false,
        }
    }
}

/// Vrai si l'on attend le VLAN à ce bout, comme le fait la Revue : un poste ou une borne reçoit souvent plus de VLAN qu'il n'en emploie.
fn awaits(document: &Document, link: &Link, end: &kyf_model::End) -> bool {
    let Some(device) = document.device(&end.device) else {
        return false;
    };
    let ports = [&link.a, &link.b].map(|end| {
        let device = document.device(&end.device)?;
        let id = end.interface.as_ref()?;
        device.interfaces.iter().find(|port| port.id == *id)
    });
    relays(device)
        && ports
            .into_iter()
            .all(|port| port.is_some_and(|port| compares(link, port)))
}

/// « T 30 ».
fn sign(letter: &str, vlan: VlanId, color: Option<Token>) -> Sign {
    let text = format!("{letter} {vlan}");
    Sign {
        short: text.clone(),
        text,
        full: None,
        color,
        alert: false,
    }
}

/// « T 30, côté SW-Core seulement ».
fn lonely(plain: &Sign, device: &str) -> Sign {
    let write = |device: &str| format!("{}, côté {device} seulement", plain.text);
    let (mut short, is_cut) = shorten(device, MAX_NAME);
    if is_cut {
        short.push('…');
    }
    Sign {
        text: write(&short),
        full: is_cut.then(|| write(device)),
        alert: true,
        ..plain.clone()
    }
}

#[cfg(test)]
mod tests;
