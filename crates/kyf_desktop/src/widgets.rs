//! Les éléments de l'interface : îlots, boutons, lignes de menu et petits dessins au trait.

use crate::theme::{Palette, RADIUS_PANEL, RADIUS_TOUCH, TEXT, regular, strong};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, Frame, InnerResponse, Pos2, Rect, Response, Sense, Shape, Stroke,
    StrokeKind, Ui, Vec2, WidgetInfo, accesskit::Role, pos2, vec2,
};

/// Hauteur d'un bouton.
pub const HEIGHT: f32 = 34.0;

/// Un dessin au trait, posé sur une grille de 24.
#[derive(Clone, Copy)]
pub enum Glyph {
    /// Moins.
    Minus,
    /// Plus.
    Plus,
    /// Tout voir.
    Fit,
    /// Loupe.
    Search,
    /// Passer au thème clair.
    Sun,
    /// Passer au thème foncé.
    Moon,
    /// Ouvre une liste.
    Down,
    /// Fait, ou retenu.
    Check,
    /// Fermer.
    Close,
}

impl Glyph {
    /// Peint le dessin dans un carré de 16 pixels.
    pub fn paint(self, painter: &egui::Painter, center: Pos2, color: Color32) {
        let scale = 16.0 / 24.0;
        let at = |x: f32, y: f32| center + vec2(x - 12.0, y - 12.0) * scale;
        let stroke = Stroke::new(1.4, color);
        let line = |points: &[(f32, f32)]| {
            painter.add(Shape::line(
                points.iter().map(|(x, y)| at(*x, *y)).collect(),
                stroke,
            ));
        };
        match self {
            Self::Minus => line(&[(5.0, 12.0), (19.0, 12.0)]),
            Self::Plus => {
                line(&[(5.0, 12.0), (19.0, 12.0)]);
                line(&[(12.0, 5.0), (12.0, 19.0)]);
            }
            Self::Fit => {
                line(&[(4.0, 9.0), (4.0, 4.0), (9.0, 4.0)]);
                line(&[(15.0, 4.0), (20.0, 4.0), (20.0, 9.0)]);
                line(&[(20.0, 15.0), (20.0, 20.0), (15.0, 20.0)]);
                line(&[(9.0, 20.0), (4.0, 20.0), (4.0, 15.0)]);
            }
            Self::Search => {
                painter.circle_stroke(at(11.0, 11.0), 7.5 * scale, stroke);
                line(&[(16.5, 16.5), (21.0, 21.0)]);
            }
            Self::Sun => {
                painter.circle_stroke(at(12.0, 12.0), 4.0 * scale, stroke);
                for turn in 0..8 {
                    let ray = Vec2::angled(turn as f32 * std::f32::consts::FRAC_PI_4) * scale;
                    painter.line_segment([center + ray * 7.5, center + ray * 10.5], stroke);
                }
            }
            Self::Moon => {
                // Deux arcs de cercle : le bord de la lune, puis le creux.
                let arc = |cx: f32, cy: f32, radius: f32, from: f32, to: f32| {
                    (0..=16).map(move |step| {
                        let angle = (from + (to - from) * step as f32 / 16.0).to_radians();
                        at(cx + radius * angle.cos(), cy + radius * angle.sin())
                    })
                };
                // Deux tracés : un seul, fermé, ferait une épine à chaque pointe.
                painter.add(Shape::line(arc(12.0, 12.0, 9.0, 5.0, 265.0).collect(), stroke));
                painter.add(Shape::line(arc(16.8, 7.2, 6.97, 216.8, 53.2).collect(), stroke));
            }
            Self::Down => line(&[(7.0, 10.0), (12.0, 15.0), (17.0, 10.0)]),
            Self::Check => line(&[(5.0, 12.5), (10.0, 17.5), (19.0, 7.0)]),
            Self::Close => {
                line(&[(6.0, 6.0), (18.0, 18.0)]);
                line(&[(18.0, 6.0), (6.0, 18.0)]);
            }
        }
    }
}

/// Aspect d'un bouton.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// Sans tour, dans un îlot.
    Bare,
    /// Avec un tour.
    Framed,
    /// Plein, à l'encre. Un seul par écran.
    Primary,
}

/// Un bouton.
pub struct Button<'a> {
    name: &'a str,
    text: Option<&'a str>,
    glyph: Option<Glyph>,
    look: Look,
    opens_list: bool,
    width: Option<f32>,
    enabled: bool,
}

impl<'a> Button<'a> {
    /// Un bouton dont le texte est aussi le nom lu.
    pub fn text(name: &'a str, look: Look) -> Self {
        Self {
            name,
            text: Some(name),
            glyph: None,
            look,
            opens_list: false,
            width: None,
            enabled: true,
        }
    }

    /// Un bouton sans texte. Son nom est lu, et montré au survol.
    pub fn glyph(name: &'a str, glyph: Glyph) -> Self {
        Self {
            text: None,
            glyph: Some(glyph),
            ..Self::text(name, Look::Bare)
        }
    }

    /// Affiche un autre texte que le nom lu.
    pub fn shows(mut self, text: &'a str) -> Self {
        self.text = Some(text);
        self
    }

    /// Ajoute le chevron d'une liste.
    pub fn opens_list(mut self) -> Self {
        self.opens_list = true;
        self
    }

    /// Fixe la largeur.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Rend le bouton inactif si `enabled` est faux.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Pose le bouton.
    pub fn show(self, ui: &mut Ui, palette: &Palette) -> Response {
        let (fill, ink) = match self.look {
            Look::Bare => (Color32::TRANSPARENT, palette.ink),
            Look::Framed => (palette.field, palette.ink),
            Look::Primary => (palette.ink, palette.on_ink),
        };
        let ink = if self.enabled { ink } else { palette.second };
        let font = if self.look == Look::Primary {
            strong(TEXT)
        } else {
            regular(TEXT)
        };
        let galley = self
            .text
            .map(|text| ui.painter().layout_no_wrap(text.to_owned(), font, ink));
        let text_width = galley.as_ref().map_or(0.0, |galley| galley.size().x + 24.0);
        let natural = text_width.max(HEIGHT) + if self.opens_list { 20.0 } else { 0.0 };
        let sense = if self.enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let size = vec2(self.width.unwrap_or(natural), HEIGHT);
        let (rect, response) = ui.allocate_exact_size(size, sense);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, self.enabled, self.name));

        let painter = ui.painter();
        let corner = CornerRadius::same(RADIUS_TOUCH);
        let fill = if response.hovered() && self.look != Look::Primary {
            palette.active
        } else {
            fill
        };
        painter.rect_filled(rect, corner, fill);
        if self.look == Look::Framed {
            painter.rect_stroke(rect, corner, Stroke::new(1.0, palette.border), StrokeKind::Inside);
        }
        if let Some(galley) = galley {
            let left = if self.opens_list {
                rect.left() + 12.0
            } else {
                rect.center().x - galley.size().x / 2.0
            };
            let top = rect.center().y - galley.size().y / 2.0;
            painter.galley(pos2(left, top), galley, ink);
        }
        if let Some(glyph) = self.glyph {
            glyph.paint(painter, rect.center(), ink);
        }
        if self.opens_list {
            Glyph::Down.paint(painter, pos2(rect.right() - 16.0, rect.center().y), ink);
        }
        focus_ring(ui, &response, rect, palette);
        if self.text.is_none() {
            response.on_hover_text(self.name)
        } else {
            response
        }
    }
}

/// Une ligne de menu ou de liste. `on` marque la ligne retenue, au gras et au trait.
pub fn row(ui: &mut Ui, palette: &Palette, role: Role, text: &str, on: bool, width: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 30.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(role, true, on, text));
    if role == Role::ListBoxOption {
        // egui décrit une case cochée ou non ; une ligne de liste est retenue ou non.
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.clear_toggled();
            node.set_selected(on);
        });
    }
    let painter = ui.painter();
    if on || response.hovered() {
        painter.rect_filled(rect, CornerRadius::same(RADIUS_TOUCH), palette.active);
    }
    if on {
        let mark = Rect::from_min_size(rect.min, vec2(2.0, rect.height()));
        painter.rect_filled(mark, 0, palette.ink);
    }
    let font = if on { strong(TEXT) } else { regular(TEXT) };
    // Un nom trop long est coupé au bord de la ligne.
    painter.with_clip_rect(rect.shrink2(vec2(8.0, 0.0))).text(
        pos2(rect.left() + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        font,
        palette.ink,
    );
    focus_ring(ui, &response, rect, palette);
    response
}

/// Le cadre magenta du clavier : 2 pixels, à 1 pixel du bord.
pub fn focus_ring(ui: &Ui, response: &Response, rect: Rect, palette: &Palette) {
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(1.0),
            CornerRadius::same(RADIUS_TOUCH + 1),
            Stroke::new(2.0, palette.focus),
            StrokeKind::Outside,
        );
    }
}

/// Le cadre d'un panneau.
pub fn panel_frame(palette: &Palette) -> Frame {
    Frame::new()
        .fill(palette.surface)
        .stroke(Stroke::new(1.0, palette.outline))
        .corner_radius(CornerRadius::same(RADIUS_PANEL))
        .inner_margin(4.0)
}

/// Un îlot posé sur le plan, accroché à un bord.
pub fn island<R>(
    ui: &Ui,
    palette: &Palette,
    name: &'static str,
    anchor: Align2,
    offset: Vec2,
    content: impl FnOnce(&mut Ui) -> R,
) -> InnerResponse<R> {
    egui::Area::new(egui::Id::unique(name))
        .accessible_name(name)
        .role(Role::Group)
        .anchor(anchor, offset)
        .fade_in(false)
        .show(ui.ctx(), |ui| panel_frame(palette).show(ui, content).inner)
}
