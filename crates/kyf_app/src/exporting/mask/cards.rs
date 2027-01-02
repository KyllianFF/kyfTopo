//! Les adresses matérielles d'un texte déjà ramené à ses signes simples, dans toutes leurs écritures : « 02:00:5e:10:00:01 »,
//! « 0200.5e10.0001 », « 02005e-100001 », « 02005e100001 ».
//!
//! Séparée en paires ou en groupes de quatre, elle se reconnaît à sa forme. D'un seul tenant, ou en deux moitiés, ce peut être un mot, une
//! date ou un numéro de client : elle doit mêler lettres et chiffres, commencer comme celles d'un fabricant courant, avoir « MAC » ou un
//! autre indice près d'elle, ou être l'une de celles du schéma. Douze chiffres que rien de cela ne désigne restent donc lisibles : c'est le seul doute qui ne se masque pas.

use super::hints::Hints;
use super::written::{address_at, four_at};
use super::{GAP, broken};

/// Une adresse a six paires de chiffres, ou davantage : huit pour une baie de stockage.
const PAIRS: usize = 6;
/// Ses groupes de quatre.
const QUADS: usize = 3;
/// La plus longue d'un seul tenant : huit paires.
const LONGEST: usize = 16;
/// Comment commencent celles qui n'ont que des chiffres : presque tous les fabricants, puis les machines virtuelles de QEMU. Une date ou un
/// numéro de téléphone avec son pays ne commencent pas ainsi.
const STARTS: [&str; 2] = ["0", "525400"];
/// Des mots qui n'ont que des lettres de « a » à « f », et qu'un nombre peut suivre : « Façade-202701 ».
pub(super) const WORDS: [&str; 7] = ["accede", "bebe", "cafe", "decade", "efface", "facade", "face"];

/// Un endroit où une adresse peut commencer.
pub(super) struct Start {
    /// Son premier chiffre, après « 0x » s'il y est.
    pub(super) at: usize,
    /// Le début des signes hexadécimaux où elle est prise.
    head: usize,
    before: Option<char>,
    /// Un indice ou « 0x » l'annonce.
    pub(super) is_told: bool,
    /// Un chiffre juste après un mot : « SW02… », « Core02… ».
    is_seam: bool,
}

impl Start {
    pub(super) fn of(text: &[char], hints: &Hints, start: usize) -> Self {
        let gap = text[..start].iter().rev();
        let gap = gap.take_while(|sign| !sign.is_alphanumeric()).count();
        let is_named = text[..start - gap].ends_with(&['m', 'a', 'c'])
            && (gap == 0 || gap <= GAP && hints.has(&(start..start + 1)));
        let is_free = !text[..start].last().is_some_and(|sign| sign.is_alphanumeric());
        let has_mark = text[start..].starts_with(&['0', 'x']) && (is_free || is_named);
        let at = if has_mark { start + 2 } else { start };
        let before = text[..at].last().copied();
        let head = at - hex(text[..at].iter().rev());
        let is_digit = text.get(at).is_some_and(char::is_ascii_digit);
        Self {
            at,
            head,
            before,
            is_told: has_mark || is_named || hints.has(&(at..at + 1)),
            is_seam: is_digit
                && before.is_some_and(char::is_alphabetic)
                && text[head..at].iter().all(|sign| sign.is_alphabetic()),
        }
    }

    /// Vrai si une lettre ou un chiffre la touche, sans que rien ne dise où elle commence.
    pub(super) fn is_glued(&self) -> bool {
        self.before.is_some_and(char::is_alphanumeric) && !self.is_told && !self.is_seam
    }

    /// Vrai si elle est au milieu d'autres signes hexadécimaux.
    pub(super) fn is_inside(&self) -> bool {
        self.is_glued() && self.head < self.at
    }

    /// Vrai si c'est la fin d'un mot, et qu'une espace la suit : le « ac » de « MAC 3c… » n'est pas une paire.
    pub(super) fn ends_word(&self, text: &[char]) -> bool {
        let end = self.at + run(text, self.at);
        let is_word = text[self.at..end].iter().all(|sign| sign.is_alphabetic());
        self.is_glued() && is_word && text.get(end).is_some_and(|sign| sign.is_whitespace())
    }

    /// Vrai si ce qui commence là continue une adresse IPv6 : « 2001:db8: » la précède. Le « face: » d'« Interface: » n'en est pas une.
    pub(super) fn goes_on(&self, text: &[char]) -> bool {
        let Some(rest) = text[..self.head].strip_suffix(&[':']) else {
            return false;
        };
        let size = hex(rest.iter().rev());
        let is_word = rest[..rest.len() - size]
            .last()
            .is_some_and(|sign| sign.is_alphanumeric());
        (1..=4).contains(&size) && !is_word && !self.is_told
    }
}

/// Combien de ces signes, d'affilée, sont des chiffres hexadécimaux.
pub(super) fn hex<'a>(signs: impl Iterator<Item = &'a char>) -> usize {
    signs.take_while(|sign| sign.is_ascii_hexdigit()).count()
}

/// La même chose à partir de là. Au-delà de la plus longue adresse, le compte ne dit plus rien.
pub(super) fn run(text: &[char], at: usize) -> usize {
    hex(text.get(at..).unwrap_or_default().iter().take(LONGEST + 1))
}

/// La même adresse se compare ainsi, quelle que soit son écriture : ses chiffres seuls, avec les zéros que macOS n'écrit pas.
pub(super) fn key(card: &[char]) -> String {
    let card = card.strip_prefix(&['0', 'x']).unwrap_or(card);
    let mut out = String::new();
    for part in card.split(|sign| !sign.is_ascii_hexdigit()) {
        if part.len() == 1 {
            out.push('0');
        }
        out.extend(part);
    }
    out
}

/// Celles de ce champ. Il n'est là que pour elles : douze chiffres seuls y sont une adresse.
pub(super) fn all(text: &[char]) -> Vec<String> {
    let (mut all, mut at) = (Vec::new(), 0);
    while at < text.len() {
        let is_whole = |card: &[char]| at == 0 && card.len() == text.len();
        let card = card_end(text, at, &Hints::read(&[]), &is_whole);
        let other = address_at(text, at).filter(|found| found.is_sure);
        let other = other.map(|found| found.end);
        if let Some(end) = card.filter(|end| other.is_none_or(|other| other < *end)) {
            all.push(key(&text[at..end]));
        }
        at = card.max(other).unwrap_or(at + 1);
    }
    all
}

/// La fin de l'adresse matérielle qui commence à ce signe. `is_known` : le schéma a celle-là.
pub(super) fn card_end(
    text: &[char],
    start: usize,
    hints: &Hints,
    is_known: &dyn Fn(&[char]) -> bool,
) -> Option<usize> {
    // Ce qui suit regarde en arrière : seulement là où une adresse peut commencer.
    if !matches!(run(text, start), 1 | 2 | 4 | 6 | 12 | LONGEST) {
        return None;
    }
    whole_end(text, start, hints, is_known).or_else(|| broken::end(text, start, hints, is_known))
}

/// La même chose, pour une adresse écrite d'un seul trait.
fn whole_end(
    text: &[char],
    start: usize,
    hints: &Hints,
    is_known: &dyn Fn(&[char]) -> bool,
) -> Option<usize> {
    let own = Start::of(text, hints, start);
    let size = run(text, own.at);
    let end = own.at + size;
    let mark = text.get(end).copied();
    let mark = mark.filter(|sign| matches!(sign, ':' | '-' | '.' | '_' | ' '));
    match (size, mark) {
        (12 | LONGEST, _) => (!own.is_inside() && is_card(text, &own, end, is_known)).then_some(end),
        (6, Some(_)) => {
            let last = end + 1 + 6;
            let fits = run(text, end + 1) == 6 && !own.is_inside();
            (fits && is_card(text, &own, last, is_known)).then_some(last)
        }
        (4, Some(mark)) => quads_end(text, &own, mark, is_known),
        (1 | 2, Some(mark)) => pairs_end(text, &own, mark).map(|end| broken::longer(text, own.at, end)),
        _ => None,
    }
}

fn pairs_end(text: &[char], own: &Start, mark: char) -> Option<usize> {
    // « 2:0:5e:10:0:1 » : macOS n'écrit pas les zéros.
    let least = if mark == ':' { 1 } else { 2 };
    let (mut count, mut end) = (1, own.at + run(text, own.at));
    if end - own.at < least || own.ends_word(text) || mark == ':' && own.goes_on(text) {
        return None;
    }
    while text.get(end) == Some(&mark) {
        let size = run(text, end + 1);
        let last = end + 1 + size.min(2);
        // « 01eth0 » finit une adresse, « 2027 » non.
        let is_cut = size > 2 && text[last].is_alphabetic();
        if size < least || size > 2 && !is_cut {
            break;
        }
        (count, end) = (count + 1, last);
        if is_cut {
            break;
        }
    }
    // « 3c 5a b4 9f e1 7d 10.0.0.1 » : ce nombre commence une adresse IP.
    if mark == ' ' && count > 1 && end > 2 && four_at(text, end - 2).is_some() {
        (count, end) = (count - 1, end - 3);
    }
    // « Code-02-00… » a une paire de trop : elle est du mot.
    let is_exact = || {
        let has_letter = text[own.at..end].iter().any(|sign| sign.is_alphabetic());
        count == PAIRS && has_letter && !(mark == ':' && own.is_inside())
    };
    (count >= PAIRS && (!own.is_glued() || is_exact())).then_some(end)
}

fn quads_end(text: &[char], own: &Start, mark: char, is_known: &dyn Fn(&[char]) -> bool) -> Option<usize> {
    let (mut count, mut end) = (1, own.at + 4);
    while text.get(end) == Some(&mark) && run(text, end + 1) == 4 {
        (count, end) = (count + 1, end + 5);
    }
    if mark == ' ' && count > QUADS && text.get(end) == Some(&':') && address_at(text, end - 4).is_some() {
        (count, end) = (count - 1, end - 5);
    }
    let is_exact = count == QUADS || count > QUADS && !own.is_glued();
    if !is_exact || own.is_inside() || mark == ':' && own.goes_on(text) {
        return None;
    }
    // Le début d'une adresse IPv6, à prendre en entier : « 2001:0db8:0001:7 », « 2001-0db8-0001--7 ».
    let next = text.get(end + 1);
    if text.get(end) == Some(&mark)
        && (next == Some(&mark) || mark == ':' && (1..=4).contains(&run(text, end + 1)))
    {
        return None;
    }
    let is_apart = !own.before.is_some_and(char::is_alphanumeric)
        && !text.get(end).is_some_and(|sign| sign.is_alphanumeric());
    let is_usual = is_apart && matches!(mark, ':' | '-' | '.');
    (is_usual || is_card(text, own, end, is_known)).then_some(end)
}

/// Vrai si ces chiffres sont ceux d'une adresse plutôt qu'un mot ou un nombre. Dans le doute, oui : on a promis de la cacher.
pub(super) fn is_card(text: &[char], own: &Start, end: usize, is_known: &dyn Fn(&[char]) -> bool) -> bool {
    if own.is_told || is_known(&text[own.at..end]) {
        return true;
    }
    let signs = text[own.at..end].iter();
    let signs: String = signs.filter(|sign| sign.is_alphanumeric()).collect();
    let is_number = |text: &str| text.bytes().all(|sign| sign.is_ascii_digit());
    if is_number(&signs) {
        return STARTS.iter().any(|start| signs.starts_with(start));
    }
    let Some(first) = signs.find(|sign: char| sign.is_ascii_digit()) else {
        return false;
    };
    // Séparée, le mot en est toute la première part : « face99-930894 » n'en a pas.
    let part = text[own.at..end].iter().position(|sign| !sign.is_alphanumeric());
    let words = WORDS
        .iter()
        .filter(|word| part.is_none_or(|part| part == word.len()));
    let mut words = words.filter_map(|word| signs.strip_prefix(word));
    if words.any(is_number) {
        return false;
    }
    // La fin d'un mot puis un nombre, ou un nombre puis le début d'un mot : « Baie12345678901 », « 2027010112Echo ».
    let is_tail = own.is_glued() && first > 0 && is_number(&signs[first..]);
    let is_followed = text.get(end).is_some_and(|sign| sign.is_alphabetic());
    let letters = signs.trim_start_matches(|sign: char| sign.is_ascii_digit());
    let is_start = is_followed && first == 0 && letters.chars().all(char::is_alphabetic);
    !is_tail && !is_start
}
