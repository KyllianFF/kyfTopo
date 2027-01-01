//! Pendant qu'on déplace des équipements : seuls leurs câbles se retracent, par-dessus le reste du plan qui ne bouge pas.
//!
//! Chaque image part des places de départ, jamais de l'image d'avant : aucune erreur ne s'accumule. Seule la route d'un
//! câble se souvient de l'image d'avant, pour ne pas hésiter entre deux.

use crate::body::Body;
use crate::cables::{self, Cable, Wiring};
use crate::corners::Fixed;
use crate::hints::{Hints, carried};
use crate::routes::{self, Again, Combed, Field};
use crate::trace::{Course, Route};
use kyf_model::{Device, Document, Link, ObjectId};
use kyf_scene::path::Ellipse;
use kyf_scene::{Point, Scene};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Au-delà, les câbles prennent leur route habituelle, sans chercher : l'image reste fluide sur un poste plus lent.
const MAX_SEARCHED: usize = 1_000;
/// Lectures de la grille pour une image, au plus : quelques millisecondes. Ensuite, un câble garde sa route.
const FRAME_WORK: usize = 1_000_000;

/// Un déplacement en cours. Il ne garde rien du document : il peut vivre à côté de lui.
pub struct Gesture {
    /// Les équipements déplacés, à leur place de départ, avec leur rang.
    moved: Vec<(usize, Device)>,
    is_moved: Vec<bool>,
    /// Tous les équipements ; ceux qui bougent sont à leur place de la dernière image.
    bodies: Vec<Body>,
    /// Les câbles touchés, dans l'ordre du document. Les rangs qui suivent sont ceux de cette liste.
    links: Vec<Link>,
    wiring: Wiring,
    /// Leur dessin au départ, et l'axe de ceux dont les deux bouts bougent.
    base: Vec<Cable>,
    axes: Vec<Vec<Point>>,
    /// Vrai si les deux bouts bougent.
    whole: Vec<bool>,
    /// La route que chacun a choisie : au départ, et à la dernière image.
    start: Vec<Option<Route>>,
    now: Vec<Option<Route>>,
    combs: Option<Combs>,
    /// Ce qui ne bouge pas : ce qu'on évite, et ce qu'on enjambe.
    field: Field,
    fixed: Fixed,
    /// Vrai si trop de câbles choisissent : aucun ne cherche.
    crowded: bool,
}

/// Le peigne dépend de tous ses câbles, même de ceux qui ne bougent pas.
struct Combs {
    ids: Vec<ObjectId>,
    /// Chaque paire, dans l'ordre du document ; avec le rang de son premier câble si le geste la touche.
    pairs: Vec<((usize, usize), Option<usize>)>,
}

/// Une image du geste.
pub struct Frame {
    /// Les câbles touchés, dans l'ordre du document. Leurs rangs sont ceux du document.
    pub cables: Vec<Cable>,
}

impl Gesture {
    /// Prépare le déplacement de ces équipements. `hints` : ce qu'a laissé le dessin à l'écran.
    ///
    /// Rend aussi la scène de tout ce qui ne bouge pas, sans aucune étiquette : sans les câbles touchés, les ponts ne sont
    /// plus les mêmes.
    pub fn new(document: &Document, hints: &Hints, devices: &[ObjectId]) -> (Self, Scene) {
        let bodies: Vec<Body> = document.devices().iter().map(Body::new).collect();
        let mut is_moved = vec![false; bodies.len()];
        for rank in devices.iter().filter_map(|id| document.rank(id)) {
            is_moved[rank] = true;
        }
        let wiring = Wiring::new(document, &bodies);
        let link = |rank: usize| &document.links()[wiring.kept[rank]];
        let mut courses: Vec<Course> = (0..wiring.kept.len())
            .map(|rank| wiring.course(link(rank), &bodies, rank))
            .collect();
        let has_choice: Vec<bool> = courses.iter().map(routes::is_free).collect();
        let can_choose: Vec<bool> = courses.iter().map(routes::can_choose).collect();
        cables::route(document, Some(hints), &bodies, &wiring, &mut courses);

        let is_touched = |rank: &usize| {
            let (a, b) = wiring.ends[*rank];
            is_moved[a] || is_moved[b]
        };
        let (touched, others): (Vec<usize>, Vec<usize>) = (0..courses.len()).partition(is_touched);
        let trace = |ranks: &[usize]| {
            let own = wiring.only(ranks);
            let cable = |(rank, all): (usize, &usize)| own.cable(link(*all), &courses[*all], rank);
            let mut cables: Vec<Cable> = ranks.iter().enumerate().map(cable).collect();
            own.ring_all(&mut cables, |rank| courses[ranks[rank]]);
            (own, cables)
        };
        let (_, mut rest) = trace(&others);
        let fixed = cables::draw_with(&mut rest, Fixed::new);
        let still = document.devices().iter().zip(&is_moved);
        let still = still.filter(|(_, moved)| !**moved).map(|(device, _)| device);
        let scene = crate::scene(rest, |rank| Some(&document.links().get(rank)?.id), still);

        let mut field = Field::new(&bodies, courses.len(), |device| !is_moved[device]);
        // Les câbles sans choix d'abord, comme pour un plan entier.
        for choice in [false, true] {
            for rank in others.iter().filter(|rank| has_choice[**rank] == choice) {
                field.occupy(&courses[*rank].trace(wiring.spreads[*rank]), wiring.pairs[*rank]);
            }
        }
        field.mark();

        let combs = document.cabling().combed.then(|| {
            let local: HashMap<usize, usize> = touched
                .iter()
                .enumerate()
                .map(|(rank, all)| (*all, rank))
                .collect();
            let mut seen = HashSet::new();
            // Un câble touché peut être aligné au départ, et ne plus l'être ensuite.
            let is_in = |rank: &usize| has_choice[*rank] || can_choose[*rank] && local.contains_key(rank);
            let pairs = (0..courses.len()).filter(|rank| is_in(rank) && seen.insert(wiring.pairs[*rank]));
            Combs {
                ids: document
                    .devices()
                    .iter()
                    .map(|device| device.id.clone())
                    .collect(),
                pairs: pairs
                    .map(|rank| (wiring.pairs[rank], local.get(&rank).copied()))
                    .collect(),
            }
        });
        let (own, base) = trace(&touched);
        let whole: Vec<bool> = own
            .ends
            .iter()
            .map(|(a, b)| is_moved[*a] && is_moved[*b])
            .collect();
        let axis = |(rank, all): (usize, &usize)| {
            if whole[rank] {
                courses[*all].trace(own.spreads[rank])
            } else {
                Vec::new()
            }
        };
        let start: Vec<Option<Route>> = touched
            .iter()
            .map(|rank| {
                let course = &courses[*rank];
                let usual = || Route::usual(course.from.center, course.to.center);
                can_choose[*rank].then(|| course.route.unwrap_or_else(usual))
            })
            .collect();
        let searched = touched
            .iter()
            .zip(&whole)
            .filter(|(rank, whole)| can_choose[**rank] && !**whole);
        let gesture = Self {
            moved: document
                .devices()
                .iter()
                .enumerate()
                .filter(|(rank, _)| is_moved[*rank])
                .map(|(rank, device)| {
                    let mut own =
                        Device::new(device.id.clone(), Arc::clone(&device.kind), "", device.position);
                    own.size = device.size;
                    // Son signe le suit.
                    own.details.clone_from(&device.details);
                    (rank, own)
                })
                .collect(),
            crowded: searched.count() > MAX_SEARCHED,
            links: touched.iter().map(|rank| link(*rank).clone()).collect(),
            axes: touched.iter().enumerate().map(axis).collect(),
            now: start.clone(),
            start,
            wiring: own,
            base,
            whole,
            combs,
            field,
            fixed,
            is_moved,
            bodies: bodies.clone(),
        };
        (gesture, scene)
    }

    /// Les câbles touchés quand les équipements sont décalés de `by` depuis leur place de départ.
    pub fn frame(&mut self, by: Point) -> Frame {
        for (rank, device) in &self.moved {
            self.bodies[*rank] = Body::new(&moved(device, by));
        }
        let is_shifted = if by == Point::default() {
            self.now.clone_from(&self.start);
            self.whole.clone()
        } else {
            self.choose(by)
        };
        let courses: Vec<Course> = (0..self.links.len()).map(|rank| self.course(rank)).collect();
        let cable = |rank: usize| {
            if is_shifted[rank] {
                shifted(&self.base[rank], by)
            } else {
                self.wiring.cable(&self.links[rank], &courses[rank], rank)
            }
        };
        let mut cables: Vec<Cable> = (0..self.links.len()).map(cable).collect();
        for group in self
            .wiring
            .aggregates()
            .iter()
            .filter(|group| !is_shifted[group[0]])
        {
            self.wiring.ring(&mut cables, group, &courses[group[0]]);
        }
        cables::draw_with(&mut cables, |traces| self.fixed.over(traces));
        Frame { cables }
    }

    /// Un câble touché, avec sa route de la dernière image.
    fn course(&self, rank: usize) -> Course<'_> {
        let mut course = self.wiring.course(&self.links[rank], &self.bodies, rank);
        if routes::is_free(&course) {
            course.route = self.now[rank];
        }
        course
    }

    /// Choisit les routes de cette image. Rend, pour chaque câble, s'il est seulement décalé.
    fn choose(&mut self, by: Point) -> Vec<bool> {
        let Self {
            field,
            links,
            bodies,
            wiring,
            is_moved,
            now,
            ..
        } = self;
        let mut is_shifted = self.whole.clone();
        let wires = wiring.wires();
        let mut courses: Vec<Course> = (0..links.len())
            .map(|rank| wiring.course(&links[rank], bodies, rank))
            .collect();
        let (free, groups) = routes::free_groups(&courses, &wires);
        let combs = self.combs.as_ref().map(|combs| combs.routes(bodies, &free));
        let comb = |first: usize| combs.as_ref()?.get(&first).copied();
        let spot = |rank: usize| {
            let (a, b) = wiring.pairs[rank];
            [bodies[a].center, bodies[b].center]
        };
        // La route de départ d'une paire, qui suit ses équipements.
        let followed = |first: usize| {
            let (a, b) = wiring.pairs[first];
            let moves = [a, b].map(|device| if is_moved[device] { by } else { Point::default() });
            carried(wires.turned(first, self.start[first]?), spot(first), moves)
        };
        let before = now.clone();
        let mut give = |courses: &mut [Course], group: &[usize], route: Route| {
            wires.give(courses, group, route);
            for rank in group {
                now[*rank] = courses[*rank].route;
            }
        };
        if self.crowded {
            for group in groups.iter() {
                let first = group[0];
                let ends = wires.ends(group, bodies);
                let usual = Route::usual(ends.p.center, ends.q.center);
                let route = match followed(first).filter(|_| is_shifted[first]) {
                    Some(route) => route,
                    None => comb(first).filter(|route| ends.holds(route)).unwrap_or(usual),
                };
                give(&mut courses, group, route);
            }
            return is_shifted;
        }
        field.rewind();
        field.left = FRAME_WORK;
        for (device, _) in &self.moved {
            field.place(*device, &bodies[*device]);
        }
        for rank in (0..links.len()).filter(|rank| !free[*rank]) {
            let pair = wiring.pairs[rank];
            if is_shifted[rank] {
                field.occupy(&offset(&self.axes[rank], by), pair);
            } else {
                field.occupy(&courses[rank].trace(wiring.spreads[rank]), pair);
            }
        }
        // Un câble décalé qui passerait sur un équipement choisit, comme les autres.
        let mut choosing = Vec::new();
        for group in groups.iter() {
            let first = group[0];
            let ends = wires.ends(group, bodies);
            match followed(first).filter(|_| is_shifted[first]) {
                Some(route) if !field.is_covered(&route, &ends, |device| is_moved[device]) => {
                    give(&mut courses, group, route);
                    field.occupy_all(&courses, &wires, group);
                }
                _ => choosing.push(group),
            }
        }
        for group in choosing {
            let first = group[0];
            for rank in group {
                is_shifted[*rank] = false;
            }
            let again = Again {
                route: before[first].map(|route| wires.turned(first, route)),
                slot: followed(first),
            };
            let route = field.best(&wires.ends(group, bodies), comb(first), Some(again));
            give(&mut courses, group, route);
            field.occupy_all(&courses, &wires, group);
        }
        is_shifted
    }

    /// La scène d'une image : les câbles touchés, puis les équipements déplacés de `by`, sans leurs noms.
    pub fn scene(&self, frame: Frame, by: Point) -> Scene {
        let devices: Vec<Device> = self.moved.iter().map(|(_, device)| moved(device, by)).collect();
        let link = |rank: usize| {
            let own = self.wiring.kept.binary_search(&rank).ok()?;
            Some(&self.links.get(own)?.id)
        };
        crate::scene(frame.cables, link, devices.iter())
    }

    /// Ce qu'il faut retenir pour le plan d'après : les câbles touchés y ont la route de la dernière image, si les
    /// équipements y sont à la même place. Trop nombreux, ils n'ont rien cherché : le plan leur choisit une route.
    #[must_use]
    pub fn finish(self, hints: &Hints) -> Hints {
        let mut hints = hints.clone();
        if self.crowded {
            return hints;
        }
        let courses: Vec<Course> = (0..self.links.len())
            .map(|rank| self.wiring.course(&self.links[rank], &self.bodies, rank))
            .collect();
        let wires = self.wiring.wires();
        for group in routes::free_groups(&courses, &wires).1.iter() {
            let lane = wires.lane(group);
            for rank in group {
                let (a, b) = self.wiring.ends[*rank];
                let at = [self.bodies[a].center, self.bodies[b].center];
                if let Some(route) = self.now[*rank] {
                    hints.hold(&self.links[*rank], route, at, (self.wiring.spreads[*rank], lane));
                }
            }
        }
        hints
    }
}

impl Combs {
    /// La route en peigne de chaque paire touchée, rangée sous son premier câble.
    fn routes(&self, bodies: &[Body], free: &[bool]) -> HashMap<usize, Route> {
        let is_free = |own: &Option<usize>| own.is_none_or(|rank| free[rank]);
        let pairs = || self.pairs.iter().filter(|(_, own)| is_free(own));
        let id = |device: usize| self.ids[device].to_string();
        let combed: Combed = Some(&id);
        let all: Vec<(usize, usize)> = pairs().map(|(pair, _)| *pair).collect();
        let routes = routes::combs(&all, bodies, combed);
        pairs()
            .zip(routes)
            .filter_map(|((_, own), route)| Some(((*own)?, route?)))
            .collect()
    }
}

/// Un équipement décalé.
fn moved(device: &Device, by: Point) -> Device {
    let mut device = device.clone();
    device.position.x += by.x;
    device.position.y += by.y;
    device
}

fn offset(points: &[Point], by: Point) -> Vec<Point> {
    let point = |point: &Point| Point::new(point.x + by.x, point.y + by.y);
    points.iter().map(point).collect()
}

/// Un câble dont les deux bouts ont bougé ensemble. Ses ponts restent à dessiner.
fn shifted(cable: &Cable, by: Point) -> Cable {
    let route = cable.route.map(|route| Route {
        landing: route.landing.map(|place| {
            // Le palier est une hauteur pour un Z vertical, une abscisse pour l'autre.
            place
                + if route.shape.leaves_vertically() {
                    by.y
                } else {
                    by.x
                }
        }),
        ..route
    });
    let ring = cable.ring.map(|ring| Ellipse {
        center: Point::new(ring.center.x + by.x, ring.center.y + by.y),
        ..ring
    });
    Cable {
        route,
        ring,
        trace: offset(&cable.trace, by),
        strands: cable.strands.iter().map(|strand| offset(strand, by)).collect(),
        paths: Vec::new(),
        ..*cable
    }
}
