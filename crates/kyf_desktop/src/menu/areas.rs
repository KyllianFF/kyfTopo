//! Les lignes du clic droit sur une zone (planche 2L).

use super::{Choice, allowed};
use crate::bar::key;
use crate::theme::Palette;
use crate::widgets::{Line, menu_rule};
use eframe::egui::{Ui, accesskit::Role};
use kyf_app::area_texts::{CONTENT, LOCK, UNLOCK};
use kyf_app::details::READ_ONLY;
use kyf_app::model::ObjectId;
use kyf_app::session::Session;
use kyf_app::shortcuts::{self, Action};

/// Pourquoi une zone n'a rien à choisir.
const EMPTY: &str = "Il n'y a rien dedans";

/// Vrai si le menu ne concerne que des zones, avec ou sans câbles.
pub fn concerns(session: &Session, target: &[ObjectId]) -> bool {
    let is_device = |id: &ObjectId| session.sheet().device(id).is_some();
    target.iter().any(|id| session.area(id).is_some()) && !target.iter().any(is_device)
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
        let name = shortcuts::of(action).map_or("", |line| line.name);
        let key = key(action);
        let line = Line::new(Role::MenuItem, name, width).key(&key);
        let line = allowed(line, action, session).show(ui, palette);
        line.clicked().then_some(Choice::Do(action))
    };
    if target.len() == 1 {
        asked = action(ui, Action::Rename);
    }
    let content = Line::new(Role::MenuItem, CONTENT, width);
    let content = if session.content(target).is_empty() {
        content.because(EMPTY)
    } else {
        content
    };
    if content.show(ui, palette).clicked() {
        asked = Some(Choice::Content);
    }
    let mut areas = target.iter().filter_map(|id| session.area(id));
    let is_locked = areas.all(|area| area.locked);
    let hold = Line::new(Role::MenuItem, if is_locked { UNLOCK } else { LOCK }, width);
    let hold = if session.changes() {
        hold
    } else {
        hold.because(READ_ONLY)
    };
    if hold.show(ui, palette).clicked() {
        asked = Some(Choice::LockAreas(!is_locked));
    }
    menu_rule(ui, palette, width);
    asked = action(ui, Action::Copy).or(asked);
    action(ui, Action::Duplicate).or(asked)
}
