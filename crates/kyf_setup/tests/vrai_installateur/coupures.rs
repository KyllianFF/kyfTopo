//! À quels moments arrêter net un programme, quand on ne sait pas combien de temps il durera : la première fois est parfois bien plus longue
//! que les suivantes.

use std::collections::BTreeSet;
use std::time::Duration;

/// Les essais de plus, pour ceux qui finissent avant d'être arrêtés.
const SPARE: u32 = 8;

/// Des arrêts répartis sur la durée du programme : la plus courte vue jusque-là.
pub struct Cuts {
    shortest: Duration,
    count: u32,
    rank: u32,
    tries: u32,
    /// Les moments des arrêts réussis, en millisecondes.
    moments: BTreeSet<u128>,
}

impl Cuts {
    /// `count` arrêts. `first` : ce qu'a duré le programme, une première fois.
    pub fn new(first: Duration, count: u32) -> Self {
        Self {
            shortest: first,
            count,
            rank: 0,
            tries: 0,
            moments: BTreeSet::new(),
        }
    }

    /// Le moment du prochain arrêt. `None` : tous sont faits, ou trop ont été manqués.
    pub fn next_moment(&mut self) -> Option<Duration> {
        if self.rank == self.count || self.tries == self.count + SPARE {
            return None;
        }
        self.tries += 1;
        Some(self.shortest * self.rank / self.count)
    }

    /// Ce qui s'est passé à ce moment. `ended` : le programme avait fini avant, en tant de temps. L'arrêt est alors à refaire, plus tôt.
    pub fn note(&mut self, moment: Duration, ended: Option<Duration>) {
        if let Some(ended) = ended {
            self.shortest = self.shortest.min(ended);
        } else {
            self.moments.insert(moment.as_millis());
            self.rank += 1;
        }
    }

    /// Combien d'arrêts, tous à des moments différents.
    pub fn moments(&self) -> usize {
        self.moments.len()
    }

    /// Combien de programmes lancés.
    pub fn tries(&self) -> u32 {
        self.tries
    }

    pub fn shortest(&self) -> Duration {
        self.shortest
    }
}
