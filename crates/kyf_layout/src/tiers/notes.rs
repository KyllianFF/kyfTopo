//! Les notes d'un plan que l'on range : celles d'une zone la suivent, et aucune ne reste sur un équipement, sur un nom, ou dans une zone
//! qui n'est pas la sienne.
//!
//! Une note du dehors ne bouge que si quelqu'un vient dessous. Elle va alors à la place libre la plus proche, à l'écart des câbles s'il y en
//! a une. Dans une zone pleine, c'est la zone qui s'agrandit.

use super::place::Boxes;
use super::zones::{banner, contains, shifted};
use super::{GRID, is_stopped};
use crate::{area_frame, note_frame};
use kyf_model::{Area, Document, MAX_COORDINATE, MAX_SIDE, Position};
use kyf_scene::{Point, Rect, Scene, Shape};
use std::sync::atomic::AtomicBool;

/// Air entre une note et le reste ; entre elle et le bord de sa zone.
const AIR: f64 = 12.0;
const INNER: f64 = 10.0;
/// Jusqu'où chercher, en pas de la grille : d'abord à l'écart des câbles, puis partout.
const CLEAR: i32 = 30;
const REACH: i32 = 60;
/// Un câble se retrouve par morceaux, chacun à peine plus large que lui.
const PIECE: f64 = 60.0;
const CABLE: f64 = 4.0;

/// Ce que deviennent les notes, et les zones agrandies pour elles. Ce qui ne change pas n'y est pas.
#[derive(Debug, Default)]
pub struct Notes {
    /// Le rang de chaque note, et de combien elle bouge.
    pub shifts: Vec<(usize, Position)>,
    /// Le rang de chaque zone, et son nouveau cadre.
    pub areas: Vec<(usize, Rect)>,
}

/// Où vont les notes de `before` quand ses équipements et ses zones sont ceux d'`after`. `middles` : le milieu de chacune, qui dit de
/// quelle zone elle est. `rooms` : voir [`super::occupied`] ; `scene` : le plan d'`after`. `None` : `stop` est passé à vrai.
pub fn notes(
    [before, after]: [&Document; 2],
    middles: &[Position],
    rooms: &[Rect],
    scene: &Scene,
    stop: &AtomicBool,
) -> Option<Notes> {
    let mut page = Page::new([before, after], middles, rooms);
    // Ce qui n'a pas bougé garde sa place : les autres l'évitent.
    let mut order: Vec<usize> = (0..page.slips.len()).collect();
    order.sort_by_key(|slip| page.slips[*slip].start != page.slips[*slip].was);
    let mut waits = Vec::new();
    for slip in order {
        if page.is_well(slip) {
            page.slips[slip].is = Some(page.slips[slip].start);
        } else {
            waits.push(slip);
        }
    }
    if !waits.is_empty() {
        let mut taken = Boxes::default();
        let settled = page.slips.iter().filter_map(|slip| slip.is);
        for own in page.devices.iter().map(|device| device.is).chain(settled) {
            taken.add(own.expand(AIR));
        }
        let cables = cables(scene);
        let around = around();
        for slip in waits {
            if is_stopped(stop) {
                return None;
            }
            let is = page.search(slip, [&taken, &cables], &around);
            taken.add(is.expand(AIR));
            page.slips[slip].is = Some(is);
        }
    }
    Some(page.into_notes())
}

/// Les pas de la grille, du plus proche au plus lointain. À égalité, d'abord vers le bas.
fn around() -> Vec<(i32, i32)> {
    let steps = || -REACH..=REACH;
    let mut all: Vec<(i32, i32)> = steps().flat_map(|x| steps().map(move |y| (x, y))).collect();
    all.sort_by_key(|(x, y)| (x * x + y * y, -y, -x));
    all
}

/// Où passent les câbles.
fn cables(scene: &Scene) -> Boxes {
    let mut all = Boxes::default();
    for item in &scene.items {
        let Shape::Path { path, .. } = &item.shape else {
            continue;
        };
        for (from, to) in path.segments() {
            let pieces = ((to.x - from.x).hypot(to.y - from.y) / PIECE).ceil().max(1.0);
            let at = |share: f64| {
                let share = share / pieces;
                Point::new(from.x + share * (to.x - from.x), from.y + share * (to.y - from.y))
            };
            for piece in 0..pieces as usize {
                let piece = piece as f64;
                all.add(Rect::from_points(at(piece), at(piece + 1.0)).expand(CABLE));
            }
        }
    }
    all
}

/// Ce qu'occupe un équipement avec ce qui s'écrit autour, avant et après.
struct Body {
    was: Position,
    is: Rect,
    has_moved: bool,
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
    /// Son cadre avant, celui où elle arrive en suivant sa zone, et celui qu'elle prend.
    was: Rect,
    start: Rect,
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
    devices: Vec<Body>,
    zones: Vec<Zone<'a>>,
    slips: Vec<Slip>,
    grown: Vec<usize>,
}

impl<'a> Page<'a> {
    fn new([before, after]: [&'a Document; 2], middles: &[Position], rooms: &[Rect]) -> Self {
        let pairs = before.devices().iter().zip(after.devices()).zip(rooms);
        let devices = pairs.map(|((from, to), room)| Body {
            was: from.position,
            is: shifted(room, to.position.x, to.position.y),
            has_moved: from.position != to.position,
        });
        let pairs = before.areas().iter().zip(after.areas());
        let zones = pairs.map(|(from, to)| Zone {
            area: from,
            was: area_frame(from).rect,
            is: area_frame(to).rect,
        });
        let mut page = Self {
            devices: devices.collect(),
            zones: zones.collect(),
            slips: Vec::new(),
            grown: Vec::new(),
        };
        let places: Vec<Position> = after.devices().iter().map(|device| device.position).collect();
        for (rank, (note, middle)) in before.notes().iter().zip(middles).enumerate() {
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
            let start = match homes.first() {
                Some(home) => page.follow(*home, &was, *middle, &places),
                None => was,
            };
            page.slips.push(Slip {
                rank,
                homes,
                was,
                start,
                is: None,
                middle: Point::new(middle.x - corner.x, middle.y - corner.y),
                is_drawn: frame.is_some(),
            });
        }
        page
    }

    /// Où arrive une note qui suit cette zone. À côté de tous ses équipements, elle reste aussi loin du bord qu'elle longe ; parmi eux, elle
    /// va comme leur milieu.
    fn follow(&self, home: usize, was: &Rect, middle: Position, places: &[Position]) -> Rect {
        let zone = &self.zones[home];
        let inside = self.devices.iter().zip(places);
        let inside = inside.filter(|(device, _)| zone.area.holds(device.was));
        let moves: Vec<(Position, Position)> = inside.map(|(device, to)| (device.was, *to)).collect();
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
        // Posée exprès sur un équipement qui n'a pas bougé non plus, elle y reste.
        let mut devices = self.devices.iter();
        if devices.any(|device| device.is.intersects(start) && (device.has_moved || !stays)) {
            return false;
        }
        let is_home = own
            .homes
            .iter()
            .all(|home| self.zones[*home].was == self.zones[*home].is)
            && stays;
        let mut others = self.slips.iter();
        (is_home || self.is_home(own, start))
            && !self.meets(own, start)
            && !others.any(|other| {
                let meets = other.is.is_some_and(|is| is.intersects(start));
                other.is_drawn && meets && !other.was.intersects(&own.was)
            })
    }

    /// Une place libre pour cette note.
    fn search(&mut self, slip: usize, [taken, cables]: [&Boxes; 2], around: &[(i32, i32)]) -> Rect {
        let own = &self.slips[slip];
        if let Some(home) = own.homes.first().copied() {
            if let Some(found) = self.inside(own, home, [taken, cables]) {
                return found;
            }
            if let Some(found) = self.widen(slip, home, taken) {
                return found;
            }
        }
        // Dehors : sans zone à elle, ou faute de place dans la sienne.
        let own = &self.slips[slip];
        let is_free = |frame: &Rect| {
            let bounds = [frame.min.x, frame.min.y, frame.max.x, frame.max.y];
            let mut zones = self.zones.iter();
            bounds.iter().all(|side| side.abs() <= MAX_COORDINATE)
                && !zones.any(|zone| zone.is.expand(AIR).intersects(frame))
                && !taken.touches(frame)
        };
        let near = |reach: i32| {
            let steps = around
                .iter()
                .filter(move |(x, y)| x.abs() <= reach && y.abs() <= reach);
            steps.map(|(x, y)| shifted(&own.start, f64::from(*x) * GRID, f64::from(*y) * GRID))
        };
        let clear = near(CLEAR).find(|frame| !cables.touches(frame) && is_free(frame));
        let found = clear.or_else(|| near(REACH).find(is_free));
        found.unwrap_or_else(|| {
            // À droite de tout, puis de plus en plus bas.
            let notes = self.slips.iter().filter_map(|slip| slip.is);
            let all = self.devices.iter().map(|device| device.is).chain(notes);
            let all = all.chain(self.zones.iter().map(|zone| zone.is));
            let right = all.fold(f64::NEG_INFINITY, |right, own| right.max(own.max.x));
            let side = shifted(&own.start, right + 2.0 * AIR - own.start.min.x, 0.0);
            let mut lower = (0..).map(|step| shifted(&side, 0.0, f64::from(step) * GRID));
            let found = lower.find(|frame| is_free(frame) || frame.max.y > MAX_COORDINATE);
            found.filter(is_free).unwrap_or(own.start)
        })
    }

    /// La place libre la plus proche dans sa zone.
    fn inside(&self, slip: &Slip, home: usize, [taken, cables]: [&Boxes; 2]) -> Option<Rect> {
        let room = self.room(home);
        let (wide, high) = (room.width() - slip.was.width(), room.height() - slip.was.height());
        if wide < 0.0 || high < 0.0 {
            return None;
        }
        let steps = |side: f64| {
            let count = (side / GRID).floor() as usize;
            (0..=count).map(|step| step as f64 * GRID).chain([side])
        };
        let corner = slip.start.min;
        let mut places: Vec<Rect> = steps(wide)
            .flat_map(|x| steps(high).map(move |y| (x, y)))
            .map(|(x, y)| {
                shifted(
                    &slip.was,
                    x + room.min.x - slip.was.min.x,
                    y + room.min.y - slip.was.min.y,
                )
            })
            .collect();
        let far = |place: &Rect| (place.min.x - corner.x).hypot(place.min.y - corner.y);
        places.sort_by(|one, other| far(one).total_cmp(&far(other)));
        let is_free =
            |place: &&Rect| !taken.touches(place) && !self.meets(slip, place) && self.is_home(slip, place);
        let mut clear = places.iter().filter(|place| !cables.touches(place));
        clear
            .find(is_free)
            .or_else(|| places.iter().find(is_free))
            .copied()
    }

    /// Agrandit une zone pleine, vers le bas puis vers la droite, et rend la place ouverte. Celles qui l'entourent s'agrandissent avec
    /// elle. `None` : l'une est verrouillée, ou couvrirait quelqu'un de plus.
    fn widen(&mut self, slip: usize, home: usize, taken: &Boxes) -> Option<Rect> {
        let own = &self.slips[slip];
        let (room, frame) = (self.room(home), self.zones[home].is);
        let (wide, high) = (own.was.width(), own.was.height());
        let within = |place: f64, low: f64, high: f64| place.min(high).max(low);
        let at = |x: f64, y: f64| shifted(&own.was, x - own.was.min.x, y - own.was.min.y);
        let below = at(
            within(own.start.min.x, room.min.x, room.max.x - wide),
            frame.max.y + AIR - INNER,
        );
        let beside = at(
            frame.max.x + AIR - INNER,
            within(own.start.min.y, room.min.y, room.max.y - high),
        );
        let opened = [below, beside].into_iter().find_map(|place| {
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
            (!taken.touches(&place)).then_some((place, frames))
        });
        let (place, frames) = opened?;
        for (zone, frame) in frames {
            self.zones[zone].is = frame;
            self.grown.push(zone);
        }
        Some(place)
    }

    /// Vrai si cette zone peut prendre ce cadre sans couvrir personne de plus.
    fn can_be(&self, zone: usize, after: &Rect) -> bool {
        let own = &self.zones[zone];
        let covers = |frame: &Rect| frame.intersects(after) && !frame.intersects(&own.is);
        let mut devices = self.devices.iter();
        let mut zones = self.zones.iter();
        let mut notes = self.slips.iter();
        !own.area.locked
            && after.width().max(after.height()) <= MAX_SIDE
            && !devices.any(|device| covers(&device.is))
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
        let mut grown = self.grown.clone();
        grown.sort_unstable();
        grown.dedup();
        Notes {
            shifts: shifts.collect(),
            areas: grown
                .into_iter()
                .map(|zone| (zone, self.zones[zone].is))
                .collect(),
        }
    }
}
