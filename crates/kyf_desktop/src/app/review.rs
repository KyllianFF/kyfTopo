//! La revue dans la fenêtre : l'ouvrir, aller à un point, la fermer. Elle ne change jamais le schéma.

use super::App;
use crate::bar::Bars;
use crate::review::{Ask, Review, Travel};
use crate::theme::Palette;
use eframe::egui::{Rect, Ui, vec2};
use kyf_app::model::Document;
use std::sync::Arc;

impl App {
    /// Remplace le calcul de la revue, pour les essais.
    pub fn review_with(&mut self, compute: fn(&Arc<Document>) -> kyf_app::review::Review) {
        self.review = Review::with(compute);
    }

    /// La revue, en lecture.
    pub fn review(&self) -> &Review {
        &self.review
    }

    /// Le bouton « Revue » : l'ouvre, ou la ferme. Les propriétés gardent leur état : elles reviennent avec leur place.
    pub(super) fn turn_review(&mut self, ui: &Ui) {
        if self.review.is_open() {
            self.review.close();
            return;
        }
        self.keep_typing(ui.ctx());
        self.leave_vlans(ui.ctx());
        self.catalog.close();
        self.insert.close();
        // Dans une petite fenêtre, une tuile ou un câble en main lui prendrait sa place.
        self.tools.disarm(self.open.session_mut());
        let by_mouse = ui.input(|input| input.pointer.any_released());
        self.review.open(!by_mouse);
    }

    /// La ferme. `by_key` : le clavier revient au bouton qui l'ouvre, ou à « ··· » s'il n'a pas la place.
    pub(super) fn close_review(&mut self, ui: &Ui, by_key: bool, bars: &Bars) {
        self.review.close();
        if by_key && bars.is_tight() {
            self.files.title_bar.enters_more = true;
        } else {
            self.leaves_review = by_key;
        }
        ui.ctx().request_repaint();
    }

    /// Les touches de la revue, avant que le plan ne les voie.
    pub(super) fn review_keys(&mut self, ui: &Ui, bars: &Bars) {
        if let Some(ask) = self.review.listen(ui.ctx()) {
            self.do_review(ui, ask, bars);
        }
    }

    /// Ses numéros, sur le plan et sous les barres. Un clic sur l'un d'eux choisit son point, comme dans la liste.
    pub(super) fn mark_review(&mut self, ui: &Ui, palette: &Palette, bars: &Bars) {
        let (all, insets) = (ui.max_rect(), bars.insets());
        let [left, right, top, bottom] =
            [insets.left, insets.right, insets.top, insets.bottom].map(|inset| inset as f32);
        let free = Rect::from_min_max(all.min + vec2(left, top), all.max - vec2(right, bottom));
        let pans = self.tools.is_panning();
        let is_busy = self.tools.is_busy() && !pans
            || self.tools.placing().is_some()
            || self.tools.cable().is_some()
            || self.tools.tracing().is_some()
            || self.tools.writing().is_some()
            || self.writing.is_open();
        let session = self.open.session();
        let asked = self.review.mark(ui, palette, session, (free, is_busy, pans));
        if self.canvas.repeats_number {
            // Le premier clic a choisi, et peut-être déplacé les numéros : le deuxième n'en choisit pas un autre, et la liste garde le
            // clavier.
            self.review.hold_keyboard();
        }
        if let Some(ask) = asked.filter(|_| !self.canvas.is_again) {
            self.review.hold_keyboard();
            self.do_review(ui, ask, bars);
        }
    }

    /// La pose, et fait ce qu'elle demande.
    pub(super) fn show_review(&mut self, ui: &Ui, palette: &Palette, bars: &Bars) {
        let session = self.open.session();
        let shown = (session.document().devices().is_empty(), session.version());
        let rises = match self.review.room() {
            Some(room) if room.is_below => self.drawer.rises(ui),
            _ => 0.0,
        };
        if let Some(ask) = self.review.show(ui, palette, rises, shown) {
            self.do_review(ui, ask, bars);
        }
    }

    fn do_review(&mut self, ui: &Ui, ask: Ask, bars: &Bars) {
        ui.ctx().request_repaint();
        let rank = match ask {
            Ask::Close { by_key } => return self.close_review(ui, by_key, bars),
            Ask::Properties if self.open.session().selection().is_empty() => return,
            Ask::Properties => return self.open_properties(ui, bars),
            Ask::Choose(rank) => rank,
        };
        self.keep_typing(ui.ctx());
        self.review.take_keyboard(ui.ctx());
        let [links, devices] = self.review.choose(rank, self.open.session().document());
        let page = self.session().best_page(&[&*links, &*devices].concat());
        if let Some(page) = page {
            self.turn_page(page, ui.ctx());
        }
        let session = self.open.session_mut();
        // Les bouts d'un câble se montrent avec lui, sans être choisis : Suppr les supprimerait aussi.
        let chosen = if links.is_empty() { &devices } else { &links };
        session.select_only(chosen.iter().cloned());
        self.pointed = session.selection().to_vec();
        let all = [links, devices].concat();
        let to = session.view_of(&all, bars.insets());
        let from = session.view();
        self.travel = self.open.shown().and_then(|work| Travel::new(work, from, to));
    }
}
