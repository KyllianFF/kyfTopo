//! Les pages d'un dessin : le même choix que pour un PDF (planche 3J), sous l'aperçu.

use super::Exporting;
use super::paper::{PAGES, named};
use crate::theme::Palette;
use crate::widgets::SMALL_HEIGHT;
use eframe::egui::{Rect, Sense, Ui, pos2, vec2};
use kyf_app::exporting::{Format, texts};

impl Exporting {
    /// Le bouton des pages, pour un dessin d'un schéma qui en a plusieurs.
    pub(super) fn drawn_pages(&mut self, ui: &mut Ui, palette: &Palette) {
        let is_drawing = self.shows(Format::DrawIo) || self.shows(Format::Visio);
        if !is_drawing || self.pages.len() < 2 {
            return;
        }
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), SMALL_HEIGHT), Sense::hover());
        let start = named(ui, palette, texts::PAGES, row.min);
        let width = (row.right() - start).min(PAGES.0);
        let place = Rect::from_min_size(pos2(start, row.top()), vec2(width, SMALL_HEIGHT));
        self.page_list(ui, palette, place, false);
        ui.add_space(4.0);
    }
}
