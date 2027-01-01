//! Les tirets d'un tracé, morceau par morceau. L'écran et les images dessinent les mêmes.
//!
//! - Sur un segment droit, le motif est accroché au plan, pas au départ du câble : deux câbles superposés ont les mêmes
//!   tirets, quels que soient leur sens et leur longueur.
//! - Un pont et un coin sont pleins, avec une amorce de chaque côté. Un motif fin, lui, continue dans un coin.
//! - Une courbe n'a pas de segment droit : son motif part de son début.
//! - Un câble finit toujours par un plein, qui touche presque l'équipement. Un motif de points finit par un point.
//! - Un reste trop court rejoint ce qu'il touche.
//! - Un câble survolé garde les mêmes morceaux : chacun perd en longueur ce que le trait gagne en épaisseur.

use super::{Leg, Path, Pen, Step, distance};
use crate::{Dashing, Point, Rect};

/// Un point dont le tracé s'écarte de moins que cela, sans lui, n'est pas un coin. En pixels.
const ALIGNED: f64 = 0.25;
/// Une direction plus proche que cela de la verticale est verticale : le reste vient de l'arrondi du calcul.
const UPRIGHT: f64 = 1e-9;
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

    /// Le motif n'a-t-il que des points ? Ses pleins ne sont pas plus longs que larges.
    fn is_dotted(&self, width: f64) -> bool {
        self.lengths[0].max(self.lengths[2]) <= width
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
    Straight(Straight),
    /// Un pont, ou un coin plein. Il part du point, et n'a pas d'étape s'il n'est qu'un angle.
    Solid(Point, Option<Step>),
    /// Un coin que le motif suit.
    Bend(Point, Option<Step>),
}

/// Un segment droit, en pixels.
#[derive(Clone, Copy)]
struct Straight {
    from: Point,
    to: Point,
    /// Ses deux bouts dans le plan. Calé sur les pixels, il tourne un peu à chaque zoom ; eux non.
    plan: (Point, Point),
    /// De combien il passe, au plus, à côté des points oubliés.
    away: f64,
}

impl Straight {
    /// Le même, prolongé jusqu'au bout de `next`, si le point entre les deux ne se voit pas.
    fn join(&self, next: &Self) -> Option<Self> {
        let (x, y) = (next.to.x - self.from.x, next.to.y - self.from.y);
        let (to_x, to_y) = (self.to.x - self.from.x, self.to.y - self.from.y);
        let long = x.hypot(y);
        let along = (to_x * x + to_y * y) / long;
        let away = self.away + (to_x * y - to_y * x).abs() / long;
        // Un demi-tour n'est pas un point aligné.
        (along > 0.0 && along < long && away <= ALIGNED).then_some(Self {
            from: self.from,
            to: next.to,
            plan: (self.plan.0, next.plan.1),
            away,
        })
    }

    /// La direction de sa droite dans le plan, la même quel que soit le sens où on la suit : vers la droite, ou vers le
    /// bas si elle est verticale. Une seule direction est au bord de ce choix, et l'arrondi n'y arrive pas.
    fn way(&self) -> Point {
        let (a, b) = self.plan;
        let long = distance(a, b);
        let (a, b, long) = if long > 0.0 {
            (a, b, long)
        } else {
            (self.from, self.to, distance(self.from, self.to))
        };
        let (x, y) = ((b.x - a.x) / long, (b.y - a.y) / long);
        let ahead = if x.abs() > UPRIGHT { x > 0.0 } else { y > 0.0 };
        if ahead {
            Point::new(x, y)
        } else {
            Point::new(-x, -y)
        }
    }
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
            dotted: dash.is_dotted(pen.width),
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
        self.trace(pen, |step, plan| {
            let from = last.unwrap_or(origin);
            last = Some(step.end());
            match step {
                Step::Line(end) => {
                    if distance(from, end) < 1e-9 {
                        return;
                    }
                    let own = Straight {
                        from,
                        to: end,
                        plan,
                        away: 0.0,
                    };
                    if let Some(Run::Straight(before)) = runs.last_mut() {
                        if let Some(both) = before.join(&own) {
                            *before = both;
                            return;
                        }
                        runs.push(bend(from, None));
                    }
                    runs.push(Run::Straight(own));
                }
                Step::Quad(..) => runs.push(bend(from, Some(step))),
                Step::Cubic(..) | Step::Arc(_) => runs.push(Run::Solid(from, Some(step))),
            }
        });
        // Un coin collé à un pont en porte l'amorce : il est plein aussi, même pour un motif fin. Un coin qui finit le câble
        // l'est comme tout bout.
        for rank in 0..runs.len() {
            let is_end = rank == 0 || rank + 1 == runs.len();
            let solid =
                |rank: Option<usize>| matches!(rank.and_then(|rank| runs.get(rank)), Some(Run::Solid(..)));
            if let Run::Bend(from, step) = runs[rank]
                && (is_end || solid(rank.checked_sub(1)) || solid(Some(rank + 1)))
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
    /// Le motif n'a-t-il que des points ?
    dotted: bool,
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
                Run::Straight(own) => {
                    let before = side(rank.checked_sub(1).and_then(|rank| runs.get(rank)));
                    let after = side(runs.get(rank + 1));
                    self.straight(&own, (before, after), &mut stretch, &mut bent);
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
        own: &Straight,
        (before, after): (Side, Side),
        stretch: &mut Vec<Point>,
        bent: &mut bool,
    ) {
        let (a, b) = (own.from, own.to);
        let length = distance(a, b);
        let at = |t: f64| Point::new(a.x + (b.x - a.x) * t / length, a.y + (b.y - a.y) * t / length);
        let [full, gap, other, last] = self.dash.lengths;
        // Entre deux ponts proches, un bout de motif ne se lirait pas.
        let room = full.max(other) + 2.0 * gap.max(last);
        if before == Side::Solid && after == Side::Solid && length - 2.0 * self.lead < room - SAME {
            self.open(a);
            self.follow(Step::Line(b));
            return;
        }
        let marks = self.marks(own, length);
        // Un bout du câble est plein, comme ce qui touche un pont ou un coin. Seul un coin que le motif suit ne l'est pas.
        let (starts, ends) = (before != Side::Bend, after != Side::Bend);
        let Some((start, end)) = self.feet(&marks, length, (before, after)) else {
            self.open(a);
            self.follow(Step::Line(b));
            return;
        };
        if starts {
            self.open(a);
            self.follow(Step::Line(at(start)));
            self.close();
            stretch.clear();
            stretch.push(at(start));
            // Entre le point du bout et ceux du plan, le vide est trop court ou trop long : il se partage.
            *bent = self.dotted && before == Side::Free;
        }
        // Un motif fin laisse la place d'un vide autour d'un coin.
        let low = start + if starts { self.slit } else { self.slit / 2.0 };
        let high = end - if ends { self.slit } else { self.slit / 2.0 };
        for (from, to) in marks {
            if from < low - SAME || to > high + SAME {
                continue;
            }
            let (first, last) = (at(from), at(to));
            if *bent {
                stretch.push(first);
                self.spread(stretch);
                *bent = false;
            }
            self.line(first, last);
            stretch.clear();
            stretch.push(last);
        }
        if ends {
            let foot = at(end);
            if *bent || (self.dotted && after == Side::Free) {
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

    /// Longueur du plein qui finit le câble. Il se lit seul ; dans un motif de points, c'est un point.
    fn tip(&self) -> f64 {
        if self.dotted {
            self.dash.lengths[0]
        } else {
            self.lead.max(self.dash.least_full())
        }
    }

    /// Où finit le plein du premier bout, et où commence celui du second. Chacun absorbe le tiret qu'il touche presque,
    /// sauf un point : il resterait un trait. `None` : tout est plein.
    fn feet(&self, marks: &[(f64, f64)], length: f64, (before, after): (Side, Side)) -> Option<(f64, f64)> {
        let foot = |side: Side| match side {
            Side::Free => self.tip().min(length),
            Side::Solid => self.lead.min(length),
            Side::Bend => 0.0,
        };
        let (mut start, mut end) = (foot(before), length - foot(after));
        let absorbs = |side: Side| side == Side::Solid || (side == Side::Free && !self.dotted);
        if absorbs(before) {
            for (from, to) in marks {
                if *from < start + self.slit - SAME {
                    start = start.max(*to);
                }
            }
        }
        if absorbs(after) {
            for (from, to) in marks.iter().rev() {
                if *to > end - self.slit + SAME {
                    end = end.min(*from);
                }
            }
        }
        if before == Side::Bend || after == Side::Bend || end - start >= self.slit - SAME {
            return Some((start.min(length), end.max(0.0)));
        }
        // Les deux pleins se touchent presque : au bout du câble, un vide reste en leur milieu, s'il en a la place. Un câble
        // très court n'a que lui pour dire son support.
        let least = match (before, after) {
            (Side::Free, Side::Free) => self.lead,
            (Side::Solid, Side::Solid) => return None,
            _ => self.tip(),
        };
        let [_, gap, _, last] = self.dash.lengths;
        let half = (length - gap.min(last)) / 2.0;
        (half >= least - SAME).then_some((half, length - half))
    }

    /// Les tirets d'un segment, dans l'ordre où on le suit : d'où à où, comptés depuis `a`.
    fn marks(&self, own: &Straight, length: f64) -> Vec<(f64, f64)> {
        let (a, b) = (own.from, own.to);
        let line = own.way();
        let ahead = (b.x - a.x) * line.x + (b.y - a.y) * line.y > 0.0;
        let way = if ahead { 1.0 } else { -1.0 };
        let origin = (a.x + self.offset.x) * line.x + (a.y + self.offset.y) * line.y;
        let seen = clip(a, b, &self.zone.expand(self.period));
        let seen = seen.map(|(enter, leave)| (enter * length, leave * length));
        self.marks_in(origin, way, length, seen.into_iter().collect())
    }

    /// Les tirets d'une longueur. `origin` : sa place dans le motif ; `way` : le sens où il le suit, 1 ou -1. Ils peuvent
    /// dépasser. Il n'y a que ceux des parts vues, et ceux des deux bouts, qui touchent un plein.
    fn marks_in(&self, origin: f64, way: f64, length: f64, mut ranges: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
        let near = 2.0 * self.period + self.lead;
        ranges.extend([(0.0, near), (length - near, length)]);
        ranges.sort_by(|a, b| a.0.total_cmp(&b.0));
        let ahead = way > 0.0;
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
        let course = Course::new(points);
        self.fill(&course, 0.0, course.length());
    }

    /// Le même, sur une part d'une ligne brisée.
    fn fill(&mut self, course: &Course, from: f64, to: f64) {
        let [full, gap, ..] = self.dash.lengths;
        let length = to - from;
        let mut count = ((length - gap) / (full + gap)).round().max(0.0);
        let mut space = (length - count * full) / (count + 1.0);
        if count > 0.0 && space < self.slit - SAME {
            count -= 1.0;
            space = (length - count * full) / (count + 1.0);
        }
        for rank in 0..count as usize {
            let from = from + space + rank as f64 * (full + space);
            self.along(course, from, from + full);
        }
    }

    /// Une courbe : le motif part de son début, et ses deux bouts sont pleins.
    fn curve(&mut self, points: &[Point]) {
        let course = Course::new(points);
        let length = course.length();
        if length <= 0.0 {
            return;
        }
        let zone = self.zone.expand(self.period);
        let seen = points.windows(2).zip(&course.at).filter_map(|(ends, from)| {
            let own = distance(ends[0], ends[1]);
            clip(ends[0], ends[1], &zone).map(|(enter, leave)| (from + enter * own, from + leave * own))
        });
        let marks = self.marks_in(0.0, 1.0, length, seen.collect());
        let Some((start, end)) = self.feet(&marks, length, (Side::Free, Side::Free)) else {
            self.along(&course, 0.0, length);
            return;
        };
        self.along(&course, 0.0, start);
        let mut last = start;
        for (from, to) in marks {
            if from >= start + self.slit - SAME && to <= end - self.slit + SAME {
                self.along(&course, from, to);
                last = to;
            }
        }
        if self.dotted {
            self.fill(&course, last, end);
        }
        self.along(&course, end, length);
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
    use crate::{Stroke, View};

    /// Le motif de chaque support en tirets, et l'épaisseur de son trait.
    const PATTERNS: [([f64; 4], f64); 10] = [
        ([14.0, 3.0, 14.0, 3.0], 3.5),
        ([2.0, 2.0, 10.0, 2.0], 3.5),
        ([1.0, 6.0, 1.0, 6.0], 2.0),
        ([6.0, 4.0, 6.0, 4.0], 2.0),
        ([12.0, 6.0, 12.0, 6.0], 2.5),
        ([16.0, 4.0, 3.0, 4.0], 3.0),
        ([3.0, 3.0, 3.0, 3.0], 1.5),
        ([8.0, 5.0, 8.0, 5.0], 2.0),
        ([1.0, 5.0, 1.0, 5.0], 2.0),
        ([8.0, 7.0, 8.0, 7.0], 3.0),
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

    /// Où commencent et finissent les tirets, dans l'unité du plan, le long de `way` depuis `from`.
    fn along(path: &Path, pen: &Pen, dash: &Dashing, from: Point, way: Point) -> Vec<(f64, f64)> {
        let place = |point: Point| {
            let x = (point.x + pen.offset.x) / pen.scale - from.x;
            let y = (point.y + pen.offset.y) / pen.scale - from.y;
            x * way.x + y * way.y
        };
        let mut ends: Vec<(f64, f64)> = pieces(path, pen, dash, &EVERYWHERE)
            .iter()
            .map(|(start, steps)| (place(*start), place(steps[steps.len() - 1].end())))
            .map(|(a, b)| (a.min(b), a.max(b)))
            .collect();
        ends.sort_by(|a, b| a.0.total_cmp(&b.0));
        ends
    }

    /// Comme l'écran : le décalage est entier.
    fn look(view: &View, stroke: &Stroke) -> (Pen, Option<Dashing>) {
        let pen = view.pen(stroke.width);
        let offset = at(pen.offset.x.round(), pen.offset.y.round());
        (Pen { offset, ..pen }, view.dash(stroke))
    }

    fn stroke((lengths, width): ([f64; 4], f64)) -> Stroke {
        Stroke {
            token: crate::Token::Fiber,
            width,
            dash: Some(lengths),
        }
    }

    #[test]
    fn deux_cables_superposes_au_hasard_ont_les_memes_tirets() {
        let mut dice = Dice(21);
        for round in 0..4_000 {
            // Une direction en nombres entiers : les bouts, arrondis au dixième, restent sur la même droite.
            let (x, y) = match round % 8 {
                0 | 1 => (1.0, -1.0),
                2 => (1.0, 1.0),
                3 => (0.0, 1.0),
                4 => (1.0, 0.0),
                _ => (dice.next(0.0, 12.0).round(), dice.next(-12.0, 12.0).round()),
            };
            let long = f64::hypot(x, y);
            if long == 0.0 {
                continue;
            }
            let tenth = |value: f64| (value * 10.0).round() / 10.0;
            let from = at(
                tenth(dice.next(-4_000.0, 4_000.0)),
                tenth(dice.next(-4_000.0, 4_000.0)),
            );
            let on = |t: f64| at(from.x + x * tenth(t / long), from.y + y * tenth(t / long));
            let mut path = |low: f64, high: f64| {
                let (a, b) = (on(low + dice.next(-600.0, 0.0)), on(high + dice.next(0.0, 600.0)));
                let ends = if dice.next(0.0, 1.0) < 0.5 { [a, b] } else { [b, a] };
                Path::line(&ends).unwrap()
            };
            let (one, two) = (path(0.0, 500.0), path(0.0, 500.0));
            let zoom = [1.0, 0.13, 0.4, 0.83, 1.3, 2.7, 4.0][round % 7];
            let view = View {
                zoom,
                origin: at(from.x - 100.0, from.y + 55.5),
            };
            for pattern in PATTERNS {
                let (pen, Some(dash)) = look(&view, &stroke(pattern)) else {
                    continue;
                };
                // Ceux que les bouts ne touchent pas. Aucun ne tombe juste sur cette limite.
                let edge = 2.0 * dash.period() / zoom + 0.001_234_567;
                let middle = |path| {
                    let mut ends = along(path, &pen, &dash, from, at(x / long, y / long));
                    ends.retain(|(a, b)| *a > edge && *b < 500.0 - edge);
                    ends
                };
                let (one, two) = (middle(&one), middle(&two));
                assert_eq!(one.len(), two.len(), "({x}, {y}) à {zoom}");
                for (a, b) in one.iter().zip(&two) {
                    assert!(
                        (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6,
                        "({x}, {y}) à {zoom} : {a:?} et {b:?}"
                    );
                }
            }
        }
    }

    /// Pendant un zoom, les tirets restent collés au plan. Leur longueur n'y change que de loin, par doublements.
    #[test]
    fn zoomer_ne_fait_pas_glisser_les_tirets() {
        for (from, way) in [
            (at(5_000.0, 5_000.0), at(1.0, 0.0)),
            (at(200.0, -3_000.0), at(0.0, 1.0)),
            (at(5_000.0, 5_000.0), at(0.96, 0.28)),
        ] {
            let path = Path::line(&[from, at(from.x + way.x * 1_500.0, from.y + way.y * 1_500.0)]).unwrap();
            for pattern in PATTERNS {
                let mut before: Option<(f64, Vec<(f64, f64)>)> = None;
                let (mut changes, mut zoom) = (0, 0.04);
                while zoom < 4.0 {
                    let view = View {
                        zoom,
                        origin: at(from.x - 100.0, from.y - 100.0),
                    };
                    let (pen, dash) = look(&view, &stroke(pattern));
                    zoom *= 1.02;
                    let Some(dash) = dash else {
                        before = None;
                        continue;
                    };
                    let period = dash.period() / view.zoom;
                    let now = along(&path, &pen, &dash, from, way);
                    if let Some((last, then)) = before.replace((period, now)) {
                        if (last / period - 1.0).abs() > 1e-9 {
                            assert!((last / period - 2.0).abs() < 1e-9, "{pattern:?} à {zoom}");
                            changes += 1;
                            continue;
                        }
                        let now = &before.as_ref().unwrap().1;
                        for (a, _) in now.iter().filter(|(a, _)| (2.0 * period..1_300.0).contains(a)) {
                            let slip = then.iter().map(|(b, _)| (a - b).abs()).fold(f64::MAX, f64::min);
                            assert!(slip < 0.01, "{pattern:?} à {zoom} : glisse de {slip}");
                        }
                    }
                }
                // Un doublement au plus chaque fois que le zoom double, de 4 % à 67 %.
                assert!(changes <= 5, "{pattern:?} : {changes} changements");
            }
        }
    }

    /// Une courbe part de son début : ses tirets y restent aussi, à ce que ses segments en arrondissent près.
    #[test]
    fn zoomer_ne_fait_pas_glisser_les_tirets_d_une_courbe() {
        let wave = |rank: i32| {
            let x = f64::from(rank) * 8.0;
            at(2_000.0 + x, 300.0 + (x / 130.0).sin() * 90.0)
        };
        let path = Path::smooth(&(0..180).map(wave).collect::<Vec<_>>()).unwrap();
        for pattern in PATTERNS {
            let mut before: Option<(f64, Vec<Point>)> = None;
            let mut zoom = 0.1;
            while zoom < 4.0 {
                let view = View {
                    zoom,
                    origin: at(1_900.0, 100.0),
                };
                zoom *= 1.02;
                let (pen, Some(dash)) = look(&view, &stroke(pattern)) else {
                    before = None;
                    continue;
                };
                let plan = |point: Point| {
                    let (x, y) = (point.x + pen.offset.x, point.y + pen.offset.y);
                    at(x / pen.scale, y / pen.scale)
                };
                let mut now: Vec<Point> = pieces(&path, &pen, &dash, &EVERYWHERE)
                    .iter()
                    .map(|(start, _)| plan(*start))
                    .collect();
                // Sauf au bout, où le dernier tiret finit le câble.
                let end = wave(179);
                now.retain(|start| distance(*start, end) * view.zoom > 2.0 * dash.period());
                assert!(now.len() > 5);
                let period = dash.period() / view.zoom;
                if let Some((last, then)) = before.replace((period, now))
                    && (last / period - 1.0).abs() < 1e-9
                {
                    let now = &before.as_ref().unwrap().1;
                    for (a, b) in now.iter().zip(&then) {
                        let slip = distance(*a, *b) * view.zoom;
                        assert!(slip < 0.5, "{pattern:?} à {zoom} : glisse de {slip} px");
                    }
                }
            }
        }
    }

    /// Un segment droit cale tout le tracé sur les pixels ; le biais qui le suit n'en bouge pas pour autant.
    #[test]
    fn un_biais_apres_un_segment_droit_garde_ses_tirets_en_zoomant() {
        let (from, turn, end) = (at(5_000.0, 5_000.0), at(5_300.0, 5_000.0), at(5_600.0, 5_170.0));
        let path = Path::line(&[from, turn, end]).unwrap();
        let long = distance(turn, end);
        let way = at((end.x - turn.x) / long, (end.y - turn.y) / long);
        for pattern in PATTERNS {
            let places = |zoom| {
                let view = View {
                    zoom,
                    origin: at(4_900.0, 4_900.0),
                };
                let (pen, dash) = look(&view, &stroke(pattern));
                let mut ends = along(&path, &pen, &dash.unwrap(), turn, way);
                ends.retain(|(a, b)| *a > 60.0 && *b < long - 60.0);
                ends
            };
            let still = places(1.0);
            assert!(still.len() > 5);
            for step in 1..60 {
                let moved = places(1.0 + 0.002 * f64::from(step));
                assert_eq!(moved.len(), still.len(), "{pattern:?}");
                for (a, b) in still.iter().zip(&moved) {
                    assert!((a.0 - b.0).abs() < 0.01, "{pattern:?} : {a:?} puis {b:?}");
                }
            }
        }
    }

    /// Un point presque aligné n'est oublié que si cela ne se voit pas.
    #[test]
    fn les_tirets_restent_sur_le_trace() {
        let mut dice = Dice(31);
        let mut paths = vec![
            Path::line(&[at(0.0, 0.0), at(500.0, 1.0), at(1_000.0, 0.0)]).unwrap(),
            Path::line(&[at(0.0, 0.0), at(5_000.0, 20.0), at(10_000.0, 0.0)]).unwrap(),
            // Il tourne si peu à chaque point qu'aucun ne se voit, mais il tourne.
            Path::line(&[0.0; 200].map({
                let mut angle = 0.0_f64;
                let mut last = at(0.0, 0.0);
                move |_| {
                    angle += 0.002;
                    last = at(last.x + 20.0 * angle.cos(), last.y + 20.0 * angle.sin());
                    last
                }
            }))
            .unwrap(),
        ];
        for _ in 0..200 {
            let mut last = at(0.0, 0.0);
            let mut points = vec![last];
            for _ in 0..12 {
                last = at(last.x + dice.next(5.0, 400.0), last.y + dice.next(-1.5, 1.5));
                points.push(last);
            }
            paths.push(Path::line(&points).unwrap());
        }
        for path in &paths {
            for pattern in PATTERNS {
                for zoom in [1.0, 4.0] {
                    let (pen, dash) = look(
                        &View {
                            zoom,
                            origin: at(0.0, 0.0),
                        },
                        &stroke(pattern),
                    );
                    for (start, steps) in pieces(path, &pen, &dash.unwrap(), &EVERYWHERE) {
                        for point in std::iter::once(start).chain(steps.iter().map(|step| step.end())) {
                            let away = path.distance(&pen, point);
                            assert!(away <= 0.25 + 1e-6, "{pattern:?} à {zoom} : à {away} px");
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
        // 400 unités de long, un tiret de 12 toutes les 18. Le dernier, à 378, va jusqu'au bout.
        assert_eq!(lengths.len(), 22);
        assert!(
            lengths[..21].iter().all(|length| (length - 12.0).abs() < 0.05),
            "{lengths:?}"
        );
        assert!((lengths[21] - 22.0).abs() < 0.1, "{lengths:?}");
    }

    /// Les bouts du tracé, dessinés.
    fn tips(path: &Path, pen: &Pen) -> [Point; 2] {
        let mut end = path.start();
        let start = path.draw(pen, |step| end = step.end());
        [start, end]
    }

    /// Les morceaux d'un tracé, et les vides entre eux, mesurés en ligne droite.
    fn full_and_empty(pieces: &[Piece]) -> (Vec<f64>, Vec<f64>) {
        let flats: Vec<_> = pieces.iter().map(flat).collect();
        let gaps = flats
            .windows(2)
            .map(|pair| distance(pair[0][pair[0].len() - 1], pair[1][0]))
            .collect();
        (flats.iter().map(|points| length(points)).collect(), gaps)
    }

    /// Droit, à angle ou en courbe, dans tous les sens : le tracé dessiné va d'un bout à l'autre, comme un câble plein.
    #[test]
    fn chaque_bout_est_plein() {
        let mut dice = Dice(41);
        for round in 0..600 {
            let (x, y) = (dice.next(-400.0, 400.0), dice.next(-400.0, 400.0));
            let path = match round % 4 {
                0 => winding(&mut dice),
                1 => Path::smooth(&[at(0.0, 0.0), at(x, y / 2.0), at(x * 1.5, y)]).unwrap(),
                2 => Path::line(&[at(0.3, 0.0), at(x, 0.0)]).unwrap(),
                _ => Path::line(&[at(0.0, 0.7), at(x, y)]).unwrap(),
            };
            for pattern in PATTERNS {
                for scale in [0.77, 1.0, 2.0, 4.0] {
                    let (dash, pen) = (dashing(pattern, scale), pen(scale, at(11.0, -7.0), pattern.1));
                    let pieces = pieces(&path, &pen, &dash, &EVERYWHERE);
                    let [start, end] = tips(&path, &pen);
                    let last = &pieces[pieces.len() - 1].1;
                    assert!(distance(pieces[0].0, start) < 1e-6, "{pattern:?} à {scale}");
                    assert!(
                        distance(last[last.len() - 1].end(), end) < 1e-6,
                        "{pattern:?} à {scale}"
                    );
                }
            }
        }
    }

    /// Le plein d'un bout reste de la taille d'un tiret, et le vide qui le suit de celle d'un vide.
    #[test]
    fn un_bout_ressemble_au_motif() {
        for pattern in PATTERNS {
            let (dash, own) = (dashing(pattern, 1.0), pen(1.0, at(0.0, 0.0), pattern.1));
            let [full, gap, other, last] = dash.lengths;
            let slit = dash.least_gap(own.width);
            for step in 0..400 {
                let (from, to) = (
                    at(0.1 * f64::from(step), 0.0),
                    at(300.0 + 0.13 * f64::from(step), 0.0),
                );
                for path in [
                    Path::line(&[from, to]).unwrap(),
                    Path::smooth(&[from, at(180.0, 1.0), to]).unwrap(),
                ] {
                    let (fulls, gaps) = full_and_empty(&pieces(&path, &own, &dash, &EVERYWHERE));
                    let (most, wide) = if dash.is_dotted(own.width) {
                        // Un point reste un point ; ses voisins se partagent un vide de deux points au plus.
                        (full, gap + (full + gap) / 2.0)
                    } else {
                        let tip = own.width.max(dash.least_full());
                        (tip + slit + full.max(other), gap.max(last))
                    };
                    for own in [fulls[0], fulls[fulls.len() - 1]] {
                        let least = dash.least_full();
                        assert!(own >= least - 1e-6 && own <= most + 1e-6, "{pattern:?} : {own}");
                    }
                    for own in [gaps[0], gaps[gaps.len() - 1]] {
                        assert!(own >= slit - 1e-2 && own <= wide + 1e-2, "{pattern:?} : {own}");
                    }
                }
            }
        }
    }

    /// Deux équipements presque collés : le câble se voit, et un vide au moins dit qu'il n'est pas continu.
    #[test]
    fn un_cable_tres_court_garde_un_vide() {
        for pattern in PATTERNS {
            for scale in [1.0, 2.0] {
                let (dash, pen) = (dashing(pattern, scale), pen(scale, at(0.0, 0.0), pattern.1));
                let gap = dash.lengths[1].min(dash.lengths[3]);
                for step in 1..400 {
                    let long = 0.2 * f64::from(step);
                    for shift in [0.0, 3.1, 7.7, 12.9] {
                        let (from, to) = (at(shift, 0.0), at(shift + long, 0.0));
                        for path in [
                            Path::line(&[from, to]).unwrap(),
                            Path::smooth(&[from, at(shift + long / 2.0, 0.0), to]).unwrap(),
                        ] {
                            let drawn = distance(tips(&path, &pen)[0], tips(&path, &pen)[1]);
                            if drawn == 0.0 {
                                continue;
                            }
                            let (fulls, gaps) = full_and_empty(&pieces(&path, &pen, &dash, &EVERYWHERE));
                            let all: f64 = fulls.iter().chain(&gaps).sum();
                            assert!((all - drawn).abs() < 1e-6, "{pattern:?} : {all} sur {drawn}");
                            if drawn >= 2.0 * pen.width + gap {
                                assert!(!gaps.is_empty(), "{pattern:?} : {drawn} d'un seul trait");
                            }
                            let least = dash.least_gap(pen.width);
                            assert!(
                                gaps.iter().all(|own| *own >= least - 1e-6),
                                "{pattern:?} : {gaps:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    /// Un équipement tiré le long de son câble : seuls les tirets du bout changent, et chacun une fois par motif.
    #[test]
    fn deplacer_un_bout_ne_bouge_pas_les_autres_tirets() {
        for pattern in PATTERNS {
            let (dash, pen) = (dashing(pattern, 1.0), pen(1.0, at(0.0, 0.0), pattern.1));
            let shown = |long: f64| {
                let path = Path::line(&[at(0.0, 0.0), at(long, 0.0)]).unwrap();
                along(&path, &pen, &dash, at(0.0, 0.0), at(1.0, 0.0))
            };
            let (from, steps) = (300.0, 20 * dash.period() as usize);
            let still = shown(from);
            let mut changes = 0;
            let mut before = still.len();
            for step in 0..steps {
                let now = shown(from + 0.5 * step as f64);
                changes += usize::from(now.len() != before);
                before = now.len();
                let far = |all: &[(f64, f64)]| -> Vec<(f64, f64)> {
                    let edge = from - 2.0 * dash.period();
                    all.iter().filter(|(_, end)| *end < edge).copied().collect()
                };
                let (still, now) = (far(&still), far(&now));
                assert_eq!(still.len(), now.len(), "{pattern:?}");
                for (a, b) in still.iter().zip(&now) {
                    assert!(
                        (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6,
                        "{pattern:?}"
                    );
                }
            }
            // Dix motifs, deux tirets chacun : chaque tiret apparaît une fois.
            assert!(changes <= 21, "{pattern:?} : {changes} changements");
        }
    }

    /// Un coin sans droite avant lui, ou après, finit le câble : il est plein, même pour un motif fin.
    #[test]
    fn un_coin_au_bout_est_plein() {
        let mut path = Path::new(at(0.0, 0.0));
        path.corner(at(0.0, 0.0), at(8.0, 0.0), at(8.0, 8.0));
        path.line_to(at(8.0, 100.0));
        path.corner(at(8.0, 100.0), at(8.0, 108.0), at(16.0, 108.0));
        for pattern in PATTERNS {
            let (dash, pen) = (dashing(pattern, 2.0), pen(2.0, at(0.0, 0.0), pattern.1));
            let pieces = pieces(&path, &pen, &dash, &EVERYWHERE);
            let [start, end] = tips(&path, &pen);
            let last = &pieces[pieces.len() - 1].1;
            assert!(distance(pieces[0].0, start) < 1e-6, "{pattern:?}");
            assert!(distance(last[last.len() - 1].end(), end) < 1e-6, "{pattern:?}");
        }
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
