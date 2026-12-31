//! Masquer des valeurs avant d'exporter : elles sont remplacées dans tous les textes du schéma, et ce qui écrit le fichier ne voit jamais
//! l'original.
//!
//! La même valeur a toujours le même remplaçant : le plan reste lisible. Un nom se reconnaît entier, entre deux limites de mot, sans tenir
//! compte des majuscules, des accents ni de ce qui sépare ses mots. Une adresse se reconnaît dans toutes ses écritures : voir [`written`].
//!
//! Ce qui n'est pas remplacé mais ressemble encore à une valeur masquée est relevé dans [`Mask::left`], et la fenêtre le dit. Un avis de
//! trop vaut mieux qu'un silence.

use kyf_model::{
    Aggregate, Device, Document, End, Link, MAX_KIND, MAX_NAME, MAX_SHORT_TEXT, MAX_TITLE, ModelError,
    ObjectId, Vlan, one_line, shorten,
};
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::IpAddr;
use std::ops::Range;
use written::{address_at, folded, like_addresses};

mod written;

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

/// Des mots qui disent où est un équipement plutôt que lequel : seuls, ils ne le trahissent pas.
const DULL: [&str; 16] = [
    "accueil",
    "baie",
    "batiment",
    "bureau",
    "coeur",
    "core",
    "distribution",
    "est",
    "etage",
    "nord",
    "ouest",
    "principal",
    "salle",
    "secours",
    "site",
    "sud",
];
/// Combien de morceaux d'un nom se cherchent ensemble, au plus.
const PIECES: usize = 6;
/// Combien de signes peuvent séparer deux morceaux d'un nom.
const GAP: usize = 3;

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

/// Ce qui ressemble encore à une valeur masquée : un nom trop court ou trop courant pour être remplacé dans un autre texte, un nom pris dans
/// un mot plus long, une partie de nom, un bout d'adresse. `Debug` ne le montre pas : il n'est que pour l'écran.
#[derive(Clone, PartialEq, Eq)]
pub struct Left {
    /// Ce qui se lit.
    pub text: String,
    /// Vrai si c'est une adresse, faux si c'est un nom.
    pub is_address: bool,
    /// Dans combien de textes.
    pub count: usize,
    /// L'un d'eux, tel qu'il sera dans le fichier.
    pub example: String,
}

impl std::fmt::Debug for Left {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Left")
            .field("is_address", &self.is_address)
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

/// Des mots rangés, pour trouver le plus long qui commence à une place d'un texte.
struct Words<T> {
    all: Vec<(Vec<char>, T)>,
}

impl<T: Copy> Words<T> {
    /// De deux mots pareils, le premier reste.
    fn new(mut all: Vec<(Vec<char>, T)>) -> Self {
        all.retain(|(word, _)| !word.is_empty());
        all.sort_by(|one, other| one.0.cmp(&other.0));
        all.dedup_by(|next, kept| next.0 == kept.0);
        Self { all }
    }

    /// Le plus long de ces mots par lequel commencent ces signes. Chacun vient avec la place qui le suit ; `ends` dit si un mot peut y
    /// finir.
    fn longest(
        &self,
        signs: impl Iterator<Item = (char, usize)>,
        ends: impl Fn(usize) -> bool,
    ) -> Option<(T, usize)> {
        let (mut from, mut to) = (0, self.all.len());
        let mut found = None;
        for (depth, (sign, end)) in signs.enumerate() {
            let own = &self.all[from..to];
            let first = own.partition_point(|(word, _)| word.get(depth) < Some(&sign));
            let last = own.partition_point(|(word, _)| word.get(depth) <= Some(&sign));
            (from, to) = (from + first, from + last);
            if from == to {
                break;
            }
            // Rangés, le mot qui finit ici vient en premier.
            let (word, own) = &self.all[from];
            if word.len() == depth + 1 && ends(end) {
                found = Some((*own, end));
            }
        }
        found
    }
}

/// De quoi remplacer.
pub struct Mask {
    hidden: Hidden,
    /// Le rang de chaque nom, tel qu'il se compare.
    names: HashMap<String, usize>,
    /// Ce qui se remplace dans un autre texte, écrit ainsi.
    exact: Words<Stand>,
    /// La même chose sans ce qui sépare les mots : « swcore01 ».
    loose: Words<Stand>,
    /// Ce qui se dit s'il reste : les noms qui ne se remplacent pas ailleurs, écrits ainsi.
    vague: Words<()>,
    /// Ceux d'entre eux qui se lisent aussi collés à un mot ou à un nombre : « B2bis ».
    glued: Words<()>,
    /// Des parties de nom, sans séparateur.
    pieces: Words<()>,
    addresses: HashMap<IpAddr, usize>,
    /// Le début des adresses du schéma.
    starts: HashSet<[u8; 3]>,
    /// Les champs d'adresse, tels qu'ils se comparent.
    fields: HashMap<String, usize>,
    /// Combien d'adresses ont leur remplaçant.
    ranks: usize,
    /// Ce qui se lit encore, tel qu'il se compare.
    left: BTreeMap<(bool, String), Left>,
}

impl Mask {
    /// Relève les valeurs à masquer.
    pub fn new(document: &Document, hidden: Hidden) -> Self {
        let mut this = Self {
            hidden,
            names: HashMap::new(),
            exact: Words::new(Vec::new()),
            loose: Words::new(Vec::new()),
            vague: Words::new(Vec::new()),
            glued: Words::new(Vec::new()),
            pieces: Words::new(Vec::new()),
            addresses: HashMap::new(),
            starts: HashSet::new(),
            fields: HashMap::new(),
            ranks: 0,
            left: BTreeMap::new(),
        };
        if !hidden.any() {
            return this;
        }
        let common = common();
        let (mut exact, mut loose) = (Vec::new(), Vec::new());
        let mut hide = |text: &str, stand: Stand| {
            let key = joined(text);
            if is_telling(&key, &common) {
                loose.push((key.chars().collect(), stand));
            }
            let is_sure = is_telling(text, &common);
            if is_sure {
                exact.push((text.chars().collect(), stand));
            }
            is_sure
        };
        if hidden.names {
            let (mut vague, mut glued) = (Vec::new(), Vec::new());
            let mut parts: HashSet<Vec<char>> = HashSet::new();
            for device in document.devices() {
                let name = plain(&device.name);
                if name.is_empty() || this.names.contains_key(&name) {
                    continue;
                }
                let rank = this.names.len() + 1;
                if !hide(&name, Stand::Device(rank)) {
                    let signs: Vec<char> = name.chars().collect();
                    if signs.len() > 1 && signs.iter().any(|sign| sign.is_alphabetic()) {
                        glued.push((signs.clone(), ()));
                    }
                    vague.push((signs, ()));
                }
                pieces_of(&name, &common, &mut parts);
                this.names.insert(name, rank);
            }
            // « srv-paie » dit « srv-paie.banque.lan ». Un équipement qui porte ce nom court garde le sien.
            let mut names: Vec<_> = this.names.iter().collect();
            names.sort_by_key(|(_, rank)| **rank);
            for (name, rank) in names {
                if let Some((host, _)) = name.split_once('.')
                    && !name.contains(' ')
                    && !this.names.contains_key(host)
                    && !host.chars().all(|sign| sign.is_ascii_digit())
                {
                    hide(host, Stand::Device(*rank));
                }
            }
            this.vague = Words::new(vague);
            this.glued = Words::new(glued);
            this.pieces = Words::new(parts.into_iter().map(|part| (part, ())).collect());
        }
        if hidden.addresses {
            for device in document.devices() {
                let ports = device.interfaces.iter().map(|port| &port.address);
                for address in [&device.address].into_iter().chain(ports).flatten() {
                    let rank = this.address(address);
                    let whole = plain(address);
                    // Un champ qui n'est qu'une adresse se reconnaît mieux comme telle.
                    let signs: Vec<char> = whole.chars().collect();
                    if (0..signs.len()).all(|at| address_at(&signs, at).is_none()) {
                        hide(&whole, Stand::Address(rank));
                    }
                }
            }
            for (address, rank) in &this.addresses {
                match address {
                    IpAddr::V4(address) => {
                        let [a, b, c, _] = address.octets();
                        this.starts.insert([a, b, c]);
                    }
                    IpAddr::V6(address) => {
                        let word = address.to_string().replace(':', "-");
                        exact.push((word.chars().collect(), Stand::Address(*rank)));
                    }
                }
            }
        }
        (this.exact, this.loose) = (Words::new(exact), Words::new(loose));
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
            match address_at(&folded, at).filter(|found| found.is_sure) {
                Some(own) => {
                    found.push(own.address);
                    at = own.end;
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
            }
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
        // Le début de ce qui se garde, et les bouts gardés, pour y chercher ce qui reste. Vrai si un nom vient d'y être remplacé.
        let (mut from, mut at, mut is_after_name) = (0, 0, false);
        let mut kept: Vec<(Range<usize>, bool)> = Vec::new();
        while at < folded.len() {
            let Some((stand, end)) = self.found_at(&folded, at) else {
                at += 1;
                continue;
            };
            out.push_str(&line[places[from]..places[at]]);
            out.push_str(&stand.text());
            kept.push((from..at, is_after_name));
            is_after_name = matches!(stand, Stand::Device(_));
            (from, at) = (end, end);
        }
        out.push_str(&line[places[from]..]);
        kept.push((from..folded.len(), is_after_name));
        let mut seen: HashMap<(bool, String), Range<usize>> = HashMap::new();
        for (range, is_after_name) in &kept {
            for (is_address, own) in self.rests(&folded, range, *is_after_name) {
                let word: String = folded[own.clone()].iter().collect();
                seen.entry((is_address, word)).or_insert(own);
            }
        }
        for (key, own) in seen {
            let is_address = key.0;
            let left = self.left.entry(key).or_insert_with(|| Left {
                text: line[places[own.start]..places[own.end]].to_owned(),
                is_address,
                count: 0,
                example: out.clone(),
            });
            left.count += 1;
        }
        // Rien n'a été remplacé : le texte ne change pas, espaces compris.
        if kept.len() == 1 { text.to_owned() } else { out }
    }

    /// La valeur masquée qui commence à ce signe, et où elle finit.
    fn found_at(&mut self, text: &[char], at: usize) -> Option<(Stand, usize)> {
        let word = is_limit(text, at).then(|| self.word_at(text, at)).flatten();
        if self.hidden.addresses
            && let Some(found) = address_at(text, at)
            && (found.is_sure || self.addresses.contains_key(&found.address))
            && word.is_none_or(|(_, last)| last <= found.end)
        {
            let known = self.addresses.get(&found.address).copied();
            let rank = known.unwrap_or_else(|| self.next_address());
            self.addresses.insert(found.address, rank);
            return Some((Stand::Address(rank), found.end));
        }
        word
    }

    /// Le plus long mot masqué qui commence là, entier. Écrit comme dans le schéma, il passe devant.
    fn word_at(&self, text: &[char], at: usize) -> Option<(Stand, usize)> {
        let ends = |end: usize| is_limit(text, end);
        let exact = self.exact.longest(signs(text, at), ends);
        let loose = self.loose.longest(joined_signs(text, at), ends);
        match (exact, loose) {
            (Some(exact), Some(loose)) if loose.1 > exact.1 => Some(loose),
            (exact, loose) => exact.or(loose),
        }
    }

    /// Ce qui ressemble encore à une valeur masquée dans cette partie gardée d'un texte, et si c'est une adresse.
    fn rests(&self, text: &[char], range: &Range<usize>, is_after_name: bool) -> Vec<(bool, Range<usize>)> {
        let mut all = Vec::new();
        if self.hidden.addresses {
            let own = like_addresses(&text[range.clone()], |start| self.starts.contains(&start));
            all.extend(
                own.into_iter()
                    .map(|own| (true, own.start + range.start..own.end + range.start)),
            );
        }
        if !self.hidden.names {
            return all;
        }
        // Le reste d'un nom de réseau : « .agence.lan » après « Équipement 1 ».
        let mut at = range.start;
        if is_after_name && let Some(end) = domain_end(&text[..range.end], at) {
            all.push((false, at..end));
            at = end;
        }
        let text = &text[..range.end];
        while at < range.end {
            let limit = |end: usize| is_limit(text, end);
            let seam = |end: usize| is_seam(text, end);
            // Un nom entier pris dans un mot plus long : « SW-Core2 ».
            let mut found = self
                .loose
                .longest(joined_signs(text, at), |_| true)
                .map(|(_, end)| end);
            if seam(at) {
                found = found.max(
                    self.pieces
                        .longest(joined_signs(text, at), seam)
                        .map(|(_, end)| end),
                );
                found = found.max(self.glued.longest(signs(text, at), seam).map(|(_, end)| end));
            }
            if limit(at) {
                found = found.max(self.vague.longest(signs(text, at), limit).map(|(_, end)| end));
            }
            match found {
                Some(end) => {
                    all.push((false, at..end));
                    at = end;
                }
                None => at += 1,
            }
        }
        all
    }

    /// Vrai si ce texte contient une adresse, ou quelque chose qui y ressemble.
    pub fn has_address(&mut self, text: &str) -> bool {
        let before = std::mem::take(&mut self.left);
        let is_changed = self.text(text) != text;
        let left = std::mem::replace(&mut self.left, before);
        is_changed || left.keys().any(|(is_address, _)| *is_address)
    }

    /// Oublie ce qui a été relevé : à appeler avant de relire les seuls textes qui s'écrivent.
    pub fn forget(&mut self) {
        self.left.clear();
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
            Some(rank) => Stand::Device(*rank).text(),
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

    /// Ce qui ressemble encore à une valeur masquée dans les textes déjà vus : les noms, puis les adresses.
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

/// Tous les textes libres d'un schéma, sauf les champs d'adresse : un fichier de kyfTopo les porte tous.
pub fn free_texts(document: &Document) -> impl Iterator<Item = &str> {
    let devices = document.devices().iter().flat_map(|device| {
        let ports = device.interfaces.iter().map(|port| &*port.name);
        let kind = kyf_catalog::find(&device.kind).is_none().then_some(&*device.kind);
        [&*device.name].into_iter().chain(kind).chain(ports)
    });
    let groups = document.aggregates().iter().map(|group| &*group.name);
    let vlans = document.vlans().iter().map(|vlan| &*vlan.name);
    [document.title()]
        .into_iter()
        .chain(devices)
        .chain(groups)
        .chain(vlans)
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

/// Les signes à partir de cette place, chacun avec celle qui le suit.
fn signs(text: &[char], at: usize) -> impl Iterator<Item = (char, usize)> {
    let own = text.get(at..).unwrap_or_default().iter().copied();
    own.zip(at + 1..)
}

/// Les mêmes, sans ce qui sépare les mots d'un nom : « SW Core_01 » se lit « swcore01 ».
fn joined_signs(text: &[char], start: usize) -> impl Iterator<Item = (char, usize)> {
    let mut at = start;
    std::iter::from_fn(move || {
        let from = at;
        while let Some(sign) = text.get(at).filter(|sign| !sign.is_alphanumeric()) {
            if from == start
                || at - from >= GAP
                || !matches!(sign, ' ' | '-' | '_' | '.' | '/' | '\\' | ':' | '+' | '~')
            {
                return None;
            }
            at += 1;
        }
        let sign = *text.get(at)?;
        // « SW-1 0/1 » n'est pas « SW-10/1 ».
        let is_digit = |at: Option<usize>| at.and_then(|at| text.get(at)).is_some_and(char::is_ascii_digit);
        let is_apart = text[from..at].iter().any(|sign| matches!(sign, ' ' | '/' | ':'));
        if is_apart && is_digit(from.checked_sub(1)) && is_digit(Some(at)) {
            return None;
        }
        at += 1;
        Some((sign, at))
    })
}

/// Un nom sans ce qui sépare ses mots.
fn joined(text: &str) -> String {
    text.chars().filter(|sign| sign.is_alphanumeric()).collect()
}

/// Les parties d'un nom qui le trahissent : « swcore », « core01 » et « paie », mais pas « core ».
fn pieces_of(name: &str, common: &HashSet<String>, all: &mut HashSet<Vec<char>>) {
    let text: Vec<char> = name.chars().collect();
    let mut tokens: Vec<String> = Vec::new();
    for (at, sign) in text.iter().enumerate().filter(|(_, sign)| sign.is_alphanumeric()) {
        match tokens.last_mut() {
            Some(last) if !is_seam(&text, at) => last.push(*sign),
            _ => tokens.push(sign.to_string()),
        }
    }
    let count = tokens.len();
    for from in 0..count {
        for to in from + 1..=count.min(from + PIECES) {
            if to - from == count {
                continue;
            }
            let piece = tokens[from..to].concat();
            let is_dull = to - from == 1 && DULL.contains(&&*piece);
            let one = piece.strip_suffix('s').unwrap_or(&piece);
            if is_telling(&piece, common) && !common.contains(one) && !is_dull {
                all.insert(piece.chars().collect());
            }
        }
    }
}

/// La fin d'un nom de réseau, « .agence.lan », s'il commence là.
fn domain_end(text: &[char], at: usize) -> Option<usize> {
    let run = text.get(at..)?.iter();
    let size = run
        .take_while(|sign| sign.is_alphanumeric() || matches!(sign, '.' | '-'))
        .count();
    let own: String = text[at..at + size].iter().collect();
    let own = own.trim_end_matches(['.', '-']);
    let last = own.strip_prefix('.')?.rsplit('.').next()?;
    let is_name = last.chars().nth(1).is_some() && last.chars().all(char::is_alphabetic);
    is_name.then(|| at + own.chars().count())
}

/// Vrai si un mot peut commencer ou finir à cette place.
fn is_limit(text: &[char], at: usize) -> bool {
    let is_part = |at: Option<usize>| {
        at.and_then(|at| text.get(at))
            .is_some_and(|sign| sign.is_alphanumeric())
    };
    !(is_part(at.checked_sub(1)) && is_part(Some(at)))
}

/// Vrai si un mot peut finir là, ou un nombre collé à un mot : « B2bis » a une couture après « 2 ».
fn is_seam(text: &[char], at: usize) -> bool {
    let is_digit = |at: Option<usize>| {
        at.and_then(|at| text.get(at))
            .is_some_and(|sign| sign.is_numeric())
    };
    is_limit(text, at) || is_digit(at.checked_sub(1)) != is_digit(Some(at))
}

#[cfg(test)]
mod tests;
