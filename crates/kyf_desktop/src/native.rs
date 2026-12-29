//! Ce que la vraie fenêtre demande à Windows : son redimensionnement et le réglage des animations.
//!
//! Windows montre la fenêtre à sa nouvelle taille avant que l'image suivante soit prête. Deux remèdes : la partie
//! découverte a déjà la couleur du plan, et l'image suivante part sans attendre l'écran.

use crate::theme;
use eframe::SurfaceConfig;
use eframe::egui::{Color32, Context, Style, Vec2};
use eframe::wgpu::PresentMode;
use std::time::Duration;

/// Temps sans changement de taille après lequel le rythme normal revient, en secondes.
const CALM: f64 = 0.2;

/// Le rythme pendant le redimensionnement. En temps normal, une image attend que la précédente soit montrée, soit
/// jusqu'à un soixantième de seconde pendant lequel la fenêtre a déjà grandi. Ici, l'image la plus récente remplace
/// celle qui attend ; il faut pour cela une image de réserve. Direct3D 12 a toujours ce mode, et ne déchire pas l'image.
const RESIZING: SurfaceConfig = SurfaceConfig {
    present_mode: PresentMode::Mailbox,
    desired_maximum_frame_latency: Some(2),
};

/// Ce qu'on sait de la fenêtre d'une image à l'autre.
#[derive(Default)]
pub struct Native {
    size: Option<Vec2>,
    resized_at: Option<f64>,
    ground: Option<Color32>,
    focused: Option<bool>,
}

impl Native {
    /// À appeler à chaque image, avant qu'elle soit peinte.
    pub fn update(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        // La toute première image est peinte avant que la fenêtre se montre : la couleur est là dès l'ouverture.
        let ground = theme::background(ctx.theme());
        if self.ground != Some(ground) {
            // Sans la couleur, le plan se dessine quand même : un refus ne vaut pas d'arrêter, ni d'insister.
            let _ = kyf_windows::set_background(frame, [ground.r(), ground.g(), ground.b()]);
            self.ground = Some(ground);
        }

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
        }

        let size = ctx.content_rect().size() * ctx.pixels_per_point();
        let left = self.resizing(size, ctx.input(|input| input.time));
        frame.set_wgpu_surface_config(if left.is_some() {
            RESIZING
        } else {
            SurfaceConfig::LOW_LATENCY
        });
        if let Some(left) = left {
            // Une seule image de plus, pour revenir au rythme normal.
            ctx.request_repaint_after(Duration::from_secs_f64(left));
        }
    }

    /// Le temps qui reste avant le rythme normal, si la taille vient de changer.
    fn resizing(&mut self, size: Vec2, now: f64) -> Option<f64> {
        if self.size.replace(size).is_some_and(|before| before != size) {
            self.resized_at = Some(now);
        }
        let left = CALM - (now - self.resized_at?);
        if left <= 0.0 {
            self.resized_at = None;
        }
        self.resized_at.map(|_| left)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::vec2;

    #[test]
    fn le_rythme_ne_change_que_pendant_le_redimensionnement() {
        let mut native = Native::default();
        let (small, big) = (vec2(500.0, 560.0), vec2(620.0, 600.0));
        // L'ouverture et le repos : rythme normal.
        assert_eq!(native.resizing(small, 0.0), None);
        assert_eq!(native.resizing(small, 5.0), None);
        // Chaque nouvelle taille relance le délai.
        assert_eq!(native.resizing(big, 10.0), Some(CALM));
        assert!(native.resizing(big, 10.1).is_some_and(|left| left < CALM));
        assert_eq!(native.resizing(small, 10.125), Some(CALM));
        assert!(native.resizing(small, 10.25).is_some());
        // Le calme revenu, plus rien n'est demandé.
        assert_eq!(native.resizing(small, 10.4), None);
        assert_eq!(native.resizing(small, 60.0), None);
    }
}
