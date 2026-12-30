//! Ce que la vraie fenêtre demande à Windows : la couleur de son fond, les animations et le contraste élevé.

use crate::theme;
use eframe::egui::{Color32, Context, Style};

/// Ce qu'on sait de la fenêtre d'une image à l'autre.
#[derive(Default)]
pub struct Native {
    ground: Option<Color32>,
    focused: Option<bool>,
}

impl Native {
    /// À appeler à chaque image, avant qu'elle soit peinte.
    pub fn update(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        // Lu à l'ouverture, puis quand la fenêtre reprend ou perd la main : on revient peut-être des réglages de Windows.
        let focused = ctx.input(|input| input.focused);
        if self.focused.replace(focused) != Some(focused) {
            let length = if kyf_windows::animations() {
                Style::default().animation_time
            } else {
                0.0
            };
            // egui suit la même durée pour ses propres animations, et le plan la regarde aussi.
            ctx.all_styles_mut(|style| style.animation_time = length);
            theme::set_contrast(ctx, kyf_windows::high_contrast());
        }

        // La toute première image est peinte avant que la fenêtre se montre : la couleur est là dès l'ouverture.
        let ground = theme::background(ctx);
        if self.ground != Some(ground) {
            // Sans la couleur, le plan se dessine quand même : un refus ne vaut pas d'arrêter, ni d'insister.
            let _ = kyf_windows::set_background(frame, [ground.r(), ground.g(), ground.b()]);
            self.ground = Some(ground);
        }
    }
}
