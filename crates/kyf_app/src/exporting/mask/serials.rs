//! Masquer les numéros de série et d'inventaire.
//!
//! Un numéro ne se remplace que dans son champ, dans les descriptions, dans les notes et dans le nom d'une zone ou d'une relation, entier :
//! ailleurs, le même texte est un nom, un lieu ou un modèle. Il s'y annonce, comme un numéro trop court, ou qui peut être une année. À partir de quatre signes, il s'annonce aussi collé à
//! un autre mot ou à un autre numéro. Un morceau de date, lui, ne dit rien de personne.
//!
//! Un nombre de quatre chiffres est souvent un débit : « débit 1000 Mb/s » le garde, et il s'annonce. À partir de cinq signes, il se remplace
//! même là.

use super::written::Plain;
use super::{
    CODE, LONG, Mask, SHORT, Sight, Sort, Stand, Words, is_digit, is_limit, joined, joined_signs, plain,
    signs,
};
use kyf_model::{Document, one_line};
use std::collections::HashMap;
use std::ops::Range;

/// Les unités qui suivent un nombre, sans majuscules. « To », « VA », « M » et les autres lettres seules n'y sont pas : ce sont aussi des
/// mots, et le numéro resterait.
const UNITS: [&str; 34] = [
    "%", "b/s", "base-sx", "base-t", "base-x", "bit", "bits", "bps", "gb", "gbe", "gbit", "gbits", "gbps",
    "ghz", "gio", "go", "hz", "kb", "kbit", "kbits", "kbps", "khz", "ko", "kw", "mb", "mbit", "mbits",
    "mbps", "mhz", "mio", "mm", "mo", "octets", "tb",
];
/// Les mots qui précèdent une mesure, et ceux que l'on peut lire entre les deux.
const MEASURES: [&str; 9] = [
    "bandwidth",
    "debit",
    "distance",
    "longueur",
    "mtu",
    "passante",
    "puissance",
    "speed",
    "vitesse",
];
const BETWEEN: [&str; 5] = ["a", "de", "est", "max", "maximum"];
/// Jusqu'où ils se cherchent, en signes.
const NEAR: usize = 40;

/// Ce que l'on fait des numéros dans un texte.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reading {
    /// Ils se remplacent : c'est une description, une note, ou le nom d'une zone ou d'une relation.
    Replaced,
    /// Ils s'annoncent.
    #[default]
    Told,
    /// Pareil, sauf une date ou une année seule : c'est une fin de garantie.
    Dated,
}

/// Les numéros du schéma.
pub(super) struct Serials {
    /// Le remplaçant de chacun, tel qu'il se compare.
    stands: HashMap<String, Stand>,
    /// Ceux qui se remplacent, écrits ainsi, puis sans ce qui sépare leurs morceaux.
    exact: Words<Stand>,
    loose: Words<Stand>,
    /// Ceux qui s'annoncent, sans séparateur, puis les plus longs : eux se reconnaissent au milieu d'un mot. Ceux de quatre signes aussi,
    /// mais d'un seul tenant : « 10.20 » n'est pas « 1020 ».
    told: Words<()>,
    /// Les mêmes, écrits comme dans leur champ : « 01/02/27 » ne se lit pas sans ses barres.
    written: Words<()>,
    tight: Words<()>,
    long: Words<()>,
    pub(super) reading: Reading,
}

impl Serials {
    /// Le remplaçant de ce champ. `None` : il est vide.
    pub(super) fn stand(&self, text: &str) -> Option<Stand> {
        self.stands.get(&plain(text)).copied()
    }

    /// Le numéro à remplacer qui commence là, entier, et où il finit.
    pub(super) fn word_at(&self, text: &[char], at: usize) -> Option<(Stand, usize)> {
        if self.reading != Reading::Replaced || !is_limit(text, at) {
            return None;
        }
        let ends = |end: usize| is_whole(text, at, end) && !is_measure(text, at, end);
        let exact = self.exact.longest(signs(text, at), ends);
        let loose = self.loose.longest(joined_signs(text, at), ends);
        match (exact, loose) {
            (Some(exact), Some(loose)) if loose.1 > exact.1 => Some(loose),
            (exact, loose) => exact.or(loose),
        }
    }

    /// Ceux qui se lisent encore dans cette partie d'un texte.
    pub(super) fn rests(&self, text: &[char], range: &Range<usize>) -> Vec<(Sort, Range<usize>)> {
        let mut all = Vec::new();
        let dates = dates(text);
        let is_in_date = |own: &Range<usize>| {
            let holds = |date: &Range<usize>| date.start <= own.start && own.end <= date.end;
            // Un numéro qui s'écrit comme cette date, lui, s'annonce, sauf là où l'on attend une date.
            dates
                .iter()
                .any(|date| holds(date) && (date != own || self.reading == Reading::Dated))
        };
        let text = &text[..range.end];
        let mut at = range.start;
        while at < range.end {
            let whole = is_limit(text, at)
                .then(|| {
                    self.told
                        .longest(joined_signs(text, at), |end| is_whole(text, at, end))
                })
                .flatten();
            let written = is_limit(text, at)
                .then(|| {
                    self.written
                        .longest(signs(text, at), |end| is_whole(text, at, end))
                })
                .flatten();
            // « 12345 » n'est pas dans « 123456 ».
            let is_cut = |end: usize| is_digit(text, end.checked_sub(1)) && is_digit(text, Some(end));
            let inside = (!is_cut(at))
                .then(|| self.long.longest(joined_signs(text, at), |end| !is_cut(end)))
                .flatten();
            let tight = (!is_cut(at))
                .then(|| self.tight.longest(signs(text, at), |end| !is_cut(end)))
                .flatten();
            match whole.max(written).max(inside).max(tight).map(|((), end)| at..end) {
                Some(own) if !is_in_date(&own) => {
                    at = own.end;
                    all.push((Sort::Number, own));
                }
                _ => at += 1,
            }
        }
        all
    }
}

impl Mask {
    /// Masque aussi les numéros de ce schéma, ceux des membres d'une pile compris. Un numéro qui est aussi un nom ou une adresse que l'on
    /// masque garde leur remplaçant : un même texte n'en a qu'un.
    #[must_use]
    pub fn with_numbers(mut self, document: &Document) -> Self {
        let (mut stands, mut last) = (HashMap::new(), 0);
        let (mut exact, mut loose, mut told) = (Vec::new(), Vec::new(), Vec::new());
        let (mut tight, mut long, mut written) = (Vec::new(), Vec::new(), Vec::new());
        for text in numbers(document) {
            let own = plain(text);
            if own.is_empty() || stands.contains_key(&own) {
                continue;
            }
            let stand = self.stand_of(&own).unwrap_or_else(|| {
                last += 1;
                Stand::Number(last)
            });
            let key = joined(&own);
            let (size, is_number) = (key.chars().count(), key.chars().all(|sign| sign.is_ascii_digit()));
            let has_digit = key.chars().any(|sign| sign.is_ascii_digit());
            let signs: Vec<char> = key.chars().collect();
            if has_digit && size >= CODE && !is_date(&own) {
                exact.push((own.chars().collect(), stand));
                // « 1009-91 » n'est pas « 10.0.99.1 ».
                if !is_number {
                    loose.push((signs.clone(), stand));
                }
            }
            // Deux chiffres se lisent partout.
            if size >= if is_number { CODE } else { SHORT } && !self.common.contains(&own) {
                if has_digit && size >= LONG {
                    long.push((signs.clone(), ()));
                } else if has_digit && size >= CODE {
                    tight.push((signs.clone(), ()));
                }
                told.push((signs, ()));
                written.push((own.chars().collect(), ()));
            }
            stands.insert(own, stand);
        }
        self.serials = Some(Serials {
            stands,
            exact: Words::new(exact),
            loose: Words::new(loose),
            told: Words::new(told),
            written: Words::new(written),
            tight: Words::new(tight),
            long: Words::new(long),
            reading: Reading::default(),
        });
        self
    }

    /// Dit ce que l'on fait des numéros dans les textes qui suivent.
    pub fn reads(&mut self, reading: Reading) {
        if let Some(own) = &mut self.serials {
            own.reading = reading;
        }
    }

    /// Le temps de lire une description, une note ou le nom d'une zone.
    pub fn replacing<T>(&mut self, read: impl FnOnce(&mut Self) -> T) -> T {
        self.reads(Reading::Replaced);
        let own = read(self);
        self.reads(Reading::Told);
        own
    }

    /// Le remplaçant de ce texte s'il est un nom ou une adresse que l'on masque.
    fn stand_of(&mut self, own: &str) -> Option<Stand> {
        if let Some(rank) = self.names.get(own) {
            return Some(Stand::Device(*rank));
        }
        if let Some(rank) = self.fields.get(own) {
            return Some(Stand::Address(*rank));
        }
        let signs = Plain::new(&one_line(own)).signs;
        let count = signs.len();
        let (stand, end, _) = self.found_at(&Sight::bare(signs), 0)?;
        (end == count).then_some(stand)
    }
}

/// Tous les numéros, dans l'ordre du schéma.
pub fn numbers(document: &Document) -> impl Iterator<Item = &str> {
    let details = document
        .devices()
        .iter()
        .filter_map(|device| device.details.as_deref());
    details.flat_map(|own| {
        let members = own.members.iter().map(|one| &*one.serial);
        let all = [&*own.serial, &*own.asset_tag].into_iter().chain(members);
        all.filter(|text| !text.trim().is_empty())
    })
}

/// Vrai si ce qui va de `at` à `end` est un mot entier. Un nombre collé à un autre par un signe n'en est qu'un bout : « 2028 » dans
/// « 31/12/2028 ».
fn is_whole(text: &[char], at: usize, end: usize) -> bool {
    let is_number = !text[at..end].iter().any(|sign| sign.is_alphabetic());
    let is_joint = |at: Option<usize>| {
        let sign = at.and_then(|at| text.get(at));
        sign.is_some_and(|sign| matches!(sign, '.' | ',' | ':' | '/' | '-'))
    };
    let before = is_joint(at.checked_sub(1)) && is_digit(text, at.checked_sub(2));
    let after = is_joint(Some(end)) && is_digit(text, Some(end + 1));
    is_limit(text, end) && !(is_number && (before || after))
}

/// Vrai si ces quatre chiffres sont un débit ou une autre mesure : « 1000 Mb/s », « débit : 1000 ».
fn is_measure(text: &[char], at: usize, end: usize) -> bool {
    if end - at >= LONG || !text[at..end].iter().all(char::is_ascii_digit) {
        return false;
    }
    let rest = text[end..].iter().skip_while(|sign| sign.is_whitespace());
    let rest: String = rest.take(8).collect();
    let is_unit = |unit: &&str| {
        let rest = rest.strip_prefix(*unit);
        rest.is_some_and(|rest| {
            !rest.starts_with(|sign: char| sign.is_alphanumeric() || matches!(sign, '\'' | '’' | '-'))
        })
    };
    if UNITS.iter().any(is_unit) {
        return true;
    }
    // « Problème de débit, 1000 redémarré » parle bien de l'équipement : seuls des espaces, « : » et « = » les séparent.
    let before: String = text[at.saturating_sub(NEAR)..at].iter().collect();
    let mut before = &*before;
    loop {
        before = before.trim_end_matches(|sign: char| sign.is_whitespace() || matches!(sign, ':' | '='));
        let word = before
            .rsplit(|sign: char| !sign.is_alphanumeric())
            .next()
            .unwrap_or_default();
        if !BETWEEN.contains(&word) {
            return MEASURES.contains(&word);
        }
        before = &before[..before.len() - word.len()];
    }
}

/// Les dates et les années de ce texte : « 31/12/2028 », « 2028 ».
fn dates(text: &[char]) -> Vec<Range<usize>> {
    let mut all = Vec::new();
    let mut at = 0;
    while at < text.len() {
        if !text[at].is_ascii_digit() {
            at += 1;
            continue;
        }
        let is_part = |sign: &&char| sign.is_ascii_digit() || matches!(sign, '/' | '-' | '.');
        let end = at + text[at..].iter().take_while(is_part).count();
        let own: String = text[at..end].iter().collect();
        // La fin d'une phrase n'est pas de la date.
        let own = own.trim_end_matches(['/', '-', '.']);
        if is_date(own) && is_limit(text, at) && is_limit(text, at + own.len()) {
            all.push(at..at + own.len());
        }
        at = end;
    }
    all
}

/// Vrai si ce numéro s'écrit comme une année ou comme une date : « 2028 », « 31/12/2028 », « 2028-12 ».
fn is_date(own: &str) -> bool {
    let parts: Vec<&str> = own.split(['/', '-', '.']).collect();
    let is_year = |part: &str| part.len() == 4 && (part.starts_with("19") || part.starts_with("20"));
    let is_number = |part: &str| !part.is_empty() && part.bytes().all(|sign| sign.is_ascii_digit());
    let years = parts.iter().filter(|part| is_year(part)).count();
    // Rien d'autre qu'une année n'a plus de deux chiffres : « 4521/2028 » n'est pas une date.
    let is_part = |part: &&str| is_number(part) && (part.len() <= 2 || is_year(part));
    parts.iter().all(is_part) && (years == 1 && parts.len() <= 3 || years == 0 && parts.len() == 3)
}
