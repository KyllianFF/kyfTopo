//! La route des câbles à angle sans point de passage.
//!
//! Chaque paire d'équipements prend, en Z ou en L, la route qui ne longe pas un autre câble, ne passe pas sur un
//! équipement et croise le moins de câbles ; à égalité, l'habituelle. Les câbles d'une même paire la partagent.

use crate::body::Body;
use crate::bundles::Bundle;
use crate::comb;
use crate::grid::Grid;
use crate::groups::Groups;
use crate::number::sign;
use crate::trace::{Course, Route, RouteShape};
use kyf_model::CableShape;
use kyf_scene::{Point, Rect};

/// Ce que coûtent un coude, un L (moins habituel qu'un Z) et une autre forme que l'habituelle.
const TURN: f64 = 40.0;
const L_SHAPE: f64 = 60.0;
const UNUSUAL: f64 = 30.0;
/// Ce que coûtent un équipement traversé, un pixel le long d'un câble et un croisement.
const THROUGH_DEVICE: f64 = 500.0;
const ALONG: f64 = 4.0;
const CROSSING: f64 = 25.0;
/// Air gardé autour d'un équipement, et d'un câble déjà tracé dans la grille.
const DEVICE_AIR: f64 = 6.0;
const LINE_AIR: f64 = 40.0;
/// Deux câbles plus proches que cela ne se lisent plus.
const LINE_GAP: f64 = 9.0;
/// Lectures de la grille pour tout un document, au plus. Un réseau inventé de 2 000 équipements en demande environ
/// trente fois moins. Au-delà, chaque câble prend sa route habituelle : l'ouverture d'un fichier hostile reste bornée.
const MAX_WORK: usize = 100_000_000;
/// Places des câbles dans la grille, au plus. Au-delà, de même : c'est la mémoire qui reste bornée.
const MAX_ENTRIES: usize = 16_000_000;

/// Ce qu'il faut savoir d'un câble pour choisir sa route.
pub struct Wires<'a> {
    /// Les deux équipements de chaque câble, toujours dans le même ordre.
    pub pairs: &'a [(usize, usize)],
    /// Vrai si le câble va du premier au second.
    pub forward: &'a [bool],
    pub spreads: &'a [f64],
    pub bundles: &'a [Option<Bundle>],
}

/// Donne sa route à chaque câble libre. Les autres (droits, à points de passage, alignés) sont imposés : on les évite.
///
/// `combed` : l'identifiant d'un équipement, si les câbles sont rangés en peigne. Rend `false` si le travail permis n'a
/// pas suffi : des câbles ont alors leur route habituelle, sans rien éviter.
pub fn choose(
    courses: &mut [Course],
    wires: &Wires,
    bodies: &[Body],
    combed: Option<&dyn Fn(usize) -> String>,
) -> bool {
    let is_free = |course: &Course| {
        course.shape == CableShape::Angled
            && course.waypoints.is_empty()
            && course.route.is_none()
            && course.from.center.x != course.to.center.x
            && course.from.center.y != course.to.center.y
    };
    let free: Vec<bool> = courses.iter().map(is_free).collect();
    let groups = Groups::new(
        (0..courses.len())
            .filter(|rank| free[*rank])
            .map(|rank| (wires.pairs[rank], rank)),
    );
    if groups.is_empty() {
        return true;
    }
    let mut field = Field::new(bodies, courses);
    for (rank, course) in courses.iter().enumerate().filter(|(rank, _)| !free[*rank]) {
        field.occupy(&course.trace(wires.spreads[rank]));
    }
    let pairs: Vec<(usize, usize)> = groups.iter().map(|group| wires.pairs[group[0]]).collect();
    let combs = combed
        .map(|id| comb::routes(&pairs, bodies, id))
        .unwrap_or_default();
    let mut routes = Vec::new();
    for (rank, (group, pair)) in groups.iter().zip(&pairs).enumerate() {
        let lane = group.iter().fold(0f64, |widest, rank| {
            widest.max(wires.spreads[*rank].abs() + wires.bundles[*rank].map_or(0.0, |bundle| bundle.half()))
        });
        let ends = Ends {
            pair: *pair,
            p: &bodies[pair.0],
            q: &bodies[pair.1],
            lane,
        };
        let comb = combs.get(rank).copied().flatten();
        let route = field.best(&ends, comb, &mut routes);
        for rank in group {
            let own = if wires.forward[*rank] {
                route
            } else {
                route.reversed()
            };
            courses[*rank].route = Some(own);
            field.occupy(&courses[*rank].trace(wires.spreads[*rank]));
        }
    }
    field.left > 0
}

/// Une paire d'équipements à relier.
struct Ends<'a> {
    pair: (usize, usize),
    p: &'a Body,
    q: &'a Body,
    /// Demi-largeur de ses câbles.
    lane: f64,
}

impl Ends<'_> {
    /// Vrai si les câbles, décalés ainsi, restent sur le côté des deux équipements.
    fn holds(&self, route: &Route) -> bool {
        let holds = |body: &Body, vertical: bool, offset: f64| {
            let side = if vertical {
                body.extent.width()
            } else {
                body.extent.height()
            };
            offset == 0.0 || offset.abs() + self.lane <= side / 2.0 - 2.0
        };
        holds(self.p, route.shape.leaves_vertically(), route.start)
            && holds(self.q, route.shape.arrives_vertically(), route.end)
    }
}

/// Ce qui occupe déjà le plan.
struct Field {
    boxes: Vec<Rect>,
    devices: Grid,
    segments: Vec<(Point, Point)>,
    lines: Grid,
    /// Travail encore permis.
    left: usize,
    /// Une liste de points réemployée.
    points: Vec<Point>,
}

impl Field {
    fn new(bodies: &[Body], courses: &[Course]) -> Self {
        let boxes: Vec<Rect> = bodies.iter().map(|body| body.extent.expand(DEVICE_AIR)).collect();
        let area = boxes.iter().copied().reduce(|all, one| all.union(&one));
        let area = area.unwrap_or(Rect::square(Point::default(), 1.0));
        // Peu d'objets : peu de cases, même s'ils sont loin les uns des autres. Beaucoup : un long câble en touche
        // assez peu pour que la grille tienne en mémoire.
        let most = if courses.len() > 5_000 { 128.0 } else { 512.0 };
        let per_side = (4.0 * ((bodies.len() + 3 * courses.len()) as f64).sqrt()).clamp(16.0, most);
        let mut devices = Grid::new(&area, per_side);
        for place in &boxes {
            devices.add(place);
        }
        Self {
            boxes,
            devices,
            segments: Vec::new(),
            lines: Grid::new(&area, per_side),
            left: MAX_WORK,
            points: Vec::new(),
        }
    }

    fn occupy(&mut self, trace: &[Point]) {
        if self.left == 0 {
            return;
        }
        for ends in trace.windows(2) {
            self.segments.push((ends[0], ends[1]));
            self.lines.add_line(ends[0], ends[1], LINE_AIR);
            if self.lines.entries() > MAX_ENTRIES {
                self.left = 0;
                return;
            }
        }
    }

    /// La route la moins coûteuse. `routes` est une liste réemployée.
    fn best(&mut self, ends: &Ends, comb: Option<Route>, routes: &mut Vec<(f64, Route)>) -> Route {
        let (p, q) = (ends.p.center, ends.q.center);
        let usual = Route::usual(p, q);
        // En peigne, la route est dite d'avance. Elle vaut si elle ne passe sur aucun équipement.
        if let Some(comb) = comb.filter(|comb| ends.holds(comb))
            && (self.left == 0 || self.cost(&comb, ends, 0.0, THROUGH_DEVICE, false).is_some())
        {
            return comb;
        }
        if self.left == 0 {
            return usual;
        }
        routes.clear();
        let others = RouteShape::ALL.into_iter().filter(|shape| *shape != usual.shape);
        for shape in std::iter::once(usual.shape).chain(others) {
            let middles: &[f64] = if shape.is_z() { &[0.0, 16.0, -16.0] } else { &[0.0] };
            for start in [0.0, 12.0, -12.0] {
                for end in [0.0, 12.0, -12.0] {
                    for middle in middles {
                        let route = Route {
                            shape,
                            start,
                            end,
                            middle: *middle,
                            landing: None,
                        };
                        if !ends.holds(&route) {
                            continue;
                        }
                        route.points(p, q, &mut self.points);
                        let own = self.points.len().saturating_sub(2) as f64 * TURN
                            + if shape.is_z() { 0.0 } else { L_SHAPE }
                            + if shape == usual.shape { 0.0 } else { UNUSUAL }
                            + f64::abs(start)
                            + f64::abs(end)
                            + middle.abs();
                        routes.push((own, route));
                    }
                }
            }
        }
        // Un tri stable : à égalité, la première écrite passe devant.
        routes.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut best, mut least) = (usual, f64::INFINITY);
        for (own, route) in routes.iter() {
            // Une gêne ne fait qu'ajouter : aucune des routes qui restent ne peut faire mieux.
            if *own >= least || self.left == 0 {
                break;
            }
            if let Some(cost) = self.cost(route, ends, *own, least, true) {
                (best, least) = (*route, cost);
            }
        }
        best
    }

    /// Le coût d'une route, gênes comprises ; `None` dès qu'il atteint `limit`. `lines` : compter aussi les câbles.
    fn cost(&mut self, route: &Route, ends: &Ends, own: f64, limit: f64, lines: bool) -> Option<f64> {
        let mut points = std::mem::take(&mut self.points);
        route.points(ends.p.center, ends.q.center, &mut points);
        let mut cost = own;
        let near = ends.lane + LINE_GAP;
        for segment in points.windows(2) {
            let (a, b) = (segment[0], segment[1]);
            let zone = Rect::from_points(a, b).expand(near);
            let mut work = self.devices.visit(&zone, |device| {
                if device != ends.pair.0 && device != ends.pair.1 && goes_through(a, b, &self.boxes[device]) {
                    cost += THROUGH_DEVICE;
                }
                cost < limit
            });
            if lines && cost < limit {
                work += self.lines.visit(&zone, |rank| {
                    let (c, d) = self.segments[rank];
                    cost += alongside((a, b), (c, d), near) * ALONG;
                    if cross((a, b), (c, d)) {
                        cost += CROSSING;
                    }
                    cost < limit
                });
            }
            self.left = self.left.saturating_sub(work);
            if cost >= limit {
                break;
            }
        }
        self.points = points;
        (cost < limit).then_some(cost)
    }
}

type Segment = (Point, Point);

/// Longueur sur laquelle deux segments horizontaux, ou verticaux, se suivent à moins de `near`.
fn alongside((a, b): Segment, (c, d): Segment, near: f64) -> f64 {
    let shared = |a: f64, b: f64, c: f64, d: f64| (a.max(b).min(c.max(d)) - a.min(b).max(c.min(d))).max(0.0);
    if a.y == b.y && c.y == d.y && (a.y - c.y).abs() < near {
        shared(a.x, b.x, c.x, d.x)
    } else if a.x == b.x && c.x == d.x && (a.x - c.x).abs() < near {
        shared(a.y, b.y, c.y, d.y)
    } else {
        0.0
    }
}

/// Vrai si deux segments se croisent, bouts exclus.
fn cross((a, b): Segment, (c, d): Segment) -> bool {
    let side = |p: Point, q: Point, r: Point| sign((q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x));
    side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
}

/// Vrai si un segment horizontal ou vertical traverse le rectangle, bord exclu.
fn goes_through(a: Point, b: Point, place: &Rect) -> bool {
    a.x.min(b.x) < place.max.x
        && a.x.max(b.x) > place.min.x
        && a.y.min(b.y) < place.max.y
        && a.y.max(b.y) > place.min.y
}
