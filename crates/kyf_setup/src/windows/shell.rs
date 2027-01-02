//! La vraie fenêtre : elle relie une page, son moteur et Windows.

use super::native::Native;
use super::work::{Installer, Remover};
use crate::Outcome;
use crate::installing::{self, Home};
use crate::leaving::{self, Leaving};
use crate::removing;
use crate::setup::{self, Setup};
use crate::sheet::Sheet;
use crate::view::{LEAST, SIZE, View};
use eframe::egui::{IconData, Ui, ViewportBuilder, ViewportCommand, Visuals};
use eframe::{CreationContext, Frame, NativeOptions};
use kyf_ui::theme;
use std::process::ExitCode;

/// Un des deux programmes.
pub trait Program {
    type Act: Copy;
    /// Écoute le moteur, et lui donne ce que la page demande.
    fn turn(&mut self);
    fn sheet(&self) -> Sheet<Self::Act>;
    fn press(&mut self, act: Self::Act);
    /// La croix.
    fn leave(&mut self);
    fn is_over(&self) -> bool;
}

/// L'installateur et son moteur.
pub struct Installing {
    setup: Setup,
    work: Installer,
    home: Home,
}

impl Installing {
    pub fn new(setup: Setup, work: Installer, home: Home) -> Self {
        Self { setup, work, home }
    }
}

impl Program for Installing {
    type Act = setup::Act;

    fn turn(&mut self) {
        while let Some(news) = self.work.heard() {
            self.setup.hear(news);
        }
        for task in self.setup.take_tasks() {
            self.work.take(task);
        }
    }

    fn sheet(&self) -> Sheet<setup::Act> {
        installing::sheet(&self.setup, &self.home)
    }

    fn press(&mut self, act: setup::Act) {
        self.setup.press(act);
    }

    fn leave(&mut self) {
        self.setup.leave();
    }

    fn is_over(&self) -> bool {
        self.setup.is_over
    }
}

/// Le désinstallateur et son moteur.
pub struct Removing {
    leaving: Leaving,
    work: Remover,
    home: Home,
}

impl Removing {
    pub fn new(leaving: Leaving, work: Remover, home: Home) -> Self {
        Self { leaving, work, home }
    }
}

impl Program for Removing {
    type Act = leaving::Act;

    fn turn(&mut self) {
        while let Some(news) = self.work.heard() {
            self.leaving.hear(news);
        }
        for task in self.leaving.take_tasks() {
            self.work.take(task);
        }
    }

    fn sheet(&self) -> Sheet<leaving::Act> {
        removing::sheet(&self.leaving, &self.home)
    }

    fn press(&mut self, act: leaving::Act) {
        self.leaving.press(act);
    }

    fn leave(&mut self) {
        self.leaving.leave();
    }

    fn is_over(&self) -> bool {
        self.leaving.is_over
    }
}

struct Shell<P> {
    program: P,
    view: View,
    native: Native,
}

impl<P: Program> eframe::App for Shell<P> {
    fn clear_color(&self, _: &Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 1.0]
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut Frame) {
        let ctx = ui.ctx().clone();
        self.native.update(&ctx, frame, &mut self.view);
        if ctx.input(|input| input.viewport().close_requested()) && !self.program.is_over() {
            self.program.leave();
            if !self.program.is_over() {
                // Le moteur finit ou remet tout d'abord.
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            }
        }
        self.program.turn();
        if let Some(act) = self.view.show(ui, &self.program.sheet()) {
            self.program.press(act);
            self.program.turn();
            ctx.request_repaint();
        }
        self.native.answers(&ctx, &mut self.view);
        if self.program.is_over() {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }

    fn on_exit(&mut self) {
        self.native.leave();
    }
}

/// Ouvre la fenêtre, et attend qu'elle se ferme.
pub fn open<P: Program + 'static>(
    title: &str,
    program: impl FnOnce(&CreationContext<'_>) -> P + 'static,
) -> ExitCode {
    let options = NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title(title)
            .with_inner_size(SIZE)
            .with_min_inner_size(LEAST)
            .with_maximize_button(false)
            // Vide : sinon, eframe met le signe d'egui. La nôtre est dans le programme.
            .with_icon(IconData::default())
            .with_decorations(false),
        centered: true,
        dithering: false,
        wgpu_options: kyf_ui::graphics(),
        ..NativeOptions::default()
    };
    let done = eframe::run_native(
        title,
        options,
        Box::new(|context| {
            theme::install(&context.egui_ctx);
            Ok(Box::new(Shell {
                program: program(context),
                view: View::default(),
                native: Native::new(context),
            }))
        }),
    );
    match done {
        Ok(()) => Outcome::Done.into(),
        Err(_) => Outcome::NoWindow.into(),
    }
}
