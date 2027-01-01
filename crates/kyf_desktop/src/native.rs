//! Ce que la vraie fenêtre demande à Windows : la couleur de son fond, les animations, le contraste élevé, et les gestes de sa barre de
//! titre.

use crate::strip::HEIGHT;
use crate::theme;
use crate::title::{Hover, Title};
use eframe::egui::{Color32, Context, Popup, Rect, Style, ViewportCommand};
use kyf_windows::{Area, TitleBar, Zones};

/// L'épaisseur des bords qui redimensionnent la fenêtre, à l'intérieur.
const RIM: f32 = 6.0;

/// Ce qu'on sait de la fenêtre d'une image à l'autre.
#[derive(Default)]
pub struct Native {
    ground: Option<Color32>,
    focused: Option<bool>,
    /// L'écouteur de notre barre de titre.
    title: Option<TitleBar>,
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

    /// Écoute la barre de titre, une fois AccessKit posé. Faux si Windows refuse : il montre alors la sienne.
    pub fn listen(&mut self, context: &eframe::CreationContext<'_>) -> bool {
        // Sans elle, Windows en montre une autre : rien d'autre ne change.
        let _ = kyf_windows::set_icon(context);
        self.title = TitleBar::install(context);
        if self.title.is_none() {
            context
                .egui_ctx
                .send_viewport_cmd(ViewportCommand::Decorations(true));
        }
        self.title.is_some()
    }

    /// Avant de dessiner : où en est la souris sur Agrandir, et si l'on vient d'y cliquer.
    pub fn hears(&self, ctx: &Context, title: &mut Title) {
        let Some(own) = &self.title else { return };
        title.over = match own.maximize() {
            kyf_windows::Hover::Away => Hover::Away,
            kyf_windows::Hover::Over => Hover::Over,
            kyf_windows::Hover::Pressed => Hover::Pressed,
        };
        if own.take_maximize_click() {
            Popup::close_all(ctx);
            let is_whole = ctx.input(|input| input.viewport().maximized == Some(true));
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_whole));
        }
    }

    /// Une fois dessinée : ce que la barre laisse à Windows.
    pub fn answers(&self, ctx: &Context, title: &mut Title) {
        let Some(own) = &self.title else { return };
        let density = ctx.pixels_per_point();
        let zones = title.zones();
        own.set(Zones {
            drag: zones.drag.iter().map(|zone| inside(*zone, density)).collect(),
            maximize: zones.maximize.map(|zone| inside(zone, density)),
            edge: (RIM * density).round() as i32,
        });
        if title.take_menu() {
            own.show_menu((0, (HEIGHT * density).round() as i32));
        }
    }

    /// Rend la fenêtre à elle-même, avant qu'elle ne se ferme.
    pub fn leave(&mut self) {
        self.title = None;
    }
}

/// Les pixels entiers de ce rectangle : le voisin garde celui qu'ils partagent.
fn inside(zone: Rect, density: f32) -> Area {
    let zone = zone * density;
    Area {
        left: zone.left().ceil() as i32,
        top: zone.top().ceil() as i32,
        right: zone.right().floor() as i32,
        bottom: zone.bottom().floor() as i32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    #[test]
    fn deux_voisins_ne_partagent_aucun_pixel() {
        for density in [1.0, 1.25, 1.5, 1.75, 2.0, 2.25] {
            for edge in [333.0, 333.4, 500.5] {
                let left = inside(Rect::from_min_max(pos2(100.0, 0.0), pos2(edge, 36.0)), density);
                let right = inside(Rect::from_min_max(pos2(edge, 0.0), pos2(600.0, 36.0)), density);
                assert!(
                    left.right <= right.left && right.left - left.right <= 1,
                    "{density} {edge}"
                );
                assert_eq!((left.top, left.bottom), (0, (36.0 * density).floor() as i32));
            }
        }
    }
}
