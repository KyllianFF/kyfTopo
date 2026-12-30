//! Les câbles d'un document : leur place, leurs traits et l'ellipse de leur agrégat.

use crate::Layout;
use crate::body::Body;
use crate::budget::{self, MAX_POINTS, Shortcuts};
use crate::bundles::{self, Bundle, STRAND_STEP};
use crate::corners;
use crate::fan::Fan;
use crate::groups::Groups;
use crate::hints::Hints;
use crate::routes::{self, Combed, Wires};
use crate::strokes;
use crate::trace::{Course, Route, RouteShape};
use kyf_model::{CableShape, Document, Landing, Link};
use kyf_scene::path::{Ellipse, Path};
use kyf_scene::{Point, Stroke};
use std::collections::HashMap;

/// Épaisseur des traits réunis sous une ellipse, au plus : serrés, ils restent distincts.
const MAX_STRAND_WIDTH: f64 = 2.4;

/// Un câble tracé.
#[derive(Clone, Debug)]
pub struct Cable {
    /// Son rang dans [`Document::links`].
    pub link: usize,
    /// Le rang, dans [`Document::links`], du premier câble de son agrégat : ils se survolent d'un bloc. Le sien sinon.
    pub bundle: usize,
    /// Sa forme : la sienne, sinon celle du schéma.
    pub shape: CableShape,
    /// Sa route, pour un câble à angle sans point de passage.
    pub route: Option<Route>,
    /// Sa place parmi les câbles parallèles.
    pub spread: f64,
    /// Son trait.
    pub stroke: Stroke,
    /// Son axe, du bord d'un équipement au bord de l'autre. Au moins deux points.
    pub trace: Vec<Point>,
    /// Un tracé par interface, pour un câble qui représente un agrégat à lui seul ; vide sinon.
    pub strands: Vec<Vec<Point>>,
    /// Ce qui se dessine : un chemin par trait.
    pub paths: Vec<Path>,
    /// L'ellipse de son agrégat, portée par le premier câble de celui-ci.
    pub ring: Option<Ellipse>,
}

/// Pourquoi des câbles vont ensemble.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupKind {
    /// Un agrégat, même quand un seul câble le représente.
    Aggregate,
    /// Au moins deux câbles ordinaires, de même forme.
    Parallel,
}

/// Des câbles dessinés côte à côte entre deux mêmes équipements.
#[derive(Clone, Debug)]
pub struct CableGroup {
    /// Pourquoi ils vont ensemble.
    pub kind: GroupKind,
    /// Leurs rangs dans [`Layout::cables`], dans l'ordre du document.
    pub cables: Vec<usize>,
    /// Le milieu de leurs traits, s'ils sont plusieurs : voir [`Layout::axis`]. Il ne se resserre pas aux bouts.
    axis: Vec<Point>,
    /// De l'axe au trait le plus loin.
    pub half: f64,
}

impl Layout {
    /// Le milieu des traits d'un groupe, dans le sens de son premier câble. Au moins deux points, si le groupe vient de ce
    /// tracé.
    pub fn axis<'a>(&'a self, group: &'a CableGroup) -> &'a [Point] {
        match group.cables[..] {
            [cable] => self.cables.get(cable).map_or(&[], |cable| &cable.trace),
            _ => &group.axis,
        }
    }
}

/// Ce que les câbles d'un document ont de fixe, où que soient les équipements : qui va avec qui, et de combien chacun
/// s'écarte. Tout est rangé dans l'ordre des câbles tracés.
pub struct Wiring {
    /// Le rang de chaque câble dans [`Document::links`].
    pub kept: Vec<usize>,
    /// Ses deux équipements, du départ à l'arrivée.
    pub ends: Vec<(usize, usize)>,
    /// Les mêmes, toujours dans le même ordre pour une paire.
    pub pairs: Vec<(usize, usize)>,
    /// Vrai si le câble va du premier au second.
    pub forward: Vec<bool>,
    shapes: Vec<CableShape>,
    /// Vrai s'il ne suit aucun point de passage.
    pub loose: Vec<bool>,
    bundles: Vec<Option<Bundle>>,
    pub spreads: Vec<f64>,
    /// La demi-largeur de tous les câbles de sa paire.
    halves: Vec<f64>,
    pub shortcuts: Shortcuts,
}

impl Wiring {
    pub fn new(document: &Document, bodies: &[Body]) -> Self {
        let links = document.links();
        let devices = document.devices();
        let shape = |link: &Link| link.shape.unwrap_or(document.cabling().shape);
        let bundles = bundles::bundles(document, shape);

        // L'ordre des équipements d'une paire est celui de leurs identifiants, caractère par caractère.
        let mut ordered: Vec<usize> = (0..devices.len()).collect();
        ordered.sort_by(|a, b| {
            let id = |rank: &usize| devices[*rank].id.as_str().encode_utf16();
            id(a).cmp(id(b))
        });
        let mut order = vec![0; devices.len()];
        for (place, device) in ordered.into_iter().enumerate() {
            order[device] = place;
        }

        let mut courses = Vec::with_capacity(links.len());
        let mut ends = Vec::with_capacity(links.len());
        let mut pairs = Vec::with_capacity(links.len());
        let mut forward = Vec::with_capacity(links.len());
        let mut kept = Vec::with_capacity(links.len());
        for (rank, link) in links.iter().enumerate() {
            // Un document est cohérent : les deux équipements existent.
            let (Some(a), Some(b)) = (document.rank(&link.a.device), document.rank(&link.b.device)) else {
                continue;
            };
            courses.push(Course {
                from: &bodies[a],
                to: &bodies[b],
                shape: shape(link),
                waypoints: &link.waypoints,
                bend: link.bend,
                route: None,
            });
            let direct = order[a] <= order[b];
            ends.push((a, b));
            pairs.push(if direct { (a, b) } else { (b, a) });
            forward.push(direct);
            kept.push(rank);
        }
        let mut bundles: Vec<_> = kept.iter().map(|rank| bundles[*rank]).collect();
        let shortcuts = budget::simplify(&mut courses, &mut bundles, MAX_POINTS);
        let loose: Vec<bool> = courses.iter().map(|course| course.waypoints.is_empty()).collect();
        let shapes = courses.iter().map(|course| course.shape).collect();
        let way = |rank: usize| if forward[rank] { 1.0 } else { -1.0 };
        let spreads = bundles::spreads(&bundles, |rank| loose[rank].then(|| pairs[rank]), way);

        // Un câble qui a ses points de passage ne compte que ses traits.
        let own_half = |rank: usize| bundles[rank].map_or(0.0, |bundle| bundle.half());
        let mut widths: HashMap<(usize, usize), f64> = HashMap::new();
        for rank in (0..kept.len()).filter(|rank| loose[*rank]) {
            let width = widths.entry(pairs[rank]).or_default();
            *width = width.max(spreads[rank].abs() + own_half(rank));
        }
        let halves = (0..kept.len())
            .map(|rank| {
                let width = widths.get(&pairs[rank]).filter(|_| loose[rank]);
                width.copied().unwrap_or_else(|| own_half(rank))
            })
            .collect();
        Self {
            kept,
            ends,
            pairs,
            forward,
            shapes,
            loose,
            bundles,
            spreads,
            halves,
            shortcuts,
        }
    }

    /// Ces câbles seulement, dans cet ordre. Chacun garde sa place parmi ceux de sa paire.
    pub fn only(&self, ranks: &[usize]) -> Self {
        fn pick<T: Copy>(all: &[T], ranks: &[usize]) -> Vec<T> {
            ranks.iter().map(|rank| all[*rank]).collect()
        }
        Self {
            kept: pick(&self.kept, ranks),
            ends: pick(&self.ends, ranks),
            pairs: pick(&self.pairs, ranks),
            forward: pick(&self.forward, ranks),
            shapes: pick(&self.shapes, ranks),
            loose: pick(&self.loose, ranks),
            bundles: pick(&self.bundles, ranks),
            spreads: pick(&self.spreads, ranks),
            halves: pick(&self.halves, ranks),
            shortcuts: self.shortcuts,
        }
    }

    /// Entoure chaque agrégat ; `course` donne le câble de ce rang.
    pub fn ring_all<'a>(&self, cables: &mut [Cable], course: impl Fn(usize) -> Course<'a>) {
        for group in self.aggregates().iter() {
            self.ring(cables, group, &course(group[0]));
        }
    }

    /// Ce qu'il faut pour choisir les routes.
    pub fn wires(&self) -> Wires<'_> {
        Wires {
            pairs: &self.pairs,
            forward: &self.forward,
            spreads: &self.spreads,
            bundles: &self.bundles,
        }
    }

    /// Un câble à tracer, avec la route que l'utilisateur lui a donnée.
    pub fn course<'a>(&self, link: &'a Link, bodies: &'a [Body], rank: usize) -> Course<'a> {
        let (a, b) = self.ends[rank];
        Course {
            from: &bodies[a],
            to: &bodies[b],
            shape: self.shapes[rank],
            waypoints: if self.loose[rank] { &[] } else { &link.waypoints },
            bend: link.bend,
            route: link.landing.filter(|_| link.waypoints.is_empty()).map(|landing| {
                let (shape, place) = match landing {
                    Landing::Horizontal(y) => (RouteShape::VerticalZ, y),
                    Landing::Vertical(x) => (RouteShape::HorizontalZ, x),
                };
                Route {
                    landing: Some(place),
                    ..Route::plain(shape)
                }
            }),
        }
    }

    /// Un câble tracé, sans son dessin : [`draw`] le donne à tous à la fois.
    pub fn cable(&self, link: &Link, course: &Course, rank: usize) -> Cable {
        let spread = self.spreads[rank];
        let fan = Fan::new(course, self.halves[rank]);
        let strands = self.bundles[rank].map_or(1, |bundle| bundle.strands);
        let place = |strand: usize| spread + (strand as f64 - (strands - 1) as f64 / 2.0) * STRAND_STEP;
        let angled = course.shape == CableShape::Angled && course.waypoints.is_empty();
        Cable {
            link: self.kept[rank],
            bundle: self.kept[rank],
            shape: course.shape,
            route: angled.then(|| {
                course
                    .route
                    .unwrap_or_else(|| Route::usual(course.from.center, course.to.center))
            }),
            spread,
            stroke: strokes::of(link),
            trace: fan.trace(spread),
            strands: if strands > 1 {
                (0..strands).map(|strand| fan.trace(place(strand))).collect()
            } else {
                Vec::new()
            },
            paths: Vec::new(),
            ring: None,
        }
    }

    /// Le milieu de ces câbles d'une paire, et de lui au trait le plus loin, vus du premier. L'écart d'un câble posé dans
    /// l'autre sens est de signe opposé.
    fn middle(&self, group: &[usize]) -> (f64, f64) {
        let first = group[0];
        let own_half = |rank: usize| self.bundles[rank].map_or(0.0, |bundle| bundle.half());
        let way = |rank: usize| if self.forward[rank] { 1.0 } else { -1.0 };
        if group.len() == 1 {
            return (self.spreads[first], own_half(first));
        }
        let (low, high) = group
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), rank| {
                let middle = self.spreads[*rank] * way(*rank) * way(first);
                (
                    low.min(middle - own_half(*rank)),
                    high.max(middle + own_half(*rank)),
                )
            });
        ((low + high) / 2.0, (high - low) / 2.0)
    }

    /// Les câbles d'un même agrégat, entre deux mêmes équipements : ils partagent une ellipse.
    pub fn aggregates(&self) -> Groups {
        let bundled =
            (0..self.kept.len()).filter_map(|rank| Some(((self.pairs[rank], self.bundles[rank]?.key), rank)));
        Groups::new(bundled)
    }

    /// Les câbles ordinaires de même forme : ils sont dessinés côte à côte.
    fn parallels(&self, links: &[Link]) -> Groups {
        let parallel = (0..self.kept.len()).filter_map(|rank| {
            let (a, b) = self.pairs[rank];
            let link = &links[self.kept[rank]];
            let is_plain = self.bundles[rank].is_none() && self.loose[rank] && a != b;
            // Ajouter zéro réunit les deux zéros.
            let bits = |value: f64| (value + 0.0).to_bits();
            let landing = link.landing.map(|landing| match landing {
                Landing::Horizontal(place) => (true, bits(place)),
                Landing::Vertical(place) => (false, bits(place)),
            });
            is_plain.then_some(((a, b, self.shapes[rank], landing, link.bend.map(bits)), rank))
        });
        Groups::new(parallel)
    }

    /// Entoure un agrégat et affine ses traits. `course` est celui de son premier câble. Rend l'axe et la demi-largeur du
    /// groupe.
    pub fn ring(&self, cables: &mut [Cable], group: &[usize], course: &Course) -> (Vec<Point>, f64) {
        let (middle, half) = self.middle(group);
        let axis = course.trace(middle);
        let first = &mut cables[group[0]];
        first.ring = Some(bundles::ring(&axis, 2.0 * half));
        let bundle = first.link;
        for rank in group {
            let cable = &mut cables[*rank];
            cable.bundle = bundle;
            if half > 0.0 {
                cable.stroke.width = cable.stroke.width.min(MAX_STRAND_WIDTH);
            }
        }
        (axis, half)
    }
}

/// Donne leur route aux câbles qui la choisissent. Rend `false` si le travail permis n'a pas suffi.
pub fn route(
    document: &Document,
    hints: Option<&Hints>,
    bodies: &[Body],
    wiring: &Wiring,
    courses: &mut [Course],
) -> bool {
    let wires = wiring.wires();
    let id = |device: usize| document.devices()[device].id.to_string();
    let combed: Combed = if document.cabling().combed {
        Some(&id)
    } else {
        None
    };
    match hints.and_then(|hints| hints.recall(document, bodies, &wiring.kept)) {
        Some(recall) => routes::choose_again(courses, &wires, bodies, &recall, combed),
        None => routes::choose(courses, &wires, bodies, combed),
    }
}

/// Trace tous les câbles d'un document. `hints` : le dessin d'avant, à changer le moins possible.
pub fn trace(document: &Document, hints: Option<&Hints>) -> Layout {
    let links = document.links();
    let bodies: Vec<Body> = document.devices().iter().map(Body::new).collect();
    let wiring = Wiring::new(document, &bodies);
    let mut shortcuts = wiring.shortcuts;
    let count = wiring.kept.len();
    let mut courses: Vec<Course> = (0..count)
        .map(|rank| wiring.course(&links[wiring.kept[rank]], &bodies, rank))
        .collect();
    shortcuts.routes = !route(document, hints, &bodies, &wiring, &mut courses);

    let mut cables: Vec<Cable> = courses
        .iter()
        .enumerate()
        .map(|(rank, course)| wiring.cable(&links[wiring.kept[rank]], course, rank))
        .collect();
    let mut groups = Vec::new();
    for group in wiring.aggregates().iter() {
        let (axis, half) = wiring.ring(&mut cables, group, &courses[group[0]]);
        groups.push(CableGroup {
            kind: GroupKind::Aggregate,
            cables: group.to_vec(),
            // Un câble seul a déjà cet axe. Les autres ajoutent un tracé pour deux câbles, au plus.
            axis: if group.len() > 1 { axis } else { Vec::new() },
            half,
        });
    }
    for group in wiring.parallels(links).iter().filter(|group| group.len() > 1) {
        let (middle, half) = wiring.middle(group);
        groups.push(CableGroup {
            kind: GroupKind::Parallel,
            cables: group.to_vec(),
            axis: courses[group[0]].trace(middle),
            half,
        });
    }
    shortcuts.bridges = !draw(&mut cables);
    Layout {
        cables,
        groups,
        shortcuts,
    }
}

impl Cable {
    /// Le tracé de chaque trait.
    pub fn lines(&self) -> &[Vec<Point>] {
        if self.strands.is_empty() {
            std::slice::from_ref(&self.trace)
        } else {
            &self.strands
        }
    }
}

/// Donne à chaque trait son chemin. Rend `false` s'il y avait trop de croisements : aucun n'a alors de pont.
fn draw(cables: &mut [Cable]) -> bool {
    draw_with(cables, corners::paths)
}

/// Donne à chaque trait son chemin. `angled` dessine les tracés à angle, chacun donné avec le rang de son lien.
pub fn draw_with<T>(
    cables: &mut [Cable],
    angled: impl FnOnce(&[(usize, &[Point])]) -> (Vec<Option<Path>>, T),
) -> T {
    let traces: Vec<(usize, &[Point])> = cables
        .iter()
        .filter(|cable| cable.shape == CableShape::Angled)
        .flat_map(|cable| cable.lines().iter().map(|line| (cable.link, line.as_slice())))
        .collect();
    let (paths, rest) = angled(&traces);
    let mut angled = paths.into_iter();
    for cable in cables {
        let lines = cable.lines();
        cable.paths = match cable.shape {
            CableShape::Straight => lines.iter().filter_map(|line| Path::line(line)).collect(),
            CableShape::Angled => angled.by_ref().take(lines.len()).flatten().collect(),
            CableShape::Curved => lines.iter().filter_map(|line| Path::smooth(line)).collect(),
        };
    }
    rest
}
