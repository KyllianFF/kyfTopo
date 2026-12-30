//! La route des câbles à angle sans point de passage.
//!
//! Chaque paire d'équipements prend, en Z ou en L, la route qui ne longe pas un autre câble, ne passe pas sur un
//! équipement et croise le moins de câbles ; à égalité, l'habituelle. Les câbles d'une même paire la partagent.

use crate::body::Body;
use crate::bundles::Bundle;
use crate::comb;
use crate::grid::Grid;
use crate::groups::Groups;
use crate::hints::{Fate, Recall};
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
/// Un câble quitte sa route pour une autre qui coûte cela de moins. Plus près, il hésiterait entre les deux.
const CLEARLY_BETTER: f64 = 35.0;
/// Et il supporte d'être plus près des autres de cela : une main qui tremble d'un pixel ne le fait pas changer.
const TREMBLE: f64 = 2.0;
/// Où chercher une place libre dans un peigne, de part et d'autre de celle qu'il donne.
const NEXT_SLOTS: [f64; 8] = [5.0, -5.0, 10.0, -10.0, 15.0, -15.0, 20.0, -20.0];

/// Ce qu'il faut savoir d'un câble pour choisir sa route.
pub struct Wires<'a> {
    /// Les deux équipements de chaque câble, toujours dans le même ordre.
    pub pairs: &'a [(usize, usize)],
    /// Vrai si le câble va du premier au second.
    pub forward: &'a [bool],
    pub spreads: &'a [f64],
    pub bundles: &'a [Option<Bundle>],
}

/// L'identifiant d'un équipement, pour ranger des câbles en peigne ; `None` s'ils ne le sont pas.
pub type Combed<'a> = Option<&'a dyn Fn(usize) -> String>;

/// Vrai pour un câble dont l'utilisateur n'a pas fixé la route.
pub fn can_choose(course: &Course) -> bool {
    course.shape == CableShape::Angled && course.waypoints.is_empty() && course.route.is_none()
}

/// Vrai s'il choisit vraiment : un câble aligné va tout droit.
pub fn is_free(course: &Course) -> bool {
    can_choose(course)
        && course.from.center.x != course.to.center.x
        && course.from.center.y != course.to.center.y
}

/// Les câbles libres, paire par paire, dans l'ordre du premier de chacune.
pub fn free_groups(courses: &[Course], wires: &Wires) -> (Vec<bool>, Groups) {
    let free: Vec<bool> = courses.iter().map(is_free).collect();
    let groups = Groups::new(
        (0..courses.len())
            .filter(|rank| free[*rank])
            .map(|rank| (wires.pairs[rank], rank)),
    );
    (free, groups)
}

/// La route en peigne de chaque paire, s'ils y sont rangés.
pub fn combs(pairs: &[(usize, usize)], bodies: &[Body], combed: Combed) -> Vec<Option<Route>> {
    match combed {
        Some(id) => comb::routes(pairs, bodies, id),
        None => vec![None; pairs.len()],
    }
}

/// Donne sa route à chaque câble libre. Les autres (droits, à points de passage, alignés) sont imposés : on les évite.
///
/// Rend `false` si le travail permis n'a pas suffi : des câbles ont alors leur route habituelle, sans rien éviter.
pub fn choose(courses: &mut [Course], wires: &Wires, bodies: &[Body], combed: Combed) -> bool {
    let (free, groups) = free_groups(courses, wires);
    if groups.is_empty() {
        return true;
    }
    let mut field = Field::new(bodies, courses.len(), |_| true);
    for (rank, course) in courses.iter().enumerate().filter(|(rank, _)| !free[*rank]) {
        field.occupy(&course.trace(wires.spreads[rank]), wires.pairs[rank]);
    }
    let pairs: Vec<(usize, usize)> = groups.iter().map(|group| wires.pairs[group[0]]).collect();
    let combs = combs(&pairs, bodies, combed);
    for (group, comb) in groups.iter().zip(combs) {
        let ends = wires.ends(group, bodies);
        let route = field.best(&ends, comb, None);
        wires.give(courses, group, route);
        field.occupy_all(courses, wires, group);
    }
    field.left > 0
}

/// Comme [`choose`], mais une paire que rien n'a touchée garde sa route. Les autres choisissent en dernier, avec tout le
/// reste en place : c'est aussi le calcul d'un geste. Une route gardée qui passe maintenant sur un équipement est
/// rendue, après elles.
pub fn choose_again(
    courses: &mut [Course],
    wires: &Wires,
    bodies: &[Body],
    recall: &Recall,
    combed: Combed,
) -> bool {
    let (free, groups) = free_groups(courses, wires);
    if groups.is_empty() {
        return true;
    }
    let mut field = Field::new(bodies, courses.len(), |_| true);
    for (rank, course) in courses.iter().enumerate().filter(|(rank, _)| !free[*rank]) {
        field.occupy(&course.trace(wires.spreads[rank]), wires.pairs[rank]);
    }
    let groups: Vec<&[usize]> = groups.iter().collect();
    let pairs: Vec<(usize, usize)> = groups.iter().map(|group| wires.pairs[group[0]]).collect();
    // Les paires qui choisissent, avec leur route d'avant. Celles dont la route est rendue viennent après.
    let (mut touched, mut given_back) = (Vec::new(), Vec::new());
    for (rank, group) in groups.iter().enumerate() {
        match recall.fate(group, wires) {
            Fate::Free(before) => touched.push((rank, before)),
            Fate::Kept { route, by, held } => {
                let ends = wires.ends(group, bodies);
                if held || !field.is_covered(&route, &ends, |device| recall.moved_by(device, by)) {
                    wires.give(courses, group, route);
                    field.occupy_all(courses, wires, group);
                } else if by == Point::default() {
                    given_back.push((rank, Some(route)));
                } else {
                    touched.push((rank, Some(route)));
                }
            }
        }
    }
    if touched.is_empty() && given_back.is_empty() {
        return recall.complete;
    }
    let combs = combs(&pairs, bodies, combed);
    field.mark();
    // Pendant le geste, ces câbles étaient encore à leur place.
    for (rank, before) in &given_back {
        if let Some(route) = before {
            wires.give(courses, groups[*rank], *route);
            field.occupy_all(courses, wires, groups[*rank]);
        }
    }
    field.settle();
    let take = |field: &mut Field, courses: &mut [Course], ties: &[(usize, Option<Route>)]| {
        for (rank, before) in ties {
            let again = Again {
                route: *before,
                slot: *before,
            };
            let route = field.best(&wires.ends(groups[*rank], bodies), combs[*rank], Some(again));
            wires.give(courses, groups[*rank], route);
            field.occupy_all(courses, wires, groups[*rank]);
        }
    };
    take(&mut field, courses, &touched);
    if !given_back.is_empty() {
        field.rewind();
        for (rank, _) in &touched {
            field.occupy_all(courses, wires, groups[*rank]);
        }
        field.settle();
        take(&mut field, courses, &given_back);
    }
    recall.complete && field.left > 0
}

impl Wires<'_> {
    /// Demi-largeur des câbles d'une paire.
    pub fn lane(&self, group: &[usize]) -> f64 {
        group.iter().fold(0f64, |widest, rank| {
            widest.max(self.spreads[*rank].abs() + self.bundles[*rank].map_or(0.0, |bundle| bundle.half()))
        })
    }

    /// Les deux équipements d'une paire.
    pub fn ends<'a>(&self, group: &[usize], bodies: &'a [Body]) -> Ends<'a> {
        let pair = self.pairs[group[0]];
        Ends {
            pair,
            p: &bodies[pair.0],
            q: &bodies[pair.1],
            lane: self.lane(group),
        }
    }

    /// Donne à chaque câble d'une paire la route de celle-ci, dans son sens à lui.
    pub fn give(&self, courses: &mut [Course], group: &[usize], route: Route) {
        for rank in group {
            courses[*rank].route = Some(self.turned(*rank, route));
        }
    }

    /// Une route de la paire vue par un de ses câbles, ou l'inverse.
    pub fn turned(&self, rank: usize, route: Route) -> Route {
        if self.forward[rank] {
            route
        } else {
            route.reversed()
        }
    }
}

/// Ce qu'avait une paire qui choisit de nouveau.
#[derive(Clone, Copy)]
pub struct Again {
    /// Sa route.
    pub route: Option<Route>,
    /// Sa place dans le peigne.
    pub slot: Option<Route>,
}

/// Une paire d'équipements à relier.
pub struct Ends<'a> {
    pair: (usize, usize),
    pub p: &'a Body,
    pub q: &'a Body,
    /// Demi-largeur de ses câbles.
    lane: f64,
}

impl Ends<'_> {
    /// Vrai si les câbles, décalés ainsi, restent sur le côté des deux équipements.
    pub fn holds(&self, route: &Route) -> bool {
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
pub struct Field {
    /// Le rang et la place de chaque équipement.
    boxes: Vec<(usize, Rect)>,
    devices: Grid,
    segments: Vec<(Point, Point)>,
    /// La paire de chaque segment.
    owners: Vec<(usize, usize)>,
    lines: Grid,
    /// Travail encore permis.
    pub left: usize,
    /// Équipements et segments présents au dernier [`Field::mark`].
    marked: (usize, usize),
    /// Segments des câbles qui gardent leur place : voir [`Field::settle`].
    settled: usize,
    /// Des listes réemployées.
    points: Vec<Point>,
    routes: Vec<(f64, Route)>,
}

impl Field {
    /// Un plan où ne sont posés que les équipements que `placed` garde. `count` : combien de câbles y viendront.
    pub fn new(bodies: &[Body], count: usize, placed: impl Fn(usize) -> bool) -> Self {
        let boxes: Vec<(usize, Rect)> = bodies.iter().map(box_of).enumerate().collect();
        let area = boxes
            .iter()
            .map(|(_, one)| *one)
            .reduce(|all, one| all.union(&one));
        let area = area.unwrap_or(Rect::square(Point::default(), 1.0));
        // Peu d'objets : peu de cases, même s'ils sont loin les uns des autres. Beaucoup : un long câble en touche
        // assez peu pour que la grille tienne en mémoire.
        let most = if count > 5_000 { 128.0 } else { 512.0 };
        let per_side = (4.0 * ((bodies.len() + 3 * count) as f64).sqrt()).clamp(16.0, most);
        let mut field = Self {
            boxes: Vec::with_capacity(boxes.len()),
            devices: Grid::new(&area, per_side),
            segments: Vec::new(),
            owners: Vec::new(),
            lines: Grid::new(&area, per_side),
            left: MAX_WORK,
            marked: (0, 0),
            settled: 0,
            points: Vec::new(),
            routes: Vec::new(),
        };
        for (device, place) in boxes.into_iter().filter(|(device, _)| placed(*device)) {
            field.boxes.push((device, place));
            field.devices.add(&place);
        }
        field
    }

    /// Pose un équipement de plus.
    pub fn place(&mut self, device: usize, body: &Body) {
        let place = box_of(body);
        self.boxes.push((device, place));
        self.devices.add(&place);
    }

    /// Retient ce qui est posé : [`Field::rewind`] y revient.
    pub fn mark(&mut self) {
        self.marked = (self.boxes.len(), self.segments.len());
        self.devices.mark();
        self.lines.mark();
        self.settle();
    }

    /// Dit que les câbles posés jusqu'ici ont leur place : dans un peigne, les suivants en prennent une autre.
    fn settle(&mut self) {
        self.settled = self.segments.len();
    }

    /// Ôte tout ce qui a été posé depuis [`Field::mark`].
    pub fn rewind(&mut self) {
        self.boxes.truncate(self.marked.0);
        self.segments.truncate(self.marked.1);
        self.owners.truncate(self.marked.1);
        self.settle();
        self.devices.rewind();
        self.lines.rewind();
    }

    pub fn occupy(&mut self, trace: &[Point], pair: (usize, usize)) {
        if self.left == 0 {
            return;
        }
        for ends in trace.windows(2) {
            self.segments.push((ends[0], ends[1]));
            self.owners.push(pair);
            self.lines.add_line(ends[0], ends[1], LINE_AIR);
            if self.lines.entries() > MAX_ENTRIES {
                self.left = 0;
                return;
            }
        }
    }

    /// Pose tous les câbles d'une paire.
    pub fn occupy_all(&mut self, courses: &[Course], wires: &Wires, group: &[usize]) {
        for rank in group {
            self.occupy(&courses[*rank].trace(wires.spreads[*rank]), wires.pairs[*rank]);
        }
    }

    /// La route la moins coûteuse.
    ///
    /// `again` : la paire choisit de nouveau. Elle ne quitte sa route que pour une bien meilleure, et prend dans un peigne
    /// une place que personne n'a gardée.
    pub fn best(&mut self, ends: &Ends, comb: Option<Route>, again: Option<Again>) -> Route {
        let (p, q) = (ends.p.center, ends.q.center);
        let usual = Route::usual(p, q);
        // En peigne, la route est dite d'avance. Elle vaut si elle ne passe sur aucun équipement.
        if let Some(comb) = comb {
            let slot = match again {
                Some(again) => self.free_slot(ends, comb, again.slot),
                None => self.is_open(&comb, ends).then_some(comb),
            };
            if let Some(slot) = slot {
                return slot;
            }
        }
        let before = again
            .and_then(|again| again.route)
            .filter(|route| route.landing.is_none() && ends.holds(route));
        if self.left == 0 {
            return before.unwrap_or(usual);
        }
        let mut routes = std::mem::take(&mut self.routes);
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
                        if ends.holds(&route) {
                            routes.push((self.own_cost(&route, ends, usual), route));
                        }
                    }
                }
            }
        }
        // Un tri stable : à égalité, la première écrite passe devant.
        routes.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut best, mut least) = (usual, f64::INFINITY);
        if let Some(before) = before {
            let own = self.own_cost(&before, ends, usual);
            if let Some(cost) = self.cost(&before, ends, own, f64::INFINITY, true, TREMBLE) {
                (best, least) = (before, cost - CLEARLY_BETTER);
            }
        }
        for (own, route) in &routes {
            // Une gêne ne fait qu'ajouter : aucune des routes qui restent ne peut faire mieux.
            if *own >= least || self.left == 0 {
                break;
            }
            if let Some(cost) = self.cost(route, ends, *own, least, true, 0.0) {
                (best, least) = (*route, cost);
            }
        }
        self.routes = routes;
        best
    }

    /// Ce que coûte une route par sa forme, sans rien autour.
    fn own_cost(&mut self, route: &Route, ends: &Ends, usual: Route) -> f64 {
        route.points(ends.p.center, ends.q.center, &mut self.points);
        self.points.len().saturating_sub(2) as f64 * TURN
            + if route.shape.is_z() { 0.0 } else { L_SHAPE }
            + if route.shape == usual.shape { 0.0 } else { UNUSUAL }
            + f64::abs(route.start)
            + f64::abs(route.end)
            + route.middle.abs()
    }

    /// Vrai si une route en peigne tient sur ses deux équipements et ne passe sur aucun autre.
    fn is_open(&mut self, route: &Route, ends: &Ends) -> bool {
        ends.holds(route)
            && (self.left == 0 || self.cost(route, ends, 0.0, THROUGH_DEVICE, false, 0.0).is_some())
    }

    /// Dans un peigne où d'autres ont gardé leur place : celle qu'il donne si elle est libre, sinon celle d'avant, sinon la
    /// plus proche. Faute de place, celle qui longe le moins un câble gardé.
    fn free_slot(&mut self, ends: &Ends, comb: Route, before: Option<Route>) -> Option<Route> {
        let top_first = ends.p.center.y < ends.q.center.y;
        let mut best: Option<(f64, Route)> = None;
        for route in comb::slots(comb, before, top_first, &NEXT_SLOTS) {
            if !self.is_open(&route, ends) {
                continue;
            }
            let top = if top_first { ends.pair.0 } else { ends.pair.1 };
            let along = self.along(&route, ends, top);
            if along == 0.0 {
                return Some(route);
            }
            if best.is_none_or(|(least, _)| along < least) {
                best = Some((along, route));
            }
        }
        best.map(|(_, route)| route)
    }

    /// Longueur sur laquelle une route longe un câble gardé. Ceux du même équipement du haut partagent son palier.
    fn along(&mut self, route: &Route, ends: &Ends, top: usize) -> f64 {
        let mut points = std::mem::take(&mut self.points);
        route.points(ends.p.center, ends.q.center, &mut points);
        let near = ends.lane + LINE_GAP;
        let mut sum = 0.0;
        for segment in points.windows(2) {
            let (a, b) = (segment[0], segment[1]);
            let work = self.lines.visit(&Rect::from_points(a, b).expand(near), |rank| {
                let owner = self.owners[rank];
                if rank < self.settled && owner.0 != top && owner.1 != top {
                    sum += alongside((a, b), self.segments[rank], near);
                }
                true
            });
            self.left = self.left.saturating_sub(work);
        }
        self.points = points;
        sum
    }

    /// Vrai si une route passe sur un équipement, sauf ceux que `allowed` désigne.
    pub fn is_covered(&mut self, route: &Route, ends: &Ends, allowed: impl Fn(usize) -> bool) -> bool {
        let mut points = std::mem::take(&mut self.points);
        route.points(ends.p.center, ends.q.center, &mut points);
        let mut covered = false;
        for segment in points.windows(2) {
            let (a, b) = (segment[0], segment[1]);
            let zone = Rect::from_points(a, b).expand(ends.lane + LINE_GAP);
            let work = self.devices.visit(&zone, |rank| {
                let (device, place) = &self.boxes[rank];
                covered |= *device != ends.pair.0
                    && *device != ends.pair.1
                    && goes_through(a, b, place)
                    && !allowed(*device);
                !covered
            });
            self.left = self.left.saturating_sub(work);
            if covered {
                break;
            }
        }
        self.points = points;
        covered
    }

    /// Le coût d'une route, gênes comprises ; `None` dès qu'il atteint `limit`. `lines` : compter aussi les câbles. `ease` : ce
    /// qu'on ôte à l'air que chacun garde.
    fn cost(
        &mut self,
        route: &Route,
        ends: &Ends,
        own: f64,
        limit: f64,
        lines: bool,
        ease: f64,
    ) -> Option<f64> {
        let mut points = std::mem::take(&mut self.points);
        route.points(ends.p.center, ends.q.center, &mut points);
        let mut cost = own;
        let near = ends.lane + LINE_GAP - ease;
        for segment in points.windows(2) {
            let (a, b) = (segment[0], segment[1]);
            let zone = Rect::from_points(a, b).expand(near);
            let mut work = self.devices.visit(&zone, |device| {
                let (device, place) = &self.boxes[device];
                if *device != ends.pair.0
                    && *device != ends.pair.1
                    && goes_through(a, b, &place.expand(-ease))
                {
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

/// La place d'un équipement, avec l'air qu'il garde.
fn box_of(body: &Body) -> Rect {
    body.extent.expand(DEVICE_AIR)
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
