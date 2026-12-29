//! Les câbles à angle, une fois tracés : leurs coins s'arrondissent, et un petit pont enjambe chaque croisement.
//!
//! Entre deux câbles à angle, un croisement oppose un segment horizontal à un vertical : c'est l'horizontal qui
//! passe au-dessus.

use crate::number::distance;
use kyf_scene::Point;
use kyf_scene::path::Path;

/// Rayon d'un coin ; moins, quand un de ses segments est court.
const CORNER: f64 = 8.0;
/// Rayon d'un pont.
const BRIDGE: f64 = 6.0;
/// Plus près que cela d'un bout de segment, un pont mordrait sur le coin ou sur le dessin.
const ROOM: f64 = CORNER + BRIDGE;
/// Deux câbles plus serrés que cela n'ont qu'un pont, sur le premier.
const NEXT_BRIDGE: f64 = 2.0 * BRIDGE + 1.0;
/// Un segment plus droit que cela est horizontal ou vertical.
const FLAT: f64 = 0.5;
/// Ponts d'un document, au plus, et lectures pour les trouver. Un vrai schéma en est très loin. Au-delà, aucun câble
/// n'a de pont : ceux qui en ont et ceux qui n'en ont pas ne se comprendraient pas côte à côte.
const MAX_BRIDGES: usize = 200_000;
const MAX_WORK: usize = 50_000_000;
/// Places dans les bandes, au plus.
const MAX_ENTRIES: usize = 4_000_000;

fn is_horizontal(a: Point, b: Point) -> bool {
    (a.y - b.y).abs() < FLAT && (a.x - b.x).abs() > FLAT
}

fn is_vertical(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < FLAT && (a.y - b.y).abs() > FLAT
}

/// Un segment vertical.
#[derive(Clone, Copy)]
struct Upright {
    x: f64,
    top: f64,
    bottom: f64,
    /// Son câble : ses propres traits ne s'enjambent pas.
    cable: usize,
}

/// Les segments verticaux, de gauche à droite, et par bandes de hauteur.
#[derive(Default)]
pub struct Uprights {
    all: Vec<Upright>,
    top: f64,
    height: f64,
    /// Dans chaque bande, les rangs de ses segments.
    bands: Vec<Vec<u32>>,
    work: usize,
    bridges: usize,
    /// Vrai si une limite est atteinte : il manque des ponts.
    spent: bool,
}

impl Uprights {
    /// Relève les segments verticaux de ces tracés, chacun avec le numéro de son câble.
    pub fn new<'a>(traces: impl Iterator<Item = (usize, &'a [Point])>) -> Self {
        Self::with_room(traces, MAX_ENTRIES)
    }

    /// `room` : places dans les bandes, au plus.
    fn with_room<'a>(traces: impl Iterator<Item = (usize, &'a [Point])>, room: usize) -> Self {
        let mut all: Vec<Upright> = Vec::new();
        for (cable, trace) in traces {
            let ends = trace.windows(2).map(|ends| (ends[0], ends[1]));
            all.extend(ends.filter(|(a, b)| is_vertical(*a, *b)).map(|(a, b)| Upright {
                x: a.x,
                top: a.y.min(b.y),
                bottom: a.y.max(b.y),
                cable,
            }));
        }
        let top = all
            .iter()
            .map(|upright| upright.top)
            .fold(f64::INFINITY, f64::min);
        let bottom = all
            .iter()
            .map(|upright| upright.bottom)
            .fold(f64::NEG_INFINITY, f64::max);
        let mut found = Self {
            top,
            height: 64f64.max((bottom - top) / 4096.0),
            ..Self::default()
        };
        if all.is_empty() {
            return found;
        }
        // Des bandes assez hautes pour que leur nombre reste borné, même si chaque segment les traverse toutes. Une seule
        // bande est la fin : la hauteur double, elle y arrive toujours.
        let places = |found: &Self| -> usize {
            let bands = |one: &Upright| found.band(one.bottom) - found.band(one.top) + 1;
            all.iter().map(bands).sum()
        };
        while places(&found) > room {
            if found.band(bottom) == 0 {
                found.spent = true;
                return found;
            }
            found.height *= 2.0;
        }
        all.sort_by(|a, b| a.x.total_cmp(&b.x));
        found.bands = vec![Vec::new(); found.band(bottom) + 1];
        for (rank, upright) in all.iter().enumerate() {
            for band in found.band(upright.top)..=found.band(upright.bottom) {
                found.bands[band].push(rank as u32);
            }
        }
        found.all = all;
        found
    }

    /// Vrai si une limite est atteinte : il manque des ponts.
    pub fn is_spent(&self) -> bool {
        self.spent
    }

    fn band(&self, y: f64) -> usize {
        ((y - self.top) / self.height) as usize
    }

    /// Les ponts du segment horizontal de `a` à `b`, dans le sens où on le suit.
    fn cross(&mut self, cable: usize, a: Point, b: Point, mut found: impl FnMut(f64)) {
        if a.y < self.top || self.spent {
            return;
        }
        let Some(band) = self.bands.get(self.band(a.y)) else {
            return;
        };
        let all = &self.all;
        let x = |rank: &u32| all[*rank as usize].x;
        let (left, right) = (a.x.min(b.x) + ROOM, a.x.max(b.x) - ROOM);
        let start = band.partition_point(|one| x(one) <= left);
        let end = band.partition_point(|one| x(one) < right);
        let mut rest = band.get(start..end).unwrap_or_default();
        let ahead = b.x > a.x;
        while let Some((next, others)) = if ahead {
            rest.split_first()
        } else {
            rest.split_last()
        } {
            if self.work == MAX_WORK {
                self.spent = true;
                return;
            }
            self.work += 1;
            rest = others;
            let next = all[*next as usize];
            // Un vrai croisement : l'autre continue des deux côtés.
            if next.cable == cable || a.y <= next.top + BRIDGE || a.y >= next.bottom - BRIDGE {
                continue;
            }
            if self.bridges == MAX_BRIDGES {
                self.spent = true;
                return;
            }
            self.bridges += 1;
            found(next.x);
            rest = if ahead {
                &rest[rest.partition_point(|one| x(one) - next.x < NEXT_BRIDGE)..]
            } else {
                &rest[..rest.partition_point(|one| next.x - x(one) >= NEXT_BRIDGE)]
            };
        }
    }
}

/// Le dessin d'un tracé à angle : coins arrondis, et un pont au-dessus de chaque autre câble. `None` sans aucun point.
pub fn rounded(trace: &[Point], cable: usize, uprights: &mut Uprights) -> Option<Path> {
    let mut path = Path::new(*trace.first()?);
    for (rank, ends) in trace.windows(2).enumerate() {
        let (a, b, next) = (ends[0], ends[1], trace.get(rank + 2).copied());
        let before = distance(a, b);
        if before < 0.01 {
            continue;
        }
        if is_horizontal(a, b) {
            uprights.cross(cable, a, b, |x| path.bridge(Point::new(x, a.y), BRIDGE));
        }
        let after = next.map_or(0.0, |next| distance(b, next));
        // Un coin prend au plus la moitié de chacun de ses deux segments.
        let radius = CORNER.min(before / 2.0).min(after / 2.0);
        match next {
            Some(next) if radius >= 0.5 => {
                let toward = |to: Point, length: f64| {
                    Point::new(
                        b.x + (to.x - b.x) / length * radius,
                        b.y + (to.y - b.y) / length * radius,
                    )
                };
                path.corner(toward(a, before), b, toward(next, after));
            }
            _ => path.line_to(b),
        }
    }
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un segment vertical par câble, l'un à côté de l'autre, puis un horizontal qui les croise tous.
    fn fence(count: usize) -> Vec<Vec<Point>> {
        let post = |rank: usize| {
            let x = rank as f64 * 20.0;
            vec![Point::new(x, -5_000.0), Point::new(x, 5_000.0)]
        };
        let rail = vec![
            Point::new(-100.0, 0.0),
            Point::new(count as f64 * 20.0 + 100.0, 0.0),
        ];
        (0..count).map(post).chain([rail]).collect()
    }

    #[test]
    fn trop_de_segments_verticaux_ne_bouclent_pas_et_ne_donnent_aucun_pont() {
        let traces = fence(30);
        let lines = || traces.iter().map(Vec::as_slice).enumerate();
        // Assez de place pour une seule bande : les bandes grandissent jusque-là, et tous les ponts y sont.
        let mut enough = Uprights::with_room(lines(), 30);
        assert_eq!((enough.is_spent(), enough.bands.len()), (false, 1));
        assert_eq!(rounded(&traces[30], 30, &mut enough).unwrap().bridges(), 30);
        // Plus de segments que de places, même dans une seule bande.
        let mut full = Uprights::with_room(lines(), 29);
        assert!(full.is_spent());
        assert_eq!(rounded(&traces[30], 30, &mut full).unwrap().bridges(), 0);
    }
}
