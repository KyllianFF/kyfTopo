//! Les câbles d'un document : leur place, leurs traits et l'ellipse de leur agrégat.

use crate::Layout;
use crate::body::Body;
use crate::budget::{self, MAX_POINTS};
use crate::bundles::{self, STRAND_STEP};
use crate::corners;
use crate::fan::Fan;
use crate::groups::Groups;
use crate::routes::{self, Wires};
use crate::strokes;
use crate::trace::{Course, Route, RouteShape};
use kyf_model::{CableShape, Document, Landing};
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

/// Trace tous les câbles d'un document.
pub fn trace(document: &Document) -> Layout {
    let links = document.links();
    let devices = document.devices();
    let cabling = document.cabling();
    let bodies: Vec<Body> = devices.iter().map(Body::new).collect();
    let shape = |link: &kyf_model::Link| link.shape.unwrap_or(cabling.shape);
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
        });
        let direct = order[a] <= order[b];
        pairs.push(if direct { (a, b) } else { (b, a) });
        forward.push(direct);
        kept.push(rank);
    }
    let mut bundles: Vec<_> = kept.iter().map(|rank| bundles[*rank]).collect();
    let mut shortcuts = budget::simplify(&mut courses, &mut bundles, MAX_POINTS);
    let way = |rank: usize| if forward[rank] { 1.0 } else { -1.0 };
    let is_loose = |rank: usize| courses[rank].waypoints.is_empty();
    let spreads = bundles::spreads(&bundles, |rank| is_loose(rank).then(|| pairs[rank]), way);

    // La demi-largeur de tous les câbles d'une paire. Un câble qui a ses points de passage ne compte que ses traits.
    let own_half = |rank: usize| bundles[rank].map_or(0.0, |bundle| bundle.half());
    let mut widths: HashMap<(usize, usize), f64> = HashMap::new();
    for rank in (0..courses.len()).filter(|rank| is_loose(*rank)) {
        let width = widths.entry(pairs[rank]).or_default();
        *width = width.max(spreads[rank].abs() + own_half(rank));
    }
    let halves: Vec<f64> = (0..courses.len())
        .map(|rank| {
            let width = widths.get(&pairs[rank]).filter(|_| is_loose(rank));
            width.copied().unwrap_or_else(|| own_half(rank))
        })
        .collect();

    let wires = Wires {
        pairs: &pairs,
        forward: &forward,
        spreads: &spreads,
        bundles: &bundles,
    };
    let id = |device: usize| devices[device].id.to_string();
    shortcuts.routes = !routes::choose(&mut courses, &wires, &bodies, cabling.combed.then_some(&id));

    let mut cables: Vec<Cable> = Vec::with_capacity(courses.len());
    for (rank, course) in courses.iter().enumerate() {
        let fan = Fan::new(course, halves[rank]);
        let strands = bundles[rank].map_or(1, |bundle| bundle.strands);
        let place =
            |strand: usize| spreads[rank] + (strand as f64 - (strands - 1) as f64 / 2.0) * STRAND_STEP;
        let angled = course.shape == CableShape::Angled && course.waypoints.is_empty();
        cables.push(Cable {
            link: kept[rank],
            bundle: kept[rank],
            shape: course.shape,
            route: angled.then(|| {
                course
                    .route
                    .unwrap_or_else(|| Route::usual(course.from.center, course.to.center))
            }),
            spread: spreads[rank],
            stroke: strokes::of(&links[kept[rank]]),
            trace: fan.trace(spreads[rank]),
            strands: if strands > 1 {
                (0..strands).map(|strand| fan.trace(place(strand))).collect()
            } else {
                Vec::new()
            },
            paths: Vec::new(),
            ring: None,
        });
    }

    // Vus de `first` : leur milieu, et de lui au trait le plus loin. L'écart d'un câble posé dans l'autre sens est de
    // signe opposé.
    let middle_of = |first: usize, group: &[usize]| {
        if group.len() == 1 {
            return (spreads[first], own_half(first));
        }
        let (low, high) = group
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), rank| {
                let middle = spreads[*rank] * way(*rank) * way(first);
                (
                    low.min(middle - own_half(*rank)),
                    high.max(middle + own_half(*rank)),
                )
            });
        ((low + high) / 2.0, (high - low) / 2.0)
    };
    let mut groups = Vec::new();

    // Les câbles d'un même agrégat, entre deux mêmes équipements, partagent une ellipse.
    let bundled = (0..courses.len()).filter_map(|rank| Some(((pairs[rank], bundles[rank]?.key), rank)));
    for group in Groups::new(bundled).iter() {
        let first = group[0];
        let (middle, half) = middle_of(first, group);
        let axis = courses[first].trace(middle);
        cables[first].ring = Some(bundles::ring(&axis, 2.0 * half));
        for rank in group {
            cables[*rank].bundle = cables[first].link;
            if half > 0.0 {
                let width = &mut cables[*rank].stroke.width;
                *width = width.min(MAX_STRAND_WIDTH);
            }
        }
        groups.push(CableGroup {
            kind: GroupKind::Aggregate,
            cables: group.to_vec(),
            // Un câble seul a déjà cet axe. Les autres ajoutent un tracé pour deux câbles, au plus.
            axis: if group.len() > 1 { axis } else { Vec::new() },
            half,
        });
    }

    // Des câbles ordinaires de même forme : ils sont dessinés côte à côte.
    let parallel = (0..courses.len()).filter_map(|rank| {
        let course = &courses[rank];
        let (a, b) = pairs[rank];
        let link = &links[kept[rank]];
        let is_plain = bundles[rank].is_none() && course.waypoints.is_empty() && a != b;
        // Ajouter zéro réunit les deux zéros.
        let bits = |value: f64| (value + 0.0).to_bits();
        let landing = link.landing.map(|landing| match landing {
            Landing::Horizontal(place) => (true, bits(place)),
            Landing::Vertical(place) => (false, bits(place)),
        });
        is_plain.then_some(((a, b, course.shape, landing, link.bend.map(bits)), rank))
    });
    for group in Groups::new(parallel).iter().filter(|group| group.len() > 1) {
        let first = group[0];
        let (middle, half) = middle_of(first, group);
        groups.push(CableGroup {
            kind: GroupKind::Parallel,
            cables: group.to_vec(),
            axis: courses[first].trace(middle),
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
    let traces: Vec<(usize, &[Point])> = cables
        .iter()
        .enumerate()
        .filter(|(_, cable)| cable.shape == CableShape::Angled)
        .flat_map(|(rank, cable)| cable.lines().iter().map(move |line| (rank, line.as_slice())))
        .collect();
    let (paths, complete) = corners::paths(&traces);
    let mut angled = paths.into_iter();
    for cable in cables {
        let lines = cable.lines();
        cable.paths = match cable.shape {
            CableShape::Straight => lines.iter().filter_map(|line| Path::line(line)).collect(),
            CableShape::Angled => angled.by_ref().take(lines.len()).flatten().collect(),
            CableShape::Curved => lines.iter().filter_map(|line| Path::smooth(line)).collect(),
        };
    }
    complete
}
