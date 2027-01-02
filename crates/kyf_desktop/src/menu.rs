//! Le menu de ce qui est choisi : clic droit, touche Menu ou Maj+F10 (planche 3D).

use crate::also;
use crate::arrange;
use crate::bar::{key, menu_frame};
use crate::sheet::said;
use crate::theme::Palette;
use crate::widgets::{Glyph, Line, menu_rule, menu_title};
use eframe::egui::{self, Popup, PopupKind, Pos2, SetOpenCommand, Ui, accesskit::Role};
use kyf_app::Arrange;
use kyf_app::area_texts;
use kyf_app::arrange::devices;
use kyf_app::details::{self, READ_ONLY};
use kyf_app::model::{NoteKind, ObjectId};
use kyf_app::note_texts;
use kyf_app::page_texts;
use kyf_app::relations;
use kyf_app::session::Session;
use kyf_app::shortcuts::{self, Action};
use kyf_app::texts;

mod areas;
mod notes;

/// Largeur du menu.
const WIDTH: f32 = 230.0;
/// La même en lecture seule : la raison tient sur une ligne.
const READS: f32 = 250.0;

/// Le nom du menu pour egui.
fn id() -> egui::Id {
    egui::Id::unique("Menu du plan")
}

/// Ce que demande une ligne.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// Une action de la table des raccourcis.
    Do(Action),
    /// Ranger les équipements choisis.
    Arrange(Arrange),
    /// Montrer aussi les équipements choisis sur cette page.
    Also(also::Page),
    /// Les retirer de toutes les pages.
    Erase,
    /// Choisir ce que contiennent les zones choisies.
    Content,
    /// Verrouiller la place des zones choisies, ou la libérer.
    LockAreas(bool),
    /// Donner cette sorte aux notes choisies.
    NoteKind(NoteKind),
}

/// Ferme le menu, s'il est ouvert : on vient de toucher au plan.
pub fn close(ctx: &egui::Context) {
    Popup::close_id(ctx, id());
}

/// Le menu, et où il s'est ouvert.
#[derive(Default)]
pub struct Menu {
    at: Pos2,
    opens: bool,
    /// Ce qui était choisi à l'ouverture : le menu ne concerne rien d'autre.
    target: Vec<ObjectId>,
}

impl Menu {
    /// L'ouvre à cette place de la fenêtre, pour ce qui est choisi.
    pub fn open(&mut self, at: Pos2, session: &Session) {
        *self = Self {
            at,
            opens: true,
            target: session.selection().to_vec(),
        };
    }

    /// Ce que le menu concerne.
    pub fn target(&self) -> &[ObjectId] {
        &self.target
    }

    /// Pose le menu s'il est ouvert. Rend ce qui est demandé, pour [`Menu::target`].
    pub fn show(&mut self, ui: &Ui, palette: &Palette, session: &Session) -> Option<Choice> {
        let opens = std::mem::take(&mut self.opens);
        let mut asked = None;
        let at = also::held(ui.ctx(), id(), self.at);
        let popup = Popup::new(id(), ui.ctx().clone(), at, ui.layer_id())
            .kind(PopupKind::Menu)
            .open_memory(opens.then_some(SetOpenCommand::Bool(true)))
            .accessible_name("Menu de ce qui est choisi")
            .close_behavior(also::closes(ui))
            .gap(0.0)
            .frame(menu_frame(palette));
        let width = if session.changes() { WIDTH } else { READS };
        popup.show(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if let Some(page) = also::inside(ui, palette, session, &self.target, width) {
                asked = page.map(Choice::Also);
                return;
            }
            menu_title(ui, palette, &title(session, &self.target), width);
            let are_areas = areas::concerns(session, &self.target);
            let moves = devices(session, &self.target);
            let are_notes = notes::concerns(session, &self.target);
            let devices = if are_areas || are_notes { 0 } else { moves };
            if are_areas {
                asked = areas::lines(ui, palette, session, &self.target, width);
            } else if are_notes {
                asked = notes::lines(ui, palette, session, &self.target, width);
            } else if devices == 0 {
                asked = cables(ui, palette, session, &self.target, width);
            }
            if let [only] = &*self.target
                && session.document().rank(only).is_some()
            {
                let name = shortcuts::of(Action::Connect).map_or("", |line| line.name);
                let key = key(Action::Connect);
                let line = Line::new(Role::MenuItem, name, width).key(&key);
                if allowed(line, Action::Connect, session)
                    .show(ui, palette)
                    .clicked()
                {
                    asked = Some(Choice::Do(Action::Connect));
                }
                let name = shortcuts::of(Action::Properties).map_or("", |line| line.name);
                let key = crate::bar::key(Action::Properties);
                let line = Line::new(Role::MenuItem, name, width).key(&key);
                if line.show(ui, palette).clicked() {
                    asked = Some(Choice::Do(Action::Properties));
                }
                menu_rule(ui, palette, width);
            }
            if devices > 0 && session.changes() {
                let page = also::line(ui, palette, session, &self.target, width);
                asked = page.map(Choice::Also).or(asked);
                menu_rule(ui, palette, width);
            }
            // Des câbles seuls ne se copient pas.
            let copies: &[Action] = if devices > 0 {
                &[Action::Copy, Action::Duplicate]
            } else {
                &[]
            };
            for &action in copies {
                let name = shortcuts::of(action).map_or("", |line| line.name);
                let key = key(action);
                let line = Line::new(Role::MenuItem, name, width).key(&key);
                let line = allowed(line, action, session);
                if line.show(ui, palette).clicked() {
                    asked = Some(Choice::Do(action));
                }
            }
            menu_rule(ui, palette, width);
            if moves > 1 {
                let how = arrange::lines(ui, palette, (moves, session.changes()), width);
                asked = how.map(Choice::Arrange).or(asked);
                menu_rule(ui, palette, width);
            }
            let key = key(Action::Delete);
            let is_elsewhere = also::is_elsewhere(session, &self.target);
            let name = if is_elsewhere {
                page_texts::LEAVE
            } else {
                "Retirer"
            };
            let remove = Line::new(Role::MenuItem, name, width).key(&key).alert();
            if allowed(remove, Action::Delete, session)
                .show(ui, palette)
                .clicked()
            {
                asked = Some(Choice::Do(Action::Delete));
            }
            if is_elsewhere {
                let erase = Line::new(Role::MenuItem, page_texts::ERASE, width).alert();
                if allowed(erase, Action::Delete, session)
                    .show(ui, palette)
                    .clicked()
                {
                    asked = Some(Choice::Erase);
                }
            }
            if !session.changes() {
                said(ui, palette, READ_ONLY, width, Some(Glyph::Lock));
            }
        });
        asked
    }
}

/// Les lignes des câbles et des relations seuls : réunir les câbles s'il y en a plusieurs, puis leurs propriétés.
fn cables(
    ui: &mut Ui,
    palette: &Palette,
    session: &Session,
    target: &[ObjectId],
    width: f32,
) -> Option<Choice> {
    let mut asked = None;
    let is_cable = target.iter().all(|id| session.link(id).is_some());
    if target.len() > 1 && is_cable {
        let refusal = details::unite_cables(session.document(), target).err();
        let line = Line::new(Role::MenuItem, details::UNITE, width);
        let line = match &refusal {
            Some(why) if session.changes() => line.because(why).beside(),
            _ => allowed(line, Action::Bundle, session),
        };
        if line.show(ui, palette).clicked() {
            asked = Some(Choice::Do(Action::Bundle));
        }
    }
    let name = shortcuts::of(Action::Properties).map_or("", |line| line.name);
    let key = key(Action::Properties);
    let line = Line::new(Role::MenuItem, name, width).key(&key);
    if line.show(ui, palette).clicked() {
        asked = Some(Choice::Do(Action::Properties));
    }
    asked
}

/// La ligne de cette action, grisée avec sa raison si le schéma se regarde seulement.
fn allowed<'a>(line: Line<'a>, action: Action, session: &Session) -> Line<'a> {
    if session.allows(action) {
        line
    } else {
        line.because(READ_ONLY)
    }
}

/// Ce que le menu concerne.
fn title(session: &Session, target: &[ObjectId]) -> String {
    match target {
        [id] => match session.document().device(id) {
            Some(device) => device.name.clone(),
            None => match session.area(id) {
                Some(area) => area_texts::name(area).to_owned(),
                None => match session.note(id) {
                    Some(note) => note_texts::title(note),
                    None => match session.relation(id) {
                        Some(own) => relations::line(session.document(), own, session.has_newer_kind(id)),
                        None => session.name(id).unwrap_or_default(),
                    },
                },
            },
        },
        all if notes::concerns(session, all) => match all.iter().all(|id| session.note(id).is_some()) {
            true => format!("{} notes", all.len()),
            false => format!("{} objets", all.len()),
        },
        all if areas::concerns(session, all) => match all.iter().all(|id| session.area(id).is_some()) {
            true => format!("{} zones", all.len()),
            false => format!("{} objets", all.len()),
        },
        all if all.iter().all(|id| session.link(id).is_some()) => details::several(0, all.len()),
        all if all.iter().all(|id| session.relation(id).is_some()) => relations::counted(all.len()),
        all => texts::elements(all.len()),
    }
}
