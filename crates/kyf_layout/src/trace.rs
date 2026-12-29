//! Le tracé d'un câble : une suite de points, du bord d'un équipement au bord de l'autre.
//!
//! Un câble droit, à angle ou courbe suit ses points de passage. Un écart le décale de côté, comme un rail : c'est ce
//! qui sépare des câbles parallèles et les traits d'un agrégat.

use crate::body::{Body, DEVICE_SIZE, leave};
use crate::number::{distance, round, sign};
use kyf_model::{CableShape, Position};
use kyf_scene::{Point, Rect};

/// La forme d'un câble à angle sans point de passage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouteShape {
    /// Vertical, horizontal, vertical.
    VerticalZ,
    /// Horizontal, vertical, horizontal.
    HorizontalZ,
    /// Vertical, puis horizontal.
    VerticalL,
    /// Horizontal, puis vertical.
    HorizontalL,
}

impl RouteShape {
    /// Toutes, l'habituelle d'abord.
    pub const ALL: [Self; 4] = [
        Self::VerticalZ,
        Self::HorizontalZ,
        Self::VerticalL,
        Self::HorizontalL,
    ];

    /// Vrai si le premier segment est vertical.
    pub fn leaves_vertically(self) -> bool {
        matches!(self, Self::VerticalZ | Self::VerticalL)
    }

    /// Vrai si le dernier segment est vertical.
    pub fn arrives_vertically(self) -> bool {
        matches!(self, Self::VerticalZ | Self::HorizontalL)
    }

    /// Vrai pour deux coudes.
    pub fn is_z(self) -> bool {
        matches!(self, Self::VerticalZ | Self::HorizontalZ)
    }
}

/// La route d'un câble à angle sans point de passage.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Route {
    /// Sa forme.
    pub shape: RouteShape,
    /// Décalage de son premier segment, sur le côté de l'équipement.
    pub start: f64,
    /// Décalage du dernier.
    pub end: f64,
    /// Décalage du segment du milieu.
    pub middle: f64,
    /// Place du segment du milieu, si elle est décidée : elle remplace la moitié du chemin.
    pub landing: Option<f64>,
}

impl Route {
    /// Une route sans décalage.
    pub const fn plain(shape: RouteShape) -> Self {
        Self {
            shape,
            start: 0.0,
            end: 0.0,
            middle: 0.0,
            landing: None,
        }
    }

    /// La route habituelle : verticale entre deux rangées, horizontale dans la même.
    pub fn usual(from: Point, to: Point) -> Self {
        Self::plain(if (to.y - from.y).abs() < DEVICE_SIZE {
            RouteShape::HorizontalZ
        } else {
            RouteShape::VerticalZ
        })
    }

    /// La même, vue de l'autre bout.
    pub fn reversed(self) -> Self {
        Self {
            shape: match self.shape {
                RouteShape::VerticalL => RouteShape::HorizontalL,
                RouteShape::HorizontalL => RouteShape::VerticalL,
                z => z,
            },
            start: self.end,
            end: self.start,
            ..self
        }
    }

    /// Ses points, d'un centre à l'autre. `out` est vidé d'abord.
    pub fn points(&self, p: Point, q: Point, out: &mut Vec<Point>) {
        let middle = |a: f64, b: f64| self.landing.unwrap_or(round((a + b) / 2.0) + self.middle);
        let (start, end) = (self.start, self.end);
        out.clear();
        match self.shape {
            RouteShape::VerticalZ => {
                let y = middle(p.y, q.y);
                out.extend([
                    Point::new(p.x + start, p.y),
                    Point::new(p.x + start, y),
                    Point::new(q.x + end, y),
                    Point::new(q.x + end, q.y),
                ]);
            }
            RouteShape::HorizontalZ => {
                let x = middle(p.x, q.x);
                out.extend([
                    Point::new(p.x, p.y + start),
                    Point::new(x, p.y + start),
                    Point::new(x, q.y + end),
                    Point::new(q.x, q.y + end),
                ]);
            }
            RouteShape::VerticalL => out.extend([
                Point::new(p.x + start, p.y),
                Point::new(p.x + start, q.y + end),
                Point::new(q.x, q.y + end),
            ]),
            RouteShape::HorizontalL => out.extend([
                Point::new(p.x, p.y + start),
                Point::new(q.x + end, p.y + start),
                Point::new(q.x + end, q.y),
            ]),
        }
        tidy(out);
    }
}

/// Ôte les doublons et les points au milieu d'un segment droit. Un demi-tour reste.
fn tidy(points: &mut Vec<Point>) {
    let mut kept = 0;
    for rank in 0..points.len() {
        let point = points[rank];
        if kept > 0 && points[kept - 1] == point {
            continue;
        }
        if kept > 1 {
            let (a, b) = (points[kept - 2], points[kept - 1]);
            let ahead = (a.x == b.x && b.x == point.x && (b.y - a.y) * (point.y - b.y) > 0.0)
                || (a.y == b.y && b.y == point.y && (b.x - a.x) * (point.x - b.x) > 0.0);
            kept -= usize::from(ahead);
        }
        points[kept] = point;
        kept += 1;
    }
    points.truncate(kept);
}

/// Un câble à tracer : ses deux équipements et ce qui décide de son chemin.
#[derive(Clone, Copy)]
pub struct Course<'a> {
    /// D'où il part.
    pub from: &'a Body,
    /// Où il arrive.
    pub to: &'a Body,
    pub shape: CableShape,
    pub waypoints: &'a [Position],
    pub bend: Option<f64>,
    /// La route d'un câble à angle ; l'habituelle sans elle.
    pub route: Option<Route>,
}

impl Course<'_> {
    /// Points d'un de ses tracés, au plus, s'il a `waypoints` points de passage. L'éventail en ajoute un à chaque bout.
    pub fn most_points(&self, waypoints: usize) -> usize {
        let plain = match (self.shape, waypoints) {
            (CableShape::Straight, _) => waypoints + 2,
            (CableShape::Angled, 0) => 4,
            // Un coude au plus entre deux points.
            (CableShape::Angled, _) => 2 * waypoints + 3,
            (CableShape::Curved, 0) => ARC_STEPS as usize + 1,
            (CableShape::Curved, _) => (waypoints + 1) * steps_of(waypoints + 1) as usize + 1,
        };
        plain + 2
    }

    /// Le tracé décalé de `spread` sur la gauche. Au moins deux points.
    pub fn trace(&self, spread: f64) -> Vec<Point> {
        match self.shape {
            CableShape::Straight => self.straight(spread),
            CableShape::Angled => self.angled(spread),
            CableShape::Curved => self.curved(spread),
        }
    }

    /// Les centres et les points de passage, dans l'ordre.
    fn centers(&self) -> Vec<Point> {
        let mut all = Vec::with_capacity(self.waypoints.len() + 2);
        all.push(self.from.center);
        all.extend(self.waypoints.iter().map(|point| Point::new(point.x, point.y)));
        all.push(self.to.center);
        all
    }

    fn straight(&self, spread: f64) -> Vec<Point> {
        let mut points = self.centers();
        shift(&mut points, spread);
        self.trim_ends(&mut points);
        points
    }

    /// Ramène le premier et le dernier point au bord de leur équipement.
    fn trim_ends(&self, points: &mut [Point]) {
        let last = points.len() - 1;
        let start = leave(&self.from.edge(), points[0], points[1]);
        let end = leave(&self.to.edge(), points[last], points[last - 1]);
        points[0] = start;
        points[last] = end;
    }

    fn angled(&self, spread: f64) -> Vec<Point> {
        let mut points = Vec::with_capacity(4);
        if self.waypoints.is_empty() {
            let (from, to) = (self.from.center, self.to.center);
            let route = self.route.unwrap_or_else(|| Route::usual(from, to));
            route.points(from, to, &mut points);
        } else {
            turn_between(&self.centers(), &mut points);
            tidy(&mut points);
        }
        if points.len() < 2 {
            return self.straight(spread);
        }
        shift(&mut points, spread);
        self.trim_ends(&mut points);
        // Un coin caché sous l'équipement : le câble part de lui, sans segment nul.
        points.dedup();
        if points.len() < 2 {
            points.push(points[0]);
        }
        points
    }

    fn curved(&self, spread: f64) -> Vec<Point> {
        let (from, to) = (self.from.center, self.to.center);
        let points = if self.waypoints.is_empty() {
            if from == to {
                return self.straight(spread);
            }
            let side = normal(from, to);
            let shifted = |p: Point| Point::new(p.x + side.x * spread, p.y + side.y * spread);
            let bend = self.bend.unwrap_or_else(|| usual_bend(from, to));
            arc(shifted(from), shifted(to), bend)
        } else {
            let mut points = through(&self.centers());
            shift(&mut points, spread);
            points
        };
        self.trim_curve(&points)
    }

    /// Coupe une courbe aux bords des deux équipements : elle part de leur bord, non de leur centre.
    fn trim_curve(&self, curve: &[Point]) -> Vec<Point> {
        let (first, last) = (self.from.edge(), self.to.edge());
        let mut start = 0;
        while start + 2 < curve.len() && is_inside(&first, curve[start + 1]) {
            start += 1;
        }
        let mut end = curve.len() - 1;
        while end > start + 1 && is_inside(&last, curve[end - 1]) {
            end -= 1;
        }
        let mut points = Vec::with_capacity(end - start + 1);
        points.push(leave(&first, curve[start], curve[start + 1]));
        points.extend_from_slice(&curve[start + 1..end]);
        points.push(leave(&last, curve[end], curve[end - 1]));
        points
    }
}

/// Un coude entre deux points qui ne sont pas alignés. À un point de passage, le câble tourne : s'il revenait sur ses
/// pas, le point ne serait plus sur le tracé. Au départ, le petit côté d'abord : le décalage reste contre l'équipement.
fn turn_between(centers: &[Point], out: &mut Vec<Point>) {
    out.extend(centers.first());
    let mut was_vertical: Option<bool> = None;
    for pair in centers.windows(2) {
        let (p, q) = (pair[0], pair[1]);
        if p.x != q.x && p.y != q.y {
            let vertical_first =
                was_vertical.map_or((q.x - p.x).abs() >= (q.y - p.y).abs(), |vertical| !vertical);
            out.push(if vertical_first {
                Point::new(p.x, q.y)
            } else {
                Point::new(q.x, p.y)
            });
            was_vertical = Some(!vertical_first);
        } else if p != q {
            was_vertical = Some(p.x == q.x);
        }
        out.push(q);
    }
}

/// La gauche de `p` vers `q`, de longueur 1 ; nulle s'ils sont confondus.
fn normal(p: Point, q: Point) -> Point {
    let length = distance(p, q);
    let length = if length == 0.0 { 1.0 } else { length };
    Point::new(-(q.y - p.y) / length, (q.x - p.x) / length)
}

/// Décale chaque segment de `spread` vers sa gauche. Des câbles parallèles restent côte à côte dans les coudes.
fn shift(points: &mut [Point], spread: f64) {
    if spread == 0.0 || points.len() < 2 {
        return;
    }
    let mut before: Option<Point> = None;
    for rank in 0..points.len() {
        let point = points[rank];
        let after = points.get(rank + 1).map(|next| normal(point, *next));
        points[rank] = match (before, after) {
            (Some(a), Some(b)) => {
                let product = a.x * b.x + a.y * b.y;
                if product < -0.999 {
                    // Un demi-tour n'a pas de coin : le point se décale comme un bout.
                    Point::new(point.x + a.x * spread, point.y + a.y * spread)
                } else {
                    // Un coin : là où se rejoignent les deux segments décalés.
                    let share = spread / (1.0 + product);
                    Point::new(point.x + (a.x + b.x) * share, point.y + (a.y + b.y) * share)
                }
            }
            (one, other) => match one.or(other) {
                Some(side) => Point::new(point.x + side.x * spread, point.y + side.y * spread),
                None => point,
            },
        };
        before = after;
    }
}

/// La courbure d'un câble courbe qui n'en a pas : un cinquième de la distance, 90 au plus, vers le bas (ou la droite
/// d'un câble vertical), dans quelque sens qu'il soit posé.
fn usual_bend(p: Point, q: Point) -> f64 {
    let length = distance(p, q);
    if length == 0.0 {
        return 0.0;
    }
    let side = normal(p, q);
    let way = if side.y.abs() > 0.01 {
        sign(side.y)
    } else if side.x < 0.0 {
        -1.0
    } else {
        1.0
    };
    round((length * 0.2).min(90.0)) * way
}

/// Segments d'une courbe entre deux équipements.
const ARC_STEPS: u32 = 32;

/// Segments d'une courbe entre deux de ses points de passage, s'il y a `spans` intervalles.
fn steps_of(spans: usize) -> u32 {
    (round(f64::from(ARC_STEPS) / spans as f64) as u32).max(6)
}

/// Une courbe quadratique dont le milieu s'écarte de `bend` à gauche de la droite.
fn arc(p: Point, q: Point, bend: f64) -> Vec<Point> {
    let side = normal(p, q);
    // Le milieu de la courbe est à mi-chemin de son point de contrôle : celui-ci va deux fois plus loin.
    let control = Point::new(
        (p.x + q.x) / 2.0 + side.x * bend * 2.0,
        (p.y + q.y) / 2.0 + side.y * bend * 2.0,
    );
    let step = |rank: u32| {
        let t = f64::from(rank) / f64::from(ARC_STEPS);
        let u = 1.0 - t;
        let blend = |a: f64, b: f64, c: f64| u * u * a + 2.0 * u * t * b + t * t * c;
        Point::new(blend(p.x, control.x, q.x), blend(p.y, control.y, q.y))
    };
    (0..=ARC_STEPS).map(step).collect()
}

/// Une courbe lisse qui passe par chaque point (Catmull-Rom).
fn through(centers: &[Point]) -> Vec<Point> {
    let spans = centers.len() - 1;
    let steps = steps_of(spans);
    let mut points = Vec::with_capacity(spans * steps as usize + 1);
    points.push(centers[0]);
    for span in 0..spans {
        let (b, c) = (centers[span], centers[span + 1]);
        let a = if span == 0 { b } else { centers[span - 1] };
        let d = centers.get(span + 2).copied().unwrap_or(c);
        for step in 1..=steps {
            let t = f64::from(step) / f64::from(steps);
            let (t2, t3) = (t * t, t * t * t);
            let blend = |a: f64, b: f64, c: f64, d: f64| {
                0.5 * (2.0 * b
                    + (c - a) * t
                    + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2
                    + (3.0 * b - a - 3.0 * c + d) * t3)
            };
            points.push(Point::new(blend(a.x, b.x, c.x, d.x), blend(a.y, b.y, c.y, d.y)));
        }
    }
    points
}

/// Dedans, sans le bord.
fn is_inside(rect: &Rect, point: Point) -> bool {
    point.x > rect.min.x && point.x < rect.max.x && point.y > rect.min.y && point.y < rect.max.y
}
