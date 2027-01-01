//! La vue qui va jusqu'aux objets d'un point. Un saut si les animations sont réduites.

use eframe::egui::Ui;
use kyf_app::files::Work;
use kyf_app::session::Session;
use kyf_scene::{Point, View};

/// Un voyage de la vue, tant qu'il n'est pas arrivé.
pub struct Travel {
    work: Work,
    from: View,
    to: View,
    /// La dernière vue posée ici : si ce n'est plus elle, l'utilisateur a pris le plan en main.
    last: View,
    started: Option<f64>,
}

impl Travel {
    /// De la vue de maintenant à celle-là. `None` si c'est la même.
    pub fn new(work: Work, from: View, to: View) -> Option<Self> {
        (from != to).then_some(Self {
            work,
            from,
            to,
            last: from,
            started: None,
        })
    }

    /// Avance d'une image. Faux quand il n'a plus rien à faire.
    pub fn turn(&mut self, ui: &Ui, work: Option<Work>, session: &mut Session) -> bool {
        if work != Some(self.work) || !is_near(session.view(), self.last) {
            return false;
        }
        let (now, lasts) = (
            ui.input(|input| input.time),
            f64::from(ui.style().animation_time) * 2.0,
        );
        let share = (now - *self.started.get_or_insert(now)) / lasts;
        if lasts <= 0.0 || share >= 1.0 {
            session.set_view(self.to);
            return false;
        }
        session.set_view(between(
            self.from,
            self.to,
            1.0 - (1.0 - share).powi(3),
            session.size(),
        ));
        self.last = session.view();
        ui.ctx().request_repaint();
        true
    }
}

/// La même vue, à l'arrondi près : le tiroir retire son glissement à chaque image, et le remet.
fn is_near(one: View, other: View) -> bool {
    let away = (one.origin.x - other.origin.x).hypot(one.origin.y - other.origin.y);
    one.zoom == other.zoom && away * one.zoom < 0.1
}

/// Entre deux vues : le milieu de l'écran va droit de l'un à l'autre, et le zoom change d'autant à chaque instant.
fn between(from: View, to: View, share: f64, size: Point) -> View {
    let middle = Point::new(size.x / 2.0, size.y / 2.0);
    let (a, b) = (from.to_plan(middle), to.to_plan(middle));
    let zoom = from.zoom * (to.zoom / from.zoom).powf(share);
    let center = Point::new(a.x + (b.x - a.x) * share, a.y + (b.y - a.y) * share);
    View {
        zoom,
        origin: Point::new(center.x - middle.x / zoom, center.y - middle.y / zoom),
    }
}
