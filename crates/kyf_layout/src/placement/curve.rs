//! Une courbe suivie par des morceaux droits : ses cordes seules passeraient parfois à cent unités d'elle.

use kyf_scene::Point;
use kyf_scene::path::{Leg, Path, Step};

/// Écart permis entre la courbe et ses morceaux, dans l'unité du plan : un pixel, au plus près.
const WITHIN: f64 = 0.25;
/// Morceaux ajoutés aux cordes, au plus. Un vrai schéma en demande quelques milliers.
const MAX_CUTS: usize = 500_000;

/// Ce qu'il reste à couper.
pub struct Cuts(usize);

impl Default for Cuts {
    fn default() -> Self {
        Self(MAX_CUTS)
    }
}

impl Cuts {
    /// Rend la fin de chaque morceau de cette étape, qui part de `start`. Une étape droite n'en a qu'un.
    pub fn follow(&mut self, start: Point, leg: &Leg, mut emit: impl FnMut(Point)) {
        match *leg {
            Leg::Curve { from, to, end } if self.0 > 0 => {
                let mut count = 0;
                Step::Cubic(from, to, end).flatten_within(start, WITHIN, |point| {
                    count += 1;
                    emit(point);
                });
                self.0 = self.0.saturating_sub(count - 1);
            }
            Leg::Line(end) | Leg::Curve { end, .. } => emit(end),
            Leg::Corner { corner, .. } => emit(corner),
            Leg::Bridge { .. } => {}
        }
    }

    /// Vrai si des courbes ont pu être prises pour leurs cordes.
    pub fn is_spent(&self) -> bool {
        self.0 == 0
    }

    /// Une courbe lisse par ces points, comme elle se dessine.
    pub fn smooth(&mut self, points: &[Point]) -> Vec<Point> {
        let Some(path) = Path::smooth(points) else {
            return Vec::new();
        };
        let mut found = vec![path.start()];
        for leg in path.legs() {
            let start = found.last().copied().unwrap_or(path.start());
            self.follow(start, leg, |point| found.push(point));
        }
        found
    }
}
