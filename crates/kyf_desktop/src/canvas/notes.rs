//! Les textes et les notes sur le plan : leur cadre, leur signe et leurs lignes, et ce qui se voit d'une note choisie.

use super::{Brush, Screen, on_window, signs};
use crate::theme;
use eframe::egui::epaint::RectShape;
use eframe::egui::{Painter, Rect, Shape, Stroke, StrokeKind, Vec2, vec2};
use kyf_app::session::Session;
use kyf_scene::Token;
use kyf_scene::note::{LINE, NoteFrame};
use kyf_scene::theme::Theme;

/// Ce que les notes d'une image écrivent, au plus, en octets : quatre fois ce que montre un très grand écran couvert de texte. Au-delà,
/// un fichier qui les empile par milliers figerait la fenêtre : il ne reste que les cadres.
pub(super) const WORDS: usize = 200_000;

/// Le trait d'une note choisie, et ce qui le sépare de son cadre.
const CHOSEN: (f32, f32) = (1.5, 2.0);
/// Une poignée de côté, et son trait.
const HANDLE: (Vec2, f32) = (vec2(8.0, 20.0), 1.5);

impl Brush<'_> {
    /// Une note est un texte que l'on a écrit : elle ne pâlit jamais.
    pub(super) fn note(&mut self, note: &NoteFrame) {
        let own = self.view.rect_to_screen(&note.rect);
        let place = self.screen.snap(self.screen.place(&self.view, &own));
        if !place.intersects(self.rect) {
            return;
        }
        let placed = if self.words > 0 {
            self.view.note(note)
        } else {
            self.view.note(&NoteFrame {
                text: "".into(),
                ..note.clone()
            })
        };
        self.flush();
        if let Some(ground) = note.look.ground() {
            let line = note.look.line().map(|line| self.color(line));
            let line = line.map_or(Stroke::NONE, |color| Stroke::new(LINE as f32, color));
            self.shapes.push(Shape::Rect(RectShape::new(
                place,
                placed.corner as f32,
                self.color(ground),
                line,
                StrokeKind::Inside,
            )));
        }
        let shift = place.min.to_vec2() - vec2(placed.place.min.x as f32, placed.place.min.y as f32);
        if let Some(sign) = &placed.sign {
            let colors = self.colors;
            let drawn = signs::shapes(sign, shift, |token| theme::color(colors, token));
            self.shapes.extend(drawn);
        }
        let (top, bottom) = (self.rect.top(), self.rect.bottom());
        let lines = placed.lines.iter().filter(|(_, written)| {
            let (base, size) = (written.at.y as f32 + shift.y, written.size as f32);
            base + size >= top && base - size <= bottom
        });
        let lines: Vec<_> = lines.collect();
        let written = lines.iter().map(|(line, _)| line.text().len()).sum();
        self.words = self.words.saturating_sub(written);
        let lines = lines.into_iter();
        self.lines(lines.map(|(line, written)| (line, *written)), shift, None, 1.0);
    }
}

/// Les notes choisies : un trait autour, et les deux poignées de celle qui est seule.
pub(super) fn chosen(painter: &Painter, rect: Rect, session: &Session, screen: &Screen, colors: Theme) {
    let color = theme::color(colors, Token::Selection);
    let (width, away) = CHOSEN;
    // Pendant la frappe, le champ a son propre cadre.
    let notes = session.selected_notes().into_iter();
    for note in notes.filter(|note| !session.is_writing(note)) {
        let Some(place) = session.place_of_note(note) else {
            continue;
        };
        let place = screen.snap(on_window(rect, &place)).expand(away);
        if place.expand(width).intersects(rect) {
            let line = Stroke::new(width, color);
            painter.rect_stroke(place, theme::RADIUS_TOUCH, line, StrokeKind::Outside);
        }
    }
}

/// La place d'une poignée de côté.
pub(super) fn handle(screen: &Screen, at: eframe::egui::Pos2) -> (Rect, f32) {
    (screen.snap(Rect::from_center_size(at, HANDLE.0)), HANDLE.1)
}
