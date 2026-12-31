//! La vue qui fait place à un bandeau, et la reprend quand il part.
//!
//! Un bandeau arrive au-dessus du plan pendant que l'on travaille. S'il couvre un équipement, le plan descend de sa hauteur. Dès que
//! l'utilisateur bouge la vue lui-même, elle est à lui : plus rien ne la ramène.

use kyf_app::files::Work;
use kyf_app::session::Session;
use kyf_scene::{Point, Rect, View};

struct One {
    work: Work,
    /// La place prise par le bandeau, la dernière fois.
    space: f64,
    /// La vue avant de faire place.
    base: View,
    /// De combien le plan est descendu, d'où il part, et où il va.
    given: f64,
    from: f64,
    aim: f64,
    started: f64,
}

/// La place faite dans chaque schéma ouvert.
#[derive(Default)]
pub struct Slide {
    all: Vec<One>,
    /// Le schéma de la dernière image.
    shown: Option<Work>,
}

/// Le pas, en pixels, dont on cherche de combien descendre.
const STEP: f64 = 8.0;

/// Ce qui compte à cette image.
pub struct Now {
    /// L'heure, en secondes.
    pub time: f64,
    /// Le temps d'un déplacement. Zéro : aucune animation.
    pub lasts: f64,
    /// Où finit ce qui couvre le haut du plan sans bandeau, puis la place que prend celui-ci.
    pub under: f64,
    pub space: f64,
    /// Un geste est en cours : la vue ne bouge pas sous la main.
    pub is_held: bool,
}

fn moved(base: View, by: f64) -> View {
    let origin = Point::new(base.origin.x, base.origin.y - by / base.zoom);
    View { origin, ..base }
}

impl Slide {
    /// Déplace la vue de ce schéma s'il le faut. Vrai tant qu'elle n'est pas arrivée.
    pub fn turn(&mut self, work: Work, session: &mut Session, now: &Now) -> bool {
        // Un schéma qui revient à l'écran y est déjà à sa place.
        let lasts = if self.shown.replace(work) == Some(work) {
            now.lasts
        } else {
            0.0
        };
        let Some(one) = self.all.iter_mut().find(|one| one.work == work) else {
            // La vue vient d'être cadrée avec son bandeau.
            self.all.push(One {
                work,
                space: now.space,
                base: session.view(),
                given: 0.0,
                from: 0.0,
                aim: 0.0,
                started: now.time,
            });
            return false;
        };
        if session.view() != moved(one.base, one.given) {
            (one.base, one.given, one.aim) = (session.view(), 0.0, 0.0);
        }
        if now.is_held {
            return false;
        }
        if now.space != one.space {
            let more = now.space - one.space;
            // Ce que le bandeau cacherait encore, une fois le plan descendu d'autant.
            let hides = |by: f64| {
                let from = Point::new(0.0, now.under - by);
                let to = Point::new(session.size().x, now.under + now.space - by);
                session.hidden_by(&Rect { min: from, max: to }).0 > 0.0
            };
            // Juste ce qu'il faut : en bas aussi, il y a des équipements.
            let least = |most: f64| {
                let steps = (1..).map(|step| f64::from(step) * STEP);
                let mut steps = steps.take_while(|by| *by < most);
                steps.find(|by| !hides(*by)).unwrap_or(most)
            };
            let aim = if more < 0.0 {
                one.aim.min(now.space)
            } else if hides(0.0) {
                one.aim + least(more)
            } else {
                one.aim
            };
            one.space = now.space;
            (one.from, one.aim, one.started) = (one.given, aim, now.time);
        }
        if one.given == one.aim {
            return false;
        }
        let share = if lasts > 0.0 {
            (now.time - one.started) / lasts
        } else {
            1.0
        };
        one.given = if share >= 1.0 {
            one.aim
        } else {
            // Part vite, arrive doucement.
            one.from + (one.aim - one.from) * (1.0 - (1.0 - share.max(0.0)).powi(3))
        };
        session.set_view(moved(one.base, one.given));
        one.given != one.aim
    }

    /// Oublie les schémas fermés.
    pub fn keep(&mut self, is_open: impl Fn(Work) -> bool) {
        self.all.retain(|one| is_open(one.work));
    }
}
