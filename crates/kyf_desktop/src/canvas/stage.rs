//! Le plan que l'on présente : le même dessin et le même survol, sans quadrillage, sans choix et sans aucun geste qui modifie.

use super::Canvas;
use crate::drawings::Drawings;
use crate::theme::{self, Palette};
use eframe::egui::{CursorIcon, Rect, Sense, Ui, WidgetInfo, accesskit::Role};
use kyf_app::presenting::texts;
use kyf_app::session::Session;
use kyf_scene::Token;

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
    /// Peint le plan, et suit la molette, le pavé tactile et le glisser : ils ne changent que la vue. Vrai si elle vient de changer.
    pub fn show(&mut self, ui: &Ui, rect: Rect, session: &mut Session, drawings: &mut Drawings) -> bool {
        // Sans le clavier : il irait droit à la barre, et un plan que l'on ne fait que montrer n'a rien à lui donner.
        let plan = ui.interact(rect, ui.scope_id().with("scène"), Sense::DRAG);
        let count = session.document().devices().len();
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
        let scene = Palette::now(ui.ctx()).scene;
        ui.painter_at(rect)
            .rect_filled(rect, 0, theme::color(scene, Token::Plan));
        self.canvas.paint(ui, rect, session, drawings, None, moving);
        session.view() != before
    }

    /// Une autre page arrive : rien de l'ancienne ne s'efface en douceur par-dessus elle.
    pub fn leave(&mut self) {
        *self = Self::default();
    }
}
