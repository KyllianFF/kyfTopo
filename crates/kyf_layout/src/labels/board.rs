//! Ce qu'une étiquette ne doit pas toucher : les équipements, les câbles et les étiquettes déjà posées.

use crate::body::Body;
use crate::cables::Cable;
use crate::grid::Grid;
use kyf_model::Document;
use kyf_scene::label::Label;
use kyf_scene::path::Leg;
use kyf_scene::{MIN_STROKE, Point, Rect};

/// Étiquettes d'un plan, au plus.
const MAX_LABELS: usize = 60_000;
/// Objets et cases lus pour tout placer, au plus. Un réseau de 2 000 équipements en demande vingt fois moins.
pub const MAX_WORK: usize = 50_000_000;
/// Cases par côté, au plus.
const CELLS: f64 = 64.0;
/// Vide gardé entre une étiquette et ce qui l'entoure, en pixels d'écran : chacun se cale sur un pixel entier.
const MARGIN: f64 = 1.0;
/// Vide gardé entre une étiquette et un autre équipement, en pixels d'écran : presque autant qu'avec le sien. Au-delà de
/// 5, deux fois plus de noms finissent sur un câble.
const DEVICE_MARGIN: f64 = 5.0;
/// De quoi couvrir la demi-épaisseur d'un câble au plus petit zoom, dans l'unité du plan.
const CABLE_MARGIN: f64 = 6.0;

/// Un morceau droit de câble.
struct Piece {
    cable: u32,
    a: Point,
    b: Point,
    /// Demi-épaisseur du trait, dans l'unité du plan.
    half: f64,
}

impl Piece {
    /// Vrai si ce morceau passe dans cette zone à ce zoom.
    fn crosses(&self, zone: &Rect, zoom: f64) -> bool {
        let half = self.half.max(MIN_STROKE / 2.0 / zoom) + MARGIN / 2.0 / zoom;
        crosses(self.a, self.b, &zone.expand(half))
    }
}

/// Ce qu'une étiquette trouve autour de son équipement, à un zoom donné.
pub struct Around<'a> {
    /// Ce qu'occupe son équipement.
    own: Rect,
    /// Ce qu'occupent les autres.
    bodies: Vec<Rect>,
    pieces: Vec<&'a Piece>,
    zoom: f64,
}

impl Around<'_> {
    /// Combien de câbles passent dans cette zone ; `None` si elle touche un autre équipement.
    pub fn cables(&self, zone: &Rect) -> Option<usize> {
        let close = |body: &Rect| too_close(zone, self.zoom, &self.own, body);
        if self.bodies.iter().any(close) {
            return None;
        }
        let mut crossed: Vec<u32> = Vec::new();
        for piece in &self.pieces {
            if !crossed.contains(&piece.cable) && piece.crosses(zone, self.zoom) {
                crossed.push(piece.cable);
            }
        }
        Some(crossed.len())
    }
}

/// Le plan, vu par une étiquette qui cherche sa place.
pub struct Board {
    /// Ce qu'occupe chaque équipement, dans l'ordre du document.
    bodies: Vec<Rect>,
    body_grid: Grid,
    pieces: Vec<Piece>,
    piece_grid: Grid,
    /// Les étiquettes posées, et le rang de ce qu'elles nomment.
    labels: Vec<(usize, Label)>,
    label_grid: Grid,
    left: usize,
    skipped: bool,
}

impl Board {
    /// `work` : objets et cases à lire, au plus.
    pub fn new(document: &Document, cables: &[Cable], work: usize) -> Self {
        let bodies: Vec<Rect> = document
            .devices()
            .iter()
            .map(|device| Body::new(device).extent)
            .collect();
        let area = bodies
            .iter()
            .copied()
            .reduce(|all, one| all.union(&one))
            .unwrap_or(Rect::square(Point::default(), 0.0));
        let mut body_grid = Grid::new(&area, CELLS);
        for body in &bodies {
            body_grid.add(body);
        }
        let mut piece_grid = Grid::new(&area, CELLS);
        let mut pieces = Vec::new();
        for (rank, cable) in cables.iter().enumerate() {
            let mut add = |a: Point, b: Point, half: f64| {
                piece_grid.add_line(a, b, CABLE_MARGIN);
                pieces.push(Piece {
                    cable: rank as u32,
                    a,
                    b,
                    half,
                });
            };
            let half = cable.stroke.width / 2.0;
            for path in &cable.paths {
                let mut from = path.start();
                for leg in path.legs() {
                    match *leg {
                        Leg::Line(end) | Leg::Curve { end, .. } => {
                            add(from, end, half);
                            from = end;
                        }
                        // L'arrondi reste dans l'angle.
                        Leg::Corner { corner, .. } => {
                            add(from, corner, half);
                            from = corner;
                        }
                        // Le demi-cercle, pris comme un trait debout de sa largeur.
                        Leg::Bridge { center, radius } => {
                            add(center, Point::new(center.x, center.y - radius), radius + half);
                        }
                    }
                }
            }
            if let Some(ring) = &cable.ring {
                let points: Vec<Point> = ring.outline().collect();
                for (a, b) in points.iter().zip(points.iter().cycle().skip(1)) {
                    add(*a, *b, crate::RING_WIDTH / 2.0);
                }
            }
        }
        Self {
            bodies,
            body_grid,
            pieces,
            piece_grid,
            labels: Vec::new(),
            label_grid: Grid::new(&area, CELLS),
            left: work,
            skipped: false,
        }
    }

    /// Ce qu'occupe un équipement.
    pub fn body(&self, device: usize) -> Rect {
        self.bodies[device]
    }

    /// Vrai si des essais ont été abandonnés, faute de temps ou de place.
    pub fn skipped(&self) -> bool {
        self.skipped
    }

    /// Vrai s'il reste du temps pour un essai.
    pub fn has_time(&mut self) -> bool {
        let time = self.left > 0 && self.labels.len() < MAX_LABELS;
        self.skipped |= !time;
        time
    }

    /// Vrai si cette zone touche un autre équipement que `own` à ce zoom.
    pub fn on_device(&mut self, zone: &Rect, zoom: f64, own: usize) -> bool {
        let mut hit = false;
        let work = self.body_grid.visit(&zone.expand(DEVICE_MARGIN / zoom), |rank| {
            hit = rank != own && too_close(zone, zoom, &self.bodies[own], &self.bodies[rank]);
            !hit
        });
        self.left = self.left.saturating_sub(work);
        hit
    }

    /// Vrai si un câble passe dans cette zone à ce zoom.
    pub fn on_cable(&mut self, zone: &Rect, zoom: f64) -> bool {
        let mut hit = false;
        let work = self.piece_grid.visit(zone, |rank| {
            hit = self.pieces[rank].crosses(zone, zoom);
            !hit
        });
        self.left = self.left.saturating_sub(work);
        hit
    }

    /// Ce qui est dans cette zone, autour de l'équipement `own` : de quoi comparer plusieurs places sans tout relire.
    pub fn around(&mut self, zone: &Rect, zoom: f64, own: usize) -> Around<'_> {
        let zone = zone.expand(DEVICE_MARGIN / zoom);
        let mut bodies = Vec::new();
        let mut work = self.body_grid.visit(&zone, |rank| {
            if rank != own && self.bodies[rank].intersects(&zone) {
                bodies.push(self.bodies[rank]);
            }
            true
        });
        let mut pieces = Vec::new();
        work += self.piece_grid.visit(&zone, |rank| {
            let piece = &self.pieces[rank];
            if piece.crosses(&zone, zoom) {
                pieces.push(piece);
            }
            true
        });
        self.left = self.left.saturating_sub(work);
        Around {
            own: self.bodies[own],
            bodies,
            pieces,
            zoom,
        }
    }

    /// Vrai si cette étiquette de `own` en toucherait une autre, à l'un des zooms où les deux s'écrivent.
    pub fn on_label(&mut self, label: &Label, own: usize) -> bool {
        let widest = label.zone(label.from);
        let mut hit = false;
        let work = self
            .label_grid
            .visit(&widest.expand(MARGIN / label.from), |rank| {
                let (owner, other) = &self.labels[rank];
                // De plus près, elles ne feront que s'écarter : le premier zoom qu'elles partagent suffit.
                let zoom = label.from.max(other.from);
                hit = (*owner != own || other.owner != label.owner)
                    && zoom < label.until.min(other.until)
                    && label
                        .zone(zoom)
                        .expand(MARGIN / zoom)
                        .intersects(&other.zone(zoom));
                !hit
            });
        self.left = self.left.saturating_sub(work);
        hit
    }

    /// Pose une étiquette et rend son numéro.
    pub fn put(&mut self, label: Label, own: usize) -> usize {
        self.label_grid.add(&label.zone(label.from));
        self.labels.push((own, label));
        self.labels.len() - 1
    }

    /// Une étiquette posée s'arrête là où la suivante du même objet commence.
    pub fn end(&mut self, number: usize, zoom: f64) {
        self.labels[number].1.until = zoom;
    }

    /// Une étiquette posée.
    pub fn label(&self, number: usize) -> &Label {
        &self.labels[number].1
    }

    /// Ôte toutes les étiquettes : elles n'étaient là que pour choisir les côtés.
    pub fn clear(&mut self) {
        self.labels.clear();
        self.label_grid.clear();
    }
}

/// Vrai si une étiquette de l'équipement `own`, qui prend `zone`, est trop près de l'équipement `other`.
///
/// Deux équipements superposés n'ont pas de vide entre eux : leurs noms partent du même bord, sans mordre dessus.
fn too_close(zone: &Rect, zoom: f64, own: &Rect, other: &Rect) -> bool {
    let bites =
        |a: &Rect, b: &Rect| a.min.x < b.max.x && b.min.x < a.max.x && a.min.y < b.max.y && b.min.y < a.max.y;
    if bites(own, other) {
        bites(zone, other)
    } else {
        zone.expand(DEVICE_MARGIN / zoom).intersects(other)
    }
}

/// Vrai si le segment touche le rectangle.
fn crosses(a: Point, b: Point, area: &Rect) -> bool {
    let (mut enter, mut leave) = (0.0_f64, 1.0_f64);
    for (start, step, low, high) in [
        (a.x, b.x - a.x, area.min.x, area.max.x),
        (a.y, b.y - a.y, area.min.y, area.max.y),
    ] {
        if step == 0.0 {
            if start < low || start > high {
                return false;
            }
        } else {
            let (first, second) = ((low - start) / step, (high - start) / step);
            enter = enter.max(first.min(second));
            leave = leave.min(first.max(second));
        }
    }
    enter <= leave
}
