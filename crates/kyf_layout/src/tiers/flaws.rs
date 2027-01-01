//! Ce qui empêche de lire un plan, en chiffres : de quoi comparer deux façons de le ranger.

use crate::Layout;
use crate::body::Body;
use crate::grid::Grid;
use crate::placement::{Labels, Speaker, crosses};
use kyf_model::Document;
use kyf_scene::{Point, Rect};

/// Un câble touche un équipement à partir de là : il en longe le bord sans gêner.
const INSIDE: f64 = 1.0;
/// Deux câbles plus proches que cela se confondent, s'ils se suivent plus longtemps que cela.
const SAME_LINE: f64 = 3.0;
const TOGETHER: f64 = 40.0;
/// Au-delà d'autant de passages, le plan est illisible de toute façon : la suite ne se compte plus, sauf les câbles. Cinq mille équipements
/// empilés en feraient vingt-cinq millions.
const ENOUGH: usize = 100_000;
/// Cases par côté.
const CELLS: f64 = 128.0;

/// Ce qui gêne la lecture d'un plan.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flaws {
    /// Passages d'un câble sur un équipement qui n'est à aucun de ses bouts. Après cent mille, chaque câble ne compte plus que pour un.
    pub covered: usize,
    /// Câbles qui font au moins un de ces passages.
    pub covering: usize,
    /// Noms qui ne s'écrivent pas à ce zoom.
    pub hidden: usize,
    /// Noms écrits, mais coupés.
    pub shortened: usize,
    /// Noms sur lesquels passe un câble.
    pub crossed: usize,
    /// Câbles sans équipement commun qui se suivent au même endroit : on ne sait plus lequel est lequel.
    pub merged: usize,
}

impl Flaws {
    /// Vrai si l'on y perd : un câble de plus sur un équipement, un nom de moins, ou plus de gêne en tout. Un nom traversé de plus se
    /// rachète donc par un câble qui ne passe plus sur un équipement, jamais l'inverse.
    pub fn is_worse_than(&self, other: &Self) -> bool {
        let all = |flaws: &Self| flaws.covered + flaws.hidden + flaws.crossed;
        self.covered > other.covered || self.hidden > other.hidden || all(self) > all(other)
    }
}

/// Compte ce qui gêne la lecture de ce document à ce zoom. `labels` sont les étiquettes de ce tracé.
pub fn flaws(document: &Document, layout: &Layout, labels: &Labels, zoom: f64) -> Flaws {
    examine(document, layout, labels, zoom).0
}

/// Un équipement dont l'icône ou le nom est sous un câble, et ce câble : leurs rangs dans le document.
pub type Fault = (usize, usize);

/// Le même compte, et chaque équipement gêné par un câble.
pub fn examine(document: &Document, layout: &Layout, labels: &Labels, zoom: f64) -> (Flaws, Vec<Fault>) {
    let devices = document.devices();
    let bodies: Vec<Rect> = devices.iter().map(|device| Body::new(device).extent).collect();
    let Some(area) = bodies.iter().copied().reduce(|all, one| all.union(&one)) else {
        return <(Flaws, Vec<Fault>)>::default();
    };
    let (mut flaws, mut faults) = (Flaws::default(), Vec::new());

    let mut icons = Grid::new(&area, CELLS);
    for body in &bodies {
        icons.add(body);
    }
    // Chaque segment, et les deux équipements de son câble.
    let mut lines: Vec<(Point, Point, [usize; 2], usize)> = Vec::new();
    let mut field = Grid::new(&area, CELLS);
    // Le dernier câble qui a couvert chaque équipement : un câble n'y passe qu'une fois.
    let mut covered_by = vec![usize::MAX; devices.len()];
    for (rank, cable) in layout.cables.iter().enumerate() {
        let link = &document.links()[cable.link];
        let ends = [&link.a.device, &link.b.device].map(|id| document.rank(id).unwrap_or(usize::MAX));
        let mut on: Vec<usize> = Vec::new();
        let most = ENOUGH.saturating_sub(flaws.covered).max(1);
        for pair in cable.trace.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            icons.visit(&Rect::from_points(a, b), |device| {
                let is_other = !ends.contains(&device) && covered_by[device] != rank;
                if on.len() < most && is_other && crosses(a, b, &bodies[device].expand(-INSIDE)) {
                    covered_by[device] = rank;
                    on.push(device);
                }
                on.len() < most
            });
            field.add_line(a, b, SAME_LINE);
            lines.push((a, b, ends, rank));
        }
        flaws.covered += on.len();
        faults.extend(on.iter().map(|device| (*device, cable.link)));
        flaws.covering += usize::from(!on.is_empty());
    }

    let mut named = vec![false; devices.len()];
    for (speaker, label) in labels.placed().filter(|(_, label)| label.shows(zoom)) {
        let Speaker::Device(device) = speaker else {
            continue;
        };
        named[device] = true;
        flaws.shortened += usize::from(label.full.is_some());
        let zone = label.area(zoom);
        let mut crossing = None;
        field.visit(&zone, |rank| {
            let (a, b, _, cable) = lines[rank];
            crossing = crosses(a, b, &zone).then_some(layout.cables[cable].link);
            crossing.is_none()
        });
        flaws.crossed += usize::from(crossing.is_some());
        faults.extend(crossing.map(|link| (device, link)));
    }
    let names = devices.iter().zip(named);
    flaws.hidden = names
        .filter(|(device, is_named)| !is_named && !device.name.trim().is_empty())
        .count();

    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (rank, (a, b, ends, cable)) in lines.iter().enumerate() {
        field.visit(&Rect::from_points(*a, *b).expand(SAME_LINE), |other| {
            let (c, d, others, beside) = &lines[other];
            if other > rank
                && cable != beside
                && !others.iter().any(|end| ends.contains(end))
                && along([*a, *b], [*c, *d]) > TOGETHER
            {
                merged.push((*cable.min(beside), *cable.max(beside)));
            }
            true
        });
    }
    merged.sort_unstable();
    merged.dedup();
    flaws.merged = merged.len();
    (flaws, faults)
}

/// Longueur sur laquelle deux segments horizontaux, ou verticaux, se suivent au même endroit.
fn along([a, b]: [Point; 2], [c, d]: [Point; 2]) -> f64 {
    let shared = |a: f64, b: f64, c: f64, d: f64| a.max(b).min(c.max(d)) - a.min(b).max(c.min(d));
    if a.y == b.y && c.y == d.y && (a.y - c.y).abs() < SAME_LINE {
        shared(a.x, b.x, c.x, d.x)
    } else if a.x == b.x && c.x == d.x && (a.x - c.x).abs() < SAME_LINE {
        shared(a.y, b.y, c.y, d.y)
    } else {
        0.0
    }
}
