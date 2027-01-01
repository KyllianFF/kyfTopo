//! Où poser ce qui arrive sans rien recouvrir : ni un équipement, ni ce qui s'écrit à côté de lui.

use super::magnet::GRID;
use crate::focus::Target;
use crate::session::Session;
use kyf_model::ObjectId;
use kyf_scene::exit::Form;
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
/// Comparaisons faites, au plus, en cherchant case par case : une par équipement regardé. Après, un groupe se pose comme un seul
/// rectangle.
const TRIES: usize = 300_000;
/// La même chose pour un groupe : le rectangle prend la suite.
const TRIES_GROUP: usize = 80_000;
/// Un groupe plus large que cela se cherche par colonnes plus espacées, d'autant.
const WIDE: f64 = 2560.0;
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
    solids: Vec<Solid>,
    cells: HashMap<(i64, i64), Vec<Solid>>,
    /// Des points des câbles qui se voient, et les textes de ces câbles.
    crossings: HashMap<(i64, i64), Vec<Rect>>,
}

impl Taken {
    /// Les équipements de la page, et leurs textes à ce zoom. Un texte trop petit pour s'écrire compte comme au premier zoom où il
    /// s'écrit. `from` : l'équipement à qui l'arrivant se relie.
    pub fn new(session: &Session, from: Option<&ObjectId>) -> Self {
        let mut taken = Self {
            icons: Vec::new(),
            solids: Vec::new(),
            cells: HashMap::new(),
            crossings: HashMap::new(),
        };
        let document = session.sheet();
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
            // Un renvoi se lit comme un texte : rien ne se pose dessus.
            for exit in plan
                .ties
                .exits_of(rank)
                .iter()
                .filter_map(|exit| plan.exit(*exit))
            {
                let near = zoom.max(NAMES_FROM);
                let area = exit.area(exit.form(near).unwrap_or(Form::Arrow), near);
                taken.add(Rect::from_points(moved(area.min), moved(area.max)), EASE_TEXT);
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
        let solid = Solid { place, ease };
        for cell in cells(&place.expand(ease)) {
            self.cells.entry(cell).or_default().push(solid);
        }
        self.solids.push(solid);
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
        let mut tries = if bodies.len() == 1 { TRIES } else { TRIES_GROUP };
        // D'une case à la suivante, c'est souvent le même équipement qui gêne : il se regarde d'abord.
        let mut first = 0;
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
                self.weigh(bodies, by, found, &mut first, &mut tries);
            }
        }
        if tries == 0 {
            // Visé loin de l'écran, il n'y revient pas.
            if fits && seen.intersects(&whole) {
                let seen = Rect { min: low, max: high };
                self.weigh_whole(bodies, &whole, &both(range, &seen), &mut best);
            }
            if best.is_none() {
                self.weigh_whole(bodies, &whole, range, &mut aside);
            }
        }
        best.or(aside).map(|(_, by)| by)
    }

    /// Garde ce décalage s'il ne touche rien et coûte moins que `found`.
    fn weigh(&self, bodies: &[Rect], by: Point, found: &mut Found, first: &mut usize, tries: &mut usize) {
        let mut squeeze = 0.0_f64;
        for rank in std::iter::once(*first).chain(0..bodies.len()) {
            let Some(body) = bodies.get(rank) else {
                continue;
            };
            *tries = tries.saturating_sub(1);
            let Some(own) = self.squeeze(&moved(body, by)) else {
                *first = rank;
                return;
            };
            squeeze = squeeze.max(own);
        }
        let is_askew = by.x != 0.0 && by.y != 0.0;
        let cost = by.x.hypot(by.y) + squeeze * squeeze / SQUEEZE + if is_askew { ASKEW } else { 0.0 };
        if found.is_some_and(|(known, _)| known <= cost) {
            return;
        }
        *tries = tries.saturating_sub(bodies.len());
        let is_crossed = bodies.iter().any(|body| self.is_crossed(&moved(body, by)));
        let cost = cost + if is_crossed { CROSSED } else { 0.0 };
        if found.is_none_or(|(known, _)| cost < known) {
            *found = Some((cost, by));
        }
    }

    /// Essaie les décalages les plus courts qui sortent le groupe entier, comme un seul rectangle, de tout ce qui est pris : à l'aise,
    /// puis serré.
    fn weigh_whole(&self, bodies: &[Rect], whole: &Rect, range: &Rect, found: &mut Found) {
        for by in [true, false]
            .into_iter()
            .filter_map(|eased| self.clear(whole, range, eased))
        {
            self.weigh(bodies, by, found, &mut 0, &mut 0);
        }
    }

    /// Le décalage le plus court, d'un nombre entier de cases, où ce rectangle ne touche rien ; à un centième près de sa largeur, s'il
    /// est grand.
    fn clear(&self, whole: &Rect, range: &Rect, is_eased: bool) -> Option<Point> {
        // Les décalages que chaque place prise interdit, de haut en bas.
        let barred = self.solids.iter().map(|solid| {
            let around = solid.place.expand(if is_eased { solid.ease } else { GAP } + 1e-6);
            Rect {
                min: Point::new(around.min.x - whole.max.x, around.min.y - whole.max.y),
                max: Point::new(around.max.x - whole.min.x, around.max.y - whole.min.y),
            }
        });
        let mut barred: Vec<Rect> = barred.filter(|barred| barred.intersects(range)).collect();
        barred.sort_by(|one, two| one.min.y.total_cmp(&two.min.y));
        let (floor, ceil) = (
            |value: f64| (value / GRID).floor() * GRID,
            |value: f64| (value / GRID).ceil() * GRID,
        );
        // Dans cette colonne, le plus près de zéro, entre les places interdites.
        let nearest = |x: f64| {
            let (mut free, mut best) = (ceil(range.min.y), None::<f64>);
            let last = Rect {
                min: Point::new(x, range.max.y),
                max: Point::new(x, f64::INFINITY),
            };
            for barred in barred.iter().chain([&last]) {
                if x < barred.min.x || x > barred.max.x {
                    continue;
                }
                let end = floor(barred.min.y.min(range.max.y));
                if free <= end {
                    let y = 0.0_f64.clamp(free, end);
                    if best.is_none_or(|known| y.abs() < known.abs()) {
                        best = Some(y);
                    }
                    if end >= 0.0 {
                        break;
                    }
                }
                free = free.max(ceil(barred.max.y));
            }
            best
        };
        let pace = GRID * ((whole.max.x - whole.min.x) / WIDE).ceil().max(1.0);
        let mut best: Found = None;
        for turn in 0_i32.. {
            let away = f64::from(turn) * pace;
            let is_out = away > range.max.x && -away < range.min.x;
            if is_out || best.is_some_and(|(cost, _)| cost <= away) {
                break;
            }
            for x in [away, -away] {
                let y = (range.min.x..=range.max.x).contains(&x).then(|| nearest(x));
                if let Some(y) = y.flatten()
                    && best.is_none_or(|(known, _)| x.hypot(y) < known)
                {
                    best = Some((x.hypot(y), Point::new(x, y)));
                }
            }
        }
        best.map(|(_, by)| by)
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

/// Ce que ces deux rectangles ont en commun.
fn both(one: &Rect, other: &Rect) -> Rect {
    Rect {
        min: Point::new(one.min.x.max(other.min.x), one.min.y.max(other.min.y)),
        max: Point::new(one.max.x.min(other.max.x), one.max.y.min(other.max.y)),
    }
}

fn moved(place: &Rect, by: Point) -> Rect {
    let moved = |point: Point| Point::new(point.x + by.x, point.y + by.y);
    Rect {
        min: moved(place.min),
        max: moved(place.max),
    }
}
