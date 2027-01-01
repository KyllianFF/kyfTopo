//! Masquer les numéros de série et d'inventaire.
//!
//! Un numéro ne se remplace que dans sa colonne et dans les descriptions, entier : ailleurs, le même texte est un nom, un lieu ou un
//! modèle. Il s'y annonce, comme un numéro trop court, ou qui peut être une année.

use super::written::Plain;
use super::{
    CODE, LONG, Mask, SHORT, Sort, Stand, Words, is_digit, is_limit, joined, joined_signs, plain, signs,
};
use kyf_model::{Document, one_line};
use std::collections::HashMap;
use std::ops::Range;

/// Ce que l'on fait des numéros dans un texte.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reading {
    /// Ils se remplacent : c'est une description.
    Replaced,
    /// Ils s'annoncent.
    #[default]
    Told,
    /// Rien : c'est une date.
    Ignored,
}

/// Les numéros du schéma.
pub(super) struct Serials {
    /// Le remplaçant de chacun, tel qu'il se compare.
    stands: HashMap<String, Stand>,
    /// Ceux qui se remplacent, écrits ainsi, puis sans ce qui sépare leurs morceaux.
    exact: Words<Stand>,
    loose: Words<Stand>,
    /// Ceux qui s'annoncent, sans séparateur, puis les plus longs : eux se reconnaissent au milieu d'un mot.
    told: Words<()>,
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
        let ends = |end: usize| is_whole(text, at, end);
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
        if self.reading == Reading::Ignored {
            return all;
        }
        let text = &text[..range.end];
        let mut at = range.start;
        while at < range.end {
            let whole = is_limit(text, at)
                .then(|| {
                    self.told
                        .longest(joined_signs(text, at), |end| is_whole(text, at, end))
                })
                .flatten();
            // « 12345 » n'est pas dans « 123456 ».
            let is_cut = |end: usize| is_digit(text, end.checked_sub(1)) && is_digit(text, Some(end));
            let inside = (!is_cut(at))
                .then(|| self.long.longest(joined_signs(text, at), |end| !is_cut(end)))
                .flatten();
            match whole.max(inside) {
                Some(((), end)) => {
                    all.push((Sort::Number, at..end));
                    at = end;
                }
                None => at += 1,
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
        let (mut exact, mut loose, mut told, mut long) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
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
                }
                told.push((signs, ()));
            }
            stands.insert(own, stand);
        }
        self.serials = Some(Serials {
            stands,
            exact: Words::new(exact),
            loose: Words::new(loose),
            told: Words::new(told),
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

    /// Le remplaçant de ce texte s'il est un nom ou une adresse que l'on masque.
    fn stand_of(&mut self, own: &str) -> Option<Stand> {
        if let Some(rank) = self.names.get(own) {
            return Some(Stand::Device(*rank));
        }
        if let Some(rank) = self.fields.get(own) {
            return Some(Stand::Address(*rank));
        }
        let signs = Plain::new(&one_line(own)).signs;
        let (stand, end, _) = self.found_at(&signs, 0)?;
        (end == signs.len()).then_some(stand)
    }
}

/// Tous les numéros, dans l'ordre du schéma.
fn numbers(document: &Document) -> impl Iterator<Item = &str> {
    let details = document
        .devices()
        .iter()
        .filter_map(|device| device.details.as_deref());
    details.flat_map(|own| {
        let members = own.members.iter().map(|one| &*one.serial);
        [&*own.serial, &*own.asset_tag].into_iter().chain(members)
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

/// Vrai si ce numéro s'écrit comme une année ou comme une date : « 2028 », « 31/12/2028 », « 2028-12 ».
fn is_date(own: &str) -> bool {
    let parts: Vec<&str> = own.split(['/', '-', '.']).collect();
    let is_number =
        |part: &&str| matches!(part.len(), 1 | 2 | 4) && part.bytes().all(|sign| sign.is_ascii_digit());
    let is_year = |part: &&str| part.len() == 4 && (part.starts_with("19") || part.starts_with("20"));
    let years = parts.iter().filter(|part| is_year(part)).count();
    parts.iter().all(is_number) && (years == 1 && parts.len() <= 3 || parts.len() == 3 && own.len() <= 8)
}
