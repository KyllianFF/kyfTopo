//! Les mots qui disent qu'un nombre est une adresse matérielle : « MAC », « BSSID », « adresse physique ».
//!
//! La règle : un indice ne désigne qu'une adresse, sur sa ligne. C'est la première qui le suit ; sinon, celle qui le précède de peu. S'il ferme
//! une parenthèse ou une phrase, c'est l'inverse. Ce qui est sur la ligne suivante se lit seul. Une adresse coupée par un retour
//! à la ligne est une seule adresse.

use super::GAP;
use super::broken::{Groups, alone, quads};
use super::cards::run;
use super::lists::is_told;
use std::ops::Range;

/// Ceux qui la désignent de loin.
const FAR_WORDS: [&str; 5] = ["bssid", "mac", "macs", "wwn", "wwpn"];
/// Ceux qui la précèdent juste.
const NEXT_WORDS: [&str; 12] = [
    "adresse",
    "adresses",
    "carte",
    "cartes",
    "ether",
    "hardware",
    "hwaddr",
    "lladdr",
    "materielle",
    "materielles",
    "physique",
    "physiques",
];
/// Jusqu'à combien de mots après l'indice elle se cherche, et jusqu'à combien avant : « 345678901234 est la MAC du port ».
const AFTER: usize = 8;
const BEFORE: usize = 2;
/// Jusqu'à combien de signes avant lui elle peut commencer.
const REACH: usize = 120;

/// Ce que les indices d'un texte désignent.
#[derive(Default)]
pub(super) struct Hints {
    own: Vec<Range<usize>>,
    /// Où commence la ligne que précède un indice : il n'y désigne rien, mais un doute s'y dit.
    next: Vec<usize>,
}

impl Hints {
    /// `text` : avec ses retours à la ligne.
    pub(super) fn read(text: &[char]) -> Self {
        let (mut all, mut lines, mut at) = (Vec::new(), Vec::new(), 0);
        while let Some(word) = word_from(text, at) {
            at = word.end;
            let own: String = text[word.clone()].iter().collect();
            if FAR_WORDS.contains(&&*own) {
                all.extend(target(text, &word));
            } else if NEXT_WORDS.contains(&&*own) {
                all.extend(after(text, word.end, 1, whole));
            } else {
                continue;
            }
            let next = word_from(text, at).map(|next| next.start);
            lines.extend(next.filter(|next| text[at..*next].contains(&'\n')));
        }
        Self {
            own: all,
            next: lines,
        }
    }

    /// Vrai si l'un d'eux désigne ce qui est là.
    pub(super) fn has(&self, own: &Range<usize>) -> bool {
        self.own
            .iter()
            .any(|hint| hint.start < own.end && own.start < hint.end)
    }

    /// Vrai s'il faut au moins le dire : un indice le désigne, ou finit la ligne d'avant.
    pub(super) fn may_have(&self, own: &Range<usize>) -> bool {
        self.has(own) || self.next.contains(&own.start)
    }
}

fn target(text: &[char], word: &Range<usize>) -> Option<Range<usize>> {
    let closes = text
        .get(word.end)
        .is_some_and(|sign| matches!(sign, ')' | ']' | ',' | ';' | '.'));
    let next = || after(text, word.end, AFTER, whole);
    let last = || before(text, word.start);
    let own = if closes {
        last().or_else(next)
    } else {
        next().or_else(last)
    };
    own.or_else(|| after(text, word.end, AFTER, piece))
}

/// La première qui suit cette place, sur sa ligne.
fn after(
    text: &[char],
    from: usize,
    most: usize,
    read: fn(&[char], usize) -> Option<Range<usize>>,
) -> Option<Range<usize>> {
    let mut at = from;
    for rank in 0..most {
        let word = word_from(text, at)?;
        let gap = &text[at..word.start];
        if gap.len() > GAP || gap.contains(&'\n') {
            return None;
        }
        if let Some(own) = read(text, word.start).filter(|_| !gap.is_empty() || rank == 0) {
            return Some(own);
        }
        at = word.end;
    }
    None
}

/// La dernière qui finit avant cette place, sur sa ligne.
fn before(text: &[char], hint: usize) -> Option<Range<usize>> {
    let (mut at, mut found) = (hint.saturating_sub(REACH), None);
    while let Some(word) = word_from(text, at).filter(|word| word.start < hint) {
        let is_start = word.start == 0 || !text[word.start - 1].is_alphanumeric();
        let own = whole(text, word.start).filter(|own| is_start && own.end <= hint);
        at = own.as_ref().map_or(word.end, |own| own.end);
        found = own.or(found);
    }
    let found = found.filter(|own| !text[own.end..hint].contains(&'\n'))?;
    // « VLAN 10 20 30 40 50 60, filtrage MAC actif » parle d'autre chose.
    let most = if is_told(text, found.start) { 0 } else { BEFORE };
    let (mut at, mut count) = (found.end, 0);
    while let Some(word) = word_from(text, at).filter(|word| word.start < hint) {
        (at, count) = (word.end, count + 1);
    }
    (count <= most).then_some(found)
}

/// Le mot ou le nombre qui suit cette place. Un nombre collé à un mot en est un autre.
fn word_from(text: &[char], at: usize) -> Option<Range<usize>> {
    let start = at + text.get(at..)?.iter().position(|sign| sign.is_alphanumeric())?;
    let is_digit = text[start].is_ascii_digit();
    let own = text[start..].iter();
    let own = own.take_while(|sign| sign.is_alphanumeric() && sign.is_ascii_digit() == is_digit);
    Some(start..start + own.count())
}

/// L'adresse entière qui commence là, à sa seule forme.
fn whole(text: &[char], at: usize) -> Option<Range<usize>> {
    let size = run(text, at);
    if matches!(size, 12 | 16) {
        let is_apart = !text.get(at + size).is_some_and(|sign| sign.is_alphanumeric());
        return is_apart.then_some(at..at + size);
    }
    let groups = Groups::read(text, at, if size == 1 { 2 } else { size });
    let (own, _) = groups.card()?;
    (own.start == 0).then(|| at..groups.all[own.end - 1].end)
}

/// Un morceau d'adresse.
fn piece(text: &[char], at: usize) -> Option<Range<usize>> {
    let end = match run(text, at) {
        0 => None,
        1 | 2 => Some(Groups::read(text, at, 2).line())
            .filter(|own| own.len() > 1)
            .map(|own| own.end()),
        4 => quads(text, at),
        size => alone(text, at, size),
    };
    end.map(|end| at..end)
}
