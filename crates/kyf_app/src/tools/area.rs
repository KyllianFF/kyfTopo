//! L'outil Zone : tracer un cadre, le déplacer avec ce qu'il contient, en tirer un bord.

use super::magnet::{on_grid, round};
use super::select::START;
use crate::area_texts;
use crate::session::{Handle, Refused, Session};
use crate::texts::Notice;
use kyf_edit::{AreaCommand, Command, Report, SMALLEST_AREA};
use kyf_model::{AreaKind, AreaShape, Extent, MAX_COORDINATE, ObjectId, Position};
use kyf_scene::{Point, Rect, Shape};

/// La taille d'une zone posée d'un clic.
pub const ORDINARY: Extent = Extent {
    width: 288.0,
    height: 192.0,
};
/// Ce que laisse une zone autour de ce qu'elle entoure, et au-dessus, pour son titre.
const AROUND: (f64, f64) = (24.0, 40.0);

/// L'outil armé : ce que tracera le prochain geste.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pattern {
    /// La sorte.
    pub kind: AreaKind,
    /// La forme.
    pub shape: AreaShape,
}

impl Default for Pattern {
    fn default() -> Self {
        Self {
            kind: AreaKind::Zone,
            shape: AreaShape::Rectangle,
        }
    }
}

/// Un cadre que l'on trace, par ses deux coins dans le plan.
pub struct Trace {
    /// Où l'on a appuyé, à l'écran.
    pressed: Point,
    from: Point,
    to: Point,
    /// Vrai dès que le pointeur est allé assez loin.
    has_begun: bool,
}

/// Un point du plan, sur la grille sauf si Alt est tenue.
pub(super) fn snapped(point: Point, is_free: bool) -> Point {
    let axis = if is_free { round } else { on_grid };
    Point::new(axis(point.x), axis(point.y))
}

impl Trace {
    pub fn new(at: Point, is_free: bool, session: &Session) -> Self {
        let from = snapped(session.view().to_plan(at), is_free);
        Self {
            pressed: at,
            from,
            to: from,
            has_begun: false,
        }
    }

    pub fn follow(&mut self, at: Point, is_free: bool, session: &Session) {
        self.has_begun |= (at.x - self.pressed.x).hypot(at.y - self.pressed.y) > START;
        self.to = snapped(session.view().to_plan(at), is_free);
    }

    /// Le cadre, une fois commencé.
    pub fn frame(&self) -> Option<Rect> {
        self.has_begun.then(|| Rect::from_points(self.from, self.to))
    }

    /// Pose la zone. D'un clic, ou trop petite, elle a sa taille ordinaire, autour du point visé.
    pub fn release(&self, pattern: Pattern, session: &mut Session) -> Result<Option<ObjectId>, Refused> {
        let frame = self.frame();
        let is_large = |frame: &Rect| frame.width() >= SMALLEST_AREA && frame.height() >= SMALLEST_AREA;
        match frame.filter(is_large) {
            Some(frame) => add(pattern, frame, session),
            None => {
                let middle = frame.map_or(self.from, |frame| frame.center());
                add(pattern, ordinary(middle), session)
            }
        }
    }
}

/// Une zone de taille ordinaire autour de ce point, ses bords sur la grille.
fn ordinary(middle: Point) -> Rect {
    let corner = Point::new(middle.x - ORDINARY.width / 2.0, middle.y - ORDINARY.height / 2.0);
    let corner = snapped(corner, false);
    Rect::from_points(
        corner,
        Point::new(corner.x + ORDINARY.width, corner.y + ORDINARY.height),
    )
}

fn placed(rect: &Rect) -> (Position, Extent) {
    let middle = rect.center();
    let size = Extent {
        width: rect.width(),
        height: rect.height(),
    };
    (
        Position {
            x: middle.x,
            y: middle.y,
        },
        size,
    )
}

/// Pose une zone à cette place ; elle est alors choisie.
fn add(pattern: Pattern, rect: Rect, session: &mut Session) -> Result<Option<ObjectId>, Refused> {
    let (at, size) = placed(&rect);
    let done = session.play(&Command::Areas(AreaCommand::Add {
        kind: pattern.kind,
        shape: pattern.shape,
        name: area_texts::kind(pattern.kind).to_owned(),
        at,
        size,
    }))?;
    Ok(done.and_then(|report| report.drawn.into_iter().next()))
}

/// Pose une zone ordinaire au milieu de ce qui se voit.
pub fn pose(pattern: Pattern, session: &mut Session) -> Result<Option<ObjectId>, Refused> {
    add(pattern, ordinary(session.free_area().center()), session)
}

/// Ce qu'entourerait une zone : les équipements choisis et leurs noms, et les zones choisies. `None` sans équipement.
pub fn surrounded(session: &Session) -> Option<Rect> {
    let plan = session.plan();
    let sheet = session.sheet();
    let mut all: Vec<Rect> = Vec::new();
    for device in session.selection().iter().filter_map(|id| sheet.device(id)) {
        let center = Point::new(device.position.x, device.position.y);
        all.push(Rect::square(center, kyf_layout::side(device.size)));
        let Some(rank) = plan.document().rank(&device.id) else {
            continue;
        };
        // Son nom a peut-être encore la place d'avant : il suit son équipement.
        let Some(from) = plan.document().devices().get(rank).map(|own| own.position) else {
            continue;
        };
        let moved = |point: Point| Point::new(point.x + center.x - from.x, point.y + center.y - from.y);
        for item in plan
            .ties
            .written(rank)
            .iter()
            .filter_map(|item| plan.scene().items.get(*item))
        {
            if let Shape::Label(label) = &item.shape
                && label.shows(1.0)
            {
                let area = label.area(1.0);
                all.push(Rect::from_points(moved(area.min), moved(area.max)));
            }
        }
    }
    if all.is_empty() {
        return None;
    }
    all.extend(session.selected_areas().into_iter().map(crate::session::rect_of));
    let all = all.into_iter().reduce(|all, one| all.union(&one));
    all.map(|all| Rect {
        min: Point::new((all.min.x - AROUND.0).floor(), (all.min.y - AROUND.1).floor()),
        max: Point::new((all.max.x + AROUND.0).ceil(), (all.max.y + AROUND.0).ceil()),
    })
}

/// Entoure ce qui est choisi.
pub fn surround(pattern: Pattern, session: &mut Session) -> Result<Option<ObjectId>, Refused> {
    match surrounded(session) {
        Some(rect) => add(pattern, rect, session),
        None => Ok(None),
    }
}

/// Une zone saisie par son bord ou par son titre, ou une note, déjà choisie.
pub struct Move {
    id: ObjectId,
    /// Où l'on a appuyé, à l'écran.
    pressed: Point,
    /// Le point du plan sous le pointeur, à l'appui.
    from: Point,
    /// Le coin de la zone, au départ.
    corner: Point,
    /// Ce qu'elle contient, à l'appui.
    inside: Vec<ObjectId>,
    /// Vrai : elle bouge seule. `None` : elle ne bouge pas encore.
    is_alone: Option<bool>,
    /// On en tire une verrouillée : rien ne bouge, et cela se dit.
    is_held: bool,
    /// Une note ne contient rien : Alt n'y change que la grille.
    is_note: bool,
}

impl Move {
    /// `None` si cet objet n'est ni une zone ni une note.
    pub fn new(id: &ObjectId, at: Point, session: &Session) -> Option<Self> {
        let (corner, is_locked) = match session.area(id) {
            Some(area) => (session.rect_of_area(area).min, area.locked),
            None => (session.rect_of_note(session.note(id)?)?.min, false),
        };
        let chosen = session.selection();
        let free = chosen
            .iter()
            .filter(|id| session.area(id).is_some_and(|area| !area.locked));
        let free: Vec<ObjectId> = free.cloned().collect();
        let mut inside = session.inside(&free);
        inside.retain(|id| !session.is_selected(id));
        Some(Self {
            id: id.clone(),
            pressed: at,
            from: session.view().to_plan(at),
            corner,
            inside,
            is_alone: None,
            is_held: is_locked && chosen.len() == 1,
            is_note: session.area(id).is_none(),
        })
    }

    /// Vrai si elle bouge.
    pub fn moves(&self) -> bool {
        self.is_alone.is_some()
    }

    /// Ce qui la suit en ce moment.
    pub fn carried(&self) -> &[ObjectId] {
        if self.is_alone == Some(false) {
            &self.inside
        } else {
            &[]
        }
    }

    /// Suit le pointeur. `is_alone` : Alt est tenue, son contenu reste ; lâchée, il revient avec elle. Rien ne s'ajoute à l'historique
    /// avant le relâchement.
    pub fn follow(
        &mut self,
        at: Point,
        (is_alone, is_free): (bool, bool),
        session: &mut Session,
    ) -> Result<(), Refused> {
        let (is_alone, is_free) = match self.is_note {
            true => (false, is_alone || is_free),
            false => (is_alone, is_free),
        };
        let is_far = (at.x - self.pressed.x).hypot(at.y - self.pressed.y) > START;
        if self.is_held || self.is_alone.is_none() && !is_far {
            return Ok(());
        }
        if self.is_alone != Some(is_alone) {
            session.cancel_drag();
            let mut objects = session.selection().to_vec();
            if !is_alone {
                objects.extend(self.inside.iter().cloned());
            }
            if !session.start_drag(objects)? {
                self.is_held = true;
                return Ok(());
            }
            self.is_alone = Some(is_alone);
        }
        let to = session.view().to_plan(at);
        let by = Point::new(to.x - self.from.x, to.y - self.from.y);
        // Seule, son coin va sur la grille. Suivie, elle avance d'un nombre entier de pas : ses équipements restent alignés comme avant.
        let follows = !self.carried().is_empty();
        let axis = |start: f64, by: f64| {
            if is_free {
                round(by)
            } else if follows {
                on_grid(by)
            } else {
                on_grid(start + by) - start
            }
        };
        session.drag_to(Point::new(axis(self.corner.x, by.x), axis(self.corner.y, by.y)))?;
        Ok(())
    }

    /// Le bouton se relâche : un seul pas à annuler. Rend ce qu'il y a à dire de ce qui n'a pas bougé.
    pub fn release(self, session: &mut Session) -> Result<Option<Notice>, Refused> {
        if self.is_alone.is_none() {
            let area = session.area(&self.id).filter(|_| self.is_held);
            return Ok(area.map(area_texts::is_locked));
        }
        let locked = locked_in(session, &self.inside, self.is_alone == Some(false));
        let has_moved = session.end_drag()?;
        let area = session.area(&self.id).filter(|_| has_moved);
        Ok(area.and_then(|area| area_texts::stayed(area, &locked, session.version())))
    }
}

/// Les noms de ce qui devait suivre, et qui reste parce qu'il est verrouillé.
pub(super) fn locked_in(session: &Session, inside: &[ObjectId], follows: bool) -> Vec<String> {
    let sheet = session.sheet();
    let locked = inside
        .iter()
        .filter(|_| follows)
        .filter_map(|id| match sheet.device(id) {
            Some(device) => device.locked.then(|| device.name.clone()),
            None => session
                .area(id)
                .filter(|area| area.locked)
                .map(|area| area.name.clone()),
        });
    locked.collect()
}

/// Un bord ou un coin que l'on tire.
pub struct Pull {
    id: ObjectId,
    handle: Handle,
    /// De la poignée au pointeur, dans le plan : elle ne saute pas dessous.
    offset: Point,
    pressed: Point,
    start: Rect,
    has_begun: bool,
}

impl Pull {
    /// La poignée sous ce point.
    pub fn new(at: Point, session: &Session) -> Option<Self> {
        let handle = session.handle_at(at)?;
        let (id, start) = match (session.selected_area(), session.selected_note()) {
            (Some(area), _) => (area.id.clone(), session.rect_of_area(area)),
            (None, note) => (note?.id.clone(), session.rect_of_note(note?)?),
        };
        let (_, place) = session.handles().into_iter().find(|(own, _)| *own == handle)?;
        let zoom = session.view().zoom;
        Some(Self {
            id,
            handle,
            offset: Point::new((place.x - at.x) / zoom, (place.y - at.y) / zoom),
            pressed: at,
            start,
            has_begun: false,
        })
    }

    pub fn handle(&self) -> Handle {
        self.handle
    }

    pub fn follow(&mut self, at: Point, is_free: bool, session: &mut Session) {
        self.has_begun |= (at.x - self.pressed.x).hypot(at.y - self.pressed.y) > START;
        if !self.has_begun {
            return;
        }
        let to = session.view().to_plan(at);
        let to = snapped(Point::new(to.x + self.offset.x, to.y + self.offset.y), is_free);
        let rect = match session.area(&self.id) {
            Some(_) => bounded(self.handle.pull(&self.start, to)),
            None => self.handle.widen(&self.start, to),
        };
        session.reshape(Some((self.id.clone(), rect)));
    }

    pub fn release(self, session: &mut Session) -> Result<(), Refused> {
        settle(session)
    }
}

/// Aucun bord hors du plan.
fn bounded(rect: Rect) -> Rect {
    let keep = |point: Point| {
        Point::new(
            point.x.clamp(-MAX_COORDINATE, MAX_COORDINATE),
            point.y.clamp(-MAX_COORDINATE, MAX_COORDINATE),
        )
    };
    Rect {
        min: keep(rect.min),
        max: keep(rect.max),
    }
}

/// Une flèche, avec Ctrl : le coin du bas à droite de la zone choisie va d'un pas. Rien ne s'enregistre avant [`settle`]. Faux s'il n'y a
/// pas de zone à changer.
pub(super) fn step(by: Point, session: &mut Session) -> bool {
    let Some(area) = session.selected_area().filter(|area| !area.locked) else {
        return false;
    };
    let (id, rect) = (area.id.clone(), session.rect_of_area(area));
    let to = Point::new(rect.max.x + by.x, rect.max.y + by.y);
    session.reshape(Some((id, bounded(Handle::LAST.pull(&rect, to)))));
    true
}

/// Donne au schéma la place de la zone ou de la note dont on tirait un bord : un seul pas à annuler.
pub(super) fn settle(session: &mut Session) -> Result<(), Refused> {
    let Some((area, rect)) = session.take_reshaped() else {
        return Ok(());
    };
    let done: Result<Option<Report>, Refused> = if session.area(&area).is_some() {
        let (at, size) = placed(&rect);
        session.play(&Command::Areas(AreaCommand::Place { area, at, size }))
    } else {
        session.place_note(&area, &rect)
    };
    session.reshape(None);
    done.map(|_| ())
}
