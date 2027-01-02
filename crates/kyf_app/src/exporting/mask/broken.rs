//! Les adresses matérielles que l'on n'a pas écrites d'un seul trait : coupées par un retour à la ligne (« 3c:5a:b4: 9f:e1:7d »), aux
//! séparateurs mêlés (« 3c:5a:b4 9f-e1-7d »), ou dont il ne reste qu'un morceau.
//!
//! Une lettre mêlée aux chiffres suffit à les reconnaître. Rien que des chiffres, ce peut être une suite, une date ou deux numéros de
//! téléphone : un export l'annonce, une présentation l'efface. Une date, une heure et une suite annoncée, elles, restent : voir `lists`.
//!
//! Ce qui la touche n'en est pas : parmi sept groupes, l'adresse est les six qu'un retour à la ligne borne, ou à défaut une espace.

use super::cards::{Start, WORDS, is_card, run};
use super::hints::Hints;
use super::lists::{is_listed, is_named, is_told};
use super::written::four_at;
use std::ops::Range;

/// Une adresse a six paires, une baie de stockage huit.
const PAIRS: usize = 6;
const LONG_PAIRS: usize = 8;
/// Ses groupes de quatre.
const QUADS: usize = 3;
/// Jusqu'où une adresse peut commencer devant une suite, en signes.
const REACH: usize = 120;
/// Le mot « de », et ceux qui n'ont comme lui que deux lettres de « a » à « f ».
pub(super) const SMALL: [&str; 4] = ["ca", "ce", "da", "de"];

/// Ce qui sépare deux groupes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Gap {
    pub(super) mark: char,
    /// Une espace ou un retour à la ligne s'y ajoute.
    pub(super) is_wide: bool,
}

impl Gap {
    /// Vrai si ce n'est qu'un retour à la ligne.
    fn is_break(self) -> bool {
        self.mark == ' ' && self.is_wide
    }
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
    // « 10, 20 » est une phrase.
    if text.get(at) == Some(&',') && text.get(at + 1).is_some_and(|sign| sign.is_alphanumeric()) {
        let gap = Gap {
            mark: ',',
            is_wide: false,
        };
        return Some((gap, at + 1));
    }
    let gap = Gap {
        mark: ' ',
        is_wide: text.get(at..from).is_some_and(|own| own.contains(&'\n')),
    };
    (from > at).then_some((gap, from))
}

/// Des groupes de même taille, quoi qui les sépare.
pub(super) struct Groups {
    pub(super) all: Vec<Range<usize>>,
    /// Ce qui suit chacun, sauf le dernier.
    pub(super) gaps: Vec<Gap>,
    /// Combien en a une adresse : six paires, trois groupes de quatre, deux moitiés.
    need: usize,
    /// Vrai si un nombre continue le dernier : « .0 » après « 10.69.63 ».
    pub(super) is_open: bool,
}

impl Groups {
    /// Ceux qui commencent là. `size` : leurs chiffres ; macOS n'écrit pas le zéro d'une paire à deux-points.
    pub(super) fn read(text: &[char], start: usize, size: usize) -> Self {
        let is_short = |at: usize, mark: char| size == 2 && mark == ':' && run(text, at) == 1;
        let (mut all, mut gaps) = (Vec::new(), Vec::new());
        let need = match size {
            2 => PAIRS,
            4 => QUADS,
            _ => 2,
        };
        let first = gap(text, start + 1).is_some_and(|(gap, _)| is_short(start, gap.mark));
        if run(text, start) != size && !first {
            return Self {
                all,
                gaps,
                need,
                is_open: false,
            };
        }
        let mut end = start + run(text, start);
        all.push(start..end);
        while let Some((gap, next)) = gap(text, end) {
            let own = run(text, next);
            // « 7deth0 » finit une adresse.
            let is_cut = size == 2 && own > 2 && gap.mark != ' ' && text[next + 2].is_alphabetic();
            // Après une espace, un mot : « 60 Adresse ».
            let is_word = gap.mark == ' ' && text.get(next + own).is_some_and(|sign| sign.is_alphanumeric());
            if is_word || own != size && !is_cut && !is_short(next, gap.mark) {
                break;
            }
            end = next + own.min(size);
            all.push(next..end);
            gaps.push(gap);
            if is_cut {
                break;
            }
        }
        // Une adresse IP qui suit n'en est pas : « 3c 5a b4 9f e1 7d 10.0.0.1 ».
        let first = gaps
            .iter()
            .rposition(|gap: &Gap| gap.mark != '.')
            .map(|at| at + 1);
        if let Some(first) = first.filter(|at| four_at(text, all[*at].start).is_some()) {
            all.truncate(first);
            gaps.truncate(first - 1);
            return Self {
                all,
                gaps,
                need,
                is_open: false,
            };
        }
        let is_open = gap(text, end).is_some_and(|(gap, next)| {
            let goes_on = text.get(next).is_some_and(|sign| sign.is_ascii_digit());
            let is_same = gaps.last().is_none_or(|last: &Gap| last.mark == gap.mark);
            let is_cut = text[end..next].contains(&'\n') && matches!(gap.mark, ':' | '.');
            gap.mark != ' ' && (!gap.is_wide || is_cut) && is_same && goes_on
        });
        Self {
            all,
            gaps,
            need,
            is_open,
        }
    }

    /// Une partie de ces groupes.
    fn part(&self, own: Range<usize>) -> Self {
        Self {
            all: self.all[own.clone()].to_vec(),
            gaps: self.gaps[own.start..own.end.max(own.start + 1) - 1].to_vec(),
            need: self.need,
            is_open: self.is_open && own.end == self.len(),
        }
    }

    /// Ceux qu'aucun retour à la ligne ne sépare du premier.
    pub(super) fn line(&self) -> Self {
        let count = self.gaps.iter().take_while(|gap| !gap.is_break()).count() + 1;
        self.part(0..count.min(self.len()))
    }

    /// Ceux qui finissent avant le premier retour à la ligne, même après un signe : « 10- » à la fin d'une ligne.
    pub(super) fn before_break(&self, text: &[char]) -> Self {
        let pairs = self.all.windows(2);
        let count = pairs.take_while(|own| !text[own[0].end..own[1].start].contains(&'\n'));
        self.part(0..(count.count() + 1).min(self.len()))
    }

    /// Les mêmes, ligne par ligne.
    pub(super) fn lines(&self, text: &[char]) -> Vec<Self> {
        let (mut all, mut at) = (Vec::new(), 0);
        while at < self.len() {
            let own = self.part(at..self.len()).before_break(text);
            at += own.len();
            all.push(own);
        }
        all
    }

    /// Lesquels font une adresse, à leur seule forme. Vrai si elle est écrite d'un seul trait.
    pub(super) fn card(&self) -> Option<(Range<usize>, bool)> {
        let is_even = |own: &[Gap]| own.iter().all(|gap| *gap == own[0] && !gap.is_wide);
        let same = self
            .gaps
            .iter()
            .take_while(|gap| **gap == self.gaps[0] && !gap.is_wide);
        let same = same.count() + 1;
        if same >= self.need {
            return Some((0..same, true));
        }
        // Celle qui est écrite d'un seul trait se reconnaît d'elle-même : « VLAN 12 02:00:5e:10:00:01 ».
        let first = self.gaps.windows(self.need - 1).position(is_even);
        let count = first.unwrap_or(self.len());
        if count <= self.need {
            return (count == self.need).then_some((0..count, false));
        }
        // `is_one` : les mêmes signes d'un bout à l'autre, comme l'écrit une seule main.
        let only = |is_edge: fn(Gap) -> bool, is_one: bool| {
            let fits = |at: &usize| {
                let end = at + self.need;
                let mut marks = self.gaps[*at..end - 1].iter().filter(|gap| !gap.is_break());
                let first = marks.next();
                let is_even = marks.all(|gap| first.is_some_and(|first| first.mark == gap.mark));
                let is_last = end == count && !(self.is_open && end == self.len());
                (*at == 0 || is_edge(self.gaps[at - 1]))
                    && (is_last || end < count && is_edge(self.gaps[end - 1]))
                    && (is_even || !is_one)
            };
            // Deux qui se suivent sont deux adresses. Deux qui se chevauchent ne disent pas laquelle est la bonne : les deux partent.
            let all: Vec<usize> = (0..=count - self.need).filter(fits).collect();
            let is_sure = all.windows(2).all(|own| own[1] - own[0] >= self.need);
            let (first, last) = (*all.first()?, *all.last()?);
            Some(first..if is_sure { first } else { last } + self.need)
        };
        let own = only(Gap::is_break, true)
            .or_else(|| only(Gap::is_break, false))
            .or_else(|| only(|gap| gap.mark == ' ', true))
            .or_else(|| only(|gap| gap.mark == ' ', false));
        // Sans bord net, tout part : il pourrait en rester un bout.
        Some((own.unwrap_or(0..count), false))
    }

    /// Des chiffres que des retours à la ligne coupent, avec le même signe partout : combien de ces groupes font une adresse. Vrai si ce
    /// signe est aussi à chaque coupure : sans elles, l'adresse serait d'un seul trait. Faux pour un doute. Des dates, des heures et une
    /// suite annoncée n'en sont pas.
    fn split(&self, text: &[char]) -> Option<(usize, bool)> {
        let mark = self.gaps.first()?.mark;
        let is_list_mark = matches!(mark, '-' | '_');
        // Un groupe de quatre est souvent un port, une année ou une taille : il lui faut le point de Cisco.
        let is_fit = match self.need {
            PAIRS => is_list_mark || matches!(mark, ':' | '.'),
            QUADS => mark == '.',
            _ => false,
        };
        if !is_fit {
            return None;
        }
        let is_cut = |at: usize| text[self.all[at].end..self.all[at + 1].start].contains(&'\n');
        let is_signed = |at: &usize| self.gaps[*at].mark == mark && (!self.gaps[*at].is_wide || is_cut(*at));
        let is_near = |at: &usize| is_signed(at) || self.gaps[*at].is_break();
        let count = |is_own: &dyn Fn(&usize) -> bool| (0..self.gaps.len()).take_while(is_own).count() + 1;
        let signed = count(&is_signed);
        let (count, mut is_sure) = if signed >= self.need {
            (signed, signed == self.need || signed == LONG_PAIRS)
        } else if self.need == PAIRS
            && count(&is_near) >= self.need
            && !(self.gaps.get(self.need - 1)).is_some_and(|gap| gap.mark == mark)
        {
            (self.need, false)
        } else {
            return None;
        };
        let own = self.part(0..count);
        let lines = own.lines(text);
        let is_told = || is_list_mark && is_list_told(text, own.all[0].start);
        let is_up = |own: &Self| own.go_up(text) || own.are_racks(text);
        // Deux lignes d'heures sont un doute, une colonne non.
        let are_times = lines.iter().all(|own| own.are_dates(text));
        let are_up = || is_up(&own) || lines.iter().all(|own| own.len() > 2 && is_up(own));
        if lines.len() == 1
            || lines.iter().any(|own| own.len() >= self.need)
            || own.are_dates(text)
            || are_times && lines.len() > 2
            || is_told() && are_up()
        {
            return None;
        }
        // Une colonne de nombres, ou la fin d'une suite à tirets et la ligne d'après.
        let is_tail = is_list_mark && text[..own.all[0].start].ends_with(&[mark]);
        if signed < self.need && (lines.len() > 2 || is_tail) {
            return None;
        }
        // Une adresse IPv6 peut continuer.
        let goes_on = text[own.end()..].starts_with(&[':'])
            && (text.get(own.end() + 1)).is_some_and(|sign| *sign == ':' || sign.is_ascii_hexdigit());
        is_sure &= !goes_on && !are_times;
        Some((count, is_sure))
    }

    /// Une partie de ces groupes, comme ceux d'une adresse.
    fn of(&self, own: &Range<usize>) -> Self {
        self.part(own.clone())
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
        while at < self.len() {
            let gap = self.gaps.get(at);
            let same = self.gaps[at.min(self.gaps.len())..].iter();
            let last = at + same.take_while(|own| Some(*own) == gap).count();
            let own = self.part(at..last + 1);
            let is_list =
                own.len() > 2 && own.go_up(text) && gap.is_some_and(|gap| !matches!(gap.mark, ':' | '.'));
            if !is_list && !own.are_dates(text) {
                return false;
            }
            at = last + 1;
        }
        true
    }

    /// Vrai si ces nombres pourraient être une adresse, sans que rien ne le dise. Sur deux lignes, aucune n'est une suite ou une date.
    /// `is_exact` : seulement s'il y en a juste assez.
    fn is_doubt(&self, text: &[char], is_exact: bool) -> bool {
        let lines = self.lines(text);
        let is_fit = matches!(self.len(), PAIRS | LONG_PAIRS);
        let is_mixed = self.gaps.iter().any(|gap| *gap != self.gaps[0]);
        let is_number = self.is_plain(text) && !self.gaps.iter().any(|gap| gap.mark == ',');
        // Une suite annoncée, coupée par des retours à la ligne, n'en est pas un : rien ne la protège, mais rien ne la dit.
        let is_cut_list = || {
            let is_plain = self.gaps.iter().all(|gap| !matches!(gap.mark, ':' | '.'));
            is_plain && self.go_up(text) && self.all.first().is_some_and(|own| is_list_told(text, own.start))
        };
        if self.len() < PAIRS || !is_mixed || !is_number || self.are_dates(text) || is_cut_list() {
            return false;
        }
        if is_exact && (!is_fit || self.values(text).is_none() || self.go_up(text) || self.are_lists(text)) {
            return false;
        }
        let is_up = |own: &Self| {
            let is_one = own
                .gaps
                .iter()
                .all(|gap| *gap == own.gaps[0] && !matches!(gap.mark, ':' | '.'));
            own.len() > 2 && is_one && own.go_up(text) && is_told(text, own.all[0].start)
        };
        let is_list = |own: &Self| own.are_dates(text) || is_up(own);
        let is_whole = is_fit || self.line().len() == self.len();
        lines.len() == 1 || is_whole && !lines.iter().any(is_list)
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

/// Vrai si un mot annonce la suite à tirets où ce nombre est pris : il est devant elle, pas devant son milieu. Un retour à la ligne sans
/// tiret en commence une autre.
fn is_list_told(text: &[char], start: usize) -> bool {
    let is_mark = |at: Option<usize>| {
        at.and_then(|at| text.get(at))
            .is_some_and(|sign| matches!(sign, '-' | '_'))
    };
    let is_own = |at: &usize| {
        let is_joint = || is_mark(at.checked_sub(1)) || is_mark(Some(at + 1));
        text[*at].is_ascii_digit() || is_mark(Some(*at)) || text[*at] == '\n' && is_joint()
    };
    let head = start - (0..start).rev().take_while(is_own).count();
    // Sur la ligne d'avant, « Port 12 » et « 24 ports » n'annoncent rien ; « VLAN : », oui.
    let line = text[..head]
        .iter()
        .rposition(|sign| *sign == '\n')
        .map_or(0, |at| at + 1);
    let before = text[..line]
        .iter()
        .rev()
        .skip(1)
        .take_while(|sign| **sign != '\n');
    let has_number = before.into_iter().any(char::is_ascii_digit);
    is_told(&text[line..], head - line) || !has_number && is_named(text, head)
}

/// La fin de l'adresse qui commence à ce signe, si elle n'est pas écrite d'un seul trait.
pub(super) fn end(
    text: &[char],
    start: usize,
    hints: &Hints,
    is_known: &dyn Fn(&[char]) -> bool,
) -> Option<usize> {
    let own = Start::of(text, hints, start);
    let size = run(text, own.at);
    let groups = Groups::read(text, own.at, if size == 1 { 2 } else { size });
    let first = *groups.gaps.first()?;
    if own.is_inside() || own.ends_word(text) || first.mark == ':' && own.goes_on(text) {
        return None;
    }
    let is_list = groups.are_racks(text) && is_told(text, own.at) && !own.is_told;
    if is_list && groups.before_break(text).len() < groups.len() {
        return None;
    }
    if let Some((count, true)) = groups.split(text).filter(|_| !own.is_glued()) {
        return Some(groups.all[count - 1].end);
    }
    // Si l'adresse commence plus loin, elle se trouvera là-bas.
    let (range, is_plain) = groups.card()?;
    if range.start > 0 || is_plain && first.mark != ',' {
        return None;
    }
    let groups = groups.of(&range);
    let (count, end) = (groups.len(), groups.end());
    let is_card = match size {
        1 | 2 => {
            let fits = !own.is_glued() || count == PAIRS || count == LONG_PAIRS;
            let is_apart = !own.is_glued() && !text.get(end).is_some_and(|sign| sign.is_alphanumeric());
            // Aucune date ne commence par « 00 », ni aucun mois n'a ce nombre.
            let is_maker = || {
                let signs: String = groups.all.iter().flat_map(|own| &text[own.clone()]).collect();
                (signs.starts_with("00") || signs.starts_with("525400")) && !groups.are_dates(text)
            };
            let is_sure = || own.is_told || is_known(&text[own.at..end]);
            fits && (groups.has_letters(text) || is_sure() || is_apart && groups.is_plain(text) && is_maker())
        }
        4 => {
            // Une adresse IPv6 a d'autres groupes après ceux-là.
            let goes_on = first.mark == ':' && text.get(end) == Some(&':');
            matches!(count, 3 | 4) && !goes_on && is_card(text, &own, end, is_known)
        }
        6 => count == 2 && is_card(text, &own, end, is_known),
        _ => false,
    };
    is_card.then_some(end)
}

/// Vrai si cette place touche une adresse qu'une lettre trahit, ou des chiffres qui pourraient en être une. Une suite n'en est alors pas une.
pub(super) fn touches_card(text: &[char], own: &Range<usize>) -> bool {
    let (mut at, mut next) = (own.start.saturating_sub(REACH), 0);
    while at < own.end {
        let is_start = text[at].is_ascii_hexdigit() && (at == 0 || !text[at - 1].is_alphanumeric());
        let groups = Groups::read(text, if is_start { at } else { text.len() }, 2);
        // Ce qui commence là n'est peut-être qu'un numéro, devant elle ou sur la ligne d'avant.
        let first = at;
        at += 1;
        let split = groups.split(text).map(|(count, _)| groups.all[count - 1].end);
        if split.is_some_and(|end| first < own.end && own.start < end) {
            return true;
        }
        // Le milieu d'une ligne n'en commence pas une autre.
        if first < next {
            continue;
        }
        next = groups.before_break(text).end();
        let Some((range, _)) = groups.card() else {
            continue;
        };
        let (start, groups) = (groups.all[range.start].start, groups.of(&range));
        let is_near = start < own.end && own.start < groups.end();
        let is_card = || groups.has_letters(text) && !groups.are_racks(text) || groups.is_doubt(text, true);
        if is_near && is_card() {
            return true;
        }
    }
    false
}

/// La fin d'une adresse de huit paires, dont les six premières finissent là et dont la suite vient après une coupure.
pub(super) fn longer(text: &[char], start: usize, end: usize) -> usize {
    let groups = Groups::read(text, start, 2);
    let is_longer = groups.len() == LONG_PAIRS
        && groups.all[PAIRS - 1].end == end
        && groups.gaps[PAIRS - 1].is_wide
        && groups.gaps[0].mark != ' '
        && groups.gaps.iter().all(|gap| gap.mark == groups.gaps[0].mark);
    if is_longer { groups.end() } else { end }
}

/// Ce qui reste d'une adresse, ou ce qui pourrait en être une, hors de ces suites ordinaires.
pub(super) fn pieces(text: &[char], hints: &Hints, lists: &[Range<usize>]) -> Vec<Range<usize>> {
    let (mut all, mut at) = (Vec::new(), 0);
    while at < text.len() {
        let is_start = at == 0 || !text[at - 1].is_alphanumeric();
        let size = if is_start { run(text, at) } else { 0 };
        let found = match size {
            0 => None,
            1 | 2 => pairs_like(text, at, hints),
            4 => quads(text, at)
                .filter(|end| is_dotted(text, at, *end) || hints.may_have(&(at..*end)))
                .or_else(|| split_end(text, at, 4)),
            12 | 16 => solid(text, at, size).filter(|end| hints.may_have(&(at..*end))),
            _ => alone(text, at, size).filter(|end| hints.may_have(&(at..*end))),
        };
        match found.filter(|end| !is_listed(lists, &(at..*end))) {
            Some(end) => {
                all.push(at..end);
                // Un doute peut en chevaucher un autre : une heure, puis deux moitiés sur deux lignes.
                let is_cut = text[at..end].contains(&'\n');
                at = if is_cut { at + 1 } else { end };
            }
            None => at += 1,
        }
    }
    all
}

/// La fin d'une adresse de chiffres coupée par des retours à la ligne.
fn split_end(text: &[char], at: usize, size: usize) -> Option<usize> {
    let groups = Groups::read(text, at, size);
    let (count, _) = groups.split(text)?;
    Some(groups.all[count - 1].end)
}

fn pairs_like(text: &[char], at: usize, hints: &Hints) -> Option<usize> {
    if let Some(end) = split_end(text, at, 2) {
        return Some(end);
    }
    let whole = Groups::read(text, at, 2);
    // Ce qui précède ou suit en fait une date plus longue : « 2027-01-02 10:20:30.45 ».
    let is_number_before = at > 1 && !text[at - 1].is_whitespace() && text[at - 2].is_ascii_digit();
    let is_apart = |end: usize| !text.get(end).is_some_and(|sign| sign.is_alphanumeric());
    if !is_number_before && whole.is_doubt(text, false) && is_apart(whole.end()) {
        return Some(whole.end());
    }
    let groups = whole.line();
    let (count, end) = (groups.len(), groups.end());
    if count < 2 || !is_apart(end) {
        return None;
    }
    let has_space = groups.gaps.iter().any(|gap| gap.mark == ' ');
    let is_told = hints.has(&(at..end));
    let is_like = if groups.has_letters(text) {
        let least = match groups.gaps.iter().all(|gap| gap.mark == ':') {
            true => 3,
            false if has_space => 5,
            false => 4,
        };
        !groups.are_racks(text) && count >= least || is_told && count >= if has_space { 3 } else { 2 }
    } else {
        let is_plain = groups.is_plain(text) && !is_number_before && !groups.are_dates(text);
        is_plain && !has_space && is_told && count > 2
    };
    is_like.then_some(end)
}

/// La fin de deux groupes de quatre : « 3c5a.b49f ».
pub(super) fn quads(text: &[char], at: usize) -> Option<usize> {
    let groups = Groups::read(text, at, 4).line();
    let is_whole = !text.get(groups.end()).is_some_and(|sign| sign.is_alphanumeric());
    (groups.len() == 2 && is_whole && groups.has_letters(text)).then(|| groups.end())
}

fn is_dotted(text: &[char], at: usize, end: usize) -> bool {
    end == at + 9 && text[at + 4] == '.'
}

/// La fin d'une adresse d'un seul tenant, rien que des chiffres.
fn solid(text: &[char], at: usize, size: usize) -> Option<usize> {
    let own = text[at..at + size].iter();
    let is_whole = !text.get(at + size).is_some_and(|sign| sign.is_alphanumeric());
    (is_whole && own.into_iter().all(char::is_ascii_digit)).then_some(at + size)
}

/// La fin d'un morceau d'un seul tenant : « 3c5ab4 » dans « MAC en 3c5ab4 ».
pub(super) fn alone(text: &[char], at: usize, size: usize) -> Option<usize> {
    let own = text.get(at..at + size).filter(|_| (6..12).contains(&size))?;
    let digits = own.iter().filter(|sign| sign.is_ascii_digit()).count();
    let is_word = WORDS
        .iter()
        .any(|word| own.starts_with(&word.chars().collect::<Vec<_>>()));
    let is_whole = !text.get(at + size).is_some_and(|sign| sign.is_alphanumeric());
    (is_whole && digits > 0 && digits < size && !is_word).then_some(at + size)
}
