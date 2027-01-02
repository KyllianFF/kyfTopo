//! Une relation : un arc fin, en tirets courts, d'un équipement à l'autre. Ce n'est pas un câble, et rien ne doit le laisser croire.
//!
//! Il tient au plan, mais son trait, ses tirets et sa flèche gardent leur taille à l'écran. De loin il en dit moins : plus de mot, puis
//! plus de flèche. L'écran, les images et le clic lisent la même règle, [`View::relation`].

use crate::label::Label;
use crate::{NAMES_FROM, Point, Rect, Token, View};
use std::sync::Arc;

/// Zoom à partir duquel son mot s'écrit.
pub const WORDS_FROM: f64 = 0.55;
/// Zoom à partir duquel sa flèche se dessine.
pub const ARROWS_FROM: f64 = NAMES_FROM;
/// Longueur d'un tiret, puis d'un vide, en pixels d'écran.
pub const DASH: (f64, f64) = (4.0, 4.0);
/// Les zooms où la place des noms autour de ses bouts est regardée : de plus près, ils ne font que rétrécir.
pub const STEPS: [f64; 5] = [NAMES_FROM, 0.47, 0.64, 0.85, 1.22];
/// Longueur de chaque trait de la flèche.
const WING: f64 = 9.0;
/// Le cosinus et le sinus de l'angle entre la flèche et chacun de ses traits.
const OPEN: (f64, f64) = (-0.857, 0.515);
/// Plus court que cela à l'écran, l'arc n'a pas de flèche : elle le cacherait.
const LEAST: f64 = 14.0;

/// Le trait d'une relation, en pixels d'écran.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ink {
    /// Sa couleur.
    pub token: Token,
    /// L'épaisseur de l'arc.
    pub line: f64,
    /// Celle de la flèche.
    pub arrow: f64,
}

impl Ink {
    /// D'ordinaire.
    pub const PLAIN: Self = Self {
        token: Token::Second,
        line: 1.5,
        arrow: 1.75,
    };
    /// Une relation de l'équipement choisi.
    pub const STRONG: Self = Self {
        token: Token::Text,
        line: 2.0,
        arrow: 2.25,
    };
}

/// Un arc entre deux équipements, dans l'unité du plan.
#[derive(Clone, Debug, PartialEq)]
pub struct Relation {
    /// Les relations qu'il montre, par leur rang dans le document : plusieurs, s'il les réunit. Jamais vide.
    pub relations: Arc<[usize]>,
    /// Ses deux équipements, par leur rang dans le document.
    pub ends: [usize; 2],
    /// Leurs centres.
    pub centers: [Point; 2],
    /// Le point qui le courbe.
    pub bend: Point,
    /// Les parts de l'arc où il commence et finit, pour ne passer ni sous un dessin, ni sous un nom : de très loin, puis pour chaque zoom
    /// de [`STEPS`].
    pub stops: [[f64; 2]; STEPS.len() + 1],
    /// Vrai pour chaque bout qui porte une flèche.
    pub arrows: [bool; 2],
    /// Son mot, s'il a trouvé sa place.
    pub word: Option<Label>,
}

/// Une relation à l'écran.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacedRelation {
    /// L'arc : son début, le point qui le courbe, et sa fin.
    pub curve: [Point; 3],
    /// La flèche du début, puis celle de la fin : un bout, la pointe, l'autre bout.
    pub arrows: [Option<[Point; 3]>; 2],
}

fn mix(a: Point, b: Point, share: f64) -> Point {
    Point::new(a.x + (b.x - a.x) * share, a.y + (b.y - a.y) * share)
}

/// Un point de cet arc.
fn on([a, bend, b]: [Point; 3], share: f64) -> Point {
    mix(mix(a, bend, share), mix(bend, b, share), share)
}

impl Relation {
    fn curve(&self) -> [Point; 3] {
        [self.centers[0], self.bend, self.centers[1]]
    }

    /// Le point de l'arc à cette part du chemin.
    pub fn at(&self, share: f64) -> Point {
        on(self.curve(), share)
    }

    /// Les parts de l'arc où il commence et finit à ce zoom.
    pub fn shown(&self, zoom: f64) -> [f64; 2] {
        let step = STEPS.partition_point(|step| *step <= zoom);
        self.stops.get(step).copied().unwrap_or([0.0, 1.0])
    }

    /// Toute la place que prend l'arc, sans son mot.
    pub fn bounds(&self) -> Rect {
        // Une courbe reste entre ses bouts et le milieu de ceux-ci avec le point qui la courbe.
        let [a, bend, b] = self.curve();
        let (first, second) = (mix(a, bend, 0.5), mix(bend, b, 0.5));
        [first, second]
            .into_iter()
            .fold(Rect::from_points(a, b), |all, one| {
                all.union(&Rect::from_points(one, one))
            })
    }

    /// La même, chacun de ses équipements décalé d'autant : la courbure garde sa forme. Son mot ne suit pas.
    pub fn moved(&self, by: [Point; 2]) -> Self {
        let add = |at: Point, by: Point| Point::new(at.x + by.x, at.y + by.y);
        let [a, b] = self.centers;
        let centers = [add(a, by[0]), add(b, by[1])];
        let [across, next] = [[a, b], centers].map(|[a, b]| Point::new(b.x - a.x, b.y - a.y));
        let square = across.x * across.x + across.y * across.y;
        let out = Point::new(self.bend.x - a.x, self.bend.y - a.y);
        // Où est ce point le long des deux centres, et de combien il s'en écarte.
        let (along, aside) = if square > 0.0 {
            (
                (out.x * across.x + out.y * across.y) / square,
                (out.y * across.x - out.x * across.y) / square,
            )
        } else {
            (0.5, 0.0)
        };
        Self {
            bend: Point::new(
                centers[0].x + next.x * along - next.y * aside,
                centers[0].y + next.y * along + next.x * aside,
            ),
            centers,
            word: None,
            ..self.clone()
        }
    }

    /// Toute droite, de l'un de ces points de l'écran à l'autre : le signe d'une légende. Une réciproque n'a pas de flèche.
    pub fn sample([from, to]: [Point; 2], is_mutual: bool) -> Option<PlacedRelation> {
        let own = Self {
            relations: Arc::from([0]),
            ends: [0, 1],
            centers: [from, to],
            bend: mix(from, to, 0.5),
            stops: [[0.0, 1.0]; STEPS.len() + 1],
            arrows: [false, !is_mutual],
            word: None,
        };
        View::default().relation(&own)
    }

    /// Une courbe brisée qui suit l'arc de `start` à `end`, assez fine pour ce zoom.
    pub fn points(&self, [start, end]: [f64; 2], zoom: f64) -> impl Iterator<Item = Point> + '_ {
        let [a, bend, b] = self.curve();
        // L'écart d'une corde avec l'arc diminue comme le carré de leur nombre.
        let (x, y) = (a.x - 2.0 * bend.x + b.x, a.y - 2.0 * bend.y + b.y);
        let count = (x.hypot(y) * zoom).sqrt().ceil().clamp(1.0, 48.0);
        (0..=count as usize).map(move |step| self.at(start + (end - start) * step as f64 / count))
    }
}

impl View {
    /// Une relation à l'écran. `None` si ses deux bouts se touchent : il n'y a rien à voir entre eux.
    pub fn relation(&self, relation: &Relation) -> Option<PlacedRelation> {
        let [start, end] = relation.shown(self.zoom);
        let whole = relation.curve().map(|point| self.to_screen(point));
        let [from, to] = [start, end].map(|share| on(whole, share));
        if start >= end || (from.x - to.x).hypot(from.y - to.y) < 1.0 {
            return None;
        }
        let bend = mix(
            mix(whole[0], whole[1], start),
            mix(whole[1], whole[2], start),
            end,
        );
        let has_arrow = self.zoom >= ARROWS_FROM && (from.x - to.x).hypot(from.y - to.y) >= LEAST;
        let arrow = |tip: Point, before: Point, is_wanted: bool| {
            let (x, y) = (tip.x - before.x, tip.y - before.y);
            let length = x.hypot(y);
            if !is_wanted || !has_arrow || length <= 0.0 {
                return None;
            }
            let (x, y) = (WING * x / length, WING * y / length);
            let (back, side) = OPEN;
            let wing = |side: f64| Point::new(tip.x + back * x - side * y, tip.y + back * y + side * x);
            Some([wing(side), tip, wing(-side)])
        };
        Some(PlacedRelation {
            curve: [from, bend, to],
            arrows: [
                arrow(from, bend, relation.arrows[0]),
                arrow(to, bend, relation.arrows[1]),
            ],
        })
    }
}

impl PlacedRelation {
    /// Une ligne brisée qui la suit, à un dixième de pixel près.
    pub fn line(&self) -> impl Iterator<Item = Point> + use<> {
        let curve = self.curve;
        let [a, bend, b] = curve;
        let (x, y) = (a.x - 2.0 * bend.x + b.x, a.y - 2.0 * bend.y + b.y);
        let count = (x.hypot(y) * 2.5).sqrt().ceil().clamp(1.0, 64.0);
        (0..=count as usize).map(move |step| on(curve, step as f64 / count))
    }

    /// Toute la place qu'elle prend, flèches comprises.
    pub fn bounds(&self) -> Rect {
        let [a, bend, b] = self.curve;
        let middles = [mix(a, bend, 0.5), mix(bend, b, 0.5)];
        let wings = self.arrows.iter().flatten().flatten().copied();
        let points = middles.into_iter().chain(wings);
        points
            .fold(Rect::from_points(a, b), |all, one| {
                all.union(&Rect::from_points(one, one))
            })
            .expand(Ink::STRONG.arrow)
    }
}

/// Coupe une ligne en tirets de `dash`, séparés par `gap`, et donne chacun à `found`. Ce qui est hors de `zone` se saute sans se compter.
pub fn dashes(
    line: impl Iterator<Item = Point>,
    (dash, gap): (f64, f64),
    zone: &Rect,
    mut found: impl FnMut(&[Point]),
) {
    let period = dash + gap;
    let mut line = line;
    let Some(mut from) = line.next().filter(|_| dash > 0.0 && gap > 0.0) else {
        return;
    };
    // Où l'on en est dans le tiret et le vide qui le suit.
    let mut phase = 0.0;
    let mut piece: Vec<Point> = vec![from];
    for to in line {
        let length = (to.x - from.x).hypot(to.y - from.y);
        if length <= 0.0 {
            continue;
        }
        if !Rect::from_points(from, to).expand(period).intersects(zone) {
            if piece.len() > 1 {
                found(&piece);
            }
            piece.clear();
            phase = (phase + length) % period;
            if phase < dash {
                piece.push(to);
            }
            from = to;
            continue;
        }
        let mut done = 0.0;
        while done < length {
            let left = if phase < dash {
                dash - phase
            } else {
                period - phase
            };
            let step = left.min(length - done);
            done += step;
            let at = mix(from, to, done / length);
            if phase < dash {
                piece.push(at);
            }
            phase += step;
            if step >= left {
                if phase >= period {
                    phase = 0.0;
                    piece.clear();
                    piece.push(at);
                } else {
                    // Arrondi : la somme des pas peut manquer le bord du tiret.
                    phase = dash;
                    found(&piece);
                    piece.clear();
                }
            }
        }
        from = to;
    }
    if piece.len() > 1 {
        found(&piece);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn relation(bend: Point) -> Relation {
        Relation {
            relations: Arc::from([0]),
            ends: [0, 1],
            centers: [Point::new(0.0, 0.0), Point::new(200.0, 0.0)],
            bend,
            stops: [[0.15, 0.85]; STEPS.len() + 1],
            arrows: [false, true],
            word: None,
        }
    }

    fn view(zoom: f64) -> View {
        View {
            zoom,
            origin: Point::default(),
        }
    }

    #[test]
    fn la_fleche_garde_sa_taille_et_part_de_loin() {
        let own = relation(Point::new(100.0, 40.0));
        let size = |zoom: f64| {
            let [start, arrow] = view(zoom).relation(&own).unwrap().arrows;
            assert_eq!(start, None);
            let [wing, tip, _] = arrow?;
            Some(((wing.x - tip.x).hypot(wing.y - tip.y) * 100.0).round())
        };
        assert_eq!(size(0.34), Some(900.0));
        assert_eq!(size(4.0), Some(900.0));
        assert_eq!(size(0.33), None);
        // La pointe est au bout de l'arc.
        let placed = view(1.0).relation(&own).unwrap();
        assert_eq!(placed.arrows[1].unwrap()[1], placed.curve[2]);
        let last = placed.line().last().unwrap();
        assert!((last.x - placed.curve[2].x).abs() < 1e-9);
        assert!((placed.curve[2].x - own.at(0.85).x).abs() < 1e-9);
    }

    /// L'arc coupé suit l'arc entier.
    #[test]
    fn l_arc_coupe_reste_sur_l_arc() {
        let own = relation(Point::new(60.0, 90.0));
        let placed = view(1.0).relation(&own).unwrap();
        for step in 0..=10 {
            let share = f64::from(step) / 10.0;
            let (part, whole) = (on(placed.curve, share), own.at(0.15 + 0.7 * share));
            assert!((part.x - whole.x).hypot(part.y - whole.y) < 1e-9);
        }
        for point in own.points([0.0, 1.0], 1.0) {
            let bounds = own.bounds();
            assert!(bounds.contains(point));
        }
    }

    #[test]
    fn deplacee_elle_garde_sa_courbure() {
        let own = relation(Point::new(100.0, 40.0));
        let both = own.moved([Point::new(7.0, 3.0); 2]);
        assert!((both.bend.x - 107.0).abs() < 1e-9 && (both.bend.y - 43.0).abs() < 1e-9);
        // Deux fois plus loin : deux fois plus haute.
        let far = own.moved([Point::default(), Point::new(200.0, 0.0)]);
        assert!((far.bend.x - 200.0).abs() < 1e-9 && (far.bend.y - 80.0).abs() < 1e-9);
        // Tournée d'un quart de tour.
        let turned = own.moved([Point::default(), Point::new(-200.0, 200.0)]);
        assert!((turned.bend.x + 40.0).abs() < 1e-9 && (turned.bend.y - 100.0).abs() < 1e-9);
        // Superposés, puis séparés : rien ne casse.
        let flat = own.moved([Point::default(), Point::new(-200.0, 0.0)]);
        assert!(flat.bend.x.is_finite() && view(1.0).relation(&flat).is_none());
        assert!(
            flat.moved([Point::default(), Point::new(9.0, 0.0)])
                .bend
                .y
                .is_finite()
        );
    }

    #[test]
    fn les_tirets_ont_leur_longueur_et_sautent_le_dehors() {
        let line = || [0.0, 3.0, 10.0, 41.0].map(|x| Point::new(x, 0.0)).into_iter();
        let cut = |zone: Rect| {
            let mut all = Vec::new();
            dashes(line(), (4.0, 4.0), &zone, |piece| {
                let ends = [piece[0].x, piece[piece.len() - 1].x];
                all.push(ends.map(|x| (x * 1e6).round() / 1e6));
            });
            all
        };
        let all = cut(Rect::square(Point::default(), 1_000.0));
        assert_eq!(
            all,
            [
                [0.0, 4.0],
                [8.0, 12.0],
                [16.0, 20.0],
                [24.0, 28.0],
                [32.0, 36.0],
                [40.0, 41.0]
            ]
        );
        assert!(cut(Rect::square(Point::new(500.0, 500.0), 10.0)).is_empty());
        // Une très longue ligne, dont rien ne se voit, ne coûte rien.
        let long = [0.0, 1e12, 1e12 + 8.0].map(|x| Point::new(x, 900.0));
        let mut count = 0;
        dashes(
            long.into_iter(),
            (4.0, 4.0),
            &Rect::square(Point::default(), 10.0),
            |_| count += 1,
        );
        assert_eq!(count, 0);
    }
}
