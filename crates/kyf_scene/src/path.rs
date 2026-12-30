//! Un tracé : des segments, des coins arrondis, des ponts et des courbes.
//!
//! Il est gardé en entier, dans l'unité du plan. [`Path::draw`] le pose sur les pixels d'un écran ou d'une image :
//! c'est là que se décide ce qui se voit encore, et les deux suivent donc la même règle.

use crate::{Point, Rect};

mod dashes;

/// Écart permis entre une courbe et les segments qui la remplacent, en pixels.
const TOLERANCE: f64 = 0.15;
/// Ce qu'un coin arrondi doit retirer à l'angle droit pour se voir, en pixels.
const MIN_CORNER: f64 = 0.35;
/// Le plus petit rayon d'un pont qui se voit, en pixels.
const MIN_BRIDGE: f64 = 1.5;
/// De loin, une courbe saute les points plus proches que cela, en pixels.
const MIN_STEP: f64 = 2.0;
/// Cosinus de l'angle au-delà duquel un point d'une courbe est un vrai coin, à ne pas adoucir.
const SHARP: f64 = 0.94;
/// Un segment plus droit que cela est horizontal ou vertical, dans l'unité du plan.
const FLAT: f64 = 0.5;

/// Une étape gardée, depuis le point où s'arrête la précédente.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Leg {
    /// Tout droit jusqu'à ce point.
    Line(Point),
    /// Tout droit jusqu'à `start`, puis un coin arrondi.
    Corner {
        /// Où l'arrondi commence.
        start: Point,
        /// Le sommet de l'angle droit, qui n'est pas atteint.
        corner: Point,
        /// Où l'arrondi finit.
        end: Point,
    },
    /// Un pont sur le segment qui suit.
    Bridge {
        /// Le croisement enjambé.
        center: Point,
        /// Le rayon du demi-cercle.
        radius: f64,
    },
    /// Une courbe tirée par deux points.
    Curve {
        /// Le point qui la tire au départ.
        from: Point,
        /// Celui qui la tire à l'arrivée.
        to: Point,
        /// Où elle finit.
        end: Point,
    },
}

/// Une étape à dessiner, en pixels, depuis le point où s'arrête la précédente.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// Tout droit jusqu'à ce point.
    Line(Point),
    /// Une courbe tirée par un point : Bézier quadratique.
    Quad(Point, Point),
    /// Une courbe tirée par deux points : Bézier cubique.
    Cubic(Point, Point, Point),
    /// Un demi-cercle qui passe par le haut, jusqu'à ce point.
    Arc(Point),
}

/// Comment un trait se pose sur les pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pen {
    /// Pixels par unité du plan.
    pub scale: f64,
    /// Coin de l'image, en pixels.
    pub offset: Point,
    /// Épaisseur du trait, en pixels.
    pub width: f64,
    /// Ce que le survol ajoute à cette épaisseur, en pixels ; 0 dans une image. Le tracé et les tirets restent où ils
    /// sont : un câble qui s'épaissit ne bouge pas.
    pub extra: f64,
}

impl Pen {
    /// La place d'un point. `sharp` : au milieu d'un pixel ou entre deux, selon l'épaisseur, pour qu'un trait droit
    /// soit net et non gris sur deux pixels.
    fn place(&self, point: Point, sharp: bool) -> Point {
        let (x, y) = (
            point.x * self.scale - self.offset.x,
            point.y * self.scale - self.offset.y,
        );
        if !sharp {
            return Point::new(x, y);
        }
        let shift = if self.width.max(1.0) % 2.0 < 1.0 { 0.0 } else { 0.5 };
        // Un demi va toujours du même côté : deux tracés décalés d'un pixel entier se calent pareil.
        let snap = |value: f64| (value - shift + 0.5).floor() + shift;
        Point::new(snap(x), snap(y))
    }
}

/// Un tracé ouvert.
#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    start: Point,
    legs: Vec<Leg>,
    /// Vrai s'il a un segment horizontal ou vertical : ses points se calent sur les pixels.
    square: bool,
}

impl Path {
    /// Un tracé qui commence là, encore vide.
    pub fn new(start: Point) -> Self {
        Self {
            start,
            legs: Vec::new(),
            square: false,
        }
    }

    /// Une ligne brisée. `None` sans aucun point.
    pub fn line(points: &[Point]) -> Option<Self> {
        let (start, rest) = points.split_first()?;
        let mut path = Self::new(*start);
        path.legs.reserve_exact(rest.len());
        for point in rest {
            path.line_to(*point);
        }
        Some(path)
    }

    /// Une courbe lisse par tous les points. `None` sans aucun point.
    ///
    /// Les points d'un câble courbe sont assez serrés à 100 % ; agrandis, leurs segments se verraient.
    pub fn smooth(points: &[Point]) -> Option<Self> {
        let mut path = Self::new(*points.first()?);
        path.legs.reserve_exact(points.len());
        let direction = |a: Point, b: Point| {
            let length = distance(a, b);
            (length > 0.0).then(|| Point::new((b.x - a.x) / length, (b.y - a.y) / length))
        };
        // La direction de la courbe en un point est celle de ses deux voisins, sauf à un coin.
        let along = |own: Option<Point>, before: Option<&Point>, after: Option<&Point>| {
            let own = own?;
            let smooth = before
                .zip(after)
                .and_then(|(before, after)| direction(*before, *after));
            Some(
                smooth
                    .filter(|way| way.x * own.x + way.y * own.y > SHARP)
                    .unwrap_or(own),
            )
        };
        for (rank, ends) in points.windows(2).enumerate() {
            let &[a, b] = ends else { continue };
            let own = direction(a, b);
            let before = rank.checked_sub(1).and_then(|rank| points.get(rank));
            let leaving = along(own, before, Some(&b));
            let arriving = along(own, Some(&a), points.get(rank + 2));
            path.legs.push(match leaving.zip(arriving) {
                Some((leaving, arriving)) => {
                    let third = distance(a, b) / 3.0;
                    Leg::Curve {
                        from: Point::new(a.x + leaving.x * third, a.y + leaving.y * third),
                        to: Point::new(b.x - arriving.x * third, b.y - arriving.y * third),
                        end: b,
                    }
                }
                None => Leg::Line(b),
            });
        }
        Some(path)
    }

    /// Continue tout droit.
    pub fn line_to(&mut self, end: Point) {
        let from = self.legs.iter().rev().find_map(Leg::end).unwrap_or(self.start);
        self.square |= is_square(from, end);
        self.legs.push(Leg::Line(end));
    }

    /// Continue tout droit vers `corner`, qu'une courbe de `start` à `end` arrondit. Une autre étape doit suivre.
    pub fn corner(&mut self, start: Point, corner: Point, end: Point) {
        self.square |= is_square(start, corner) || is_square(corner, end);
        self.legs.push(Leg::Corner { start, corner, end });
    }

    /// Pose un pont sur le segment horizontal qui suit, dans l'ordre où on les rencontre.
    pub fn bridge(&mut self, center: Point, radius: f64) {
        self.legs.push(Leg::Bridge { center, radius });
    }

    /// Le premier point.
    pub fn start(&self) -> Point {
        self.start
    }

    /// Ses étapes, dans l'unité du plan.
    pub fn legs(&self) -> &[Leg] {
        &self.legs
    }

    /// Les points où le tracé tourne, coins à angle droit et ponts mis à part, du premier au dernier.
    pub fn points(&self) -> impl Iterator<Item = Point> {
        std::iter::once(self.start).chain(self.legs.iter().filter_map(Leg::summit))
    }

    /// Les segments entre ces points.
    pub fn segments(&self) -> impl Iterator<Item = (Point, Point)> {
        self.points().zip(self.points().skip(1))
    }

    /// Nombre de ponts.
    pub fn bridges(&self) -> usize {
        self.legs
            .iter()
            .filter(|leg| matches!(leg, Leg::Bridge { .. }))
            .count()
    }

    /// Place occupée, sans l'épaisseur du trait.
    pub fn bounds(&self) -> Rect {
        let mut all = Rect::from_points(self.start, self.start);
        let mut add = |point: Point| all = all.union(&Rect::from_points(point, point));
        for leg in &self.legs {
            match *leg {
                Leg::Line(end) => add(end),
                Leg::Corner { corner, end, .. } => {
                    add(corner);
                    add(end);
                }
                Leg::Bridge { center, radius } => add(Point::new(center.x, center.y - radius)),
                Leg::Curve { from, to, end } => {
                    add(from);
                    add(to);
                    add(end);
                }
            }
        }
        all
    }

    /// La distance d'un point au milieu du trait dessiné, coins, courbes et ponts compris, en pixels.
    pub fn distance(&self, pen: &Pen, point: Point) -> f64 {
        let mut last: Option<Point> = None;
        let mut nearest = f64::INFINITY;
        let origin = pen.place(self.start, self.square);
        self.draw(pen, |step| {
            let mut from = last.unwrap_or(origin);
            step.flatten(from, |end| {
                nearest = nearest.min(to_segment(point, from, end));
                from = end;
            });
            last = Some(step.end());
        });
        nearest
    }

    /// Pose le tracé sur les pixels et rend son premier point. `emit` reçoit la suite, étape par étape, sans ce qui
    /// ne se verrait pas à cette taille.
    pub fn draw(&self, pen: &Pen, mut emit: impl FnMut(Step)) -> Point {
        self.trace(pen, |step, _| emit(step))
    }

    /// Comme [`Path::draw`], avec le segment du plan que suit chaque étape : lui n'est pas calé sur les pixels.
    fn trace(&self, pen: &Pen, mut emit: impl FnMut(Step, (Point, Point))) -> Point {
        let place = |point| pen.place(point, self.square);
        let start = place(self.start);
        // La fin de l'étape précédente, et le dernier point rendu : de loin, une courbe en saute.
        let mut before = start;
        let mut last = start;
        // Le dernier sommet, et le suivant s'il est déjà cherché : tous les ponts d'un segment ont le même.
        let mut from = self.start;
        let mut next = None;
        for (rank, leg) in self.legs.iter().enumerate() {
            match *leg {
                Leg::Line(end) => {
                    last = place(end);
                    before = last;
                    emit(Step::Line(last), (from, end));
                    from = end;
                }
                Leg::Corner { start, corner, end } => {
                    let along = (from, corner);
                    let cut = pull(start, corner, end) / 4.0 * pen.scale;
                    if cut >= MIN_CORNER {
                        last = place(end);
                        emit(Step::Line(place(start)), along);
                        emit(Step::Quad(place(corner), last), along);
                    } else {
                        last = place(corner);
                        emit(Step::Line(last), along);
                    }
                    from = corner;
                }
                Leg::Bridge { center, radius } => {
                    if radius * pen.scale >= MIN_BRIDGE {
                        let to = *next.get_or_insert_with(|| {
                            let mut after = self.legs.iter().skip(rank);
                            after.find_map(Leg::summit).unwrap_or(center)
                        });
                        let center = place(center);
                        // Le sens du segment : un pont ne se pose que sur un segment horizontal.
                        let side = (radius * pen.scale).copysign(center.x - last.x);
                        last = Point::new(center.x + side, center.y);
                        emit(Step::Line(Point::new(center.x - side, center.y)), (from, to));
                        emit(Step::Arc(last), (from, to));
                    }
                    continue;
                }
                Leg::Curve {
                    from: leaving,
                    to: arriving,
                    end: summit,
                } => {
                    let [leaving, arriving, end] = [leaving, arriving, summit].map(place);
                    let bulge = 0.75 * pull(before, leaving, arriving).max(pull(leaving, arriving, end));
                    before = end;
                    let along = (std::mem::replace(&mut from, summit), summit);
                    if bulge < TOLERANCE {
                        if rank + 1 < self.legs.len() && distance(last, end) < MIN_STEP {
                            continue;
                        }
                        emit(Step::Line(end), along);
                    } else {
                        emit(Step::Cubic(leaving, arriving, end), along);
                    }
                    last = end;
                }
            }
            next = None;
        }
        start
    }
}

impl Leg {
    fn end(&self) -> Option<Point> {
        match self {
            Self::Line(end) | Self::Corner { end, .. } | Self::Curve { end, .. } => Some(*end),
            Self::Bridge { .. } => None,
        }
    }

    /// Le sommet où elle mène : celui d'un coin, même s'il n'est pas atteint.
    fn summit(&self) -> Option<Point> {
        match self {
            Self::Line(end) | Self::Curve { end, .. } => Some(*end),
            Self::Corner { corner, .. } => Some(*corner),
            Self::Bridge { .. } => None,
        }
    }
}

impl Step {
    /// Où l'étape finit.
    pub fn end(self) -> Point {
        match self {
            Self::Line(end) | Self::Quad(_, end) | Self::Cubic(_, _, end) | Self::Arc(end) => end,
        }
    }

    /// Remplace l'étape par des segments, assez courts pour paraître lisses. `from` : la fin de l'étape précédente.
    pub fn flatten(self, from: Point, emit: impl FnMut(Point)) {
        self.flatten_within(from, TOLERANCE, emit);
    }

    /// Comme [`Step::flatten`], à cet écart près.
    pub fn flatten_within(self, from: Point, within: f64, mut emit: impl FnMut(Point)) {
        let mut sample = |count: f64, end: Point, at: &dyn Fn(f64) -> Point| {
            // Une borne : aucune courbe d'un plan n'a besoin de plus.
            let count = count.ceil().clamp(1.0, 64.0);
            for rank in 1..count as usize {
                emit(at(rank as f64 / count));
            }
            emit(end);
        };
        match self {
            Self::Line(end) => emit(end),
            Self::Quad(corner, end) => {
                let count = (pull(from, corner, end) / (4.0 * within)).sqrt();
                sample(count, end, &|t| {
                    let u = 1.0 - t;
                    blend([(from, u * u), (corner, 2.0 * u * t), (end, t * t)])
                });
            }
            Self::Cubic(first, second, end) => {
                let most = pull(from, first, second).max(pull(first, second, end));
                sample((0.75 * most / within).sqrt(), end, &|t| {
                    let u = 1.0 - t;
                    blend([
                        (from, u * u * u),
                        (first, 3.0 * u * u * t),
                        (second, 3.0 * u * t * t),
                        (end, t * t * t),
                    ])
                });
            }
            Self::Arc(end) => {
                let center = Point::new((from.x + end.x) / 2.0, from.y);
                let radius = (end.x - from.x) / 2.0;
                let count = std::f64::consts::PI / chord(radius.abs(), within);
                sample(count, end, &|t| {
                    let angle = std::f64::consts::PI * (1.0 - t);
                    Point::new(
                        center.x + radius * angle.cos(),
                        center.y - radius.abs() * angle.sin(),
                    )
                });
            }
        }
    }
}

/// Une ellipse posée en travers d'un câble : elle dit que ses traits forment un agrégat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ellipse {
    /// Son centre.
    pub center: Point,
    /// Demi-axe le long de `angle`, puis l'autre.
    pub radii: (f64, f64),
    /// Direction du premier demi-axe, en degrés, vers la droite puis vers le bas.
    pub angle: f64,
}

impl Ellipse {
    /// Le plus petit second demi-axe qui se voit, en pixels.
    pub const MIN: f64 = 1.5;

    /// La même, en pixels.
    pub fn on_pixels(&self, scale: f64, offset: Point) -> Self {
        Self {
            center: Point::new(self.center.x * scale - offset.x, self.center.y * scale - offset.y),
            radii: (self.radii.0 * scale, self.radii.1 * scale),
            angle: self.angle,
        }
    }

    /// Un carré qui la contient dans tous les sens.
    pub fn bounds(&self) -> Rect {
        Rect::square(self.center, 2.0 * self.radii.0.max(self.radii.1))
    }

    /// Des points sur son contour, assez serrés pour paraître lisses. Elle doit déjà être en pixels.
    pub fn outline(&self) -> impl Iterator<Item = Point> {
        let turn = std::f64::consts::TAU;
        let count = (turn / chord(self.radii.0.max(self.radii.1), TOLERANCE))
            .ceil()
            .clamp(8.0, 128.0);
        let (sin, cos) = self.angle.to_radians().sin_cos();
        let Self { center, radii, .. } = *self;
        (0..count as usize).map(move |rank| {
            let place = turn * rank as f64 / count;
            let (x, y) = (radii.0 * place.cos(), radii.1 * place.sin());
            Point::new(center.x + x * cos - y * sin, center.y + x * sin + y * cos)
        })
    }

    /// La distance d'un point à son contour, en pixels. Elle doit déjà être en pixels.
    pub fn distance(&self, point: Point) -> f64 {
        let points: Vec<Point> = self.outline().collect();
        let next = points.iter().cycle().skip(1);
        points
            .iter()
            .zip(next)
            .map(|(a, b)| to_segment(point, *a, *b))
            .fold(f64::INFINITY, f64::min)
    }

    /// Vrai si le point est dedans. Elle doit déjà être en pixels.
    pub fn contains(&self, point: Point) -> bool {
        let (sin, cos) = self.angle.to_radians().sin_cos();
        let (x, y) = (point.x - self.center.x, point.y - self.center.y);
        let along = (x * cos + y * sin) / self.radii.0;
        let across = (y * cos - x * sin) / self.radii.1;
        along.hypot(across) <= 1.0
    }
}

/// L'angle d'une corde qui s'écarte juste de cela d'un cercle de ce rayon.
fn chord(radius: f64, within: f64) -> f64 {
    2.0 * (1.0 - within / radius.max(2.0 * within)).acos()
}

fn is_square(a: Point, b: Point) -> bool {
    a != b && ((a.x - b.x).abs() < FLAT || (a.y - b.y).abs() < FLAT)
}

fn distance(a: Point, b: Point) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// La distance d'un point à un segment.
fn to_segment(point: Point, a: Point, b: Point) -> f64 {
    let along = Point::new(b.x - a.x, b.y - a.y);
    let square = along.x * along.x + along.y * along.y;
    let share = if square > 0.0 {
        (((point.x - a.x) * along.x + (point.y - a.y) * along.y) / square).clamp(0.0, 1.0)
    } else {
        0.0
    };
    distance(point, Point::new(a.x + along.x * share, a.y + along.y * share))
}

/// À quel point `middle` tire la courbe hors de la droite de `a` à `b`.
fn pull(a: Point, middle: Point, b: Point) -> f64 {
    (a.x - 2.0 * middle.x + b.x).hypot(a.y - 2.0 * middle.y + b.y)
}

fn blend<const N: usize>(shares: [(Point, f64); N]) -> Point {
    shares.into_iter().fold(Point::default(), |sum, (point, share)| {
        Point::new(sum.x + point.x * share, sum.y + point.y * share)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn at(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn pen(scale: f64, width: f64) -> Pen {
        Pen {
            scale,
            offset: Point::default(),
            width,
            extra: 0.0,
        }
    }

    /// De (0, 0) à (100, 100) par un coin, avec un pont.
    fn elbow() -> Path {
        let mut path = Path::new(at(0.0, 0.0));
        path.bridge(at(40.0, 0.0), 6.0);
        path.corner(at(92.0, 0.0), at(100.0, 0.0), at(100.0, 8.0));
        path.line_to(at(100.0, 100.0));
        path
    }

    #[test]
    fn la_distance_suit_le_trait_dessine() {
        let mut path = Path::new(at(0.0, 0.0));
        path.bridge(at(40.0, 0.0), 6.0);
        path.corner(at(92.0, 0.0), at(100.0, 0.0), at(100.0, 8.0));
        path.line_to(at(100.0, 100.0));
        let gap = |x, y| path.distance(&pen(1.0, 2.0), at(x, y));
        assert!((gap(20.0, 5.0) - 5.0).abs() < 1e-9);
        assert!((gap(103.0, 60.0) - 3.0).abs() < 1e-9);
        // Le haut du pont, puis son milieu, que le trait contourne.
        assert!(gap(40.0, -6.0) < 0.2);
        assert!(gap(40.0, 0.0) > 5.0);
        // L'angle droit est arrondi : son sommet est hors du trait.
        assert!((1.5..4.0).contains(&gap(100.0, 0.0)));
        assert!((gap(-3.0, -4.0) - 5.0).abs() < 1e-9);
        // Un tracé qui bouge avec la vue garde ses distances.
        let moved = Pen {
            offset: at(-30.0, 12.0),
            ..pen(1.0, 2.0)
        };
        assert!((path.distance(&moved, at(50.0, -7.0)) - 5.0).abs() < 1e-9);
    }

    #[test]
    fn une_ellipse_a_un_dedans_et_un_bord() {
        let ellipse = Ellipse {
            center: at(50.0, 50.0),
            radii: (20.0, 5.0),
            angle: 90.0,
        };
        assert!(ellipse.contains(at(50.0, 68.0)) && !ellipse.contains(at(57.0, 50.0)));
        assert!(ellipse.distance(at(50.0, 70.0)) < 0.2);
        assert!((ellipse.distance(at(60.0, 50.0)) - 5.0).abs() < 0.2);
    }

    fn steps(path: &Path, pen: &Pen) -> Vec<Step> {
        let mut steps = Vec::new();
        path.draw(pen, |step| steps.push(step));
        steps
    }

    /// Les points d'un tracé mis à plat.
    fn flat(path: &Path, pen: &Pen) -> Vec<Point> {
        let steps = steps(path, pen);
        let mut points = vec![path.draw(pen, |_| {})];
        for step in steps {
            step.flatten(*points.last().unwrap(), |point| points.push(point));
        }
        points
    }

    #[test]
    fn de_pres_tout_se_voit_et_de_loin_il_ne_reste_que_les_segments() {
        let near = steps(&elbow(), &pen(1.0, 2.0));
        assert_eq!(
            near,
            [
                Step::Line(at(34.0, 0.0)),
                Step::Arc(at(46.0, 0.0)),
                Step::Line(at(92.0, 0.0)),
                Step::Quad(at(100.0, 0.0), at(100.0, 8.0)),
                Step::Line(at(100.0, 100.0)),
            ]
        );
        let far = steps(&elbow(), &pen(0.1, 1.0));
        assert_eq!(far, [Step::Line(at(10.5, 0.5)), Step::Line(at(10.5, 10.5))]);
    }

    #[test]
    fn un_pont_passe_toujours_par_le_haut() {
        for (from, to) in [(0.0, 80.0), (80.0, 0.0)] {
            let mut path = Path::new(at(from, 0.0));
            path.bridge(at(40.0, 0.0), 6.0);
            path.line_to(at(to, 0.0));
            let points = flat(&path, &pen(4.0, 8.0));
            let top = points.iter().map(|point| point.y).fold(0.0, f64::min);
            assert!((-24.0..-23.0).contains(&top), "{top}");
            assert!(points.iter().all(|point| point.y <= 1e-9));
            // Les points avancent toujours dans le même sens.
            assert!(
                points
                    .windows(2)
                    .all(|pair| (pair[1].x - pair[0].x) * (to - from) > 0.0)
            );
            assert_eq!(path.bounds().min.y, -6.0);
        }
    }

    #[test]
    fn a_400_pour_cent_les_courbes_restent_a_moins_d_un_quart_de_pixel() {
        let circle: Vec<Point> = (0..=12)
            .map(|rank| {
                let angle = f64::from(rank) * 0.1;
                at(300.0 * angle.cos(), 300.0 * angle.sin())
            })
            .collect();
        let path = Path::smooth(&circle).unwrap();
        let points = flat(&path, &pen(4.0, 8.0));
        assert!(points.len() > 30);
        // Entre deux points aussi : c'est là qu'une ligne brisée s'écarte le plus. Les deux bouts sont plus libres.
        for pair in points.windows(2).skip(8).take(points.len() - 17) {
            let middle = at((pair[0].x + pair[1].x) / 2.0, (pair[0].y + pair[1].y) / 2.0);
            assert!((middle.x.hypot(middle.y) - 1200.0).abs() < 0.25, "{middle:?}");
        }
        // De loin, il en reste peu.
        assert!(flat(&path, &pen(0.03, 1.0)).len() < 8);
        let ends = flat(&path, &pen(0.03, 1.0));
        assert!(
            distance(
                *ends.last().unwrap(),
                at(circle[12].x * 0.03, circle[12].y * 0.03)
            ) < 1e-9
        );
    }

    #[test]
    fn un_trait_droit_tombe_au_milieu_des_pixels() {
        let path = Path::line(&[at(0.3, 10.2), at(90.7, 10.2)]).unwrap();
        for (width, part) in [(1.0, 0.5), (1.6, 0.5), (2.0, 0.0), (3.5, 0.5), (4.0, 0.0)] {
            let start = path.draw(&pen(1.37, width), |_| {});
            assert_eq!(start.y.rem_euclid(1.0), part, "épaisseur {width}");
        }
        // Un trait en biais n'est pas déplacé.
        let slant = Path::line(&[at(0.3, 0.3), at(90.0, 40.0)]).unwrap();
        assert_eq!(slant.draw(&pen(1.0, 1.0), |_| {}), at(0.3, 0.3));
    }

    #[test]
    fn des_points_confondus_ne_donnent_aucun_nombre_illisible() {
        let same = [at(5.0, 5.0); 4];
        for path in [Path::line(&same).unwrap(), Path::smooth(&same).unwrap()] {
            for point in flat(&path, &pen(4.0, 1.0)) {
                assert!(point.x.is_finite() && point.y.is_finite());
            }
        }
        assert!(Path::line(&[]).is_none() && Path::smooth(&[]).is_none());
    }

    #[test]
    fn une_ellipse_tourne_avec_son_cable() {
        let ellipse = Ellipse {
            center: at(100.0, 50.0),
            radii: (20.0, 5.0),
            angle: 90.0,
        };
        let points: Vec<Point> = ellipse.outline().collect();
        let reach = |read: fn(&Point) -> f64| points.iter().map(read).fold(f64::MIN, f64::max);
        assert!((reach(|point| point.y) - 70.0).abs() < 0.2);
        assert!((reach(|point| point.x) - 105.0).abs() < 0.2);
        assert!(points.iter().all(|point| ellipse.bounds().contains(*point)));
    }
}
