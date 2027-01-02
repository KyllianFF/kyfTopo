//! Les couloirs d'un plan rangé : la route de chaque câble à angle, entre les équipements et entre les noms.
//!
//! Un câble descend droit de son équipement, court de côté entre deux rangées, puis descend droit sur l'autre. Ceux d'un même
//! équipement vers une même rangée partagent ce couloir, comme les branches d'un arbre ; ceux d'un autre en prennent un autre.
//!
//! Le routeur de l'ouverture n'en sait rien et n'en dépend pas : ces routes se retiennent avec le schéma, comme celles qu'il choisit.

use super::zones::banner;
use super::{Foot, Role, is_stopped, named, role};
use crate::areas::area_frame;
use crate::body::Body;
use crate::cables::Wiring;
use crate::grid::Grid;
use crate::routes::{Ends, free_groups};
use crate::trace::{Course, Route, RouteShape};
use crate::{Texts, exits, placement::crosses};
use kyf_model::{Area, Document, Link, ObjectId};
use kyf_scene::area::AreaTitle;
use kyf_scene::{Point, Rect, Token};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::AtomicBool;

/// Deux équipements plus proches que cela en hauteur sont côte à côte : leur câble n'a pas de couloir.
const CLOSE: f64 = 90.0;
/// D'un couloir au suivant, et d'un couloir au bord d'un équipement.
const STEP: f64 = 12.0;
const BORDER: f64 = 18.0;
/// Couloirs essayés de chaque côté.
const TRIES: usize = 14;
/// Air gardé autour d'un équipement et d'un nom.
const ICON_AIR: f64 = 5.0;
const NAME_AIR: f64 = 3.0;
/// Et du bord d'une zone qu'un câble longe.
const EDGE_AIR: f64 = 10.0;
/// Deux câbles plus proches que cela ne se lisent plus.
const NEAR: f64 = 7.0;
/// Ce que coûtent un équipement et un nom traversés, une longueur le long d'un autre câble, un croisement, et un couloir de plus.
const ON_ICON: f64 = 10_000.0;
const ON_NAME: f64 = 800.0;
/// Un câble debout n'a pas toujours le choix de sa colonne : couper un titre coûte moins.
const ON_TITLE: f64 = 200.0;
const ALONG: f64 = 4.0;
const CROSSING: f64 = 12.0;
const FARTHER: f64 = 3.0;
/// Un couloir loin des deux rangées ne sert que si tous les autres passent sur un nom ou un équipement.
const FAR_AWAY: f64 = 600.0;
/// Entre les câbles qui partent d'un même équipement, puis entre ceux qui arrivent au même.
const START: f64 = 7.0;
const LEAST_START: f64 = 3.5;
const END: f64 = 10.0;
/// D'une place essayée à la suivante, quand il y a loin d'un équipement à l'autre ; combien entre les deux, et au-dehors.
const SIDE_STEP: f64 = 24.0;
const SIDE_TRIES: usize = 60;
const OUTSIDE: usize = 24;
/// Cases par côté.
const CELLS: f64 = 256.0;

/// Des câbles d'un même équipement vers une même rangée.
struct Bus {
    top: usize,
    /// Les paires, par leur rang, et leur équipement du bas.
    ties: Vec<(usize, usize)>,
}

/// La route des câbles à angle de ce document rangé. `moved` : les équipements qui viennent de bouger ; les câbles des autres gardent celle
/// que `before` leur donne, sauf si l'un des premiers s'est posé dessus. Un câble sans couloir libre n'est pas rendu : il choisira
/// sa route comme à l'ouverture. `None` : `stop` est passé à vrai avant la fin.
pub fn routes(
    document: &Document,
    texts: &Texts,
    moved: &HashSet<&ObjectId>,
    before: impl Fn(&ObjectId) -> Option<Route>,
    stop: &AtomicBool,
) -> Option<HashMap<ObjectId, Route>> {
    let links = document.links();
    let devices = document.devices();
    let bodies: Vec<Body> = devices.iter().map(Body::new).collect();
    let wiring = Wiring::new(document, &bodies);
    let courses: Vec<Course> = (0..wiring.kept.len())
        .map(|rank| wiring.course(&links[wiring.kept[rank]], &bodies, rank))
        .collect();
    let wires = wiring.wires();
    let (free, groups) = free_groups(&courses, &wires);
    let groups: Vec<&[usize]> = groups.iter().collect();
    let mut found: HashMap<ObjectId, Route> = HashMap::new();
    if groups.is_empty() {
        return Some(found);
    }
    let has_moved: Vec<bool> = devices.iter().map(|device| moved.contains(&device.id)).collect();
    let link = |rank: usize| -> &Link { &links[wiring.kept[rank]] };

    let mut field = Field::new(document, texts, &bodies);
    // Ce qui est imposé d'abord : les câbles droits, ou pliés à la main, et ceux qui vont tout droit.
    for (rank, course) in courses.iter().enumerate().filter(|(rank, _)| !free[*rank]) {
        let (a, b) = wires.pairs[rank];
        field.lay(&course.trace(wires.spreads[rank]), [a, b]);
    }
    // Ceux qui n'auront pas de couloir entre deux rangées.
    let mut others: Vec<usize> = Vec::new();
    // Puis ceux que rien ne touche.
    let mut buses: BTreeMap<(i64, i64, usize, i64), Bus> = BTreeMap::new();
    let key = |place: f64| (place * 100.0).round() as i64;
    for (rank, group) in groups.iter().enumerate() {
        let (p, q) = wires.pairs[group[0]];
        if !has_moved[p] && !has_moved[q] {
            let own: Vec<Option<Route>> = group.iter().map(|cable| before(&link(*cable).id)).collect();
            let traces = group.iter().zip(&own).filter_map(|(cable, route)| {
                let course = Course {
                    route: Some((*route)?),
                    ..courses[*cable]
                };
                Some(course.trace(wires.spreads[*cable]))
            });
            let traces: Vec<Vec<Point>> = traces.collect();
            if traces.len() == group.len()
                && !traces
                    .iter()
                    .any(|trace| field.is_covered(trace, [p, q], &has_moved))
            {
                traces.iter().for_each(|trace| field.lay(trace, [p, q]));
                let own = group.iter().zip(own);
                found.extend(own.filter_map(|(cable, route)| Some((link(*cable).id.clone(), route?))));
            }
            continue;
        }
        let (top, bottom) = if bodies[p].center.y < bodies[q].center.y {
            (p, q)
        } else {
            (q, p)
        };
        let (high, low) = (bodies[top].center, bodies[bottom].center);
        if low.y - high.y >= CLOSE {
            let key = (key(high.y), key(high.x), top, key(low.y));
            let bus = buses.entry(key).or_insert(Bus {
                top,
                ties: Vec::new(),
            });
            bus.ties.push((rank, bottom));
        } else {
            others.push(rank);
        }
    }

    // Le couloir de chacun.
    let mut landings: Vec<Option<f64>> = vec![None; groups.len()];
    let mut taken: HashMap<usize, Vec<f64>> = HashMap::new();
    for bus in buses.into_values() {
        if is_stopped(stop) {
            return None;
        }
        let own = taken.entry(bus.top).or_default();
        let is_hosts = bus
            .ties
            .iter()
            .all(|(_, bottom)| role(&devices[*bottom].kind) == Role::Host);
        let (landing, cost) = field.best(&bus.ties, bus.top, own, is_hosts);
        if cost < ON_ICON {
            own.push(landing);
            bus.ties
                .iter()
                .for_each(|(rank, _)| landings[*rank] = Some(landing));
            field.settle(&bus.ties, bus.top, landing);
            continue;
        }
        // Un seul qui n'a pas de place n'en prive pas les autres.
        for tie in &bus.ties {
            let own = taken.entry(bus.top).or_default();
            let (landing, cost) = field.best(&[*tie], bus.top, own, is_hosts);
            if cost < ON_ICON {
                own.push(landing);
                landings[tie.0] = Some(landing);
                field.settle(&[*tie], bus.top, landing);
            } else {
                others.push(tie.0);
            }
        }
    }
    // Ceux-là passent à côté : ils partent de côté, descendent entre deux colonnes, et arrivent de côté.
    for rank in others {
        if is_stopped(stop) {
            return None;
        }
        let (p, q) = wires.pairs[groups[rank][0]];
        if let Some(x) = field.beside(p, q) {
            let (a, b) = (bodies[p].center, bodies[q].center);
            let route = Route {
                middle: x - crate::number::round((a.x + b.x) / 2.0),
                ..Route::plain(RouteShape::HorizontalZ)
            };
            for cable in groups[rank] {
                found.insert(link(*cable).id.clone(), wires.turned(*cable, route));
            }
        }
    }

    // Où chacun part, et où il arrive.
    let ties: Vec<Tie> = groups
        .iter()
        .zip(&landings)
        .enumerate()
        .filter_map(|(rank, (group, landing))| {
            let (p, q) = wires.pairs[group[0]];
            let is_down = bodies[p].center.y < bodies[q].center.y;
            Some(Tie {
                rank,
                top: if is_down { p } else { q },
                bottom: if is_down { q } else { p },
                is_down,
                landing: (*landing)?,
                is_host: role(&devices[if is_down { q } else { p }].kind) == Role::Host,
                lane: wires.lane(group),
            })
        })
        .collect();
    let starts = starts(&ties, &bodies);
    let straight = (0..courses.len())
        .filter(|rank| !free[*rank])
        .map(|rank| wires.pairs[rank]);
    let ends = ends(&ties, straight, &bodies);
    for ((tie, start), end) in ties.iter().zip(starts).zip(ends) {
        let route = |start, end| {
            let down = Route {
                start,
                end,
                landing: Some(tie.landing),
                ..Route::plain(RouteShape::VerticalZ)
            };
            if tie.is_down { down } else { down.reversed() }
        };
        let group = groups[tie.rank];
        let pair: Ends = wires.ends(group, &bodies);
        let route = Some(route(start, end))
            .filter(|route| pair.holds(route))
            .unwrap_or(route(0.0, 0.0));
        for cable in group {
            found.insert(link(*cable).id.clone(), wires.turned(*cable, route));
        }
    }
    Some(found)
}

/// Une paire reliée par un couloir.
struct Tie {
    /// Son rang parmi les paires.
    rank: usize,
    top: usize,
    bottom: usize,
    /// Vrai si le premier équipement de la paire est celui du haut.
    is_down: bool,
    landing: f64,
    /// Vrai si l'équipement du bas est au bout du réseau.
    is_host: bool,
    /// Demi-largeur de ses câbles.
    lane: f64,
}

/// D'où part chaque câble. Ceux qui vont aux serveurs et aux postes descendent du milieu, en un seul tronc qui perd ses branches. Les autres
/// sont à côté : le premier qui tourne est le plus au bord, pour n'en couper aucun.
fn starts(ties: &[Tie], bodies: &[Body]) -> Vec<f64> {
    let mut all = vec![0.0; ties.len()];
    let mut tops: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (place, tie) in ties.iter().enumerate() {
        tops.entry(tie.top).or_default().push(place);
    }
    for own in tops.into_values() {
        let has_trunk = own.iter().any(|place| ties[*place].is_host);
        let aside = || own.iter().map(|place| &ties[*place]).filter(|tie| !tie.is_host);
        let mut landings: Vec<f64> = aside().map(|tie| tie.landing).collect();
        landings.sort_by(f64::total_cmp);
        landings.dedup();
        let Some(body) = own.first().map(|place| &bodies[ties[*place].top]) else {
            continue;
        };
        let room = body.extent.width() / 2.0 - 3.0 - aside().map(|tie| tie.lane).fold(0.0, f64::max);
        let count = landings.len() - usize::from(!has_trunk && !landings.is_empty());
        let step = (room / count.max(1) as f64).clamp(LEAST_START, START);
        let most = (room / step).floor().max(0.0);
        for place in own {
            let tie = &ties[place];
            if !tie.is_host {
                let after = landings.len() - landings.partition_point(|landing| *landing < tie.landing);
                let rank = after - usize::from(!has_trunk);
                let side = (bodies[tie.bottom].center.x - body.center.x).signum();
                all[place] = side * (rank as f64).min(most) * step;
            }
        }
    }
    all
}

/// Où arrive chaque câble, sur l'équipement du bas : celui qui vient de gauche est à gauche. `straight` : les paires reliées tout droit,
/// qui gardent le milieu.
fn ends(ties: &[Tie], straight: impl Iterator<Item = (usize, usize)>, bodies: &[Body]) -> Vec<f64> {
    let mut all = vec![0.0; ties.len()];
    let mut bottoms: BTreeMap<usize, Vec<(f64, f64, usize)>> = BTreeMap::new();
    for (place, tie) in ties.iter().enumerate() {
        let from = bodies[tie.top].center.x;
        bottoms
            .entry(tie.bottom)
            .or_default()
            .push((from, tie.landing, place));
    }
    let mut upright: HashSet<usize> = HashSet::new();
    for (a, b) in straight {
        if bodies[a].center.x == bodies[b].center.x {
            upright.insert(if bodies[a].center.y > bodies[b].center.y {
                a
            } else {
                b
            });
        }
    }
    for (bottom, mut own) in bottoms {
        let center = bodies[bottom].center.x;
        // Du même côté, le couloir le plus haut passe par-dessus les autres : il arrive le plus près du milieu.
        own.sort_by(|a, b| {
            let side = |from: f64| from > center;
            let height = a.1.total_cmp(&b.1);
            let height = if side(a.0) { height } else { height.reverse() };
            side(a.0)
                .cmp(&side(b.0))
                .then(height)
                .then(a.0.total_cmp(&b.0))
                .then(a.2.cmp(&b.2))
        });
        let count = own.len() + usize::from(upright.contains(&bottom));
        if count < 2 {
            continue;
        }
        let step = END.min((bodies[bottom].extent.width() - 8.0) / (count - 1) as f64);
        let before = own.iter().filter(|(from, ..)| *from <= center).count();
        for (rank, (_, _, place)) in own.iter().enumerate() {
            all[*place] = if upright.contains(&bottom) {
                let most = bodies[bottom].extent.width() / 2.0 - 4.0;
                let offset = if rank < before {
                    rank as f64 - before as f64
                } else {
                    (rank - before + 1) as f64
                };
                (offset * step).clamp(-most, most)
            } else {
                (rank as f64 - (count - 1) as f64 / 2.0) * step
            };
        }
    }
    all
}

/// Le plan, vu par les câbles qui cherchent un couloir.
struct Field<'a> {
    bodies: &'a [Body],
    icons: Grid,
    names: Vec<(usize, Rect)>,
    name_grid: Grid,
    lines: Vec<(Point, Point, [usize; 2])>,
    line_grid: Grid,
    zones: Vec<Banner>,
}

/// Ce qu'un câble évite d'une zone.
struct Banner {
    title: Option<Rect>,
    /// Le long du bord du haut, titre compris, et le long de celui du bas.
    edges: [Rect; 2],
}

impl Banner {
    fn new(area: &Area) -> Self {
        let frame = area_frame(area).rect;
        let height = banner(area, &frame);
        let edge = |top: f64, bottom: f64| Rect {
            min: Point::new(frame.min.x, top - EDGE_AIR),
            max: Point::new(frame.max.x, bottom + EDGE_AIR),
        };
        let title = AreaTitle::new(frame, &area.name, Token::Text, area.locked);
        Self {
            title: (height > 0.0).then(|| title.zone(1.0, true)),
            edges: [
                edge(frame.min.y, frame.min.y + height),
                edge(frame.max.y, frame.max.y),
            ],
        }
    }

    /// Ce que coûte un morceau de câble à celle-ci. Il entre et sort tout droit sans rien coûter ; il ne longe pas un bord.
    fn cost(&self, a: Point, b: Point) -> f64 {
        let is_along = a.y == b.y && self.edges.iter().any(|edge| crosses(a, b, edge));
        let is_over = self.title.is_some_and(|title| crosses(a, b, &title));
        let along = if is_along { ON_NAME } else { 0.0 };
        along + if is_over { ON_TITLE } else { 0.0 }
    }
}

impl<'a> Field<'a> {
    fn new(document: &Document, texts: &Texts, bodies: &'a [Body]) -> Self {
        let rooms = exits::rooms(document, texts);
        let feet = named(document, texts, &rooms, false, super::NAMED_AT);
        let all = bodies
            .iter()
            .map(|body| body.extent)
            .reduce(|all, one| all.union(&one));
        let all = all.unwrap_or(Rect::square(Point::default(), 1.0)).expand(200.0);
        let mut field = Self {
            bodies,
            icons: Grid::new(&all, CELLS),
            names: Vec::with_capacity(bodies.len()),
            name_grid: Grid::new(&all, CELLS),
            lines: Vec::new(),
            line_grid: Grid::new(&all, CELLS),
            zones: document.areas().iter().map(Banner::new).collect(),
        };
        for (rank, (body, foot)) in bodies.iter().zip(&feet).enumerate() {
            field.icons.add(&body.extent.expand(ICON_AIR));
            if let Some(name) = name_of(body, *foot) {
                field.name_grid.add(&name);
                field.names.push((rank, name));
            }
        }
        // Le cadre d'un renvoi se lit comme un nom. Il n'est à personne : les câbles de son équipement l'évitent aussi.
        for room in rooms.iter().flat_map(|room| [&room.up, &room.down]).flatten() {
            field.name_grid.add(room);
            field.names.push((usize::MAX, *room));
        }
        field
    }

    /// Pose un câble.
    fn lay(&mut self, trace: &[Point], ends: [usize; 2]) {
        for pair in trace.windows(2) {
            self.line_grid.add_line(pair[0], pair[1], NEAR);
            self.lines.push((pair[0], pair[1], ends));
        }
    }

    /// Vrai si ce tracé passe sur un des équipements que `matters` désigne.
    fn is_covered(&mut self, trace: &[Point], ends: [usize; 2], matters: &[bool]) -> bool {
        trace.windows(2).any(|pair| {
            let mut is_covered = false;
            let bodies = self.bodies;
            self.icons.visit(&Rect::from_points(pair[0], pair[1]), |rank| {
                is_covered |= matters[rank]
                    && !ends.contains(&rank)
                    && crosses(pair[0], pair[1], &bodies[rank].extent.expand(ICON_AIR));
                !is_covered
            });
            is_covered
        })
    }

    /// Le meilleur couloir pour tous ces câbles, et ce qu'il coûte.
    fn best(&mut self, ties: &[(usize, usize)], top: usize, own: &[f64], is_hosts: bool) -> (f64, f64) {
        let high = self.bodies[top].extent.max.y;
        let low = ties
            .iter()
            .map(|(_, bottom)| self.bodies[*bottom].extent.min.y)
            .fold(f64::INFINITY, f64::min);
        let (first, last) = (high + BORDER, low - BORDER);
        let middle = (f64::midpoint(self.bodies[top].center.y, low + 28.0) / 2.0).round() * 2.0;
        let mut tries: Vec<(f64, f64)> = Vec::new();
        for step in 0..TRIES {
            let (away, cost) = (step as f64 * STEP, step as f64 * FARTHER);
            tries.push((last - away, cost + if is_hosts { 0.0 } else { 20.0 }));
            tries.push((first + away, cost + 30.0));
            if !is_hosts {
                tries.push((middle - away, cost));
                tries.push((middle + away, cost + 1.0));
            }
        }
        // Entre deux rangées éloignées, il y en a d'autres : un couloir au milieu peut être le seul libre.
        let between = ((last - first) / SIDE_STEP).max(0.0) as usize;
        let all = (TRIES / 2..between.min(SIDE_TRIES)).map(|step| step as f64);
        tries.extend(all.map(|step| (first + step * SIDE_STEP, FAR_AWAY + step)));
        // Un couloir où l'équipement a déjà des câbles : ils font la même branche.
        tries.extend(own.iter().map(|landing| (*landing, 10.0)));
        tries.retain(|(landing, _)| *landing >= first.min(last) && *landing <= last.max(first));
        tries.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.total_cmp(&b.0)));
        let mut best = (f64::midpoint(high, low), f64::INFINITY);
        for (landing, cost) in tries {
            if cost >= best.1 {
                break;
            }
            let cost = self.cost(ties, top, landing, cost, best.1);
            if cost < best.1 {
                best = (landing, cost);
            }
        }
        best
    }

    /// La colonne libre la plus proche où descend un câble qui part et arrive de côté, et le pose. `None` : toutes passent sur un équipement.
    fn beside(&mut self, p: usize, q: usize) -> Option<f64> {
        let (a, b) = (self.bodies[p].center, self.bodies[q].center);
        let (low, high) = (a.x.min(b.x), a.x.max(b.x));
        let pieces = |x: f64| {
            let (one, other) = (Point::new(x, a.y), Point::new(x, b.y));
            [(a, one, q), (one, other, q), (other, b, q)]
        };
        // Entre les deux d'abord, puis dehors.
        let count = (((high - low) / SIDE_STEP) as usize).clamp(1, SIDE_TRIES);
        let inside = (1..count).map(|rank| low + (high - low) * rank as f64 / count as f64);
        let outside = (2..OUTSIDE).flat_map(|rank| {
            let away = rank as f64 * SIDE_STEP;
            [low - away, high + away]
        });
        let mut tries: Vec<(f64, f64)> = [b.x, a.x]
            .into_iter()
            .chain(inside)
            .chain(outside)
            .map(|x| {
                let out = (low - x).max(x - high).max(0.0);
                (x.round(), (x - f64::midpoint(low, high)).abs() * 0.02 + out)
            })
            .collect();
        tries.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.total_cmp(&b.0)));
        let mut best: Option<f64> = None;
        let mut least = ON_ICON;
        for (x, cost) in tries {
            if cost >= least {
                break;
            }
            let cost = self.price(&pieces(x), p, cost, least);
            if cost < least {
                (best, least) = (Some(x), cost);
            }
        }
        if let Some(x) = best {
            pieces(x).iter().for_each(|(a, b, _)| self.lay(&[*a, *b], [p, q]));
        }
        best
    }

    /// Les morceaux de ces câbles : ce qu'ils ont en commun n'y est qu'une fois.
    fn pieces(&self, ties: &[(usize, usize)], top: usize, landing: f64) -> Vec<(Point, Point, usize)> {
        let from = self.bodies[top].center;
        let places = ties.iter().map(|(_, bottom)| self.bodies[*bottom].center.x);
        let (low, high) = places.fold((from.x, from.x), |(low, high), x| (low.min(x), high.max(x)));
        let mut pieces = vec![
            (from, Point::new(from.x, landing), top),
            (Point::new(low, landing), Point::new(high, landing), top),
        ];
        pieces.extend(ties.iter().map(|(_, bottom)| {
            let to = self.bodies[*bottom].center;
            (Point::new(to.x, landing), to, *bottom)
        }));
        pieces
    }

    fn cost(&mut self, ties: &[(usize, usize)], top: usize, landing: f64, own: f64, limit: f64) -> f64 {
        let pieces = self.pieces(ties, top, landing);
        self.price(&pieces, top, own, limit)
    }

    /// Ce que coûtent ces morceaux de câbles, tous partis de `top`, en plus de `own`. Au-delà de `limit`, le compte s'arrête.
    fn price(&mut self, pieces: &[(Point, Point, usize)], top: usize, own: f64, limit: f64) -> f64 {
        let mut cost = own;
        for (a, b, end) in pieces.iter().copied() {
            let zone = Rect::from_points(a, b);
            let bodies = self.bodies;
            self.icons.visit(&zone, |rank| {
                if rank != top && rank != end && crosses(a, b, &bodies[rank].extent.expand(ICON_AIR)) {
                    cost += ON_ICON;
                }
                cost < limit
            });
            let names = &self.names;
            self.name_grid.visit(&zone, |place| {
                let (rank, name) = &names[place];
                if *rank != top && *rank != end && crosses(a, b, &name.expand(NAME_AIR)) {
                    cost += ON_NAME;
                }
                cost < limit
            });
            cost += self.zones.iter().map(|zone| zone.cost(a, b)).sum::<f64>();
            let lines = &self.lines;
            self.line_grid.visit(&zone.expand(NEAR), |place| {
                let (c, d, ends) = lines[place];
                // Deux câbles du même équipement du haut font la même branche. Ceux qui arrivent au même se rangeront côte à côte.
                if !ends.contains(&top) {
                    if end == top || !ends.contains(&end) {
                        cost += ALONG * along((a, b), (c, d));
                    }
                    cost += if is_cross((a, b), (c, d)) { CROSSING } else { 0.0 };
                }
                cost < limit
            });
            if cost >= limit {
                break;
            }
        }
        cost
    }

    /// Pose ces câbles dans ce couloir.
    fn settle(&mut self, ties: &[(usize, usize)], top: usize, landing: f64) {
        for (a, b, end) in self.pieces(ties, top, landing) {
            self.lay(&[a, b], [top, end]);
        }
    }
}

/// La place du nom d'un équipement, à côté de lui ou dessous. `None` : il n'en a pas.
fn name_of(body: &Body, foot: Foot) -> Option<Rect> {
    let center = body.center;
    let half = foot.top;
    if foot.bottom > half {
        Some(Rect {
            min: Point::new(center.x - foot.left.min(foot.right), center.y + half),
            max: Point::new(center.x + foot.right.min(foot.left), center.y + foot.bottom),
        })
    } else if foot.right > half {
        Some(Rect {
            min: Point::new(center.x + half, center.y - 10.0),
            max: Point::new(center.x + foot.right, center.y + 10.0),
        })
    } else {
        None
    }
}

/// Longueur sur laquelle deux morceaux, couchés ou debout, se suivent de trop près.
fn along((a, b): (Point, Point), (c, d): (Point, Point)) -> f64 {
    let shared = |a: f64, b: f64, c: f64, d: f64| (a.max(b).min(c.max(d)) - a.min(b).max(c.min(d))).max(0.0);
    if a.y == b.y && c.y == d.y && (a.y - c.y).abs() < NEAR {
        shared(a.x, b.x, c.x, d.x)
    } else if a.x == b.x && c.x == d.x && (a.x - c.x).abs() < NEAR {
        shared(a.y, b.y, c.y, d.y)
    } else {
        0.0
    }
}

/// Vrai si un morceau couché en croise un debout.
fn is_cross(one: (Point, Point), other: (Point, Point)) -> bool {
    let crosses = |(a, b): (Point, Point), (c, d): (Point, Point)| {
        a.y == b.y
            && c.x == d.x
            && a.x.min(b.x) < c.x
            && c.x < a.x.max(b.x)
            && c.y.min(d.y) < a.y
            && a.y < c.y.max(d.y)
    };
    crosses(one, other) || crosses(other, one)
}
