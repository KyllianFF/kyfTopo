//! Un menu du pied ou des outils qui reste ouvert tant qu'on ne le ferme pas.

use crate::bar::{menu_frame, opened};
use crate::theme::{Palette, SMALL, regular};
use crate::widgets::{Glyph, clip_node};
use eframe::egui::{
    self, Align, Context, Id, PointerButton, Popup, PopupCloseBehavior, Response, Sense, Ui, WidgetInfo,
    accesskit::Role, pos2, vec2,
};

/// Avant un texte.
const BEFORE: f32 = 10.0;
/// La place d'un dessin devant une phrase.
const GLYPH: f32 = 16.0;

/// Un de ces menus.
pub struct Sheet {
    /// Son nom pour egui.
    pub id: Id,
    /// Son nom, tel qu'il se lit.
    pub name: &'static str,
    /// Sa largeur, sans son cadre.
    pub width: f32,
}

impl Sheet {
    /// Vrai s'il est ouvert.
    pub fn is_open(&self, ctx: &Context) -> bool {
        Popup::is_id_open(ctx, self.id)
    }

    /// Sur son bouton. Le contenu reçoit sa largeur.
    pub fn on<R>(
        &self,
        button: &Response,
        palette: &Palette,
        content: impl FnOnce(&mut Ui, f32) -> R,
    ) -> Option<R> {
        let popup = opened(button, self.id);
        if button.clicked() && !button.clicked_by(PointerButton::Primary) {
            self.take_keyboard(&button.ctx);
        }
        self.show(popup, button, palette, |ui| content(ui, self.width))
    }

    /// Ouvert au clavier, il le prendra dès qu'il aura sa place.
    fn take_keyboard(&self, ctx: &Context) {
        ctx.data_mut(|data| data.insert_temp(self.id.with("clavier"), true));
    }

    /// Vrai une fois, quand ce menu vient de s'ouvrir au clavier : à lui de le donner à une ligne.
    pub fn takes(&self, ui: &Ui) -> bool {
        let id = self.id.with("clavier");
        !ui.is_sizing_pass() && ui.data_mut(|data| data.remove_temp::<bool>(id)).is_some()
    }

    fn show<R>(
        &self,
        popup: Popup<'_>,
        button: &Response,
        palette: &Palette,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> Option<R> {
        let (ctx, id) = (&button.ctx, self.id.with("a le clavier"));
        // Échap a déjà repris le clavier : il compte tel qu'il était à l'image d'avant.
        let had_keyboard = ctx.data(|data| data.get_temp::<bool>(id)) == Some(true);
        let shown = popup
            .accessible_name(self.name)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .frame(menu_frame(palette))
            .show(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let inner = content(ui);
                let (focused, layer) = (ui.memory(|memory| memory.focused()), ui.layer_id());
                let has_keyboard = focused
                    .and_then(|focused| ui.ctx().read_response(focused))
                    .is_some_and(|response| response.layer_id == layer);
                ui.data_mut(|data| data.insert_temp(id, has_keyboard));
                inner
            })?;
        let by_mouse = ctx.input(|input| input.pointer.any_click());
        if shown.response.should_close() && !by_mouse && had_keyboard {
            // Le clavier retourne d'où il vient, pas au plan.
            button.request_focus();
        }
        Some(shown.inner)
    }
}

/// Une phrase sous un groupe. Trop longue, elle passe à la ligne.
pub fn said(ui: &mut Ui, palette: &Palette, text: &str, width: f32, glyph: Option<Glyph>) {
    let before = BEFORE + glyph.map_or(0.0, |_| GLYPH + 4.0);
    let mut job = egui::text::LayoutJob::simple(
        text.to_owned(),
        regular(SMALL),
        palette.second,
        width - before - BEFORE,
    );
    job.halign = Align::Min;
    let galley = ui.painter().layout_job(job);
    let (rect, label) = ui.allocate_exact_size(vec2(width, galley.size().y + 8.0), Sense::hover());
    label.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    clip_node(ui, &label);
    if let Some(glyph) = glyph {
        let at = pos2(rect.left() + BEFORE + GLYPH / 2.0, rect.center().y);
        glyph.paint_in(ui.painter(), at, 14.0, palette.second);
    }
    let at = pos2(rect.left() + before, rect.top() + 2.0);
    ui.painter().galley(at, galley, palette.second);
}
