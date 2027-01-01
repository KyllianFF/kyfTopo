//! Les suites de nombres ordinaires d'un texte : « VLAN 10 20 30 40 50 60 », « Ports 01-02-03-04-05-06 ». Elles s'écrivent comme une adresse
//! matérielle, ou comme une adresse IP à tirets, et n'en sont pas.
//!
//! Une suite n'est sûre que si ses nombres montent sans se répéter, et si un mot l'annonce, ou si six nombres au moins sont séparés par des
//! espaces. Tout le reste est un doute, et un doute se masque : une suite en désordre, séparée par des points ou des deux-points, qui
//! commence par zéro, ou que « MAC » précède.

use super::GAP;
use std::ops::Range;

/// Les mots qui annoncent des numéros, sans accents.
const LISTS: [&str; 24] = [
    "baie", "baies", "bureau", "bureaux", "cable", "cables", "etage", "etages", "id", "ids", "port", "ports",
    "prise", "prises", "pvid", "salle", "salles", "tag", "tagged", "tags", "trunk", "untagged", "vlan",
    "vlans",
];
/// Ceux qui annoncent une adresse matérielle, n'importe où devant elle.
const CARDS: [&str; 5] = ["bssid", "mac", "macs", "wwn", "wwpn"];
/// Ceux qui l'annoncent juste devant elle.
const NEXT: [&str; 9] = [
    "adresse",
    "adresses",
    "carte",
    "cartes",
    "ether",
    "hwaddr",
    "lladdr",
    "physique",
    "physiques",
];
/// De petits mots qui n'ont que des lettres de « a » à « f » : « VLAN 10 20 30 40 50 60 de la baie ».
const SMALL: [&str; 4] = ["ca", "ce", "da", "de"];

/// Jusqu'à combien de mots devant elle une suite s'annonce : « Ports du switch 1-2 ».
const NEAR: usize = 3;
/// Jusqu'à combien se cherche « MAC ».
const FAR: usize = 8;
/// Une suite plus courte ne ressemble à aucune adresse.
const LEAST: usize = 3;
/// Une adresse matérielle a six paires.
const SIX: usize = 6;
/// Le plus grand numéro de VLAN. Aucun port n'en a de plus grand.
const MOST: u16 = 4094;

/// Où sont ces suites.
pub(super) fn lists(text: &[char]) -> Vec<Range<usize>> {
    let mut all = Vec::new();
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
        let words = words_before(text, self.start);
        let is_card = words.iter().any(|word| CARDS.contains(&&**word))
            || words.first().is_some_and(|word| NEXT.contains(&&**word));
        let is_told = words.iter().take(NEAR).any(|word| LISTS.contains(&&**word));
        !is_card && (is_told || self.mark == ' ' && count >= SIX)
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
