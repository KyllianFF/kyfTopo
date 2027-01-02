//! Les adresses que l'on lit dans un texte, seules, en suite, en liste ou en bloc.
//!
//! Les écritures d'une adresse sont celles du masque des exports. Ce qui la suit se lit ici, sur la même ligne :
//! - une suite : « 10.0.10.1 - 10.0.10.10 », « 10.0.10.1 à 10 », « 10.0.10.1..10 », « 10.0.10.[1-10] » ;
//! - une liste : « 10.0.10.1, .2 », « 10.0.10.1,2 », « 10.0.10.1/10.0.10.2 » ;
//! - un bloc : « 10.0.10.128/25 ». « 10.0.10.1/24 » n'est qu'une adresse.
//!
//! Un mot ou un signe que l'on ne connaît pas ne fait rien deviner : on ne retient que ce qui est écrit. Un bloc ne commence ni ne finit une
//! suite : « 10.0.10.0/24 - 10.0.20.0/24 » est plutôt un lien.

use super::Subnet;
use super::subnet::{Key, address, key};
use crate::exporting::mask::{after_dot, byte_at, folded, four_at, joined_at, six_at};
use std::net::{IpAddr, Ipv4Addr};

/// Au-delà, deux adresses jointes sont plutôt les deux bouts d'un lien.
const LONGEST: u128 = 1024;

/// Les unités : « 10.0.10.5 - 250 Go » ne va pas jusqu'à 10.0.10.250. Rien d'autre n'arrête une suite : dans le doute, c'en est une.
/// Manquent ici les ambiguës, et « °C », « % » et « € » : voir [`is_unit`].
const UNITS: [&str; 29] = [
    "ko", "mo", "go", "kb", "mb", "gb", "tb", "kbit", "mbit", "gbit", "kbits", "mbits", "gbits", "kbps",
    "mbps", "gbps", "w", "kw", "v", "m", "cm", "km", "hz", "khz", "mhz", "ghz", "ms", "db", "dbm",
];

/// Ce que devient « To », l'unité : en minuscules, rien ne la distinguerait de « to ».
const TERA: char = '\u{e000}';

/// Ce que devient « à », « to » ou « … » : un signe qu'aucune adresse n'emploie.
const UP_TO: char = '…';

/// Ce qui se lit dans un texte.
#[derive(Default)]
pub(super) struct Spans {
    /// La première et la dernière de chaque suite ; deux fois la même pour une adresse seule.
    pub all: Vec<(Key, Key)>,
    /// Celles qui sont trop longues, ou d'un réseau à l'autre : des suites seulement si leurs deux bouts ont la même plage. Sinon, ce sont
    /// ceux d'un lien. Ils sont aussi dans `all`.
    pub far: Vec<(Key, Key)>,
    /// Les blocs. Leur première adresse est aussi dans `all`.
    pub blocks: Vec<Subnet>,
}

/// Une adresse entière, et où elle finit, sans son masque.
struct One {
    address: IpAddr,
    end: usize,
    /// Vrai pour « 10-0-10-1 » : un nombre de plus n'y dirait rien de sûr.
    is_joined: bool,
}

/// Tout ce qui se lit dans ce texte, même douteux : mieux vaut lire une adresse de trop.
pub(super) fn read_all(text: &str) -> Spans {
    let mut found = Spans::default();
    // Une longue note se lit ligne par ligne : presque aucune n'en a.
    for line in text.lines().filter(|line| may_have_one(line)) {
        on_line(&signs(line), &mut found);
    }
    found
}

/// Faux s'il n'a pas quatre nombres, ni deux fois deux points : c'est le cas de presque tous les noms.
fn may_have_one(text: &str) -> bool {
    let (mut numbers, mut colons, mut is_inside) = (0, 0, false);
    for sign in text.chars() {
        let is_digit = sign.is_numeric();
        numbers += usize::from(is_digit && !is_inside);
        colons += usize::from(matches!(sign, ':' | '\u{ff1a}' | '\u{2236}'));
        is_inside = is_digit;
    }
    numbers >= 4 || colons >= 2
}

/// La ligne telle qu'elle se compare. Toutes les espaces n'en font qu'une, « à » ou « to » devant un nombre sont [`UP_TO`], et « To » est
/// [`TERA`].
fn signs(line: &str) -> Vec<char> {
    let mut text: Vec<char> = Vec::with_capacity(line.len());
    let mut before = ' ';
    for sign in line.chars() {
        let last = std::mem::replace(&mut before, sign);
        match sign {
            'o' if last == 'T' => {
                text.pop();
                text.push(TERA);
            }
            _ if sign.is_whitespace() => text.push(' '),
            _ if sign.is_ascii() => text.push(sign.to_ascii_lowercase()),
            // Ces signes ne se voient pas, et viennent d'un copier-coller.
            '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}' => {}
            'à' | 'À' | '…' | '‥' => text.push(UP_TO),
            // « à » en deux signes.
            '\u{300}' if text.last() == Some(&'a') => {
                text.pop();
                text.push(UP_TO);
            }
            _ => text.extend(folded(sign.encode_utf8(&mut [0; 4])).0),
        }
    }
    for at in 1..text.len() {
        let size = match &text[at..] {
            ['t', 'o', ..] => 2,
            [TERA, ..] => 1,
            _ => continue,
        };
        let is_edge = |sign: char| sign.is_ascii_hexdigit() || matches!(sign, ' ' | ']');
        if is_edge(text[at - 1]) && is_number(&text[skip_spaces(&text, at + size)..]) {
            text[at..at + size].fill(UP_TO);
        }
    }
    text
}

/// Vrai si un nombre ou une adresse commence là : « 20 », « .20 », « [1-5] », « fe80::5 ».
fn is_number(rest: &[char]) -> bool {
    let is_start = |sign: &char| sign.is_ascii_digit() || matches!(sign, '.' | ':' | '[');
    rest.first().is_some_and(is_start)
        || rest
            .iter()
            .take_while(|sign| **sign != ' ')
            .any(|sign| *sign == ':')
}

fn on_line(text: &[char], found: &mut Spans) {
    let mut at = 0;
    while at < text.len() {
        let may_start = text[at].is_ascii_hexdigit() || text[at] == ':';
        let Some(one) = may_start.then(|| one_at(text, at)).flatten() else {
            at = may_start
                .then(|| ending_at(text, at, found))
                .flatten()
                .unwrap_or(at + 1);
            continue;
        };
        // « 2001:db8::[1-5] » : ce qui précède le crochet n'est pas une adresse de plus.
        if text[one.end - 1] == ':'
            && let Some(own) = bracket(text, one.end, one.address, found)
        {
            at = follow(text, own, false, found);
            continue;
        }
        let (prefix, end) = mask_at(text, one.end);
        let block = block(one.address, prefix);
        found.all.push((key(one.address), key(one.address)));
        found.blocks.extend(block);
        let last = if one.is_joined {
            whole_range(text, &one, end, found).unwrap_or(end)
        } else {
            follow(text, (one.address, end), block.is_some(), found)
        };
        // « 1.10.0.10.1 » : rien ne dit où elle commence.
        let goes_on = after_dot(text, end).is_some_and(|at| byte_at(text, at).is_some());
        at = if goes_on { at + 1 } else { last.max(at + 1) };
    }
}

/// L'adresse entière écrite à partir de ce signe, dans n'importe quelle écriture.
fn one_at(text: &[char], at: usize) -> Option<One> {
    let before = at.checked_sub(1).and_then(|at| text.get(at)).copied();
    let whole = |address, end| One {
        address,
        end,
        is_joined: false,
    };
    if let Some((address, end)) = six_at(text, at, before) {
        return Some(whole(address, end));
    }
    if before.is_some_and(|sign| sign.is_ascii_digit()) {
        return None;
    }
    if let Some((address, end)) = four_at(text, at) {
        return Some(whole(address.into(), end));
    }
    let (address, end, _) = joined_at(text, at)?;
    Some(One {
        address: address.into(),
        end,
        is_joined: true,
    })
}

/// « 10.0.10.[1-5] », où l'adresse n'est jamais entière. Rend où elle finit.
fn ending_at(text: &[char], start: usize, found: &mut Spans) -> Option<usize> {
    if start > 0 && text[start - 1].is_ascii_digit() {
        return None;
    }
    let (mut parts, mut at) = ([0_u8; 4], start);
    for part in &mut parts[..3] {
        (*part, at) = byte_at(text, at)?;
        at = after_dot(text, at)?;
    }
    let (last, end) = bracket(text, at, Ipv4Addr::from(parts).into(), found)?;
    Some(follow(text, (last, end), false, found))
}

/// Le masque qui suit une adresse, même après une espace, et où il finit. Un masque à points peut se passer de barre.
fn mask_at(text: &[char], end: usize) -> (Option<u32>, usize) {
    let mut at = end + usize::from(text.get(end) == Some(&' '));
    let has_bar = text.get(at) == Some(&'/');
    if has_bar {
        at += 1;
        at += usize::from(text.get(at) == Some(&' '));
    }
    if let Some((mask, last)) = four_at(text, at) {
        // « 10.0.10.1/10.0.10.2 » : la seconde est une adresse comme une autre.
        let bits = u32::from(mask);
        let is_mask = mask.octets()[0] == 255 && bits.leading_ones() + bits.trailing_zeros() >= 32;
        return if is_mask {
            (Some(bits.leading_ones()), last)
        } else {
            (None, end)
        };
    }
    let digits = text.get(at..).unwrap_or_default().iter();
    let last = at + digits.take_while(|sign| sign.is_ascii_digit()).count();
    let is_whole = !text
        .get(last)
        .is_some_and(|sign| sign.is_alphanumeric() || *sign == ':');
    if has_bar && (1..=3).contains(&(last - at)) && is_whole {
        let digits: String = text[at..last].iter().collect();
        (digits.parse().ok(), last)
    } else {
        (None, end)
    }
}

/// Le bloc que disent cette adresse et ce masque. « 10.0.10.1/24 » est une machine, un `/31` n'a pas d'adresse de réseau, et « 0.0.0.0/0 »
/// dit « partout ».
fn block(address: IpAddr, prefix: Option<u32>) -> Option<Subnet> {
    let own = Subnet::of(address, prefix.filter(|prefix| *prefix > 0)?)?;
    let (first, last) = own.ends();
    (first == key(address) && last.1 - first.1 > 1).then_some(own)
}

/// Après une adresse, les suites et les listes qui s'y accrochent, jusqu'à ce que l'on ne comprenne plus. Rend où cela finit.
fn follow(
    text: &[char],
    (mut last, mut end): (IpAddr, usize),
    mut is_block: bool,
    found: &mut Spans,
) -> usize {
    loop {
        let to = range_sign(text, end)
            .filter(|_| !is_block)
            .and_then(|at| target(text, at, last));
        let next = if let Some((to, next)) = to {
            add(last, to, found);
            Some((to, next))
        } else {
            listed(text, end, (last, is_block), found)
        };
        let Some((own, next)) = next else { return end };
        (last, end, is_block) = (own, next, false);
    }
}

/// « 10-0-10-1 à 10-0-10-5 » : deux adresses entières, et rien d'autre.
fn whole_range(text: &[char], one: &One, end: usize, found: &mut Spans) -> Option<usize> {
    let to = one_at(text, range_sign(text, end)?)?;
    (to.address.is_ipv6() == one.address.is_ipv6()).then(|| add(one.address, to.address, found))?;
    Some(mask_at(text, to.end).1)
}

/// Dans un sens ou dans l'autre : « 10.0.10.9 - 10.0.10.1 » est la même suite. Trop longue, ou d'un réseau à l'autre, « 10.0.10.1 -
/// 10.0.20.1 » est plutôt un lien : on en retient les deux bouts, et c'est une plage du schéma qui dira si c'en est une.
fn add(one: IpAddr, other: IpAddr, found: &mut Spans) {
    let is_near = network(one) == network(other);
    let (one, other) = (key(one), key(other));
    let (first, last) = (one.min(other), one.max(other));
    if is_near && last.1 - first.1 < LONGEST {
        found.all.push((first, last));
    } else {
        found.all.extend([(first, first), (last, last)]);
        found.far.push((first, last));
    }
}

/// Ce que deux adresses ont en commun si une suite peut aller de l'une à l'autre : leur réseau privé, ou d'être publiques ; en IPv6, leur
/// `/64`.
fn network(address: IpAddr) -> (bool, u128) {
    match address {
        IpAddr::V4(own) => {
            let private = match own.octets() {
                [10, ..] => 1,
                [172, 16..=31, ..] => 2,
                [192, 168, ..] => 3,
                _ => 0,
            };
            (false, private)
        }
        IpAddr::V6(own) => (true, own.to_bits() >> 64),
    }
}

fn skip_spaces(text: &[char], at: usize) -> usize {
    let rest = text.get(at..).unwrap_or_default().iter();
    at + rest.take_while(|sign| **sign == ' ').count()
}

/// Ce qui suit « - », « à », « au », « to », « .. » ou « … », espaces ou non.
fn range_sign(text: &[char], end: usize) -> Option<usize> {
    let at = skip_spaces(text, end);
    let rest = text.get(at..)?;
    let run = |own: char| rest.iter().take_while(|sign| **sign == own).count();
    let size = match rest {
        ['-', ..] => run('-'),
        ['.', '.', ..] => run('.'),
        [UP_TO, ..] => run(UP_TO),
        ['a', ' ', ..] if at > end => 1,
        ['a', 'u', ' ', ..] if at > end => 2,
        _ => return None,
    };
    Some(skip_spaces(text, at + size))
}

/// Le bout d'une suite : une adresse entière, ou ce qui change depuis celle-ci.
fn target(text: &[char], at: usize, from: IpAddr) -> Option<(IpAddr, usize)> {
    // « 2001:db8::1 - ::20 » : le même réseau, pas l'adresse `::20`.
    let ending = || {
        let (own, end) = part_at(text, at, from)?;
        Some((own, mask_at(text, end).1))
    };
    if text.get(at) == Some(&':')
        && let Some(own) = ending()
    {
        return Some(own);
    }
    let Some(one) = one_at(text, at).filter(|one| !one.is_joined) else {
        return ending();
    };
    let (prefix, end) = mask_at(text, one.end);
    let is_same = one.address.is_ipv6() == from.is_ipv6();
    (is_same && block(one.address, prefix).is_none()).then_some((one.address, end))
}

/// La fin d'une adresse, celle de `from` pour le reste : « 20 », « .20 », et « ::20 » en IPv6. Un nombre suivi d'une unité compte autre
/// chose ; suivi d'un autre mot, « 10.0.10.100 à 150 réservées », c'est bien une fin.
fn part_at(text: &[char], at: usize, from: IpAddr) -> Option<(IpAddr, usize)> {
    // « 2.5 GHz »
    let is_cut = |end: usize| matches!(text.get(end..), Some(['.', next, ..]) if next.is_ascii_digit());
    match from {
        IpAddr::V4(own) => {
            let is_dotted = text.get(at) == Some(&'.');
            let at = at + usize::from(is_dotted);
            let (last, end) = byte_at(text, at)?;
            let [a, b, c, _] = own.octets();
            (!is_cut(end) && (is_dotted || !is_unit(text, end)))
                .then(|| (Ipv4Addr::new(a, b, c, last).into(), end))
        }
        IpAddr::V6(_) => {
            let rest = text.get(at..)?;
            let start = at + rest.iter().take(2).take_while(|sign| **sign == ':').count();
            let run = |is_own: fn(&char) -> bool| {
                start + text[start..].iter().take_while(|sign| is_own(sign)).count()
            };
            let mut end = run(char::is_ascii_hexdigit);
            // « 20DHCP », « 5cm » : le « D » et le « c » sont à ce qui suit.
            if text.get(end).is_some_and(|sign| sign.is_alphanumeric()) {
                end = run(char::is_ascii_digit);
            }
            // Une autre adresse qui commence.
            if matches!(text.get(end..), Some([':', next, ..]) if *next == ':' || next.is_ascii_hexdigit()) {
                return None;
            }
            let digits: String = text[start..end].iter().collect();
            // « de » est aussi un nombre ; après une espace, c'est un mot.
            let is_apart = at.checked_sub(1).is_some_and(|at| text[at] == ' ');
            let is_word = is_apart && !digits.contains(|sign: char| sign.is_ascii_digit());
            let is_other = start == at && (is_word || is_unit(text, end));
            let last = u16::from_str_radix(&digits, 16)
                .ok()
                .filter(|_| !is_other && !is_cut(end))?;
            let (is_six, bits) = key(from);
            Some((address((is_six, bits >> 16 << 16 | u128::from(last))), end))
        }
    }
}

/// Vrai si une unité suit ce nombre, avec ou sans espace.
fn is_unit(text: &[char], end: usize) -> bool {
    let rest = text.get(skip_spaces(text, end)..).unwrap_or_default();
    if matches!(rest, ['%' | '€', ..] | ['°', 'c', ..]) {
        return true;
    }
    let word = rest
        .iter()
        .take_while(|sign| sign.is_alphanumeric() || **sign == TERA);
    let word: String = word.collect();
    let after = rest.get(word.chars().count()..).unwrap_or_default();
    let next = after.iter().find(|sign| **sign != ' ');
    let is_last = !next.is_some_and(|sign| sign.is_alphanumeric() || matches!(sign, '.' | ':' | '['));
    match word.as_str() {
        // « 16 A », mais « 1 a 20 » et « 20 A réserver ».
        "a" | "to" => is_last,
        // « 20 M. Dupont »
        "m" | "v" | "w" if after.first() == Some(&'.') => after.len() == 1,
        word => word.chars().eq([TERA]) || UNITS.contains(&word),
    }
}

/// Une adresse de plus dans une liste : « , .2 », « ,2 », « / .2 », « .[1-5] ». Après un bloc, un nombre seul n'en est pas une :
/// « 10.0.10.0/24, 20 postes ». Rend la dernière, et où elle finit.
fn listed(
    text: &[char],
    end: usize,
    (last, is_block): (IpAddr, bool),
    found: &mut Spans,
) -> Option<(IpAddr, usize)> {
    let at = skip_spaces(text, end);
    let rest = text.get(at..)?;
    let (after, may_be_bare) = match rest {
        [',' | ';' | '&' | '+', ..] => (at + 1, !is_block),
        ['/', ..] => (at + 1, false),
        ['e', 't', ' ', ..] if at > end => (at + 2, !is_block),
        // « 10.0.10.1.2 » n'est pas une liste, « 10.0.10.1 .2 » en est une.
        ['.', next, ..] if at > end || *next == '[' => (at, false),
        _ => return None,
    };
    let at = skip_spaces(text, after);
    let is_dotted = text.get(at) == Some(&'.');
    if is_dotted && let Some(own) = bracket(text, at + 1, last, found) {
        return Some(own);
    }
    let is_whole = one_at(text, at).is_some_and(|one| !one.is_joined);
    let is_short = text.get(at) == Some(&':') && last.is_ipv6();
    if is_whole && !is_short || !(is_dotted || is_short || may_be_bare) {
        return None;
    }
    let (own, end) = part_at(text, at, last)?;
    let (prefix, end) = mask_at(text, end);
    found.all.push((key(own), key(own)));
    found.blocks.extend(block(own, prefix));
    Some((own, end))
}

/// « [1-5] », « {1,2,8..10} » : les fins possibles d'une adresse. Rend la dernière, et où le crochet se ferme.
fn bracket(text: &[char], at: usize, from: IpAddr, found: &mut Spans) -> Option<(IpAddr, usize)> {
    let close = match text.get(at)? {
        '[' => ']',
        '{' => '}',
        '(' => ')',
        _ => return None,
    };
    let (mut at, mut all) = (skip_spaces(text, at + 1), Vec::new());
    loop {
        let one = part_at(text, at, from)?;
        let to = range_sign(text, one.1).and_then(|at| part_at(text, at, from));
        let (last, end) = to.unwrap_or(one);
        all.push((one.0, last));
        let end = skip_spaces(text, end);
        match text.get(end)? {
            sign if *sign == close => {
                all.into_iter().for_each(|(one, last)| add(one, last, found));
                return Some((last, end + 1));
            }
            ',' | ';' => at = skip_spaces(text, end + 1),
            _ => return None,
        }
    }
}
