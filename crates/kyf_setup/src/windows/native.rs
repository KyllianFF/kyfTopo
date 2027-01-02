//! Ce que la fenêtre demande à Windows : la taille de son texte, ses animations, son contraste, et les gestes de sa barre de titre.

use crate::view::View;
use eframe::egui::{Color32, Context, Rect, UserAttentionType, ViewportCommand};
use kyf_ui::theme;
use kyf_windows::{Area, Hive, TitleBar, Zones};

/// L'épaisseur des bords qui redimensionnent la fenêtre, à l'intérieur.
const RIM: f32 = 6.0;
/// Le réglage « Accessibilité, Taille du texte ».
const TEXT_SIZE: (&str, &str) = (r"Software\Microsoft\Accessibility", "TextScaleFactor");

/// Ce qu'on sait de la fenêtre d'une image à l'autre.
pub struct Native {
    ground: Option<Color32>,
    focused: Option<bool>,
    title: Option<TitleBar>,
}

impl Native {
    /// Écoute la barre de titre. Si Windows refuse, il montre la sienne.
    pub fn new(context: &eframe::CreationContext<'_>) -> Self {
        let ctx = &context.egui_ctx;
        // Sans elle, Windows montre la sienne : rien à faire, donc rien à dire.
        let _ = kyf_windows::set_icon(context);
        let title = TitleBar::install(context);
        if title.is_none() {
            ctx.send_viewport_cmd(ViewportCommand::Decorations(true));
        }
        ctx.set_zoom_factor(text_scale());
        Self {
            ground: None,
            focused: None,
            title,
        }
    }

    /// À appeler à chaque image, avant qu'elle soit peinte.
    pub fn update(&mut self, ctx: &Context, frame: &eframe::Frame, view: &mut View) {
        // Lu à l'ouverture, puis quand la fenêtre reprend ou perd la main : on revient peut-être des réglages de Windows.
        let focused = ctx.input(|input| input.focused);
        if self.focused.replace(focused) != Some(focused) {
            view.is_still = !kyf_windows::animations();
            theme::set_contrast(ctx, kyf_windows::high_contrast());
            ctx.set_zoom_factor(text_scale());
        }
        if self.ground.is_none() {
            // Le désinstallateur est lancé par sa copie, que personne n'a touchée : sa fenêtre s'ouvrirait derrière les autres.
            if !kyf_windows::come_front(frame) {
                // Elle se signale alors dans la barre des tâches.
                let attention = UserAttentionType::Informational;
                ctx.send_viewport_cmd(ViewportCommand::RequestUserAttention(attention));
            }
        }
        let ground = theme::background(ctx);
        if self.ground.replace(ground) != Some(ground) {
            // Refusé, un bord d'une autre couleur se voit un instant en agrandissant la fenêtre.
            let _ = kyf_windows::set_background(frame, [ground.r(), ground.g(), ground.b()]);
        }
    }

    /// Une fois dessinée : ce que la barre laisse à Windows.
    pub fn answers(&self, ctx: &Context, view: &mut View) {
        let Some(own) = &self.title else { return };
        let density = ctx.pixels_per_point();
        own.set(Zones {
            drag: view
                .zones()
                .drag
                .iter()
                .map(|zone| inside(*zone, density))
                .collect(),
            maximize: None,
            edge: (RIM * density / ctx.zoom_factor()).round() as i32,
        });
        if view.take_menu() {
            own.show_menu((0, (View::bar_height(ctx) * density).round() as i32));
        }
    }

    /// Rend la fenêtre à elle-même, avant qu'elle ne se ferme.
    pub fn leave(&mut self) {
        self.title = None;
    }
}

/// De 1 à 2,25. Illisible, le texte a sa taille ordinaire.
fn text_scale() -> f32 {
    let (key, name) = TEXT_SIZE;
    let found = kyf_windows::value(Hive::User, key, name).ok().flatten();
    let percent = found.and_then(|raw| Some(u32::from_le_bytes(raw.bytes.try_into().ok()?)));
    percent.map_or(1.0, |percent| percent.clamp(100, 225) as f32 / 100.0)
}

/// Les pixels entiers de ce rectangle.
fn inside(zone: Rect, density: f32) -> Area {
    let zone = zone * density;
    Area {
        left: zone.left().ceil() as i32,
        top: zone.top().ceil() as i32,
        right: zone.right().floor() as i32,
        bottom: zone.bottom().floor() as i32,
    }
}
