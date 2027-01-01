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
/// Cases par côté.
const CELLS: f64 = 128.0;

/// Ce qui gêne la lecture d'un plan.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flaws {
    /// Passages d'un câble sur un équipement qui n'est à aucun de ses bouts.
    pub covered: usize,
    /// Noms qui ne s'écrivent pas à ce zoom.
    pub hidden: usize,
    /// Noms écrits, mais coupés.
    pub shortened: usize,
    /// Noms sur lesquels passe un câble.
    pub crossed: usize,
    /// Câbles sans équipement commun qui se suivent au même endroit : on ne sait plus lequel est lequel.
    pub merged: usize,
}

/// Compte ce qui gêne la lecture de ce document à ce zoom. `labels` sont les étiquettes de ce tracé.
pub fn flaws(document: &Document, layout: &Layout, labels: &Labels, zoom: f64) -> Flaws {
    let devices = document.devices();
    let bodies: Vec<Rect> = devices.iter().map(|device| Body::new(device).extent).collect();
    let Some(area) = bodies.iter().copied().reduce(|all, one| all.union(&one)) else {
        return Flaws::default();
    };
    let mut flaws = Flaws::default();

    let mut icons = Grid::new(&area, CELLS);
    for body in &bodies {
        icons.add(body);
    }
    // Chaque segment, et les deux équipements de son câble.
    let mut lines: Vec<(Point, Point, [usize; 2], usize)> = Vec::new();
    let mut field = Grid::new(&area, CELLS);
    for (rank, cable) in layout.cables.iter().enumerate() {
        let link = &document.links()[cable.link];
        let ends = [&link.a.device, &link.b.device].map(|id| document.rank(id).unwrap_or(usize::MAX));
        let mut on: Vec<usize> = Vec::new();
        for pair in cable.trace.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            icons.visit(&Rect::from_points(a, b), |device| {
                let is_other = !ends.contains(&device) && !on.contains(&device);
                if is_other && crosses(a, b, &bodies[device].expand(-INSIDE)) {
                    on.push(device);
                }
                true
            });
            field.add_line(a, b, SAME_LINE);
            lines.push((a, b, ends, rank));
        }
        flaws.covered += on.len();
    }

    let mut named = vec![false; devices.len()];
    for (speaker, label) in labels.placed().filter(|(_, label)| label.shows(zoom)) {
        let Speaker::Device(device) = speaker else {
            continue;
        };
        named[device] = true;
        flaws.shortened += usize::from(label.full.is_some());
        let zone = label.area(zoom);
        let mut is_crossed = false;
        field.visit(&zone, |rank| {
            let (a, b, ..) = lines[rank];
            is_crossed |= crosses(a, b, &zone);
            !is_crossed
        });
        flaws.crossed += usize::from(is_crossed);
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
    flaws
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
