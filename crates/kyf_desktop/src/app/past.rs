//! Les versions précédentes dans la fenêtre : quand leur écran s'ouvre, et ce qu'il fait faire.

use super::App;
use crate::banner;
use crate::bar::EDGE;
use crate::notice::Pressed;
use crate::theme::Palette;
use crate::versions::{Ask, See};
use eframe::egui::{Context, Popup, Ui};

impl App {
    /// « Versions précédentes… », pour le schéma que l'on regarde.
    pub(super) fn show_history(&mut self, ctx: &Context) {
        let Some(work) = self.open.shown() else {
            return;
        };
        self.leave_plan(ctx);
        Popup::close_all(ctx);
        let now = self.open.now(ctx);
        self.versions.open(work, self.session().view());
        self.open.tabs.show_history(work, now);
        ctx.request_repaint();
    }

    /// Ferme cet écran, s'il est ouvert : le schéma revient tel qu'il était, au même endroit de son plan.
    pub(super) fn hide_history(&mut self, ctx: &Context) {
        if self.open.tabs.history().is_some() {
            let now = self.open.now(ctx);
            self.open.tabs.hide_history(now);
            ctx.request_repaint();
        }
        self.give_view_back();
    }

    /// Rend sa vue au schéma, une fois l'écran fermé. Il peut s'être fermé seul : on est revenu à une version.
    pub(super) fn give_view_back(&mut self) {
        let shown = self.open.shown();
        if let Some(view) = shown.and_then(|work| self.versions.give_back(work)) {
            self.session_mut().set_view(view);
        }
    }

    /// Dessine cet écran à la place du plan et de ses barres.
    pub(super) fn show_versions(&mut self, ui: &mut Ui, palette: &Palette) {
        self.compute(ui.ctx());
        banner::say(ui, None);
        let is_asking = self.asks();
        self.versions.plan(ui, self.open.session_mut());
        let version = self.session().version();
        let name = self
            .open
            .tabs
            .shown()
            .map(kyf_app::tabs::Tab::name)
            .unwrap_or_default();
        let (open, versions, now) = (&self.open, &mut self.versions, self.open.date());
        let asks = open.tabs.history().map(|history| {
            open.dated(|clock| {
                let see = See {
                    history,
                    name: &name,
                    now,
                    clock,
                    is_asking,
                };
                versions.show(ui, palette, &see)
            })
        });
        if is_asking {
            self.notices.wait(ui);
        } else if let (Some(Pressed::File(button, work)), _) =
            self.notices.show(ui, palette, version, None, EDGE)
        {
            self.press(button, work, ui.ctx());
        }
        self.show_tabs(ui, palette);
        for ask in asks.into_iter().flatten() {
            ui.ctx().request_repaint();
            self.expect_answer();
            let now = self.open.now(ui.ctx());
            match ask {
                Ask::Look(version) => self.open.tabs.look_at(version, now),
                Ask::Press(button) => {
                    if let Some(work) = self.open.shown() {
                        self.press(button, work, ui.ctx());
                    }
                }
                Ask::Close => self.hide_history(ui.ctx()),
            }
        }
        self.show_asking(ui, palette);
        let focused = ui.memory(|memory| memory.focused());
        self.keyboard = focused.map(|id| (id, ui.ctx().text_edit_focused()));
        self.compute(ui.ctx());
        self.turn_again(ui.ctx());
    }
}
