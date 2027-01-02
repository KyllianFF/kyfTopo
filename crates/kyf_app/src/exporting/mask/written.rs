//! Comment une valeur s'écrit : ses signes ramenés à une forme commune, les adresses sous toutes leurs écritures, et ce qui y ressemble.
//!
//! Une adresse écrite en un seul nombre, décimal ou hexadécimal (« 167797505 », « 0x0a006301 »), n'est pas reconnue : rien ne la distingue
//! d'un autre nombre. Une adresse MAC n'est pas une adresse IP : voir `cards`.

use super::GAP;
use super::lists::is_listed;
use kyf_model::fold;
use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::ops::Range;

/// Les lettres que la recherche ne ramène pas à une lettre simple.
const LETTERS: [(&str, &str); 36] = [
    ("a", "āăąǎạảấầẩẫậắằẳẵặ"),
    ("b", "ƀɓ"),
    ("c", "ćĉċč"),
    ("d", "ďđðɗḍ"),
    ("e", "ēĕėęěẹẻẽếềểễệ"),
    ("g", "ĝğġģǧ"),
    ("h", "ĥħḥ"),
    ("i", "ĩīĭįıǐỉị"),
    ("j", "ĵ"),
    ("k", "ķḳ"),
    ("l", "ĺļľŀłḷ"),
    ("n", "ńņňŉŋṇ"),
    ("o", "ōŏőøơǒọỏốồổỗộớờởỡợ"),
    ("r", "ŕŗřṛ"),
    ("s", "śŝşšșſṣ"),
    ("t", "ţťŧțṭ"),
    ("u", "ũūŭůűųưǔụủứừửữự"),
    ("w", "ŵẁẃẅ"),
    ("y", "ŷỳỵỷỹ"),
    ("z", "źżžẓ"),
    ("ae", "ǽ"),
    ("fi", "ﬁ"),
    ("fl", "ﬂ"),
    ("ss", "ß"),
    ("th", "þ"),
    ("и", "й"),
    ("е", "ё"),
    ("і", "ї"),
    ("α", "ά"),
    ("ε", "έ"),
    ("η", "ή"),
    ("ι", "ίϊΐ"),
    ("ο", "ό"),
    ("σ", "ς"),
    ("υ", "ύϋΰ"),
    ("ω", "ώ"),
];

/// Le premier de dix chiffres, dans d'autres écritures.
const ZEROS: [u32; 6] = [0x0660, 0x06f0, 0x0966, 0x0e50, 0x2070, 0x2080];

/// Ce signe, dans sa forme la plus simple.
fn simple(sign: char) -> char {
    let code = u32::from(sign);
    let digit = |zero: u32| char::from_digit(code.wrapping_sub(zero), 10);
    match sign {
        // Pleine largeur.
        '\u{ff01}'..='\u{ff5e}' => char::from_u32(code - 0xfee0).unwrap_or(sign),
        '\u{3002}' | '\u{ff61}' | '\u{2024}' => '.',
        '\u{2010}'..='\u{2015}' | '\u{2043}' | '\u{2212}' | '\u{fe58}' | '\u{fe63}' => '-',
        '\u{2044}' | '\u{2215}' => '/',
        '\u{2236}' => ':',
        '¹' => '1',
        '²' => '2',
        '³' => '3',
        _ if sign.is_ascii() => sign,
        _ => ZEROS.into_iter().find_map(digit).unwrap_or(sign),
    }
}

/// Le texte tel qu'il se compare, et où commence chacun de ses signes dans l'original ; un de plus, pour la fin.
pub(super) fn folded(line: &str) -> (Vec<char>, Vec<usize>) {
    let (mut signs, mut places) = (Vec::with_capacity(line.len()), Vec::with_capacity(line.len() + 1));
    let mut buffer = [0; 4];
    for (at, sign) in line.char_indices() {
        for one in fold(simple(sign).encode_utf8(&mut buffer)).chars() {
            let plain = LETTERS
                .iter()
                .find(|(_, all)| !one.is_ascii() && all.contains(one));
            match plain {
                Some((plain, _)) => signs.extend(plain.chars()),
                None => signs.push(one),
            }
            places.resize(signs.len(), at);
        }
    }
    places.push(line.len());
    (signs, places)
}

/// Un texte tel qu'il se compare, et ses mots collés : ils ne se voient qu'avant de retirer les majuscules.
pub(super) struct Plain {
    pub(super) signs: Vec<char>,
    /// Vrai là où une majuscule commence un mot : « SrvPaie », « SWPaie ».
    humps: Vec<bool>,
}

impl Plain {
    pub(super) fn new(line: &str) -> Self {
        let (signs, places) = folded(line);
        let humps = humps(line, &places);
        Self { signs, humps }
    }

    pub(super) fn text(&self) -> String {
        self.signs.iter().collect()
    }

    /// Vrai si un mot peut commencer ou finir là.
    pub(super) fn is_seam(&self, at: usize) -> bool {
        self.humps.get(at) == Some(&true) || super::is_seam(&self.signs, at)
    }
}

/// Pour chaque signe de [`folded`], vrai si une majuscule y commence un mot collé au précédent.
pub(super) fn humps(line: &str, places: &[usize]) -> Vec<bool> {
    let from = |at: usize| line.get(places[at]..).unwrap_or_default().chars();
    let count = places.len() - 1;
    let is_hump = |at: usize| {
        if at == 0 || places[at] == places[at - 1] {
            return false;
        }
        let (before, mut own) = (from(at - 1).next(), from(at));
        let is_upper = own.next().is_some_and(char::is_uppercase);
        let goes_down = own.next().is_some_and(char::is_lowercase);
        is_upper && before.is_some_and(|sign| sign.is_lowercase() || sign.is_uppercase() && goes_down)
    };
    (0..count).map(is_hump).collect()
}

/// Une adresse trouvée dans un texte.
pub(super) struct Found {
    pub(super) address: IpAddr,
    /// Où elle finit, préfixe et plage compris.
    pub(super) end: usize,
    /// Faux si elle peut être autre chose, comme « 1-0-1-24 » ou « C::D » : à ne remplacer que si le schéma la connaît.
    pub(super) is_sure: bool,
}

/// L'adresse écrite à partir de ce signe, dans n'importe quelle écriture.
pub(super) fn address_at(text: &[char], at: usize) -> Option<Found> {
    let before = at.checked_sub(1).and_then(|at| text.get(at)).copied();
    if let Some((address, end)) = six_at(text, at, before) {
        // « C::D » peut être un espace de noms, et « 50:06:01:60:3b:a0:12:34 » une carte.
        let own = &text[at..end];
        let is_long = own.split(|sign| *sign == ':').any(|group| group.len() >= 3);
        return Some(Found {
            address,
            end: prefix_end(text, end),
            is_sure: is_long || own.starts_with(&[':', ':']) || own.ends_with(&[':', ':']),
        });
    }
    if before.is_some_and(|sign| sign.is_ascii_digit()) {
        return None;
    }
    if let Some((address, end)) = four_at(text, at) {
        return Some(Found {
            address: address.into(),
            end: prefix_end(text, range_end(text, end)),
            is_sure: true,
        });
    }
    let (address, end, sign) = joined_at(text, at)?;
    let is_apart = !before.is_some_and(char::is_alphanumeric);
    Some(Found {
        address: address.into(),
        end: prefix_end(text, end),
        is_sure: matches!(sign, '-' | '_') && is_apart && is_private(address.octets()),
    })
}

/// Les adresses que l'on lit dans ce texte, sous n'importe quelle écriture, même douteuse : mieux vaut en lire une de trop. Chacune est une
/// suite, de la première à la dernière : « 10.0.0.1-20 » en dit vingt. De « 10.0.0.1-10.0.9.1 », on ne retient que les deux bouts : c'est
/// plutôt un lien.
pub fn addresses_in(text: &str) -> Vec<(IpAddr, IpAddr)> {
    let mut all = Vec::new();
    // Une longue note se lit ligne par ligne : presque aucune n'en a.
    for line in text.lines().filter(|line| may_have_address(line)) {
        addresses_on(line, &mut all);
    }
    all
}

fn addresses_on(line: &str, all: &mut Vec<(IpAddr, IpAddr)>) {
    let mut text: Vec<char> = Vec::with_capacity(line.len());
    for sign in line.chars() {
        match sign {
            _ if sign.is_ascii() => text.push(sign.to_ascii_lowercase()),
            // Ces signes ne se voient pas, et viennent d'un copier-coller.
            '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}' => {}
            _ => text.extend(folded(sign.encode_utf8(&mut [0; 4])).0),
        }
    }
    let mut at = 0;
    while at < text.len() {
        let may_start = text[at].is_ascii_hexdigit() || text[at] == ':';
        let Some(found) = may_start.then(|| address_at(&text, at)).flatten() else {
            at += 1;
            continue;
        };
        let (last, end) = last_of(&text, at, &found);
        all.push((found.address, last));
        // « 1.10.0.10.1 » : rien ne dit où elle commence.
        let goes_on = after_dot(&text, end).is_some_and(|at| byte_at(&text, at).is_some());
        at = if goes_on { at + 1 } else { end.max(at + 1) };
    }
}

/// Faux s'il n'a pas quatre nombres, ni deux fois deux points : c'est le cas de presque tous les noms.
fn may_have_address(text: &str) -> bool {
    let (mut numbers, mut colons, mut is_inside) = (0, 0, false);
    for sign in text.chars() {
        let is_digit = sign.is_numeric();
        numbers += usize::from(is_digit && !is_inside);
        colons += usize::from(simple(sign) == ':');
        is_inside = is_digit;
    }
    numbers >= 4 || colons >= 2
}

/// La dernière de la suite qui commence par celle-ci, et où elle finit.
fn last_of(text: &[char], at: usize, found: &Found) -> (IpAddr, usize) {
    let alone = (found.address, found.end);
    let next = |end: usize| {
        (text.get(end) == Some(&'-'))
            .then(|| address_at(text, end + 1))
            .flatten()
    };
    // « 10.0.0.10-20 »
    let short = || {
        let (first, end) = four_at(text, at)?;
        let (last, _) = byte_at(text, end + 1).filter(|_| text.get(end) == Some(&'-'))?;
        let [a, b, c, _] = first.octets();
        let is_read = range_end(text, end) > end;
        is_read.then(|| (Ipv4Addr::new(a, b, c, last).into(), found.end))
    };
    let whole = next(found.end).map(|own| (own.address, own.end));
    let is_after = |(last, _): &(IpAddr, usize)| match (found.address, last) {
        (IpAddr::V4(first), IpAddr::V4(last)) => {
            first <= *last && first.to_bits() >> 8 == last.to_bits() >> 8
        }
        (IpAddr::V6(first), IpAddr::V6(last)) => {
            first <= *last && first.to_bits() >> 16 == last.to_bits() >> 16
        }
        _ => false,
    };
    whole.or_else(short).filter(is_after).unwrap_or(alone)
}

/// Un nombre d'une adresse, et où il finit.
fn byte_at(text: &[char], at: usize) -> Option<(u8, usize)> {
    let digits: String = text
        .get(at..)?
        .iter()
        .take_while(|sign| sign.is_ascii_digit())
        .collect();
    Some((digits.parse().ok()?, at + digits.len()))
}

/// Ce qui suit un point, même entre crochets ou entouré d'une espace : « 10.0.0[.]1 ».
fn after_dot(text: &[char], at: usize) -> Option<usize> {
    let at = at + usize::from(text.get(at) == Some(&' '));
    let rest = text.get(at..)?;
    let dots = [".", "[.]", "(.)", "{.}", "[dot]", "(dot)"];
    let size = dots
        .into_iter()
        .find(|dot| rest.len() >= dot.len() && dot.chars().zip(rest).all(|(one, other)| one == *other))?
        .len();
    Some(at + size + usize::from(text.get(at + size) == Some(&' ')))
}

/// Une adresse IPv4 à points, et où elle finit.
pub(super) fn four_at(text: &[char], start: usize) -> Option<(Ipv4Addr, usize)> {
    let (mut parts, mut at) = ([0_u8; 4], start);
    for (rank, part) in parts.iter_mut().enumerate() {
        if rank > 0 {
            at = after_dot(text, at)?;
        }
        // « 10.0.0.x » dit presque tout.
        let wild = text
            .get(at..)?
            .iter()
            .take_while(|sign| matches!(sign, 'x' | '*'))
            .count();
        if rank == 3 && wild > 0 {
            at += wild;
            if text.get(at).is_some_and(|sign| sign.is_alphanumeric()) {
                return None;
            }
            continue;
        }
        (*part, at) = byte_at(text, at)?;
    }
    Some((parts.into(), at))
}

/// Quatre nombres joints par le même signe, qui n'est pas un point : « ip-10-0-0-1 », « 10_0_0_1 ». Rend aussi ce signe.
fn joined_at(text: &[char], start: usize) -> Option<(Ipv4Addr, usize, char)> {
    let (first, mut at) = byte_at(text, start)?;
    let sign = *text
        .get(at)
        .filter(|sign| matches!(sign, '-' | '_' | ',' | ' '))?;
    let mut parts = [first, 0, 0, 0];
    for part in &mut parts[1..] {
        if text.get(at) != Some(&sign) {
            return None;
        }
        (*part, at) = byte_at(text, at + 1)?;
    }
    Some((parts.into(), at, sign))
}

fn six_at(text: &[char], at: usize, before: Option<char>) -> Option<(IpAddr, usize)> {
    let is_sign = |sign: &char| sign.is_ascii_hexdigit() || *sign == ':' || *sign == '.';
    // Une adresse a 45 signes au plus.
    let run = text.get(at..)?.iter().take(48);
    let run: String = run.take_while(|sign| is_sign(sign)).collect();
    if run.bytes().filter(|sign| *sign == b':').count() < 2 {
        return None;
    }
    let is_glued = before.is_some_and(char::is_alphanumeric);
    // La plus longue : une ponctuation ou un port peut suivre, comme dans « vers fe80::1. »
    (3..=run.len()).rev().find_map(|size| {
        let own = &run[..size];
        let groups = own.split(':').filter(|group| !group.is_empty()).count();
        let is_cut = text.get(at + size).is_some_and(|sign| sign.is_alphanumeric());
        // « std::cout » contient « d::c » : collée à un mot, elle doit dire davantage.
        if (is_glued || is_cut) && groups < 3 || is_cut && !own.ends_with(':') {
            return None;
        }
        let address: Ipv6Addr = own.parse().ok()?;
        Some((address.to_canonical(), at + size))
    })
}

/// La fin d'une plage : « 10.0.0.10-20 ». Une seconde adresse entière se remplace d'elle-même.
fn range_end(text: &[char], end: usize) -> usize {
    if text.get(end) != Some(&'-') {
        return end;
    }
    let Some((_, last)) = byte_at(text, end + 1) else {
        return end;
    };
    let goes_on = text.get(last).is_some_and(|sign| sign.is_alphanumeric())
        || after_dot(text, last).is_some_and(|at| byte_at(text, at).is_some());
    if goes_on { end } else { last }
}

/// La fin de « /24 » ou de « /255.255.255.0 », même après une espace. Un masque peut aussi suivre sans barre.
fn prefix_end(text: &[char], end: usize) -> usize {
    let mut at = end + usize::from(text.get(end) == Some(&' '));
    let has_bar = text.get(at) == Some(&'/');
    if has_bar {
        at += 1;
        at += usize::from(text.get(at) == Some(&' '));
    }
    if let Some((mask, last)) = four_at(text, at) {
        let bits = u32::from(mask);
        let is_mask = mask.octets()[0] == 255 && bits.leading_ones() + bits.trailing_zeros() >= 32;
        if has_bar || is_mask {
            return last;
        }
    }
    let digits = text.get(at..).unwrap_or_default().iter();
    let last = at + digits.take_while(|sign| sign.is_ascii_digit()).count();
    let is_whole = !text.get(last).is_some_and(|sign| sign.is_alphanumeric());
    if has_bar && (1..=3).contains(&(last - at)) && is_whole {
        last
    } else {
        end
    }
}

/// Où reprend une adresse, après un à trois signes qui ne sont ni des lettres ni des chiffres.
fn after_joint(text: &[char], at: usize) -> Option<usize> {
    let rest = text.get(at..)?.iter();
    let size = rest.take_while(|sign| !sign.is_alphanumeric()).count();
    (1..=GAP).contains(&size).then_some(at + size)
}

/// Vrai pour une adresse de réseau privé : c'est presque toujours ce qu'un plan contient.
pub(super) fn is_private(parts: [u8; 4]) -> bool {
    let address = Ipv4Addr::from(parts);
    address.is_private() || address.is_link_local()
}

/// Comment commencent les adresses du schéma.
#[derive(Default)]
pub(super) struct Starts {
    four: HashSet<[u8; 3]>,
    six: HashSet<[u16; 2]>,
}

impl Starts {
    pub(super) fn add(&mut self, address: &IpAddr) {
        match address {
            IpAddr::V4(address) => {
                let [a, b, c, _] = address.octets();
                self.four.insert([a, b, c]);
            }
            IpAddr::V6(address) => {
                let [a, b, ..] = address.segments();
                self.six.insert([a, b]);
            }
        }
    }

    /// Trois ou quatre nombres qui commencent comme l'une d'elles, quoi qui les joigne : « srv10-0-99-7 », « (10)(0)(99) ».
    fn four_end(&self, text: &[char], start: usize) -> Option<usize> {
        let (mut parts, mut at) = ([0_u8; 3], start);
        let next = |at: usize| byte_at(text, after_joint(text, at)?);
        for (rank, part) in parts.iter_mut().enumerate() {
            (*part, at) = if rank == 0 { byte_at(text, at)? } else { next(at)? };
        }
        let last = next(at).map_or(at, |(_, last)| last);
        self.four.contains(&parts).then_some(last)
    }

    /// Des groupes hexadécimaux qui commencent comme l'une d'elles : « 2001:db8 », « 2001-db8-77 ».
    fn six_end(&self, text: &[char], start: usize) -> Option<usize> {
        let group = |at: usize| {
            let own = text.get(at..)?.iter();
            let own: String = own.take(5).take_while(|sign| sign.is_ascii_hexdigit()).collect();
            let value = (own.len() < 5)
                .then(|| u16::from_str_radix(&own, 16).ok())
                .flatten()?;
            Some((value, at + own.len()))
        };
        let next = |at: usize| group(after_joint(text, at)?);
        let (first, at) = group(start)?;
        let (second, mut end) = next(at)?;
        // Un premier groupe court se lit dans trop de textes : « 1-0 ».
        if at - start < 4 || !self.six.contains(&[first, second]) {
            return None;
        }
        while let Some((_, last)) = next(end) {
            end = last;
        }
        Some(end)
    }
}

/// Ce qui ressemble encore à une adresse dans ce texte, hors de ces suites ordinaires. Un morceau d'adresse matérielle se cherche à part : voir `broken`. Dans le doute, oui. « 1.2.3 » est une version, sauf si le schéma a
/// des adresses qui commencent ainsi.
pub(super) fn like_addresses(text: &[char], lists: &[Range<usize>], starts: &Starts) -> Vec<Range<usize>> {
    let mut all: Vec<Range<usize>> = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let before = at.checked_sub(1).and_then(|at| text.get(at)).copied();
        let is_inside = before.is_some_and(|sign| sign.is_ascii_digit());
        let known = || starts.six_end(text, at).or_else(|| starts.four_end(text, at));
        let is_listed = is_listed(lists, &(at..at + 1));
        let four = || like_four(text, at, before, |start| starts.four.contains(&start));
        let found = like_six(text, at, before)
            .or_else(|| (!is_listed).then(four).flatten())
            .max((!is_inside).then(known).flatten());
        match found {
            Some(end) => {
                all.push(at..end);
                at = end;
            }
            None => at += 1,
        }
    }
    all
}

/// Des nombres séparés par des points, ou quatre par des tirets.
fn like_four(
    text: &[char],
    start: usize,
    before: Option<char>,
    is_known: impl Fn([u8; 3]) -> bool,
) -> Option<usize> {
    if before.is_some_and(|sign| sign.is_ascii_digit()) {
        return None;
    }
    let (first, mut end) = byte_at(text, start)?;
    if let Some((_, end, '-' | '_')) = joined_at(text, start)
        && !before.is_some_and(char::is_alphanumeric)
    {
        return Some(end);
    }
    let (mut parts, mut wild) = (vec![first], false);
    while let Some(next) = after_dot(text, end) {
        if let Some((part, last)) = byte_at(text, next) {
            parts.push(part);
            end = last;
        } else if text.get(next).is_some_and(|sign| matches!(sign, 'x' | '*')) {
            wild = true;
            end = next + 1;
        } else {
            break;
        }
    }
    let ends_in_arpa = || {
        let rest: String = text[end..].iter().take(9).collect();
        rest.starts_with(".in-addr") || rest.starts_with(".ip6.arpa")
    };
    let is_like = match *parts.as_slice() {
        [a, b, c, ..] => a >= 20 || is_private([a, b, c, 0]) || is_known([a, b, c]) || wild,
        [a, b] => wild || is_private([a, b, 0, 0]) && a != 10,
        _ => wild && first == 10,
    };
    (is_like || ends_in_arpa()).then_some(end)
}

/// Des groupes hexadécimaux : « 2001:db8:77 », ou « 2001-db8--12.ipv6-literal ».
fn like_six(text: &[char], start: usize, before: Option<char>) -> Option<usize> {
    let is_sign = |sign: &char| sign.is_ascii_hexdigit() || matches!(sign, ':' | '-');
    if before.as_ref().is_some_and(is_sign) || !text.get(start).is_some_and(is_sign) {
        return None;
    }
    let run: String = text[start..].iter().take_while(|sign| is_sign(sign)).collect();
    let end = start + run.len();
    let is_glued =
        before.is_some_and(char::is_alphanumeric) || text.get(end).is_some_and(|sign| sign.is_alphanumeric());
    let rest: String = text[end..].iter().take(13).collect();
    let is_named = rest.starts_with(".ipv6-literal") || rest.starts_with(".ip6.arpa");
    let like = |sign: char, double: &str| {
        let groups: Vec<&str> = run.split(sign).filter(|group| !group.is_empty()).collect();
        let fits = groups.iter().all(|group| group.len() <= 4);
        let is_long = groups.iter().any(|group| group.len() >= 3);
        let is_double = run.contains(double);
        let is_edge = run.starts_with(double) || run.ends_with(double);
        // Une adresse MAC et une heure n'ont que des groupes de deux signes.
        fits && (groups.len() >= 3 && (is_double || sign == ':' && is_long)
            || sign == ':' && is_double && !is_glued && !groups.is_empty() && (is_long || is_edge))
    };
    (is_named || like(':', "::") || like('-', "--")).then_some(end)
}
