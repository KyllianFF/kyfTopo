//! Le plan qui glisse pour laisser sa place au menu des ports ou au tiroir, et qui revient quand il se ferme.
//!
//! Seule la vue bouge : ni le schéma, ni ce que l'on peut annuler. Le glissement se pose par-dessus la vue de départ, qui vit sa vie
//! dessous : une fenêtre qui change de taille ou un bandeau la déplacent comme si le menu était fermé. Dès que l'utilisateur déplace le
//! plan lui-même, il est à lui : plus rien ne le ramène.

use eframe::egui::{Ui, Vec2, vec2};
use kyf_app::files::Work;
use kyf_app::session::Session;
use kyf_scene::{Point, View};

pub struct Glide {
    work: Work,
    /// La vue sans le menu, puis la dernière posée ici.
    home: View,
    last: View,
    /// De combien le plan a glissé, d'où il est parti, et où il va, en pixels.
    at: Point,
    from: Point,
    to: Point,
    /// `None` : il part à la prochaine image.
    started: Option<f64>,
    returns: bool,
}

/// La vue, plan glissé de `by` pixels.
fn moved(view: View, by: Point) -> View {
    let origin = Point::new(view.origin.x - by.x / view.zoom, view.origin.y - by.y / view.zoom);
    View { origin, ..view }
}

/// Retire un glissement, le temps que la fenêtre se serve de la vue. L'oublie si l'utilisateur a bougé le plan, ou s'il n'est pas de ce
/// schéma.
pub fn lift(own: &mut Option<Glide>, work: Option<Work>, session: &mut Session) {
    own.take_if(|glide| !work.is_some_and(|work| glide.lift(work, session)));
}

/// Avance un glissement d'une image, et l'oublie quand il n'a plus rien à faire. Vrai si le plan a bougé.
pub fn turn(own: &mut Option<Glide>, ui: &Ui, work: Option<Work>, session: &mut Session) -> bool {
    let Some((glide, work)) = own.as_mut().zip(work) else {
        return false;
    };
    let time = ui.input(|input| input.time);
    let lasts = f64::from(ui.style().animation_time) * 2.0;
    let (moves, is_done) = glide.turn(work, session, (time, lasts));
    if is_done {
        *own = None;
    }
    if moves {
        ui.ctx().request_repaint();
    }
    moves
}

impl Glide {
    /// Part de la vue de maintenant, et glisse de `by` pixels, d'un coup si `at_once`. `before` : le glissement d'avant, dont la vue de
    /// départ reste la bonne.
    pub fn new(work: Work, view: View, (by, at_once): (Vec2, bool), before: Option<Self>) -> Self {
        let before = before.filter(|before| before.is_at(work, view));
        let (home, at) = before.map_or((view, Point::default()), |before| (before.home, before.at));
        Self {
            work,
            home,
            last: view,
            at,
            from: at,
            to: Point::new(at.x + f64::from(by.x), at.y + f64::from(by.y)),
            started: at_once.then_some(f64::NEG_INFINITY),
            returns: false,
        }
    }

    /// Vrai si la vue est encore celle posée ici.
    fn is_at(&self, work: Work, view: View) -> bool {
        self.work == work && self.last == view
    }

    /// De combien le plan a glissé, puis ce qu'il lui reste à faire, en pixels.
    pub fn slid(&self, work: Work, view: View) -> (Vec2, Vec2) {
        if !self.is_at(work, view) || self.returns {
            return (Vec2::ZERO, Vec2::ZERO);
        }
        self.steps()
    }

    /// De combien le plan a glissé, puis ce qu'il lui reste à faire, en pixels, où que soit la vue.
    pub fn steps(&self) -> (Vec2, Vec2) {
        let pixels = |x: f64, y: f64| vec2(x as f32, y as f32);
        (
            pixels(self.at.x, self.at.y),
            pixels(self.to.x - self.at.x, self.to.y - self.at.y),
        )
    }

    /// Rend la vue de départ, le temps que la fenêtre s'en serve. Faux si l'utilisateur a bougé le plan : il est à lui.
    pub fn lift(&self, work: Work, session: &mut Session) -> bool {
        let is_own = self.is_at(work, session.view());
        if is_own {
            session.set_view(self.home);
        }
        is_own
    }

    /// Repose le glissement par-dessus la vue de maintenant, qui devient celle de départ.
    pub fn lay(&mut self, session: &mut Session) {
        self.home = session.view();
        self.put(session);
    }

    fn put(&mut self, session: &mut Session) {
        session.set_view(moved(self.home, self.at));
        self.last = session.view();
    }

    /// Le menu se ferme : le plan revient d'où il vient, à `away` pixels près.
    pub fn go_back(&mut self, away: Point) {
        if !self.returns {
            (self.from, self.to) = (self.at, away);
            (self.started, self.returns) = (None, true);
        }
    }

    /// Avance d'une image. `lasts` : le temps du glissement ; zéro, il est fait d'un coup. Rend vrai s'il bouge encore, puis vrai s'il
    /// n'a plus rien à faire.
    pub fn turn(&mut self, work: Work, session: &mut Session, (now, lasts): (f64, f64)) -> (bool, bool) {
        if !self.is_at(work, session.view()) {
            return (false, true);
        }
        if self.at == self.to {
            return (false, self.returns);
        }
        let started = *self.started.get_or_insert(now);
        let share = if lasts > 0.0 { (now - started) / lasts } else { 1.0 };
        self.at = if share >= 1.0 {
            self.to
        } else {
            // Part vite, arrive doucement.
            let share = 1.0 - (1.0 - share.max(0.0)).powi(3);
            Point::new(
                self.from.x + (self.to.x - self.from.x) * share,
                self.from.y + (self.to.y - self.from.y) * share,
            )
        };
        self.put(session);
        (true, false)
    }
}
