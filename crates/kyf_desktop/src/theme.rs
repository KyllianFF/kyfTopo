//! Les couleurs de l'interface, les polices et les réglages d'egui.

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Stroke, Theme};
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
    /// Vrai pour le thème foncé.
    pub dark: bool,
    /// Intérieur des champs.
    pub field: Color32,
    /// Fond des panneaux.
    pub surface: Color32,
    /// Survol, et fond de ce qui est retenu.
    pub active: Color32,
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
}

const LIGHT: Palette = Palette {
    dark: false,
    field: Color32::from_gray(0xff),
    surface: Color32::from_gray(0xf0),
    active: Color32::from_gray(0xd9),
    ink: Color32::from_gray(0x1a),
    second: Color32::from_gray(0x49),
    on_ink: Color32::from_gray(0xff),
    border: Color32::from_gray(0x6b),
    outline: Color32::from_gray(0x9a),
    rule: Color32::from_gray(0xc6),
    focus: Color32::from_rgb(0xc9, 0x0f, 0x78),
};

const DARK: Palette = Palette {
    dark: true,
    field: Color32::from_gray(0x23),
    surface: Color32::from_gray(0x30),
    active: Color32::from_gray(0x45),
    ink: Color32::from_gray(0xf0),
    second: Color32::from_gray(0xc6),
    on_ink: Color32::from_gray(0x1a),
    border: Color32::from_gray(0xa3),
    outline: Color32::from_gray(0x62),
    rule: Color32::from_gray(0x4a),
    focus: Color32::from_rgb(0xf4, 0x37, 0x89),
};

impl Palette {
    /// La palette d'un thème.
    pub const fn of(theme: Theme) -> Self {
        match theme {
            Theme::Light => LIGHT,
            Theme::Dark => DARK,
        }
    }
}

/// Les couleurs du plan qui vont avec un thème d'egui.
pub fn plan(theme: Theme) -> kyf_scene::theme::Theme {
    match theme {
        Theme::Light => kyf_scene::theme::Theme::Light,
        Theme::Dark => kyf_scene::theme::Theme::Dark,
    }
}

/// Le fond du plan. La fenêtre s'efface avec cette couleur : la peindre en plus coûterait un second passage sur
/// tout l'écran, l'essentiel du travail d'une petite carte graphique.
pub fn background(theme: Theme) -> Color32 {
    let [red, green, blue] = plan(theme).color(kyf_scene::Token::Plan);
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

/// Les deux polices livrées avec l'application. Aucune police du système n'est lue.
pub fn fonts() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::empty();
    for (name, bytes) in [
        (
            "regular",
            include_bytes!("../../../assets/fonts/AtkinsonHyperlegibleNext-Regular.ttf").as_slice(),
        ),
        (
            "strong",
            include_bytes!("../../../assets/fonts/AtkinsonHyperlegibleNext-SemiBold.ttf").as_slice(),
        ),
    ] {
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(egui::FontData::from_static(bytes)));
    }
    for (family, name) in [
        (FontFamily::Proportional, "regular"),
        (FontFamily::Monospace, "regular"),
        (FontFamily::Name("strong".into()), "strong"),
    ] {
        fonts.families.insert(family, vec![name.to_owned()]);
    }
    fonts
}

/// Règle egui une fois pour toutes : polices, couleurs, tailles.
pub fn install(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    // Ctrl et +, - ou 0 règlent le zoom du plan, pas la taille de l'interface.
    ctx.options_mut(|options| options.zoom_with_keyboard = false);
    for theme in [Theme::Light, Theme::Dark] {
        let palette = Palette::of(theme);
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
            visuals.selection.stroke = Stroke::new(1.0, palette.ink);
            visuals.text_cursor.stroke = Stroke::new(1.5, palette.ink);
            let shadow = egui::Shadow {
                offset: [0, 3],
                blur: 8,
                spread: 0,
                color: Color32::from_black_alpha(if palette.dark { 110 } else { 50 }),
            };
            visuals.popup_shadow = shadow;
            visuals.window_shadow = shadow;
        });
    }
}
