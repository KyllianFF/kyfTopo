//! Le schéma vu par ses liaisons : qui est relié à qui, et les jumeaux.

use super::{Foot, Role, Scope, order, role};
use kyf_model::{CableShape, Medium};
use std::cmp::Ordering;
use std::collections::{BTreeMap, VecDeque};

/// Des jumeaux au plus : une pile plus haute se range en plusieurs morceaux.
const MOST_TWINS: usize = 4;
/// Un équipement relié à plus de switchs que cela ne dit plus lesquels sont jumeaux.
const MOST_SHARED: usize = 12;

/// Un équipement.
pub struct Node {
    /// Son rang dans le document.
    pub rank: usize,
    pub role: Role,
    pub kind: &'static str,
    pub foot: Foot,
    /// Le même, avec son nom à droite : un câble part de lui vers le bas.
    pub aside: Foot,
}

/// Une liaison vers un voisin. Plusieurs câbles entre les deux mêmes équipements n'en font qu'une.
#[derive(Clone, Copy)]
pub struct Tie {
    pub to: usize,
    pub cables: u32,
    /// Vrai pour le lien d'une paire.
    pub paired: bool,
}

/// Les équipements à ranger. Ils sont numérotés par étage, puis par nom : comparer deux numéros suffit à les ordonner.
pub struct Graph {
    pub nodes: Vec<Node>,
    /// Les voisins de chacun, dans l'ordre.
    pub ties: Vec<Vec<Tie>>,
    /// Vrai si les câbles vont d'un bout à l'autre sans angle : droits, ou courbes.
    pub is_straight: bool,
}

impl Graph {
    pub fn new(scope: &Scope) -> Self {
        let devices = scope.document.devices();
        let mut ranks: Vec<usize> = (0..devices.len()).filter(|rank| scope.chosen[*rank]).collect();
        let keys: Vec<(Role, u8)> = devices
            .iter()
            .map(|device| (role(&device.kind), order(&device.kind)))
            .collect();
        ranks.sort_by(|a, b| {
            let (one, other) = (&devices[*a], &devices[*b]);
            let by_name = keys[*a]
                .cmp(&keys[*b])
                .then_with(|| natural(&one.name, &other.name));
            by_name.then_with(|| one.id.as_str().cmp(other.id.as_str()))
        });
        let mut numbers = vec![None; devices.len()];
        for (number, rank) in ranks.iter().enumerate() {
            numbers[*rank] = Some(number);
        }
        let mut ties: Vec<BTreeMap<usize, Tie>> = vec![BTreeMap::new(); ranks.len()];
        let number = |id| numbers[scope.document.rank(id)?];
        for link in scope.document.links() {
            let (Some(a), Some(b)) = (number(&link.a.device), number(&link.b.device)) else {
                continue;
            };
            if a == b {
                continue;
            }
            for (from, to) in [(a, b), (b, a)] {
                let tie = ties[from].entry(to).or_insert(Tie {
                    to,
                    cables: 0,
                    paired: false,
                });
                tie.cables += 1;
                tie.paired |= link.medium == Medium::HighAvailability;
            }
        }
        let node = |rank: &usize| Node {
            rank: *rank,
            role: keys[*rank].0,
            kind: kyf_catalog::find_or_generic(&devices[*rank].kind).key,
            foot: scope.feet[*rank],
            aside: scope.aside[*rank],
        };
        Self {
            is_straight: scope.document.cabling().shape != CableShape::Angled,
            nodes: ranks.iter().map(node).collect(),
            ties: ties
                .into_iter()
                .map(|ties| ties.into_values().collect())
                .collect(),
        }
    }

    /// Les morceaux reliés de ceux que `keeps` garde, par les liaisons que `passes` garde. Chacun est dans l'ordre.
    pub fn pieces(
        &self,
        nodes: &[usize],
        keeps: impl Fn(usize) -> bool,
        passes: impl Fn(usize, usize) -> bool,
    ) -> Vec<Vec<usize>> {
        let mut seen = vec![true; self.nodes.len()];
        for node in nodes.iter().filter(|node| keeps(**node)) {
            seen[*node] = false;
        }
        let mut pieces = Vec::new();
        let mut waiting = VecDeque::new();
        for first in nodes {
            if seen[*first] {
                continue;
            }
            seen[*first] = true;
            waiting.push_back(*first);
            let mut piece = Vec::new();
            while let Some(node) = waiting.pop_front() {
                piece.push(node);
                for tie in &self.ties[node] {
                    if !seen[tie.to] && passes(node, tie.to) {
                        seen[tie.to] = true;
                        waiting.push_back(tie.to);
                    }
                }
            }
            piece.sort_unstable();
            pieces.push(piece);
        }
        pieces
    }

    fn tie(&self, from: usize, to: usize) -> Option<&Tie> {
        let ties = &self.ties[from];
        let at = ties.binary_search_by_key(&to, |tie| tie.to).ok()?;
        ties.get(at)
    }

    /// Réunit les jumeaux parmi ces équipements : deux pare-feu en paire, deux cœurs, une pile de switchs. Chaque groupe est dans
    /// l'ordre, et les groupes aussi.
    pub fn twins(&self, stems: &[usize]) -> Vec<Vec<usize>> {
        let mut group: Vec<Option<usize>> = vec![None; self.nodes.len()];
        for (rank, stem) in stems.iter().enumerate() {
            group[*stem] = Some(rank);
        }
        let mut groups: Vec<Vec<usize>> = stems.iter().map(|stem| vec![*stem]).collect();
        let mut pairs: Vec<(u8, usize, usize)> = Vec::new();
        for stem in stems {
            for tie in self.ties[*stem].iter().filter(|tie| tie.to > *stem) {
                if let Some(strength) = self.twin(*stem, tie.to) {
                    pairs.push((strength, *stem, tie.to));
                }
            }
        }
        // Deux switchs sans lien entre eux, qui se partagent les mêmes équipements plus bas.
        for (node, ties) in self.ties.iter().enumerate() {
            let above: Vec<usize> = ties
                .iter()
                .map(|tie| tie.to)
                .filter(|to| group[*to].is_some() && self.nodes[*to].role < self.nodes[node].role)
                .collect();
            if above.len() > MOST_SHARED {
                continue;
            }
            for (at, one) in above.iter().enumerate() {
                for other in &above[at + 1..] {
                    if let Some(strength) = self.twin(*one, *other) {
                        pairs.push((strength, *one, *other));
                    }
                }
            }
        }
        pairs.sort_unstable();
        pairs.dedup();
        for (_, one, other) in pairs {
            let (Some(one), Some(other)) = (group[one], group[other]) else {
                continue;
            };
            let (into, from) = (one.min(other), one.max(other));
            if into == from || groups[into].len() + groups[from].len() > MOST_TWINS {
                continue;
            }
            let moved = std::mem::take(&mut groups[from]);
            for node in &moved {
                group[*node] = Some(into);
            }
            groups[into].extend(moved);
        }
        groups.retain(|group| !group.is_empty());
        for group in &mut groups {
            group.sort_unstable();
        }
        groups
    }

    /// À quel point deux équipements sont jumeaux, du plus sûr au moins sûr ; `None` s'ils ne le sont pas.
    fn twin(&self, one: usize, other: usize) -> Option<u8> {
        let (a, b) = (&self.nodes[one], &self.nodes[other]);
        if a.role != b.role {
            return None;
        }
        let tie = self.tie(one, other);
        if tie.is_some_and(|tie| tie.paired) {
            return Some(0);
        }
        if a.kind != b.kind {
            return None;
        }
        let common: Vec<usize> = self.ties[one]
            .iter()
            .map(|tie| tie.to)
            .filter(|to| self.tie(other, *to).is_some())
            .collect();
        if tie.is_some() {
            return (!common.is_empty()).then_some(1);
        }
        let all = self.ties[one].len() + self.ties[other].len() - common.len();
        let below = common.iter().any(|node| self.nodes[*node].role > a.role);
        (below && 2 * common.len() >= all).then_some(2)
    }
}

/// L'ordre de deux noms, où « PC 2 » vient avant « PC 10 ».
pub fn natural(one: &str, other: &str) -> Ordering {
    let (mut a, mut b) = (one.trim(), other.trim());
    loop {
        let (Some(first), Some(second)) = (a.chars().next(), b.chars().next()) else {
            // Le plus court d'abord ; puis les majuscules, pour un ordre toujours le même.
            return a.len().cmp(&b.len()).then_with(|| one.cmp(other));
        };
        let order = if first.is_ascii_digit() && second.is_ascii_digit() {
            let ((x, after_a), (y, after_b)) = (digits(a), digits(b));
            (a, b) = (after_a, after_b);
            x.len().cmp(&y.len()).then_with(|| x.cmp(y))
        } else {
            (a, b) = (&a[first.len_utf8()..], &b[second.len_utf8()..]);
            first.to_lowercase().cmp(second.to_lowercase())
        };
        if order != Ordering::Equal {
            return order;
        }
    }
}

/// Le nombre au début d'un texte, sans ses zéros de tête, et ce qui suit.
fn digits(text: &str) -> (&str, &str) {
    let end = text
        .find(|sign: char| !sign.is_ascii_digit())
        .unwrap_or(text.len());
    let (number, after) = text.split_at(end);
    (number.trim_start_matches('0'), after)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_noms_se_suivent_comme_on_les_compte() {
        let mut names = ["PC 10", "pc 2", "PC 1", "PC", "PC 02b", "AP-3"];
        names.sort_by(|a, b| natural(a, b));
        assert_eq!(names, ["AP-3", "PC", "PC 1", "pc 2", "PC 02b", "PC 10"]);
    }
}
