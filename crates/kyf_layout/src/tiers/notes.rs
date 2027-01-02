//! Les notes d'un plan que l'on range : celles d'une zone la suivent, celle qui accompagne un équipement le suit, et aucune ne cache un
//! équipement, un nom, un câble ni un titre de zone.
//!
//! Une note qui n'accompagne personne reste à l'écart du plan : au milieu, elle aurait l'air de parler de son nouveau voisin. Les seuils et
//! leurs raisons sont dans l'ADR 25.

use super::zones::{banner, contains, shifted};
use super::{GRID, TIDY_FROM, is_stopped};
use crate::body::side;
use crate::placement::crosses;
use crate::{area_frame, note_frame};
use kyf_model::{Area, Document, MAX_COORDINATE, MAX_SIDE, Position};
use kyf_scene::path::Pen;
use kyf_scene::{Point, Rect, Scene, Shape};
use std::cmp::Reverse;
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;

/// Une note accompagne un équipement à ce nombre de largeurs d'icône au plus, du bord de l'une au bord de l'autre, nom compris.
const NEAR: f64 = 1.5;
/// Et seulement si le deuxième est tant de fois plus loin, et d'au moins cette part d'une icône.
const SURE: (f64, f64) = (2.0, 0.5);

/// Air entre une note et le reste ; entre elle et le bord de sa zone ; entre elle et un câble.
const AIR: f64 = 12.0;
const INNER: f64 = 10.0;
const CABLE: f64 = 6.0;
/// La moitié d'un trait : ce qu'une note cache, sans air.
const STROKE: f64 = 1.5;
/// Le pas pour chercher une place, et jusqu'où.
const STEP: f64 = GRID / 2.0;
const REACH: i32 = 60;
/// Le même le long du plan, puis ce que l'on ouvre de plus dans une zone.
const ALONG: i32 = 400;
const DEEPER: i32 = 8;
/// En deçà, deux déplacements sont les mêmes.
const HAIR: f64 = 1e-3;
/// Le bord d'une zone ne suit pas un câble de plus près, ni sur plus de cette longueur.
const SKIM: (f64, f64) = (8.0, 16.0);

/// Un plan dessiné : sa page, ce qu'occupe chaque équipement (voir [`super::occupied`]) et sa scène.
#[derive(Clone, Copy)]
pub struct Look<'a> {
    /// La page.
    pub page: &'a Document,
    /// Ce qu'occupe chaque équipement autour de son centre.
    pub rooms: &'a [Rect],
    /// Le dessin.
    pub scene: &'a Scene,
}

/// Ce que deviennent les notes, et les zones agrandies pour elles. Ce qui ne change pas n'y est pas.
#[derive(Debug, Default)]
pub struct Notes {
    /// Le rang de chaque note, et de combien elle bouge.
    pub shifts: Vec<(usize, Position)>,
    /// Le rang de chaque zone, et son nouveau cadre.
    pub areas: Vec<(usize, Rect)>,
    /// Combien de notes ont suivi un équipement ou une zone.
    pub follow: usize,
    /// Combien n'accompagnent personne, ou n'ont plus de place auprès de qui elles accompagnaient.
    pub apart: usize,
}

/// Où vont les notes de `before` quand ses équipements et ses zones sont ceux d'`after`. `middles` : le milieu de chacune, qui dit de
/// quelle zone elle est. `keeps` : le plan garde sa forme, et une note qui n'accompagne personne ne s'écarte que de ce qu'elle
/// cacherait. `None` : `stop` est passé à vrai.
pub fn notes(
    [before, after]: [Look; 2],
    middles: &[Position],
    keeps: bool,
    stop: &AtomicBool,
) -> Option<Notes> {
    let mut page = Page::new([before, after], middles, keeps);
    // Ce qui n'a pas bougé garde sa place : les autres l'évitent.
    let mut order: Vec<usize> = (0..page.slips.len()).collect();
    order.sort_by_key(|slip| page.slips[*slip].start != page.slips[*slip].was);
    let mut waits = Vec::new();
    for slip in order {
        if is_stopped(stop) {
            return None;
        }
        if page.is_well(slip) {
            page.settle(slip, page.slips[slip].start);
        } else {
            waits.push(slip);
        }
    }
    // D'abord celles de la zone la plus intérieure : posée avant, une note de la grande zone empêcherait la petite de s'agrandir. Puis
    // celles qui ont un équipement, et donc une seule bonne place.
    waits.sort_by_key(|slip| {
        let own = &page.slips[*slip];
        (Reverse(own.homes.len()), own.host.is_none())
    });
    let around = if waits.is_empty() { Vec::new() } else { around() };
    for slip in waits {
        if is_stopped(stop) {
            return None;
        }
        let is = page.search(slip, &around);
        page.settle(slip, is);
    }
    Some(page.into_notes())
}

/// Les pas autour d'une place, du plus proche au plus lointain. À égalité, d'abord vers le bas.
fn around() -> Vec<(f64, f64)> {
    let steps = || -REACH..=REACH;
    let mut all: Vec<(i32, i32)> = steps().flat_map(|x| steps().map(move |y| (x, y))).collect();
    all.sort_by_key(|(x, y)| (x * x + y * y, -y, -x));
    let all = all.into_iter();
    all.map(|(x, y)| (f64::from(x) * STEP, f64::from(y) * STEP))
        .collect()
}

/// L'écart entre deux cadres.
fn gap(one: &Rect, other: &Rect) -> f64 {
    let x = (one.min.x - other.max.x).max(other.min.x - one.max.x).max(0.0);
    let y = (one.min.y - other.max.y).max(other.min.y - one.max.y).max(0.0);
    x.hypot(y)
}

/// Des rangs, retrouvés par leur place.
#[derive(Default)]
struct Index {
    cells: HashMap<(i64, i64), Vec<usize>>,
}

impl Index {
    const CELL: f64 = 160.0;

    fn cells(area: &Rect) -> impl Iterator<Item = (i64, i64)> + use<> {
        let cell = |place: f64| (place / Self::CELL).floor() as i64;
        let (left, right) = (cell(area.min.x), cell(area.max.x));
        let (top, bottom) = (cell(area.min.y), cell(area.max.y));
        (left..=right).flat_map(move |x| (top..=bottom).map(move |y| (x, y)))
    }

    fn add(&mut self, rank: usize, area: &Rect) {
        for cell in Self::cells(area) {
            self.cells.entry(cell).or_default().push(rank);
        }
    }

    /// Ceux qui sont peut-être là. Le même peut y être plusieurs fois.
    fn at<'a>(&'a self, area: &Rect) -> impl Iterator<Item = usize> + use<'a> {
        Self::cells(area).flat_map(|cell| self.cells.get(&cell).into_iter().flatten().copied())
    }
}

/// Des cadres et leur index.
#[derive(Default)]
struct Frames {
    all: Vec<Rect>,
    index: Index,
}

impl Frames {
    fn push(&mut self, frame: Rect) {
        self.index.add(self.all.len(), &frame);
        self.all.push(frame);
    }

    /// Ceux que touche cette place.
    fn under(&self, area: &Rect) -> impl Iterator<Item = usize> {
        let found = self.index.at(area);
        found.filter(move |rank| self.all[*rank].intersects(area))
    }

    /// Ceux qui sont à `air` au plus de cette place, et à quelle distance.
    fn near(&self, place: &Rect, air: f64) -> Vec<(usize, f64)> {
        let mut seen: Vec<usize> = self.index.at(&place.expand(air)).collect();
        seen.sort_unstable();
        seen.dedup();
        let all = seen.into_iter().map(|rank| (rank, gap(&self.all[rank], place)));
        all.filter(|(_, own)| *own <= air).collect()
    }

    /// Celui que cette place accompagne : assez près, et sans aucun doute sur le deuxième. `wide` : la plus large icône du plan.
    fn host(&self, place: &Rect, sides: &[f64], wide: f64) -> Option<usize> {
        let far = NEAR * wide;
        let near = self.near(place, (SURE.0 * far).max(far + SURE.1 * wide));
        let (rank, own) = near
            .iter()
            .copied()
            .min_by(|one, other| one.1.total_cmp(&other.1))?;
        let side = sides[rank];
        let mut others = near.iter().filter(|(other, _)| *other != rank);
        (own <= NEAR * side && others.all(|(_, next)| is_clear(own, *next, side))).then_some(rank)
    }
}

/// Vrai si le premier est nettement plus près que le deuxième. `side` : la largeur de l'icône du premier.
fn is_clear(own: f64, next: f64, side: f64) -> bool {
    next >= SURE.0 * own && next - own >= SURE.1 * side
}

/// Les traits d'un plan, tels que dessinés : courbes, coins et ponts compris.
#[derive(Default)]
struct Cables {
    all: Vec<[Point; 2]>,
    index: Index,
    bounds: Option<Rect>,
}

impl Cables {
    fn new(scene: &Scene) -> Self {
        let mut own = Self::default();
        let pen = Pen {
            scale: 1.0,
            offset: Point::default(),
            width: 2.0,
            extra: 0.0,
        };
        for item in &scene.items {
            match &item.shape {
                Shape::Path { path, .. } => {
                    let mut lines = Vec::new();
                    let mut ends = Vec::new();
                    let start = path.draw(&pen, |step| ends.push(step));
                    let mut from = start;
                    for step in ends {
                        step.flatten(from, |to| {
                            lines.push([from, to]);
                            from = to;
                        });
                    }
                    for line in lines {
                        own.add(line);
                    }
                }
                // L'anneau d'un agrégat : ses deux diagonales suffisent, il est plus petit que toute note.
                Shape::Ring { .. } => {
                    let (min, max) = (item.bounds.min, item.bounds.max);
                    own.add([min, max]);
                    own.add([Point::new(min.x, max.y), Point::new(max.x, min.y)]);
                }
                _ => {}
            }
        }
        own
    }

    fn add(&mut self, line: [Point; 2]) {
        let [from, to] = line;
        let rank = self.all.len();
        // Par morceaux : une longue diagonale n'est pas partout dans son cadre.
        let pieces = ((to.x - from.x).hypot(to.y - from.y) / Index::CELL)
            .ceil()
            .max(1.0);
        let at = |share: f64| {
            let share = share / pieces;
            Point::new(from.x + share * (to.x - from.x), from.y + share * (to.y - from.y))
        };
        for piece in 0..pieces as usize {
            let piece = piece as f64;
            self.index
                .add(rank, &Rect::from_points(at(piece), at(piece + 1.0)).expand(CABLE));
        }
        let bounds = Rect::from_points(from, to);
        self.bounds = Some(self.bounds.map_or(bounds, |all| all.union(&bounds)));
        self.all.push(line);
    }

    /// Ceux qui passent à `air` au plus de cette place.
    fn under(&self, place: &Rect, air: f64) -> impl Iterator<Item = [Point; 2]> {
        let place = place.expand(air);
        let all = self.index.at(&place).map(|rank| self.all[rank]);
        all.filter(move |[from, to]| crosses(*from, *to, &place))
    }

    /// Sur quelle longueur des câbles longent les bords de ce cadre, en tout.
    fn skimmed(&self, frame: &Rect) -> f64 {
        let (min, max) = (frame.min, frame.max);
        let edges = [
            [min, Point::new(max.x, min.y)],
            [Point::new(min.x, max.y), max],
            [min, Point::new(min.x, max.y)],
            [Point::new(max.x, min.y), max],
        ];
        let along = edges.into_iter().flat_map(|[from, to]| {
            let edge = Rect::from_points(from, to).expand(SKIM.0);
            let mut near: Vec<usize> = self.index.at(&edge).collect();
            near.sort_unstable();
            near.dedup();
            near.into_iter().map(move |rank| {
                let [a, b] = self.all[rank];
                let shared = |low: f64, high: f64, one: f64, other: f64| {
                    high.min(one.max(other)) - low.max(one.min(other))
                };
                let is_near = |one: f64, other: f64| (one - other).abs() < SKIM.0;
                if from.y == to.y && is_near(a.y, from.y) && is_near(b.y, from.y) {
                    shared(from.x, to.x, a.x, b.x)
                } else if from.x == to.x && is_near(a.x, from.x) && is_near(b.x, from.x) {
                    shared(from.y, to.y, a.y, b.y)
                } else {
                    0.0
                }
            })
        });
        along.filter(|length| *length > SKIM.1).sum()
    }
}

/// Ce que couvre chaque titre de zone, aux zooms où un plan rangé se lit.
fn titles(scene: &Scene) -> Vec<Rect> {
    let titles = scene.items.iter().filter_map(|item| match &item.shape {
        Shape::Title(title) => Some(title),
        _ => None,
    });
    let all = titles.map(|title| {
        let at = |zoom: f64| title.span(zoom, zoom, title.is_inside(zoom));
        at(TIDY_FROM).union(&at(0.8)).union(&at(1.0))
    });
    all.collect()
}

/// De qui une note a l'air de parler, du mieux au pire.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Seems {
    /// De l'équipement qu'elle accompagnait.
    Own,
    /// De personne : aucun équipement arrivé près d'elle.
    Nobody,
    /// On ne sait pas : quelqu'un est près, sans l'être nettement plus qu'un autre.
    Unsure,
    /// D'un autre : jamais.
    Other,
}

/// Un équipement.
struct Body {
    was: Position,
    is: Position,
    side: f64,
}

/// Une zone, avant et après.
struct Zone<'a> {
    area: &'a Area,
    was: Rect,
    is: Rect,
}

/// Une note à placer.
struct Slip {
    rank: usize,
    /// Les zones qui la contiennent, la plus petite d'abord.
    homes: Vec<usize>,
    /// L'équipement qu'elle accompagne.
    host: Option<usize>,
    /// Son cadre avant, celui où elle arrive en suivant son équipement, celui où elle irait sans lui, et celui qu'elle prend.
    was: Rect,
    start: Rect,
    rest: Rect,
    is: Option<Rect>,
    /// Son milieu, compté depuis son coin.
    middle: Point,
    /// Faux pour une flèche ou une image, qui ne se dessinent pas : elles suivent leur zone, et c'est tout.
    is_drawn: bool,
}

impl Slip {
    /// Son milieu, posée là.
    fn middle(&self, frame: &Rect) -> Position {
        Position {
            x: frame.min.x + self.middle.x,
            y: frame.min.y + self.middle.y,
        }
    }
}

struct Page<'a> {
    bodies: Vec<Body>,
    /// Ce qu'occupe chacun, après puis avant.
    rooms: Frames,
    old: Frames,
    /// La largeur de chaque icône, puis de la plus large.
    sides: Vec<f64>,
    wide: f64,
    zones: Vec<Zone<'a>>,
    /// Les câbles, puis les titres, avant et après.
    cables: [Cables; 2],
    titles: [Vec<Rect>; 2],
    keeps: bool,
    slips: Vec<Slip>,
    settled: Frames,
    grown: Vec<usize>,
}

impl<'a> Page<'a> {
    fn new([before, after]: [Look<'a>; 2], middles: &[Position], keeps: bool) -> Self {
        let pairs = before.page.devices().iter().zip(after.page.devices());
        let bodies: Vec<Body> = pairs
            .map(|(from, to)| Body {
                was: from.position,
                is: to.position,
                side: side(to.size),
            })
            .collect();
        let rooms = |own: fn(&Body) -> Position, rooms: &[Rect]| {
            let mut all = Frames::default();
            for (body, room) in bodies.iter().zip(rooms) {
                let at = own(body);
                all.push(shifted(room, at.x, at.y));
            }
            all
        };
        let (old, new) = (
            rooms(|body| body.was, before.rooms),
            rooms(|body| body.is, after.rooms),
        );
        let pairs = before.page.areas().iter().zip(after.page.areas());
        let zones = pairs.map(|(from, to)| Zone {
            area: from,
            was: area_frame(from).rect,
            is: area_frame(to).rect,
        });
        let zones: Vec<Zone> = zones.collect();
        let sides: Vec<f64> = bodies.iter().map(|body| body.side).collect();
        let mut page = Self {
            wide: sides.iter().copied().fold(0.0, f64::max),
            sides,
            bodies,
            rooms: new,
            old,
            zones,
            cables: [before.scene, after.scene].map(Cables::new),
            titles: [before.scene, after.scene].map(titles),
            keeps,
            slips: Vec::new(),
            settled: Frames::default(),
            grown: Vec::new(),
        };
        for (rank, (note, middle)) in before.page.notes().iter().zip(middles).enumerate() {
            let corner = Point::new(note.position.x, note.position.y);
            let frame = note_frame(note).map(|own| own.rect);
            let was = frame.unwrap_or(Rect {
                min: corner,
                max: corner,
            });
            let mut homes: Vec<usize> = (0..page.zones.len())
                .filter(|zone| page.zones[*zone].area.holds(*middle))
                .collect();
            let surface = |zone: usize| page.zones[zone].was.width() * page.zones[zone].was.height();
            homes.sort_by(|one, other| surface(*one).total_cmp(&surface(*other)));
            let host = frame.and_then(|frame| page.old.host(&frame, &page.sides, page.wide));
            let rest = homes
                .first()
                .map_or(was, |home| page.follow(*home, &was, *middle));
            let start = host.map_or(rest, |host| {
                let own = &page.bodies[host];
                shifted(&was, own.is.x - own.was.x, own.is.y - own.was.y)
            });
            page.slips.push(Slip {
                rank,
                homes,
                host,
                was,
                start,
                rest,
                is: None,
                middle: Point::new(middle.x - corner.x, middle.y - corner.y),
                is_drawn: frame.is_some(),
            });
        }
        page
    }

    fn settle(&mut self, slip: usize, is: Rect) {
        let own = &mut self.slips[slip];
        own.is = Some(is);
        if own.is_drawn {
            self.settled.push(is);
        }
    }

    /// Où arrive une note qui suit cette zone. À côté de tous ses équipements, elle reste aussi loin du bord qu'elle longe ; parmi eux, elle
    /// va comme leur milieu.
    fn follow(&self, home: usize, was: &Rect, middle: Position) -> Rect {
        let zone = &self.zones[home];
        let inside = self.bodies.iter().filter(|body| zone.area.holds(body.was));
        let moves: Vec<(Position, Position)> = inside.map(|body| (body.was, body.is)).collect();
        let by = |own: fn(Position) -> f64, [from, to]: [[f64; 2]; 2]| {
            if from == to && moves.iter().all(|(from, to)| own(*from) == own(*to)) {
                return 0.0;
            }
            let bounds = |side: fn(&(Position, Position)) -> Position| {
                let all = moves.iter().map(|one| own(side(one)));
                all.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), at| {
                    (low.min(at), high.max(at))
                })
            };
            let (old, new) = (bounds(|own| own.0), bounds(|own| own.1));
            if own(middle) <= old.0 || moves.is_empty() {
                to[0] - from[0]
            } else if own(middle) >= old.1 {
                to[1] - from[1]
            } else {
                (f64::midpoint(new.0, new.1) - f64::midpoint(old.0, old.1)).round()
            }
        };
        let x = by(
            |at| at.x,
            [&zone.was, &zone.is].map(|frame| [frame.min.x, frame.max.x]),
        );
        let y = by(
            |at| at.y,
            [&zone.was, &zone.is].map(|frame| [frame.min.y, frame.max.y]),
        );
        shifted(was, x, y)
    }

    /// Ce que sa zone laisse à une note : tout le cadre, sous le titre.
    fn room(&self, home: usize) -> Rect {
        let zone = &self.zones[home];
        let inner = zone.is.expand(-INNER);
        Rect {
            min: Point::new(
                inner.min.x,
                inner.min.y.max(zone.is.min.y + banner(zone.area, &zone.is)),
            ),
            ..inner
        }
    }

    /// Vrai si cette note est encore dans ses zones, posée là.
    fn is_home(&self, slip: &Slip, frame: &Rect) -> bool {
        let middle = slip.middle(frame);
        let mut homes = slip.homes.iter().map(|home| &self.zones[*home]);
        homes.all(|zone| {
            // Entière si elle l'était.
            let is_in = zone.is.min.x < middle.x
                && middle.x < zone.is.max.x
                && zone.is.min.y < middle.y
                && middle.y < zone.is.max.y;
            is_in && (!contains(&zone.was, &slip.was) || contains(&zone.is, frame))
        })
    }

    /// Vrai si cette place touche une zone qui n'est pas la sienne.
    fn meets(&self, slip: &Slip, frame: &Rect) -> bool {
        let mut zones = self.zones.iter().enumerate();
        zones.any(|(zone, own)| {
            // Posée à cheval sur le bord d'une zone qui n'a pas changé, elle y reste.
            let was_there = own.was == own.is && *frame == slip.was && own.was.intersects(frame);
            !slip.homes.contains(&zone) && own.is.intersects(frame) && !was_there
        })
    }

    /// Vrai si cette note est bien là où elle arrive.
    fn is_well(&self, slip: usize) -> bool {
        let own = &self.slips[slip];
        let (start, stays) = (&own.start, own.start == own.was);
        if !own.is_drawn {
            return true;
        }
        // Posée exprès sur ce qui n'a pas bougé non plus, elle y reste.
        // Un nom peut changer de côté sans que son équipement bouge.
        let is_new = |body: usize| {
            let own = &self.bodies[body];
            !stays || own.was != own.is || !self.old.all[body].intersects(start)
        };
        if self.rooms.under(start).any(is_new) {
            return false;
        }
        let [old, new] = &self.cables;
        let has = |line: [Point; 2]| old.under(start, CABLE).any(|own| own == line);
        if new.under(start, STROKE).any(|line| !stays || !has(line)) {
            return false;
        }
        let [old, new] = &self.titles;
        let mut covered = new.iter().filter(|title| title.intersects(start));
        if covered.any(|title| !stays || !old.contains(title)) {
            return false;
        }
        let is_home = own
            .homes
            .iter()
            .all(|home| self.zones[*home].was == self.zones[*home].is)
            && stays;
        let seems = self.seems(own, start);
        let is_near = match own.host {
            Some(_) => seems == Seems::Own,
            None if self.keeps => seems != Seems::Other,
            None => seems == Seems::Nobody,
        };
        let mut others = self.slips.iter();
        is_near
            && (is_home || self.is_home(own, start))
            && !self.meets(own, start)
            && !others.any(|other| {
                let meets = other.is.is_some_and(|is| is.intersects(start));
                other.is_drawn && meets && !other.was.intersects(&own.was)
            })
    }

    /// De qui cette note aurait l'air de parler, posée là. Toute place passe par ici, et le bandeau compte d'après ce que rend celle
    /// que chaque note a prise.
    fn seems(&self, slip: &Slip, place: &Rect) -> Seems {
        let near = self.rooms.near(place, NEAR * self.wide + AIR);
        let is_close = |(rank, own): &(usize, f64)| *own <= NEAR * self.sides[*rank];
        let Some(host) = slip.host else {
            // Elle ne suivait personne. Il suffit d'un nom qui change de côté, ou d'un voisin qui s'en va, pour qu'un seul reste près d'elle.
            if self.rooms.host(place, &self.sides, self.wide).is_some() {
                return Seems::Other;
            }
            // Ceux qui n'ont ni bougé par rapport à elle, ni un nom venu plus près, étaient déjà là.
            let by = (place.min.x - slip.was.min.x, place.min.y - slip.was.min.y);
            let is_new = |(rank, now): &(usize, f64)| {
                let own = &self.bodies[*rank];
                let (x, y) = (own.is.x - own.was.x - by.0, own.is.y - own.was.y - by.1);
                x.hypot(y) > HAIR || *now < gap(&self.old.all[*rank], &slip.was) - HAIR
            };
            return if near.iter().any(|own| is_close(own) && is_new(own)) {
                Seems::Unsure
            } else {
                Seems::Nobody
            };
        };
        let own = gap(&self.rooms.all[host], place);
        let others = || near.iter().filter(|(rank, _)| *rank != host);
        if own <= NEAR * self.sides[host] && others().all(|(_, next)| *next >= own + AIR) {
            // Un plan rangé est plus serré : en demander autant qu'à l'arrivée écarterait la moitié des notes.
            Seems::Own
        } else if !near.iter().any(is_close) {
            Seems::Nobody
        } else if others().any(|other| is_close(other) && is_clear(other.1, own, self.sides[other.0])) {
            Seems::Other
        } else {
            Seems::Unsure
        }
    }

    /// Vrai si une note se lit là sans rien cacher.
    fn is_free(&self, slip: &Slip, place: &Rect) -> bool {
        let sides = [place.min.x, place.min.y, place.max.x, place.max.y];
        let airy = place.expand(AIR);
        sides.iter().all(|side| side.abs() <= MAX_COORDINATE)
            && self.rooms.under(&airy).next().is_none()
            && self.settled.under(&airy).next().is_none()
            && self.cables[1].under(place, CABLE).next().is_none()
            && !self.titles[1].iter().any(|title| title.intersects(place))
            && !self.meets(slip, place)
    }

    /// Une place libre pour cette note : près de son équipement, sinon dans sa zone, sinon à l'écart du plan.
    fn search(&mut self, slip: usize, around: &[(f64, f64)]) -> Rect {
        let own = &self.slips[slip];
        let home = own.homes.first().copied();
        let near = |from: Rect| around.iter().map(move |(x, y)| shifted(&from, *x, *y));
        if let Some(host) = own.host {
            let most = NEAR * self.sides[host];
            let found = near(own.start).find(|place| {
                gap(&self.rooms.all[host], place) <= most
                    && self.seems(own, place) == Seems::Own
                    && self.is_home(own, place)
                    && self.is_free(own, place)
            });
            if let Some(place) = found.or_else(|| self.widen(slip, home?, Seems::Own)) {
                return place;
            }
        }
        let own = &self.slips[slip];
        let found = if let Some(home) = home {
            let inside = self.inside(own, home);
            inside.or_else(|| self.widen(slip, home, Seems::Unsure))
        } else if self.keeps {
            let is_right =
                |seems: Seems| seems == Seems::Nobody || own.host.is_none() && seems == Seems::Unsure;
            near(own.start).find(|place| is_right(self.seems(own, place)) && self.is_free(own, place))
        } else {
            None
        };
        found.unwrap_or_else(|| self.aside(slip))
    }

    /// La place la plus proche hors du plan, assez loin pour n'accompagner personne.
    fn aside(&self, slip: usize) -> Rect {
        let own = &self.slips[slip];
        let all = self
            .rooms
            .all
            .iter()
            .copied()
            .chain(self.zones.iter().map(|zone| zone.is));
        let all = all
            .chain(self.cables[1].bounds)
            .chain(self.titles[1].iter().copied());
        let Some(plan) = all.reduce(|one, other| one.union(&other)) else {
            return own.start;
        };
        let plan = plan.expand(NEAR * self.wide + 1.0);
        let (wide, high) = (own.was.width(), own.was.height());
        let at = |x: f64, y: f64| shifted(&own.was, x - own.was.min.x, y - own.was.min.y);
        let corner = own.was.min;
        let within = |place: f64, low: f64, high: f64| place.min(high).max(low);
        // Le long de chaque côté, en face d'où elle était.
        let x = within(corner.x, plan.min.x, (plan.max.x - wide).max(plan.min.x));
        let y = within(corner.y, plan.min.y, (plan.max.y - high).max(plan.min.y));
        let sides = [
            (at(x, plan.min.y - high), 1.0, 0.0),
            (at(plan.min.x - wide, y), 0.0, 1.0),
            (at(plan.max.x, y), 0.0, 1.0),
            (at(x, plan.max.y), 1.0, 0.0),
        ];
        let far = |place: &Rect| (place.min.x - corner.x).hypot(place.min.y - corner.y);
        let is_right = |place: &Rect| self.seems(own, place) <= Seems::Nobody && self.is_free(own, place);
        let found = sides.iter().filter_map(|(place, right, down)| {
            let steps = (0..=ALONG).flat_map(|step| [step, -step]).map(f64::from);
            let mut places = steps.map(|step| shifted(place, step * right * STEP, step * down * STEP));
            places.find(is_right)
        });
        let found = found.min_by(|one, other| far(one).total_cmp(&far(other)));
        found.unwrap_or_else(|| {
            // Des milliers de notes : à droite, de plus en plus bas.
            let lower = (0..).map(|step| at(plan.max.x, plan.min.y + f64::from(step) * STEP));
            let mut lower = lower.take_while(|place| place.max.y <= MAX_COORDINATE);
            lower.find(is_right).unwrap_or(own.start)
        })
    }

    /// La place libre la plus proche dans sa zone. Une note qui en dépassait peut encore en dépasser. Si le plan change de forme, ou si elle
    /// a perdu son équipement, d'abord le long d'un bord et loin de tous : au milieu d'eux, elle aurait l'air de parler de l'un.
    fn inside(&self, slip: &Slip, home: usize) -> Option<Rect> {
        let zone = &self.zones[home];
        let (width, height) = (slip.was.width(), slip.was.height());
        let room = if contains(&zone.was, &slip.was) {
            let room = self.room(home);
            Rect {
                min: room.min,
                max: Point::new(room.max.x - width, room.max.y - height),
            }
        } else {
            shifted(&zone.is.expand(-1.0), -slip.middle.x, -slip.middle.y)
        };
        let (wide, high) = (room.max.x - room.min.x, room.max.y - room.min.y);
        if wide < 0.0 || high < 0.0 {
            return None;
        }
        let corner = slip.rest.min;
        let far = |place: &Rect| (place.min.x - corner.x).hypot(place.min.y - corner.y);
        let scan = |step: f64| {
            let steps = |side: f64| {
                let count = (side / step).floor() as usize;
                (0..=count).map(move |rank| rank as f64 * step).chain([side])
            };
            let (left, top) = (room.min.x - slip.was.min.x, room.min.y - slip.was.min.y);
            let places = steps(wide).flat_map(|x| steps(high).map(move |y| (x, y)));
            let free = places.filter_map(|(x, y)| {
                let place = shifted(&slip.was, x + left, y + top);
                if !self.is_home(slip, &place) || !self.is_free(slip, &place) {
                    return None;
                }
                let seems = self.seems(slip, &place);
                let is_edge = x == 0.0 || y == 0.0 || x == wide || y == high;
                let rank = match seems {
                    Seems::Other => return None,
                    _ if self.keeps && slip.host.is_none() => 0,
                    Seems::Unsure => 2,
                    _ => usize::from(!is_edge),
                };
                Some((rank, far(&place), place))
            });
            free.min_by(|one, other| one.0.cmp(&other.0).then(one.1.total_cmp(&other.1)))
        };
        let coarse = scan(GRID);
        // Un pas plus fin peut trouver mieux qu'une place où l'on hésite.
        let best = match coarse {
            Some(own) if own.0 < 2 => coarse,
            _ => coarse
                .into_iter()
                .chain(scan(STEP))
                .min_by_key(|(rank, ..)| *rank),
        };
        best.map(|(.., place)| place)
    }

    /// Agrandit une zone pleine, vers le bas ou vers la droite, et rend la place ouverte. Celles qui l'entourent s'agrandissent avec
    /// elle. `None` : l'une est verrouillée, ou couvrirait quelqu'un de plus.
    /// `most` : de qui elle peut avoir l'air de parler, au pire.
    fn widen(&mut self, slip: usize, home: usize, most: Seems) -> Option<Rect> {
        let own = &self.slips[slip];
        let (room, frame) = (self.room(home), self.zones[home].is);
        let (wide, high) = (own.was.width(), own.was.height());
        let at = |x: f64, y: f64| shifted(&own.was, x - own.was.min.x, y - own.was.min.y);
        let steps = |low: f64, high: f64, near: f64| {
            let count = ((high - low).max(0.0) / STEP).floor() as i32;
            let mut all: Vec<f64> = (0..=count).map(|step| low + f64::from(step) * STEP).collect();
            all.sort_by(|one, other| (one - near).abs().total_cmp(&(other - near).abs()));
            all
        };
        let (right, down) = (
            steps(room.min.x, room.max.x - wide, own.start.min.x),
            steps(room.min.y, room.max.y - high, own.start.min.y),
        );
        let deeper = (0..DEEPER).map(|step| AIR - INNER + f64::from(step) * STEP);
        let places = deeper.flat_map(|more| {
            let below = right.iter().map(move |x| at(*x, frame.max.y + more));
            let beside = down.iter().map(move |y| at(frame.max.x + more, *y));
            below.chain(beside)
        });
        let mut places = places.filter(|place| self.seems(own, place) <= most && self.is_free(own, place));
        let opened = places.find_map(|place| {
            let mut inner = place;
            let mut frames = Vec::new();
            for zone in &own.homes {
                let before = self.zones[*zone].is;
                let after = before.union(&inner.expand(INNER));
                if after != before {
                    if !self.can_be(*zone, &after) {
                        return None;
                    }
                    frames.push((*zone, after));
                }
                inner = after;
            }
            Some((place, frames))
        });
        let (place, frames) = opened?;
        for (zone, frame) in frames {
            self.zones[zone].is = frame;
            self.grown.push(zone);
        }
        Some(place)
    }

    /// Vrai si cette zone peut prendre ce cadre sans couvrir personne de plus, ni s'en approcher à moins d'un air, ni longer un câble de
    /// plus. Ce qui la serrait déjà ne l'empêche pas de grandir ailleurs.
    fn can_be(&self, zone: usize, after: &Rect) -> bool {
        let own = &self.zones[zone];
        let covers = |frame: &Rect| {
            !frame.intersects(&own.is)
                && (frame.intersects(after) || gap(after, frame) < AIR.min(gap(&own.is, frame)))
        };
        let airy = after.expand(AIR);
        let mut rooms = self.rooms.under(&airy);
        let cables = &self.cables[1];
        let mut zones = self.zones.iter();
        let mut notes = self.slips.iter();
        !own.area.locked
            && after.width().max(after.height()) <= MAX_SIDE
            && cables.skimmed(after) <= cables.skimmed(&own.is) + HAIR
            && !rooms.any(|rank| covers(&self.rooms.all[rank]))
            && !zones.any(|other| covers(&other.is))
            && !notes.any(|slip| slip.is.is_some_and(|is| slip.is_drawn && covers(&is)))
    }

    fn into_notes(self) -> Notes {
        let shifts = self.slips.iter().filter_map(|slip| {
            let is = slip.is?;
            let by = Position {
                x: is.min.x - slip.was.min.x,
                y: is.min.y - slip.was.min.y,
            };
            (by != Position::default()).then_some((slip.rank, by))
        });
        let drawn = || self.slips.iter().filter(|slip| slip.is_drawn);
        let is_apart = |slip: &&Slip| {
            let is = slip.is.unwrap_or(slip.was);
            match slip.host {
                Some(_) => self.seems(slip, &is) != Seems::Own,
                None => slip.homes.is_empty() || !self.is_home(slip, &is) && is != slip.was,
            }
        };
        let follow = drawn().filter(|slip| !is_apart(slip) && slip.is != Some(slip.was));
        let mut grown = self.grown.clone();
        grown.sort_unstable();
        grown.dedup();
        Notes {
            shifts: shifts.collect(),
            follow: follow.count(),
            apart: drawn().filter(is_apart).count(),
            areas: grown
                .into_iter()
                .map(|zone| (zone, self.zones[zone].is))
                .collect(),
        }
    }
}
