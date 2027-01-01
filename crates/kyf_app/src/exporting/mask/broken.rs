//! Les adresses matérielles que l'on n'a pas écrites d'un seul trait : coupées par un retour à la ligne (« 3c:5a:b4: 9f:e1:7d »), aux
//! séparateurs mêlés (« 3c:5a:b4 9f-e1-7d »), ou dont il ne reste qu'un morceau.
//!
//! Une lettre mêlée aux chiffres suffit à les reconnaître. Rien que des chiffres, ce peut être une suite, une date ou deux numéros de
//! téléphone : un export l'annonce, une présentation l'efface. Une date, une heure et une suite annoncée, elles, restent : voir `lists`.

use super::cards::{Start, WORDS, hex, is_card, run};
use super::lists::{is_hinted, is_listed};
use std::ops::Range;

/// Une adresse a six paires, une baie de stockage huit.
const PAIRS: usize = 6;
const LONG_PAIRS: usize = 8;
/// Le mot « de », et ceux qui n'ont comme lui que deux lettres de « a » à « f ».
pub(super) const SMALL: [&str; 4] = ["ca", "ce", "da", "de"];

/// Ce qui sépare deux groupes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Gap {
    pub(super) mark: char,
    /// Une espace ou un retour à la ligne s'y ajoute.
    is_wide: bool,
}

/// Ce qui sépare deux groupes, et où commence le second : un signe, des espaces autour, ou des espaces seules.
fn gap(text: &[char], at: usize) -> Option<(Gap, usize)> {
    let blank = |at: usize| {
        let rest = text.get(at..).unwrap_or_default().iter();
        at + rest.take_while(|sign| sign.is_whitespace()).count()
    };
    let from = blank(at);
    if text
        .get(from)
        .is_some_and(|sign| matches!(sign, ':' | '-' | '.' | '_'))
    {
        let next = blank(from + 1);
        let gap = Gap {
            mark: text[from],
            is_wide: next > at + 1,
        };
        return Some((gap, next));
    }
    let gap = Gap {
        mark: ' ',
        is_wide: false,
    };
    (from > at).then_some((gap, from))
}

/// Des groupes de même taille, quoi qui les sépare.
pub(super) struct Groups {
    pub(super) all: Vec<Range<usize>>,
    /// Ce qui suit chacun, sauf le dernier.
    pub(super) gaps: Vec<Gap>,
}

impl Groups {
    /// Ceux qui commencent là. `size` : leurs chiffres ; macOS n'écrit pas le zéro d'une paire à deux-points.
    pub(super) fn read(text: &[char], start: usize, size: usize) -> Self {
        let is_short = |at: usize, mark: char| size == 2 && mark == ':' && run(text, at) == 1;
        let (mut all, mut gaps) = (Vec::new(), Vec::new());
        let first = gap(text, start + 1).is_some_and(|(gap, _)| is_short(start, gap.mark));
        if run(text, start) != size && !first {
            return Self { all, gaps };
        }
        let mut end = start + run(text, start);
        all.push(start..end);
        while let Some((gap, next)) = gap(text, end) {
            let own = run(text, next);
            // « 7deth0 » finit une adresse.
            let is_cut = size == 2 && own > 2 && gap.mark != ' ' && text[next + 2].is_alphabetic();
            if own != size && !is_cut && !is_short(next, gap.mark) {
                break;
            }
            end = next + own.min(size);
            all.push(next..end);
            gaps.push(gap);
            if is_cut {
                break;
            }
        }
        Self { all, gaps }
    }

    /// Jusqu'à une adresse entière, écrite d'un seul trait : elle se reconnaît d'elle-même. « VLAN 12 02:00:5e:10:00:01 ».
    fn until_whole(mut self, size: usize) -> Self {
        let count = if size == 4 { 3 } else { PAIRS };
        let is_even = |own: &[Gap]| own.iter().all(|gap| *gap == own[0] && !gap.is_wide);
        if let Some(first) = self.gaps.windows(count - 1).position(is_even) {
            self.all.truncate(first);
            self.gaps.truncate(first.saturating_sub(1));
        }
        self
    }

    pub(super) fn end(&self) -> usize {
        self.all.last().map_or(0, |own| own.end)
    }

    pub(super) fn len(&self) -> usize {
        self.all.len()
    }

    /// Vrai si une lettre y est mêlée à un chiffre, ou si deux groupes n'ont que des lettres : ce ne sont plus des nombres, ni un « de ».
    pub(super) fn has_letters(&self, text: &[char]) -> bool {
        let has = |own: &Range<usize>, is: fn(&char) -> bool| text[own.clone()].iter().any(is);
        // Entre deux espaces, « de » est un mot.
        let is_space = |gap: Option<&Gap>| gap.is_none_or(|gap| gap.mark == ' ');
        let is_word = |rank: usize, own: &Range<usize>| {
            SMALL.contains(&&*text[own.clone()].iter().collect::<String>())
                && is_space(rank.checked_sub(1).and_then(|rank| self.gaps.get(rank)))
                && is_space(self.gaps.get(rank))
        };
        let mut words = 0;
        self.all.iter().enumerate().any(|(rank, own)| {
            let has_letter = has(own, char::is_ascii_alphabetic);
            words += usize::from(has_letter);
            has_letter && (has(own, char::is_ascii_digit) || words > 1 || !is_word(rank, own))
        })
    }

    /// Vrai si ce sont des nombres de deux chiffres, avec parfois un petit mot entre des espaces.
    fn is_plain(&self, text: &[char]) -> bool {
        self.all.iter().all(|own| own.len() == 2) && !self.has_letters(text)
    }

    /// Des numéros de baie, « a1 a2 b1 » : une lettre, un chiffre, et cela monte.
    pub(super) fn are_racks(&self, text: &[char]) -> bool {
        let is_rack = |own: &Range<usize>| {
            own.len() == 2 && text[own.start].is_alphabetic() && text[own.start + 1].is_ascii_digit()
        };
        let is_up = |one: &Range<usize>, next: &Range<usize>| text[one.clone()] < text[next.clone()];
        self.all.iter().all(is_rack) && self.all.is_sorted_by(is_up)
    }

    /// Les nombres de ces groupes. `None` si l'un d'eux n'en est pas un.
    pub(super) fn values(&self, text: &[char]) -> Option<Vec<u16>> {
        let value = |own: &Range<usize>| text[own.clone()].iter().collect::<String>().parse().ok();
        self.all.iter().map(value).collect()
    }

    /// Vrai si ces nombres montent sans se répéter.
    pub(super) fn go_up(&self, text: &[char]) -> bool {
        let values = self.values(text).unwrap_or_default();
        values.first().is_some_and(|first| *first > 0) && values.is_sorted_by(|one, next| one < next)
    }

    /// Vrai si tout se découpe en suites qui montent, en dates et en heures : « 10-20-30 11-12-13 ».
    pub(super) fn are_lists(&self, text: &[char]) -> bool {
        let mut at = 0;
        while at < self.all.len() {
            let gap = self.gaps.get(at);
            let same = self.gaps[at.min(self.gaps.len())..]
                .iter()
                .take_while(|own| Some(*own) == gap);
            let last = at + same.count();
            let own = Self {
                all: self.all[at..=last].to_vec(),
                gaps: self.gaps[at..last].to_vec(),
            };
            let is_list =
                own.len() > 2 && own.go_up(text) && gap.is_some_and(|gap| !matches!(gap.mark, ':' | '.'));
            if !is_list && !own.are_dates(text) {
                return false;
            }
            at = last + 1;
        }
        true
    }

    /// Vrai si tout se lit comme des dates et des heures : « 01-02-27 10:20:30 », « 10:20-11:30 ».
    pub(super) fn are_dates(&self, text: &[char]) -> bool {
        let Some(values) = self.values(text) else {
            return false;
        };
        let joint = |at: usize| self.gaps.get(at).filter(|gap| !gap.is_wide).map(|gap| gap.mark);
        let mut at = 0;
        while at < values.len() {
            let is_time = |own: &[u16]| own[0] < 24 && own[1..].iter().all(|own| *own < 60);
            let is_day = |day: u16, month: u16| (1..=31).contains(&day) && (1..=12).contains(&month);
            let rest = &values[at..];
            at += match (joint(at), joint(at + 1)) {
                (Some(':'), Some(':')) if rest.len() > 2 && is_time(&rest[..3]) => 3,
                (Some(':'), _) if rest.len() > 1 && is_time(&rest[..2]) => 2,
                (Some(one @ ('-' | '.')), Some(two))
                    if one == two && (is_day(rest[0], rest[1]) || is_day(rest[2], rest[1])) =>
                {
                    3
                }
                _ => return false,
            };
            // Entre une date et une heure, une espace ou un tiret.
            if self
                .gaps
                .get(at - 1)
                .is_some_and(|gap| !matches!(gap.mark, ' ' | '-'))
            {
                return false;
            }
        }
        true
    }
}

/// La fin de l'adresse qui commence à ce signe, si elle n'est pas écrite d'un seul trait.
pub(super) fn end(text: &[char], start: usize, is_known: &dyn Fn(&[char]) -> bool) -> Option<usize> {
    let own = Start::of(text, start);
    let size = run(text, own.at);
    let groups = Groups::read(text, own.at, if size == 1 { 2 } else { size });
    let groups = groups.until_whole(size);
    let (count, end) = (groups.len(), groups.end());
    let first = *groups.gaps.first()?;
    if own.is_inside() || first.mark == ':' && own.goes_on(text) {
        return None;
    }
    let is_sure = |end: usize| own.is_told || is_known(&text[own.at..end]);
    match size {
        1 | 2 => {
            if count < PAIRS || own.is_glued() && count != PAIRS && count != LONG_PAIRS {
                return None;
            }
            let is_apart = !own.is_glued() && !text.get(end).is_some_and(|sign| sign.is_alphanumeric());
            // Aucune date ne commence par « 00 », ni aucun mois n'a ce nombre.
            let is_maker = || {
                let signs: String = groups.all.iter().flat_map(|own| &text[own.clone()]).collect();
                (signs.starts_with("00") || signs.starts_with("525400")) && !groups.are_dates(text)
            };
            let is_card = groups.has_letters(text)
                || is_sure(end)
                || is_apart && groups.is_plain(text) && (is_maker() || is_hinted(text, &(own.at..end)));
            is_card.then_some(end)
        }
        4 => {
            // Une adresse IPv6 a d'autres groupes après ceux-là.
            let goes_on = first.mark == ':' && text.get(end) == Some(&':');
            (matches!(count, 3 | 4) && !goes_on && is_card(text, &own, end, is_known)).then_some(end)
        }
        6 => (count == 2 && is_card(text, &own, end, is_known)).then_some(end),
        _ => None,
    }
}

/// La fin d'une adresse de huit paires, dont les six premières finissent là et dont la suite vient après une coupure.
pub(super) fn longer(text: &[char], start: usize, end: usize) -> usize {
    let groups = Groups::read(text, start, 2);
    let is_longer = groups.len() == LONG_PAIRS
        && groups.all[PAIRS - 1].end == end
        && groups.gaps[PAIRS - 1].is_wide
        && groups.gaps.iter().all(|gap| gap.mark == groups.gaps[0].mark);
    if is_longer { groups.end() } else { end }
}

/// Ce qui reste d'une adresse, ou ce qui pourrait en être une, hors de ces suites ordinaires.
pub(super) fn pieces(text: &[char], lists: &[Range<usize>]) -> Vec<Range<usize>> {
    let (mut all, mut at) = (Vec::new(), 0);
    while at < text.len() {
        let is_start = at == 0 || !text[at - 1].is_alphanumeric();
        let size = if is_start { run(text, at) } else { 0 };
        let found = match size {
            0 => None,
            1 | 2 => pairs_like(text, at, lists),
            4 => quads_like(text, at),
            _ => alone_like(text, at, size),
        };
        match found.filter(|end| !is_listed(lists, &(at..*end))) {
            Some(end) => {
                all.push(at..end);
                at = end;
            }
            None => at += 1,
        }
    }
    all
}

fn pairs_like(text: &[char], at: usize, lists: &[Range<usize>]) -> Option<usize> {
    let groups = Groups::read(text, at, 2);
    let (count, end) = (groups.len(), groups.end());
    if count < 2 || text.get(end).is_some_and(|sign| sign.is_alphanumeric()) {
        return None;
    }
    // Ce qui précède ou suit en fait une date plus longue : « 2027-01-02 10:20:30.45 ».
    let is_number_before = at > 1 && !text[at - 1].is_whitespace() && text[at - 2].is_ascii_digit();
    let marks = |mark: char| groups.gaps.iter().any(|gap| gap.mark == mark);
    let is_colons = groups.gaps.iter().all(|gap| gap.mark == ':');
    let told = |least: usize| count >= least && is_hinted(text, &(at..end));
    let is_like = if groups.has_letters(text) {
        let least = if is_colons {
            3
        } else if marks(' ') {
            5
        } else {
            4
        };
        !groups.are_racks(text) && count >= least || told(if marks(' ') { 3 } else { 2 })
    } else {
        let is_mixed = groups.gaps.iter().any(|gap| *gap != groups.gaps[0]);
        let is_doubt = count >= PAIRS && is_mixed && groups.is_plain(text);
        let is_free = !is_number_before && !groups.are_dates(text) && !is_listed(lists, &(at..end));
        is_free && (is_doubt || !marks(' ') && groups.is_plain(text) && told(3))
    };
    is_like.then_some(end)
}

/// Deux groupes de quatre : « 3c5a.b49f ».
fn quads_like(text: &[char], at: usize) -> Option<usize> {
    let groups = Groups::read(text, at, 4);
    let is_whole = !text.get(groups.end()).is_some_and(|sign| sign.is_alphanumeric());
    let is_dots = groups.gaps.iter().all(|gap| gap.mark == '.' && !gap.is_wide);
    let is_like = groups.len() == 2 && is_whole && groups.has_letters(text);
    (is_like && (is_dots || is_hinted(text, &(at..groups.end())))).then(|| groups.end())
}

/// Un morceau d'un seul tenant, que « MAC » annonce : « MAC en 3c5ab4 ».
fn alone_like(text: &[char], at: usize, size: usize) -> Option<usize> {
    let own = text.get(at..at + size).filter(|_| (6..12).contains(&size))?;
    let digits = hex(own.iter().filter(|sign| sign.is_ascii_digit()));
    let is_word = WORDS
        .iter()
        .any(|word| own.starts_with(&word.chars().collect::<Vec<_>>()));
    let is_whole = !text.get(at + size).is_some_and(|sign| sign.is_alphanumeric());
    (is_whole && digits > 0 && digits < size && !is_word && is_hinted(text, &(at..at + size)))
        .then_some(at + size)
}
