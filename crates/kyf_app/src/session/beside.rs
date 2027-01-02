//! Où poser la barre d'un câble choisi, ou d'une relation : près de son milieu, sans cacher ses bouts, ni un équipement, ni un nom.

use super::Session;
use crate::focus::Target;
use crate::plan::Version;
use kyf_model::ObjectId;
use kyf_scene::{Point, Rect, Shape, View};
use std::cmp::Ordering;

/// Entre le câble et sa barre, au-dessus et au-dessous, puis de côté.
const AWAY: (f64, f64) = (20.0, 28.0);
/// Jusqu'où elle s'en éloigne pour ne rien cacher.
const FAR: f64 = 160.0;
/// Jusqu'où elle va si tout près elle cache toujours quelque chose.
const FARTHER: f64 = 2.0 * FAR;
/// D'une place essayée à la suivante.
const STEP: f64 = 8.0;
/// Autant d'équipements et de noms autour d'elle : elle se cherche à grands pas.
const CROWD: usize = 150;
/// Entre deux points du câble.
const PACE: f64 = 8.0;
/// Points par segment, au plus.
const MOST: f64 = 2000.0;
/// Autour d'un bout : sa poignée, survolée. Une barre déjà posée peut s'en approcher un peu plus.
const GRIP: (f64, f64) = (12.0, 7.0);
/// Autour du câble, puis des équipements et des noms.
const MARGIN: (f64, f64) = (10.0, 3.0);
/// Ce que la barre peut cacher de plus, en pixels carrés, avant d'aller ailleurs : quand la vue glisse, un équipement et son nom ; puis
/// quand le plan ou le zoom change.
const SLACK: (f64, f64) = (2000.0, 400.0);
/// Ce qu'elle peut perdre à rester, en pixels de distance : quand la vue glisse, puis quand le plan ou le zoom change.
const STAY: (f64, f64) = (2.0 * FAR, 48.0);
/// Le poids d'une étiquette de câble : en cacher une entière coûte plus que d'aller au plus loin.
const LABEL: f64 = 0.1;

/// La place d'une barre, gardée d'une image à l'autre.
#[derive(Default)]
pub struct Beside(Option<Kept>);

struct Kept {
    link: ObjectId,
    /// Le point du plan qu'elle suit, et son coin à partir de lui, en pixels.
    follows: Point,
    offset: Point,
    /// Le rang de sa taille.
    rank: usize,
    seen: (Version, View, Rect, Vec<Point>),
}

/// Ce que coûte une place, dans l'ordre où cela compte.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Cost {
    /// Les bouts cachés.
    ends: usize,
    /// Ce qui est caché des équipements et de leurs noms, en pixels carrés.
    hidden: f64,
    /// Plus loin que [`FAR`].
    is_far: bool,
    /// La distance, et ce qui est caché du câble et des autres étiquettes.
    rest: f64,
}

impl Cost {
    fn is_less(&self, other: &Self) -> bool {
        let order = self.harm(other).then(self.is_far.cmp(&other.is_far));
        order.then(self.rest.total_cmp(&other.rest)).is_lt()
    }

    /// Compare ce qui est caché, sans la distance.
    fn harm(&self, other: &Self) -> Ordering {
        let order = self.ends.cmp(&other.ends);
        order.then(self.hidden.total_cmp(&other.hidden))
    }

    fn is_clear(&self) -> bool {
        self.ends == 0 && self.hidden == 0.0
    }
}

/// Ce qu'il y a autour du câble, en pixels d'écran.
struct Around {
    /// Le point du câble le plus proche de son milieu, dans la place libre.
    middle: Point,
    path: Vec<Point>,
    ends: Vec<Point>,
    solids: Vec<Rect>,
    labels: Vec<Rect>,
}

impl Around {
    /// Sans ce que ne touche aucune place de cette taille, à cette distance au plus.
    fn within(&self, size: Point, away: f64) -> Self {
        let (across, along) = (size.x + away, size.y + away);
        let reach = Rect {
            min: Point::new(self.middle.x - across, self.middle.y - along),
            max: Point::new(self.middle.x + across, self.middle.y + along),
        };
        let near = |places: &[Rect]| {
            let places = places.iter().filter(|place| place.intersects(&reach));
            places.copied().collect()
        };
        Self {
            middle: self.middle,
            path: self.path.clone(),
            ends: self.ends.clone(),
            solids: near(&self.solids),
            labels: near(&self.labels),
        }
    }

    /// Vrai si cette place cache plus que `known`. S'arrête dès que c'est sûr : dans un grand plan, presque toutes en cachent trop.
    fn hides_more(&self, panel: &Rect, known: &Cost) -> bool {
        let reach = panel.expand(GRIP.0);
        let ends = self.ends.iter().filter(|end| reach.contains(**end)).count();
        let mut hidden = 0.0;
        let mut exceeds = |place: &Rect| {
            hidden += shared(place, panel);
            hidden > known.hidden
        };
        ends > known.ends || ends == known.ends && self.solids.iter().any(&mut exceeds)
    }

    fn cost(&self, panel: &Rect, grip: f64) -> Cost {
        let beyond = |value: f64, min: f64, max: f64| (min - value).max(value - max).max(0.0);
        let across = beyond(self.middle.x, panel.min.x, panel.max.x);
        let along = beyond(self.middle.y, panel.min.y, panel.max.y);
        let away = across.hypot(along);
        let center = panel.center();
        let aside = (center.x - self.middle.x).hypot(center.y - self.middle.y);
        let near = panel.expand(MARGIN.0);
        let crossed = self.path.iter().filter(|point| near.contains(**point)).count();
        let sum = |places: &[Rect], panel: &Rect| {
            let shared = places.iter().map(|place| shared(place, panel));
            shared.sum::<f64>()
        };
        let hidden = sum(&self.solids, panel);
        // Collée à un nom, elle se lit moins bien.
        let tight = LABEL * (sum(&self.solids, &panel.expand(MARGIN.1)) - hidden);
        let reach = panel.expand(grip);
        Cost {
            ends: self.ends.iter().filter(|end| reach.contains(**end)).count(),
            is_far: away > FAR,
            hidden,
            // À distance égale, la place la mieux centrée.
            rest: away + 0.1 * aside + PACE * crossed as f64 + LABEL * sum(&self.labels, panel) + tight,
        }
    }
}

/// L'aire commune à deux places.
fn shared(one: &Rect, other: &Rect) -> f64 {
    let width = one.max.x.min(other.max.x) - one.min.x.max(other.min.x);
    let height = one.max.y.min(other.max.y) - one.min.y.max(other.min.y);
    width.max(0.0) * height.max(0.0)
}

fn at(corner: Point, size: Point) -> Rect {
    Rect::from_points(corner, Point::new(corner.x + size.x, corner.y + size.y))
}

/// Où peut aller le coin d'une barre de cette taille. `None` si elle ne tient pas.
fn room(free: &Rect, size: Point) -> Option<Rect> {
    let max = Point::new(free.max.x - size.x, free.max.y - size.y);
    (max.x >= free.min.x && max.y >= free.min.y).then_some(Rect { min: free.min, max })
}

/// Les écarts essayés sur un axe, du plus petit au plus grand : `half` est la demi-taille de la barre, `away` son écart au câble.
fn steps(half: f64, away: f64) -> Vec<f64> {
    let least = half + away;
    let inner = (1..)
        .map(|rank| f64::from(rank) * STEP)
        .take_while(|step| *step < least);
    let outer = (0..).map(|rank| least + f64::from(rank) * STEP);
    let outer = outer.take_while(|step| *step <= half + FAR);
    let both = inner.chain(outer).flat_map(|step| [-step, step]);
    std::iter::once(0.0).chain(both).collect()
}

impl Beside {
    /// Le coin de la barre pour ces câbles d'un même trait, et le rang de sa taille. `sizes` : la taille voulue, puis celles à essayer si
    /// elle cache quelque chose. `free` : ce que les autres barres laissent du plan. Tout est en pixels d'écran. Elle suit le plan qui
    /// glisse, et ne change de place que si une autre est nettement meilleure. `None` si le câble ne se voit pas, ou si elle ne tient
    /// nulle part.
    pub fn find(
        &mut self,
        session: &Session,
        links: &[&ObjectId],
        sizes: &[Point],
        free: &Rect,
    ) -> Option<(Point, usize)> {
        let first = *links.first()?;
        let (view, version) = (session.view(), session.plan().version());
        let seen = (version, view, *free, sizes.to_vec());
        let before = self.0.take_if(|kept| kept.link == *first);
        // Là où elle serait en suivant le plan, sans sortir de la place libre.
        let follow = |kept: &Kept| {
            let size = *sizes.get(kept.rank)?;
            let room = room(free, size)?;
            let from = view.to_screen(kept.follows);
            let corner = Point::new(
                (from.x + kept.offset.x).clamp(room.min.x, room.max.x),
                (from.y + kept.offset.y).clamp(room.min.y, room.max.y),
            );
            Some((corner, size))
        };
        if let Some(kept) = before.as_ref().filter(|kept| kept.seen == seen) {
            let found = follow(kept).map(|(corner, _)| (corner, kept.rank));
            self.0 = before;
            return found;
        }
        let around = session.around(links, free)?;
        let mut found: Option<(usize, (Point, Cost))> = None;
        for (rank, size) in sizes.iter().enumerate() {
            let Some(one) = best_in(&around, *size, free) else {
                continue;
            };
            if found.is_none_or(|(_, (_, known))| one.1.harm(&known).is_lt()) {
                found = Some((rank, one));
            }
            if found.is_some_and(|(_, (_, cost))| cost.is_clear()) {
                break;
            }
        }
        let (mut rank, mut best) = found?;
        let is_same = |kept: &&Kept| (kept.seen.2, &kept.seen.3) == (seen.2, &seen.3);
        // Elle garde sa forme, même à une autre place, si une autre forme n'y gagne presque rien : elle en changerait d'un cran de zoom à
        // l'autre. Une fenêtre agrandie lui rend sa première taille.
        if let Some(kept) = before.as_ref().filter(is_same).filter(|kept| kept.rank != rank)
            && let Some(own) = sizes
                .get(kept.rank)
                .and_then(|size| best_in(&around, *size, free))
            && own.1.ends <= best.1.ends
            && own.1.hidden <= best.1.hidden + SLACK.1
        {
            (rank, best) = (kept.rank, own);
        }
        let slides = before.as_ref().is_some_and(|kept| {
            let (version, view, ..) = kept.seen;
            (version, view.zoom) == (seen.0, seen.1.zoom)
        });
        let stays = before.filter(|kept| {
            let Some((corner, size)) = follow(kept) else {
                return false;
            };
            let is_sized = kept.rank == rank || slides && is_same(&kept);
            let own = around.cost(&at(corner, size), GRIP.1);
            let (most, slack) = if slides {
                (STAY.0, SLACK.0)
            } else {
                (STAY.1, SLACK.1)
            };
            is_sized
                && own.ends <= best.1.ends
                && own.is_far <= best.1.is_far
                && own.hidden <= best.1.hidden + slack
                && own.rest <= best.1.rest + most
        });
        let mut kept = stays.unwrap_or_else(|| Kept {
            link: first.clone(),
            follows: view.to_plan(around.middle),
            offset: Point::new(best.0.x - around.middle.x, best.0.y - around.middle.y),
            rank,
            seen: seen.clone(),
        });
        kept.seen = seen;
        let found = follow(&kept).map(|(corner, _)| (corner, kept.rank));
        self.0 = Some(kept);
        found
    }
}

/// La meilleure place dans `free`. `None` si une barre de cette taille n'y tient pas.
fn best_in(around: &Around, size: Point, free: &Rect) -> Option<(Point, Cost)> {
    room(free, size).and_then(|room| best(around, size, &room))
}

/// La meilleure place : près du câble ; plus loin si elle y cache toujours quelque chose ; partout si c'est l'un de ses bouts.
fn best(around: &Around, size: Point, room: &Rect) -> Option<(Point, Cost)> {
    let (half_x, half_y) = (size.x / 2.0, size.y / 2.0);
    let first = Point::new(around.middle.x - half_x, around.middle.y - half_y);
    let across = steps(half_x, AWAY.1);
    let near = steps(half_y, AWAY.0).into_iter();
    let near = near.flat_map(|up| {
        across
            .iter()
            .map(move |aside| Point::new(first.x + aside, first.y + up))
    });
    // À moins d'un pas du bord, le bord : une barre haute n'a parfois que cette place-là entre deux noms.
    let edge = |value: f64, min: f64, max: f64| {
        let held = value.clamp(min, max);
        if (value - held).abs() < STEP { held } else { value }
    };
    let near = near.map(|corner| {
        Point::new(
            edge(corner.x, room.min.x, room.max.x),
            edge(corner.y, room.min.y, room.max.y),
        )
    });
    let mut best = least(&around.within(size, FAR), size, room, None, near);
    if best.is_some_and(|(_, cost)| cost.is_clear()) {
        return best;
    }
    let all = |area: Rect, pace: f64| {
        let count = move |length: f64| (length / pace).ceil() as u32;
        let step = move |from: f64, to: f64, rank: u32| (from + f64::from(rank) * pace).min(to);
        (0..=count(area.height())).flat_map(move |down| {
            let y = step(area.min.y, area.max.y, down);
            (0..=count(area.width())).map(move |right| Point::new(step(area.min.x, area.max.x, right), y))
        })
    };
    let farther = around.within(size, FARTHER);
    let limit = |value: f64, by: f64, min: f64, max: f64| (value + by).clamp(min, max);
    let area = Rect {
        min: Point::new(
            limit(around.middle.x, -size.x - FARTHER, room.min.x, room.max.x),
            limit(around.middle.y, -size.y - FARTHER, room.min.y, room.max.y),
        ),
        max: Point::new(
            limit(around.middle.x, FARTHER, room.min.x, room.max.x),
            limit(around.middle.y, FARTHER, room.min.y, room.max.y),
        ),
    };
    // Dans un grand plan vu de loin, un pas plus large : la vue qui glisse reste fluide.
    let pace = if farther.solids.len() > CROWD {
        2.0 * STEP
    } else {
        STEP
    };
    best = least(&farther, size, room, best, all(area, pace));
    if best.is_none_or(|(_, cost)| cost.ends > 0) {
        best = least(around, size, room, best, all(*room, STEP));
    }
    // Un pas plus fin, autour d'elle : entre deux noms, il ne manque souvent que quelques pixels.
    for step in [STEP, STEP / 2.0, STEP / 4.0] {
        let (from, cost) = best?;
        if cost.is_clear() {
            break;
        }
        let sides = [-2.0, -1.0, 0.0, 1.0, 2.0];
        let around_it = sides.into_iter().flat_map(|down| {
            let aside = sides.into_iter();
            aside.map(move |right| Point::new(from.x + right * step, from.y + down * step))
        });
        best = least(around, size, room, best, around_it);
    }
    best
}

/// La moins chère de ces places, `known` comprise. Celles qui sortent de `room` ne comptent pas.
fn least(
    around: &Around,
    size: Point,
    room: &Rect,
    known: Option<(Point, Cost)>,
    corners: impl Iterator<Item = Point>,
) -> Option<(Point, Cost)> {
    let corners = corners.filter(|corner| room.contains(*corner));
    corners.fold(known, |best, corner| {
        let panel = at(corner, size);
        if best.is_some_and(|(_, cost)| around.hides_more(&panel, &cost)) {
            return best;
        }
        let cost = around.cost(&panel, GRIP.0);
        best.filter(|(_, known)| !cost.is_less(known))
            .or(Some((corner, cost)))
    })
}

impl Session {
    /// Ce qui entoure un câble. `None` s'il change de place, ou s'il ne passe pas dans `free`.
    fn around(&self, links: &[&ObjectId], free: &Rect) -> Option<Around> {
        let first = links.first()?;
        if self.live().is_some_and(|live| live.touches(first)) {
            return None;
        }
        let arc = self.line_of_relation(first);
        let is_relation = arc.is_some();
        let target = self.plan.target(first.as_str());
        let line = arc.or_else(|| {
            let mut items = self.scene().items.iter();
            let trace = items.find_map(|item| match &item.shape {
                Shape::Path { path, .. } if target.is_some() && self.plan.target(&item.object) == target => {
                    Some(path)
                }
                _ => None,
            })?;
            let segments = trace.segments();
            let on_screen = |(from, to)| (self.view.to_screen(from), self.view.to_screen(to));
            Some(segments.map(on_screen).collect())
        })?;
        let tips = is_relation.then(|| [line.first().map(|one| one.0), line.last().map(|one| one.1)]);
        let mut path = Vec::new();
        let mut before = 0.0;
        // Chaque point visible, et sa distance au départ.
        for (from, to) in line {
            let (width, height) = (to.x - from.x, to.y - from.y);
            let length = width.hypot(height);
            let count = (length / PACE).ceil().clamp(1.0, MOST) as u32;
            for rank in 0..=count {
                let share = f64::from(rank) / f64::from(count);
                let point = Point::new(from.x + width * share, from.y + height * share);
                if free.contains(point) {
                    path.push((before + length * share, point));
                }
            }
            before += length;
        }
        let away = |(along, _): &(f64, Point)| (along - before / 2.0).abs();
        let middle = path.iter().min_by(|one, two| away(one).total_cmp(&away(two)))?.1;
        let ends = links
            .iter()
            .flat_map(|id| [self.ends(id), self.holds(id)])
            .flatten()
            .flatten()
            .chain(tips.into_iter().flatten().flatten());
        let written = self.shown(0.0, 0.0, |_| false).filter(|shown| !shown.covered);
        let written = written.map(|shown| (shown.item, shown.target));
        let revealed = self.revealed().map(|(item, target)| (item, Some(target)));
        let (mut solids, mut labels) = (Vec::new(), Vec::new());
        for (item, target) in written.chain(revealed) {
            let list = match &item.shape {
                Shape::Icon { .. } => &mut solids,
                Shape::Label(_) if matches!(target, Some(Target::Device(_))) => &mut solids,
                Shape::Label(_) => &mut labels,
                Shape::Exit(_) => &mut solids,
                Shape::Title(_) | Shape::Note(_) => &mut labels,
                Shape::Path { .. } | Shape::Ring { .. } | Shape::Area(_) => continue,
            };
            let place = match &item.shape {
                Shape::Exit(exit) => self.view.exit(exit, true).frame,
                _ => item.on_screen(&self.view),
            };
            let place = place.filter(|place| place.intersects(free));
            list.extend(place);
        }
        // Un mot de relation se lit sans cadre : le sien ne se cache pas.
        for (own, place) in self.words_of_relations() {
            let list = if Some(own) == target {
                &mut solids
            } else {
                &mut labels
            };
            list.extend(Some(place).filter(|place| place.intersects(free)));
        }
        Some(Around {
            middle,
            path: path.into_iter().map(|(_, point)| point).collect(),
            ends: ends.filter(|end| free.contains(*end)).collect(),
            solids,
            labels,
        })
    }
}
