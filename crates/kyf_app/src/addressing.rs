//! L'adressage d'un schéma (planche 2R) : ses plages, qui a quelle adresse, et laquelle est libre. Aucune fenêtre ici.
//!
//! Tout se lit dans le document, rien n'y est écrit. Une plage vient d'un VLAN, qui la déclare, ou d'une adresse et de son masque quand
//! aucun VLAN ne la dit.
//!
//! - Une adresse, prise ou libre, compte dans la plus petite plage qui la contient, et nulle part ailleurs.
//! - Notée par plusieurs équipements, ou deux fois par le même, elle n'est prise qu'une fois.
//! - Le doublon est celui de la Revue : [`AddressBook`], et aucune autre règle.
//! - Une adresse qui apparaît quelque part n'est jamais dite libre. Mal écrite dans un champ d'adresse, elle est prise, et le champ
//!   s'annonce. Écrite ailleurs, dans un nom ou une note, elle est à vérifier : voir `mentions`.
//! - La passerelle est celle que les équipements notent. Si aucun n'en note, c'est l'adresse de l'équipement du réseau qui en a une dans
//!   plusieurs VLAN : il mène de l'un à l'autre. S'ils sont plusieurs, rien ne dit lequel : elle n'est « pas notée ».
//! - Une adresse est hors de sa plage si le câble dit un VLAN, et qu'elle n'est dans aucune plage de ce VLAN.
//!
//! Rien ne se compte adresse par adresse : une plage est deux nombres, ses adresses sont triées, et ses trous sont ce qui reste.

use crate::addresses::{AddressBook, Unread, Written, addresses_of, read};
use crate::following::Known;
use crate::review::relays;
use kyf_model::{Document, Interface, ObjectId, PortNature, VlanId};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::net::IpAddr;
use std::sync::Arc;
use subnet::{Key, address, key};

mod copy;
mod expected;
mod lines;
mod mentions;
mod search;
mod spans;
mod subnet;
pub mod texts;

pub(crate) use copy::Row;
use expected::Expected;
pub use lines::{Kind, Line, Opened, Spot, Told};
use mentions::Mentions;
pub use mentions::{Doubt, Mentioned};
pub use subnet::Subnet;

/// Qui a une adresse : un équipement, ou l'une de ses interfaces. Ce sont des rangs dans le document.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Holder {
    /// Le rang de l'équipement.
    pub device: usize,
    /// Celui de l'interface ; `None` pour l'adresse de gestion.
    pub port: Option<usize>,
}

/// Une adresse prise.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Taken {
    /// L'adresse.
    pub address: IpAddr,
    /// Ceux qui l'ont, chacun une fois, dans l'ordre du schéma. Aucun si des équipements la notent comme passerelle, et que personne ne
    /// la porte.
    pub holders: Vec<Holder>,
    /// Vrai si c'est une passerelle de la plage.
    pub is_gateway: bool,
    /// Les doublons : à chaque fois, les rangs des équipements qui se gênent.
    pub clashes: Vec<Vec<usize>>,
}

/// Des adresses libres qui se suivent, de la première à la dernière.
pub type Gap = (IpAddr, IpAddr);

/// Ce qu'il y a dans une plage.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Content {
    /// Les adresses prises, dans l'ordre.
    pub taken: Vec<Taken>,
    /// Les trous, dans l'ordre.
    pub gaps: Vec<Gap>,
    /// Les plages plus petites qui y sont. Leurs adresses, libres ou prises, sont à elles.
    pub nested: Vec<Subnet>,
    /// Celles qui sont écrites quelque part sans être à personne : elles ne se proposent pas.
    pub doubts: Vec<Doubt>,
    /// Combien d'adresses sont libres.
    pub free: u128,
    /// Combien de doublons.
    pub doubles: usize,
}

impl Content {
    /// La première adresse libre.
    pub fn next(&self) -> Option<IpAddr> {
        self.gaps.first().map(|gap| gap.0)
    }

    /// Les passerelles de la plage.
    pub fn gateways(&self) -> impl Iterator<Item = &Taken> {
        self.taken.iter().filter(|one| one.is_gateway)
    }
}

/// Une plage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Range {
    /// Ses bouts.
    pub subnet: Subnet,
    /// Le VLAN qui la déclare. `None` : elle vient des adresses, et aucun VLAN ne la dit.
    pub vlan: Option<Known>,
    /// Ce qu'il y a dedans. Deux VLAN qui déclarent la même plage ont le même.
    pub content: Arc<Content>,
    /// Les autres plages déclarées qui la recouvrent, ou qu'elle recouvre.
    pub overlap: Option<Overlap>,
}

/// Des plages déclarées qui ont des adresses en commun avec une autre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Overlap {
    /// Le rang de la plus proche.
    pub with: usize,
    /// Combien il y en a d'autres.
    pub others: usize,
}

/// Une adresse qui n'est pas dans la plage de son VLAN.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stray {
    /// L'adresse.
    pub address: IpAddr,
    /// Qui l'a.
    pub holder: Holder,
    /// Le VLAN que dit son câble, ou son interface.
    pub vlan: VlanId,
    /// Vrai si c'est l'interface elle-même qui est dans ce VLAN, et non son câble.
    pub is_inside: bool,
    /// Le rang de la plage où elle est.
    pub range: Option<usize>,
}

/// Où est écrit ce qui n'a pas été compté.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Source {
    /// Sur un équipement.
    Holder(Holder),
    /// Dans un VLAN : son rang.
    Vlan(usize),
    /// Dans la passerelle d'un équipement.
    Gateway {
        /// Son rang.
        device: usize,
        /// Combien d'autres l'écrivent pareil.
        others: usize,
    },
}

/// Pourquoi une adresse n'a pas été comptée.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// Ce n'en est pas une : « DHCP ».
    Words,
    /// Elle n'a pas de masque, et aucune plage ne la contient.
    NoMask,
    /// Son masque n'existe pas.
    WrongMask,
    /// C'est celle d'un réseau.
    Network,
    /// C'est celle d'une diffusion.
    Broadcast,
    /// Elle ne vaut que pour la machine, ou pour son câble.
    Local,
    /// Elle est seule dans sa plage, `/32`, et aucune autre ne la contient.
    Alone,
}

/// Ce qui n'a pas été compté.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Uncounted {
    /// Tel qu'il est écrit.
    pub text: String,
    /// L'adresse, si c'en est une.
    pub address: Option<IpAddr>,
    /// Où.
    pub source: Source,
    /// Pourquoi.
    pub reason: Reason,
    /// Son doublon, sur la dernière ligne qui a cette adresse.
    pub clashes: Vec<Vec<usize>>,
    /// Vrai si une adresse s'y lit quand même, et qu'elle est prise dans une plage.
    pub is_held: bool,
    /// Les adresses qui s'y lisent.
    readable: Vec<Key>,
}

/// L'adressage d'un document. Un par état du document, à garder tant qu'il ne change pas.
pub struct Addressing {
    document: Arc<Document>,
    /// Les plages : par numéro de VLAN, puis celles qu'aucun ne déclare.
    pub ranges: Vec<Range>,
    /// Les adresses hors de leur plage, dans l'ordre du schéma.
    pub strays: Vec<Stray>,
    /// Ce qui n'a pas été compté, dans l'ordre du schéma.
    pub uncounted: Vec<Uncounted>,
    /// Combien de points sont à vérifier.
    points: usize,
    expected: Expected,
    mentions: Mentions,
}

/// Sans les textes : ils décrivent le réseau de quelqu'un.
impl std::fmt::Debug for Addressing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Addressing({} plages)", self.ranges.len())
    }
}

/// Une adresse lue sur un équipement.
struct Noted<'a> {
    key: Key,
    prefix: Option<u32>,
    holder: Holder,
    text: &'a str,
}

impl Noted<'_> {
    /// La plage que disent cette adresse et son masque. Un masque de 0 n'en dit aucune, et un `/32` ne dit que l'adresse elle-même.
    fn subnet(&self) -> Option<Subnet> {
        let most = if self.key.0 { 128 } else { 32 };
        let prefix = self.prefix.filter(|prefix| (1..most).contains(prefix))?;
        Subnet::of(address(self.key), prefix)
    }

    /// Elle ne compte pas. `range` : la plage où elle est quand même, à l'un de ses bouts.
    fn uncounted(&self, range: Option<Subnet>) -> Uncounted {
        let reason = match range {
            Some(own) if own.ends().0 == self.key => Reason::Network,
            Some(own) if own.ends().1 == self.key => Reason::Broadcast,
            Some(_) => Reason::Local,
            None if self.prefix.is_some_and(|prefix| prefix > 0) => Reason::Alone,
            None if !self.key.0 && self.key.1 & 0xff == 0 => Reason::Network,
            None => Reason::NoMask,
        };
        uncounted(
            self.text,
            Some(address(self.key)),
            Source::Holder(self.holder),
            reason,
        )
    }
}

fn uncounted(text: &str, address: Option<IpAddr>, source: Source, reason: Reason) -> Uncounted {
    Uncounted {
        text: text.to_owned(),
        address,
        source,
        reason,
        clashes: Vec::new(),
        is_held: false,
        readable: Vec::new(),
    }
}

/// Un champ d'adresse mal écrit, et les adresses qui s'y lisent quand même.
fn unread(text: &str, source: Source, why: Unread) -> Uncounted {
    let reason = match why {
        Unread::WrongPrefix { .. } => Reason::WrongMask,
        Unread::NotAnAddress => Reason::Words,
    };
    let found = spans::read_all(text).all.into_iter();
    Uncounted {
        readable: found.flat_map(|(first, last)| [first, last]).collect(),
        ..uncounted(text, None, source, reason)
    }
}

/// Toutes les adresses écrites sur des équipements. Ce qui n'est pas celle d'une machine va dans `others`.
fn noted<'a>(document: &'a Document, others: &mut Vec<Uncounted>) -> Vec<Noted<'a>> {
    let mut all = Vec::new();
    for (device, own) in document.devices().iter().enumerate() {
        let ports = own
            .interfaces
            .iter()
            .enumerate()
            .flat_map(|(port, own)| addresses_of(own).map(move |text| (Some(port), text)));
        let texts = own.address.iter().map(|text| (None, text)).chain(ports);
        for (port, text) in texts {
            let text = text.trim();
            if text.is_empty() {
                continue;
            }
            let holder = Holder { device, port };
            let source = Source::Holder(holder);
            match read(text) {
                // « 10.0.11.0 » sans masque : sa plage dira si c'est le réseau, ou une adresse comme une autre.
                Ok(written) if written.is_one_host() || is_bare_zero(written) => all.push(Noted {
                    key: key(written.address),
                    prefix: written.prefix,
                    holder,
                    text,
                }),
                Ok(written) => {
                    let own = written
                        .prefix
                        .and_then(|prefix| Subnet::of(written.address, prefix));
                    let ends = own.map(Subnet::ends);
                    let is_end =
                        |end: fn(&(Key, Key)) -> Key| ends.as_ref().map(end) == Some(key(written.address));
                    let reason = if is_end(|ends| ends.0) {
                        Reason::Network
                    } else if is_end(|ends| ends.1) {
                        Reason::Broadcast
                    } else {
                        Reason::Local
                    };
                    // « 10.0.11.0/24 » est un réseau pour son masque, mais pas dans une plage en /23.
                    others.push(Uncounted {
                        readable: vec![key(written.address)],
                        ..uncounted(text, Some(written.address), source, reason)
                    });
                }
                Err(why) => others.push(unread(text, source, why)),
            }
        }
    }
    all
}

/// Vrai pour « 10.0.20.0 » sans masque : hors de toute plage, c'est un réseau.
fn is_bare_zero(written: Written) -> bool {
    let alone = Written {
        prefix: Some(32),
        ..written
    };
    let ends_in_zero = matches!(written.address, IpAddr::V4(own) if own.octets()[3] == 0);
    ends_in_zero && written.prefix.is_none() && alone.is_one_host()
}

/// Les plages que les VLAN déclarent, et pour chacune ces VLAN, par numéro. Ce qui n'en est pas une va dans `others`.
fn declared(document: &Document, others: &mut Vec<Uncounted>) -> BTreeMap<Subnet, BTreeMap<VlanId, usize>> {
    let mut all: BTreeMap<Subnet, BTreeMap<VlanId, usize>> = BTreeMap::new();
    for (rank, vlan) in document.vlans().iter().enumerate() {
        let texts = vlan.details.iter().flat_map(|own| &own.subnets);
        for text in texts.map(|text| text.trim()).filter(|text| !text.is_empty()) {
            let (address, reason) = match read(text) {
                Ok(written) => {
                    let subnet = written
                        .prefix
                        .and_then(|prefix| Subnet::of(written.address, prefix));
                    if let Some(subnet) = subnet {
                        all.entry(subnet).or_default().entry(vlan.number).or_insert(rank);
                        continue;
                    }
                    (Some(written.address), Reason::NoMask)
                }
                Err(Unread::WrongPrefix { .. }) => (None, Reason::WrongMask),
                Err(Unread::NotAnAddress) => (None, Reason::Words),
            };
            others.push(uncounted(text, address, Source::Vlan(rank), reason));
        }
    }
    all
}

/// Des plages triées : la plus grande d'abord, puis celles qu'elle contient.
struct Tree {
    all: Vec<Subnet>,
    /// Pour chacune, la plus petite qui la contient.
    parents: Vec<Option<usize>>,
}

impl Tree {
    fn new(all: BTreeSet<Subnet>) -> Self {
        let all: Vec<Subnet> = all.into_iter().collect();
        let mut parents = Vec::with_capacity(all.len());
        let mut open: Vec<usize> = Vec::new();
        for (rank, own) in all.iter().enumerate() {
            while open.last().is_some_and(|last| !all[*last].holds(*own)) {
                open.pop();
            }
            parents.push(open.last().copied());
            open.push(rank);
        }
        Self { all, parents }
    }

    /// La plus petite plage qui contient cette adresse.
    fn smallest(&self, key: Key) -> Option<usize> {
        let after = self.all.partition_point(|own| own.ends().0 <= key);
        let mut rank = after.checked_sub(1);
        while let Some(own) = rank.filter(|own| !self.all[*own].has_key(key)) {
            rank = self.parents[own];
        }
        rank
    }

    /// La même, si elle y est celle d'une machine.
    fn giving(&self, key: Key) -> Option<usize> {
        self.smallest(key).filter(|rank| self.all[*rank].gives(key))
    }

    /// Vrai si la plus petite plage de l'une a aussi l'autre. Chacune dans la sienne, elles sont les deux bouts d'un lien, même si une
    /// grande plage, 10.0.0.0/8, les contient toutes les deux.
    fn has_both(&self, one: Key, other: Key) -> bool {
        let reaches = |from: Key, to: Key| self.smallest(from).is_some_and(|rank| self.all[rank].has_key(to));
        reaches(one, other) || reaches(other, one)
    }

    /// Celles qui contiennent cette plage, de la plus petite à la plus grande.
    fn above(&self, rank: usize) -> impl Iterator<Item = usize> {
        std::iter::successors(self.parents[rank], |own| self.parents[*own])
    }
}

/// Les adresses prises d'une plage, et ceux qui les ont.
type Held = BTreeMap<Key, Vec<Holder>>;

/// Ajoute celui-ci. Un équipement n'y est qu'une fois ; son interface en dit plus que l'adresse de gestion.
fn hold(holders: &mut Vec<Holder>, own: Holder) {
    match holders.iter_mut().find(|other| other.device == own.device) {
        Some(other) => other.port = other.port.or(own.port),
        None => holders.push(own),
    }
}

/// Les passerelles que l'on note, dans chaque plage. Ce qui n'en est pas une va dans `others`, une fois par texte : tout un étage a la même.
fn noted_gateways(
    document: &Document,
    tree: &Tree,
    others: &mut Vec<Uncounted>,
) -> HashMap<usize, BTreeSet<Key>> {
    let mut all: HashMap<usize, BTreeSet<Key>> = HashMap::new();
    let mut told: HashMap<&str, usize> = HashMap::new();
    for (device, own) in document.devices().iter().enumerate() {
        let text = own.details.as_ref().map_or("", |own| own.gateway.trim());
        if text.is_empty() {
            continue;
        }
        if let Some(Source::Gateway { others, .. }) = told.get(text).map(|rank| &mut others[*rank].source) {
            *others += 1;
            continue;
        }
        let source = Source::Gateway { device, others: 0 };
        let wrong = match read(text) {
            Ok(written) => {
                let own = key(written.address);
                let Some(range) = tree.smallest(own).map(|rank| tree.all[rank]) else {
                    // Dans aucune plage de ce schéma : rien à y redire.
                    continue;
                };
                if let Some(rank) = tree.giving(own) {
                    all.entry(rank).or_default().insert(own);
                    continue;
                }
                let reason = match range.ends() {
                    (first, _) if first == own => Reason::Network,
                    (_, last) if last == own => Reason::Broadcast,
                    _ => Reason::Local,
                };
                uncounted(text, Some(written.address), source, reason)
            }
            Err(why) => {
                let mut wrong = unread(text, source, why);
                for own in &wrong.readable {
                    if let Some(rank) = tree.giving(*own) {
                        all.entry(rank).or_default().insert(*own);
                        wrong.is_held = true;
                    }
                }
                wrong
            }
        };
        told.insert(text, others.len());
        others.push(wrong);
    }
    all
}

/// Les passerelles de chaque plage : celles que l'on note, sinon celle du seul équipement qui mène d'un VLAN à l'autre.
fn gateways(
    document: &Document,
    mut all: HashMap<usize, BTreeSet<Key>>,
    held: &HashMap<usize, Held>,
) -> HashMap<usize, BTreeSet<Key>> {
    // Ceux qui ont une adresse dans plusieurs plages, par une interface de VLAN ou une sous-interface.
    let mut doors: BTreeMap<usize, BTreeSet<(usize, Key)>> = BTreeMap::new();
    for (rank, own) in held {
        for (key, holders) in own {
            for holder in holders {
                let device = &document.devices()[holder.device];
                let port = holder.port.and_then(|port| device.interfaces.get(port));
                let is_inner =
                    |port: &Interface| matches!(port.nature, PortNature::Vlan | PortNature::SubInterface);
                if port.is_some_and(is_inner) && relays(device) {
                    doors.entry(holder.device).or_default().insert((*rank, *key));
                }
            }
        }
    }
    let mut guessed: HashMap<usize, BTreeSet<Key>> = HashMap::new();
    for own in doors.values() {
        let ranks: BTreeSet<usize> = own.iter().map(|(rank, _)| *rank).collect();
        if ranks.len() > 1 {
            for (rank, key) in own {
                guessed.entry(*rank).or_default().insert(*key);
            }
        }
    }
    for (rank, own) in guessed {
        if own.len() == 1 {
            all.entry(rank).or_insert(own);
        }
    }
    all
}

/// Les trous d'une plage : ce que ni une adresse prise, ni une plage plus petite n'occupe.
fn gaps(subnet: Subnet, taken: &[Taken], nested: &[Subnet]) -> Vec<Gap> {
    let ((is_six, first), (_, last)) = subnet.usable();
    let points = taken.iter().map(|one| (key(one.address).1, key(one.address).1));
    let blocks = nested.iter().map(|own| {
        let (first, last) = own.ends();
        (first.1, last.1)
    });
    let mut busy: Vec<(u128, u128)> = points.chain(blocks).collect();
    busy.sort_unstable();
    let mut gaps = Vec::new();
    let mut add = |from: u128, to: u128| gaps.push((address((is_six, from)), address((is_six, to))));
    // `None` : la plage va jusqu'à la dernière adresse qui existe, et elle est occupée.
    let mut next = Some(first);
    for (from, to) in busy {
        let Some(start) = next else { break };
        if from > start && start <= last {
            add(start, (from - 1).min(last));
        }
        next = to.checked_add(1).map(|after| after.max(start));
    }
    if let Some(start) = next.filter(|start| *start <= last) {
        add(start, last);
    }
    gaps
}

impl Addressing {
    /// Relit tout le document.
    pub fn new(document: &Arc<Document>) -> Self {
        let mut uncounted = Vec::new();
        let noted = noted(document, &mut uncounted);
        let declared = declared(document, &mut uncounted);
        let tree = Tree::new(declared.keys().copied().collect());
        // Ce que les adresses disent d'elles-mêmes, quand aucun VLAN ne les a.
        let own = noted.iter().filter(|one| tree.smallest(one.key).is_none());
        let guessed: BTreeSet<Subnet> = own.filter_map(Noted::subnet).collect();
        let tree = Tree::new(tree.all.iter().copied().chain(guessed).collect());
        // Une plage devinée dont l'adresse est dans une autre, plus petite, n'apprend rien : elle s'en va.
        let used: BTreeSet<usize> = noted.iter().filter_map(|one| tree.smallest(one.key)).collect();
        let kept = tree.all.iter().enumerate();
        let kept = kept.filter(|(rank, own)| used.contains(rank) || declared.contains_key(own));
        let tree = Tree::new(kept.map(|(_, own)| *own).collect());

        let mut held: HashMap<usize, Held> = HashMap::new();
        for one in &noted {
            match tree.smallest(one.key) {
                Some(rank) if tree.all[rank].gives(one.key) => {
                    let own = held.entry(rank).or_default();
                    hold(own.entry(one.key).or_default(), one.holder);
                }
                range => uncounted.push(one.uncounted(range.map(|rank| tree.all[rank]))),
            }
        }
        // Mal écrite, une adresse est prise quand même.
        for one in &mut uncounted {
            let Source::Holder(holder) = one.source else {
                continue;
            };
            for own in &one.readable {
                if let Some(rank) = tree.giving(*own) {
                    let holders = held.entry(rank).or_default().entry(*own).or_default();
                    hold(holders, holder);
                    one.is_held = true;
                }
            }
        }
        let noted_gateways = noted_gateways(document, &tree, &mut uncounted);
        // Le même mot, écrit deux fois sur le même équipement, n'apprend rien de plus.
        uncounted.sort_by_key(|one| one.source);
        let mut seen: HashSet<(Option<usize>, String)> = HashSet::new();
        uncounted.retain(|one| match one.source {
            Source::Holder(own) => seen.insert((Some(own.device), one.text.clone())),
            Source::Vlan(_) | Source::Gateway { .. } => true,
        });

        let mut clashes = clashes(document);
        let mut points: usize = clashes.values().map(Vec::len).sum();
        let mut gateways = gateways(document, noted_gateways, &held);
        points += gateways.values().filter(|own| own.len() > 1).count();
        let mut nested: Vec<Vec<Subnet>> = vec![Vec::new(); tree.all.len()];
        for (rank, parent) in tree.parents.iter().enumerate() {
            if let Some(parent) = parent {
                nested[*parent].push(tree.all[rank]);
            }
        }
        let mentions = Mentions::new(document, |first, last| tree.has_both(first, last));
        let contents: Vec<Arc<Content>> = nested
            .into_iter()
            .enumerate()
            .map(|(rank, nested)| {
                let own = held.remove(&rank).unwrap_or_default();
                let gateways = gateways.remove(&rank).unwrap_or_default();
                Arc::new(content(
                    tree.all[rank],
                    (own, &gateways, nested),
                    &mentions,
                    &mut clashes,
                ))
            })
            .collect();
        // Un doublon hors de toute plage se dit là où l'adresse se lit, après la dernière.
        for one in uncounted.iter_mut().rev() {
            let own = one.address.and_then(|address| clashes.remove(&address));
            one.clashes = own.unwrap_or_default();
        }

        let (ranges, overlapping) = ranges(document, &tree, &declared, &contents);
        let expected = Expected::new(document);
        let strays = strays(&noted, &ranges, &tree, &expected);
        Self {
            document: Arc::clone(document),
            points: points + overlapping + strays.len(),
            ranges,
            strays,
            uncounted,
            expected,
            mentions,
        }
    }

    /// Le document qu'il a lu.
    pub fn document(&self) -> &Arc<Document> {
        &self.document
    }

    /// Combien de points sont à vérifier : chaque doublon, chaque plage qui en recouvre une autre, chaque plage à plusieurs passerelles, et
    /// chaque adresse hors de sa plage.
    pub fn points(&self) -> usize {
        self.points
    }

    /// Vrai s'il n'y a rien à montrer.
    pub fn is_empty(&self) -> bool {
        self.ranges.is_empty() && self.strays.is_empty() && self.uncounted.is_empty()
    }

    /// Où cette adresse est écrite, hors d'un champ d'adresse qui se lit.
    pub fn mentioned(&self, address: IpAddr) -> Option<Mentioned> {
        let range = self.range_of(address).and_then(|rank| self.ranges.get(rank));
        self.mentions.place(address, range.map(|range| range.subnet))
    }

    /// Une adresse libre à proposer à cet équipement, ou à ce port, et le rang de sa plage. Elle est de la même famille que celle qu'elle
    /// remplace : une IPv4 ne dépanne pas une IPv6. `None` s'il en a déjà une qui convient, ou si rien
    /// ne dit dans quelle plage la prendre.
    pub fn spare(&self, device: &ObjectId, port: Option<&ObjectId>) -> Option<(usize, IpAddr)> {
        let rank = self.document.rank(device)?;
        let own = self.document.devices().get(rank)?;
        let port = match port {
            Some(id) => Some(own.interfaces.iter().position(|port| port.id == *id)?),
            None => None,
        };
        let text = match port {
            Some(port) => own.interfaces.get(port)?.address.as_deref(),
            None => own.address.as_deref(),
        };
        let holder = Holder { device: rank, port };
        let in_vlan = |before: Option<IpAddr>| {
            let vlan = self.expected.of(holder)?.vlan;
            let is_same = |range: &Range| {
                range.vlan.as_ref().is_some_and(|own| own.number == vlan)
                    && before.is_none_or(|before| range.subnet.is_six() == before.is_ipv6())
            };
            let all = self.ranges.iter().enumerate();
            let mut all = all.filter(|(_, range)| is_same(range));
            all.find_map(|(rank, range)| Some((rank, range.content.next()?)))
        };
        let is_written = |text: &str| !text.trim().is_empty();
        let Some(text) = text.map(str::trim).filter(|text| is_written(text)) else {
            // Un poste qui a son adresse sur un port n'en attend pas une seconde.
            let mut ports = own.interfaces.iter();
            let has_one = port.is_none() && ports.any(|port| port.address.as_deref().is_some_and(is_written));
            return in_vlan(None).filter(|_| !has_one);
        };
        let address = read(text).ok()?.address;
        let is_own = |stray: &Stray| stray.address == address && stray.holder.device == rank;
        if self.strays.iter().any(is_own) {
            return in_vlan(Some(address));
        }
        let (at, taken) = self.taken(address)?;
        let is_double = taken.clashes.iter().any(|all| all.contains(&rank));
        let next = self.ranges.get(at)?.content.next();
        next.filter(|_| is_double).map(|next| (at, next))
    }

    /// Vrai si cette adresse peut aller à cet équipement, ou à ce port : elle est libre, ou déjà à lui. L'adresse de gestion est souvent celle
    /// d'un port ; deux ports, eux, n'ont pas la même.
    pub fn gives(&self, address: IpAddr, device: &ObjectId, port: Option<&ObjectId>) -> bool {
        let Some(rank) = self.document.rank(device) else {
            return false;
        };
        let Some((_, taken)) = self.taken(address) else {
            let range = self.range_of(address).and_then(|rank| self.ranges.get(rank));
            let at = key(address);
            return range.is_some_and(|range| {
                let after = range.content.gaps.partition_point(|(first, _)| key(*first) <= at);
                let gap = after.checked_sub(1).and_then(|rank| range.content.gaps.get(rank));
                gap.is_some_and(|(_, last)| at <= key(*last))
            });
        };
        let ports = self.document.devices()[rank].interfaces.iter();
        let port = port.and_then(|id| ports.clone().position(|own| own.id == *id));
        let is_own = |holder: &Holder| {
            holder.device == rank && (holder.port.is_none() || port.is_none() || holder.port == port)
        };
        !taken.holders.is_empty() && taken.holders.iter().all(is_own)
    }

    /// La plage où cette adresse est prise, et ce que l'on en sait.
    fn taken(&self, address: IpAddr) -> Option<(usize, &Taken)> {
        let rank = self.range_of(address)?;
        let taken = &self.ranges.get(rank)?.content.taken;
        let at = taken.binary_search_by_key(&key(address), |one| key(one.address));
        Some((rank, taken.get(at.ok()?)?))
    }

    /// Le rang de la plus petite plage qui contient cette adresse, réseau et diffusion compris.
    pub fn range_of(&self, address: IpAddr) -> Option<usize> {
        let all = self.ranges.iter().enumerate();
        let all = all.filter(|(_, range)| range.subnet.has(address));
        // À égalité, la première.
        all.min_by_key(|(_, range)| std::cmp::Reverse(range.subnet.prefix()))
            .map(|(rank, _)| rank)
    }
}

/// Les doublons de la Revue, par adresse : à chaque fois, les rangs des équipements.
fn clashes(document: &Arc<Document>) -> HashMap<IpAddr, Vec<Vec<usize>>> {
    let mut all: HashMap<IpAddr, Vec<Vec<usize>>> = HashMap::new();
    for clash in AddressBook::new(document).clashes() {
        let mut devices: Vec<usize> = clash
            .places
            .iter()
            .filter_map(|(device, _)| document.rank(device))
            .collect();
        devices.dedup();
        all.entry(clash.address).or_default().push(devices);
    }
    all
}

/// Ce qu'il y a dans une plage.
fn content(
    subnet: Subnet,
    (mut held, gateways, nested): (Held, &BTreeSet<Key>, Vec<Subnet>),
    mentions: &Mentions,
    clashes: &mut HashMap<IpAddr, Vec<Vec<usize>>>,
) -> Content {
    for own in gateways {
        held.entry(*own).or_default();
    }
    let taken: Vec<Taken> = held
        .into_iter()
        .map(|(own, holders)| Taken {
            address: address(own),
            holders,
            is_gateway: gateways.contains(&own),
            clashes: clashes.remove(&address(own)).unwrap_or_default(),
        })
        .collect();
    let (gaps, doubts) = mentions.split(subnet, gaps(subnet, &taken, &nested));
    let size = |(first, last): &Gap| (key(*last).1 - key(*first).1).saturating_add(1);
    Content {
        doubles: taken.iter().map(|one| one.clashes.len()).sum(),
        taken,
        free: gaps.iter().map(size).fold(0, u128::saturating_add),
        gaps,
        nested,
        doubts,
    }
}

/// Les plages dans l'ordre où elles se montrent, et combien en recouvrent une autre : deux qui se recouvrent font un seul point.
fn ranges(
    document: &Document,
    tree: &Tree,
    declared: &BTreeMap<Subnet, BTreeMap<VlanId, usize>>,
    contents: &[Arc<Content>],
) -> (Vec<Range>, usize) {
    let known = |rank: &usize| document.vlans().get(*rank).map(Known::declared);
    let mut all: Vec<(usize, Range)> = Vec::new();
    for (at, (subnet, content)) in tree.all.iter().zip(contents).enumerate() {
        let vlans: Vec<Option<Known>> = match declared.get(subnet) {
            Some(vlans) => vlans.values().map(known).collect(),
            None => vec![None],
        };
        for vlan in vlans {
            let content = Arc::clone(content);
            let range = Range {
                subnet: *subnet,
                vlan,
                content,
                overlap: None,
            };
            all.push((at, range));
        }
    }
    all.sort_by_key(|(at, range)| {
        (
            range
                .vlan
                .as_ref()
                .map_or(u32::MAX, |vlan| vlan.number.number().into()),
            *at,
        )
    });
    // Les rangs, à l'écran, de celles que des VLAN déclarent.
    let mut places: Vec<Vec<usize>> = vec![Vec::new(); tree.all.len()];
    for (rank, (at, range)) in all.iter().enumerate() {
        if range.vlan.is_some() {
            places[*at].push(rank);
        }
    }
    let mut below: Vec<(usize, Option<usize>)> = vec![(0, None); tree.all.len()];
    for (at, own) in places.iter().enumerate() {
        for above in tree.above(at).filter(|_| !own.is_empty()) {
            below[above].0 += own.len();
            below[above].1 = below[above].1.or(own.first().copied());
        }
    }
    let mut overlapping = 0;
    for (at, own) in places.iter().enumerate() {
        let (count, first) = tree.above(at).fold((0, None), |(count, first), above| {
            (
                count + places[above].len(),
                first.or(places[above].first().copied()),
            )
        });
        overlapping += if count > 0 {
            own.len()
        } else {
            own.len().saturating_sub(1)
        };
        for rank in own {
            let twin = own.iter().find(|other| *other != rank).copied();
            let total = count + own.len() - 1 + below[at].0;
            if let Some(with) = twin.or(first).or(below[at].1) {
                all[*rank].1.overlap = Some(Overlap {
                    with,
                    others: total - 1,
                });
            }
        }
    }
    (all.into_iter().map(|(_, range)| range).collect(), overlapping)
}

/// Les adresses qui ne sont dans aucune plage de leur VLAN.
fn strays(noted: &[Noted<'_>], ranges: &[Range], tree: &Tree, expected: &Expected) -> Vec<Stray> {
    let mut by_vlan: HashMap<VlanId, Vec<Subnet>> = HashMap::new();
    let mut ranks: HashMap<Subnet, usize> = HashMap::new();
    for (rank, range) in ranges.iter().enumerate() {
        ranks.entry(range.subnet).or_insert(rank);
        if let Some(vlan) = &range.vlan {
            by_vlan.entry(vlan.number).or_default().push(range.subnet);
        }
    }
    let mut all: Vec<Stray> = Vec::new();
    for one in noted {
        let Some(own) = expected.of(one.holder) else {
            continue;
        };
        // Un VLAN qui n'a pas de plage de cette famille ne dit rien.
        let is_out = |vlan: VlanId| {
            let own = by_vlan.get(&vlan).into_iter().flatten();
            let mut own = own.filter(|subnet| subnet.is_six() == one.key.0).peekable();
            own.peek().is_some() && own.all(|subnet| !subnet.has_key(one.key))
        };
        let is_seen = all.last().is_some_and(|last: &Stray| {
            last.holder.device == one.holder.device && last.address == address(one.key)
        });
        if is_out(own.vlan) && own.voice.is_none_or(is_out) && !is_seen {
            let range = tree.smallest(one.key).and_then(|at| ranks.get(&tree.all[at]));
            all.push(Stray {
                address: address(one.key),
                holder: one.holder,
                vlan: own.vlan,
                is_inside: own.is_inside,
                range: range.copied(),
            });
        }
    }
    all
}

#[cfg(test)]
mod tests;
