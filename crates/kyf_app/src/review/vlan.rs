//! Un câble dont les deux bouts n'ont pas les mêmes VLAN.
//!
//! La règle ne lit que ce qui est écrit, et se tait :
//! - si un bout n'a aucun VLAN noté, ou un trunk sans liste, ou « 1-4094 », ou « 2-1001 » : c'est un oubli, ou « tous » ;
//! - si le VLAN non tagué n'est noté que d'un côté, même quand l'autre a ce VLAN dans ses tagués ;
//! - si une liste nomme aussi son VLAN non tagué : certains switchs l'écrivent ainsi ;
//! - si un poste, un serveur ou une borne reçoit plus de VLAN qu'il n'en emploie, ou si le VLAN d'un téléphone lui arrive tagué ;
//! - si un accès reçoit des VLAN tagués : seul son VLAN de voix se compare à ceux d'en face ;
//! - pour une prise, un panneau, Internet, un opérateur, une interface à plusieurs câbles, une interface coupée ou virtuelle ;
//! - hors du cuivre et de la fibre : Wi-Fi, console, opérateur, haute disponibilité, stockage.
//!
//! Un agrégat a ses propres VLAN, qui remplacent ceux de ses interfaces : ses câbles ne font qu'un point.

use super::ignored::{Cause, point};
use super::{Finding, Part, Rule, is_aside, name, part};
use kyf_layout::BOTH_ENDS;
use kyf_model::{
    Aggregate, Cited, Device, Document, End, Interface, Link, Medium, ObjectId, PortMode, PortNature,
    PortVlans, VlanId, VlanList, one_line,
};
use std::collections::{HashMap, HashSet};

/// Morceaux d'une liste écrits dans une phrase, au plus.
const SHOWN: usize = 8;

/// Une interface dans tout le document.
type PortKey<'a> = (&'a ObjectId, &'a ObjectId);
/// Ce qui porte les VLAN d'un bout : l'équipement, et son agrégat s'il en a un.
type Owner<'a> = (&'a ObjectId, Option<&'a ObjectId>);

pub(super) fn find(document: &Document) -> Vec<Finding> {
    let reader = Reader::new(document);
    let mut found: Vec<Finding> = Vec::new();
    // Les câbles d'un même agrégat disent la même chose.
    let mut known: HashMap<(Owner<'_>, Owner<'_>, String), usize> = HashMap::new();
    let mut used: HashSet<String> = HashSet::new();
    for link in document.links() {
        let sides = reader.side(link, &link.a).zip(reader.side(link, &link.b));
        let Some((mut a, mut b)) = sides else { continue };
        let is_grouped = a.aggregate.is_some() || b.aggregate.is_some();
        // Deux de ses câbles peuvent être tirés en sens contraires.
        if is_grouped && b.owner() < a.owner() {
            (a, b) = (b, a);
        }
        let Some(reason) = told(&a, &b) else { continue };
        if is_grouped {
            let key = (a.owner(), b.owner(), reason.clone());
            if let Some(finding) = known.get(&key).and_then(|rank| found.get_mut(*rank)) {
                finding.links.push(link.id.clone());
                continue;
            }
            known.insert(key, found.len());
        }
        let (title, between) = said(&a, &b);
        let mut devices = vec![a.device, b.device];
        devices.sort_by_key(|device| document.rank(&device.id));
        devices.dedup_by_key(|device| &device.id);
        // Un agrégat garde son point quand on lui retire un câble. Face à des ports seuls, il peut en avoir plusieurs.
        let mut id = match (a.aggregate, b.aggregate) {
            (None, None) => format!("vlan:{}", link.id),
            _ => format!("vlan:{}+{}", written(a.owner()), written(b.owner())),
        };
        let is_again = used.contains(&id);
        if is_again {
            id = format!("{id}+{}", link.id);
        }
        used.insert(id.clone());
        let mut sides = [(a.cited(), a.print()), (b.cited(), b.print())];
        if !is_grouped {
            sides = sides.map(|(_, print)| (link.id.clone(), print));
        }
        // Tiré en sens contraire, ou rangé autrement, c'est le même.
        sides.sort_unstable();
        let print = format!("{} | {}", sides[0].1, sides[1].1);
        let mut cited: Vec<ObjectId> = sides.into_iter().map(|(id, _)| id).collect();
        cited.dedup();
        if is_again {
            // Le même agrégat a déjà un point : celui-ci s'ignore à part.
            cited.push(link.id.clone());
        }
        let cited = cited.into_iter().map(|object| Cited { object, port: None });
        found.push(Finding {
            id,
            rule: Rule::VlanMismatch,
            title,
            between,
            reason,
            devices: devices.into_iter().map(|device| device.id.clone()).collect(),
            links: vec![link.id.clone()],
            places: Vec::new(),
            bundles: Vec::new(),
            point: point(Rule::VlanMismatch, cited.collect(), Cause::Same(&print)),
            rank: 0,
        });
    }
    found
}

fn written((device, aggregate): Owner<'_>) -> String {
    match aggregate {
        Some(aggregate) => format!("{device}/{aggregate}"),
        None => device.to_string(),
    }
}

/// Un bout de câble dont les VLAN se comparent.
struct Side<'a> {
    device: &'a Device,
    port: &'a Interface,
    aggregate: Option<&'a Aggregate>,
    vlans: &'a PortVlans,
}

impl<'a> Side<'a> {
    fn owner(&self) -> Owner<'a> {
        (&self.device.id, self.aggregate.map(|aggregate| &aggregate.id))
    }

    /// Le nom de l'agrégat ou de l'interface, s'il en a un.
    fn name(&self) -> Option<String> {
        let own = self
            .aggregate
            .map_or(&self.port.name, |aggregate| &aggregate.name);
        Some(one_line(own)).filter(|name| !name.trim().is_empty())
    }

    /// Ce qui le désigne dans le fichier.
    fn cited(&self) -> ObjectId {
        let own = self.aggregate.map_or(&self.device.id, |aggregate| &aggregate.id);
        own.clone()
    }

    /// Tout ce qu'il dit de ses VLAN, et qui compte ici.
    fn print(&self) -> String {
        let way = self.way();
        let number = |vlan: Option<VlanId>| vlan.map_or_else(String::new, |vlan| vlan.to_string());
        let tagged = way.tagged().map(VlanList::to_string).unwrap_or_default();
        let (own, voice) = (number(self.vlans.untagged), number(voice(self.vlans)));
        format!("{own}/{tagged}/{voice}/{}", way.relays)
    }

    /// Ce qu'il dit.
    fn way(&self) -> Way<'a> {
        Way {
            vlans: self.vlans,
            relays: relays(self.device),
        }
    }
}

/// Ce que dit un bout de câble de ses VLAN.
#[derive(Clone, Copy)]
pub(crate) struct Way<'a> {
    /// Ses VLAN.
    pub vlans: &'a PortVlans,
    /// Vrai s'il est fait pour passer tout ce qu'il reçoit : voir [`relays`].
    pub relays: bool,
}

impl<'a> Way<'a> {
    /// Ses VLAN tagués. Ils ne comptent pas en accès.
    fn tagged(self) -> Option<&'a VlanList> {
        let tagged = self.vlans.tagged.as_ref();
        tagged.filter(|_| self.vlans.mode != PortMode::Access)
    }

    /// Les VLAN qu'il envoie tagués, s'il les dit.
    fn sent(self) -> Option<Set> {
        let voice = || {
            voice(self.vlans).map(|vlan| {
                let mut set = Set::default();
                set.put(vlan);
                set
            })
        };
        self.tagged().map(Set::new).or_else(voice)
    }
}

/// Le VLAN de voix d'un port d'accès. Il y passe tagué, en plus du sien. Un trunk, lui, l'a dans sa liste.
pub(crate) fn voice(vlans: &PortVlans) -> Option<VlanId> {
    let is_access = vlans.mode == PortMode::Access;
    vlans
        .voice
        .filter(|vlan| is_access && vlans.untagged != Some(*vlan))
}

/// Vrai si cet équipement est fait pour passer tout ce qu'il reçoit. Un répartiteur de charge n'en prend que ce qu'il emploie.
pub(crate) fn relays(device: &Device) -> bool {
    part(device) == Part::Network && !is_aside(device)
}

/// Vrai si les VLAN de cet équipement se comparent à ceux d'en face : pas ceux d'une prise, d'Internet ou d'un opérateur.
pub(crate) fn has_say(device: &Device) -> bool {
    matches!(part(device), Part::Network | Part::Host)
}

/// Vrai si les VLAN se comparent d'un bout à l'autre d'un tel câble.
pub(crate) fn is_plain(medium: Medium) -> bool {
    matches!(
        medium,
        Medium::Copper | Medium::SingleModeFiber | Medium::MultiModeFiber | Medium::Dac | Medium::Aoc
    )
}

/// Vrai si ce port a une bonne raison de ne pas dire comme celui d'en face : plusieurs câbles, ou aucun.
pub(crate) fn is_apart(port: &Interface) -> bool {
    port.shared || port.nature != PortNature::Physical
}

struct Reader<'a> {
    document: &'a Document,
    /// Celles qui ont des VLAN, ou un agrégat. Un schéma peut en avoir un demi-million d'autres.
    ports: HashMap<PortKey<'a>, &'a Interface>,
    aggregates: HashMap<PortKey<'a>, &'a Aggregate>,
}

impl<'a> Reader<'a> {
    fn new(document: &'a Document) -> Self {
        let mut aggregates = HashMap::new();
        for aggregate in document.aggregates() {
            for member in &aggregate.members {
                aggregates.entry((&aggregate.device, member)).or_insert(aggregate);
            }
        }
        let mut ports = HashMap::new();
        for device in document.devices() {
            for port in &device.interfaces {
                let key = (&device.id, &port.id);
                if port.vlans.is_some() || (!aggregates.is_empty() && aggregates.contains_key(&key)) {
                    ports.insert(key, port);
                }
            }
        }
        Self {
            document,
            ports,
            aggregates,
        }
    }

    /// `None` si ce bout n'a rien à comparer, ou une bonne raison d'être différent.
    fn side(&self, link: &Link, end: &'a End) -> Option<Side<'a>> {
        let key = (&end.device, end.interface.as_ref()?);
        let port = *self.ports.get(&key)?;
        if !is_plain(link.medium) || is_apart(port) || port.disabled {
            return None;
        }
        let aggregate = self.aggregates.get(&key).copied();
        let vlans = match aggregate {
            Some(aggregate) => aggregate.vlans.as_ref()?,
            None => port.vlans.as_ref()?,
        };
        let device = self.document.device(&end.device)?;
        has_say(device).then_some(Side {
            device,
            port,
            aggregate,
            vlans,
        })
    }
}

/// Ce qui ne va pas entre deux bouts. C'est la seule règle : la Revue l'écrit, et le plan qui suit un VLAN la montre.
#[derive(Default)]
pub(crate) struct Faults {
    /// Les VLAN qu'un bout envoie tagués, et que l'autre n'attend pas.
    lost: Set,
    /// Leurs VLAN non tagués, s'ils sont différents et que cela compte.
    natives: Option<(VlanId, VlanId)>,
}

impl Faults {
    pub(crate) fn between(a: Way<'_>, b: Way<'_>) -> Self {
        // Deux listes égales n'ont rien à se reprocher : c'est le cas de presque tous les trunks.
        let is_same = a.tagged().is_some() && a.tagged() == b.tagged();
        let is_told = |way: Way<'_>| way.tagged().is_some() || voice(way.vlans).is_some();
        let lists = (!is_same && is_told(a) && is_told(b)).then(|| a.sent().zip(b.sent()));
        let natives = a.vlans.untagged.zip(b.vlans.untagged).filter(|(of_a, of_b)| {
            // Entre deux postes, rien ne regarde le numéro.
            of_a != of_b && (a.relays || b.relays) && !gets_tagged(a, b) && !gets_tagged(b, a)
        });
        Self {
            lost: lists
                .flatten()
                .map_or_else(Set::default, |(of_a, of_b)| lost(a, b, &of_a, &of_b)),
            natives,
        }
    }

    /// Tous les VLAN en cause.
    pub(crate) fn vlans(mut self) -> Set {
        if let Some((a, b)) = self.natives {
            self.lost.put(a);
            self.lost.put(b);
        }
        self.lost
    }
}

/// Ce qui ne va pas entre deux bouts, en toutes lettres. `None` si rien ne le prouve.
fn told(a: &Side<'_>, b: &Side<'_>) -> Option<String> {
    let (of_a, of_b) = (a.way(), b.way());
    let found = Faults::between(of_a, of_b);
    let mut faults = Vec::new();
    let lost = found.lost.ranges();
    if !lost.is_empty() {
        let [(first, list), (second, other)] = [of_a, of_b].map(written_tagged);
        // Le même mot ne se redit pas.
        let second = if (first == "voix") == (second == "voix") {
            String::new()
        } else {
            format!("{second} ")
        };
        let first = match first {
            "voix" => "Voix",
            "tagués" => "Tagués",
            _ => "Tagué",
        };
        faults.push(format!(
            "{first} {} d'un côté, {second}{} de l'autre : {}.",
            shortened(&list),
            shortened(&other),
            stopped(&lost)
        ));
    }
    if let Some((own_a, own_b)) = found.natives {
        faults.push(match (of_a.relays, of_b.relays) {
            (false, _) => stray(a, own_a, own_b),
            (_, false) => stray(b, own_b, own_a),
            (true, true) => format!(
                "Non tagué {own_a} d'un côté, {own_b} de l'autre : les deux VLAN peuvent se mélanger, ou être bloqués."
            ),
        });
    }
    (!faults.is_empty()).then(|| faults.join(" "))
}

/// Ce qu'un bout envoie tagué, et le mot qui va devant.
fn written_tagged(way: Way<'_>) -> (&'static str, String) {
    if let Some(vlan) = voice(way.vlans) {
        return ("voix", vlan.to_string());
    }
    let list = way.tagged().map(VlanList::to_string).unwrap_or_default();
    let is_one = !list.contains([',', '-']);
    (if is_one { "tagué" } else { "tagués" }, list)
}

/// Un bout qui attend un VLAN et en reçoit un autre : il y est seul, rien ne se mélange.
fn stray(host: &Side<'_>, own: VlanId, got: VlanId) -> String {
    let host = name(host.device);
    format!("Non tagué {own} sur {host}, {got} en face : il se retrouve dans le VLAN {got}.")
}

/// Vrai si `host` est au bout, et que son seul VLAN lui arrive tagué : un téléphone, une caméra.
fn gets_tagged(host: Way<'_>, other: Way<'_>) -> bool {
    let is_told = |vlan| other.sent().is_some_and(|sent| sent.has(vlan));
    !host.relays && host.tagged().is_none() && host.vlans.untagged.is_some_and(is_told)
}

/// Les VLAN qu'un bout envoie tagués, et que l'autre n'attend pas.
fn lost(a: Way<'_>, b: Way<'_>, of_a: &Set, of_b: &Set) -> Set {
    let mut lost = Set::default();
    if of_a.is_all() || of_b.is_all() {
        return lost;
    }
    for (from, to, sent, awaited) in [(a, b, of_a, of_b), (b, a, of_b, of_a)] {
        // Un poste ne prend que ce qui le regarde, et un accès ne dit pas ce qu'il laisse de côté : seulement sa voix.
        if !to.relays || voice(to.vlans).is_some() && voice(from.vlans).is_none() {
            continue;
        }
        let mut own = sent.without(awaited);
        // Le sien, non tagué, noté aussi dans sa liste.
        own.remove(from.vlans.untagged);
        if from.vlans.untagged.is_none() {
            own.remove(to.vlans.untagged);
        }
        lost.add(&own);
    }
    lost
}

/// Mots de 64 bits pour tous les numéros.
const WORDS: usize = 64;

/// Des VLAN, un bit chacun.
#[derive(Clone)]
pub(crate) struct Set([u64; WORDS]);

impl Default for Set {
    fn default() -> Self {
        Self([0; WORDS])
    }
}

impl Set {
    pub(crate) fn new(list: &VlanList) -> Self {
        let mut set = Self::default();
        // Le modèle ne donne ses plages que par écrit : « 10,20,30-40 ».
        for part in list.to_string().split(',') {
            let (first, last) = part.split_once('-').unwrap_or((part, part));
            if let (Ok(first), Ok(last)) = (first.parse(), last.parse()) {
                for vlan in first..=last {
                    let (word, bit) = place(vlan);
                    set.0[word] |= bit;
                }
            }
        }
        set
    }

    pub(crate) fn has(&self, vlan: VlanId) -> bool {
        self.holds(vlan.number())
    }

    fn holds(&self, vlan: u16) -> bool {
        let (word, bit) = place(vlan);
        self.0[word] & bit != 0
    }

    pub(crate) fn remove(&mut self, vlan: Option<VlanId>) {
        if let Some(vlan) = vlan {
            let (word, bit) = place(vlan.number());
            self.0[word] &= !bit;
        }
    }

    pub(crate) fn without(&self, other: &Self) -> Self {
        Self(std::array::from_fn(|word| self.0[word] & !other.0[word]))
    }

    pub(crate) fn put(&mut self, vlan: VlanId) {
        let (word, bit) = place(vlan.number());
        self.0[word] |= bit;
    }

    pub(crate) fn add(&mut self, other: &Self) {
        for (word, other) in self.0.iter_mut().zip(other.0) {
            *word |= other;
        }
    }

    /// « Tous » : `1-4094`, ou ce qu'un switch en écrit, sans ceux qu'il se réserve : `2-1001`, `1-3967,4048-4093`.
    pub(crate) fn is_all(&self) -> bool {
        (2..=1_001).all(|vlan| self.holds(vlan))
    }

    /// Ses numéros, dans l'ordre.
    pub(crate) fn numbers(&self) -> impl Iterator<Item = u16> {
        (1..=VlanId::MAX).filter(|vlan| self.holds(*vlan))
    }

    /// Ses morceaux, dans l'ordre.
    fn ranges(&self) -> Vec<(u16, u16)> {
        let mut ranges: Vec<(u16, u16)> = Vec::new();
        for vlan in self.numbers() {
            match ranges.last_mut() {
                Some((_, last)) if *last + 1 == vlan => *last = vlan,
                _ => ranges.push((vlan, vlan)),
            }
        }
        ranges
    }
}

/// Le mot et le bit d'un numéro. Le dernier, 4094, est dans le dernier mot.
fn place(vlan: u16) -> (usize, u64) {
    (usize::from(vlan / 64) % WORDS, 1 << (vlan % 64))
}

/// « le VLAN 30 ne passe pas », « les VLAN 30,40-42 ne passent pas ».
fn stopped(ranges: &[(u16, u16)]) -> String {
    let parts = ranges.iter().map(|(first, last)| match first == last {
        true => first.to_string(),
        false => format!("{first}-{last}"),
    });
    let list = parts.collect::<Vec<_>>().join(",");
    match ranges {
        [(first, last)] if first == last => format!("le VLAN {list} ne passe pas"),
        _ => format!("les VLAN {} ne passent pas", shortened(&list)),
    }
}

/// Une liste, ses premiers morceaux seulement si elle est longue.
fn shortened(list: &str) -> String {
    match list.match_indices(',').nth(SHOWN - 1) {
        Some((at, _)) => format!("{}…", &list[..=at]),
        None => list.to_owned(),
    }
}

/// Le titre, puis « Entre A et B. », dans le même ordre. Si une interface n'a pas de nom, le titre nomme les équipements, et cela suffit.
fn said(a: &Side<'_>, b: &Side<'_>) -> (String, String) {
    let (of_a, of_b) = (name(a.device), name(b.device));
    let (ends, between) = match a.name().zip(b.name()) {
        None => (format!("{of_a} {BOTH_ENDS} {of_b}"), String::new()),
        // Un câble peut revenir sur le même équipement.
        Some((a_port, b_port)) if a.device.id == b.device.id => {
            (format!("{a_port} {BOTH_ENDS} {b_port}"), format!("Sur {of_a}."))
        }
        Some((a_port, b_port)) => (
            format!("{a_port} {BOTH_ENDS} {b_port}"),
            format!("Entre {of_a} et {of_b}."),
        ),
    };
    let what = match a.aggregate.and(b.aggregate) {
        Some(_) => "Agrégat",
        None => "Câble",
    };
    (
        format!("{what} « {ends} » : VLAN différents aux extrémités"),
        between,
    )
}
