//! Masquer des valeurs avant d'exporter : elles sont remplacées dans tous les textes du schéma, et ce qui écrit le fichier ne voit jamais
//! l'original.
//!
//! La même valeur a toujours le même remplaçant : le plan reste lisible. Un nom se reconnaît entier, entre deux limites de mot, sans tenir
//! compte des majuscules, des accents ni de ce qui sépare ses mots. Une adresse se reconnaît dans toutes ses écritures : voir `written`, et
//! `cards` pour les adresses matérielles.
//!
//! Ce qui n'est pas remplacé mais ressemble encore à une valeur masquée est relevé dans [`Mask::left`], et la fenêtre le dit. Un avis de
//! trop vaut mieux qu'un silence ; mais un avis qui revient à chaque export ne se lit plus : un mot du catalogue ne s'annonce pas. Un nom
//! collé se lit dans les deux sens : voir `inside`.

use super::{Unmade, going};
pub use details::{addresses, has_unseen_address};
use drawn::Drawn;
use hints::Hints;
use inside::Inside;
use kyf_exchange::to_drawio::Place;
use kyf_model::{
    Aggregate, Area, Device, Document, End, Ignored, Interface, Link, MAX_KIND, MAX_LONG_DETAIL, MAX_NAME,
    MAX_PAGE_NAME, MAX_SHORT_TEXT, MAX_TITLE, ModelError, Note, ObjectId, Page, PortVlans, Relation, Vlan,
    one_line, shorten,
};
use lists::{is_listed, lists};
use serials::Serials;
pub use serials::{Reading, numbers};
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::IpAddr;
use std::ops::Range;
pub(crate) use veil::without_addresses;
use written::{Plain, Starts, address_at, humps, is_private, like_addresses};
// L'adressage lit les mêmes écritures, mais à sa façon : voir `addressing::spans`.
pub(crate) use written::{after_dot, byte_at, folded, four_at, joined_at, six_at};

mod broken;
mod cards;
mod details;
mod drawn;
mod hints;
mod inside;
mod lists;
mod serials;
mod veil;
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
/// Combien de signes peuvent séparer deux morceaux d'un nom, ou deux nombres d'une adresse.
const GAP: usize = 3;
/// Un mot de cette longueur, pris dans un nom, se reconnaît même au milieu d'un autre : « SwitchLyrane ».
const LONG: usize = 5;
/// Un nombre de cette longueur, pris dans un nom, dit de qui l'on parle : « Client 88412 ».
const CODE: usize = 4;

/// Ce que l'on masque.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hidden {
    /// Les noms des équipements.
    pub names: bool,
    /// Les adresses IP et MAC, celles des équipements et toutes celles qui se lisent dans un autre texte.
    pub addresses: bool,
}

impl Hidden {
    /// Vrai si l'on masque quelque chose.
    pub fn any(self) -> bool {
        self.names || self.addresses
    }
}

/// De quelle sorte est une valeur.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Sort {
    /// Le nom d'un équipement.
    Name,
    /// Une adresse.
    Address,
    /// Un numéro de série ou d'inventaire.
    Number,
}

/// Ce qui ressemble encore à une valeur masquée : un nom trop court ou trop courant pour être remplacé dans un autre texte, un nom pris dans
/// un mot plus long, une partie de nom, un bout d'adresse. `Debug` ne le montre pas : il n'est que pour l'écran.
#[derive(Clone, PartialEq, Eq)]
pub struct Left {
    /// Ce qui se lit.
    pub text: String,
    /// Sa sorte.
    pub sort: Sort,
    /// Dans combien de textes.
    pub count: usize,
    /// L'un d'eux, tel qu'il sera dans le fichier.
    pub example: String,
}

impl std::fmt::Debug for Left {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Left")
            .field("sort", &self.sort)
            .field("count", &self.count)
            .finish_non_exhaustive()
    }
}

/// Par quoi une valeur est remplacée.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stand {
    Device(usize),
    Address(usize),
    Number(usize),
}

impl Stand {
    fn text(self) -> String {
        match self {
            Self::Device(rank) => format!("Équipement {rank}"),
            Self::Address(rank) => format!("Adresse {rank}"),
            Self::Number(rank) => format!("Numéro {rank}"),
        }
    }
}

/// Vrai si cette adresse ressemble à un numéro de version : « 7.2.4.1 ».
fn is_version(address: IpAddr) -> bool {
    matches!(address, IpAddr::V4(own) if own.octets()[0] < 20 && !is_private(own.octets()))
}

/// Une valeur à masquer.
enum Value {
    Known(Stand),
    Address(IpAddr),
}

/// Un texte prêt à lire.
struct Sight {
    /// Ses signes, retours à la ligne compris.
    signs: Vec<char>,
    /// Les mêmes, sur une seule ligne.
    flat: Vec<char>,
    /// Les mêmes, sans les retours à la ligne qui coupent une adresse IP, et la place de chacun dans `signs`.
    glued: Vec<char>,
    places: Vec<usize>,
    hints: Hints,
    /// Ses suites de nombres ordinaires.
    lists: Vec<Range<usize>>,
}

impl Sight {
    fn new(signs: Vec<char>) -> Self {
        let hints = Hints::read(&signs);
        let lists = lists(&signs, &hints);
        Self {
            hints,
            lists,
            ..Self::bare(signs)
        }
    }

    /// Celles qu'un retour à la ligne coupe sans que l'on en soit sûr : un numéro de version, ou un nombre en deux bouts.
    fn cut_doubts(&self) -> impl Iterator<Item = Range<usize>> {
        self.cut_versions().chain(self.cut_numbers())
    }

    /// « 192.168.1 », puis « 0.5 » : lu sans le retour, « 192.168.10.5 ». Une IPv6, de même.
    fn cut_numbers(&self) -> impl Iterator<Item = Range<usize>> {
        let breaks = (0..self.signs.len()).filter(|at| self.signs[*at] == '\n');
        breaks.filter_map(|cut| {
            let four = self.cut_at(cut, |sign| sign == '.' || sign.is_ascii_digit());
            let six = || self.cut_at(cut, |sign| sign == ':' || sign.is_ascii_hexdigit());
            four.or_else(six)
        })
    }

    /// L'adresse que ces signes-là écrivent des deux côtés de ce retour à la ligne, et rien d'autre.
    fn cut_at(&self, cut: usize, is_own: impl Fn(char) -> bool) -> Option<Range<usize>> {
        let (one, two) = (&self.signs[..cut], &self.signs[cut + 1..]);
        let before = one.iter().rev().take_while(|sign| is_own(**sign)).count();
        let after = two.iter().take_while(|sign| is_own(**sign)).count();
        let (start, end) = (cut - before, cut + 1 + after);
        let whole = self.signs[start..end].iter().filter(|sign| **sign != '\n');
        // Une phrase peut finir là.
        let whole: String = whole.collect::<String>().trim_end_matches('.').to_owned();
        (before > 0 && after > 0 && whole.parse::<IpAddr>().is_ok()).then_some(start..end)
    }

    /// Celles qu'un retour à la ligne coupe, et qui peuvent être un numéro de version.
    fn cut_versions(&self) -> impl Iterator<Item = Range<usize>> {
        let starts = (0..self.glued.len()).filter(|at| {
            let is_start = *at == 0 || !self.glued[at - 1].is_alphanumeric() && self.glued[at - 1] != '.';
            is_start && self.glued[*at].is_ascii_digit()
        });
        starts.filter_map(|start| {
            let (address, end) = four_at(&self.glued, start)?;
            let own = self.places[start]..self.places[end - 1] + 1;
            (is_version(address.into()) && self.signs[own.clone()].contains(&'\n')).then_some(own)
        })
    }

    /// Une valeur seule, que rien n'entoure.
    fn bare(signs: Vec<char>) -> Self {
        let flat = signs.iter().map(|sign| if *sign == '\n' { ' ' } else { *sign });
        let is_joint = |at: Option<usize>| {
            let sign = at.and_then(|at| signs.get(at));
            sign.is_some_and(|sign| matches!(sign, '.' | ':' | '/' | '-'))
        };
        let is_kept =
            |at: &usize| signs[*at] != '\n' || !is_joint(at.checked_sub(1)) && !is_joint(Some(at + 1));
        let places: Vec<usize> = (0..signs.len()).filter(is_kept).collect();
        Self {
            flat: flat.collect(),
            glued: places.iter().map(|at| signs[*at]).collect(),
            places,
            signs,
            hints: Hints::read(&[]),
            lists: Vec::new(),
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
    /// Vrai si une adresse s'efface au lieu de recevoir un numéro : voir `veil`.
    veils: bool,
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
    /// Les longs mots des noms, à chercher même au milieu d'un autre.
    long: Words<()>,
    /// Les noms faits de chiffres, sans ce qui les sépare : « 450122 ».
    numbers: Words<()>,
    /// Les longs nombres pris dans un nom, d'un seul tenant : « 88412 ».
    codes: Words<()>,
    /// Les noms entiers, où se cherche un long mot d'un texte : « Lyrane » est dans « srvlyrane ».
    inside: Inside,
    /// Les mots de tous les réseaux.
    common: HashSet<String>,
    addresses: HashMap<IpAddr, usize>,
    /// Les adresses matérielles, telles qu'elles se comparent : voir [`cards::key`].
    cards: HashMap<String, usize>,
    /// Le début des adresses du schéma.
    starts: Starts,
    /// Les champs d'adresse, tels qu'ils se comparent.
    fields: HashMap<String, usize>,
    /// Combien d'adresses ont leur remplaçant.
    ranks: usize,
    /// Ce qui se lit encore, tel qu'il se compare.
    left: BTreeMap<(Sort, String), Left>,
    /// Les numéros de série et d'inventaire, si on les masque aussi.
    serials: Option<Serials>,
}

impl Mask {
    /// Relève les valeurs à masquer.
    pub fn new(document: &Document, hidden: Hidden) -> Self {
        let mut this = Self {
            hidden,
            veils: false,
            names: HashMap::new(),
            exact: Words::new(Vec::new()),
            loose: Words::new(Vec::new()),
            vague: Words::new(Vec::new()),
            glued: Words::new(Vec::new()),
            pieces: Words::new(Vec::new()),
            long: Words::new(Vec::new()),
            numbers: Words::new(Vec::new()),
            codes: Words::new(Vec::new()),
            inside: Inside::default(),
            common: HashSet::new(),
            addresses: HashMap::new(),
            cards: HashMap::new(),
            starts: Starts::default(),
            fields: HashMap::new(),
            ranks: 0,
            left: BTreeMap::new(),
            serials: None,
        };
        if !hidden.any() {
            return this;
        }
        let mut relief = Relief::new();
        // Écrit deux fois avec d'autres majuscules, un nom peut se découper autrement.
        let mut seen: HashSet<&str> = HashSet::new();
        if hidden.names {
            for device in document.devices() {
                let own = Plain::new(&one_line(&device.name));
                if own.signs.is_empty() || !seen.insert(&device.name) {
                    continue;
                }
                let next = this.names.len() + 1;
                let rank = *this.names.entry(own.text()).or_insert(next);
                relief.name(&own, Stand::Device(rank));
            }
            this.aliases(document, &mut relief);
            // « srv-paie » dit « srv-paie.banque.lan ». Un équipement qui porte ce nom court garde le sien.
            let mut names: Vec<_> = this.names.iter().collect();
            names.sort_by_key(|(_, rank)| **rank);
            for (name, rank) in names {
                if let Some((host, _)) = name.split_once('.')
                    && !name.contains(' ')
                    && !this.names.contains_key(host)
                    && !host.chars().all(|sign| sign.is_ascii_digit())
                {
                    relief.hide(host, Stand::Device(*rank));
                }
            }
        }
        if hidden.addresses {
            seen.clear();
            for address in addresses(document) {
                let whole = Plain::new(&one_line(address));
                if whole.signs.is_empty() || !seen.insert(address) {
                    continue;
                }
                let rank = this.address(address);
                let (own, around) = read_field(&whole.signs);
                if own.is_empty() {
                    relief.field(&whole, Stand::Address(rank));
                }
                for range in around.into_iter().filter(|_| !own.is_empty()) {
                    relief.pieces(&whole, range, true);
                }
            }
            for (address, rank) in &this.addresses {
                this.starts.add(address);
                if let IpAddr::V6(address) = address {
                    let word = address.to_string().replace(':', "-");
                    relief.exact.push((word.chars().collect(), Stand::Address(*rank)));
                }
            }
        }
        let all = |words: HashSet<Vec<char>>| Words::new(words.into_iter().map(|word| (word, ())).collect());
        (this.exact, this.loose) = (Words::new(relief.exact), Words::new(relief.loose));
        (this.vague, this.glued) = (all(relief.vague), all(relief.glued));
        (this.pieces, this.long) = (all(relief.pieces), all(relief.long));
        (this.numbers, this.codes) = (all(relief.numbers), all(relief.codes));
        (this.inside, this.common) = (Inside::new(relief.wholes), relief.common);
        this
    }

    /// Une adresse du schéma. Son champ est libre : il peut contenir un nom, ou plusieurs adresses.
    fn address(&mut self, text: &str) -> usize {
        let whole = plain(text);
        if let Some(rank) = self.fields.get(&whole) {
            return *rank;
        }
        let signs: Vec<char> = whole.chars().collect();
        let (found, cards) = (read_field(&signs).0, cards::all(&signs));
        let known = found
            .iter()
            .find_map(|address| self.addresses.get(address).copied());
        let known = known.or_else(|| cards.iter().find_map(|card| self.cards.get(card).copied()));
        let rank = known.unwrap_or_else(|| self.next_address());
        for address in found {
            if let Entry::Vacant(place) = self.addresses.entry(address) {
                place.insert(rank);
            }
        }
        for card in cards {
            self.cards.entry(card).or_insert(rank);
        }
        self.fields.insert(whole, rank);
        rank
    }

    /// Vrai si l'on masque quelque chose.
    fn works(&self) -> bool {
        self.hidden.any() || self.serials.is_some()
    }

    fn next_address(&mut self) -> usize {
        self.ranks += 1;
        self.ranks
    }

    /// Ce texte, sans ce qui est masqué. Il garde ses lignes.
    pub fn text(&mut self, text: &str) -> String {
        if !self.works() {
            return text.to_owned();
        }
        let raw: Vec<&str> = text.split('\n').collect();
        let clean: Vec<String> = raw.iter().map(|line| one_line(line)).collect();
        let line = clean.join("\n");
        let (folded, places) = folded(&line);
        let sight = Sight::new(folded);
        // Ce qui se remplace, et les bouts gardés, pour y chercher ce qui reste. Vrai si un nom vient d'y être remplacé.
        let (mut from, mut at, mut is_after_name) = (0, 0, false);
        let mut kept: Vec<(Range<usize>, bool)> = Vec::new();
        let mut gone: Vec<(Range<usize>, String)> = Vec::new();
        while at < sight.signs.len() {
            let Some((stand, end, is_name)) = self.found_at(&sight, at) else {
                at += 1;
                continue;
            };
            gone.push((at..end, self.written(stand)));
            kept.push((from..at, is_after_name));
            is_after_name = is_name;
            (from, at) = (end, end);
        }
        kept.push((from..sight.signs.len(), is_after_name));
        let mut seen: HashMap<(Sort, String), Range<usize>> = HashMap::new();
        let humps = humps(&line, &places);
        // Un indice peut être dans une autre partie.
        let pieces = if self.hidden.addresses {
            let pieces = broken::pieces(&sight.signs, &sight.hints, &sight.lists);
            pieces.into_iter().chain(sight.cut_doubts()).collect()
        } else {
            Vec::new()
        };
        let mut veils: Vec<Range<usize>> = Vec::new();
        for (range, is_after_name) in &kept {
            let pieces = pieces
                .iter()
                .filter(|own| range.start <= own.start && own.end <= range.end);
            let pieces = pieces.map(|own| (Sort::Address, own.clone()));
            let numbers = self.serials.as_ref().map(|own| own.rests(&sight.flat, range));
            let rests = self.rests((&sight.flat, &humps), &sight.lists, range, *is_after_name);
            let rests = pieces.chain(rests).chain(numbers.into_iter().flatten());
            for (sort, own) in rests {
                if self.veils && sort == Sort::Address {
                    veils.push(own.clone());
                }
                let word: String = sight.flat[own.clone()].iter().collect();
                seen.entry((sort, word)).or_insert(own);
            }
        }
        // Deux morceaux qui se chevauchent n'en font qu'un.
        veils.sort_by_key(|own| own.start);
        for own in veils {
            match gone.last_mut() {
                Some((last, text))
                    if text == veil::VEIL && last.start <= own.start && own.start < last.end =>
                {
                    last.end = last.end.max(own.end);
                }
                _ => gone.push((own, veil::VEIL.to_owned())),
            }
        }
        gone.sort_by_key(|(own, _)| own.start);
        // À quelle ligne est chaque signe.
        let mut count = 0;
        let ranks = sight.signs.iter().map(|sign| {
            count += usize::from(*sign == '\n');
            count
        });
        let mut ranks: Vec<usize> = ranks.collect();
        ranks.push(count);
        let (mut out, mut from) = (String::with_capacity(line.len()), 0);
        let mut changed: HashSet<usize> = HashSet::new();
        for (own, text) in &gone {
            out.push_str(&line[places[from]..places[own.start]]);
            out.push_str(text);
            // Une valeur coupée laisse ses retours à la ligne.
            let (first, last) = (ranks[own.start], ranks[own.end - 1]);
            out.extend(std::iter::repeat_n('\n', last - first));
            changed.extend(first..=last);
            from = own.end;
        }
        out.push_str(&line[places[from]..]);
        // Une ligne où rien n'a été remplacé ne change pas, espaces compris.
        let lines = out.split('\n').zip(raw).enumerate();
        let lines = lines.map(|(rank, (own, raw))| if changed.contains(&rank) { own } else { raw });
        let lines: Vec<&str> = lines.collect();
        for (key, own) in seen {
            let sort = key.0;
            let left = self.left.entry(key).or_insert_with(|| Left {
                text: one_line(&line[places[own.start]..places[own.end]]),
                sort,
                count: 0,
                example: one_line(lines.get(ranks[own.start]).unwrap_or(&"")),
            });
            left.count += 1;
        }
        lines.join("\n")
    }

    /// La valeur masquée qui commence à ce signe, et où elle finit. Vrai si c'est un nom, même venu d'un champ d'adresse.
    fn found_at(&mut self, own: &Sight, at: usize) -> Option<(Stand, usize, bool)> {
        let found = self.value_at(own, at);
        // « 10-20-30-40-50-60 » contient de quoi lire une adresse IP : la plus longue passe, sans quoi la fin resterait.
        if let Some(end) = self.card_end(own, at)
            && found.as_ref().is_none_or(|(_, last, _)| *last < end)
        {
            return Some((self.card_stand(&own.signs[at..end]), end, false));
        }
        let (value, end, is_name) = found?;
        let stand = self.stand(value);
        // « SW-02-00-5e-10-00-01 » où « SW-02 » est un nom, « 10.0.0.1-02-00-5e-… » : ce qui suit ne serait plus une adresse entière.
        let is_next = |at: usize| self.card_end(own, at).is_some();
        let cut = (at + 1..end).find(|at| self.card_end(own, *at).is_some_and(|last| last > end));
        let cut = cut.filter(|_| !is_next(end) && !is_next(end + 1));
        let end = cut.map_or(end, |cut| {
            let gap = own.signs[at..cut].iter().rev();
            let gap = gap.take_while(|sign| !sign.is_alphanumeric());
            (cut - gap.count()).max(at + 1)
        });
        Some((stand, end, is_name))
    }

    /// Le remplaçant de cette valeur : une adresse que l'on n'a pas encore vue en reçoit un.
    fn stand(&mut self, value: Value) -> Stand {
        match value {
            Value::Known(stand) => stand,
            Value::Address(address) => {
                let known = self.addresses.get(&address).copied();
                let rank = known.unwrap_or_else(|| self.next_address());
                self.addresses.insert(address, rank);
                Stand::Address(rank)
            }
        }
    }

    /// Le remplaçant de cette adresse matérielle.
    fn card_stand(&mut self, card: &[char]) -> Stand {
        let key = cards::key(card);
        let known = self.cards.get(&key).copied();
        let rank = known.unwrap_or_else(|| self.next_address());
        self.cards.insert(key, rank);
        Stand::Address(rank)
    }

    /// La fin de l'adresse matérielle à masquer qui commence là. Une suite de VLAN ou de ports n'en est pas une, sauf si le schéma l'a.
    fn card_end(&self, own: &Sight, at: usize) -> Option<usize> {
        if !self.hidden.addresses {
            return None;
        }
        let is_known = |card: &[char]| self.cards.contains_key(&cards::key(card));
        let end = cards::card_end(&own.signs, at, &own.hints, &is_known)?;
        (!is_listed(&own.lists, &(at..end)) || is_known(&own.signs[at..end])).then_some(end)
    }

    /// La même chose, sans les adresses matérielles. Sur une seule ligne d'abord ; sur deux, seulement si la seconde ne commence pas une
    /// autre valeur.
    fn value_at(&self, own: &Sight, at: usize) -> Option<(Value, usize, bool)> {
        let line = |at: usize| {
            let rest = own.signs.get(at..).unwrap_or_default().iter();
            at + rest.take_while(|sign| **sign != '\n').count()
        };
        let here = |at: usize| self.value_in(&own.flat[..line(at)], &own.lists, at);
        let (found, end) = (here(at), line(at));
        if end == own.flat.len() {
            return found;
        }
        // Une adresse coupée n'est pas une adresse aux points espacés : elle se lit au-dessus.
        let whole = || {
            let found = self.value_in(&own.flat, &own.lists, at);
            found.filter(|(value, _, _)| match value {
                Value::Address(address) => !is_version(*address) || self.addresses.contains_key(address),
                Value::Known(_) => true,
            })
        };
        let longer = match &found {
            None => self.address_over(own, at).or_else(whole),
            // Son préfixe, ou sa suite, est sur l'autre ligne.
            Some((Value::Address(address), last, _)) => self.address_over(own, at).filter(|(value, _, _)| {
                *last == end || matches!(value, Value::Address(other) if other == address)
            }),
            Some(_) => None,
        };
        // « 2001:db8: » commence une adresse, même si la fin en est une à elle seule. « 12:30: » et « Port 443: », non.
        let half: String = own.flat[at..end].iter().collect();
        let mut groups = half.split(':').filter(|own| !own.is_empty());
        let is_half = found.is_none()
            && (half.matches(':').count() > 1 || half.contains(':') && own.signs.get(end + 1) == Some(&':'))
            && half.chars().all(|sign| sign == ':' || sign.is_ascii_hexdigit())
            && groups.any(|own| own.len() > 2 || own.contains(|sign: char| sign.is_ascii_alphabetic()));
        let is_free = |last: usize| {
            let mut next = end + 1..last;
            last > end && (is_half || next.all(|at| here(at).is_none() && self.card_end(own, at).is_none()))
        };
        longer.filter(|(_, last, _)| is_free(*last)).or(found)
    }

    /// L'adresse IP qui commence là, et qu'un retour à la ligne coupe.
    fn address_over(&self, own: &Sight, at: usize) -> Option<(Value, usize, bool)> {
        if !self.hidden.addresses {
            return None;
        }
        let start = own.places.binary_search(&at).ok()?;
        let found = address_at(&own.glued, start)?;
        let is_listed = is_listed(&own.lists, &(at..at + 1));
        let is_known = self.addresses.contains_key(&found.address);
        // « Firmware 7.2. », puis « 4.1 » : un doute, qui se dit. Des tirets en bout de ligne sont ceux d'une suite.
        let is_dotted = own.glued[start..found.end]
            .iter()
            .any(|sign| matches!(sign, '.' | ':'));
        let is_sure = found.is_sure && !is_listed && is_dotted && !is_version(found.address) || is_known;
        is_sure.then(|| {
            (
                Value::Address(found.address),
                own.places[found.end - 1] + 1,
                false,
            )
        })
    }

    fn value_in(&self, text: &[char], lists: &[Range<usize>], at: usize) -> Option<(Value, usize, bool)> {
        let word = is_limit(text, at).then(|| self.word_at(text, at)).flatten();
        let is_listed = is_listed(lists, &(at..at + 1));
        if self.hidden.addresses
            && let Some(found) = address_at(text, at)
            && (found.is_sure && !is_listed || self.addresses.contains_key(&found.address))
            && word.is_none_or(|(_, last)| last <= found.end)
        {
            return Some((Value::Address(found.address), found.end, false));
        }
        let number = self.serials.as_ref().and_then(|own| own.word_at(text, at));
        match (word, number) {
            (word, Some((stand, end))) if word.is_none_or(|(_, last)| last < end) => {
                Some((Value::Known(stand), end, false))
            }
            (word, _) => word.map(|(stand, end)| (Value::Known(stand), end, true)),
        }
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

    /// Ce qui ressemble encore à un nom ou à une adresse masqués dans cette partie gardée d'un texte. `humps` : où une majuscule
    /// commence un mot.
    fn rests(
        &self,
        (text, humps): (&[char], &[bool]),
        lists: &[Range<usize>],
        range: &Range<usize>,
        is_after_name: bool,
    ) -> Vec<(Sort, Range<usize>)> {
        let mut all = Vec::new();
        if self.hidden.addresses {
            let lists = lists
                .iter()
                .filter(|list| list.start < range.end && range.start < list.end);
            let lists: Vec<Range<usize>> = lists
                .map(|list| list.start.saturating_sub(range.start)..list.end.min(range.end) - range.start)
                .collect();
            let own = like_addresses(&text[range.clone()], &lists, &self.starts);
            all.extend(
                own.into_iter()
                    .map(|own| (Sort::Address, own.start + range.start..own.end + range.start)),
            );
        }
        // Le reste d'un nom de réseau : « .agence.lan » après « Équipement 1 ».
        let mut at = range.start;
        if is_after_name && let Some(end) = domain_end(&text[..range.end], at) {
            all.push((Sort::Name, at..end));
            at = end;
        }
        let text = &text[..range.end];
        while at < range.end {
            let limit = |end: usize| is_limit(text, end);
            let is_hump = |at: usize| humps.get(at) == Some(&true);
            let seam = |end: usize| is_hump(end) || is_seam(text, end);
            // Un nom entier pris dans un mot plus long : « SW-Core2 ».
            let mut found = self
                .loose
                .longest(joined_signs(text, at), |_| true)
                .map(|(_, end)| end);
            found = found.max(
                self.long
                    .longest(joined_signs(text, at), |_| true)
                    .map(|(_, end)| end),
            );
            if !is_digit(text, at.checked_sub(1)) {
                let ends = |end: usize| !is_digit(text, Some(end));
                found = found.max(self.numbers.longest(digits(text, at), ends).map(|(_, end)| end));
                found = found.max(self.codes.longest(signs(text, at), ends).map(|(_, end)| end));
            }
            if seam(at) {
                found = found.max(
                    self.pieces
                        .longest(joined_signs(text, at), seam)
                        .map(|(_, end)| end),
                );
                found = found.max(self.glued.longest(signs(text, at), seam).map(|(_, end)| end));
                // Le mot jusqu'à la majuscule suivante, puis sans en tenir compte.
                let ends = [true, false].map(|stops| {
                    let goes_on = |end: &usize| text[*end].is_alphabetic() && !(stops && is_hump(*end));
                    (at + 1..range.end).find(|end| !goes_on(end)).unwrap_or(range.end)
                });
                let own = ends.into_iter().filter(|end| self.is_inside(&text[at..*end]));
                found = found.max(own.max());
            }
            if limit(at) {
                found = found.max(self.vague.longest(signs(text, at), limit).map(|(_, end)| end));
            }
            match found {
                Some(end) => {
                    all.push((Sort::Name, at..end));
                    at = end;
                }
                None => at += 1,
            }
        }
        all
    }

    /// Vrai si ce mot d'un texte est pris dans une valeur masquée : assez long, et pas un mot que tout le monde emploie. Son pluriel aussi.
    fn is_inside(&self, word: &[char]) -> bool {
        if word.len() < LONG || !word.iter().all(|sign| sign.is_alphabetic()) {
            return false;
        }
        let one = word.strip_suffix(&['s']).unwrap_or(word);
        let is_known = [word, one].into_iter().any(|word| {
            let word: String = word.iter().collect();
            self.common.contains(&word) || DULL.contains(&&*word)
        });
        !is_known && (self.inside.holds(word) || one.len() >= LONG && self.inside.holds(one))
    }

    /// Vrai si ce texte contient une adresse, ou quelque chose qui y ressemble.
    pub fn has_address(&mut self, text: &str) -> bool {
        let before = std::mem::take(&mut self.left);
        let is_changed = self.text(text) != text;
        let left = std::mem::replace(&mut self.left, before);
        is_changed || left.keys().any(|(sort, _)| *sort == Sort::Address)
    }

    /// Oublie ce qui a été relevé : à appeler avant de relire les seuls textes qui s'écrivent.
    pub fn forget(&mut self) {
        self.left.clear();
    }

    /// Le schéma, valeurs remplacées. Ses identifiants ne changent pas : voir [`Renamed`].
    ///
    /// `stops` est demandé entre deux objets : vrai arrête tout.
    ///
    /// # Errors
    /// [`Unmade::Stopped`], ou un schéma déjà presque trop gros, que les remplaçants font déborder.
    pub fn document(&mut self, document: &Document, stops: &dyn Fn() -> bool) -> Result<Document, Unmade> {
        if !self.works() {
            return Ok(document.clone());
        }
        let title = shorten(&self.text(document.title()), MAX_TITLE).0;
        let description = self.replacing(|own| own.lines(document.description(), MAX_LONG_DETAIL));
        let mut devices = document.devices().to_vec();
        for device in &mut devices {
            going(stops)?;
            self.device(device);
        }
        let mut groups = document.aggregates().to_vec();
        // Ici et plus bas, chaque champ est nommé : un nouveau ne se compile pas sans que l'on décide de ce qu'il devient.
        for group in &mut groups {
            let Aggregate {
                name,
                id: _,
                device: _,
                members: _,
                vlans: _,
                lacp: _,
            } = group;
            *name = shorten(&self.text(name), MAX_SHORT_TEXT).0;
        }
        let mut vlans = document.vlans().to_vec();
        for vlan in &mut vlans {
            let Vlan {
                name,
                details,
                id: _,
                number: _,
                color: _,
            } = vlan;
            *name = shorten(&self.text(name), MAX_SHORT_TEXT).0;
            if let Some(details) = details {
                self.vlan_details(details);
            }
        }
        let mut pages = document.pages().to_vec();
        for Page { name, id: _ } in &mut pages {
            *name = shorten(&self.text(name), MAX_PAGE_NAME).0;
        }
        let mut links = document.links().to_vec();
        for link in &mut links {
            going(stops)?;
            let Link {
                details,
                id: _,
                a: _,
                b: _,
                medium: _,
                style: _,
                shape: _,
                page: _,
                waypoints: _,
                landing: _,
                bend: _,
                elsewhere: _,
                speed: _,
                shows_ports: _,
            } = link;
            if let Some(details) = details {
                self.link_details(details);
            }
        }
        let drawn = Drawn::of(document).masked(self);
        let about = About {
            title,
            description,
            // Une empreinte se retrouve en essayant toutes les adresses, et une règle que l'on ne connaît pas peut tout dire.
            ignored: Vec::new(),
        };
        going(stops)?;
        made(document, about, pages, (devices, links), groups, vlans, drawn).map_err(Unmade::Model)
    }

    fn device(&mut self, device: &mut Device) {
        let Device {
            kind,
            name,
            address: own_address,
            interfaces,
            details,
            id: _,
            position: _,
            size: _,
            page: _,
            elsewhere: _,
            locked: _,
            group: _,
        } = device;
        // Un type que nous ne connaissons pas est un texte libre, venu d'un fichier.
        if kyf_catalog::find(kind).is_none() {
            *kind = shorten(&self.text(kind), MAX_KIND).0.into();
        }
        *name = match self.names.get(&plain(name)) {
            Some(rank) => Stand::Device(*rank).text(),
            None => shorten(&self.text(name), MAX_NAME).0,
        };
        let address = |mask: &mut Self, text: &mut Option<String>| {
            // Sur un plan que l'on présente, sa ligne disparaît.
            if mask.veils {
                *text = None;
            }
            let Some(own) = text else { return };
            *own = if mask.hidden.addresses {
                Stand::Address(mask.address(own)).text()
            } else {
                shorten(&mask.text(own), MAX_SHORT_TEXT).0
            };
        };
        address(self, own_address);
        for port in interfaces {
            let Interface {
                name,
                address: own,
                details,
                id: _,
                kind: _,
                nature: _,
                role: _,
                speed: _,
                shared: _,
                disabled: _,
                wired_elsewhere: _,
                vlans: _,
            } = port;
            address(self, own);
            *name = shorten(&self.text(name), MAX_SHORT_TEXT).0;
            if let Some(details) = details {
                self.port_details(details);
            }
        }
        if let Some(details) = details {
            self.device_details(details);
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
    /// Comme [`Document::paged`].
    pub fn new(document: &Document) -> Result<Self, ModelError> {
        let (mut devices, mut links) = (document.devices().to_vec(), document.links().to_vec());
        let (mut groups, mut vlans) = (document.aggregates().to_vec(), document.vlans().to_vec());
        let mut pages = document.pages().to_vec();
        let names = rename_ids(&mut devices, &mut links, &mut groups, &mut vlans);
        for (rank, (old, new)) in document.devices().iter().zip(&mut devices).enumerate() {
            details::rename_parents(rank, &old.interfaces, &mut new.interfaces);
        }
        let sheets = rename_pages(&mut pages, &mut devices, &mut links);
        let drawn = Drawn::of(document).renamed(&names, &sheets, &mut devices);
        let both = document.links().iter().zip(&links);
        let ids = both.map(|(old, new)| (old.id.clone(), new.id.clone())).collect();
        let about = About {
            title: document.title().to_owned(),
            description: document.description().to_owned(),
            ignored: Vec::new(),
        };
        let own = made(document, about, pages, (devices, links), groups, vlans, drawn)?;
        Ok(Self {
            document: own,
            links: ids,
        })
    }
}

/// Ce qu'un schéma dit de lui-même.
struct About {
    title: String,
    description: String,
    ignored: Vec<Ignored>,
}

/// Le même schéma, avec ces pages et ces objets : voir [`super::apart`].
pub(super) fn rebuilt(
    document: &Document,
    pages: Vec<Page>,
    objects: (Vec<Device>, Vec<Link>),
    groups: Vec<Aggregate>,
    vlans: Vec<Vlan>,
    (areas, notes, relations): (Vec<Area>, Vec<Note>, Vec<Relation>),
) -> Result<Document, ModelError> {
    let about = About {
        title: document.title().to_owned(),
        description: document.description().to_owned(),
        ignored: document.ignored().to_vec(),
    };
    let drawn = Drawn {
        areas,
        notes,
        relations,
    };
    made(document, about, pages, objects, groups, vlans, drawn)
}

/// Le même schéma, avec ces objets.
fn made(
    document: &Document,
    about: About,
    pages: Vec<Page>,
    (devices, links): (Vec<Device>, Vec<Link>),
    groups: Vec<Aggregate>,
    vlans: Vec<Vlan>,
    drawn: Drawn,
) -> Result<Document, ModelError> {
    Ok(Document::paged(about.title, pages, devices, links)?
        .with_description(about.description)?
        .with_ignored(about.ignored)?
        .with_view(document.view())
        .with_aggregates(groups)?
        .with_vlans(vlans)?
        .with_areas(drawn.areas)?
        .with_notes(drawn.notes)?
        .with_relations(drawn.relations)?
        .with_cabling(document.cabling())
        .with_labels(document.labels()))
}

/// Tous les textes libres d'un schéma, sauf les champs d'adresse, et où ils sont : un fichier de kyfTopo les porte tous. `None` : le type
/// d'un équipement que nous ne connaissons pas.
pub fn free_texts(document: &Document) -> impl Iterator<Item = (Option<Place>, &str)> {
    let devices = document.devices().iter().flat_map(|device| {
        let ports = device.interfaces.iter();
        let ports = ports.map(|port| (Some(Place::PortName), &*port.name));
        let kind = kyf_catalog::find(&device.kind).is_none().then_some(&*device.kind);
        [(Some(Place::DeviceName), &*device.name)]
            .into_iter()
            .chain(kind.map(|kind| (None, kind)))
            .chain(ports)
    });
    let groups = document.aggregates().iter();
    let vlans = document.vlans().iter();
    let pages = document.pages().iter();
    [(Some(Place::Title), document.title())]
        .into_iter()
        .chain(pages.map(|page| (Some(Place::PageName), &*page.name)))
        .chain(devices)
        .chain(groups.map(|group| (Some(Place::AggregateName), &*group.name)))
        .chain(vlans.map(|vlan| (Some(Place::VlanName), &*vlan.name)))
        .chain(drawn::texts(document).map(|(place, text)| (Some(place), text)))
        .chain(details::texts(document).map(|(place, text)| (Some(place), text)))
}

/// Vrai si un fichier de kyfTopo écrit le numéro d'un VLAN : ceux du schéma, de ses ports et de ses agrégats, montrés par le plan ou non.
pub fn has_vlan_numbers(document: &Document) -> bool {
    let ports = document.devices().iter().flat_map(|device| &device.interfaces);
    let groups = document.aggregates().iter();
    let mut vlans = ports
        .filter_map(|port| port.vlans.as_ref())
        .chain(groups.filter_map(|group| group.vlans.as_ref()));
    let is_told = |own: &PortVlans| own.untagged.is_some() || own.tagged.is_some() || own.voice.is_some();
    !document.vlans().is_empty() || vlans.any(is_told)
}

/// Des identifiants neufs, qui ne disent rien. Rend ceux des équipements, d'avant à après.
fn rename_ids(
    devices: &mut [Device],
    links: &mut [Link],
    groups: &mut [Aggregate],
    vlans: &mut [Vlan],
) -> HashMap<ObjectId, ObjectId> {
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
    names
}

/// Des identifiants neufs pour les pages, partout où elles sont citées. Les rend, d'avant à après.
fn rename_pages(
    pages: &mut [Page],
    devices: &mut [Device],
    links: &mut [Link],
) -> HashMap<ObjectId, ObjectId> {
    let mut names: HashMap<ObjectId, ObjectId> = HashMap::new();
    for (rank, page) in pages.iter_mut().enumerate() {
        let own = ObjectId::new(format!("g{}", rank + 1));
        names.insert(std::mem::replace(&mut page.id, own.clone()), own);
    }
    // Une page citée existe toujours.
    let rename = |page: &mut ObjectId| {
        if let Some(own) = names.get(page) {
            *page = own.clone();
        }
    };
    for device in devices {
        device.page.iter_mut().for_each(rename);
        device
            .elsewhere
            .iter_mut()
            .for_each(|place| rename(&mut place.page));
    }
    for link in links {
        link.page.iter_mut().for_each(rename);
        link.elsewhere
            .iter_mut()
            .for_each(|trace| rename(&mut trace.page));
    }
    names
}

/// Ce que l'on relève des noms, avant de le ranger.
struct Relief {
    /// Les mots de tous les réseaux, ceux du catalogue compris.
    common: HashSet<String>,
    /// Ceux du catalogue seulement.
    kinds: HashSet<String>,
    exact: Vec<(Vec<char>, Stand)>,
    loose: Vec<(Vec<char>, Stand)>,
    vague: HashSet<Vec<char>>,
    glued: HashSet<Vec<char>>,
    pieces: HashSet<Vec<char>>,
    long: HashSet<Vec<char>>,
    numbers: HashSet<Vec<char>>,
    codes: HashSet<Vec<char>>,
    /// Les valeurs entières, sans ce qui sépare leurs mots.
    wholes: HashSet<String>,
}

impl Relief {
    fn new() -> Self {
        let kinds = kinds();
        let common = COMMON.iter().map(|word| (*word).to_owned());
        Self {
            common: common.chain(kinds.iter().cloned()).collect(),
            kinds,
            exact: Vec::new(),
            loose: Vec::new(),
            vague: HashSet::new(),
            glued: HashSet::new(),
            pieces: HashSet::new(),
            long: HashSet::new(),
            numbers: HashSet::new(),
            codes: HashSet::new(),
            wholes: HashSet::new(),
        }
    }

    /// Cette valeur se remplace dans les autres textes, si elle s'y reconnaît. Faux sinon.
    fn hide(&mut self, text: &str, stand: Stand) -> bool {
        let key = joined(text);
        if is_telling(&key, &self.common) {
            self.loose.push((key.chars().collect(), stand));
        }
        let is_sure = is_telling(text, &self.common);
        if is_sure {
            self.exact.push((text.chars().collect(), stand));
        }
        is_sure
    }

    /// Un nom : il se remplace, et ce qui en reste s'annonce.
    fn name(&mut self, own: &Plain, stand: Stand) {
        let name = &*own.text();
        let is_sure = self.hide(name, stand);
        // « Internet » ou « Web » se lisent sur la plupart des plans.
        if !is_sure && !self.kinds.contains(name) {
            let signs: Vec<char> = name.chars().collect();
            if signs.len() > 1 && signs.iter().any(|sign| sign.is_alphabetic()) {
                self.glued.insert(signs.clone());
            }
            self.vague.insert(signs);
        }
        let key: Vec<char> = joined(name).chars().collect();
        if key.len() >= SHORT && key.iter().all(char::is_ascii_digit) {
            self.numbers.insert(key);
        }
        self.pieces(own, 0..own.signs.len(), false);
    }

    /// Les longs nombres de ce nom : ils ne se remplacent pas, mais se disent s'ils restent.
    fn numbers_of(&mut self, name: &str) {
        let numbers = name.split(|sign: char| !sign.is_ascii_digit());
        let codes = numbers.filter(|number| number.len() >= CODE);
        self.codes
            .extend(codes.map(|number| number.chars().collect::<Vec<char>>()));
    }

    /// Un nom écrit dans un champ d'adresse. « dhcp » n'est celui de personne.
    fn field(&mut self, own: &Plain, stand: Stand) {
        if !self.common.contains(&own.text()) {
            self.name(own, stand);
        }
    }

    /// Les parties d'un nom qui le trahissent : « swcore », « core01 » et « paie », mais pas « core ». `has_whole` : le tout aussi. Un nom
    /// collé se découpe à ses majuscules, puis sans elles.
    fn pieces(&mut self, own: &Plain, range: Range<usize>, has_whole: bool) {
        let text = &own.signs[..range.end];
        self.wholes.insert(
            text[range.start..]
                .iter()
                .filter(|sign| sign.is_alphanumeric())
                .collect(),
        );
        let tokens = |ends: &dyn Fn(usize) -> bool| {
            let mut tokens: Vec<String> = Vec::new();
            for at in range.clone().filter(|at| text[*at].is_alphanumeric()) {
                match tokens.last_mut() {
                    Some(last) if at > range.start && !ends(at) => last.push(text[at]),
                    _ => tokens.push(text[at].to_string()),
                }
            }
            tokens
        };
        let (split, plain) = (tokens(&|at| own.is_seam(at)), tokens(&|at| is_seam(text, at)));
        if split.len() != plain.len() {
            self.combine(&plain, has_whole);
        }
        self.combine(&split, has_whole);
    }

    /// Les suites de ces morceaux.
    fn combine(&mut self, tokens: &[String], has_whole: bool) {
        let count = tokens.len();
        for from in 0..count {
            for to in from + 1..=count.min(from + PIECES) {
                if to - from == count && !has_whole {
                    continue;
                }
                let piece = tokens[from..to].concat();
                let is_one = to - from == 1;
                let is_dull = is_one && DULL.contains(&&*piece);
                let one = piece.strip_suffix('s').unwrap_or(&piece);
                let is_code =
                    is_one && piece.len() >= CODE && piece.bytes().all(|sign| sign.is_ascii_digit());
                if is_code && !self.common.contains(&piece) {
                    self.codes.insert(piece.chars().collect());
                }
                if is_telling(&piece, &self.common) && !self.common.contains(one) && !is_dull {
                    let piece: Vec<char> = piece.chars().collect();
                    if is_one && piece.len() >= LONG && piece.iter().all(|sign| sign.is_alphabetic()) {
                        self.long.insert(piece.clone());
                    }
                    self.pieces.insert(piece);
                }
            }
        }
    }
}

/// Les adresses de ce champ, et ce qu'il y a autour. Un champ qui n'est qu'une adresse n'a pas de doute, même écrite « 10-0-0-1 ».
fn read_field(folded: &[char]) -> (Vec<IpAddr>, Vec<Range<usize>>) {
    let (mut found, mut around) = (Vec::new(), Vec::new());
    let (mut from, mut at) = (0, 0);
    while at < folded.len() {
        let is_all = |end: usize| at == 0 && end == folded.len();
        match address_at(folded, at).filter(|found| found.is_sure || is_all(found.end)) {
            Some(own) => {
                around.push(from..at);
                found.push(own.address);
                (from, at) = (own.end, own.end);
            }
            None => at += 1,
        }
    }
    around.push(from..folded.len());
    (found, around)
}

/// Tel qu'il se compare : une ligne, sans majuscules ni accents.
fn plain(text: &str) -> String {
    folded(&one_line(text)).0.into_iter().collect()
}

/// Les noms de nos types, et leurs mots. « Web » n'en est pas un, mais il ne dit rien non plus.
fn kinds() -> HashSet<String> {
    let mut all = HashSet::from(["web".to_owned()]);
    for kind in kyf_catalog::all().iter().map(|kind| plain(kind.name)) {
        let words = kind.split(|sign: char| !sign.is_alphanumeric());
        all.extend(words.filter(|word| !word.is_empty()).map(str::to_owned));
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
        let is_apart = text[from..at].iter().any(|sign| matches!(sign, ' ' | '/' | ':'));
        if is_apart && is_digit(text, from.checked_sub(1)) && is_digit(text, Some(at)) {
            return None;
        }
        at += 1;
        Some((sign, at))
    })
}

/// Des chiffres à partir de cette place, sans ce qui les sépare.
fn digits(text: &[char], start: usize) -> impl Iterator<Item = (char, usize)> {
    let mut at = start;
    std::iter::from_fn(move || {
        let from = at;
        while text.get(at).is_some_and(|sign| !sign.is_alphanumeric()) {
            if from == start || at - from >= GAP {
                return None;
            }
            at += 1;
        }
        let sign = *text.get(at).filter(|sign| sign.is_ascii_digit())?;
        at += 1;
        Some((sign, at))
    })
}

/// Vrai si un chiffre est à cette place.
fn is_digit(text: &[char], at: Option<usize>) -> bool {
    at.and_then(|at| text.get(at)).is_some_and(char::is_ascii_digit)
}

/// Un nom sans ce qui sépare ses mots.
fn joined(text: &str) -> String {
    text.chars().filter(|sign| sign.is_alphanumeric()).collect()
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
