//! Les suites de nombres ordinaires d'un texte : « VLAN 10 20 30 40 50 60 », « Ports 01-02-03-04-05-06 ». Elles s'écrivent comme une adresse
//! matérielle, ou comme une adresse IP à tirets, et n'en sont pas.
//!
//! Une suite n'est sûre que si ses nombres montent sans se répéter, et si un mot l'annonce, ou si six nombres au moins sont séparés par des
//! espaces. Tout le reste est un doute, et un doute se masque : une suite en désordre, séparée par des points ou des deux-points, qui
//! commence par zéro, ou que « MAC » précède. Des numéros de baie (« A1 A2 B1 »), des dates et des heures restent aussi.

use super::GAP;
use super::broken::{Groups, SMALL};
use super::cards::hex;
use std::ops::Range;

/// Les mots qui annoncent des numéros, sans accents.
const LISTS: [&str; 30] = [
    "armoire", "armoires", "baie", "baies", "bureau", "bureaux", "cable", "cables", "etage", "etages", "id",
    "ids", "port", "ports", "prise", "prises", "pvid", "rack", "racks", "salle", "salles", "slot", "slots",
    "tag", "tagged", "tags", "trunk", "untagged", "vlan", "vlans",
];
/// Ceux qui annoncent une adresse matérielle, n'importe où devant elle.
const CARDS: [&str; 5] = ["bssid", "mac", "macs", "wwn", "wwpn"];
/// Ceux qui l'annoncent juste devant elle.
const NEXT: [&str; 12] = [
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

/// Ceux qui précèdent une date.
const DAYS: [&str; 3] = ["au", "du", "le"];

/// Jusqu'à combien de mots devant elle une suite s'annonce : « Ports du switch 1-2 ».
const NEAR: usize = 3;
/// Jusqu'à combien se cherche « MAC ».
const FAR: usize = 8;
/// Jusqu'à combien il se cherche après elle : « 345678901234 est la MAC du port ».
const AFTER: usize = 3;
/// Une suite plus courte ne ressemble à aucune adresse.
const LEAST: usize = 3;
/// Une adresse matérielle a six paires.
const SIX: usize = 6;
/// Le plus grand numéro de VLAN. Aucun port n'en a de plus grand.
const MOST: u16 = 4094;

/// Où sont ces suites.
pub(super) fn lists(text: &[char]) -> Vec<Range<usize>> {
    let mut all = groups(text);
    let mut at = 0;
    while at < text.len() {
        if !text[at].is_ascii_digit() {
            at += 1;
            continue;
        }
        let run = Run::at(text, at);
        if run.is_list(text) {
            all.push(at..run.end);
        }
        // Son dernier nombre peut en commencer une autre, séparée autrement.
        at = if run.numbers.len() > 1 { run.last } else { run.end };
    }
    all
}

/// Vrai si l'une de ces suites touche cette place.
pub(super) fn is_listed(lists: &[Range<usize>], own: &Range<usize>) -> bool {
    lists
        .iter()
        .any(|list| list.start < own.end && own.start < list.end)
}

/// Les suites de groupes de deux signes, quoi qui les sépare : des baies, des dates, des heures, et des numéros qui montent.
fn groups(text: &[char]) -> Vec<Range<usize>> {
    let (mut all, mut at) = (Vec::new(), 0);
    while at < text.len() {
        let is_start = at == 0 || !text[at - 1].is_alphanumeric();
        let own = Groups::read(text, if is_start { at } else { text.len() }, 2);
        let range = at..own.end();
        let is_apart = !text.get(range.end).is_some_and(|sign| sign.is_alphanumeric());
        if own.len() >= LEAST && is_apart && is_ordinary(text, &own, &range) {
            all.push(range.clone());
        }
        // La fin d'une suite de groupes n'en est pas une autre : « 10:00:01 » dans « 02:00:5e:10:00:01 ».
        at = range.end.max(at + 1);
    }
    all
}

fn is_ordinary(text: &[char], own: &Groups, range: &Range<usize>) -> bool {
    let is_mixed = own.gaps.iter().any(|gap| *gap != own.gaps[0]);
    // « MAC relevée le 01-02-27 10:20:30 » est une date ; « MAC : 01-02-27 10:20:30 » est un doute.
    if own.are_dates(text) && (is_mixed || own.len() == LEAST) {
        let words = words_before(text, range.start);
        let is_day = words.first().is_some_and(|word| DAYS.contains(&&**word));
        return is_day || !is_hinted(text, range);
    }
    let is_list = own.are_racks(text) || (is_mixed || own.gaps[0].mark == ' ') && own.go_up(text);
    is_list && is_told(text, range.start) && !is_hinted(text, range)
}

/// Vrai si un mot annonce des numéros devant cette place.
fn is_told(text: &[char], start: usize) -> bool {
    let words = words_before(text, start);
    words.iter().take(NEAR).any(|word| LISTS.contains(&&**word))
}

/// Vrai si un mot proche dit que c'est une adresse matérielle : devant elle, ou derrière s'il n'en annonce pas une autre.
pub(super) fn is_hinted(text: &[char], own: &Range<usize>) -> bool {
    let words = words_before(text, own.start);
    if words.iter().any(|word| CARDS.contains(&&**word))
        || words.first().is_some_and(|word| NEXT.contains(&&**word))
    {
        return true;
    }
    // « VLAN 10 20 30 40 50 60, filtrage MAC actif » parle d'autre chose.
    let most = if is_told(text, own.start) { 1 } else { AFTER };
    let mut at = own.end;
    for _ in 0..most {
        let gap = text[at..].iter().take_while(|sign| !sign.is_alphanumeric());
        let from = at + gap.count();
        if from == at || from - at > GAP {
            return false;
        }
        at = from
            + text[from..]
                .iter()
                .take_while(|sign| sign.is_alphanumeric())
                .count();
        let word: String = text[from..at].iter().collect();
        if CARDS.contains(&&*word) {
            let gap = text[at..].iter().take_while(|sign| !sign.is_alphanumeric());
            let next = at + gap.count();
            let size = hex(text[next..].iter());
            let is_end = text.get(next + size).is_none_or(|sign| !sign.is_alphanumeric());
            return !(size > 1 && is_end && text[next..next + size].iter().any(char::is_ascii_digit));
        }
    }
    false
}

/// Des nombres d'affilée, séparés par le même signe.
struct Run {
    numbers: Vec<Range<usize>>,
    mark: char,
    start: usize,
    /// Où commence le dernier, et où il finit.
    last: usize,
    end: usize,
}

impl Run {
    fn at(text: &[char], start: usize) -> Self {
        let number = |at: usize| at..at + digits(text, at);
        let first = number(start);
        let mark = text.get(first.end).copied().unwrap_or_default();
        let (mut last, mut numbers) = (first.clone(), vec![first]);
        while matches!(mark, ' ' | '-' | '_') && text.get(last.end) == Some(&mark) {
            let next = number(last.end + 1);
            if next.is_empty() {
                break;
            }
            last = next.clone();
            numbers.push(next);
        }
        Self {
            numbers,
            mark,
            start,
            last: last.start,
            end: last.end,
        }
    }

    fn is_list(&self, text: &[char]) -> bool {
        let count = self.numbers.len();
        if count < LEAST || !self.is_apart(text) {
            return false;
        }
        let value = |own: &Range<usize>| text[own.clone()].iter().collect::<String>().parse::<u16>();
        let Ok(values) = self.numbers.iter().map(value).collect::<Result<Vec<u16>, _>>() else {
            return false;
        };
        let goes_up = values.is_sorted_by(|one, next| one < next);
        if !goes_up || values[0] == 0 || values[count - 1] > MOST {
            return false;
        }
        // « vlan-10-20-35-40 » peut être une adresse IP, et un cinquième nombre son masque : ceux d'une suite sont alors à égale distance.
        let has_zero = self.numbers.iter().any(|own| text[own.start] == '0');
        let is_even = values.windows(3).all(|own| own[1] - own[0] == own[2] - own[1]);
        let may_be_address = (4..SIX).contains(&count) && self.mark != ' ' && values[3] <= 255 && !has_zero;
        if may_be_address && !is_even {
            return false;
        }
        !is_hinted(text, &(self.start..self.end))
            && !self.is_broken(text)
            && (is_told(text, self.start) || self.mark == ' ' && count >= SIX)
    }

    /// Vrai si, avec ce qui la précède ou la suit, elle fait une adresse aux séparateurs mêlés : « Port 11-22-33 5a:b4:9f ».
    fn is_broken(&self, text: &[char]) -> bool {
        if self.numbers.iter().any(|own| own.len() != 2) {
            return false;
        }
        let is_whole = |own: &Groups| {
            let is_list = || own.go_up(text) || own.are_lists(text) || own.are_dates(text);
            matches!(own.len(), SIX | 8)
                && (own.has_letters(text) || own.values(text).is_some() && !is_list())
        };
        // Jusqu'à cinq groupes avant elle.
        let before = (self.start.saturating_sub(5 * 5)..self.start).filter(|at| {
            let is_start = *at == 0 || !text[at - 1].is_alphanumeric();
            is_start && text[*at].is_ascii_hexdigit()
        });
        let mut all = before.chain([self.start]).map(|at| Groups::read(text, at, 2));
        all.any(|own| own.end() >= self.end && is_whole(&own))
    }

    /// Vrai si rien de ce qui la touche n'en fait le morceau d'une adresse : « 10-20-30-40-50-6a ».
    fn is_apart(&self, text: &[char]) -> bool {
        let before = text[..self.start].iter().rev();
        let after = text[self.end..].iter();
        !self.goes_on(before, true) && !self.goes_on(after, false)
    }

    /// Vrai si une adresse peut continuer de ce côté-là. `signs` : ce qui suit, ou ce qui précède, à rebours.
    fn goes_on<'a>(&self, signs: impl Iterator<Item = &'a char>, is_before: bool) -> bool {
        let mut signs = signs.copied().peekable();
        let Some(next) = signs.next_if(|sign| !sign.is_alphanumeric()) else {
            // Collée à un mot, elle peut commencer, pas finir : « vlans10-20-30 », « 10-20-30eth0 ». Le « e4 » de « e4 47 53 » est une paire.
            let own = word(&mut signs);
            let first = self.numbers[0].len();
            let is_led = own.first().is_some_and(char::is_ascii_hexdigit)
                && (first == 1 || own.len() + first == 4 && own.iter().all(char::is_ascii_hexdigit));
            return if is_before { is_led } else { !own.is_empty() };
        };
        let own = word(&mut signs);
        if next != self.mark {
            return matches!(next, ':' | '.') && !own.is_empty() && own.iter().all(char::is_ascii_hexdigit);
        }
        if !is_pair(&own) {
            return false;
        }
        // « 10 20 30 40 50 60 de la baie » ; mais « 12 23 95 ce 04 89 3f » est une adresse, et « 10 20 30 40 50 de » peut l'être.
        let mut small: String = own.iter().collect();
        if is_before {
            small = own.iter().rev().collect();
        }
        let is_last = signs.next_if_eq(&self.mark).is_none() || !is_pair(&word(&mut signs));
        let is_word =
            self.mark == ' ' && self.numbers.len() != SIX - 1 && is_last && SMALL.contains(&&*small);
        !is_word
    }
}

/// Le mot qui commence là.
fn word(signs: &mut std::iter::Peekable<impl Iterator<Item = char>>) -> Vec<char> {
    std::iter::from_fn(|| signs.next_if(|sign| sign.is_alphanumeric())).collect()
}

/// Vrai si ce mot peut être une ou deux paires d'une adresse.
fn is_pair(word: &[char]) -> bool {
    matches!(word.len(), 2 | 4) && word.iter().all(char::is_ascii_hexdigit)
}

/// Combien de chiffres d'affilée commencent là.
fn digits(text: &[char], at: usize) -> usize {
    let own = text.get(at..).unwrap_or_default().iter();
    own.take_while(|sign| sign.is_ascii_digit()).count()
}

/// Les mots et les nombres devant cette place, le plus proche d'abord. Un nombre collé à un mot en est un autre : « vlan10 ».
fn words_before(text: &[char], start: usize) -> Vec<String> {
    let mut all = Vec::new();
    let mut at = start;
    while all.len() < FAR {
        let gap = text[..at].iter().rev().take_while(|sign| !sign.is_alphanumeric());
        let gap = gap.count();
        if gap > GAP || gap == at {
            break;
        }
        at -= gap;
        let is_digit = text[at - 1].is_ascii_digit();
        let own = text[..at].iter().rev();
        let own = own.take_while(|sign| sign.is_alphanumeric() && sign.is_ascii_digit() == is_digit);
        let size = own.count();
        all.push(text[at - size..at].iter().collect());
        at -= size;
    }
    all
}
