//! L'éventail : un faisceau plus large que le côté d'un équipement se resserre sur ses derniers pixels, et chaque
//! câble se pose sur le dessin, à sa place parmi les autres. Entre les deux, les écarts ne changent pas.

use crate::body::Body;
use crate::number::distance;
use crate::trace::Course;
use kyf_model::CableShape;
use kyf_scene::{Point, Rect};

/// Ce qu'un câble garde entre lui et le coin du dessin.
const CORNER_GAP: f64 = 2.5;
/// Longueur de l'éventail le long du câble : la plus courte, et celle qu'il prend quand la place y est.
const SHORT: f64 = 4.0;
const LONG: f64 = 20.0;

/// Les tracés d'un câble qui a sa place dans un faisceau.
pub struct Fan<'a> {
    course: &'a Course<'a>,
    /// Demi-largeur du faisceau entier.
    half: f64,
    /// Le milieu du faisceau et ses deux bords, si le faisceau a une largeur.
    lines: Option<Lines>,
}

struct Lines {
    axis: Vec<Point>,
    sides: [Vec<Point>; 2],
}

/// Le bout d'un câble posé en éventail.
struct Tip {
    /// Le point sur le dessin.
    on: Point,
    /// Où il rejoint son trajet.
    join: Option<Point>,
    /// Rang du premier point gardé ensuite.
    next: usize,
}

impl<'a> Fan<'a> {
    pub fn new(course: &'a Course<'a>, half: f64) -> Self {
        let lines = (half > 0.0).then(|| Lines {
            axis: course.trace(0.0),
            sides: [course.trace(half), course.trace(-half)],
        });
        Self { course, half, lines }
    }

    /// Le tracé décalé de `spread`. Un faisceau qui tient sur le côté n'est pas touché.
    pub fn trace(&self, spread: f64) -> Vec<Point> {
        let plain = self.course.trace(spread);
        let Some(lines) = &self.lines else {
            return plain;
        };
        let tip = |body: &Body, from_end: bool| {
            let line = |points| Line { points, from_end };
            Bundle {
                body,
                axis: line(&lines.axis),
                sides: lines.sides.each_ref().map(|side| line(side).at(0)),
                half: self.half,
                curved: self.course.shape == CableShape::Curved,
            }
            .tip(&line(&plain))
        };
        let (start, end) = (tip(self.course.from, false), tip(self.course.to, true));
        if start.is_none() && end.is_none() {
            return plain;
        }
        let keep = |tip: &Option<Tip>| tip.as_ref().map_or(1, |tip| tip.next);
        let (first, last) = (keep(&start), plain.len().saturating_sub(keep(&end)));
        // Deux éventails qui se chevaucheraient sur un câble très court : il reste comme il était.
        let Some(middle) = plain.get(first..last) else {
            return plain;
        };
        let mut points = Vec::with_capacity(middle.len() + 4);
        match &start {
            Some(tip) => {
                points.push(tip.on);
                points.extend(tip.join);
            }
            None => points.extend(plain.first()),
        }
        points.extend_from_slice(middle);
        match &end {
            Some(tip) => {
                points.extend(tip.join);
                points.push(tip.on);
            }
            None => points.extend(plain.last()),
        }
        points
    }
}

/// Un tracé lu depuis l'un ou l'autre de ses bouts.
#[derive(Clone, Copy)]
struct Line<'a> {
    points: &'a [Point],
    from_end: bool,
}

impl Line<'_> {
    fn at(&self, rank: usize) -> Point {
        let last = self.points.len() - 1;
        self.points[if self.from_end { last - rank } else { rank }]
    }
}

/// Un faisceau devant un équipement. Tout se lit depuis cet équipement.
struct Bundle<'a> {
    body: &'a Body,
    axis: Line<'a>,
    /// Le premier point des deux câbles du bord.
    sides: [Point; 2],
    half: f64,
    curved: bool,
}

impl Bundle<'_> {
    /// Où poser un câble du faisceau ; `None` s'il est bien où il est.
    fn tip(&self, line: &Line) -> Option<Tip> {
        let (start, next, first) = (self.axis.at(0), self.axis.at(1), line.at(0));
        let length = distance(start, next);
        if length == 0.0 {
            return None;
        }
        let c = self.body.center;
        // Le long du câble, et en travers.
        let u = Point::new((next.x - start.x) / length, (next.y - start.y) / length);
        let n = Point::new(-u.y, u.x);
        let across = |p: Point| (p.x - c.x) * n.x + (p.y - c.y) * n.y;
        let along = |p: Point| (p.x - c.x) * u.x + (p.y - c.y) * u.y;

        let edge = self.body.edge();
        let near = edge.expand(0.01);
        let corners = [
            edge.min,
            Point::new(edge.max.x, edge.min.y),
            Point::new(edge.min.x, edge.max.y),
            edge.max,
        ]
        .map(across);
        let low = corners.into_iter().fold(f64::INFINITY, f64::min);
        let high = corners.into_iter().fold(f64::NEG_INFINITY, f64::max);
        let (left, right) = (low + CORNER_GAP, high - CORNER_GAP);
        let middle = across(start);
        // Un câble du bord hors du dessin, et le faisceau le manque, même s'il tiendrait sur son côté.
        if middle - self.half >= left - 0.01
            && middle + self.half <= right + 0.01
            && self.sides.iter().all(|side| near.contains(*side))
        {
            return None;
        }
        // Plus large que le côté, le faisceau se serre ; s'il en déborde seulement, il glisse.
        let half = self.half.min((right - left).max(0.0) / 2.0);
        let center = if right < left {
            (low + high) / 2.0
        } else {
            (right - half).min(middle).max(left + half)
        };
        let own = across(first);
        let place = center + ((own - middle) / self.half).clamp(-1.0, 1.0) * half;
        let stays = (place - own).abs() < 0.01;
        if near.contains(first) && stays {
            return None;
        }
        let origin = Point::new(c.x + n.x * place, c.y + n.y * place);
        let reach = exit(&edge, origin, u)?;
        let on = Point::new(origin.x + u.x * reach, origin.y + u.y * reach);
        // La place le long du câble : jusqu'à son premier coin, ou la moitié d'un câble sans coin. L'autre moitié
        // revient à l'autre bout.
        let count = line.points.len();
        let free = if self.curved || count == 2 {
            along(line.at(count - 1)) / 2.0
        } else {
            along(line.at(1))
        } - reach;
        if free <= SHORT || (!self.curved && stays) {
            return Some(Tip {
                on,
                join: None,
                next: 1,
            });
        }
        // Assez long pour que la pente reste douce quand le câble vient de loin.
        let wanted = LONG.max((own - place).abs() * 1.6);
        let target = reach + SHORT.max(wanted.min(free * 0.6));
        if !self.curved {
            return Some(Tip {
                on,
                join: Some(Point::new(
                    c.x + n.x * own + u.x * target,
                    c.y + n.y * own + u.y * target,
                )),
                next: 1,
            });
        }
        // Une courbe se rejoint là où elle est assez loin du dessin.
        let next = (1..count).find(|rank| along(line.at(*rank)) >= target)?;
        let (before, after) = (line.at(next - 1), line.at(next));
        let gap = along(after) - along(before);
        let share = (target - along(before)) / if gap == 0.0 { 1.0 } else { gap };
        let share = share.clamp(0.0, 1.0);
        Some(Tip {
            on,
            join: Some(Point::new(
                before.x + (after.x - before.x) * share,
                before.y + (after.y - before.y) * share,
            )),
            next,
        })
    }
}

/// Où la droite qui part de `from` dans la direction `way` sort du rectangle ; `None` si elle le manque.
fn exit(rect: &Rect, from: Point, way: Point) -> Option<f64> {
    let (mut enter, mut leave) = (f64::NEG_INFINITY, f64::INFINITY);
    for (start, step, min, max) in [
        (from.x, way.x, rect.min.x, rect.max.x),
        (from.y, way.y, rect.min.y, rect.max.y),
    ] {
        if step.abs() < 1e-9 {
            if start < min || start > max {
                return None;
            }
            continue;
        }
        let (a, b) = ((min - start) / step, (max - start) / step);
        enter = enter.max(a.min(b));
        leave = leave.min(a.max(b));
    }
    (leave >= enter).then_some(leave)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_droite_qui_manque_le_dessin_ne_donne_aucun_point() {
        let rect = Rect::from_points(Point::new(0.0, 0.0), Point::new(10.0, 10.0));
        let way = |x: f64, y: f64| Point::new(x, y);
        assert_eq!(exit(&rect, Point::new(5.0, 5.0), way(1.0, 0.0)), Some(5.0));
        // À côté, parallèle à un bord ; puis en biais, devant un coin.
        assert_eq!(exit(&rect, Point::new(5.0, 11.0), way(1.0, 0.0)), None);
        assert_eq!(exit(&rect, Point::new(-10.0, 5.0), way(0.6, 0.8)), None);
    }
}
