//! Le menu « Texte » de la barre des outils, et la liste des sortes que la petite barre d'une note en reprend (planche 2L).

use crate::bar::{drop_down_until, key};
use crate::canvas::signs;
use crate::theme::{self, Palette, strong};
use crate::widgets::{Line, menu_rule, menu_title};
use eframe::egui::{
    Align2, Painter, PointerButton, PopupCloseBehavior, Pos2, Response, Ui, accesskit::Role, pos2,
};
use kyf_app::model::NoteKind;
use kyf_app::note_texts::{self, GROUND, KIND, KINDS, NAME, WRITE};
use kyf_app::shortcuts::Action;
use kyf_scene::Point;
use kyf_scene::theme::Theme;

/// Largeur du menu, et de la liste des sortes.
const MENU: f32 = 230.0;
const KINDS_WIDTH: f32 = 180.0;
/// Le côté d'un signe, et ce qu'il prend avant le nom.
const SIGN: f32 = 16.0;
const INDENT: f32 = 25.0;

/// La sorte choisie ; vrai : au clavier, écrire au milieu de ce qui se voit.
pub type Pick = (NoteKind, bool);

/// Le menu, sur son bouton. `last` : la dernière sorte employée, que T reprend.
pub fn menu(button: &Response, palette: &Palette, last: NoteKind) -> Option<Pick> {
    let mut picked = None;
    let closes = PopupCloseBehavior::CloseOnClick;
    drop_down_until(button, palette, NAME, closes, |ui| {
        let key = key(Action::Text);
        menu_title(ui, palette, WRITE, MENU);
        for kind in KINDS {
            let mut line = Line::new(Role::MenuItem, note_texts::kind(kind), MENU).indent(INDENT);
            if kind == last {
                line = line.key(&key);
            }
            let response = line.show(ui, palette);
            sign(ui, palette, kind, &response, false);
            if response.clicked() {
                picked = Some((kind, !response.clicked_by(PointerButton::Primary)));
            }
            if kind == NoteKind::Text {
                menu_rule(ui, palette, MENU);
                menu_title(ui, palette, GROUND, MENU);
            }
        }
    });
    picked
}

/// Les sortes, sur le bouton de la petite barre.
pub fn kinds(button: &Response, palette: &Palette, own: NoteKind) -> Option<NoteKind> {
    let mut picked = None;
    drop_down_until(button, palette, KIND, PopupCloseBehavior::CloseOnClick, |ui| {
        menu_title(ui, palette, KIND, KINDS_WIDTH);
        for kind in KINDS {
            let is_on = kind == own;
            let line = Line::new(Role::MenuItemRadio, note_texts::kind(kind), KINDS_WIDTH);
            let response = line.indent(INDENT).on(is_on).show(ui, palette);
            sign(ui, palette, kind, &response, is_on);
            if response.clicked() {
                picked = Some(kind);
            }
        }
    });
    picked
}

/// Le signe de cette sorte, devant sa ligne.
fn sign(ui: &Ui, palette: &Palette, kind: NoteKind, line: &Response, is_on: bool) {
    let center = pos2(line.rect.left() + 10.0 + SIGN / 2.0, line.rect.center().y);
    let is_lit = line.hovered() || line.has_focus() || is_on;
    paint(ui.painter(), palette, kind, center, is_lit);
}

/// Un « T » gras, ou le signe d'une note. `is_lit` : sur un fond de survol, qui s'inverse en contraste élevé.
fn paint(painter: &Painter, palette: &Palette, kind: NoteKind, center: Pos2, is_lit: bool) {
    let is_turned = is_lit && palette.scene == Theme::Contrast;
    let ink = if is_turned { palette.on_active } else { palette.ink };
    let side = f64::from(SIGN);
    match note_texts::look(kind).sign(Point::default(), side) {
        Some(drawn) => {
            let shapes = signs::shapes(&drawn, center.to_vec2(), |token| {
                if is_turned || token == kyf_scene::Token::Text {
                    ink
                } else {
                    theme::color(palette.scene, token)
                }
            });
            painter.extend(shapes);
        }
        None => {
            painter.text(center, Align2::CENTER_CENTER, "T", strong(SIGN), ink);
        }
    }
}
