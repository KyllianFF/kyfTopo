//! Les tirets d'un tracé, morceau par morceau. L'écran et les images dessinent les mêmes.
//!
//! - Sur un segment droit, le motif est accroché au plan, pas au départ du câble : deux câbles superposés ont les mêmes
//!   tirets, quels que soient leur sens et leur longueur.
//! - Un pont et un coin sont pleins, avec une amorce de chaque côté. Un motif fin, lui, continue dans un coin.
//! - Une courbe n'a pas de segment droit : son motif part de son début.
//! - Un reste trop court rejoint ce qu'il touche, ou disparaît.
//! - Un câble survolé garde les mêmes morceaux : chacun perd en longueur ce que le trait gagne en épaisseur.

use super::{Leg, Path, Pen, Step, distance};
use crate::{Dashing, Point, Rect};

/// Un angle plus plat que cela n'est pas un coin : cosinus de ce dont le tracé y tourne.
const STRAIGHT: f64 = 0.999_99;
/// Deux longueurs plus proches que cela sont égales, en pixels. Sans cela, l'arrondi du calcul déciderait, et un tiret
/// clignoterait pendant un déplacement.
const SAME: f64 = 1e-6;
/// Longueur d'un point, sans ses bouts ronds, en pixels.
const MIN_DOT: f64 = 0.1;

impl Dashing {
    /// Longueur du motif entier.
    fn period(&self) -> f64 {
        self.lengths.iter().sum()
    }

    /// Le motif est-il fin ? Ses pleins ne dépassent pas ses vides : un coin plein y ferait une tache.
    pub fn is_fine(&self) -> bool {
        let [full, gap, other, last] = self.lengths;
        full.max(other) <= gap.min(last)
    }

    /// Ce que les deux bouts ronds prennent sur un vide.
    fn caps(&self, width: f64) -> f64 {
        if self.flat { 0.0 } else { width }
    }

    /// Le plus petit vide laissé près d'un pont ou d'un coin : la moitié de ce qui se voit d'habitude.
    pub fn least_gap(&self, width: f64) -> f64 {
        let caps = self.caps(width);
        let gap = self.lengths[1].min(self.lengths[3]);
        f64::midpoint(gap, caps)
    }

    /// Le plus court morceau laissé seul : la moitié du plein le plus court.
    pub fn least_full(&self) -> f64 {
        self.lengths[0].min(self.lengths[2]) / 2.0
    }
}

/// Ce que le tracé suit, une fois à plat.
#[derive(Clone, Copy)]
enum Run {
    Straight(Point, Point),
    /// Un pont, ou un coin plein. Il part du point, et n'a pas d'étape s'il n'est qu'un angle.
    Solid(Point, Option<Step>),
    /// Un coin que le motif suit.
    Bend(Point, Option<Step>),
}

/// Ce qui borde un segment droit.
#[derive(Clone, Copy, PartialEq)]
enum Side {
    /// Le bout du câble.
    Free,
    Solid,
    Bend,
}

impl Path {
    /// Rend les morceaux pleins d'un tracé en tirets : le premier point de chacun, puis ses étapes, en pixels. `zone` :
    /// ce qui se voit, en pixels ; les morceaux qui n'y touchent pas ne sont pas rendus.
    pub fn dashes(&self, pen: &Pen, dash: &Dashing, zone: &Rect, emit: impl FnMut(Point, &[Step])) {
        let period = dash.period();
        if period <= 0.0 || !period.is_finite() {
            return;
        }
        let mut walk = Walk {
            dash,
            period,
            offset: pen.offset,
            lead: pen.width,
            slit: dash.least_gap(pen.width),
            zone: zone.expand(pen.width + pen.extra),
            extra: pen.extra,
            piece: None,
            steps: Vec::new(),
            emit,
        };
        if self.legs.iter().any(|leg| matches!(leg, Leg::Curve { .. })) {
            let mut points = vec![Point::default()];
            let mut last: Option<Point> = None;
            let start = self.draw(pen, |step| {
                step.flatten(last.unwrap_or(step.end()), |point| points.push(point));
                last = Some(step.end());
            });
            points[0] = start;
            walk.curve(&points);
        } else {
            let runs = self.runs(pen, dash.is_fine());
            walk.runs(&runs);
        }
    }

    /// Le tracé en segments droits, coins et ponts. Deux segments qui se prolongent n'en font qu'un.
    fn runs(&self, pen: &Pen, fine: bool) -> Vec<Run> {
        let mut runs: Vec<Run> = Vec::with_capacity(2 * self.legs.len());
        let mut last: Option<Point> = None;
        let bend = |at, step| {
            if fine {
                Run::Bend(at, step)
            } else {
                Run::Solid(at, step)
            }
        };
        // Le premier point n'est connu qu'à la fin : l'étape qui en part est refaite.
        let origin = pen.place(self.start, self.square);
        self.draw(pen, |step| {
            let from = last.unwrap_or(origin);
            last = Some(step.end());
            match step {
                Step::Line(end) => {
                    if distance(from, end) < 1e-9 {
                        return;
                    }
                    if let Some(Run::Straight(a, b)) = runs.last_mut() {
                        let (own, next) = (distance(*a, *b), distance(from, end));
                        let turn = (b.x - a.x) * (end.x - from.x) + (b.y - a.y) * (end.y - from.y);
                        if turn > STRAIGHT * own * next {
                            *b = end;
                            return;
                        }
                        runs.push(bend(from, None));
                    }
                    runs.push(Run::Straight(from, end));
                }
                Step::Quad(..) => runs.push(bend(from, Some(step))),
                Step::Cubic(..) | Step::Arc(_) => runs.push(Run::Solid(from, Some(step))),
            }
        });
        // Un coin collé à un pont en porte l'amorce : il est plein aussi, même pour un motif fin.
        for rank in 0..runs.len() {
            let solid =
                |rank: Option<usize>| matches!(rank.and_then(|rank| runs.get(rank)), Some(Run::Solid(..)));
            if let Run::Bend(from, step) = runs[rank]
                && (solid(rank.checked_sub(1)) || solid(Some(rank + 1)))
            {
                runs[rank] = Run::Solid(from, step);
            }
        }
        runs
    }
}

struct Walk<'a, F> {
    dash: &'a Dashing,
    period: f64,
    offset: Point,
    /// Longueur d'une amorce.
    lead: f64,
    slit: f64,
    zone: Rect,
    /// Ce que le survol ajoute à l'épaisseur.
    extra: f64,
    /// Le premier point du morceau en cours, et la place qu'il prend.
    piece: Option<(Point, Rect)>,
    steps: Vec<Step>,
    emit: F,
}

impl<F: FnMut(Point, &[Step])> Walk<'_, F> {
    /// Commence un morceau là, sauf s'il y en a un en cours : il y est déjà.
    fn open(&mut self, at: Point) {
        self.piece.get_or_insert((at, Rect::from_points(at, at)));
    }

    fn follow(&mut self, step: Step) {
        if let Some((_, place)) = &mut self.piece {
            let mut add = |point| *place = place.union(&Rect::from_points(point, point));
            match step {
                Step::Line(end) => add(end),
                Step::Quad(corner, end) => {
                    add(corner);
                    add(end);
                }
                Step::Cubic(from, to, end) => {
                    add(from);
                    add(to);
                    add(end);
                }
                Step::Arc(end) => {
                    let start = self.steps.last().map_or(end, |step| step.end());
                    add(Point::new(end.x, end.y - (end.x - start.x).abs() / 2.0));
                    add(end);
                }
            }
            self.steps.push(step);
        }
    }

    fn close(&mut self) {
        if let Some((mut start, place)) = self.piece.take()
            && !self.steps.is_empty()
            && place.intersects(&self.zone)
        {
            if self.extra > 0.0 {
                // Un bout rond grossit avec le trait : un point reste un point. Un bout droit garde de quoi se voir.
                let least = if self.dash.flat { self.extra } else { MIN_DOT };
                shorten(&mut start, &mut self.steps, self.extra / 2.0, least);
            }
            (self.emit)(start, &self.steps);
        }
        self.steps.clear();
    }

    fn line(&mut self, from: Point, to: Point) {
        self.open(from);
        self.follow(Step::Line(to));
        self.close();
    }

    fn runs(&mut self, runs: &[Run]) {
        // Le chemin parcouru depuis le dernier plein, pour un motif fin qui passe un coin.
        let mut stretch: Vec<Point> = Vec::new();
        let mut bent = false;
        let side = |run: Option<&Run>| match run {
            None | Some(Run::Straight(..)) => Side::Free,
            Some(Run::Solid(..)) => Side::Solid,
            Some(Run::Bend(..)) => Side::Bend,
        };
        for (rank, run) in runs.iter().enumerate() {
            match *run {
                Run::Straight(a, b) => {
                    let before = side(rank.checked_sub(1).and_then(|rank| runs.get(rank)));
                    let after = side(runs.get(rank + 1));
                    self.straight((a, b), (before, after), &mut stretch, &mut bent);
                }
                Run::Solid(from, step) => {
                    if self.piece.is_none() && bent {
                        // Un pont juste après un coin : le motif s'arrête à son pied.
                        self.spread(&stretch);
                    }
                    self.open(from);
                    if let Some(step) = step {
                        self.follow(step);
                    }
                    let end = step.map_or(from, Step::end);
                    if !matches!(runs.get(rank + 1), Some(Run::Straight(..) | Run::Solid(..))) {
                        self.close();
                    }
                    stretch.clear();
                    stretch.push(end);
                    bent = false;
                }
                Run::Bend(from, step) => {
                    if stretch.is_empty() {
                        stretch.push(from);
                    }
                    if let Some(step) = step {
                        step.flatten(from, |point| stretch.push(point));
                    }
                    bent = true;
                }
            }
        }
        self.close();
        if bent {
            self.spread(&stretch);
        }
    }

    /// Un segment droit. S'il touche un pont ou un coin plein, il en porte l'amorce.
    fn straight(
        &mut self,
        (a, b): (Point, Point),
        (before, after): (Side, Side),
        stretch: &mut Vec<Point>,
        bent: &mut bool,
    ) {
        let length = distance(a, b);
        let at = |t: f64| Point::new(a.x + (b.x - a.x) * t / length, a.y + (b.y - a.y) * t / length);
        let lead = self.lead.min(length);
        let mut start = if before == Side::Solid { lead } else { 0.0 };
        let mut end = if after == Side::Solid {
            length - lead
        } else {
            length
        };
        let [full, gap, other, last] = self.dash.lengths;
        // Entre deux ponts proches, un bout de motif ne se lirait pas.
        let room = full.max(other) + 2.0 * gap.max(last);
        if before == Side::Solid && after == Side::Solid && end - start < room - SAME {
            self.open(a);
            self.follow(Step::Line(b));
            return;
        }
        let marks = self.marks(a, b, length);
        // Un tiret coupé par le bout du câble reste s'il en a au moins la moitié. Un motif fin n'en coupe aucun, et laisse
        // la place d'un vide autour d'un coin.
        let fine = self.dash.is_fine();
        let air = |side: Side| if side == Side::Bend { self.slit / 2.0 } else { 0.0 };
        let (low, high) = (air(before), length - air(after));
        let keeps = |from: f64, to: f64| {
            if fine {
                from >= low - SAME && to <= high + SAME
            } else {
                to.min(length) - from.max(0.0) >= (to - from) / 2.0 - SAME
            }
        };
        if before == Side::Solid {
            for (from, to) in &marks {
                if *from < start + self.slit - SAME {
                    start = start.max(*to);
                }
            }
        }
        if after == Side::Solid {
            for (from, to) in marks.iter().rev() {
                if *to > end - self.slit + SAME {
                    end = end.min(*from);
                }
            }
        }
        if before == Side::Solid {
            self.open(a);
            // Les deux amorces se touchent presque : tout est plein.
            if after == Side::Solid && end - start < self.slit - SAME {
                self.follow(Step::Line(b));
                return;
            }
            self.follow(Step::Line(at(start.min(length))));
            self.close();
            stretch.clear();
            stretch.push(at(start.min(length)));
        } else if stretch.is_empty() {
            stretch.push(a);
        }
        for (from, to) in marks {
            let inside =
                (before != Side::Solid || from >= start - SAME) && (after != Side::Solid || to <= end + SAME);
            if !inside || !keeps(from, to) {
                continue;
            }
            let (first, last) = (at(from.max(0.0)), at(to.min(length)));
            if *bent {
                stretch.push(first);
                self.spread(stretch);
                *bent = false;
            }
            self.line(first, last);
            stretch.clear();
            stretch.push(last);
        }
        if after == Side::Solid {
            let foot = at(end.max(0.0));
            if *bent {
                stretch.push(foot);
                self.spread(stretch);
                *bent = false;
            }
            self.open(foot);
            self.follow(Step::Line(b));
        } else {
            stretch.push(b);
        }
    }

    /// Les tirets d'un segment, dans l'ordre où on le suit : d'où à où, comptés depuis `a`. Ils peuvent dépasser. Il n'y
    /// a que ceux qui se voient, et ceux des deux bouts, qui touchent un coin ou un pont.
    fn marks(&self, a: Point, b: Point, length: f64) -> Vec<(f64, f64)> {
        let (dx, dy) = ((b.x - a.x) / length, (b.y - a.y) / length);
        // Le même sens pour les deux câbles qui suivent la même droite.
        let ahead = if dx.abs() >= dy.abs() { dx > 0.0 } else { dy > 0.0 };
        let way = if ahead { 1.0 } else { -1.0 };
        let origin = ((a.x + self.offset.x) * dx + (a.y + self.offset.y) * dy) * way;
        let near = 2.0 * self.period + self.lead;
        let seen = clip(a, b, &self.zone.expand(self.period));
        let mut ranges = [(0.0, near), (length - near, length), (0.0, 0.0)];
        if let Some((enter, leave)) = seen {
            ranges[2] = (enter * length, leave * length);
        }
        ranges.sort_by(|a, b| a.0.total_cmp(&b.0));
        let [full, gap, other, _] = self.dash.lengths;
        let mut marks = Vec::new();
        let mut done = f64::NEG_INFINITY;
        for (enter, leave) in ranges {
            let (enter, leave) = (enter.max(0.0), leave.min(length));
            // Les motifs entiers qui touchent cette part, comptés dans le sens du câble.
            let count = |t: f64| ((origin + way * t) / self.period).floor() * way;
            let mut motif = count(enter).max(done);
            while motif <= count(leave) {
                let base = motif * way * self.period;
                let one = (base, base + full);
                let two = (base + full + gap, base + full + gap + other);
                for (low, high) in if ahead { [one, two] } else { [two, one] } {
                    let (from, to) = if ahead {
                        (low - origin, high - origin)
                    } else {
                        (origin - high, origin - low)
                    };
                    if to > 0.0 && from < length {
                        marks.push((from, to));
                    }
                }
                motif += 1.0;
                done = motif;
            }
        }
        marks
    }

    /// Remplit un passage sans plein, coins compris, d'un motif fin un peu étiré : des tirets égaux, à égale distance.
    fn spread(&mut self, points: &[Point]) {
        let [full, gap, ..] = self.dash.lengths;
        let course = Course::new(points);
        let mut count = ((course.length() - gap) / (full + gap)).round().max(0.0);
        let mut space = (course.length() - count * full) / (count + 1.0);
        if count > 0.0 && space < self.slit - SAME {
            count -= 1.0;
            space = (course.length() - count * full) / (count + 1.0);
        }
        for rank in 0..count as usize {
            let from = space + rank as f64 * (full + space);
            self.along(&course, from, from + full);
        }
    }

    /// Une courbe : le motif part de son début.
    fn curve(&mut self, points: &[Point]) {
        let course = Course::new(points);
        let zone = self.zone.expand(self.period);
        let [full, gap, other, _] = self.dash.lengths;
        let mut done = 0.0_f64;
        for (ends, from) in points.windows(2).zip(&course.at) {
            let Some((enter, leave)) = clip(ends[0], ends[1], &zone) else {
                continue;
            };
            let own = distance(ends[0], ends[1]);
            let mut motif = ((from + enter * own) / self.period).floor().max(done);
            while motif * self.period < from + leave * own {
                let base = motif * self.period;
                for (start, full) in [(base, full), (base + full + gap, other)] {
                    let end = (start + full).min(course.length());
                    if end - start >= full / 2.0 - SAME {
                        self.along(&course, start, end);
                    }
                }
                motif += 1.0;
                done = motif;
            }
        }
    }

    /// La part d'une ligne brisée, d'une longueur à une autre.
    fn along(&mut self, course: &Course, from: f64, to: f64) {
        let first = course.at.partition_point(|at| *at <= from);
        self.open(course.place(from));
        for rank in first..course.points.len() {
            if course.at[rank] >= to {
                break;
            }
            self.follow(Step::Line(course.points[rank]));
        }
        self.follow(Step::Line(course.place(to)));
        self.close();
    }
}

/// Retire `by` à chaque bout d'un morceau. S'il est tout droit, il lui reste au moins `least` ; un coin et un pont ne sont
/// jamais entamés.
fn shorten(start: &mut Point, steps: &mut Vec<Step>, by: f64, least: f64) {
    let mut length = 0.0;
    let mut last = *start;
    for step in steps.iter() {
        length += match step {
            Step::Line(end) => distance(last, *end),
            Step::Quad(..) | Step::Cubic(..) | Step::Arc(_) => f64::INFINITY,
        };
        last = step.end();
    }
    let cut = by.min((length - least) / 2.0);
    if cut <= 0.0 {
        return;
    }
    let toward = |from: Point, to: Point, share: f64| {
        Point::new(from.x + (to.x - from.x) * share, from.y + (to.y - from.y) * share)
    };
    let mut left = cut;
    while let Some(Step::Line(end)) = steps.first().copied() {
        let own = distance(*start, end);
        if own > left {
            *start = toward(*start, end, left / own);
            break;
        }
        *start = end;
        steps.remove(0);
        left -= own;
    }
    left = cut;
    while let Some(Step::Line(end)) = steps.last().copied() {
        let from = steps.iter().rev().nth(1).map_or(*start, |step| step.end());
        let own = distance(from, end);
        steps.pop();
        if own > left {
            steps.push(Step::Line(toward(end, from, left / own)));
            break;
        }
        left -= own;
    }
}

/// Une ligne brisée, et la longueur parcourue à chacun de ses points.
struct Course<'a> {
    points: &'a [Point],
    at: Vec<f64>,
}

impl<'a> Course<'a> {
    fn new(points: &'a [Point]) -> Self {
        let mut length = 0.0;
        let mut at = vec![0.0];
        at.extend(points.windows(2).map(|ends| {
            length += distance(ends[0], ends[1]);
            length
        }));
        Self { points, at }
    }

    fn length(&self) -> f64 {
        self.at.last().copied().unwrap_or_default()
    }

    fn place(&self, length: f64) -> Point {
        let next = self.at.partition_point(|at| *at <= length);
        let last = self.points.len().saturating_sub(1);
        let (Some(a), Some(b)) = (
            self.points.get(next.saturating_sub(1).min(last)),
            self.points.get(next.min(last)),
        ) else {
            return Point::default();
        };
        let own = distance(*a, *b);
        if own == 0.0 {
            return *a;
        }
        let share = (length - self.at[next.saturating_sub(1)]) / own;
        Point::new(a.x + (b.x - a.x) * share, a.y + (b.y - a.y) * share)
    }
}

/// La part d'un segment qui passe dans une zone ; `None` s'il n'y passe pas.
fn clip(from: Point, to: Point, zone: &Rect) -> Option<(f64, f64)> {
    let (mut enter, mut leave) = (0.0_f64, 1.0_f64);
    for (start, step, low, high) in [
        (from.x, to.x - from.x, zone.min.x, zone.max.x),
        (from.y, to.y - from.y, zone.min.y, zone.max.y),
    ] {
        if step != 0.0 {
            let (t1, t2) = ((low - start) / step, (high - start) / step);
            enter = enter.max(t1.min(t2));
            leave = leave.min(t1.max(t2));
        } else if start < low || start > high {
            return None;
        }
    }
    (enter < leave).then_some((enter, leave))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le motif de chaque support en tirets, et l'épaisseur de son trait.
    const PATTERNS: [([f64; 4], f64); 9] = [
        ([14.0, 3.0, 14.0, 3.0], 3.5),
        ([2.0, 2.0, 10.0, 2.0], 3.5),
        ([1.0, 6.0, 1.0, 6.0], 2.0),
        ([6.0, 4.0, 6.0, 4.0], 2.0),
        ([12.0, 6.0, 12.0, 6.0], 2.5),
        ([16.0, 4.0, 3.0, 4.0], 3.0),
        ([3.0, 3.0, 3.0, 3.0], 1.5),
        ([8.0, 5.0, 8.0, 5.0], 2.0),
        ([1.0, 5.0, 1.0, 5.0], 2.0),
    ];
    const EVERYWHERE: Rect = Rect {
        min: Point::new(-1e9, -1e9),
        max: Point::new(1e9, 1e9),
    };

    const fn at(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn pen(scale: f64, offset: Point, width: f64) -> Pen {
        Pen {
            scale,
            offset,
            width: width * scale,
            extra: 0.0,
        }
    }

    fn dashing((lengths, width): ([f64; 4], f64), scale: f64) -> Dashing {
        Dashing {
            lengths: lengths.map(|length| length * scale),
            flat: lengths[1].min(lengths[3]) <= width,
        }
    }

    type Piece = (Point, Vec<Step>);

    fn pieces(path: &Path, pen: &Pen, dash: &Dashing, zone: &Rect) -> Vec<Piece> {
        let mut pieces = Vec::new();
        path.dashes(pen, dash, zone, |start, steps| {
            pieces.push((start, steps.to_vec()))
        });
        pieces
    }

    /// Un morceau mis à plat.
    fn flat((start, steps): &Piece) -> Vec<Point> {
        let mut points = vec![*start];
        let mut last = *start;
        for step in steps {
            step.flatten(last, |point| points.push(point));
            last = step.end();
        }
        points
    }

    fn length(points: &[Point]) -> f64 {
        points.windows(2).map(|ends| distance(ends[0], ends[1])).sum()
    }

    /// Un tirage simple, toujours le même.
    struct Dice(u32);

    impl Dice {
        fn next(&mut self, low: f64, high: f64) -> f64 {
            self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            low + f64::from(self.0 >> 12) / f64::from(1 << 20) * (high - low)
        }
    }

    /// Un câble à angle au hasard : des coins, et des ponts à toutes les distances de ces coins.
    fn winding(dice: &mut Dice) -> Path {
        let mut from = at(dice.next(-500.0, 500.0).round(), dice.next(-500.0, 500.0).round());
        let mut path = Path::new(from);
        let count = dice.next(1.0, 6.0) as usize;
        for turn in 0..count {
            // Après un coin, il est déjà parti vers la droite.
            let right = turn > 0 || dice.next(0.0, 1.0) < 0.5;
            let end = at(
                from.x + dice.next(25.0, 300.0) * if right { 1.0 } else { -1.0 },
                from.y,
            );
            let mut x = 14.0 + dice.next(0.0, 40.0);
            while x < (end.x - from.x).abs() - 14.0 {
                path.bridge(at(from.x + if right { x } else { -x }, from.y), 6.0);
                x += dice.next(13.0, 80.0);
            }
            let down = if dice.next(0.0, 1.0) < 0.5 { 1.0 } else { -1.0 };
            let next = at(end.x, end.y + down * dice.next(16.0, 200.0));
            if turn + 1 == count {
                path.line_to(end);
                break;
            }
            let near = at(end.x - if right { 8.0 } else { -8.0 }, end.y);
            path.corner(near, end, at(end.x, end.y + down * 8.0));
            let turned = at(end.x + 8.0, next.y);
            path.corner(at(next.x, next.y - down * 8.0), next, turned);
            from = turned;
            // Le segment suivant part vers la droite : il prolonge ce coin.
            let end = at(from.x + dice.next(20.0, 200.0), from.y);
            path.line_to(end);
            from = end;
        }
        path
    }

    /// Un câble survolé ne change que d'épaisseur : mêmes morceaux, mêmes bouts à l'œil, coins et ponts pleins.
    #[test]
    fn un_cable_survole_garde_ses_morceaux() {
        let mut dice = Dice(11);
        for _ in 0..40 {
            let path = winding(&mut dice);
            for pattern in PATTERNS {
                for (scale, density) in [(1.0, 1.0), (4.0, 1.0), (1.5, 1.5)] {
                    let plain = pen(scale, at(0.0, 0.0), pattern.1);
                    let extra = 1.5 * density;
                    let thick = Pen { extra, ..plain };
                    let dash = dashing(pattern, scale);
                    let before = pieces(&path, &plain, &dash, &EVERYWHERE);
                    let after = pieces(&path, &thick, &dash, &EVERYWHERE);
                    assert_eq!(before.len(), after.len());
                    for (before, after) in before.iter().zip(&after) {
                        let curves = |piece: &Piece| {
                            let steps = piece.1.iter();
                            steps
                                .filter(|step| !matches!(step, Step::Line(_)))
                                .copied()
                                .collect::<Vec<_>>()
                        };
                        assert_eq!(curves(before), curves(after));
                        let lost = length(&flat(before)) - length(&flat(after));
                        assert!(lost <= extra + 1e-6, "{lost}");
                        let left = length(&flat(after));
                        if left > 2.0 * extra {
                            // Chaque bout recule de ce dont son arrondi avance.
                            assert!(
                                (lost - extra).abs() < 1e-6 || !curves(before).is_empty(),
                                "{lost}"
                            );
                        }
                        let least = if dash.flat { extra } else { MIN_DOT };
                        assert!(left >= least.min(length(&flat(before))) - 1e-6, "{left}");
                    }
                }
            }
        }
    }

    #[test]
    fn deux_cables_superposes_ont_les_memes_tirets() {
        // La même droite, prise plus ou moins loin, dans un sens ou dans l'autre.
        for way in [
            at(1.0, 0.0),
            at(0.0, 1.0),
            at(0.6, 0.8),
            at(0.6, -0.8),
            at(-0.96, 0.28),
        ] {
            let on = |t: f64| at(37.0 + way.x * t, -12.0 + way.y * t);
            for pattern in PATTERNS {
                for (scale, offset) in [
                    (1.0, at(0.0, 0.0)),
                    (4.0, at(613.0, -77.0)),
                    (0.77, at(-5.0, 9_000.0)),
                ] {
                    let dash = dashing(pattern, scale);
                    let pen = pen(scale, offset, pattern.1);
                    // Les tirets du milieu : ceux que les bouts d'aucun des deux ne touchent.
                    let middle = |from: f64, to: f64| {
                        let path = Path::line(&[on(from), on(to)]).unwrap();
                        let mut ends: Vec<(f64, f64)> = pieces(&path, &pen, &dash, &EVERYWHERE)
                            .iter()
                            .map(|(start, steps)| {
                                let place = |point: Point| {
                                    let on_plan =
                                        at((point.x + offset.x) / scale, (point.y + offset.y) / scale);
                                    (on_plan.x - 37.0) * way.x + (on_plan.y + 12.0) * way.y
                                };
                                let (a, b) = (place(*start), place(steps[steps.len() - 1].end()));
                                (a.min(b), a.max(b))
                            })
                            .filter(|(a, b)| *a > 60.0 && *b < 340.0)
                            .collect();
                        ends.sort_by(|a, b| a.0.total_cmp(&b.0));
                        ends
                    };
                    let one = middle(0.0, 400.0);
                    assert!(one.len() > 5);
                    for (from, to) in [(400.0, 0.0), (-131.7, 1_000.3), (2_013.1, 21.9)] {
                        let other = middle(from, to);
                        assert_eq!(one.len(), other.len(), "{way:?} {pattern:?} {scale}");
                        // Une ligne droite peut se caler sur les pixels à ses deux bouts, au plus d'un demi.
                        let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
                        for (a, b) in one.iter().zip(&other) {
                            assert!(near(a.0, b.0) && near(a.1, b.1), "{pattern:?} : {a:?} et {b:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn un_pont_et_un_coin_sont_pleins_avec_une_amorce() {
        let mut dice = Dice(3);
        for _ in 0..300 {
            let path = winding(&mut dice);
            for pattern in PATTERNS {
                for scale in [1.0, 1.5, 4.0] {
                    let dash = dashing(pattern, scale);
                    let pen = pen(scale, at(11.0, -7.0), pattern.1);
                    let pieces = pieces(&path, &pen, &dash, &EVERYWHERE);
                    let count = |wanted: fn(&Step) -> bool| {
                        let steps = pieces.iter().flat_map(|(_, steps)| steps);
                        steps.filter(|step| wanted(step)).count()
                    };
                    assert_eq!(count(|step| matches!(step, Step::Arc(_))), path.bridges());
                    let corners = path.legs().iter().filter(|leg| matches!(leg, Leg::Corner { .. }));
                    let solid = count(|step| matches!(step, Step::Quad(..)));
                    let all = corners.count();
                    // Un motif fin suit ses coins, sauf ceux qu'un pont touche.
                    assert!(
                        solid == all || dash.is_fine() && solid < all,
                        "{pattern:?} : {solid} sur {all}"
                    );
                    for (start, steps) in &pieces {
                        for (rank, step) in steps.iter().enumerate() {
                            if !matches!(step, Step::Arc(_)) {
                                continue;
                            }
                            // Une droite avant et une après, ou le coin qui le touche, dans le même morceau.
                            let from =
                                |rank: usize| rank.checked_sub(1).map_or(*start, |rank| steps[rank].end());
                            let line =
                                |rank: usize| matches!(steps.get(rank), Some(Step::Line(_) | Step::Quad(..)));
                            assert!(
                                rank > 0 && line(rank - 1) && line(rank + 1),
                                "{pattern:?} {steps:?}"
                            );
                            assert!(distance(from(rank - 1), from(rank)) > 0.0);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn aucun_morceau_ni_aucun_vide_n_est_minuscule() {
        let mut dice = Dice(5);
        for _ in 0..300 {
            let path = winding(&mut dice);
            for pattern in PATTERNS {
                for scale in [1.0, 4.0] {
                    let dash = dashing(pattern, scale);
                    let pen = pen(scale, at(0.0, 0.0), pattern.1);
                    let flats: Vec<_> = pieces(&path, &pen, &dash, &EVERYWHERE).iter().map(flat).collect();
                    for points in &flats {
                        let own = length(points);
                        assert!(
                            own >= dash.least_full() - 1e-6,
                            "{pattern:?} : un morceau de {own}"
                        );
                    }
                    for pair in flats.windows(2) {
                        let gap = distance(pair[0][pair[0].len() - 1], pair[1][0]);
                        // Dans un coin, le vide se mesure en ligne droite : un peu plus court.
                        let least = dash.least_gap(pen.width) * 0.9;
                        assert!(gap >= least, "{pattern:?} : un vide de {gap} au lieu de {least}");
                    }
                }
            }
        }
    }

    #[test]
    fn un_motif_fin_suit_un_coin_pareil_dans_les_deux_sens() {
        let (a, corner, b) = (at(3.0, 0.0), at(100.0, 0.0), at(100.0, 90.0));
        let (before, after) = (at(92.0, 0.0), at(100.0, 8.0));
        let mut ahead = Path::new(a);
        ahead.corner(before, corner, after);
        ahead.line_to(b);
        let mut back = Path::new(b);
        back.corner(after, corner, before);
        back.line_to(a);
        for pattern in PATTERNS {
            let (dash, pen) = (dashing(pattern, 2.0), pen(2.0, at(0.0, 0.0), pattern.1));
            let ends = |path: &Path, reversed: bool| {
                let mut ends: Vec<(Point, Point)> = pieces(path, &pen, &dash, &EVERYWHERE)
                    .iter()
                    .map(|(start, steps)| (*start, steps[steps.len() - 1].end()))
                    .map(|(a, b)| if reversed { (b, a) } else { (a, b) })
                    .collect();
                if reversed {
                    ends.reverse();
                }
                ends
            };
            let (one, two) = (ends(&ahead, false), ends(&back, true));
            assert_eq!(one.len(), two.len(), "{pattern:?}");
            for (one, two) in one.iter().zip(&two) {
                assert!(
                    distance(one.0, two.0) < 1e-6 && distance(one.1, two.1) < 1e-6,
                    "{pattern:?}"
                );
            }
        }
    }

    #[test]
    fn se_deplacer_glisse_les_tirets_sans_les_changer() {
        let mut dice = Dice(9);
        for _ in 0..50 {
            let path = winding(&mut dice);
            for pattern in PATTERNS {
                let dash = dashing(pattern, 0.63);
                let shapes = |offset| pieces(&path, &pen(0.63, offset, pattern.1), &dash, &EVERYWHERE);
                let (one, two) = (shapes(at(0.0, 0.0)), shapes(at(317.0, -1_204.0)));
                assert_eq!(one.len(), two.len(), "{pattern:?}");
                for (one, two) in one.iter().zip(&two) {
                    for (one, two) in flat(one).iter().zip(flat(two)) {
                        let moved = at(two.x + 317.0, two.y - 1_204.0);
                        assert!(distance(*one, moved) < 1e-6);
                    }
                }
            }
        }
    }

    #[test]
    fn la_zone_visible_ne_change_aucun_tiret() {
        let mut dice = Dice(13);
        let wavy: Vec<Point> = (0..60)
            .map(|rank| at(f64::from(rank) * 40.0, (f64::from(rank) * 0.7).sin() * 200.0))
            .collect();
        for round in 0..60 {
            let path = if round % 3 == 0 {
                Path::smooth(&wavy).unwrap()
            } else {
                winding(&mut dice)
            };
            let center = at(dice.next(-300.0, 900.0), dice.next(-300.0, 300.0));
            let zone = Rect::square(center, 180.0);
            for pattern in PATTERNS {
                let (dash, pen) = (dashing(pattern, 1.0), pen(1.0, at(0.0, 0.0), pattern.1));
                let seen = pieces(&path, &pen, &dash, &zone);
                let all = pieces(&path, &pen, &dash, &EVERYWHERE);
                let known = |piece: &Piece| {
                    let points = flat(piece);
                    all.iter().map(flat).any(|other| {
                        other.len() == points.len()
                            && other.iter().zip(&points).all(|(a, b)| distance(*a, *b) < 1e-6)
                    })
                };
                assert!(seen.iter().all(known), "{pattern:?}");
                let touches = |piece: &&Piece| flat(piece).iter().any(|point| zone.contains(*point));
                assert_eq!(
                    seen.iter().filter(touches).count(),
                    all.iter().filter(touches).count(),
                    "{pattern:?}"
                );
            }
        }
    }

    #[test]
    fn une_courbe_garde_son_motif_depuis_son_depart() {
        let circle: Vec<Point> = (0..=40)
            .map(|rank| {
                let angle = f64::from(rank) * 0.05;
                at(200.0 * angle.cos(), 200.0 * angle.sin())
            })
            .collect();
        let path = Path::smooth(&circle).unwrap();
        let (dash, pen) = (dashing(PATTERNS[4], 1.0), pen(1.0, at(0.0, 0.0), 2.5));
        let lengths: Vec<f64> = pieces(&path, &pen, &dash, &EVERYWHERE)
            .iter()
            .map(|piece| length(&flat(piece)))
            .collect();
        // 400 unités de long, un tiret de 12 toutes les 18.
        assert_eq!(lengths.len(), 22);
        assert!(
            lengths.iter().all(|length| (length - 12.0).abs() < 0.05),
            "{lengths:?}"
        );
    }

    #[test]
    fn un_cable_sans_longueur_n_arrete_rien() {
        for points in [
            &[at(5.0, 5.0)][..],
            &[at(5.0, 5.0); 3],
            &[at(0.0, 0.0), at(0.2, 0.0)],
        ] {
            for path in [Path::line(points).unwrap(), Path::smooth(points).unwrap()] {
                for pattern in PATTERNS {
                    for (start, steps) in pieces(
                        &path,
                        &pen(1.0, at(0.0, 0.0), 2.0),
                        &dashing(pattern, 1.0),
                        &EVERYWHERE,
                    ) {
                        assert!(start.x.is_finite() && steps.iter().all(|step| step.end().x.is_finite()));
                    }
                }
            }
        }
    }
}
