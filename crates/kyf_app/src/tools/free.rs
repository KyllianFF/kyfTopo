//! Où poser ce qui arrive sans rien recouvrir : ni un équipement, ni ce qui s'écrit à côté de lui.

use super::magnet::GRID;
use crate::focus::Target;
use crate::session::Session;
use kyf_model::ObjectId;
use kyf_scene::{NAMES_FROM, Point, Rect, Shape};
use std::collections::HashMap;

/// Ce qui reste au moins entre ce qui arrive et ce qui est là, dans l'unité du plan.
const GAP: f64 = 4.0;
/// Ce que l'on préfère laisser autour d'un équipement : six cases de centre à centre.
const EASE: f64 = 64.0;
/// La même chose autour de celui à qui l'arrivant se relie : les deux ports s'écrivent le long du câble.
const EASE_LINKED: f64 = 104.0;
/// Ce que l'on préfère laisser autour d'un texte.
const EASE_TEXT: f64 = 16.0;
/// Ce qui manque à cet écart coûte son carré, divisé par ceci, comparé à une unité de distance : un peu serré ne coûte presque rien,
/// collé coûte plus qu'aller trois ou quatre places plus loin.
const SQUEEZE: f64 = 8.0;
/// Ce que coûte une place sur un câble ou sur son texte : ils peuvent s'écarter, mais le plan se lit moins bien.
const CROSSED: f64 = 120.0;
/// Ce que coûte une place qui n'est alignée avec rien.
const ASKEW: f64 = 24.0;
/// D'un point d'un câble au suivant : un équipement ne passe pas entre deux.
const PACE: f64 = 24.0;
/// Places essayées, au plus, chacune comptée autant de fois qu'il y a d'équipements à poser. Après, tout va à côté du schéma.
const TRIES: usize = 300_000;
/// Côté d'une case du rangement.
const CELL: f64 = 128.0;

/// Le meilleur décalage trouvé, après ce qu'il coûte.
type Found = Option<(f64, Point)>;

/// Une place prise, et l'écart que l'on préfère lui laisser.
#[derive(Clone, Copy)]
struct Solid {
    place: Rect,
    ease: f64,
}

/// Les places prises dans le plan, rangées par cases : seules les voisines se comparent.
pub(crate) struct Taken {
    /// Les équipements seuls, avec leur centre exact.
    icons: Vec<(Rect, Point)>,
    /// Le rectangle qui les contient toutes.
    whole: Option<Rect>,
    cells: HashMap<(i64, i64), Vec<Solid>>,
    /// Des points des câbles qui se voient, et les textes de ces câbles.
    crossings: HashMap<(i64, i64), Vec<Rect>>,
}

impl Taken {
    /// Les équipements du document, et leurs textes à ce zoom. Un texte trop petit pour s'écrire compte comme au premier zoom où il
    /// s'écrit. `from` : l'équipement à qui l'arrivant se relie.
    pub fn new(session: &Session, from: Option<&ObjectId>) -> Self {
        let mut taken = Self {
            icons: Vec::new(),
            whole: None,
            cells: HashMap::new(),
            crossings: HashMap::new(),
        };
        let document = session.document();
        for device in document.devices() {
            let center = Point::new(device.position.x, device.position.y);
            let icon = Rect::square(center, kyf_layout::side(device.size));
            let is_start = from == Some(&device.id);
            taken.add(icon, if is_start { EASE_LINKED } else { EASE });
            taken.icons.push((icon, center));
        }
        let (plan, zoom) = (session.plan(), session.view().zoom);
        for (rank, shown) in plan.document().devices().iter().enumerate() {
            let Some(device) = document.device(&shown.id) else {
                continue;
            };
            // Tant que le plan n'est pas à jour, les textes suivent leur équipement.
            let (x, y) = (
                device.position.x - shown.position.x,
                device.position.y - shown.position.y,
            );
            let moved = |point: Point| Point::new(point.x + x, point.y + y);
            for item in plan.ties.written(rank) {
                let Some(Shape::Label(label)) = plan.scene().items.get(*item).map(|item| &item.shape) else {
                    continue;
                };
                if zoom < label.until {
                    let area = label.area(zoom.max(label.from).max(NAMES_FROM));
                    taken.add(Rect::from_points(moved(area.min), moved(area.max)), EASE_TEXT);
                }
            }
        }
        taken.cross(session);
        taken
    }

    /// Les câbles et leurs textes, là où l'on regarde : ailleurs, rien ne se pose d'ordinaire.
    fn cross(&mut self, session: &Session) {
        let (plan, zoom, area) = (session.plan(), session.view().zoom, session.free_area());
        let mut add = |place: Rect| {
            for cell in cells(&place).filter(|_| place.intersects(&area)) {
                self.crossings.entry(cell).or_default().push(place);
            }
        };
        for (rank, item) in plan.scene().items.iter().enumerate() {
            if !item.bounds.intersects(&area) || matches!(plan.ties.owner(rank), Some(Target::Device(_))) {
                continue;
            }
            match &item.shape {
                Shape::Label(label) if label.shows(zoom) => add(label.area(zoom)),
                Shape::Path { path, .. } => {
                    for (from, to) in path.segments() {
                        let count = ((to.x - from.x).hypot(to.y - from.y) / PACE).ceil().max(1.0);
                        for step in 0..=count as u32 {
                            let share = f64::from(step) / count;
                            let along = |from: f64, to: f64| from + (to - from) * share;
                            add(Rect::square(
                                Point::new(along(from.x, to.x), along(from.y, to.y)),
                                0.0,
                            ));
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// Vrai si cette place est sur un câble, ou sur son texte.
    fn is_crossed(&self, body: &Rect) -> bool {
        let mut near = cells(body).filter_map(|cell| self.crossings.get(&cell)).flatten();
        near.any(|place| place.intersects(body))
    }

    fn add(&mut self, place: Rect, ease: f64) {
        for cell in cells(&place.expand(ease)) {
            self.cells.entry(cell).or_default().push(Solid { place, ease });
        }
        self.whole = Some(self.whole.map_or(place, |whole| whole.union(&place)));
    }

    /// Ce qui manque à cette place pour être à l'aise. `None` si elle touche quelque chose.
    fn squeeze(&self, body: &Rect) -> Option<f64> {
        let mut most = 0.0_f64;
        for near in cells(body).filter_map(|cell| self.cells.get(&cell)) {
            for solid in near {
                let gap = gap(body, &solid.place);
                if gap < GAP {
                    return None;
                }
                most = most.max(solid.ease - gap);
            }
        }
        Some(most)
    }

    /// Le centre de l'équipement qui est sous ce point, celui du dessus d'abord.
    pub fn under(&self, at: Point) -> Option<Point> {
        let mut icons = self.icons.iter().rev();
        icons
            .find(|(icon, _)| icon.contains(at))
            .map(|(_, center)| *center)
    }

    /// Vrai si rien n'est touché.
    pub fn is_free(&self, bodies: &[Rect]) -> bool {
        bodies.iter().all(|body| self.squeeze(body).is_some())
    }

    /// Le plus petit décalage, d'un nombre entier de cases, qui pose tout cela d'un bloc sans rien toucher : d'abord en entier dans
    /// `seen`, sinon au plus près. Un peu plus loin et à l'aise vaut mieux que tout près et serré. `range` : les décalages permis.
    /// `None` si tout le plan est pris.
    pub fn nearest(&self, bodies: &[Rect], seen: &Rect, range: &Rect) -> Option<Point> {
        let whole = bodies.iter().copied().reduce(|all, one| all.union(&one))?;
        // Ce qu'il faut de décalages pour rester dans `seen`.
        let (low, high) = (
            Point::new(seen.min.x - whole.min.x, seen.min.y - whole.min.y),
            Point::new(seen.max.x - whole.max.x, seen.max.y - whole.max.y),
        );
        let is_seen = |by: Point| by.x >= low.x && by.x <= high.x && by.y >= low.y && by.y <= high.y;
        let fits = low.x <= high.x && low.y <= high.y;
        let sides = [low.x, low.y, high.x, high.y].map(f64::abs);
        let last = if fits {
            sides.into_iter().fold(0.0, f64::max)
        } else {
            0.0
        };
        let (mut best, mut aside): (Found, Found) = (None, None);
        let mut tries = TRIES / bodies.len();
        for turn in 0_i32.. {
            let away = f64::from(turn) * GRID;
            // Plus loin, rien ne peut être meilleur.
            let is_done = |found: Found| found.is_some_and(|(cost, _)| cost <= away);
            if is_done(best) || best.is_none() && away > last && is_done(aside) || tries == 0 {
                break;
            }
            for (right, down) in ring(turn) {
                let by = Point::new(f64::from(right) * GRID, f64::from(down) * GRID);
                tries = tries.saturating_sub(1);
                if !range.contains(by) {
                    continue;
                }
                let found = if is_seen(by) { &mut best } else { &mut aside };
                let distance = by.x.hypot(by.y);
                if found.is_some_and(|(cost, _)| cost <= distance) {
                    continue;
                }
                let places = || bodies.iter().map(|body| moved(body, by));
                let squeeze = places()
                    .map(|body| self.squeeze(&body))
                    .try_fold(0.0_f64, |most, one| Some(most.max(one?)));
                let cost = squeeze.map(|squeeze| {
                    let is_crossed = places().any(|body| self.is_crossed(&body));
                    let is_askew = right != 0 && down != 0;
                    let worse = if is_crossed { CROSSED } else { 0.0 } + if is_askew { ASKEW } else { 0.0 };
                    distance + squeeze * squeeze / SQUEEZE + worse
                });
                if let Some(cost) = cost
                    && found.is_none_or(|(known, _)| cost < known)
                {
                    *found = Some((cost, by));
                }
            }
        }
        let found = best.or(aside).map(|(_, by)| by);
        found.or_else(|| self.outside(&whole, range))
    }

    /// Le plus petit décalage qui sort du rectangle de tout le schéma, d'un seul côté.
    fn outside(&self, whole: &Rect, range: &Rect) -> Option<Point> {
        let all = self.whole?.expand(EASE);
        let steps = |away: f64| (away / GRID).ceil() * GRID;
        let ways = [
            Point::new(steps(all.max.x - whole.min.x), 0.0),
            Point::new(0.0, steps(all.max.y - whole.min.y)),
            Point::new(-steps(whole.max.x - all.min.x), 0.0),
            Point::new(0.0, -steps(whole.max.y - all.min.y)),
        ];
        let ways = ways.into_iter().filter(|by| range.contains(*by));
        ways.min_by(|one, two| one.x.hypot(one.y).total_cmp(&two.x.hypot(two.y)))
    }
}

/// Les cases autour de la place voulue, à cette distance : à droite et en bas d'abord.
fn ring(turn: i32) -> impl Iterator<Item = (i32, i32)> {
    (-turn..=turn).rev().flat_map(move |right| {
        // Sur les deux bords, toute la colonne ; entre eux, ses deux bouts.
        let pace = if right.abs() == turn { 1 } else { 2 * turn };
        let column = (-turn..=turn).rev().step_by(pace.max(1) as usize);
        column.map(move |down| (right, down))
    })
}

fn cells(place: &Rect) -> impl Iterator<Item = (i64, i64)> + use<> {
    let cell = |value: f64| (value / CELL).floor() as i64;
    let (columns, rows) = (
        cell(place.min.x)..=cell(place.max.x),
        cell(place.min.y)..=cell(place.max.y),
    );
    columns.flat_map(move |column| rows.clone().map(move |row| (column, row)))
}

/// L'écart entre deux places, sur l'axe où il est le plus grand. Négatif si elles se recouvrent.
fn gap(one: &Rect, other: &Rect) -> f64 {
    let across = (other.min.x - one.max.x).max(one.min.x - other.max.x);
    let along = (other.min.y - one.max.y).max(one.min.y - other.max.y);
    across.max(along)
}

fn moved(place: &Rect, by: Point) -> Rect {
    let moved = |point: Point| Point::new(point.x + by.x, point.y + by.y);
    Rect {
        min: moved(place.min),
        max: moved(place.max),
    }
}
