//! Lire une adresse IP, et trouver qui l'a déjà. La revue et les propriétés d'un équipement ont ici la même idée du doublon.
//!
//! Deux adresses se comparent sans leur masque : `10.0.0.1/24` et `10.0.0.1/16` sont la même. Rien n'est vérifié sur le réseau.
//! Ne comptent pas :
//! - ce qui n'est pas l'adresse d'une machine : « DHCP », une plage, un réseau (`10.0.20.0/24`), une diffusion, `0.0.0.0`, `::`, une
//!   boucle locale, une adresse de lien (`169.254…`, `fe80::…`) ;
//! - l'équipement lui-même, dont l'adresse de gestion est souvent celle d'un port, et celui dessiné deux fois sous le même nom et le même type ;
//! - une adresse partagée exprès : deux équipements unis par un lien de haute disponibilité ou de pile, la passerelle d'un VLAN portée
//!   par plusieurs switchs, un nom qui dit « VIP » ou « VRRP », un cluster ou un conteneur et leur hôte ;
//! - deux équipements du même type qui ont chacun un port de haute disponibilité, et pas encore de double : leur lien passe souvent par
//!   un switch, et deux pare-feu sans rapport qui auraient la même adresse se taisent alors aussi ;
//! - la même adresse privée dans deux réseaux que seul l'extérieur relie, ou que rien ne relie : deux sites ;
//! - une adresse IPv4 publique notée aussi sur la box, le routeur ou le pare-feu qui la porte pour un autre ;
//! - un port coupé : il ne répond pas ;
//! - ce qui n'est pas à nous : Internet, un opérateur, un site distant.

use kyf_model::{Device, Document, End, Interface, Link, Medium, ObjectId, PortNature, fold};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;

/// Ce que dit le nom d'une adresse portée par plusieurs.
const SHARED: [&str; 9] = [
    "vip",
    "vrrp",
    "hsrp",
    "glbp",
    "carp",
    "virtual",
    "virtuel",
    "virtuelle",
    "anycast",
];

/// Ce que dit le nom de plusieurs équipements dessinés en un seul. La panne de l'un n'est pas celle de tous, et leur adresse est à tous.
const TOGETHER: [&str; 7] = ["pile", "stack", "cluster", "vss", "chassis", "ha", "paire"];
/// Les ports qui unissent une paire, quand leur câble ne le dit pas.
const PAIRING: [&str; 5] = ["ha", "heartbeat", "failover", "sync", "pfsync"];
/// Ceux qui unissent une pile. Leur câble va toujours droit de l'un à l'autre.
const STACKING: [&str; 7] = ["stack", "stackport", "stackwise", "pile", "irf", "vsl", "svl"];

/// Une adresse lue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Written {
    /// L'adresse, sous sa forme la plus courte : deux façons d'écrire la même donnent la même.
    pub address: IpAddr,
    /// Son masque, en nombre de bits, s'il est écrit.
    pub prefix: Option<u32>,
}

/// Pourquoi un texte n'est pas une adresse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unread {
    /// Il n'y ressemble pas : « DHCP », une plage, une note.
    NotAnAddress,
    /// L'adresse se lit, pas son masque : `/33`. Il va de 0 à `most`.
    WrongPrefix {
        /// 32, ou 128 en IPv6.
        most: u32,
    },
}

/// Lit une adresse, seule ou suivie de son masque : `10.0.0.1`, `10.0.0.1/24`, `10.0.0.1 255.255.255.0`, `2001:db8::1/64`.
///
/// # Errors
/// Tout autre texte, même s'il contient une adresse.
pub fn read(text: &str) -> Result<Written, Unread> {
    let text = text.trim();
    let end = text.find(|sign: char| sign == '/' || sign.is_whitespace());
    let (own, mask) = match end {
        Some(end) => {
            let rest = text[end..].trim_start();
            (&text[..end], Some(rest.strip_prefix('/').unwrap_or(rest).trim()))
        }
        None => (text, None),
    };
    let address: IpAddr = own.parse().map_err(|_| Unread::NotAnAddress)?;
    let most = if address.is_ipv4() { 32 } else { 128 };
    let prefix = match mask {
        None => None,
        Some(mask) => {
            let is_number = !mask.is_empty() && mask.bytes().all(|sign| sign.is_ascii_digit());
            let bits = match mask.parse::<Ipv4Addr>() {
                Ok(mask) if address.is_ipv4() => {
                    let bits = mask.to_bits();
                    (bits.leading_ones() + bits.trailing_zeros() >= 32).then(|| bits.leading_ones())
                }
                _ if is_number => mask.parse().ok().filter(|bits| *bits <= most),
                _ => return Err(Unread::NotAnAddress),
            };
            Some(bits.ok_or(Unread::WrongPrefix { most })?)
        }
    };
    Ok(Written {
        address: address.to_canonical(),
        prefix,
    })
}

impl Written {
    /// Vrai pour l'adresse d'une seule machine.
    pub(crate) fn is_one_host(self) -> bool {
        match self.address {
            IpAddr::V4(own) => {
                let bits = own.to_bits();
                let hosts = u32::MAX.checked_shr(self.prefix.unwrap_or(24)).unwrap_or(0);
                // Dans un lien à deux, `/31`, les deux adresses servent. Sans masque, seule une fin en `.0` est sûrement un réseau.
                let is_network = hosts > 1 && bits & hosts == 0;
                let is_broadcast = hosts > 1 && self.prefix.is_some() && bits & hosts == hosts;
                // `0.0.0.0/8` : « pas encore d'adresse ».
                let is_special = own.octets()[0] == 0
                    || own.is_loopback()
                    || own.is_link_local()
                    || own.is_multicast()
                    || own.is_broadcast();
                !is_network && !is_broadcast && !is_special
            }
            IpAddr::V6(own) => {
                let hosts = u128::MAX.checked_shr(self.prefix.unwrap_or(128)).unwrap_or(0);
                let is_network = hosts > 1 && own.to_bits() & hosts == 0;
                let is_special = own.is_unspecified()
                    || own.is_loopback()
                    || own.is_multicast()
                    || own.is_unicast_link_local();
                !is_network && !is_special
            }
        }
    }
}

/// L'adresse d'une seule machine, ou rien.
fn host(text: &str) -> Option<IpAddr> {
    let written = read(text).ok()?;
    written.is_one_host().then_some(written.address)
}

/// Les adresses d'une interface : la première, puis les autres. Une adresse en plus gêne autant qu'une autre.
pub(crate) fn addresses_of(port: &Interface) -> impl Iterator<Item = &String> {
    let more = port.details.iter().flat_map(|own| &own.more_addresses);
    port.address.iter().chain(more)
}

/// Vrai si cette interface a cette adresse.
fn has(port: &Interface, address: IpAddr) -> bool {
    addresses_of(port).any(|text| host(text) == Some(address))
}

/// Un endroit où une adresse est écrite : un équipement, ou l'une de ses interfaces.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Place {
    /// Le rang de l'équipement.
    device: usize,
    /// Le rang de l'interface ; `None` pour l'adresse de gestion.
    port: Option<usize>,
}

/// Une adresse que plusieurs équipements ne devraient pas avoir.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clash {
    /// L'adresse.
    pub address: IpAddr,
    /// Où elle est écrite : l'équipement, et l'interface sauf pour l'adresse de gestion. Dans l'ordre du document, et toujours
    /// chez deux équipements au moins.
    pub places: Vec<(ObjectId, Option<ObjectId>)>,
}

/// Toutes les adresses d'un document. Une par état du document, à garder tant qu'il ne change pas.
pub struct AddressBook {
    document: Arc<Document>,
    /// Rangées par adresse, puis dans l'ordre du document.
    all: Vec<(IpAddr, Place)>,
    /// Le réseau de chaque équipement, l'extérieur mis à part. `None` : il n'a aucun câble.
    networks: Vec<Option<usize>>,
    /// L'ensemble de haute disponibilité de chaque équipement.
    pairs: Vec<usize>,
}

impl AddressBook {
    /// Relit tout le document.
    pub fn new(document: &Arc<Document>) -> Self {
        let mut all = Vec::new();
        for (device, own) in document.devices().iter().enumerate() {
            if !may_clash(own) {
                continue;
            }
            let ports = own.interfaces.iter().enumerate();
            let ports = ports
                .flat_map(|(rank, port)| addresses_of(port).map(move |text| (Some(rank), text, Some(port))));
            let texts = own.address.iter().map(|text| (None, text, None)).chain(ports);
            for (port, text, interface) in texts {
                if let Some(address) = host(text)
                    && interface.is_none_or(is_own)
                {
                    all.push((address, Place { device, port }));
                }
            }
        }
        all.sort_unstable();
        all.dedup();
        let (networks, pairs) = ties(document);
        Self {
            document: Arc::clone(document),
            all,
            networks,
            pairs,
        }
    }

    /// Le document qu'elle a lu.
    pub fn document(&self) -> &Arc<Document> {
        &self.document
    }

    /// Toutes les adresses en double, dans l'ordre du premier équipement qui a chacune.
    pub fn clashes(&self) -> Vec<Clash> {
        let same = self.all.chunk_by(|a, b| a.0 == b.0);
        let mut found: Vec<(Place, Clash)> = Vec::new();
        for same in same.filter(|same| same[0].1.device != same[same.len() - 1].1.device) {
            let address = same[0].0;
            let places: Vec<Place> = same.iter().map(|(_, place)| *place).collect();
            for group in self.networks_of(address, &places) {
                let group = self.at_fault(address, &group);
                if let Some(first) = group.first() {
                    let places = group.iter().map(|place| self.ids(*place)).collect();
                    found.push((*first, Clash { address, places }));
                }
            }
        }
        found.sort_by_key(|(first, _)| *first);
        found.into_iter().map(|(_, clash)| clash).collect()
    }

    /// Les autres équipements qui ont déjà l'adresse écrite dans `text`, dans l'ordre du document. `port` : l'interface qui la
    /// porte, ou `None` pour l'adresse de gestion. Il n'importe pas que le document l'ait déjà.
    ///
    /// Vide si le texte n'est pas l'adresse d'une machine, ou si aucun n'a de raison d'en être gêné.
    pub fn others(&self, device: &ObjectId, port: Option<&ObjectId>, text: &str) -> Vec<ObjectId> {
        self.find_others(device, port, text).unwrap_or_default()
    }

    /// Un autre port du même équipement qui a déjà cette adresse. Ni l'adresse de gestion, souvent celle d'un port, ni un port du même
    /// agrégat ne comptent.
    pub fn other_port(&self, device: &ObjectId, port: &ObjectId, text: &str) -> Option<ObjectId> {
        let address = host(text)?;
        let own = self.document.device(device)?;
        let me = own.interfaces.iter().find(|other| other.id == *port)?;
        let mut aggregates = self.document.aggregates().iter();
        let bundle = aggregates.find(|one| one.device == *device && one.members.contains(port));
        let is_same = |other: &&Interface| {
            other.id != *port
                && is_own(other)
                && has(other, address)
                && !bundle.is_some_and(|bundle| bundle.members.contains(&other.id))
        };
        if !is_own(me) {
            return None;
        }
        own.interfaces.iter().find(is_same).map(|other| other.id.clone())
    }

    fn find_others(&self, device: &ObjectId, port: Option<&ObjectId>, text: &str) -> Option<Vec<ObjectId>> {
        let address = host(text)?;
        let rank = self.document.rank(device)?;
        let own = self.document.devices().get(rank)?;
        let port = match port {
            Some(id) => Some(own.interfaces.iter().position(|port| port.id == *id)?),
            None => None,
        };
        let me = Place { device: rank, port };
        if !may_clash(own) || !self.port(me).is_none_or(is_own) {
            return None;
        }
        let start = self.all.partition_point(|(other, _)| *other < address);
        let same = self.all[start..]
            .iter()
            .take_while(|(other, _)| *other == address);
        let mut places: Vec<Place> = same
            .map(|(_, place)| *place)
            .filter(|place| place.device != rank)
            .collect();
        places.insert(places.partition_point(|place| *place < me), me);
        let mut groups = self.networks_of(address, &places).into_iter();
        let group = groups.find(|group| group.contains(&me))?;
        let mine = self.class(me, address);
        let mut others: Vec<usize> = group
            .into_iter()
            .filter(|place| self.class(*place, address).clashes(&mine, address))
            .map(|place| place.device)
            .collect();
        others.dedup();
        let id = |rank: usize| self.document.devices().get(rank).map(|device| device.id.clone());
        Some(others.into_iter().filter_map(id).collect())
    }

    /// Ces endroits, réseau par réseau. Un équipement encore sans câble va avec le premier qui en a.
    fn networks_of(&self, address: IpAddr, places: &[Place]) -> Vec<Vec<Place>> {
        if !is_private(address) {
            return vec![places.to_vec()];
        }
        let first = places.iter().find_map(|place| self.networks[place.device]);
        let mut groups: BTreeMap<Option<usize>, Vec<Place>> = BTreeMap::new();
        for place in places {
            let network = self.networks[place.device].or(first);
            groups.entry(network).or_default().push(*place);
        }
        groups.into_values().collect()
    }

    /// Ceux d'un même réseau qui en gênent au moins un autre. Se compte, sans les comparer deux à deux : ils peuvent être des
    /// milliers.
    fn at_fault(&self, address: IpAddr, group: &[Place]) -> Vec<Place> {
        let classes: Vec<Class> = group.iter().map(|place| self.class(*place, address)).collect();
        // Une passerelle ne gêne que ce qui n'en est pas une.
        let (mut any, mut plain) = (Tally::default(), Tally::default());
        for class in classes.iter().filter(|class| !class.is_carrier(address)) {
            any.add(class);
            if !class.is_gateway {
                plain.add(class);
            }
        }
        let is_at_fault = |class: &Class| {
            let rivals = if class.is_gateway { &plain } else { &any };
            !class.is_carrier(address) && rivals.has_rival(class)
        };
        let both = group.iter().zip(&classes);
        both.filter(|(_, class)| is_at_fault(class))
            .map(|(place, _)| *place)
            .collect()
    }

    fn class(&self, place: Place, address: IpAddr) -> Class {
        let device = &self.document.devices()[place.device];
        let is_gateway = |port: &Interface| port.nature == PortNature::Vlan;
        // Un switch se gère souvent par l'adresse d'un de ses VLAN.
        let has_gateway = || {
            let mut ports = device.interfaces.iter();
            ports.any(|port| is_gateway(port) && is_own(port) && has(port, address))
        };
        let name = fold(device.name.trim());
        Class {
            pair: self.pairs[place.device],
            name: (!name.is_empty()).then(|| format!("{} {name}", device.kind)),
            is_gateway: self.port(place).map_or_else(has_gateway, is_gateway),
            is_edge: is_edge(device),
        }
    }

    fn port(&self, place: Place) -> Option<&Interface> {
        self.document
            .devices()
            .get(place.device)?
            .interfaces
            .get(place.port?)
    }

    fn ids(&self, place: Place) -> (ObjectId, Option<ObjectId>) {
        let device = &self.document.devices()[place.device];
        (device.id.clone(), self.port(place).map(|port| port.id.clone()))
    }
}

/// Ce qui décide si deux équipements peuvent avoir la même adresse.
struct Class {
    /// Son ensemble de haute disponibilité : lui-même s'il est seul.
    pair: usize,
    /// Son type et son nom, sans casse ni accents. `None` s'il n'a pas de nom.
    name: Option<String>,
    is_gateway: bool,
    is_edge: bool,
}

impl Class {
    /// La règle, pour deux équipements du même réseau.
    fn clashes(&self, other: &Self, address: IpAddr) -> bool {
        self.pair != other.pair
            && (self.name.is_none() || self.name != other.name)
            && !(self.is_gateway && other.is_gateway)
            && !self.is_carrier(address)
            && !other.is_carrier(address)
    }

    /// Vrai s'il peut porter cette adresse pour un autre, par traduction.
    fn is_carrier(&self, address: IpAddr) -> bool {
        self.is_edge && address.is_ipv4() && !is_private(address)
    }
}

/// Combien se ressemblent.
#[derive(Default)]
struct Tally<'a> {
    all: usize,
    pairs: HashMap<usize, usize>,
    names: HashMap<&'a str, usize>,
    both: HashMap<(usize, &'a str), usize>,
}

impl<'a> Tally<'a> {
    fn add(&mut self, class: &'a Class) {
        self.all += 1;
        *self.pairs.entry(class.pair).or_default() += 1;
        if let Some(name) = &class.name {
            *self.names.entry(name).or_default() += 1;
            *self.both.entry((class.pair, name)).or_default() += 1;
        }
    }

    /// Vrai si l'un d'eux n'a ni son ensemble ni son nom.
    fn has_rival(&self, class: &'a Class) -> bool {
        let pair = self.pairs.get(&class.pair).copied().unwrap_or_default();
        let (name, both) = class.name.as_deref().map_or((0, 0), |name| {
            let names = self.names.get(name).copied().unwrap_or_default();
            let both = self.both.get(&(class.pair, name)).copied().unwrap_or_default();
            (names, both)
        });
        // Ceux qui ont les deux sont comptés deux fois.
        self.all + both > pair + name
    }
}

/// Faux pour ce dont l'adresse est aussi, normalement, celle d'un autre.
fn may_clash(device: &Device) -> bool {
    let is_group = matches!(
        &*device.kind,
        "cluster-virtualisation" | "cluster-kubernetes" | "compose" | "conteneur" | "baie"
    );
    !is_group && !is_outside(device) && !says(&device.name, &SHARED) && !is_together(device)
}

/// Faux pour une interface dont l'adresse est partagée exprès, ou qui ne répond pas.
fn is_own(port: &Interface) -> bool {
    let is_shared =
        port.nature == PortNature::Loopback || says(&port.name, &SHARED) || says(&port.name, &TOGETHER);
    !port.disabled && !is_shared
}

/// Vrai si son nom dit qu'il en représente plusieurs.
pub(crate) fn is_together(device: &Device) -> bool {
    says(&device.name, &TOGETHER)
}

/// Vrai si ce câble unit ses deux bouts en une paire ou en une pile : par son type, ou par le nom de ses deux ports.
pub(crate) fn is_pairing(document: &Document, link: &Link) -> bool {
    let says_so = |end: &End| {
        let mut ports = document
            .device(&end.device)
            .into_iter()
            .flat_map(|device| &device.interfaces);
        let port = ports.find(|port| Some(&port.id) == end.interface.as_ref());
        port.is_some_and(|port| says(&port.name, &PAIRING) || says(&port.name, &STACKING))
    };
    link.medium == Medium::HighAvailability || says_so(&link.a) && says_so(&link.b)
}

/// Vrai pour ce qui n'est pas à nous : Internet, un opérateur, un site distant, un nuage.
pub(crate) fn is_outside(device: &Device) -> bool {
    kyf_catalog::find(&device.kind).is_some_and(|kind| kind.category == "contexte")
}

/// Vrai pour ce qui porte souvent l'adresse publique d'un autre.
fn is_edge(device: &Device) -> bool {
    matches!(
        &*device.kind,
        "modem"
            | "cpe"
            | "routeur"
            | "pare-feu"
            | "sd-wan"
            | "cato-socket"
            | "passerelle-vpn"
            | "repartiteur"
    )
}

/// Vrai pour une adresse que deux réseaux séparés peuvent avoir chacun de leur côté.
fn is_private(address: IpAddr) -> bool {
    match address {
        // `100.64.0.0/10` : celles que les opérateurs se partagent.
        IpAddr::V4(own) => {
            own.is_private() || (own.octets()[0] == 100 && (64..128).contains(&own.octets()[1]))
        }
        IpAddr::V6(own) => own.is_unique_local(),
    }
}

/// Vrai si l'un des mots de ce nom est dans `words`, sans casse ni accents : « VIP-1 » et « vip2 » disent « vip ».
fn says(name: &str, words: &[&str]) -> bool {
    // Un schéma peut avoir un demi-million de ports : les noms sans accent se lisent sans copie.
    let folded = (!name.is_ascii()).then(|| fold(name));
    let name = folded.as_deref().unwrap_or(name);
    let mut own = name.split(|sign: char| !sign.is_alphanumeric());
    own.any(|word| {
        let word = word.trim_end_matches(|sign: char| sign.is_ascii_digit());
        words.iter().any(|one| one.eq_ignore_ascii_case(word))
    })
}

/// Le réseau de chaque équipement, et son ensemble de haute disponibilité.
fn ties(document: &Document) -> (Vec<Option<usize>>, Vec<usize>) {
    let devices = document.devices();
    let outside: HashSet<usize> = (0..devices.len())
        .filter(|rank| is_outside(&devices[*rank]))
        .collect();
    let (mut networks, mut pairs) = (Groups::new(devices.len()), Groups::new(devices.len()));
    let mut is_cabled = vec![false; devices.len()];
    for link in document.links() {
        let ends = document.rank(&link.a.device).zip(document.rank(&link.b.device));
        let Some((a, b)) = ends else { continue };
        is_cabled[a] = true;
        is_cabled[b] = true;
        if !outside.contains(&a) && !outside.contains(&b) {
            networks.join(a, b);
        }
        if is_pairing(document, link) {
            pairs.join(a, b);
        }
    }
    pair_apart(devices, &mut pairs);
    let network = |(rank, is_cabled): (usize, bool)| is_cabled.then(|| networks.top(rank));
    let networks = is_cabled.into_iter().enumerate().map(network).collect();
    (networks, (0..devices.len()).map(|rank| pairs.top(rank)).collect())
}

/// Unit ceux du même type qui ont un port de haute disponibilité, sans qu'aucun câble ne dise qui est leur double.
fn pair_apart(devices: &[Device], pairs: &mut Groups) {
    let mut doubles: HashMap<(usize, &str), usize> = HashMap::new();
    let mut kinds: HashMap<&str, usize> = HashMap::new();
    for (rank, device) in devices.iter().enumerate() {
        *doubles.entry((pairs.top(rank), &*device.kind)).or_default() += 1;
        *kinds.entry(&*device.kind).or_default() += 1;
    }
    let is_ready = |port: &Interface| !port.disabled && says(&port.name, &PAIRING);
    let alone = (0..devices.len()).filter(|rank| {
        let device = &devices[*rank];
        kinds[&*device.kind] > 1
            && doubles[&(pairs.top(*rank), &*device.kind)] == 1
            && device.interfaces.iter().any(is_ready)
    });
    let alone: Vec<usize> = alone.collect();
    let mut first: HashMap<&str, usize> = HashMap::new();
    for rank in alone {
        pairs.join(*first.entry(&*devices[rank].kind).or_insert(rank), rank);
    }
}

/// Des équipements réunis de proche en proche. Le plus petit rang mène chaque groupe.
struct Groups(Vec<usize>);

impl Groups {
    fn new(count: usize) -> Self {
        Self((0..count).collect())
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.top(a), self.top(b));
        self.0[a.max(b)] = a.min(b);
    }

    fn top(&mut self, mut rank: usize) -> usize {
        while self.0[rank] != rank {
            // Raccourcit le chemin pour la fois d'après.
            self.0[rank] = self.0[self.0[rank]];
            rank = self.0[rank];
        }
        rank
    }
}

#[cfg(test)]
mod tests;
