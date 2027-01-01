//! « Présenter » dans la fenêtre : y entrer, en sortir, et ce qui attend pendant ce temps. L'enregistrement et les copies de reprise
//! continuent, sans rien en dire : ce qui est à lire ou à choisir vient à la sortie.

use super::App;
use crate::banner;
use crate::presenting::Presenting;
use crate::theme::Palette;
use eframe::egui::{Context, Id, Popup, Ui, ViewportCommand};
use kyf_app::tabs::Question;

/// La fenêtre et le clavier d'avant.
#[derive(Clone, Copy)]
struct Before {
    is_full: bool,
    is_maximized: bool,
    /// Ce qui avait le clavier, et vrai si l'on est entré avec lui.
    keyboard: Option<(Id, bool)>,
}

/// La présentation en cours, et ce qu'il faut rendre en sortant.
pub(super) struct Shown {
    presenting: Presenting,
    before: Before,
}

impl App {
    /// Ce que l'on présente, s'il y a lieu.
    pub fn presenting(&self) -> Option<&Presenting> {
        self.presented.as_ref().map(|shown| &shown.presenting)
    }

    /// Montre le plan seul, en plein écran, sur l'écran où est la fenêtre. Ce qui s'écrivait est d'abord gardé, et un geste en cours
    /// s'arrête. Le schéma ouvert reste où il est, avec sa vue et son choix : il revient tel quel.
    pub(super) fn present(&mut self, ctx: &Context) {
        let Some(work) = self.open.shown().filter(|_| !self.asks()) else {
            return;
        };
        let is_keyed = !ctx.input(|input| input.pointer.any_click());
        let focused = ctx.memory(|memory| memory.focused());
        self.leave_plan(ctx);
        Popup::close_all(ctx);
        self.search.close();
        if let Some(id) = focused {
            ctx.memory_mut(|memory| memory.surrender_focus(id));
        }
        let (is_full, is_maximized) = ctx.input(|input| {
            let own = input.viewport();
            (own.fullscreen == Some(true), own.maximized == Some(true))
        });
        if !is_full {
            // Encore agrandie, la fenêtre laisserait la place de la barre des tâches au lieu de la couvrir.
            if is_maximized {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
            }
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(true));
        }
        // GARDE : l'écran des pages donnera ici le rang de celle que l'on regarde.
        let presenting = Presenting::new(ctx, work, self.open.session(), 0);
        self.presented = Some(Box::new(Shown {
            presenting,
            before: Before {
                is_full,
                is_maximized,
                keyboard: focused.map(|id| (id, is_keyed)),
            },
        }));
        ctx.request_repaint();
    }

    /// Revient au plan, et rend la fenêtre et le clavier d'avant. Sans présentation, ne fait rien.
    pub(super) fn stop_presenting(&mut self, ctx: &Context) {
        let Some(shown) = self.presented.take() else {
            return;
        };
        let Before {
            is_full,
            is_maximized,
            keyboard,
        } = shown.before;
        if !is_full {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
            if is_maximized {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
            }
        }
        if let Some((id, is_keyed)) = keyboard {
            self.give_back_keyboard(id, is_keyed);
        }
        // La question qui attendait n'attend plus.
        if self.open.tabs.question(self.open.now(ctx)).is_some() {
            self.expect_answer();
        }
        ctx.request_repaint();
    }

    /// Vrai si l'on présente encore. Une fermeture, ou un autre schéma arrivé entre-temps, y met fin : on ne montre que ce qui a été
    /// demandé.
    pub(super) fn presents(&mut self, ctx: &Context) -> bool {
        let Some(shown) = &self.presented else {
            return false;
        };
        let is_covered =
            self.home.is_open() || self.preferences.is_open() || self.open.tabs.history().is_some();
        let is_same = self.open.shown() == Some(shown.presenting.work());
        let stays = is_same && !is_covered && !self.asks() && !self.leaves();
        if !stays {
            self.stop_presenting(ctx);
        }
        stays
    }

    /// Une image de la présentation, à la place de toute la fenêtre.
    pub(super) fn show_presenting(&mut self, ui: &Ui, palette: &Palette) {
        let ctx = ui.ctx();
        // Le plan du schéma ouvert finit de se calculer derrière.
        self.compute(ctx);
        banner::say(ui, None);
        // Un fichier déposé attend la sortie, comme celui d'un autre lancement : le public ne voit que ce que l'on présente.
        let dropped = ctx.input(|input| input.raw.dropped_files.clone());
        let dropped = dropped.iter().map(|file| file.path().to_owned());
        self.files.dropped.extend(dropped);
        let question = self.open.tabs.question(self.open.now(ctx));
        let is_changed = matches!(question, Some(Question::Conflict(_)));
        let mut quits = false;
        if let Some(Shown { presenting, .. }) = self.presented.as_deref_mut() {
            presenting.follow(self.open.session());
            presenting.warn(ctx, is_changed);
            quits = presenting.show(ui, palette, &mut self.drawings);
        }
        self.notices.wait(ui);
        self.hide_title(ctx);
        self.keyboard = None;
        if quits {
            self.stop_presenting(ctx);
        }
        self.compute(ctx);
        self.turn_again(ctx);
    }
}
