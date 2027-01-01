//! Le plan que l'on présente : le même dessin et le même survol, sans quadrillage, sans choix et sans aucun geste qui modifie.

use super::{Canvas, local};
use crate::drawings::Drawings;
use crate::theme::{self, Palette};
use eframe::egui::{CursorIcon, Rect, Sense, Ui, WidgetInfo, accesskit::Role};
use kyf_app::presenting::texts;
use kyf_app::session::Session;
use kyf_scene::Token;

/// Ce qui vient de se passer sur le plan.
#[derive(Clone, Copy, Debug, Default)]
pub struct Seen {
    /// La vue vient de changer.
    pub has_moved: bool,
    /// La page où mène le renvoi que l'on vient de cliquer.
    pub page: Option<usize>,
}

/// Ce que la scène retient d'une image à l'autre.
pub struct Stage {
    canvas: Canvas,
}

impl Default for Stage {
    fn default() -> Self {
        Self {
            canvas: Canvas {
                is_bare: true,
                ..Canvas::default()
            },
        }
    }
}

impl Stage {
    /// Peint le plan, et suit la molette, le pavé tactile et le glisser : ils ne changent que la vue. Un clic ne fait rien, sauf sur un
    /// renvoi : il mène à sa page, comme les flèches au clavier.
    pub fn show(&mut self, ui: &Ui, rect: Rect, session: &mut Session, drawings: &mut Drawings) -> Seen {
        // Sans le clavier : il irait droit à la barre, et un plan que l'on ne fait que montrer n'a rien à lui donner.
        let plan = ui.interact(rect, ui.scope_id().with("scène"), Sense::DRAG);
        let count = session.sheet().devices().len();
        plan.widget_info(|| WidgetInfo::labeled(Role::Image, true, texts::plan(count)));
        let before = session.view();
        self.canvas.scrolling(ui, &plan, rect, session);
        if plan.dragged() {
            let by = plan.drag_delta();
            session.pan_by(f64::from(by.x), f64::from(by.y));
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        }
        let moving = self.canvas.zooming(ui, session.view().zoom);
        self.canvas
            .hover(&plan, rect, session, moving || plan.dragged(), false);
        let is_still = !moving && !plan.dragged();
        let exit = plan.hover_pos().filter(|_| is_still);
        let exit = exit.and_then(|at| session.exit_at(local(rect, at)));
        if exit.is_some() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        // Le plan n'attend que d'être glissé : un clic y est un appui relâché sans avoir bougé.
        let is_clicked = plan.drag_stopped() && ui.input(|input| input.pointer.primary_clicked());
        let page = exit
            .filter(|_| is_clicked)
            .and_then(|rank| session.page_past(rank));
        let scene = Palette::now(ui.ctx()).scene;
        ui.painter_at(rect)
            .rect_filled(rect, 0, theme::color(scene, Token::Plan));
        self.canvas
            .paint(ui, rect, session, drawings, None, (exit, moving));
        Seen {
            has_moved: session.view() != before,
            page,
        }
    }

    /// Une autre page arrive : rien de l'ancienne ne s'efface en douceur par-dessus elle.
    pub fn leave(&mut self) {
        *self = Self::default();
    }
}
