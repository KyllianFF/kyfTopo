//! La façade d'un équipement : ses ports rangés comme sur l'appareil, et non comme dans la liste.
//!
//! Deux rangées, les impairs en haut, le pair suivant dessous. Le numéro donne la place, pas le rang : un port absent laisse la sienne.
//! Chaque série (« 1/0/ », « 2/0/ », « Te1/0/ ») a son bloc. Un port sans numéro, ou seul de sa série, se range après elles, à son nom.
//!
//! Une série dont le plus grand numéro ne passe pas la huitième prise n'a qu'une rangée, comme un petit appareil ou les montants d'un switch.
//! Le numéro compte, pas le nombre de ports : un switch de 24 dont il reste six ports garde ses deux rangées.
//!
//! Une interface sans prise n'y est pas : voir [`PortLine::is_socket`].

use super::PortLine;
use kyf_model::fold;
use std::collections::{BTreeMap, HashMap, btree_map::Entry};

/// La dernière prise d'une série qui tient sur une rangée.
const SMALL: u32 = 8;
/// Deux rangées de six : là où un switch laisse un petit espace.
const GROUP: u32 = 6;
/// Un nom court : il tient sur sa prise.
const MOST_LETTERS: usize = 8;

/// La façade.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Front {
    /// Les ports à numéro, série par série.
    pub series: Vec<Series>,
    /// Les autres, chacun à son nom entier.
    pub names: Vec<Socket>,
}

/// Des ports dont le nom ne change que par le dernier numéro.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Series {
    /// Ce qu'ils ont en commun : « 1/0 ».
    pub name: String,
    /// Combien de rangées : une ou deux.
    pub rows: usize,
    /// Vrai si la première colonne n'a qu'un port 0, posé devant les autres.
    pub has_zero_ahead: bool,
    /// De gauche à droite.
    pub columns: Vec<Column>,
}

/// Un port au-dessus de l'autre. `None` : sa place reste vide.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Column {
    /// En haut, puis en bas.
    pub ports: [Option<Socket>; 2],
    /// Un petit espace avant elle.
    pub is_apart: bool,
}

/// Une prise.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Socket {
    /// Son rang dans la liste des ports.
    pub line: usize,
    /// Ce qui s'écrit dessus : son numéro, ou son nom.
    pub text: String,
}

/// Le début d'un nom, puis son dernier numéro. `None` s'il ne finit pas par un numéro.
fn split(name: &str) -> Option<(&str, &str, u32)> {
    let start = name.trim_end_matches(|sign: char| sign.is_ascii_digit());
    let digits = name.strip_prefix(start)?;
    Some((start, digits, digits.parse().ok()?))
}

type Numbered<'a> = BTreeMap<u32, (usize, &'a str)>;

/// La première prise d'une série s'appelle 0 ou 1.
///
/// Une série de 0 à 23 compte depuis 0, qui est alors au-dessus de 1. Mais un 0 ajouté à une série de 1 à 24 ne retourne pas ses rangées : son
/// plus grand numéro est pair, elle compte depuis 1, et le 0 passe devant.
fn base(ports: &Numbered<'_>) -> u32 {
    let last = ports.keys().next_back().copied().unwrap_or_default();
    let counts_from_zero = ports.contains_key(&0) && (last < SMALL || last % 2 == 1);
    u32::from(!counts_from_zero)
}

/// Vrai si une rangée suffit.
fn is_short(ports: &Numbered<'_>) -> bool {
    let last = ports.keys().next_back();
    last.is_none_or(|last| last - base(ports) < SMALL)
}

/// Range les prises de ces ports, donnés dans l'ordre de la liste. Aucune ne manque.
pub fn front(lines: &[PortLine]) -> Front {
    let mut series: Vec<(&str, Numbered<'_>)> = Vec::new();
    let mut ranks: HashMap<String, usize> = HashMap::new();
    let mut alone = Vec::new();
    let sockets = || lines.iter().enumerate().filter(|(_, line)| line.is_socket);
    for (rank, line) in sockets() {
        let Some((start, digits, number)) = split(&line.name) else {
            alone.push(rank);
            continue;
        };
        let own = *ranks.entry(fold(start)).or_insert(series.len());
        if own == series.len() {
            series.push((start, Numbered::new()));
        }
        let Some((_, ports)) = series.get_mut(own) else {
            continue;
        };
        // Un numéro déjà pris : sa place ne se partage pas.
        match ports.entry(number) {
            Entry::Vacant(place) => _ = place.insert((rank, digits)),
            Entry::Occupied(_) => alone.push(rank),
        }
    }
    let whole = |rank: usize| {
        let name = lines.get(rank).map(|line| line.name.clone());
        Socket {
            line: rank,
            text: name.unwrap_or_default(),
        }
    };
    // « wan, lan1, lan2, x1 » : quelques prises à leur nom, que l'on lit d'un coup.
    let is_word = |line: &PortLine| {
        let start = split(&line.name).map_or(&*line.name, |(start, ..)| start);
        !start.chars().any(|sign| !sign.is_alphabetic()) && line.name.chars().count() <= MOST_LETTERS
    };
    let is_mixed = series.len() > 1 || !alone.is_empty();
    let is_one_row = series.iter().all(|(_, ports)| is_short(ports));
    let is_small = sockets().count() <= SMALL as usize;
    if is_mixed && is_one_row && is_small && sockets().all(|(_, line)| is_word(line)) {
        return Front {
            series: Vec::new(),
            names: sockets().map(|(rank, _)| whole(rank)).collect(),
        };
    }
    let (pairs, single): (Vec<_>, Vec<_>) = series.into_iter().partition(|(_, ports)| ports.len() > 1);
    let single = single.iter().flat_map(|(_, ports)| ports.values());
    alone.extend(single.map(|(rank, _)| *rank));
    alone.sort_unstable();
    Front {
        series: pairs.iter().map(|(start, ports)| block(start, ports)).collect(),
        names: alone.into_iter().map(whole).collect(),
    }
}

/// Une série, sur une ou deux rangées.
///
/// Une place vide se garde pour un port absent. Mais plus d'un groupe de colonnes vides à la suite s'enlève ; et toutes s'enlèvent s'il y en a
/// plus que de colonnes servies, à un groupe près : « 1 » et « 4000 » se touchent, séparés par un petit espace.
fn block(start: &str, ports: &Numbered<'_>) -> Series {
    let (base, rows) = (base(ports), if is_short(ports) { 1 } else { 2 });
    let mut used: BTreeMap<u32, [Option<Socket>; 2]> = BTreeMap::new();
    let socket = |(rank, text): &(usize, &str)| Socket {
        line: *rank,
        text: (*text).to_owned(),
    };
    for (number, port) in ports.range(base..) {
        let place = number - base;
        let column = used.entry(place / rows).or_default();
        if let Some(own) = column.get_mut((place % rows) as usize) {
            *own = Some(socket(port));
        }
    }
    let gaps = || {
        let before = [None].into_iter().chain(used.keys().copied().map(Some));
        used.keys()
            .zip(before)
            .map(|(column, before)| column - before.map_or(0, |before| before + 1))
    };
    let kept: u32 = gaps().filter(|gap| *gap <= GROUP).sum();
    let is_sparse = kept as usize > used.len() + GROUP as usize;
    let gaps: Vec<u32> = gaps().collect();
    let mut columns = Vec::new();
    let mut last = None;
    for ((place, ports), gap) in used.into_iter().zip(gaps) {
        let first = if gap > GROUP || is_sparse {
            place
        } else {
            place - gap
        };
        for empty in first..place {
            push(&mut columns, &mut last, empty, Default::default());
        }
        push(&mut columns, &mut last, place, ports);
    }
    let name = start.trim_end_matches(|sign: char| !sign.is_alphanumeric());
    if rows == 1 {
        columns
            .iter_mut()
            .for_each(|column: &mut Column| column.is_apart = false);
    }
    let ahead = ports.get(&0).filter(|_| base > 0);
    if let Some(zero) = ahead {
        if let Some(first) = columns.first_mut() {
            first.is_apart = true;
        }
        let ports = [Some(socket(zero)), None];
        columns.insert(
            0,
            Column {
                ports,
                is_apart: false,
            },
        );
    }
    Series {
        name: if name.is_empty() { "Ports" } else { name }.to_owned(),
        rows: rows as usize,
        has_zero_ahead: ahead.is_some(),
        columns,
    }
}

fn push(columns: &mut Vec<Column>, last: &mut Option<u32>, place: u32, ports: [Option<Socket>; 2]) {
    let group = place / GROUP;
    columns.push(Column {
        ports,
        is_apart: last.is_some_and(|last| last != group),
    });
    *last = Some(group);
}
