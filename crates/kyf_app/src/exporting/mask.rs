//! Masquer des valeurs avant d'exporter : elles sont remplacées dans tous les textes du schéma, et ce qui écrit le fichier ne voit jamais
//! l'original.
//!
//! La même valeur a toujours le même remplaçant : le plan reste lisible. Une valeur se reconnaît entière, entre deux limites de mot, sans
//! tenir compte des majuscules ni des accents.

use kyf_model::{
    Aggregate, Device, Document, End, Link, MAX_KIND, MAX_NAME, MAX_SHORT_TEXT, MAX_TITLE, ModelError,
    ObjectId, Vlan, fold, one_line, shorten,
};
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::ops::Range;

/// Un nom plus court se trouve dans trop de textes pour y être remplacé.
const SHORT: usize = 3;
/// Des mots de tous les réseaux : un équipement qui n'a que ce nom-là n'en est pas reconnaissable, et les remplacer partout rendrait les
/// textes illisibles. Les noms des types d'équipement s'y ajoutent.
const COMMON: [&str; 34] = [
    "acces",
    "adresse",
    "agregat",
    "backup",
    "bond",
    "cable",
    "cloud",
    "data",
    "debit",
    "dhcp",
    "dns",
    "donnees",
    "equipement",
    "eth",
    "ethernet",
    "fibre",
    "gestion",
    "hybride",
    "lacp",
    "lag",
    "lan",
    "lien",
    "management",
    "port",
    "reseau",
    "statique",
    "trunk",
    "uplink",
    "vlan",
    "voip",
    "voix",
    "vpn",
    "wan",
    "wlan",
];

/// Ce que l'on masque.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hidden {
    /// Les noms des équipements.
    pub names: bool,
    /// Les adresses, celles des équipements et toutes celles qui se lisent dans un autre texte.
    pub addresses: bool,
}

impl Hidden {
    /// Vrai si l'on masque quelque chose.
    pub fn any(self) -> bool {
        self.names || self.addresses
    }
}

/// Un nom masqué qui se lit encore ailleurs : trop court ou trop courant pour y être remplacé, ou au milieu d'un mot plus long. `Debug` ne le
/// montre pas : il n'est que pour l'écran.
#[derive(Clone, PartialEq, Eq)]
pub struct Left {
    /// Le nom.
    pub name: String,
    /// Dans combien de textes.
    pub count: usize,
    /// L'un d'eux, tel qu'il sera dans le fichier.
    pub example: String,
}

impl std::fmt::Debug for Left {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Left")
            .field("count", &self.count)
            .finish_non_exhaustive()
    }
}

/// Par quoi une valeur est remplacée.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stand {
    Device(usize),
    Address(usize),
}

impl Stand {
    fn text(self) -> String {
        match self {
            Self::Device(rank) => format!("Équipement {rank}"),
            Self::Address(rank) => format!("Adresse {rank}"),
        }
    }
}

/// De quoi remplacer.
pub struct Mask {
    hidden: Hidden,
    /// Les mots qui ne disent rien.
    common: HashSet<String>,
    /// Chaque nom, tel qu'il se compare. Vrai s'il peut se remplacer dans un autre texte.
    names: HashMap<String, (usize, bool)>,
    /// Les autres mots à remplacer : une adresse écrite avec des tirets, ou qui n'en est pas une.
    words: HashMap<String, usize>,
    addresses: HashMap<IpAddr, usize>,
    /// Les champs d'adresse, tels qu'ils se comparent.
    fields: HashMap<String, usize>,
    /// Combien d'adresses ont leur remplaçant.
    ranks: usize,
    /// Le plus long de ces textes, en signes.
    longest: usize,
    /// Les noms qui se lisent encore, tels qu'ils se comparent.
    left: BTreeMap<String, Left>,
    /// Tous les noms, tels qu'écrits, pour dire lesquels se lisent encore.
    written: HashMap<String, String>,
    /// Rangés, sans ceux qui se cherchent comme mots entiers.
    parts: Vec<String>,
}

impl Mask {
    /// Relève les valeurs à masquer.
    pub fn new(document: &Document, hidden: Hidden) -> Self {
        let mut this = Self {
            hidden,
            common: if hidden.any() { common() } else { HashSet::new() },
            names: HashMap::new(),
            words: HashMap::new(),
            addresses: HashMap::new(),
            fields: HashMap::new(),
            ranks: 0,
            longest: 0,
            left: BTreeMap::new(),
            written: HashMap::new(),
            parts: Vec::new(),
        };
        if hidden.names {
            for device in document.devices() {
                let name = plain(&device.name);
                if name.is_empty() {
                    continue;
                }
                let next = this.names.len() + 1;
                let is_sure = is_telling(&name, &this.common);
                this.written
                    .entry(name.clone())
                    .or_insert_with(|| one_line(&device.name));
                this.names.entry(name).or_insert((next, is_sure));
            }
            let is_part = |(name, (_, is_sure)): (&String, &(usize, bool))| is_sure.then(|| name.clone());
            this.parts = this.names.iter().filter_map(is_part).collect();
            this.parts.sort_unstable();
        }
        if hidden.addresses {
            for device in document.devices() {
                let ports = device.interfaces.iter().map(|port| &port.address);
                for address in [&device.address].into_iter().chain(ports).flatten() {
                    this.address(address);
                }
            }
        }
        let texts = this.names.keys().chain(this.words.keys());
        this.longest = texts.map(|text| text.chars().count()).max().unwrap_or(0);
        this
    }

    /// Une adresse du schéma. Son champ est libre : il peut contenir un nom, ou plusieurs adresses.
    fn address(&mut self, text: &str) -> usize {
        let whole = plain(text);
        if let Some(rank) = self.fields.get(&whole) {
            return *rank;
        }
        let folded: Vec<char> = whole.chars().collect();
        let mut found = Vec::new();
        let mut at = 0;
        while at < folded.len() {
            match address_at(&folded, at) {
                Some((address, end)) => {
                    found.push(address);
                    at = end;
                }
                None => at += 1,
            }
        }
        let known = found
            .iter()
            .find_map(|address| self.addresses.get(address).copied());
        let rank = known.unwrap_or_else(|| self.next_address());
        for address in found {
            if let Entry::Vacant(place) = self.addresses.entry(address) {
                place.insert(rank);
                if let IpAddr::V4(address) = address {
                    // Des noms d'hôte s'écrivent ainsi : « ip-10-0-0-1 ».
                    for sign in ["-", "_"] {
                        let word = address.to_string().replace('.', sign);
                        self.words.entry(word).or_insert(rank);
                    }
                }
            }
        }
        if is_telling(&whole, &self.common) {
            self.words.entry(whole.clone()).or_insert(rank);
        }
        self.fields.insert(whole, rank);
        rank
    }

    fn next_address(&mut self) -> usize {
        self.ranks += 1;
        self.ranks
    }

    /// Ce texte, sans ce qui est masqué.
    pub fn text(&mut self, text: &str) -> String {
        if !self.hidden.any() {
            return text.to_owned();
        }
        let line = one_line(text);
        let (folded, places) = folded(&line);
        let mut out = String::with_capacity(line.len());
        // Le début de ce qui se garde, et les bouts gardés, pour y chercher ce qui reste.
        let (mut from, mut at) = (0, 0);
        let mut kept: Vec<Range<usize>> = Vec::new();
        while at < folded.len() {
            let Some((stand, end)) = self.found_at(&folded, at) else {
                at += 1;
                continue;
            };
            out.push_str(&line[places[from]..places[at]]);
            out.push_str(&stand.text());
            kept.push(from..at);
            (from, at) = (end, end);
        }
        out.push_str(&line[places[from]..]);
        kept.push(from..folded.len());
        if self.hidden.names {
            self.note(&folded, &kept, &out);
        }
        // Rien n'a été remplacé : le texte ne change pas, espaces compris.
        if kept.len() == 1 { text.to_owned() } else { out }
    }

    /// La valeur masquée qui commence à ce signe, et où elle finit.
    fn found_at(&mut self, text: &[char], at: usize) -> Option<(Stand, usize)> {
        let word = is_limit(text, at).then(|| self.word_at(text, at)).flatten();
        if self.hidden.addresses
            && let Some((address, end)) = address_at(text, at)
            && word.is_none_or(|(_, last)| last <= end)
        {
            let known = self.addresses.get(&address).copied();
            let rank = known.unwrap_or_else(|| self.next_address());
            self.addresses.insert(address, rank);
            return Some((Stand::Address(rank), end));
        }
        word
    }

    /// Le plus long mot masqué qui commence là, entier.
    fn word_at(&self, text: &[char], at: usize) -> Option<(Stand, usize)> {
        let last = text.len().min(at + self.longest);
        (at + 1..=last)
            .rev()
            .filter(|end| is_limit(text, *end))
            .find_map(|end| {
                let word: String = text[at..end].iter().collect();
                let name = self.names.get(&word).filter(|(_, is_sure)| *is_sure);
                let name = name.map(|(rank, _)| Stand::Device(*rank));
                let stand = name.or_else(|| self.words.get(&word).map(|rank| Stand::Address(*rank)));
                Some((stand?, end))
            })
    }

    /// Retient les noms masqués qui se lisent encore dans ce qui est gardé d'un texte.
    fn note(&mut self, text: &[char], kept: &[Range<usize>], out: &str) {
        let mut seen: HashSet<String> = HashSet::new();
        for range in kept {
            for at in range.clone() {
                let rest: String = text[at..range.end].iter().collect();
                // Au milieu d'un mot : « SW-Core » dans « SW-Core2 ». Tous ceux par lesquels ce reste commence.
                for (end, _) in rest.char_indices().skip(SHORT).chain([(rest.len(), ' ')]) {
                    let word = &rest[..end];
                    if self
                        .parts
                        .binary_search_by(|part| part.as_str().cmp(word))
                        .is_ok()
                    {
                        seen.insert(word.to_owned());
                    }
                    // Aucun nom ne commence ainsi : inutile d'aller plus loin.
                    let next = self.parts.partition_point(|part| part.as_str() < word);
                    if !self.parts.get(next).is_some_and(|part| part.starts_with(word)) {
                        break;
                    }
                }
                if !is_limit(text, at) {
                    continue;
                }
                let last = range.end.min(at + self.longest);
                for end in (at + 1..=last).filter(|end| is_limit(text, *end)) {
                    let word: String = text[at..end].iter().collect();
                    if self.names.contains_key(&word) {
                        seen.insert(word);
                    }
                }
            }
        }
        for word in seen {
            let name = self.written.get(&word).cloned().unwrap_or_default();
            let left = self.left.entry(word).or_insert_with(|| Left {
                name,
                count: 0,
                example: out.to_owned(),
            });
            left.count += 1;
        }
    }

    /// Le schéma, valeurs remplacées. Ses identifiants ne changent pas : voir [`Renamed`].
    ///
    /// # Errors
    /// Un schéma déjà presque trop gros, que les remplaçants font déborder.
    pub fn document(&mut self, document: &Document) -> Result<Document, ModelError> {
        if !self.hidden.any() {
            return Ok(document.clone());
        }
        let title = shorten(&self.text(document.title()), MAX_TITLE).0;
        let mut devices = document.devices().to_vec();
        for device in &mut devices {
            self.device(device);
        }
        let mut groups = document.aggregates().to_vec();
        for group in &mut groups {
            group.name = shorten(&self.text(&group.name), MAX_SHORT_TEXT).0;
        }
        let mut vlans = document.vlans().to_vec();
        for vlan in &mut vlans {
            vlan.name = shorten(&self.text(&vlan.name), MAX_SHORT_TEXT).0;
        }
        let links = document.links().to_vec();
        made(document, title, (devices, links), groups, vlans)
    }

    fn device(&mut self, device: &mut Device) {
        // Un type que nous ne connaissons pas est un texte libre, venu d'un fichier.
        if kyf_catalog::find(&device.kind).is_none() {
            device.kind = shorten(&self.text(&device.kind), MAX_KIND).0.into();
        }
        let name = plain(&device.name);
        device.name = match self.names.get(&name) {
            Some((rank, _)) => Stand::Device(*rank).text(),
            None => shorten(&self.text(&device.name), MAX_NAME).0,
        };
        let address = |mask: &mut Self, text: &mut Option<String>| {
            let Some(own) = text else { return };
            *own = if mask.hidden.addresses {
                Stand::Address(mask.address(own)).text()
            } else {
                shorten(&mask.text(own), MAX_SHORT_TEXT).0
            };
        };
        address(self, &mut device.address);
        for port in &mut device.interfaces {
            address(self, &mut port.address);
            port.name = shorten(&self.text(&port.name), MAX_SHORT_TEXT).0;
        }
    }

    /// Les noms masqués qui se lisent encore, dans l'ordre alphabétique.
    pub fn left(&self) -> Vec<Left> {
        self.left.values().cloned().collect()
    }
}

/// Un schéma aux identifiants neufs.
pub struct Renamed {
    /// Le schéma.
    pub document: Document,
    /// D'un câble d'avant à celui d'après.
    pub links: HashMap<ObjectId, ObjectId>,
}

impl Renamed {
    /// Le même schéma, avec des identifiants neufs : ils viennent parfois d'un nom, et un fichier de kyfTopo les écrit.
    ///
    /// # Errors
    /// Comme [`Mask::document`].
    pub fn new(document: &Document) -> Result<Self, ModelError> {
        let (mut devices, mut links) = (document.devices().to_vec(), document.links().to_vec());
        let (mut groups, mut vlans) = (document.aggregates().to_vec(), document.vlans().to_vec());
        rename_ids(&mut devices, &mut links, &mut groups, &mut vlans);
        let both = document.links().iter().zip(&links);
        let ids = both.map(|(old, new)| (old.id.clone(), new.id.clone())).collect();
        let title = document.title().to_owned();
        let document = made(document, title, (devices, links), groups, vlans)?;
        Ok(Self { document, links: ids })
    }
}

/// Le même schéma, avec ces objets.
fn made(
    document: &Document,
    title: String,
    (devices, links): (Vec<Device>, Vec<Link>),
    groups: Vec<Aggregate>,
    vlans: Vec<Vlan>,
) -> Result<Document, ModelError> {
    Ok(Document::new(title, devices, links)?
        .with_aggregates(groups)?
        .with_vlans(vlans)?
        .with_cabling(document.cabling())
        .with_labels(document.labels()))
}

/// Combien de textes, hors des champs d'adresse, contiennent une adresse.
/// `everywhere` : aussi ceux que le plan ne montre pas toujours, comme le nom d'un port.
pub fn loose_addresses(document: &Document, everywhere: bool) -> usize {
    let ports = document.devices().iter().flat_map(|device| &device.interfaces);
    let ports = ports.map(|port| &*port.name);
    let groups = document.aggregates().iter().map(|group| &*group.name);
    let vlans = document.vlans().iter().map(|vlan| &*vlan.name);
    let others = ports.chain(groups).chain(vlans).filter(|_| everywhere);
    [document.title()]
        .into_iter()
        .chain(document.devices().iter().map(|device| &*device.name))
        .chain(others)
        .filter(|text| {
            let signs: Vec<char> = plain(text).chars().collect();
            (0..signs.len()).any(|at| address_at(&signs, at).is_some())
        })
        .count()
}

/// Des identifiants neufs, qui ne disent rien.
fn rename_ids(devices: &mut [Device], links: &mut [Link], groups: &mut [Aggregate], vlans: &mut [Vlan]) {
    let mut names: HashMap<ObjectId, ObjectId> = HashMap::new();
    // Chaque équipement a ses propres ports : deux équipements peuvent employer le même identifiant.
    let mut ports: HashMap<(ObjectId, ObjectId), ObjectId> = HashMap::new();
    for (rank, device) in devices.iter_mut().enumerate() {
        let before = std::mem::replace(&mut device.id, ObjectId::new(format!("d{}", rank + 1)));
        for (rank, port) in device.interfaces.iter_mut().enumerate() {
            let own = std::mem::replace(&mut port.id, ObjectId::new(format!("p{}", rank + 1)));
            ports.insert((before.clone(), own), port.id.clone());
        }
        names.insert(before, device.id.clone());
    }
    // Un câble peut parler d'un port ou d'un équipement qui n'est plus là : l'identifiant mort ne doit pas partir non plus.
    let gone = |kind: &str, rank: usize| ObjectId::new(format!("{kind}x{}", rank + 1));
    for (rank, link) in links.iter_mut().enumerate() {
        link.id = ObjectId::new(format!("c{}", rank + 1));
        for End { device, interface } in [&mut link.a, &mut link.b] {
            if let Some(port) = interface {
                let own = ports.get(&(device.clone(), port.clone()));
                *port = own.cloned().unwrap_or_else(|| gone("p", rank));
            }
            *device = names.get(device).cloned().unwrap_or_else(|| gone("d", rank));
        }
    }
    for (rank, group) in groups.iter_mut().enumerate() {
        group.id = ObjectId::new(format!("a{}", rank + 1));
        for (place, member) in group.members.iter_mut().enumerate() {
            let own = ports.get(&(group.device.clone(), member.clone()));
            *member = own
                .cloned()
                .unwrap_or_else(|| ObjectId::new(format!("px{}-{}", rank + 1, place + 1)));
        }
        let own = names.get(&group.device).cloned();
        group.device = own.unwrap_or_else(|| gone("d", rank));
    }
    for (rank, vlan) in vlans.iter_mut().enumerate() {
        vlan.id = ObjectId::new(format!("v{}", rank + 1));
    }
}

/// Tel qu'il se compare : une ligne, sans majuscules ni accents.
fn plain(text: &str) -> String {
    folded(&one_line(text)).0.into_iter().collect()
}

/// Les mots de tous les réseaux, et les noms de nos types.
fn common() -> HashSet<String> {
    let kinds = kyf_catalog::all().iter().map(|kind| plain(kind.name));
    let mut all: HashSet<String> = COMMON.iter().map(|word| (*word).to_owned()).collect();
    for kind in kinds {
        let words = kind.split(|sign: char| !sign.is_alphanumeric());
        all.extend(words.map(str::to_owned));
        all.insert(kind);
    }
    all
}

/// Vrai si cette valeur se reconnaît dans un texte : assez longue, et pas un nombre ni un mot de tous les réseaux.
fn is_telling(word: &str, common: &HashSet<String>) -> bool {
    word.chars().nth(SHORT - 1).is_some()
        && !word.chars().all(|sign| sign.is_ascii_digit())
        && !common.contains(word)
}

/// Le texte tel qu'il se compare, et où commence chacun de ses signes dans l'original ; un de plus, pour la fin.
fn folded(line: &str) -> (Vec<char>, Vec<usize>) {
    let (mut signs, mut places) = (Vec::with_capacity(line.len()), Vec::with_capacity(line.len() + 1));
    let mut buffer = [0; 4];
    for (at, sign) in line.char_indices() {
        for one in fold(sign.encode_utf8(&mut buffer)).chars() {
            signs.push(one);
            places.push(at);
        }
    }
    places.push(line.len());
    (signs, places)
}

/// Vrai si un mot peut commencer ou finir à cette place.
fn is_limit(text: &[char], at: usize) -> bool {
    let is_part = |at: Option<usize>| {
        at.and_then(|at| text.get(at))
            .is_some_and(|sign| sign.is_alphanumeric())
    };
    !(is_part(at.checked_sub(1)) && is_part(Some(at)))
}

/// L'adresse écrite à partir de ce signe, dans n'importe quelle écriture, et où elle finit, préfixe compris.
fn address_at(text: &[char], at: usize) -> Option<(IpAddr, usize)> {
    let before = at.checked_sub(1).and_then(|at| text.get(at));
    let (address, end) = six_at(text, at, before).or_else(|| four_at(text, at, before))?;
    Some((address, prefix_end(text, end)))
}

/// La fin de « /24 », ou de « /255.255.255.0 », s'il y en a un.
fn prefix_end(text: &[char], end: usize) -> usize {
    if text.get(end) != Some(&'/') {
        return end;
    }
    if let Some((_, last)) = four_at(text, end + 1, None) {
        return last;
    }
    let digits = text[end + 1..]
        .iter()
        .take_while(|sign| sign.is_ascii_digit())
        .count();
    let last = end + 1 + digits;
    let is_whole = !text.get(last).is_some_and(|sign| sign.is_alphanumeric());
    if (1..=3).contains(&digits) && is_whole {
        last
    } else {
        end
    }
}

fn four_at(text: &[char], start: usize, before: Option<&char>) -> Option<(IpAddr, usize)> {
    // Le milieu d'un nombre n'en est pas un.
    if before.is_some_and(char::is_ascii_digit) {
        return None;
    }
    let (mut parts, mut at) = ([0_u8; 4], start);
    for (rank, part) in parts.iter_mut().enumerate() {
        if rank > 0 {
            if text.get(at) != Some(&'.') {
                return None;
            }
            at += 1;
        }
        // « 10.0.0.x » dit presque tout.
        if rank == 3 && text.get(at).is_some_and(|sign| matches!(sign, 'x' | '*')) {
            at += 1;
            continue;
        }
        let digits = text.get(at..)?.iter().take_while(|sign| sign.is_ascii_digit());
        let digits: String = digits.collect();
        *part = digits.parse().ok()?;
        at += digits.len();
    }
    Some((IpAddr::V4(Ipv4Addr::from(parts)), at))
}

fn six_at(text: &[char], at: usize, before: Option<&char>) -> Option<(IpAddr, usize)> {
    let is_sign = |sign: &char| sign.is_ascii_hexdigit() || *sign == ':' || *sign == '.';
    if before.is_some_and(|sign| sign.is_ascii_hexdigit() || *sign == ':') {
        return None;
    }
    let mut run: String = text.get(at..)?.iter().take_while(|sign| is_sign(sign)).collect();
    if run.bytes().filter(|sign| *sign == b':').count() < 2 {
        return None;
    }
    // Une ponctuation peut suivre : « vers fe80::1. »
    for _ in 0..3 {
        if run.len() > 2
            && let Ok(address) = run.parse::<Ipv6Addr>()
        {
            return Some((address.to_canonical(), at + run.len()));
        }
        if !run.ends_with(['.', ':']) {
            return None;
        }
        run.pop();
    }
    None
}

#[cfg(test)]
mod tests;
