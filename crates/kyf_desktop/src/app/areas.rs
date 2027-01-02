//! Les zones : tracer, entourer, régler depuis la petite barre ou le clic droit (planche 2L).

use super::App;
use crate::areas::Pick;
use crate::bar::Bars;
use crate::input;
use crate::rename::AreaChange;
use eframe::egui::{Context, Ui};
use kyf_app::model::ObjectId;
use kyf_app::session::Session;
use kyf_app::shortcuts::Action;
use kyf_app::tools::{Effect, Tools};
use kyf_app::{AreaCommand, AreaSetting, Command};

impl App {
    /// Fait ce que demande le menu « Zone ».
    pub(super) fn take_area(&mut self, ui: &Ui, pick: Pick, bars: &Bars) {
        let pose: fn(&mut Tools, &mut Session, Pick) -> Effect = |tools, session, pick| match pick {
            Pick::Surround => tools.surround(session),
            Pick::Kind(kind, _) => tools.pose_area(kind, session),
            Pick::Shape(_) => Effect::None,
        };
        match pick {
            Pick::Shape(shape) => self.tools.set_shape(shape),
            Pick::Surround | Pick::Kind(_, true) => {
                input::spend_enter(ui.ctx());
                self.keep_typing(ui.ctx());
                self.put_away();
                self.notices.clear();
                self.pose_with(ui, |tools, session| pose(tools, session, pick), false, bars);
            }
            Pick::Kind(kind, false) => {
                self.keep_typing(ui.ctx());
                self.put_away();
                self.notices.clear();
                let session = self.open.session_mut();
                // La reprendre dans le menu ne la repose pas.
                self.tools.disarm(session);
                self.tools.take_area(kind, session);
            }
        }
    }

    /// Ouvre le nom de cette zone. Faux si ce n'en est pas une.
    pub(super) fn name_area(&mut self, ui: &Ui, id: &ObjectId, bars: &Bars) -> bool {
        let Some(name) = self.session().area(id).map(|area| area.name.clone()) else {
            return false;
        };
        let ctx = ui.ctx();
        self.catalog.close();
        self.insert.close();
        self.session_mut().select_only([id.clone()]);
        self.session_mut().go_to(Some(id), bars.insets());
        if let Some(named) = self.rename.open_area(ctx, id, &name) {
            self.name(ui, named, bars);
        }
        ctx.request_repaint();
        true
    }

    /// Ce qui donne ce nom à cet objet.
    pub(super) fn naming_of(&self, id: &ObjectId, name: String) -> Command {
        if self.session().area(id).is_some() {
            let area = id.clone();
            Command::Areas(AreaCommand::Rename { area, name })
        } else {
            let device = id.clone();
            Command::Rename { device, name }
        }
    }

    /// Ce que demande la petite barre d'une zone.
    pub(super) fn change_area(&mut self, ui: &Ui, change: AreaChange, bars: &Bars) {
        match change {
            AreaChange::Remove => self.act(Action::Delete, bars, ui),
            AreaChange::Set(setting) => self.set_areas(setting, ui.ctx()),
        }
    }

    /// Règle les zones choisies.
    pub(super) fn set_areas(&mut self, setting: AreaSetting, ctx: &Context) {
        let areas = self.session().selected_areas();
        let objects: Vec<ObjectId> = areas.iter().map(|area| area.id.clone()).collect();
        let command = Command::Areas(AreaCommand::Set { objects, setting });
        if let Err(refused) = self.session_mut().play(&command) {
            self.refuse(&refused, ctx);
        }
        ctx.request_repaint();
    }

    /// Choisit ce que contiennent les zones choisies, à leur place.
    pub(super) fn choose_content(&mut self, ctx: &Context) {
        let session = self.session_mut();
        let content = session.content(session.selection());
        if !content.is_empty() {
            session.select_only(content);
        }
        ctx.request_repaint();
    }

    /// Montre une zone trouvée. Faux si ce n'en est pas une.
    pub(super) fn go_to_area(&mut self, id: &ObjectId, ctx: &Context) -> bool {
        let document = self.session().document();
        let Some(area) = document.areas().iter().find(|area| area.id == *id) else {
            return false;
        };
        if let Some(page) = document.page_rank(area.page.as_ref()) {
            self.turn_page(page, ctx);
        }
        self.session_mut().reveal_area(id);
        true
    }
}
