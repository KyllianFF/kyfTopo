//! Les couleurs de l'interface, les polices et les réglages d'egui.

use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Painter, Rect, Stroke, StrokeKind, Theme,
};
use kyf_scene::font::Face;
use kyf_scene::theme::Theme as Scene;
use std::sync::Arc;

/// Coins de ce qui se touche.
pub const RADIUS_TOUCH: u8 = 2;
/// Coins des panneaux.
pub const RADIUS_PANEL: u8 = 4;
/// Taille du texte de l'interface.
pub const TEXT: f32 = 13.5;
/// Taille du texte second.
pub const SMALL: f32 = 12.5;

/// Les couleurs de l'interface. Celles du plan sont dans [`kyf_scene`].
#[derive(Clone, Copy)]
pub struct Palette {
    /// Le thème du plan qui va avec.
    pub scene: Scene,
    /// Intérieur des champs.
    pub field: Color32,
    /// Fond des panneaux.
    pub surface: Color32,
    /// Survol, et fond de ce qui est retenu.
    pub active: Color32,
    /// Texte posé sur ce fond.
    pub on_active: Color32,
    /// Une ligne sous la souris, plus légère que celle qui est retenue. En contraste élevé, son contour la montre : voir [`Palette::hover`].
    pub soft: Color32,
    /// Texte, et bouton principal.
    pub ink: Color32,
    /// Texte second.
    pub second: Color32,
    /// Texte posé sur l'encre.
    pub on_ink: Color32,
    /// Tour de ce qui se touche.
    pub border: Color32,
    /// Tour des panneaux.
    pub outline: Color32,
    /// Séparations internes.
    pub rule: Color32,
    /// Magenta : le cadre du clavier.
    pub focus: Color32,
    /// Ce qui retire ou perd quelque chose.
    pub alert: Color32,
    /// Le travail est gardé, mais pas dans son fichier.
    pub warning: Color32,
    /// « En service », dans le tiroir : le bord de l'image et le carré des listes. Jamais sur le plan, ni seul pour le dire.
    pub running: Color32,
    /// Ce qui couvre la fenêtre derrière une question.
    pub veil: Color32,
    /// L'ombre de ce qui est posé par-dessus le reste.
    pub shadow: Color32,
}

const LIGHT: Palette = Palette {
    scene: Scene::Light,
    field: Color32::from_gray(0xff),
    surface: Color32::from_gray(0xf0),
    active: Color32::from_gray(0xd9),
    on_active: Color32::from_gray(0x1a),
    soft: Color32::from_gray(0xe6),
    ink: Color32::from_gray(0x1a),
    second: Color32::from_gray(0x49),
    on_ink: Color32::from_gray(0xff),
    border: Color32::from_gray(0x6b),
    outline: Color32::from_gray(0x9a),
    rule: Color32::from_gray(0xc6),
    focus: Color32::from_rgb(0xc9, 0x0f, 0x78),
    alert: Color32::from_rgb(0xa5, 0x30, 0x1e),
    warning: Color32::from_rgb(0x8a, 0x4b, 0x00),
    running: Color32::from_rgb(0x1b, 0x73, 0x50),
    veil: Color32::from_black_alpha(0x73),
    shadow: Color32::from_black_alpha(0x38),
};

const DARK: Palette = Palette {
    scene: Scene::Dark,
    field: Color32::from_gray(0x23),
    surface: Color32::from_gray(0x30),
    active: Color32::from_gray(0x45),
    on_active: Color32::from_gray(0xf0),
    soft: Color32::from_gray(0x3a),
    ink: Color32::from_gray(0xf0),
    second: Color32::from_gray(0xc6),
    on_ink: Color32::from_gray(0x1a),
    border: Color32::from_gray(0xa3),
    outline: Color32::from_gray(0x62),
    rule: Color32::from_gray(0x4a),
    focus: Color32::from_rgb(0xf4, 0x37, 0x89),
    alert: Color32::from_rgb(0xf5, 0xa0, 0x90),
    warning: Color32::from_rgb(0xf0, 0xab, 0x55),
    running: Color32::from_rgb(0x6f, 0xce, 0x9b),
    veil: Color32::from_black_alpha(0x99),
    shadow: Color32::from_black_alpha(0x80),
};

/// Contraste élevé : ni gris, ni teinte, ni ombre. Ce qui est retenu s'inverse.
const CONTRAST: Palette = Palette {
    scene: Scene::Contrast,
    field: Color32::BLACK,
    surface: Color32::BLACK,
    active: Color32::WHITE,
    on_active: Color32::BLACK,
    soft: Color32::BLACK,
    ink: Color32::WHITE,
    second: Color32::WHITE,
    on_ink: Color32::BLACK,
    border: Color32::WHITE,
    outline: Color32::WHITE,
    rule: Color32::WHITE,
    focus: Color32::from_rgb(0xff, 0x7a, 0xd1),
    alert: Color32::from_rgb(0xff, 0xa8, 0xa0),
    warning: Color32::from_rgb(0xff, 0xe0, 0x66),
    running: Color32::from_rgb(0x6f, 0xce, 0x9b),
    veil: Color32::from_black_alpha(0xcc),
    shadow: Color32::TRANSPARENT,
};

impl Palette {
    /// Le fond d'une ligne sous la souris qui n'est pas celle que l'on a choisie.
    pub fn hover(&self, painter: &Painter, rect: Rect) {
        painter.rect_filled(rect, 0, self.soft);
        if self.scene == Scene::Contrast {
            let line = Stroke::new(1.0, self.ink);
            painter.rect_stroke(rect.shrink(2.0), 0, line, StrokeKind::Inside);
        }
    }

    /// La palette d'un thème.
    pub const fn of(theme: Theme) -> Self {
        match theme {
            Theme::Light => LIGHT,
            Theme::Dark => DARK,
        }
    }

    /// La palette à l'écran.
    pub fn now(ctx: &egui::Context) -> Self {
        if ctx.data(|data| data.get_temp(contrast_id())) == Some(true) {
            CONTRAST
        } else {
            Self::of(ctx.theme())
        }
    }
}

/// Où egui retient que Windows demande un contraste élevé.
fn contrast_id() -> egui::Id {
    egui::Id::unique("contrast")
}

/// Suit le contraste élevé de Windows, ou en revient. Il passe avant le thème clair ou foncé.
pub fn set_contrast(ctx: &egui::Context, on: bool) {
    if (Palette::now(ctx).scene == Scene::Contrast) != on {
        ctx.data_mut(|data| data.insert_temp(contrast_id(), on));
        dress(ctx);
    }
}

/// Le fond du plan. La fenêtre s'efface avec cette couleur : la peindre en plus coûterait un second passage sur
/// tout l'écran, l'essentiel du travail d'une petite carte graphique.
pub fn background(ctx: &egui::Context) -> Color32 {
    color(Palette::now(ctx).scene, kyf_scene::Token::Plan)
}

/// Une couleur du plan.
pub fn color(theme: Scene, token: kyf_scene::Token) -> Color32 {
    let [red, green, blue] = theme.color(token);
    Color32::from_rgb(red, green, blue)
}

/// Le fond d'une étiquette du plan qui a cette couleur.
pub fn tint(theme: Scene, token: kyf_scene::Token) -> Color32 {
    let [red, green, blue] = theme.tint(token);
    Color32::from_rgb(red, green, blue)
}

/// Texte courant.
pub fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

/// Texte appuyé, et noms du plan.
pub fn strong(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("strong".into()))
}

/// Un texte du plan.
pub fn written(face: Face, size: f32) -> FontId {
    match face {
        Face::Strong => strong(size),
        Face::Regular => regular(size),
        Face::Mono => FontId::new(size, FontFamily::Monospace),
    }
}

/// Les polices livrées avec l'application, celles du plan. Aucune police du système n'est lue.
pub fn fonts() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::empty();
    for face in Face::ALL {
        let name = format!("{face:?}");
        let data = egui::FontData::from_static(face.bytes());
        fonts.font_data.insert(name.clone(), Arc::new(data));
        fonts.families.insert(written(face, TEXT).family, vec![name]);
    }
    fonts
}

/// Règle egui une fois pour toutes : polices, couleurs, tailles.
pub fn install(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    // Ctrl et +, - ou 0 règlent le zoom du plan, pas la taille de l'interface.
    ctx.options_mut(|options| options.zoom_with_keyboard = false);
    dress(ctx);
    ctx.add_plugin(crate::echo::Echo::default());
}

/// Donne ses couleurs à egui.
fn dress(ctx: &egui::Context) {
    let contrast = Some(Palette::now(ctx)).filter(|palette| palette.scene == Scene::Contrast);
    for theme in [Theme::Light, Theme::Dark] {
        let palette = contrast.unwrap_or(Palette::of(theme));
        ctx.style_mut_of(theme, |style| {
            for id in style.text_styles.values_mut() {
                *id = regular(TEXT);
            }
            style.interaction.selectable_labels = false;
            style.spacing.item_spacing = egui::vec2(4.0, 4.0);
            let visuals = &mut style.visuals;
            visuals.override_text_color = Some(palette.ink);
            visuals.weak_text_color = Some(palette.second);
            visuals.window_fill = palette.surface;
            visuals.panel_fill = palette.surface;
            visuals.window_stroke = Stroke::new(1.0, palette.border);
            visuals.window_corner_radius = CornerRadius::same(RADIUS_PANEL);
            visuals.menu_corner_radius = CornerRadius::same(RADIUS_PANEL);
            visuals.selection.bg_fill = palette.active;
            visuals.selection.stroke = Stroke::new(1.0, palette.on_active);
            visuals.text_cursor.stroke = Stroke::new(1.5, palette.ink);
            let shadow = shadow(&palette);
            visuals.popup_shadow = shadow;
            visuals.window_shadow = shadow;
        });
    }
}

/// L'ombre courte de ce qui est posé par-dessus le reste.
pub fn shadow(palette: &Palette) -> egui::Shadow {
    egui::Shadow {
        offset: [0, 2],
        blur: 5,
        spread: 0,
        color: palette.shadow,
    }
}
