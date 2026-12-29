//! Des éléments rangés par clé, les groupes dans l'ordre où leur clé apparaît.

use std::collections::HashMap;
use std::hash::Hash;

/// Des groupes de rangs, sans une liste par groupe.
#[derive(Debug, Default)]
pub struct Groups {
    ends: Vec<usize>,
    members: Vec<usize>,
}

impl Groups {
    /// Range chaque élément sous sa clé. Dans un groupe, l'ordre reçu est gardé.
    pub fn new<K: Hash + Eq>(items: impl IntoIterator<Item = (K, usize)>) -> Self {
        let mut ranks: HashMap<K, usize> = HashMap::new();
        let mut placed: Vec<(usize, usize)> = items
            .into_iter()
            .map(|(key, item)| {
                let next = ranks.len();
                (*ranks.entry(key).or_insert(next), item)
            })
            .collect();
        placed.sort_by_key(|(group, _)| *group);
        let mut ends = Vec::with_capacity(ranks.len());
        for (rank, (group, _)) in placed.iter().enumerate() {
            if ends.len() == *group {
                ends.push(rank);
            }
            if let Some(end) = ends.last_mut() {
                *end = rank + 1;
            }
        }
        Self {
            ends,
            members: placed.into_iter().map(|(_, item)| item).collect(),
        }
    }

    /// Vrai sans aucun groupe.
    pub fn is_empty(&self) -> bool {
        self.ends.is_empty()
    }

    /// Les groupes, aucun vide.
    pub fn iter(&self) -> impl Iterator<Item = &[usize]> {
        let starts = std::iter::once(0).chain(self.ends.iter().copied());
        starts
            .zip(&self.ends)
            .filter_map(|(start, end)| self.members.get(start..*end))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_groupes_suivent_l_ordre_d_arrivee() {
        let groups = Groups::new([("b", 4), ("a", 1), ("b", 2), ("c", 9), ("a", 0)]);
        let all: Vec<&[usize]> = groups.iter().collect();
        assert_eq!(all, [&[4, 2][..], &[1, 0], &[9]]);
        assert!(Groups::new(Vec::<(u8, usize)>::new()).is_empty());
    }
}
