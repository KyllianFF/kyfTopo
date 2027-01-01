//! L'outil Sélection : choisir d'un clic ou d'un cadre, et déplacer ce qui est choisi.

use super::area::Move;
use super::magnet::{MAGNET, Magnets, round};
use crate::focus::Target;
use crate::session::{Refused, Session};
use crate::shortcuts::Mods;
use crate::texts::Notice;
use kyf_model::{Device, ObjectId};
use kyf_scene::{Point, Rect};
use std::collections::HashSet;

/// Un glissement commence au-delà de cette distance, en pixels d'écran.
pub const START: f64 = 3.0;
/// Un cadre plus petit que cela des deux côtés n'est qu'un clic, en pixels d'écran.
const SMALL: f64 = 4.0;

/// Ce que tient le bouton gauche.
pub enum Hold {
    /// Un équipement. Il ne bouge qu'une fois le pointeur assez loin.
    Device(Grab),
    /// Une zone ou une note, de même.
    Area(Move),
    /// Un coin du cadre de sélection.
    Frame(Frame),
}

/// Un équipement saisi, déjà choisi.
pub struct Grab {
    id: ObjectId,
    /// Où l'on a appuyé, à l'écran.
    pressed: Point,
    /// Le point du plan sous le pointeur, à l'appui.
    from: Point,
    /// Une fois en mouvement.
    course: Option<Course>,
}

/// Un déplacement commencé.
struct Course {
    /// La place de départ de l'équipement qui s'aligne : celui saisi, ou son voisin s'il est verrouillé.
    start: Point,
    /// Où il est.
    at: Point,
    magnets: Magnets,
    guides: [Option<Point>; 2],
}

/// Un cadre de sélection, par ses deux coins dans le plan.
pub struct Frame {
    /// Où l'on a appuyé, à l'écran.
    pressed: Point,
    from: Point,
    to: Point,
    /// Ce qui était choisi avant l'appui.
    before: Vec<ObjectId>,
    /// Vrai s'il s'ajoute au choix.
    adds: bool,
    /// Vrai dès que la souris est allée assez loin : le zoom et le défilement ne commencent rien à eux seuls.
    has_begun: bool,
    /// Vrai s'il est assez grand pour en être un.
    is_open: bool,
}

/// Le bouton gauche s'enfonce : choisit ce qui est dessous. `None` s'il n'y a rien à tenir.
pub fn press(at: Point, mods: Mods, session: &mut Session) -> Option<Hold> {
    let from = session.view().to_plan(at);
    let target = session.target_at(at);
    let objects = target.map(|target| session.objects(target)).unwrap_or_default();
    let Some(first) = objects.first().cloned() else {
        let before = session.selection().to_vec();
        if !mods.adds() {
            session.select(None);
        }
        return Some(Hold::Frame(Frame {
            pressed: at,
            from,
            to: from,
            before,
            adds: mods.adds(),
            has_begun: false,
            is_open: false,
        }));
    };
    session.move_keyboard(&first);
    session.forget_start();
    if mods.adds() {
        session.toggle(&objects);
        return None;
    }
    // Un équipement, une zone ou une note déjà choisis avec d'autres les emmènent tous : le choix ne change pas.
    let is_device = matches!(target, Some(Target::Device(_)));
    let is_area = matches!(target, Some(Target::Area(_) | Target::Note(_)));
    if !((is_device || is_area) && session.is_selected(&first)) {
        session.select_only(objects);
    }
    if is_area {
        return Move::new(&first, at, session).map(Hold::Area);
    }
    is_device.then_some(Hold::Device(Grab {
        id: first,
        pressed: at,
        from,
        course: None,
    }))
}

/// Le bouton droit s'enfonce : choisit ce qui est dessous, sauf s'il l'était déjà. Faux s'il n'y a rien.
pub fn pick(at: Point, session: &mut Session) -> bool {
    let objects = session.target_at(at).map(|target| session.objects(target));
    let Some(objects) = objects.filter(|objects| !objects.is_empty()) else {
        return false;
    };
    session.forget_start();
    if !objects.iter().all(|id| session.is_selected(id)) {
        session.select_only(objects);
    }
    true
}

impl Hold {
    /// Vrai si des équipements bougent.
    pub fn moves(&self) -> bool {
        match self {
            Self::Device(grab) => grab.course.is_some(),
            Self::Area(own) => own.moves(),
            Self::Frame(_) => false,
        }
    }

    /// Ce qu'emporte la zone saisie.
    pub fn carried(&self) -> &[ObjectId] {
        match self {
            Self::Area(own) => own.carried(),
            Self::Device(_) | Self::Frame(_) => &[],
        }
    }

    /// Le cadre, une fois assez grand.
    pub fn frame(&self) -> Option<Rect> {
        match self {
            Self::Frame(frame) => frame.is_open.then(|| Rect::from_points(frame.from, frame.to)),
            Self::Device(_) | Self::Area(_) => None,
        }
    }

    /// Les alignements : du centre de l'équipement saisi à celui qui l'attire.
    pub fn guides(&self) -> [Option<(Point, Point)>; 2] {
        let Self::Device(Grab {
            course: Some(course), ..
        }) = self
        else {
            return [None, None];
        };
        course.guides.map(|other| Some((course.at, other?)))
    }

    /// Suit le pointeur. Le geste commence quand il est assez loin de l'appui, à l'écran. Ensuite tout part de l'appui : le plan peut
    /// avoir bougé ou changé de zoom entre-temps, l'objet reste dessous. `is_alone` : Alt est vraiment tenue, une zone bouge sans son
    /// contenu.
    pub fn follow(
        &mut self,
        at: Point,
        (mods, is_alone): (Mods, bool),
        session: &mut Session,
    ) -> Result<(), Refused> {
        let view = session.view();
        let to = view.to_plan(at);
        match self {
            Self::Device(grab) => {
                let away = (at.x - grab.pressed.x).hypot(at.y - grab.pressed.y);
                if grab.course.is_none() && away > START {
                    grab.course = grab.start(session)?;
                }
                grab.follow(to, mods, session)
            }
            Self::Area(own) => own.follow(at, (is_alone, mods.alt && !is_alone), session),
            Self::Frame(frame) => {
                frame.to = to;
                let size = Rect::from_points(frame.from, to);
                let away = (at.x - frame.pressed.x).abs().max((at.y - frame.pressed.y).abs());
                frame.has_begun |= away >= SMALL;
                frame.is_open = frame.has_begun && size.width().max(size.height()) * view.zoom >= SMALL;
                Ok(())
            }
        }
    }

    /// Le bouton se relâche. Rend ce qu'il y a à dire.
    pub fn release(self, session: &mut Session) -> Result<Option<Notice>, Refused> {
        match self {
            Self::Area(own) => return own.release(session),
            Self::Device(grab) => {
                if grab.course.is_some() {
                    session.end_drag()?;
                }
            }
            Self::Frame(frame) if frame.is_open => {
                let place = Rect::from_points(frame.from, frame.to);
                let mut inside = session.devices_in(&place);
                inside.extend(session.areas_in(&place));
                inside.extend(session.notes_in(&place));
                if frame.adds {
                    session.select_also(inside);
                } else {
                    session.select_only(inside);
                }
            }
            // Un clic dans le vide : l'appui a déjà tout lâché.
            Self::Frame(_) => {}
        }
        Ok(None)
    }

    /// Abandonne. La session annule elle-même le déplacement.
    pub fn cancel(self, session: &mut Session) {
        if let Self::Frame(frame) = self {
            session.select_only(frame.before);
        }
    }
}

impl Grab {
    fn follow(&mut self, to: Point, mods: Mods, session: &mut Session) -> Result<(), Refused> {
        let by = Point::new(to.x - self.from.x, to.y - self.from.y);
        let zoom = session.view().zoom;
        let Some(course) = &mut self.course else {
            return Ok(());
        };
        let start = course.start;
        let by = if mods.alt {
            course.guides = [None, None];
            // Une fraction ferait bouger certains câbles au lâcher.
            Point::new(round(by.x), round(by.y))
        } else {
            let wanted = Point::new(start.x + by.x, start.y + by.y);
            let landing = course.magnets.land(start, wanted, MAGNET / zoom);
            course.guides = landing.guides;
            Point::new(landing.at.x - start.x, landing.at.y - start.y)
        };
        session.drag_to(by)?;
        let by = session.dragged().unwrap_or(by);
        course.at = Point::new(start.x + by.x, start.y + by.y);
        Ok(())
    }

    /// `None` si rien ne peut bouger.
    fn start(&self, session: &mut Session) -> Result<Option<Course>, Refused> {
        let place = |device: &Device| Point::new(device.position.x, device.position.y);
        let document = session.sheet();
        let moving = session.selection().iter().filter_map(|id| document.device(id));
        let moving: Vec<&Device> = moving.filter(|device| !device.locked).collect();
        let away = |device: &Device| {
            let place = place(device);
            (place.x - self.from.x).hypot(place.y - self.from.y)
        };
        let lead = moving.iter().find(|device| device.id == self.id);
        let near = moving.iter().min_by(|a, b| away(a).total_cmp(&away(b)));
        let Some(lead) = lead.or(near) else {
            return Ok(None);
        };
        let start = place(lead);
        let ids: HashSet<&ObjectId> = moving.iter().map(|device| &device.id).collect();
        let magnets = Magnets::new(document, &ids);
        if !session.start_drag(session.with_inside(session.selection()))? {
            return Ok(None);
        }
        Ok(Some(Course {
            start,
            at: start,
            magnets,
            guides: [None, None],
        }))
    }
}
