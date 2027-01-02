//! Les zones de la page : où elles sont en ce moment, ce que l'on en vise, et ce que le plan n'en montre pas encore.
//!
//! Un cadre se dessine sans calcul : ce qui change d'une zone se voit donc tout de suite, sans attendre le plan. Il est alors dans
//! [`Session::late_frames`] et [`Session::late_titles`], et le plan n'en montre plus rien.

use super::{Live, Session};
use crate::focus::Target;
use kyf_edit::SMALLEST_AREA;
use kyf_model::{Area, ObjectId, fold};
use kyf_scene::area::AreaTitle;
use kyf_scene::{Item, Point, Rect, Shape};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Le bord d'une zone se prend jusqu'à cette distance, de chaque côté, en pixels d'écran.
const GRAB: f64 = 6.0;
/// Une poignée se prend jusqu'à cette distance de son milieu, en pixels d'écran.
const REACH: f64 = 12.0;
/// Un côté plus court à l'écran n'a de poignées qu'à ses deux bouts.
const ROOM: f64 = 72.0;

/// Une poignée d'une zone ou d'une note choisie : un coin, ou le milieu d'un côté.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Handle {
    /// -1 à gauche, 1 à droite, 0 au milieu.
    pub x: i8,
    /// -1 en haut, 1 en bas, 0 au milieu.
    pub y: i8,
}

impl Handle {
    /// Les huit, de gauche à droite puis de haut en bas.
    pub const ALL: [Self; 8] = [
        Self { x: -1, y: -1 },
        Self { x: 0, y: -1 },
        Self { x: 1, y: -1 },
        Self { x: -1, y: 0 },
        Self { x: 1, y: 0 },
        Self { x: -1, y: 1 },
        Self { x: 0, y: 1 },
        Self { x: 1, y: 1 },
    ];
    /// Les deux d'une note.
    pub const SIDES: [Self; 2] = [Self { x: -1, y: 0 }, Self { x: 1, y: 0 }];
    /// Le coin du bas, à droite : celui que poussent les flèches.
    pub const LAST: Self = Self { x: 1, y: 1 };

    fn place(self, rect: &Rect) -> Point {
        let along =
            |side: i8, low: f64, high: f64| f64::midpoint(low, high) + f64::from(side) * (high - low) / 2.0;
        Point::new(
            along(self.x, rect.min.x, rect.max.x),
            along(self.y, rect.min.y, rect.max.y),
        )
    }

    /// Ce rectangle, dont ce côté va à `to` sans sortir des largeurs d'une note : le côté d'en face ne bouge pas.
    pub(crate) fn widen(self, rect: &Rect, to: Point) -> Rect {
        let mut own = *rect;
        if self.x < 0 {
            own.min.x = own.max.x - super::notes::allowed(own.max.x - to.x);
        } else {
            own.max.x = own.min.x + super::notes::allowed(to.x - own.min.x);
        }
        own
    }

    /// Ce rectangle, dont ce coin ou ce côté va à `to`. Jamais plus petit que permis : le côté d'en face ne bouge pas.
    pub(crate) fn pull(self, rect: &Rect, to: Point) -> Rect {
        let axis = |side: i8, low: f64, high: f64, to: f64| match side {
            0 => (low, high),
            -1 => (to.min(high - SMALLEST_AREA.min(high - low)), high),
            _ => (low, to.max(low + SMALLEST_AREA.min(high - low))),
        };
        let (left, right) = axis(self.x, rect.min.x, rect.max.x, to.x);
        let (top, bottom) = axis(self.y, rect.min.y, rect.max.y, to.y);
        Rect {
            min: Point::new(left, top),
            max: Point::new(right, bottom),
        }
    }
}

/// Une zone trouvée.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FoundArea<'a> {
    /// La zone.
    pub area: &'a Area,
    /// Sa page, si ce n'est pas celle que l'on regarde.
    pub page: Option<usize>,
}

/// Ce que le plan ne montre pas encore des zones et des notes, ou plus à leur place.
#[derive(Default)]
pub(super) struct Late {
    frames: Vec<Item>,
    titles: Vec<Item>,
    /// Leurs rangs dans le plan, et ceux des zones parties.
    aside: Vec<usize>,
    /// Les notes, de même.
    pub(super) notes: Vec<Item>,
    notes_aside: Vec<usize>,
    /// La zone ou la note dont on tire un bord, et sa place du moment.
    pub(super) reshaped: Option<(ObjectId, Rect)>,
    /// La note qui s'écrit en ce moment, dans le champ.
    pub(super) hidden: Option<ObjectId>,
}

impl Late {
    pub(super) fn aside(&self) -> impl Iterator<Item = Target> {
        let areas = self.aside.iter().copied().map(Target::Area);
        areas.chain(self.notes_aside.iter().copied().map(Target::Note))
    }
}

/// Ce que ces deux places ont en commun, en pixels.
pub(super) fn common(one: &Rect, other: &Rect) -> f64 {
    let width = one.max.x.min(other.max.x) - one.min.x.max(other.min.x);
    let height = one.max.y.min(other.max.y) - one.min.y.max(other.min.y);
    width.max(0.0) * height.max(0.0)
}

/// La place d'une zone dans le plan.
pub(crate) fn rect(area: &Area) -> Rect {
    kyf_layout::area_frame(area).rect
}

impl Session {
    /// Une zone de la page.
    pub fn area(&self, id: &ObjectId) -> Option<&Area> {
        let find = || self.sheet.areas().iter().find(|area| area.id == *id);
        self.known_area(id).or_else(find)
    }

    /// La même chose, sans la chercher une par une : `None` aussi si le plan ne la connaît pas encore à ce rang.
    pub(super) fn known_area(&self, id: &ObjectId) -> Option<&Area> {
        let area = self.sheet.areas().get(*self.plan.areas.get(id)?)?;
        (area.id == *id).then_some(area)
    }

    /// La zone choisie, si elle est seule.
    pub fn selected_area(&self) -> Option<&Area> {
        self.area(self.alone()?)
    }

    /// Les zones choisies, dans l'ordre du schéma.
    pub fn selected_areas(&self) -> Vec<&Area> {
        if self.sheet.areas().is_empty() {
            return Vec::new();
        }
        let chosen: HashSet<&ObjectId> = self.selection.iter().collect();
        let areas = self.sheet.areas().iter();
        areas.filter(|area| chosen.contains(&area.id)).collect()
    }

    /// Ce que contiennent ces zones, sans elles : tout ce dont le centre est dedans, verrouillé ou non.
    pub fn inside(&self, ids: &[ObjectId]) -> Vec<ObjectId> {
        if self.sheet.areas().is_empty() {
            return Vec::new();
        }
        kyf_edit::inside(&self.sheet, ids)
    }

    /// Ce qui se voit dans ces zones, et que l'on peut donc choisir.
    pub fn content(&self, ids: &[ObjectId]) -> Vec<ObjectId> {
        let mut all = self.inside(ids);
        all.retain(|id| self.note(id).is_none_or(kyf_layout::is_drawn));
        all
    }

    /// Ces objets, avec ce que contiennent les zones parmi eux : ce qui bouge ensemble. Une zone verrouillée ne bouge pas : elle n'emporte
    /// rien.
    pub fn with_inside(&self, ids: &[ObjectId]) -> Vec<ObjectId> {
        let free = ids
            .iter()
            .filter(|id| self.area(id).is_some_and(|area| !area.locked));
        let free: Vec<ObjectId> = free.cloned().collect();
        let mut all = ids.to_vec();
        let known: HashSet<&ObjectId> = ids.iter().collect();
        all.extend(self.inside(&free).into_iter().filter(|id| !known.contains(id)));
        all
    }

    /// Les zones entières dans cette place du plan, dans l'ordre du document.
    pub fn areas_in(&self, place: &Rect) -> Vec<ObjectId> {
        let inside = |area: &&Area| {
            let own = rect(area);
            place.contains(own.min) && place.contains(own.max)
        };
        let areas = self.sheet.areas().iter().filter(inside);
        let areas = areas.filter(|area| !self.hides(area.id.as_str()));
        areas.map(|area| area.id.clone()).collect()
    }

    /// Cherche des zones par leur nom, sur toutes les pages, comme [`Session::search`].
    pub fn search_areas(&self, text: &str, limit: usize) -> Vec<FoundArea<'_>> {
        let wanted = fold(text.trim());
        if wanted.is_empty() {
            return Vec::new();
        }
        let areas = self.document.areas().iter().map(|area| (fold(&area.name), area));
        let mut found: Vec<(bool, &Area)> = areas
            .filter(|(name, _)| name.contains(wanted.as_str()))
            .map(|(name, area)| (!name.starts_with(wanted.as_str()), area))
            .collect();
        found.sort_by_key(|(is_later, _)| *is_later);
        found.truncate(limit);
        let page = |area: &Area| {
            let page = self.document.page_rank(area.page.as_ref())?;
            (page != self.page()).then_some(page)
        };
        let found = found.into_iter().map(|(_, area)| FoundArea {
            area,
            page: page(area),
        });
        found.collect()
    }

    /// Choisit une zone et la montre, en allant à sa page si elle n'est pas sur celle-ci. Plus grande que l'écran, elle se voit en entier.
    pub fn reveal_area(&mut self, id: &ObjectId) {
        if self.area(id).is_none() {
            let all = self.document.areas().iter();
            let page = all.clone().find(|area| area.id == *id);
            let Some(page) = page.and_then(|area| self.document.page_rank(area.page.as_ref())) else {
                return;
            };
            self.go_to_page(page);
        }
        let Some(place) = self.area(id).map(rect) else {
            return;
        };
        self.uncover([id]);
        self.look_closer(&place);
        self.select_only([id.clone()]);
    }

    /// Met cette place du plan au milieu, assez près pour lire son texte. Plus grande que l'écran, elle se voit en entier.
    pub(super) fn look_closer(&mut self, place: &Rect) {
        let free = self.free_area();
        let share = (free.width() / place.width()).min(free.height() / place.height()) * 0.9;
        let zoom = self.view.zoom;
        // Son titre se lit, et elle tient.
        let wanted = zoom.max(if zoom < kyf_scene::NAMES_FROM { 1.0 } else { zoom });
        self.change_zoom(wanted.min(zoom * share).max(kyf_scene::MIN_ZOOM));
        self.look_at(place.center(), self.middle());
    }

    /// La place d'une zone dans le plan en ce moment : le geste en cours compte.
    pub(crate) fn rect_of_area(&self, area: &Area) -> Rect {
        if let Some((_, own)) = self.late.reshaped.as_ref().filter(|(id, _)| *id == area.id) {
            return *own;
        }
        let own = rect(area);
        let moves = self.live().is_some_and(|live| live.touches(&area.id));
        let by = self.dragged().filter(|_| moves).unwrap_or_default();
        let moved = |point: Point| Point::new(point.x + by.x, point.y + by.y);
        Rect::from_points(moved(own.min), moved(own.max))
    }

    /// La même chose, à l'écran.
    pub fn place_of_area(&self, area: &Area) -> Rect {
        self.view.rect_to_screen(&self.rect_of_area(area))
    }

    /// Où se lit le titre d'une zone, à l'écran ; `None` s'il ne s'écrit pas.
    pub fn title_place(&self, area: &Area) -> Option<Rect> {
        let near = self.plan.index.candidates(&self.rect_of_area(area));
        let mut items = near.filter_map(|rank| self.scene().items.get(rank));
        let title =
            items.find(|item| matches!(item.shape, Shape::Title(_)) && *item.object == *area.id.as_str());
        title?.on_screen(&self.view)
    }

    /// Comme [`Session::hidden_by`], pendant un déplacement : ce qui suit le pointeur compte là où on le voit.
    pub fn hidden_in_motion(&self, panel: &Rect) -> (f64, f64) {
        let (mut devices, mut names) = self.hidden_by(panel);
        let Some(live) = self.live() else {
            return (devices, names);
        };
        for device in self.sheet.devices().iter().filter(|own| live.touches(&own.id)) {
            devices += common(&self.place_of_device(device), panel);
        }
        for (item, _, by) in self.carried() {
            let by = Point::new(by.x * self.view.zoom, by.y * self.view.zoom);
            let moved = |point: Point| Point::new(point.x + by.x, point.y + by.y);
            if let Some(own) = item.on_screen(&self.view) {
                names += common(&Rect::from_points(moved(own.min), moved(own.max)), panel);
            }
        }
        for own in self
            .late
            .titles
            .iter()
            .filter_map(|item| item.on_screen(&self.view))
        {
            names += common(&own, panel);
        }
        (devices, names)
    }

    /// Vrai si l'on tire un bord d'une zone ou d'une note.
    pub fn is_reshaping(&self) -> bool {
        self.late.reshaped.is_some()
    }

    /// Montre cette zone ou cette note à cette place, sans rien changer encore. `None` : chacune est où dit le schéma.
    pub(crate) fn reshape(&mut self, area: Option<(ObjectId, Rect)>) {
        let area = area.map(|(id, rect)| {
            let rect = self.note(&id).map_or(rect, |note| self.held(note, rect));
            (id, rect)
        });
        if self.late.reshaped != area {
            self.late.reshaped = area;
            self.look_again();
        }
    }

    /// La zone ou la note dont on tire un bord, et sa place.
    pub(crate) fn take_reshaped(&self) -> Option<(ObjectId, Rect)> {
        self.late.reshaped.clone()
    }

    /// Les cadres à dessiner sous tout le reste : ceux que le plan ne montre pas là où ils sont.
    pub fn late_frames(&self) -> &[Item] {
        &self.late.frames
    }

    /// Leurs titres, à dessiner par-dessus les câbles.
    pub fn late_titles(&self) -> &[Item] {
        &self.late.titles
    }

    /// Refait la liste de ce que le plan ne montre pas encore des zones et des notes.
    pub(super) fn redraw_areas(&mut self) {
        let mut late = Late::default();
        if self.live().is_some() || self.late.reshaped.is_some() || self.seen != self.plan.version() {
            late = self.late_areas();
        }
        (late.notes, late.notes_aside) = self.redraw_notes();
        late.reshaped = self.late.reshaped.take();
        late.hidden = self.late.hidden.take();
        self.late = late;
    }

    fn late_areas(&self) -> Late {
        let mut late = Late::default();
        let shown = self.plan.document().areas();
        if shown.is_empty() && self.sheet.areas().is_empty() {
            return late;
        }
        let titles = self.scene().items.iter().filter_map(|item| match &item.shape {
            Shape::Title(title) => Some((&*item.object, &**title)),
            _ => None,
        });
        let titles: HashMap<&str, &AreaTitle> = titles.collect();
        let is_touched = |id: &ObjectId| {
            let reshaped = self.late.reshaped.as_ref().is_some_and(|(own, _)| own == id);
            reshaped || self.drag.is_some() && self.live().is_some_and(|live: &Live| live.touches(id))
        };
        let mut still = vec![false; shown.len()];
        let mut frames = Vec::new();
        for area in self.sheet.areas() {
            if self.hides(area.id.as_str()) {
                continue;
            }
            let rank = self.plan.areas.get(&area.id).copied();
            let is_same = rank
                .and_then(|rank| shown.get(rank))
                .is_some_and(|own| own == area);
            if let Some(known) = rank.and_then(|rank| still.get_mut(rank))
                && is_same
                && !is_touched(&area.id)
            {
                *known = true;
                continue;
            }
            let mut frame = kyf_layout::area_frame(area);
            frame.rect = self.rect_of_area(area);
            let object: Arc<str> = Arc::from(area.id.as_str());
            if let Some(title) = title(area, &frame, titles.get(area.id.as_str()).copied()) {
                late.titles.push(Item::title(Arc::clone(&object), title));
            }
            frames.push((
                frame.rect.width() * frame.rect.height(),
                Item::area(object, frame),
            ));
        }
        frames.sort_by(|(one, _), (other, _)| other.total_cmp(one));
        late.frames = frames.into_iter().map(|(_, item)| item).collect();
        let gone = still.iter().enumerate().filter(|(_, is_still)| !**is_still);
        late.aside = gone.map(|(rank, _)| rank).collect();
        late
    }

    /// Le titre sous ce point et sa place, s'il est coupé à la largeur de sa zone.
    pub(super) fn entire_title(&self, point: Point) -> Option<(Rect, &str)> {
        let near = Rect::square(self.view.to_plan(point), 0.0);
        let titles = self.plan.index.candidates(&near);
        let titles = titles.filter(|rank| {
            let owner = self.plan.ties.owner(*rank);
            owner.is_none_or(|own| !self.is_beyond(own))
        });
        let titles = titles.filter_map(|rank| match &self.scene().items.get(rank)?.shape {
            Shape::Title(title) => Some((self.view.title(title, true)?, title)),
            _ => None,
        });
        let mut cut = titles.filter(|(placed, title)| {
            placed.place.contains(point) && placed.name.text() != title.name.text()
        });
        cut.next()
            .map(|(placed, title)| (placed.place, title.name.text()))
    }

    /// La zone dont le titre est sous ce point, la plus petite d'abord.
    pub(super) fn title_at(&self, point: Point) -> Option<Target> {
        self.area_under(point, 0.0, |item| {
            let place = matches!(item.shape, Shape::Title(_)).then(|| item.on_screen(&self.view));
            place.flatten().is_some_and(|place| place.contains(point))
        })
    }

    /// La zone dont le bord passe sous ce point, la plus petite d'abord.
    pub(super) fn edge_at(&self, point: Point) -> Option<Target> {
        let (at, reach) = (self.view.to_plan(point), GRAB / self.view.zoom);
        self.area_under(point, GRAB, |item| match &item.shape {
            Shape::Area(frame) => frame.is_edge(at, reach),
            _ => false,
        })
    }

    fn area_under(&self, point: Point, reach: f64, holds: impl Fn(&Item) -> bool) -> Option<Target> {
        let near = Rect::square(self.view.to_plan(point), 2.0 * reach / self.view.zoom);
        let found = self.plan.index.candidates(&near).filter(|rank| {
            let item = self.scene().items.get(*rank);
            item.is_some_and(&holds)
        });
        // Les plus petites sont les dernières.
        let found = found.filter_map(|rank| self.owner(rank));
        let found = found.filter(|target| !self.is_fixed(*target));
        found.filter(|target| matches!(target, Target::Area(_))).last()
    }

    /// Les poignées de la zone choisie, et leur place à l'écran : elle est seule à l'être, et n'est pas verrouillée. Une note n'en a que
    /// deux, sur ses côtés : sa hauteur suit son texte.
    pub fn handles(&self) -> Vec<(Handle, Point)> {
        if let Some(note) = self.selected_note() {
            let is_free = self.changes() && self.drag.is_none() && self.late.hidden.is_none();
            let Some(place) = self.place_of_note(note).filter(|_| is_free) else {
                return Vec::new();
            };
            return Handle::SIDES.map(|side| (side, side.place(&place))).to_vec();
        }
        let area = self.selected_area().filter(|area| !area.locked && self.changes());
        let Some(area) = area.filter(|_| self.drag.is_none()) else {
            return Vec::new();
        };
        let place = self.place_of_area(area);
        let has_room = |handle: &Handle| {
            (handle.x != 0 || place.width() >= ROOM) && (handle.y != 0 || place.height() >= ROOM)
        };
        let handles = Handle::ALL.into_iter().filter(has_room);
        handles.map(|handle| (handle, handle.place(&place))).collect()
    }

    /// La poignée que prendrait un appui là.
    pub fn handle_at(&self, point: Point) -> Option<Handle> {
        let gap = |place: &Point| (place.x - point.x).abs().max((place.y - point.y).abs());
        let near = self
            .handles()
            .into_iter()
            .map(|(handle, place)| (gap(&place), handle));
        let near = near.filter(|(gap, _)| *gap <= REACH);
        near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, handle)| handle)
    }
}

/// Le titre d'une zone que le plan ne montre pas encore ainsi. `known` : celui qu'il en montre, dont il garde les zooms.
fn title(area: &Area, frame: &kyf_scene::area::AreaFrame, known: Option<&AreaTitle>) -> Option<AreaTitle> {
    if area.name.is_empty() && !area.locked {
        return None;
    }
    let Some(known) = known else {
        return Some(AreaTitle {
            corner: frame.corner(),
            ..AreaTitle::new(frame.rect, &area.name, frame.token, area.locked)
        });
    };
    let is_same =
        known.locked == area.locked && known.name.text() == area.name && known.name.token() == frame.token;
    let mut title = if is_same {
        known.clone()
    } else {
        let mut inside = known.inside.to_vec();
        if let Some(own) = inside.last_mut() {
            *own = frame.token;
        }
        AreaTitle {
            inside: inside.into(),
            above: Arc::clone(&known.above),
            from: known.from,
            inside_from: known.inside_from,
            inside_until: known.inside_until,
            ..AreaTitle::new(frame.rect, &area.name, frame.token, area.locked)
        }
    };
    (title.frame, title.corner) = (frame.rect, frame.corner());
    Some(title)
}
