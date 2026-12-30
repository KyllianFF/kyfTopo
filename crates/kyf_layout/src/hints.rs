//! La mémoire du dessin d'avant : après une modification, ce que rien n'a touché reste où il était.
//!
//! Tout est noté par identifiant : d'un document à l'autre, les rangs changent. Sans mémoire, un document se trace comme à
//! l'ouverture.

use crate::Layout;
use crate::body::Body;
use crate::bundles::STRAND_STEP;
use crate::cables::Wiring;
use crate::groups::Groups;
use crate::routes::{Wires, free_groups};
use crate::trace::{Course, Route};
use kyf_model::{CableShape, Document, Link, ObjectId};
use kyf_scene::Point;
use std::collections::HashMap;

/// Deux places plus proches que cela sont la même : un calcul peut les séparer d'une poussière.
const SAME: f64 = 1e-6;

/// Ce qu'un dessin laisse à celui d'après : la route de chaque câble, et où étaient ses équipements.
#[derive(Clone, Debug, Default)]
pub struct Hints {
    /// Vrai si les câbles étaient en peigne : une autre façon de les ranger les refait tous.
    combed: bool,
    /// Vrai si une route a été choisie sans tout regarder.
    partial: bool,
    devices: HashMap<ObjectId, Place>,
    routes: HashMap<ObjectId, Past>,
}

/// La place d'un équipement : son centre, sa largeur et sa hauteur.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    center: Point,
    size: Point,
}

/// La route d'un câble qui l'a choisie.
#[derive(Clone, Debug, PartialEq)]
struct Past {
    route: Route,
    ends: [ObjectId; 2],
    /// Où étaient ces deux équipements.
    at: [Point; 2],
    /// Son écart à l'axe, et la demi-largeur des câbles de sa paire.
    spread: f64,
    lane: f64,
    /// Vrai si l'utilisateur vient de voir cette route à cette place, et que rien n'a bougé depuis : elle est gardée sans rien
    /// vérifier. Une autre action l'efface : voir [`Hints::unseen`].
    held: bool,
}

/// Ce qui sépare deux mémoires : pour chaque route et chaque équipement qui diffère, ce qu'en disait la première ; `None` si
/// elle n'en disait rien.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lost {
    /// [`Hints::combed`] et [`Hints::partial`] ; `None` s'ils sont les mêmes.
    kind: Option<(bool, bool)>,
    devices: HashMap<ObjectId, Option<Place>>,
    routes: HashMap<ObjectId, Option<Past>>,
}

impl Lost {
    /// Combien de routes et de places sont retenues.
    pub fn len(&self) -> usize {
        self.routes.len() + self.devices.len()
    }

    /// Vrai si aucune ne l'est.
    pub fn is_empty(&self) -> bool {
        self.kind.is_none() && self.len() == 0
    }
}

/// Ce que `before` disait et que `after` ne dit plus.
fn differing<T: Clone + PartialEq>(
    before: &HashMap<ObjectId, T>,
    after: &HashMap<ObjectId, T>,
) -> HashMap<ObjectId, Option<T>> {
    let changed = before.iter().filter(|(id, own)| after.get(*id) != Some(*own));
    let changed = changed.map(|(id, own)| (id.clone(), Some(own.clone())));
    let added = after.keys().filter(|id| !before.contains_key(*id));
    changed.chain(added.map(|id| (id.clone(), None))).collect()
}

fn put_back<T: Clone>(all: &mut HashMap<ObjectId, T>, lost: &HashMap<ObjectId, Option<T>>) {
    for (id, own) in lost {
        match own {
            Some(own) => all.insert(id.clone(), own.clone()),
            None => all.remove(id),
        };
    }
}

impl Place {
    fn new(body: &Body) -> Self {
        Self {
            center: body.center,
            size: Point::new(body.extent.width(), body.extent.height()),
        }
    }
}

/// De `a` à `b` ; rien du tout s'ils sont au même endroit.
fn between(a: Point, b: Point) -> Point {
    let by = Point::new(b.x - a.x, b.y - a.y);
    if is_same(by, Point::default()) {
        Point::default()
    } else {
        by
    }
}

fn is_same(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < SAME && (a.y - b.y).abs() < SAME
}

impl Hints {
    /// Retient un document tracé.
    pub fn new(document: &Document, layout: &Layout) -> Self {
        let links = document.links();
        let bodies = document
            .devices()
            .iter()
            .map(|device| (device, Body::new(device)));
        let devices: HashMap<_, _> = bodies
            .map(|(device, body)| (device.id.clone(), Place::new(&body)))
            .collect();
        let chosen = |rank: &usize| {
            let cable = &layout.cables[*rank];
            cable.shape == CableShape::Angled && cable.route.is_some() && links[cable.link].landing.is_none()
        };
        let pair = |rank: usize| {
            let link = &links[layout.cables[rank].link];
            let (a, b) = (&link.a.device, &link.b.device);
            (if a <= b { (a, b) } else { (b, a) }, rank)
        };
        let mut routes = HashMap::with_capacity(layout.cables.len());
        for group in Groups::new((0..layout.cables.len()).filter(chosen).map(pair)).iter() {
            let reach = |rank: &usize| {
                let cable = &layout.cables[*rank];
                cable.spread.abs() + cable.strands.len().saturating_sub(1) as f64 * STRAND_STEP / 2.0
            };
            let lane = group.iter().map(reach).fold(0.0, f64::max);
            for rank in group {
                let cable = &layout.cables[*rank];
                let link = &links[cable.link];
                let ends = [link.a.device.clone(), link.b.device.clone()];
                let at = |end: &ObjectId| devices.get(end).map(|place| place.center);
                if let (Some(route), Some(from), Some(to)) = (cable.route, at(&ends[0]), at(&ends[1])) {
                    let past = Past {
                        route,
                        at: [from, to],
                        ends,
                        spread: cable.spread,
                        lane,
                        held: false,
                    };
                    routes.insert(link.id.clone(), past);
                }
            }
        }
        Self {
            combed: document.cabling().combed,
            partial: layout.shortcuts.routes,
            devices,
            routes,
        }
    }

    /// Refait une mémoire à partir de routes enregistrées avec ce document : voir [`Hints::routes`]. Les places et les écarts se
    /// recalculent. Une route d'un câble absent, ou qui n'en choisit pas, ne compte pas.
    ///
    /// Une route qui passe sur un équipement est gardée : elle était peut-être ainsi à l'écran, faute de mieux.
    pub fn from_routes(document: &Document, routes: impl Fn(&ObjectId) -> Option<Route>) -> Self {
        let links = document.links();
        let bodies: Vec<Body> = document.devices().iter().map(Body::new).collect();
        let wiring = Wiring::new(document, &bodies);
        let courses: Vec<Course> = (0..wiring.kept.len())
            .map(|rank| wiring.course(&links[wiring.kept[rank]], &bodies, rank))
            .collect();
        let wires = wiring.wires();
        let mut known = HashMap::new();
        for group in free_groups(&courses, &wires).1.iter() {
            let lane = wires.lane(group);
            for rank in group {
                let link = &links[wiring.kept[*rank]];
                let (a, b) = wiring.ends[*rank];
                if let Some(route) = routes(&link.id) {
                    let past = Past {
                        route,
                        ends: [link.a.device.clone(), link.b.device.clone()],
                        at: [bodies[a].center, bodies[b].center],
                        spread: wiring.spreads[*rank],
                        lane,
                        held: false,
                    };
                    known.insert(link.id.clone(), past);
                }
            }
        }
        let devices = document.devices().iter().zip(&bodies);
        Self {
            combed: document.cabling().combed,
            partial: false,
            devices: devices
                .map(|(device, body)| (device.id.clone(), Place::new(body)))
                .collect(),
            routes: known,
        }
    }

    /// Les routes à enregistrer avec ce document : celles des câbles dont les deux équipements sont encore là où elles ont été
    /// choisies. Le dessin peut avoir du retard sur lui. Aucune si elles ont été choisies sans tout regarder : à l'ouverture,
    /// mieux vaut choisir de nouveau.
    pub fn routes<'a>(&'a self, document: &'a Document) -> impl Iterator<Item = (&'a ObjectId, Route)> {
        let is_good = !self.partial && self.combed == document.cabling().combed;
        let links = document.links().iter().filter(move |_| is_good);
        links.filter_map(|link| {
            let past = self.routes.get(&link.id)?;
            let is_here = |end: usize, id: &ObjectId| {
                let place = document.device(id).map(|device| device.position);
                past.ends[end] == *id
                    && place.is_some_and(|place| is_same(Point::new(place.x, place.y), past.at[end]))
            };
            let shape = link.shape.unwrap_or(document.cabling().shape);
            let chooses = shape == CableShape::Angled && link.waypoints.is_empty() && link.landing.is_none();
            let is_kept = chooses && is_here(0, &link.a.device) && is_here(1, &link.b.device);
            is_kept.then_some((&link.id, past.route))
        })
    }

    /// Retient qu'un câble a cette route, vue à l'écran avec ses équipements à ces places.
    pub(crate) fn hold(&mut self, link: &Link, route: Route, at: [Point; 2], (spread, lane): (f64, f64)) {
        let past = Past {
            route,
            ends: [link.a.device.clone(), link.b.device.clone()],
            at,
            spread,
            lane,
            held: true,
        };
        self.routes.insert(link.id.clone(), past);
    }

    /// Ce qu'il faut garder pour revenir de `next` à cette mémoire : voir [`Hints::with`]. Un pas d'historique n'a que cela à garder.
    #[must_use]
    pub fn lost_in(&self, next: &Self) -> Lost {
        let kind = (self.combed, self.partial);
        Lost {
            kind: (kind != (next.combed, next.partial)).then_some(kind),
            devices: differing(&self.devices, &next.devices),
            routes: differing(&self.routes, &next.routes),
        }
    }

    /// Combien de routes sont retenues.
    pub fn len(&self) -> usize {
        self.routes.len()
    }

    /// Vrai si aucune ne l'est.
    pub fn is_empty(&self) -> bool {
        self.routes.is_empty()
    }

    /// La mémoire d'avant, exactement, à partir de celle-ci et de ce que [`Hints::lost_in`] en a gardé. Elle redonne le dessin
    /// qu'elle donnait, et sait toujours où étaient les équipements quand il a été fait.
    #[must_use]
    pub fn with(mut self, lost: &Lost) -> Self {
        if let Some((combed, partial)) = lost.kind {
            (self.combed, self.partial) = (combed, partial);
        }
        put_back(&mut self.devices, &lost.devices);
        put_back(&mut self.routes, &lost.routes);
        self
    }

    /// La même, quand le document change encore avant d'avoir été dessiné : la dernière image d'un geste ne vaut plus sans
    /// vérifier, un équipement vient peut-être de s'y poser. `None` si elle n'a rien de tel.
    pub fn unseen(&self) -> Option<Self> {
        self.routes.values().any(|past| past.held).then(|| {
            let mut memory = self.clone();
            memory.routes.values_mut().for_each(|past| past.held = false);
            memory
        })
    }

    /// Ce que la mémoire dit de ce document ; `None` si elle ne lui sert à rien.
    pub(crate) fn recall<'a>(
        &'a self,
        document: &Document,
        bodies: &'a [Body],
        kept: &[usize],
    ) -> Option<Recall<'a>> {
        if self.combed != document.cabling().combed {
            return None;
        }
        let past = |rank: &usize| {
            let link = &document.links()[*rank];
            let past = self.routes.get(&link.id)?;
            ([&link.a.device, &link.b.device] == [&past.ends[0], &past.ends[1]]).then_some(past)
        };
        let past: Vec<_> = kept.iter().map(past).collect();
        if past.iter().all(Option::is_none) {
            return None;
        }
        let moves = |(device, body): (&kyf_model::Device, &Body)| {
            let (before, now) = (self.devices.get(&device.id)?, Place::new(body));
            is_same(before.size, now.size).then(|| between(before.center, now.center))
        };
        Some(Recall {
            past,
            moves: document.devices().iter().zip(bodies).map(moves).collect(),
            bodies,
            complete: !self.partial,
        })
    }
}

/// Ce que devient la route d'une paire.
pub enum Fate {
    /// Elle est gardée, décalée de `by`. `held` : sans rien vérifier.
    Kept { route: Route, by: Point, held: bool },
    /// La paire en choisit une ; voici celle qu'elle avait.
    Free(Option<Route>),
}

/// La mémoire d'un document précis : les rangs sont les siens.
pub struct Recall<'a> {
    past: Vec<Option<&'a Past>>,
    /// De combien chaque équipement a bougé ; `None` s'il est nouveau ou n'a plus la même taille.
    moves: Vec<Option<Point>>,
    bodies: &'a [Body],
    /// Vrai si toutes les routes retenues ont été choisies en regardant tout.
    pub complete: bool,
}

impl Recall<'_> {
    /// Vrai si cet équipement a bougé de `by`, et rien d'autre.
    pub fn moved_by(&self, device: usize, by: Point) -> bool {
        self.moves[device].is_some_and(|own| is_same(own, by))
    }

    /// Ce que devient la route de ces câbles, une paire. Elle est vue du premier équipement de la paire.
    pub fn fate(&self, group: &[usize], wires: &Wires) -> Fate {
        let first = group[0];
        let Some(past) = self.past[first] else {
            // Un câble de plus dans une paire : les autres ont peut-être une route.
            let route = group.iter().find_map(|rank| Some((*rank, self.past[*rank]?)));
            return Fate::Free(route.and_then(|(rank, past)| self.carried(rank, past, wires)));
        };
        let carried = self.carried(first, past, wires);
        let pair = wires.pairs[first];
        let lane = wires.lane(group);
        let is_as_before = |rank: &usize| {
            self.past[*rank].is_some_and(|own| {
                own.spread == wires.spreads[*rank]
                    && own.lane == lane
                    && wires.turned(*rank, own.route) == wires.turned(first, past.route)
            })
        };
        let [from, to] = self.shifts(first, past, wires);
        let held = past.held && [from, to] == [Point::default(); 2];
        let sizes = self.moves[pair.0].is_some() && self.moves[pair.1].is_some();
        match carried {
            Some(route) if (held || sizes && is_same(from, to)) && group.iter().all(is_as_before) => {
                Fate::Kept {
                    route,
                    by: from,
                    held,
                }
            }
            route => Fate::Free(route),
        }
    }

    /// De combien ont bougé les deux équipements d'une paire depuis que ce câble a sa route.
    fn shifts(&self, rank: usize, past: &Past, wires: &Wires) -> [Point; 2] {
        let (p, q) = wires.pairs[rank];
        let [a, b] = if wires.forward[rank] {
            past.at
        } else {
            [past.at[1], past.at[0]]
        };
        [
            between(a, self.bodies[p].center),
            between(b, self.bodies[q].center),
        ]
    }

    fn carried(&self, rank: usize, past: &Past, wires: &Wires) -> Option<Route> {
        let (p, q) = wires.pairs[rank];
        carried(
            wires.turned(rank, past.route),
            [self.bodies[p].center, self.bodies[q].center],
            self.shifts(rank, past, wires),
        )
    }
}

/// Une route après un déplacement de ses deux bouts, qui sont maintenant à ces places. Un palier de peigne suit
/// l'équipement du haut ; si ce n'est plus le même, la route n'a plus de sens.
pub fn carried(route: Route, [p, q]: [Point; 2], [from, to]: [Point; 2]) -> Option<Route> {
    let Some(landing) = route.landing else {
        return Some(route);
    };
    let top_first = p.y < q.y;
    let was_top_first = p.y - from.y < q.y - to.y;
    let by = if top_first { from } else { to };
    (top_first == was_top_first).then_some(Route {
        landing: Some(landing + by.y),
        ..route
    })
}
