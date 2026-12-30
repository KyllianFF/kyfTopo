//! Les places possibles le long d'un câble, de la meilleure à la moins bonne. Rien n'est contrôlé ici.

use crate::number::{along, distance, length};
use kyf_scene::Point;
use kyf_scene::label::{Label, Side};

/// Places essayées sur un câble, au plus.
const MOST: usize = 24;
/// Dans un segment : le centre, puis en glissant. En part de la place libre d'un côté.
const SLIDES: [f64; 7] = [0.0, -1.0 / 3.0, 1.0 / 3.0, -2.0 / 3.0, 2.0 / 3.0, -1.0, 1.0];
/// Le long d'une moitié de segment, de l'ellipse vers le bout du câble.
const FROM_RING: [f64; 7] = [1.0, 2.0 / 3.0, 1.0 / 3.0, 0.0, -1.0 / 3.0, -2.0 / 3.0, -1.0];
/// Un texte de port ne va jamais plus loin que cette part du câble.
const PORT_REACH: f64 = 0.45;
/// Places essayées au bout d'un câble en s'éloignant de l'équipement.
const PORT_STEPS: usize = 6;
/// Sinus de l'angle sous lequel un segment compte pour droit : 6 degrés.
const STRAIGHT: f64 = 0.1;

/// Une place au milieu d'une étiquette posée sur un câble.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    /// Son ancre.
    pub at: Point,
    /// Où va le câble à cet endroit ; de part et d'autre, pour un coin.
    pub ways: [Point; 2],
}

impl Spot {
    /// Ce qu'une étiquette doit couvrir au moins pour couper tous les traits d'un faisceau large de deux fois `half`, et pas
    /// seulement ceux du milieu. Sur un biais ou un coin, rien de plus que son texte.
    pub fn cover(&self, half: f64) -> Point {
        let [a, b] = self.ways;
        let straight = |across: fn(&Point) -> f64| across(&a).abs().max(across(&b).abs()) < STRAIGHT;
        if half == 0.0 {
            Point::default()
        } else if straight(|way| way.y) {
            Point::new(0.0, half)
        } else if straight(|way| way.x) {
            Point::new(half, 0.0)
        } else {
            Point::default()
        }
    }
}

/// Un morceau droit : son départ, sa direction, sa longueur, et la distance déjà parcourue.
#[derive(Clone, Copy, Debug)]
struct Run {
    start: Point,
    way: Point,
    length: f64,
    before: f64,
    /// Où est l'ellipse : 1 à sa fin, −1 à son départ, 0 s'il n'y en a pas.
    ring: f64,
}

impl Run {
    fn at(&self, place: f64) -> Point {
        Point::new(
            self.start.x + self.way.x * place,
            self.start.y + self.way.y * place,
        )
    }

    /// La longueur de câble que cache un rectangle posé en travers.
    fn hidden(&self, width: f64, height: f64) -> f64 {
        let across = |size: f64, share: f64| {
            if share == 0.0 {
                f64::INFINITY
            } else {
                size / share.abs()
            }
        };
        across(width, self.way.x).min(across(height, self.way.y))
    }
}

fn runs(axis: &[Point]) -> Vec<Run> {
    let mut before = 0.0;
    let mut runs: Vec<Run> = Vec::with_capacity(axis.len());
    for ends in axis.windows(2) {
        let (a, b) = (ends[0], ends[1]);
        let length = distance(a, b);
        if length < 1e-6 {
            continue;
        }
        let way = Point::new((b.x - a.x) / length, (b.y - a.y) / length);
        match runs.last_mut() {
            // Deux morceaux en ligne n'en font qu'un.
            Some(last) if (last.way.x - way.x).abs() + (last.way.y - way.y).abs() < 1e-6 => {
                last.length += length;
            }
            _ => runs.push(Run {
                start: a,
                way,
                length,
                before,
                ring: 0.0,
            }),
        }
        before += length;
    }
    runs
}

/// Le câble où poser une étiquette, et ce qu'elle doit y laisser libre.
pub struct Course<'a> {
    /// Le milieu de ses traits.
    pub axis: &'a [Point],
    /// Vrai pour une courbe.
    pub curved: bool,
    /// Ce qu'il faut laisser à chaque bout.
    pub clear: f64,
    /// Le centre de l'ellipse, et ce qu'il faut laisser de part et d'autre.
    pub ring: Option<(Point, f64)>,
}

/// Coupe le morceau qui porte l'ellipse en deux, un de chaque côté.
fn split(runs: Vec<Run>, (center, room): (Point, f64)) -> Vec<Run> {
    let mut parts = Vec::with_capacity(runs.len() + 1);
    let mut found = false;
    for run in runs {
        let (x, y) = (center.x - run.start.x, center.y - run.start.y);
        let along = x * run.way.x + y * run.way.y;
        let away = (x * run.way.y - y * run.way.x).abs();
        if found || away > 0.5 || along < -0.01 || along > run.length + 0.01 {
            parts.push(run);
            continue;
        }
        found = true;
        parts.push(Run {
            length: along - room,
            ring: 1.0,
            ..run
        });
        parts.push(Run {
            start: run.at(along + room),
            length: run.length - along - room,
            before: run.before + along + room,
            ring: -1.0,
            ..run
        });
    }
    parts.retain(|run| run.length > 0.0);
    parts
}

/// Où poser une étiquette de cette taille sur le câble : sur un segment où elle tient, au plus près du milieu ; sinon à
/// cheval sur un coin. Le long d'une courbe, du milieu vers les bouts.
pub fn spots(course: &Course, width: f64, height: f64) -> Vec<Spot> {
    let axis = course.axis;
    let runs = runs(axis);
    let whole: f64 = runs.iter().map(|run| run.length).sum();
    let middle = whole / 2.0;
    let mut spots = Vec::with_capacity(MOST);
    if course.curved {
        let room = runs
            .iter()
            .map(|run| run.hidden(width, height))
            .fold(0.0, f64::max);
        let free = (whole - room) / 2.0 - course.clear;
        if free < 0.0 {
            return spots;
        }
        for slide in SLIDES {
            if let Some((at, side)) = along(axis, middle + slide * free) {
                let way = Point::new(side.y, -side.x);
                spots.push(Spot { at, ways: [way; 2] });
            }
        }
        return spots;
    }
    let mut free = runs.clone();
    if let Some(first) = free.first_mut() {
        first.start = first.at(course.clear);
        first.before += course.clear;
        first.length -= course.clear;
    }
    if let Some(last) = free.last_mut() {
        last.length -= course.clear;
    }
    if let Some(ring) = course.ring {
        free = split(free, ring);
    }
    let away = |from: f64, to: f64| (from - middle).max(middle - to).max(0.0);
    let mut near: Vec<(f64, &Run)> = free
        .iter()
        .filter(|run| run.hidden(width, height) <= run.length)
        .map(|run| (away(run.before, run.before + run.length), run))
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, run) in near {
        let free = (run.length - run.hidden(width, height)) / 2.0;
        let slides = if run.ring == 0.0 {
            SLIDES
        } else {
            FROM_RING.map(|slide| slide * run.ring)
        };
        spots.extend(slides.map(|slide| Spot {
            at: run.at(run.length / 2.0 + slide * free),
            ways: [run.way; 2],
        }));
        if spots.len() >= MOST {
            break;
        }
    }
    let mut corners: Vec<(f64, Spot)> = runs
        .windows(2)
        .map(|pair| {
            let spot = Spot {
                at: pair[1].start,
                ways: [pair[0].way, pair[1].way],
            };
            ((pair[1].before - middle).abs(), spot)
        })
        .collect();
    corners.sort_by(|a, b| a.0.total_cmp(&b.0));
    // Un tracé à dix coins garde de la place pour les plus proches du milieu.
    spots.truncate(MOST - corners.len().min(3));
    spots.extend(corners.into_iter().map(|(_, spot)| spot));
    spots.truncate(MOST);
    spots
}

/// Une place à côté du bout d'un câble.
#[derive(Clone, Copy, Debug)]
pub struct Seat {
    /// Le point auquel tient le texte.
    pub at: Point,
    /// Le côté où il s'écrit.
    pub side: Side,
    /// Son décalage le long de ce côté.
    pub shift: f64,
}

impl Seat {
    /// Porte un texte à cette place.
    pub fn hold(&self, label: &mut Label) {
        label.anchor = self.at;
        label.side = self.side;
        label.shift = self.shift;
    }
}

/// Où écrire un texte de port, du plus près de l'équipement au plus loin. `axis` part de cet équipement ; `half` : de
/// l'axe au trait le plus loin ; `clear` : ce qu'il faut entre l'équipement et le texte ; `last` : c'est la fin du câble.
pub fn seats(axis: &[Point], half: f64, (width, height): (f64, f64), clear: f64, last: bool) -> Vec<Seat> {
    let limit = length(axis) * PORT_REACH;
    let runs = runs(axis);
    let mut seats = Vec::new();
    for (rank, run) in runs.iter().enumerate() {
        if run.before >= limit || seats.len() >= 2 * PORT_STEPS {
            break;
        }
        let way = run.way;
        let clear = if rank == 0 { clear } else { half };
        // Du même côté que le tournant suivant ; tout droit, à droite au départ et à gauche à la fin.
        let turn = runs[rank + 1..]
            .iter()
            .map(|run| run.way.x)
            .find(|x| x.abs() > STRAIGHT);
        let right = turn.map_or(!last, |x| x > 0.0);
        // Ce que le texte prend le long du câble, où est son ancre dedans, et ses places à cet endroit.
        let (taken, inside, sides): (f64, f64, [(Side, f64); 2]) = if way.x.abs() < STRAIGHT {
            let sides = if right {
                [Side::Right, Side::Left]
            } else {
                [Side::Left, Side::Right]
            };
            (height, 0.5, sides.map(|side| (side, 0.0)))
        } else if way.y.abs() < STRAIGHT {
            (
                width,
                0.0,
                [Side::Above, Side::Below].map(|side| (side, way.x.signum())),
            )
        } else {
            // En biais : dans les deux coins que le câble laisse libres.
            let up = -way.y.signum() * way.x.signum();
            let sides = if (way.x > 0.0) == right {
                [(Side::Right, up), (Side::Left, -up)]
            } else {
                [(Side::Left, -up), (Side::Right, up)]
            };
            (height * way.y.abs() + width * way.x.abs(), 0.0, sides)
        };
        let step = if way.y.abs() < STRAIGHT {
            width / 2.0
        } else {
            height
        };
        for rank in 0..PORT_STEPS {
            let near = clear + rank as f64 * step;
            let place = near + inside * taken;
            if run.before + near + taken > limit || place > run.length {
                break;
            }
            let at = run.at(place);
            for (side, shift) in sides {
                // Hors des traits d'un faisceau, au plus court : droit sur le côté de sa direction.
                let out = half * way.y.signum();
                let at = match side {
                    Side::Right => Point::new(at.x + out * way.y, at.y - out * way.x),
                    Side::Left => Point::new(at.x - out * way.y, at.y + out * way.x),
                    Side::Below => Point::new(at.x, at.y + half),
                    Side::Above => Point::new(at.x, at.y - half),
                    Side::Center => at,
                };
                seats.push(Seat { at, side, shift });
            }
        }
    }
    seats
}
