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
/// Sauf si un câble superposé a un pont exactement là : le coin se resserre alors, jusqu'à ce rayon. Sans cela, l'un
/// ferait un pont et l'autre, qui tourne juste après, passerait tout droit dessous.
const TIGHT: f64 = 2.0;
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
struct Uprights {
    all: Vec<Upright>,
    top: f64,
    height: f64,
    /// Dans chaque bande, les rangs de ses segments.
    bands: Vec<Vec<u32>>,
    /// Vrai s'il y en a trop : aucun n'est rangé.
    spent: bool,
}

impl Uprights {
    /// Relève les segments verticaux de ces tracés, chacun avec le numéro de son câble. `room` : places dans les bandes, au
    /// plus.
    fn new(traces: &[(usize, &[Point])], room: usize) -> Self {
        let mut all: Vec<Upright> = Vec::new();
        for (cable, trace) in traces.iter().copied() {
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

    fn band(&self, y: f64) -> usize {
        ((y - self.top) / self.height) as usize
    }

    /// Les segments d'une bande qu'un horizontal peut enjamber, de gauche à droite.
    fn near(&self, a: Point, b: Point) -> &[u32] {
        if a.y < self.top || self.spent {
            return &[];
        }
        let Some(band) = self.bands.get(self.band(a.y)) else {
            return &[];
        };
        let x = |rank: &u32| self.all[*rank as usize].x;
        let (left, right) = (a.x.min(b.x) + ROOM, a.x.max(b.x) - ROOM);
        let start = band.partition_point(|one| x(one) <= left);
        let end = band.partition_point(|one| x(one) < right);
        band.get(start..end).unwrap_or_default()
    }
}

/// Le travail déjà fait, et les ponts déjà posés.
#[derive(Default)]
struct Effort {
    work: usize,
    bridges: usize,
    /// Vrai si une limite est atteinte : il manque des ponts.
    spent: bool,
}

impl Effort {
    /// Les ponts du segment horizontal de `a` à `b`, dans le sens où on le suit, au-dessus des verticaux des deux listes.
    fn cross(&mut self, lists: [&Uprights; 2], cable: usize, a: Point, b: Point, mut found: impl FnMut(f64)) {
        if self.spent {
            return;
        }
        let ahead = b.x > a.x;
        let mut rest = lists.map(|list| list.near(a, b));
        loop {
            let next = |list: usize| {
                let ranks = rest[list];
                let rank = if ahead { ranks.first() } else { ranks.last() }?;
                Some(lists[list].all[*rank as usize])
            };
            let (one, two) = (next(0), next(1));
            let (list, next) = match (one, two) {
                (Some(one), Some(two)) if (two.x < one.x) == ahead && two.x != one.x => (1, two),
                (Some(one), _) => (0, one),
                (None, Some(two)) => (1, two),
                (None, None) => return,
            };
            if self.work == MAX_WORK {
                self.spent = true;
                return;
            }
            self.work += 1;
            rest[list] = if ahead {
                &rest[list][1..]
            } else {
                &rest[list][..rest[list].len() - 1]
            };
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
            for (rest, list) in rest.iter_mut().zip(lists) {
                let x = |rank: &u32| list.all[*rank as usize].x;
                *rest = if ahead {
                    &rest[rest.partition_point(|one| x(one) - next.x < NEXT_BRIDGE)..]
                } else {
                    &rest[..rest.partition_point(|one| next.x - x(one) >= NEXT_BRIDGE)]
                };
            }
        }
    }
}

/// Un pont, avec le rang de son segment dans le tracé.
#[derive(Clone, Copy)]
struct Bridge {
    segment: usize,
    center: Point,
}

/// Les places de tous les ponts, rangée par rangée, au centième.
#[derive(Default)]
struct Places(Vec<(i64, i64)>);

impl Places {
    fn key(point: Point) -> (i64, i64) {
        let hundredth = |value: f64| (value * 100.0).round() as i64;
        (hundredth(point.y), hundredth(point.x))
    }

    fn new(bridges: impl Iterator<Item = Point>) -> Self {
        let mut places: Vec<_> = bridges.map(Self::key).collect();
        places.sort_unstable();
        places.dedup();
        Self(places)
    }

    /// Le pont d'un autre câble le plus éloigné de ce coin, trop près pour la règle habituelle mais pas trop pour un coin
    /// resserré. `way` : de quel côté du coin va le segment.
    fn near(&self, corner: Point, way: f64) -> Option<Point> {
        let at = |away: f64| Self::key(Point::new(corner.x + away * way, corner.y));
        let (one, two) = (at(BRIDGE + TIGHT), at(ROOM));
        let (low, high) = (one.min(two), one.max(two));
        let start = self.0.partition_point(|place| *place < low);
        let end = self.0.partition_point(|place| *place <= high);
        let found = self.0.get(start..end)?;
        let (_, x) = if way > 0.0 { found.last() } else { found.first() }?;
        Some(Point::new(*x as f64 / 100.0, corner.y))
    }
}

/// Le dessin de tracés à angle, chacun donné avec le numéro de son câble : coins arrondis, et un pont au-dessus de chaque
/// autre câble. `None` pour un tracé sans aucun point. Rend aussi `false` s'il y avait trop de croisements : aucun
/// câble n'a alors de pont.
pub fn paths(traces: &[(usize, &[Point])]) -> (Vec<Option<Path>>, bool) {
    paths_within(traces, MAX_ENTRIES)
}

fn paths_within(traces: &[(usize, &[Point])], room: usize) -> (Vec<Option<Path>>, bool) {
    let (paths, _, complete) = paths_over(traces, &Fixed::default(), room);
    (paths, complete)
}

/// Des tracés qui ne bougent plus : d'autres viennent par-dessus.
#[derive(Default)]
pub struct Fixed {
    uprights: Uprights,
    places: Places,
}

impl Fixed {
    /// Le dessin de ces tracés, comme [`paths`], et de quoi en poser d'autres au-dessus.
    pub fn new(traces: &[(usize, &[Point])]) -> (Vec<Option<Path>>, Self) {
        let (paths, fixed, _) = paths_over(traces, &Self::default(), MAX_ENTRIES);
        (paths, fixed)
    }

    /// Le dessin de tracés posés par-dessus : leurs ponts enjambent aussi ceux qui ne bougent plus. Les numéros des câbles
    /// ne doivent pas être ceux des autres.
    pub fn over(&self, traces: &[(usize, &[Point])]) -> (Vec<Option<Path>>, ()) {
        (paths_over(traces, self, MAX_ENTRIES).0, ())
    }
}

fn paths_over(traces: &[(usize, &[Point])], fixed: &Fixed, room: usize) -> (Vec<Option<Path>>, Fixed, bool) {
    let mut uprights = Uprights::new(traces, room);
    let mut effort = Effort {
        spent: uprights.spent || fixed.uprights.spent,
        ..Effort::default()
    };
    let mut all: Vec<(usize, Bridge)> = Vec::new();
    for (line, (cable, trace)) in traces.iter().enumerate() {
        for (segment, ends) in trace.windows(2).enumerate() {
            if is_horizontal(ends[0], ends[1]) {
                effort.cross([&uprights, &fixed.uprights], *cable, ends[0], ends[1], |x| {
                    let center = Point::new(x, ends[0].y);
                    all.push((line, Bridge { segment, center }));
                });
            }
        }
    }
    let complete = !effort.spent;
    if !complete {
        all.clear();
    }
    let places = Places::new(all.iter().map(|(_, bridge)| bridge.center));
    let mut rest = &all[..];
    let mut own: Vec<Bridge> = Vec::new();
    let paths = traces.iter().enumerate().map(|(line, (_, trace))| {
        let (mine, others) = rest.split_at(rest.partition_point(|(owner, _)| *owner == line));
        rest = others;
        own.clear();
        own.extend(mine.iter().map(|(_, bridge)| *bridge));
        shared(trace, [&places, &fixed.places], &mut own);
        rounded(trace, &own)
    });
    let paths = paths.collect();
    uprights.spent = !complete;
    (paths, Fixed { uprights, places }, complete)
}

/// Ajoute les ponts qu'un câble superposé a près d'un coin de ce tracé.
fn shared(trace: &[Point], places: [&Places; 2], bridges: &mut Vec<Bridge>) {
    if places.iter().all(|places| places.0.is_empty()) {
        return;
    }
    let last = trace.len().saturating_sub(2);
    for (segment, ends) in trace.windows(2).enumerate() {
        let (a, b) = (ends[0], ends[1]);
        if !is_horizontal(a, b) {
            continue;
        }
        let way = (b.x - a.x).signum();
        for (corner, other, way) in [(a, b, way), (b, a, -way)] {
            let is_corner = |end: Point| if end == a { segment > 0 } else { segment < last };
            if !is_corner(corner) {
                continue;
            }
            let near = places.iter().filter_map(|places| places.near(corner, way));
            let far = |a: &Point, b: &Point| distance(corner, *a).total_cmp(&distance(corner, *b));
            let Some(center) = near.max_by(far) else {
                continue;
            };
            let air = if is_corner(other) { BRIDGE + TIGHT } else { ROOM };
            let start = bridges.partition_point(|bridge| bridge.segment < segment);
            let end = bridges.partition_point(|bridge| bridge.segment <= segment);
            let own = &bridges[start..end];
            // Il tient aussi à l'autre bout, et n'en touche pas un autre.
            if (other.x - center.x) * way < air
                || own.iter().any(|one| distance(one.center, center) < NEXT_BRIDGE)
            {
                continue;
            }
            let rank = if corner == a { start } else { end };
            bridges.insert(rank, Bridge { segment, center });
        }
    }
}

/// Le dessin d'un tracé à angle, avec ces ponts, dans l'ordre où on les rencontre.
fn rounded(trace: &[Point], bridges: &[Bridge]) -> Option<Path> {
    let mut path = Path::new(*trace.first()?);
    let mut ahead = bridges.iter().peekable();
    for (rank, ends) in trace.windows(2).enumerate() {
        let (a, b, next) = (ends[0], ends[1], trace.get(rank + 2).copied());
        let mut nearest = f64::INFINITY;
        while let Some(bridge) = ahead.next_if(|bridge| bridge.segment == rank) {
            path.bridge(bridge.center, BRIDGE);
            nearest = distance(bridge.center, b);
        }
        let before = distance(a, b);
        if before < 0.01 {
            continue;
        }
        if let Some(bridge) = ahead.peek().filter(|bridge| bridge.segment == rank + 1) {
            nearest = nearest.min(distance(bridge.center, b));
        }
        let after = next.map_or(0.0, |next| distance(b, next));
        // Un coin prend au plus la moitié de chacun de ses deux segments, et rien d'un pont.
        let radius = CORNER.min(before / 2.0).min(after / 2.0).min(nearest - BRIDGE);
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
        let lines: Vec<_> = traces.iter().map(Vec::as_slice).enumerate().collect();
        let bridges = |room| {
            let (paths, complete) = paths_within(&lines, room);
            (paths[30].as_ref().unwrap().bridges(), complete)
        };
        // Assez de place pour une seule bande : les bandes grandissent jusque-là, et tous les ponts y sont.
        assert_eq!(bridges(30), (30, true));
        // Plus de segments que de places, même dans une seule bande.
        assert_eq!(bridges(29), (0, false));
    }

    #[test]
    fn un_cable_superpose_a_le_meme_pont_meme_s_il_tourne_juste_apres() {
        let at = Point::new;
        let post = [at(0.0, -100.0), at(0.0, 100.0)];
        let through = [at(-200.0, 0.0), at(200.0, 0.0)];
        // Il suit le même trait, et tourne à `away` du croisement.
        let turning = |away: f64| [at(-300.0, 0.0), at(away, 0.0), at(away, 80.0)];
        let bridge = |path: &Path| {
            path.legs().iter().find_map(|leg| match leg {
                kyf_scene::path::Leg::Bridge { center, .. } => Some(*center),
                _ => None,
            })
        };
        for (away, tight) in [(20.0, 8.0), (12.0, 6.0), (8.0, 2.0)] {
            let turn = turning(away);
            let back: Vec<Point> = turn.iter().rev().copied().collect();
            for turn in [&turn[..], &back] {
                let (paths, _) = paths(&[(0, &post), (1, &through), (2, turn)]);
                let [_, straight, turned] = &paths[..] else {
                    panic!("trois tracés")
                };
                assert_eq!(bridge(straight.as_ref().unwrap()), Some(at(0.0, 0.0)));
                assert_eq!(bridge(turned.as_ref().unwrap()), Some(at(0.0, 0.0)), "{away}");
                let corner = turned.as_ref().unwrap().legs().iter().find_map(|leg| match leg {
                    kyf_scene::path::Leg::Corner { start, corner, .. } => Some(distance(*start, *corner)),
                    _ => None,
                });
                assert_eq!(corner, Some(tight), "{away}");
            }
        }
        // Trop près, ou seul : comme dans kyfRev, il passe tout droit.
        let turn = turning(7.0);
        assert_eq!(
            bridge(
                paths(&[(0, &post), (1, &through), (2, &turn)]).0[2]
                    .as_ref()
                    .unwrap()
            ),
            None
        );
        let turn = turning(12.0);
        assert_eq!(
            bridge(paths(&[(0, &post), (2, &turn)]).0[1].as_ref().unwrap()),
            None
        );
    }
}
