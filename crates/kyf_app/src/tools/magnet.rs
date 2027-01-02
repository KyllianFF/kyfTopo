//! Où tombe un équipement déplacé : aligné sur un autre, sinon sur la grille.

use crate::session::Session;
use kyf_model::ObjectId;
use kyf_scene::Point;
use std::collections::HashSet;

/// Pas de la grille, dans l'unité du plan.
pub const GRID: f64 = 20.0;
/// Un équipement s'aligne sur un centre à moins de cette distance, en pixels d'écran.
pub const MAGNET: f64 = 8.0;

/// Les centres de ce qui ne bouge pas, triés sur chaque axe : la recherche reste courte même parmi des milliers.
pub struct Magnets {
    by_x: Vec<Point>,
    by_y: Vec<Point>,
}

/// Une place trouvée, et les voisins qui l'ont attirée : à la verticale, puis à l'horizontale.
pub struct Landing {
    pub at: Point,
    pub guides: [Option<Point>; 2],
}

impl Magnets {
    /// Tous les équipements que l'on voit de la page, sauf ceux qui bougent : rien ne s'aligne sur ce que cache un voisinage.
    pub fn new(session: &Session, moving: &HashSet<&ObjectId>) -> Self {
        let others = session.sheet().devices().iter();
        let others = others.filter(|device| !moving.contains(&device.id));
        let others = others.filter(|device| !session.hides(device.id.as_str()));
        let mut by_x: Vec<Point> = others
            .map(|device| Point::new(device.position.x, device.position.y))
            .collect();
        let mut by_y = by_x.clone();
        by_x.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
        by_y.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
        Self { by_x, by_y }
    }

    /// La place à prendre pour aller de `start` vers `wanted`. Chaque axe a la sienne : le centre le plus proche à moins de
    /// `reach`, sinon la grille. Le départ compte comme un point de cette grille : hors d'elle, on y revient.
    pub fn land(&self, start: Point, wanted: Point, reach: f64) -> Landing {
        let x = nearest(
            &self.by_x,
            |place| (place.x, place.y),
            (wanted.x, wanted.y),
            reach,
        );
        let y = nearest(
            &self.by_y,
            |place| (place.y, place.x),
            (wanted.y, wanted.x),
            reach,
        );
        let (x_at, x) = settle(start.x, wanted.x, x.map(|place| (place.x, place)));
        let (y_at, y) = settle(start.y, wanted.y, y.map(|place| (place.y, place)));
        Landing {
            at: Point::new(x_at, y_at),
            guides: [x, y],
        }
    }

    /// La place à prendre près de `wanted` pour un équipement qui arrive : il ne vient de nulle part.
    pub fn fall(&self, wanted: Point, reach: f64) -> Landing {
        self.land(Point::new(f64::INFINITY, f64::INFINITY), wanted, reach)
    }
}

/// Le centre le plus proche de `along` sur l'axe trié ; parmi ceux d'une même ligne, le plus proche de `across`.
fn nearest(
    places: &[Point],
    axes: impl Fn(&Point) -> (f64, f64),
    (along, across): (f64, f64),
    reach: f64,
) -> Option<Point> {
    let after = places.partition_point(|place| axes(place).0 < along);
    let gap = |rank: usize| places.get(rank).map(|place| (axes(place).0 - along).abs());
    let before = after.checked_sub(1);
    let best = [before, Some(after)].into_iter().flatten();
    let best = best.filter_map(|rank| Some((gap(rank)?, rank)));
    let (gap, rank) = best.min_by(|a, b| a.0.total_cmp(&b.0))?;
    if gap >= reach {
        return None;
    }
    let line = axes(&places[rank]).0;
    let start = places.partition_point(|place| axes(place).0 < line);
    let end = places.partition_point(|place| axes(place).0 <= line);
    let row = &places[start..end];
    let split = row.partition_point(|place| axes(place).1 < across);
    let near = [split.checked_sub(1), Some(split)].into_iter().flatten();
    let near = near.filter_map(|rank| row.get(rank).copied());
    near.min_by(|a, b| (axes(a).1 - across).abs().total_cmp(&(axes(b).1 - across).abs()))
}

/// Une place sur un axe, et le voisin qui l'a donnée. Le départ ne vaut que s'il est le point de grille le plus proche, et plus
/// proche que le voisin. À égalité, le voisin l'emporte : il s'aligne avec lui.
fn settle(start: f64, wanted: f64, near: Option<(f64, Point)>) -> (f64, Option<Point>) {
    let gap = |place: f64| (place - wanted).abs();
    let grid = on_grid(wanted);
    let is_back = start == grid || gap(start) < gap(grid);
    match near {
        Some((line, place)) if !is_back || gap(line) <= gap(start) => (line, Some(place)),
        _ if is_back => (start, None),
        _ => (grid, None),
    }
}

/// Comme kyfRev : à mi-chemin, vers la droite ou le bas.
pub fn on_grid(place: f64) -> f64 {
    round(place / GRID) * GRID
}

/// Le nombre entier le plus proche ; à mi-chemin, le plus grand.
pub fn round(value: f64) -> f64 {
    (value + 0.5).floor()
}
