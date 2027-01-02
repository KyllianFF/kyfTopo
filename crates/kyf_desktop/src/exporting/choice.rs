//! Les pages d'un dessin : le même choix que pour un PDF (planche 3J), au-dessus de l'avertissement qui en dépend.

use super::Exporting;
use super::paper::{PAGES, named};
use crate::importing::into_view;
use crate::theme::Palette;
use crate::widgets::{Button, Look, SMALL_HEIGHT, clip_node};
use eframe::egui::{Align, Layout, Rect, Sense, Ui, UiBuilder, pos2, vec2};
use kyf_app::exporting::{Format, Wish, texts};

/// Ce que l'anneau du clavier dépasse de son bouton.
const RING: f32 = 4.0;

impl Exporting {
    /// Le bouton des pages, pour un dessin d'un schéma qui en a plusieurs. Il reste là quand ces pages ne tiennent pas dans un fichier : c'est
    /// en en décochant que l'on s'en sort.
    pub(super) fn drawn_pages(&mut self, ui: &mut Ui, palette: &Palette) {
        let format = match &self.made {
            Some(Ok(made)) => made.wish.format,
            Some(Err(_)) => self.wish.format,
            None => return,
        };
        let is_drawing = matches!(format, Format::DrawIo | Format::Visio);
        if !is_drawing || self.pages.len() < 2 {
            return;
        }
        // En haut de ce qui défile, l'anneau du clavier serait coupé.
        ui.add_space(RING);
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), SMALL_HEIGHT), Sense::hover());
        let start = named(ui, palette, texts::PAGES, row.min);
        let width = (row.right() - start).min(PAGES.0);
        let place = Rect::from_min_size(pos2(start, row.top()), vec2(width, SMALL_HEIGHT));
        self.page_list(ui, palette, place, false);
        ui.add_space(4.0);
    }

    /// Ce que liste un tableau : les équipements, ou l'adressage (planche 2R).
    pub(super) fn listing(&mut self, ui: &mut Ui, palette: &Palette) {
        if !self.shows(Format::Csv) {
            return;
        }
        ui.add_space(RING);
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), SMALL_HEIGHT), Sense::hover());
        let start = named(ui, palette, texts::CONTENT, row.min);
        let mut own = ui.new_child(
            UiBuilder::new()
                .max_rect(row.with_min_x(start))
                .layout(Layout::left_to_right(Align::Center)),
        );
        own.spacing_mut().item_spacing.x = 0.0;
        for (name, listing) in texts::LISTINGS {
            let spoken = format!("{}\u{a0}: {name}", texts::CONTENT);
            let button = Button::text(&spoken, Look::Framed)
                .shows(name)
                .small()
                .held(listing == self.wish.listing);
            let button = button.show(&mut own, palette);
            clip_node(&own, &button);
            into_view(&button);
            if button.clicked() && listing != self.wish.listing {
                self.wants(Wish {
                    listing,
                    ..self.wish.clone()
                });
                ui.ctx().request_repaint();
            }
        }
        ui.add_space(4.0);
    }
}
