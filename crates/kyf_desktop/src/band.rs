//! Le VLAN que l'on suit (planche 2P) : sa pastille, et ce qu'en dit un lecteur d'écran. Son nom et ses boutons sont dans [`crate::foot`].

use crate::theme::{self, Palette, strong};
use crate::widgets::announce;
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, StrokeKind, Ui, pos2, vec2};
use kyf_app::following::{Known, Passing};
use kyf_app::session::Session;
use kyf_scene::{Token, label};

/// La pastille d'un VLAN : sa largeur au moins, sa hauteur, et ses marges.
const PILL: (f32, f32, f32) = (36.0, 20.0, 5.0);

/// Dit le VLAN suivi au lecteur d'écran quand il change, et que l'on n'en suit plus. À appeler à chaque image.
pub fn say(ui: &Ui, session: &Session) {
    let text = session.following().map(Passing::line).unwrap_or_default();
    announce(ui, "VLAN suivi", ui.max_rect().min, &text);
}

/// La largeur de cette pastille.
pub fn pill_width(ui: &Ui, vlan: &Known) -> f32 {
    let galley = ui.painter().layout_no_wrap(
        vlan.number.to_string(),
        strong(label::TEXT_SIZE as f32),
        Color32::PLACEHOLDER,
    );
    (galley.size().x + 2.0 * PILL.2).ceil().max(PILL.0)
}

/// Le numéro d'un VLAN dans sa couleur, comme sur le plan. `at` : le milieu de son bord gauche. Rend sa place.
pub fn pill(ui: &Ui, palette: &Palette, at: Pos2, vlan: &Known) -> Rect {
    let size = vec2(pill_width(ui, vlan), PILL.1);
    let place = Rect::from_min_size(pos2(at.x, (at.y - size.y / 2.0).round()), size);
    let fill = match vlan.tint {
        Some(tint) => theme::tint(palette.scene, tint),
        None => theme::color(palette.scene, Token::Plan),
    };
    let edge = theme::color(palette.scene, vlan.tint.unwrap_or(Token::Second));
    ui.painter().rect(
        place,
        CornerRadius::same(label::FRAME_CORNER as u8),
        fill,
        Stroke::new(label::FRAME_LINE as f32, edge),
        StrokeKind::Inside,
    );
    ui.painter().text(
        place.center(),
        egui::Align2::CENTER_CENTER,
        vlan.number.to_string(),
        strong(label::TEXT_SIZE as f32),
        theme::color(palette.scene, Token::Text),
    );
    place
}
