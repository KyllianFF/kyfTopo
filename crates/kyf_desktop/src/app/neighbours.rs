//! « Voisinage », dans la fenêtre : y entrer, en sortir, et passer à un voisin. Voir [`kyf_app::neighbours`].

use super::App;
use crate::bar::Bars;
use crate::theme::Palette;
use eframe::egui::{Rect, Ui, vec2};
use kyf_app::session::{Insets, Session};

impl App {
    /// Montre le voisinage de l'équipement choisi, ou de nouveau toute la page. S'il n'y en a pas à montrer, dit pourquoi.
    pub(super) fn turn_near(&mut self, ui: &Ui, bars: &Bars) {
        if let Err(why) = self.session().can_turn_near() {
            return self.say(why.notice());
        }
        // Les raisons viennent d'être vues : il change toujours.
        self.change_near(ui, bars, |session, insets| _ = session.turn_near(insets));
    }

    /// Change ce que l'on voit, et le cadre. Le tiroir et le menu des ports ont pu faire glisser le plan : la vue que l'on retrouvera en
    /// sortant est celle d'avant eux, et ils ne la feront pas revenir de celle-ci.
    fn change_near(&mut self, ui: &Ui, bars: &Bars, change: impl FnOnce(&mut Session, Insets)) {
        let work = self.open.shown();
        self.travel = None;
        self.ports.lift(work, self.open.session_mut());
        self.drawer.lift(work, self.open.session_mut());
        change(self.open.session_mut(), bars.insets());
        self.ports.stay();
        self.drawer.stay();
        ui.ctx().request_repaint();
    }

    /// Pose sur le plan le nombre de câbles cachés de chaque voisin. Un clic passe à son voisinage.
    pub(super) fn mark_near(&mut self, ui: &Ui, palette: &Palette, bars: &Bars) {
        let (all, insets) = (ui.max_rect(), bars.insets());
        let [left, right, top, bottom] =
            [insets.left, insets.right, insets.top, insets.bottom].map(|inset| inset as f32);
        let free = Rect::from_min_max(all.min + vec2(left, top), all.max - vec2(right, bottom));
        let pans = self.tools.is_panning();
        let is_busy = self.tools.is_busy() && !pans || self.has_hands() || self.writing.is_open();
        let state = (free, is_busy, pans);
        let taken = self.review.places();
        let asked = self.near.show(ui, palette, self.open.session(), state, taken);
        if let Some(device) = asked.filter(|_| !self.canvas.is_again) {
            self.change_near(ui, bars, |session, insets| _ = session.go_near(&device, insets));
        }
    }
}
