//! Les lignes du clic droit sur un texte ou une note (planche 2L).

use super::{Choice, allowed};
use crate::bar::key;
use crate::theme::Palette;
use crate::widgets::{Line, menu_rule, menu_title};
use eframe::egui::{Ui, accesskit::Role};
use kyf_app::details::READ_ONLY;
use kyf_app::model::ObjectId;
use kyf_app::note_texts::{EDIT, KIND, KINDS, kind};
use kyf_app::session::Session;
use kyf_app::shortcuts::{self, Action};

/// Vrai si le menu ne concerne que des notes, avec ou sans câbles.
pub fn concerns(session: &Session, target: &[ObjectId]) -> bool {
    let is_other = |id: &ObjectId| session.sheet().device(id).is_some() || session.area(id).is_some();
    target.iter().any(|id| session.note(id).is_some()) && !target.iter().any(is_other)
}

/// Les lignes, jusqu'au filet avant « Retirer ».
pub fn lines(
    ui: &mut Ui,
    palette: &Palette,
    session: &Session,
    target: &[ObjectId],
    width: f32,
) -> Option<Choice> {
    let mut asked = None;
    let action = |ui: &mut Ui, action: Action| {
        let name = match action {
            Action::Rename => EDIT,
            _ => shortcuts::of(action).map_or("", |line| line.name),
        };
        let key = key(action);
        let line = Line::new(Role::MenuItem, name, width).key(&key);
        let line = allowed(line, action, session).show(ui, palette);
        line.clicked().then_some(Choice::Do(action))
    };
    if target.len() == 1 {
        asked = action(ui, Action::Rename);
        menu_rule(ui, palette, width);
    }
    menu_title(ui, palette, KIND, width);
    let notes: Vec<_> = target.iter().filter_map(|id| session.note(id)).collect();
    for own in KINDS {
        let is_on = notes.iter().all(|note| note.kind == own);
        let line = Line::new(Role::MenuItemRadio, kind(own), width).on(is_on);
        let line = if session.changes() {
            line
        } else {
            line.because(READ_ONLY)
        };
        if line.show(ui, palette).clicked() {
            asked = Some(Choice::NoteKind(own));
        }
    }
    menu_rule(ui, palette, width);
    asked = action(ui, Action::Copy).or(asked);
    action(ui, Action::Duplicate).or(asked)
}
