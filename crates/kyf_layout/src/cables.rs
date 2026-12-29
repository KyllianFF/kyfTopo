//! Les câbles d'un document : leur place, leurs traits et l'ellipse de leur agrégat.

use crate::body::Body;
use crate::budget::{self, MAX_POINTS, Shortcuts};
use crate::bundles::{self, STRAND_STEP};
use crate::corners::{self, Uprights};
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

/// Trace tous les câbles, dans l'ordre du document. Le second résultat dit ce qui a dû être simplifié.
pub fn trace(document: &Document) -> (Vec<Cable>, Shortcuts) {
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

    // Les câbles d'un même agrégat, entre deux mêmes équipements, partagent une ellipse.
    let bundled = (0..courses.len()).filter_map(|rank| Some(((pairs[rank], bundles[rank]?.key), rank)));
    for group in Groups::new(bundled).iter() {
        let first = group[0];
        let (low, high) = group
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), rank| {
                // Vu du premier câble : l'écart d'un câble posé dans l'autre sens est de signe opposé.
                let middle = spreads[*rank] * way(*rank) * way(first);
                (
                    low.min(middle - own_half(*rank)),
                    high.max(middle + own_half(*rank)),
                )
            });
        let middle = if group.len() == 1 {
            spreads[first]
        } else {
            (low + high) / 2.0
        };
        cables[first].ring = Some(bundles::ring(&courses[first].trace(middle), high - low));
        if high > low {
            for rank in group {
                let width = &mut cables[*rank].stroke.width;
                *width = width.min(MAX_STRAND_WIDTH);
            }
        }
    }
    shortcuts.bridges = !draw(&mut cables);
    (cables, shortcuts)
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
    let angled = |cable: &Cable| cable.shape == CableShape::Angled;
    let traces = cables.iter().enumerate().filter(|(_, cable)| angled(cable));
    let mut uprights = Uprights::new(
        traces.flat_map(|(rank, cable)| cable.lines().iter().map(move |line| (rank, line.as_slice()))),
    );
    for (rank, cable) in cables.iter_mut().enumerate() {
        let draw = |line: &Vec<Point>| match cable.shape {
            CableShape::Straight => Path::line(line),
            CableShape::Angled => corners::rounded(line, rank, &mut uprights),
            CableShape::Curved => Path::smooth(line),
        };
        let paths = cable.lines().iter().filter_map(draw).collect();
        cable.paths = paths;
    }
    if !uprights.is_spent() {
        return true;
    }
    for cable in cables.iter_mut().filter(|cable| angled(cable)) {
        let mut none = Uprights::default();
        let paths = cable
            .lines()
            .iter()
            .filter_map(|line| corners::rounded(line, 0, &mut none));
        cable.paths = paths.collect();
    }
    false
}
