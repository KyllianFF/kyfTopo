//! Les textes et les notes sur le plan : leur cadre, leur signe et leurs lignes, et ce qui se voit d'une note choisie.

use super::{Brush, Screen, on_window, signs};
use crate::theme;
use eframe::egui::epaint::RectShape;
use eframe::egui::{Color32, Galley, Painter, Rect, Shape, Stroke, StrokeKind, Vec2, vec2};
use kyf_app::session::Session;
use kyf_scene::Token;
use kyf_scene::label::TEXT_SIZE;
use kyf_scene::note::{LINE, NoteFrame, NoteLook, wrapped};
use kyf_scene::theme::Theme;
use std::sync::Arc;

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
        let high = f64::from(place.min.y) - own.min.y;
        let seen = f64::from(self.rect.top()) - high..f64::from(self.rect.bottom()) - high;
        let placed = if self.words > 0 {
            self.view.note_within(note, seen)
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
        let written = placed.lines.iter().map(|(line, _)| line.text().len()).sum();
        self.words = self.words.saturating_sub(written);
        let lines = placed.lines.iter();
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

/// Tout le texte d'une note trop loin pour se lire, dans une bulle qui s'élargit tant qu'il le faut. S'il dépasse encore la fenêtre, ses
/// premières lignes et « … ».
pub(super) fn bubble(painter: &Painter, rect: Rect, note: &NoteFrame) -> Arc<Galley> {
    let (pad, gap) = super::BUBBLE_PAD;
    let room = rect.size() - 2.0 * (pad + Vec2::splat(gap));
    let (face, size) = (note.look.face(), TEXT_SIZE as f32);
    let font = theme::written(face, size);
    let high = painter.ctx().fonts_mut(|fonts| fonts.row_height(&font));
    let most = ((room.y / high) as usize).max(1);
    let lines = |width: f32| wrapped(&note.text, face, f64::from(width / size));
    // Un tableau garde ses lignes.
    let mut width = if note.look == NoteLook::Routing {
        room.x
    } else {
        super::BUBBLE.0.min(room.x)
    };
    let mut shown = lines(width);
    while shown.len() > most && width < room.x {
        width = (1.3 * width).min(room.x);
        shown = lines(width);
    }
    if shown.len() > most {
        shown.truncate(most - 1);
        shown.push("…");
    }
    painter.layout_no_wrap(shown.join("\n"), font, Color32::PLACEHOLDER)
}

/// La place d'une poignée de côté.
pub(super) fn handle(screen: &Screen, at: eframe::egui::Pos2) -> (Rect, f32) {
    (screen.snap(Rect::from_center_size(at, HANDLE.0)), HANDLE.1)
}
