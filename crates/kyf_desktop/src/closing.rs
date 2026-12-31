//! La question posée à la fermeture, dans la fenêtre : rien ne s'enregistre encore, et ce qui a changé serait perdu.

use crate::theme::{Palette, TEXT, regular, shadow, strong};
use crate::widgets::{Button, Look, SMALL_HEIGHT, panel_frame};
use eframe::egui::{
    self, Color32, Context, Modal, RichText, Stroke, Ui, ViewportCommand, WidgetInfo, accesskit::Role, vec2,
};

/// Largeur de la question, au plus.
const WIDTH: f32 = 420.0;
/// Marge autour.
const PAD: i8 = 18;

/// Où en est la fermeture.
#[derive(Default)]
pub struct Closing {
    /// La question est à l'écran.
    asks: bool,
    /// Elle vient de s'ouvrir : le clavier va au bouton sans risque.
    is_new: bool,
    /// L'utilisateur a dit oui : plus rien ne retient la fenêtre.
    accepted: bool,
}

impl Closing {
    /// Vrai si la question est à l'écran.
    pub fn asks(&self) -> bool {
        self.asks
    }

    /// Retire la question : plus rien ne serait perdu.
    pub fn forget(&mut self) {
        self.asks = false;
    }

    /// À chaque image, même fenêtre réduite. Si la fermeture est demandée alors que quelque chose a changé, la retient et pose la
    /// question.
    ///
    /// Windows qui s'arrête ne passe pas par ici : il n'attend aucune réponse, et la fenêtre se ferme.
    pub fn watch(&mut self, ctx: &Context, has_changes: impl FnOnce() -> bool) {
        let wanted = ctx.input(|input| input.viewport().close_requested());
        if !wanted || self.accepted || !has_changes() {
            return;
        }
        ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        // Demandée depuis la barre des tâches, la fenêtre est peut-être réduite.
        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
        if !self.asks {
            (self.asks, self.is_new) = (true, true);
        }
        ctx.request_repaint();
    }

    /// Pose la question, si elle est ouverte. `changed` : les noms des schémas modifiés.
    pub fn show(&mut self, ui: &Ui, palette: &Palette, changed: &[&str]) {
        if !self.asks {
            return;
        }
        let ctx = ui.ctx();
        let area = Modal::default_area(egui::Id::unique("Fermeture"))
            .accessible_name("Fermer kyfTopo ?")
            .role(Role::AlertDialog);
        let frame = panel_frame(palette)
            .stroke(Stroke::new(1.0, palette.border))
            .shadow(shadow(palette))
            .inner_margin(PAD);
        let modal = Modal::new(egui::Id::unique("Fermeture"))
            .area(area)
            .frame(frame)
            .backdrop_color(palette.veil);
        let room = ctx.content_rect().width() - 2.0 * f32::from(PAD) - 26.0;
        let response = modal.show(ctx, |ui| {
            ui.set_width(room.min(WIDTH));
            self.content(ui, palette, changed)
        });
        let answer = response.inner;
        // Échap, ou un clic à côté : on reste.
        if response.should_close() || answer == Some(false) {
            self.asks = false;
            ctx.request_repaint();
        } else if answer == Some(true) {
            self.accepted = true;
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }

    /// Rend la réponse : vrai pour fermer.
    fn content(&mut self, ui: &mut Ui, palette: &Palette, changed: &[&str]) -> Option<bool> {
        ui.spacing_mut().item_spacing.y = 10.0;
        let title = RichText::new("Fermer kyfTopo ?").font(strong(17.0));
        ui.label(title.color(palette.ink));
        let write = |ui: &mut Ui, text: &str, color: Color32| {
            let galley = ui
                .painter()
                .layout(text.to_owned(), regular(TEXT), color, ui.available_width());
            let (rect, label) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
            label.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
            ui.painter().galley(rect.min, galley, color);
        };
        write(ui, &what(changed), palette.ink);
        write(
            ui,
            "Cette version de kyfTopo n'enregistre rien : si vous fermez, ces changements seront perdus.",
            palette.second,
        );
        ui.add_space(4.0);
        let close = Button::text("Fermer sans garder", Look::Danger).small();
        let stay = Button::text("Rester", Look::Primary).small();
        let free = ui.available_width() - close.needs(ui) - stay.needs(ui);
        let mut answer = None;
        ui.allocate_ui(vec2(ui.available_width(), SMALL_HEIGHT), |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.horizontal(|ui| {
                if close.show(ui, palette).clicked() {
                    answer = Some(true);
                }
                ui.add_space(free);
                let stay = stay.show(ui, palette);
                if std::mem::take(&mut self.is_new) {
                    stay.request_focus();
                }
                if stay.clicked() {
                    answer = Some(false);
                }
            });
        });
        answer
    }
}

/// Ce qui a changé, en une phrase.
fn what(changed: &[&str]) -> String {
    match changed {
        [one] => format!("Le schéma « {one} » a changé depuis son ouverture."),
        all => {
            let names: Vec<String> = all.iter().map(|name| format!("« {name} »")).collect();
            format!(
                "{} schémas ont changé depuis leur ouverture : {}.",
                all.len(),
                names.join(", ")
            )
        }
    }
}
