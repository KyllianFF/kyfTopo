//! Poser un plan rangé là où était l'ancien, autour de ce qui ne bouge pas.

use super::graph::Graph;
use super::zones::shifted;
use super::{Foot, GRID, Scope, Tile, is_stopped, sites, snap};
use kyf_model::{MAX_COORDINATE, Position};
use kyf_scene::{Point, Rect};
use std::cmp::Reverse;
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;

/// Air gardé avec ce qui ne bouge pas.
const AIR: f64 = 12.0;
/// Jusqu'où décaler un morceau entier pour lui trouver une place libre, et de combien à la fois.
const REACH: i32 = 60;
const STEP: f64 = 2.0 * GRID;
/// Jusqu'où chercher le long d'une rangée avant de passer à la suivante, et l'écart de celle-ci.
const ALONG: i32 = 400;
const NEXT: f64 = 5.0 * GRID;

/// Des rectangles, retrouvés par leur place.
#[derive(Default)]
pub struct Boxes {
    cells: HashMap<(i64, i64), Vec<Rect>>,
}

impl Boxes {
    const CELL: f64 = 160.0;

    fn cells(area: &Rect) -> impl Iterator<Item = (i64, i64)> {
        let cell = |place: f64| (place / Self::CELL).floor() as i64;
        let (left, right) = (cell(area.min.x), cell(area.max.x));
        let (top, bottom) = (cell(area.min.y), cell(area.max.y));
        (left..=right).flat_map(move |x| (top..=bottom).map(move |y| (x, y)))
    }

    pub fn add(&mut self, area: Rect) {
        for cell in Self::cells(&area) {
            self.cells.entry(cell).or_default().push(area);
        }
    }

    /// Vrai si cette place touche une de celles qui sont prises.
    pub fn touches(&self, area: &Rect) -> bool {
        let taken = |cell| self.cells.get(&cell).into_iter().flatten();
        Self::cells(area).flat_map(taken).any(|one| {
            one.min.x < area.max.x
                && area.min.x < one.max.x
                && one.min.y < area.max.y
                && area.min.y < one.max.y
        })
    }
}

/// Ce qu'occupe un équipement posé là.
pub fn area(foot: Foot, at: Point, air: f64) -> Rect {
    Rect {
        min: Point::new(at.x - foot.left - air, at.y - foot.top - air),
        max: Point::new(at.x + foot.right + air, at.y + foot.bottom + air),
    }
}

pub fn point(place: Position) -> Point {
    Point::new(place.x, place.y)
}

/// Vrai si cette place est dans le plan.
fn is_inside(at: Point) -> bool {
    at.x.abs() <= MAX_COORDINATE && at.y.abs() <= MAX_COORDINATE
}

/// La place de chaque équipement du document ; `None` pour ceux qui n'étaient pas à ranger, ou s'il faut s'arrêter. `frames` : le cadre des
/// zones qui viennent avec eux.
pub fn settle(
    scope: &Scope,
    graph: &Graph,
    tile: &Tile,
    frames: &[Rect],
    stop: &AtomicBool,
) -> Option<Vec<Option<Point>>> {
    let devices = scope.document.devices();
    let mut places: Vec<Option<Point>> = vec![None; devices.len()];
    // Ce qui ne bouge pas : hors du choix, ou verrouillé.
    let mut taken = Boxes::default();
    for (rank, device) in devices.iter().enumerate().filter(|(rank, _)| !scope.moves(*rank)) {
        taken.add(scope.area(rank, point(device.position), 0.0));
    }
    for wall in &scope.walls {
        taken.add(*wall);
    }
    let by = shift(scope, graph, tile);
    let moving = tile
        .places
        .iter()
        .map(|(node, at)| (graph.nodes[*node].rank, *at));
    let mut moving: Vec<(usize, Point)> = moving.filter(|(rank, _)| scope.moves(*rank)).collect();
    moving.sort_by(|(rank, a), (other, b)| {
        a.y.total_cmp(&b.y)
            .then(a.x.total_cmp(&b.x))
            .then(rank.cmp(other))
    });
    let has_locked = graph.nodes.iter().any(|node| !scope.moves(node.rank));
    let aside = if scope.is_whole || has_locked {
        // Le plan se range autour d'un verrouillé : le décaler en entier l'en séparerait.
        Point::default()
    } else {
        free(scope, (&moving, frames), by, &taken, stop)?
    };
    let by = Point::new(by.x + aside.x, by.y + aside.y);
    let mut waiting = Vec::new();
    for (rank, at) in moving {
        let at = Point::new(at.x + by.x, at.y + by.y);
        if is_inside(at) && !taken.touches(&scope.area(rank, at, AIR)) {
            places[rank] = Some(at);
        } else {
            waiting.push((rank, at));
        }
    }
    for (rank, at) in places.iter().enumerate() {
        if let Some(at) = at {
            taken.add(scope.area(rank, *at, 0.0));
        }
    }
    // Le long de sa rangée, au plus près : il garde son étage.
    for (rank, at) in waiting {
        if is_stopped(stop) {
            return None;
        }
        let at = beside(scope, rank, at, &taken);
        taken.add(scope.area(rank, at, 0.0));
        places[rank] = Some(at);
    }
    Some(places)
}

/// De combien décaler le plan rangé : un équipement verrouillé retrouve sa place ; sinon, le milieu reste où il était.
fn shift(scope: &Scope, graph: &Graph, tile: &Tile) -> Point {
    let locked = tile
        .places
        .iter()
        .filter(|(node, _)| !scope.moves(graph.nodes[*node].rank));
    let held = locked.max_by_key(|(node, _)| (graph.ties[*node].len(), Reverse(*node)));
    let by = if let Some((node, at)) = held {
        let own = scope.device(graph.nodes[*node].rank).position;
        Point::new(own.x - at.x, own.y - at.y)
    } else {
        let now = graph.nodes.iter().enumerate();
        let now = Tile {
            places: now
                .map(|(node, one)| (node, point(scope.device(one.rank).position)))
                .collect(),
            foot: Foot::default(),
        };
        let (from, to) = (sites::middle(tile), sites::middle(&now));
        Point::new(snap(to.x - from.x), snap(to.y - from.y))
    };
    // Rien ne sort du plan.
    let limit = |by: f64, own: fn(&Point) -> f64| {
        let places = || tile.places.iter().map(|(_, at)| own(at));
        let (low, high) = (places().fold(0.0, f64::min), places().fold(0.0, f64::max));
        let most = (MAX_COORDINATE / GRID).floor() * GRID;
        by.min(snap(most - high - GRID)).max(snap(GRID - most - low))
    };
    Point::new(limit(by.x, |at| at.x), limit(by.y, |at| at.y))
}

/// Le plus petit décalage de plus où rien ne touche ce qui reste. S'il n'y en a pas, aucun : chacun se débrouillera.
fn free(
    scope: &Scope,
    (moving, frames): (&[(usize, Point)], &[Rect]),
    by: Point,
    taken: &Boxes,
    stop: &AtomicBool,
) -> Option<Point> {
    let mut steps: Vec<(i32, i32)> = (-REACH..=REACH)
        .flat_map(|x| (-REACH..=REACH).map(move |y| (x, y)))
        .filter(|(x, y)| x * x + y * y <= REACH * REACH)
        .collect();
    // Plutôt dessous que dessus, plutôt à droite qu'à gauche.
    steps.sort_by_key(|(x, y)| (x * x + y * y, Reverse(*y), Reverse(*x)));
    for (x, y) in steps {
        if is_stopped(stop) {
            return None;
        }
        let aside = Point::new(f64::from(x) * STEP, f64::from(y) * STEP);
        let fits = moving.iter().all(|(rank, at)| {
            let at = Point::new(at.x + by.x + aside.x, at.y + by.y + aside.y);
            is_inside(at) && !taken.touches(&scope.area(*rank, at, AIR))
        });
        let mut frames = frames.iter();
        let fits =
            fits && frames.all(|frame| !taken.touches(&shifted(frame, by.x + aside.x, by.y + aside.y)));
        if fits {
            return Some(aside);
        }
    }
    Some(Point::default())
}

/// La place libre la plus proche le long de cette rangée, puis des suivantes.
fn beside(scope: &Scope, rank: usize, at: Point, taken: &Boxes) -> Point {
    for row in 0..i32::MAX {
        // Une rangée dessous, une dessus, deux dessous…
        let down = f64::from((row + 1) / 2) * if row % 2 == 1 { NEXT } else { -NEXT };
        for step in 0..=2 * ALONG {
            let along = f64::from((step + 1) / 2) * if step % 2 == 1 { GRID } else { -GRID };
            let place = Point::new(at.x + along, at.y + down);
            if is_inside(place) && !taken.touches(&scope.area(rank, place, AIR)) {
                return place;
            }
        }
    }
    at
}
