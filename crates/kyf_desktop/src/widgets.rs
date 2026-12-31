//! Les éléments de l'interface : îlots, boutons, lignes de menu et petits dessins au trait.

use crate::theme::{Palette, RADIUS_PANEL, RADIUS_TOUCH, SMALL, TEXT, regular, strong};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FocusDirection, Frame, InnerResponse, Pos2, Rect, Response, Sense,
    Shape, Stroke, StrokeKind, Ui, Vec2, WidgetInfo,
    accesskit::{Live, Role},
    pos2, vec2,
};
use kyf_scene::theme::Theme as Scene;

/// Hauteur d'un bouton.
pub const HEIGHT: f32 = 34.0;
/// Hauteur d'un petit bouton, dans un message ou une question.
pub const SMALL_HEIGHT: f32 = 28.0;
/// Marge et tour d'un îlot, de chaque côté.
pub const ISLAND_PAD: f32 = 5.0;
/// Entre deux boutons d'un îlot.
const GAP: f32 = 1.0;
/// Côté d'un petit dessin, et du chevron d'une liste.
const GLYPH: f32 = 16.0;
const CHEVRON: f32 = 14.0;
/// Entre le dessin, le texte et le chevron d'un bouton.
const INNER_GAP: f32 = 6.0;
/// Ce que gardent de leur encre le texte et le dessin de ce qui est inactif.
const FAINT: (f32, f32) = (0.8, 0.55);
/// Ce que dit un bouton d'un lot à venir.
pub const SOON: &str = "Pas encore disponible";

/// Un dessin au trait, posé sur une grille de 24.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glyph {
    /// Moins.
    Minus,
    /// Plus.
    Plus,
    /// Loupe et moins.
    ZoomOut,
    /// Loupe et plus.
    ZoomIn,
    /// Tout voir.
    Fit,
    /// Loupe.
    Search,
    /// Ouvre une liste.
    Down,
    /// Fait, ou retenu.
    Check,
    /// Fermer.
    Close,
    /// Revenir en arrière.
    Back,
    /// Annuler.
    Undo,
    /// Rétablir.
    Redo,
    /// La flèche qui choisit.
    Select,
    /// La main qui déplace le plan.
    Hand,
    /// Ranger le plan.
    Arrange,
    /// Ce qui se voit.
    Eye,
    /// Les autres commandes.
    More,
    /// Retirer.
    Trash,
}

/// Les points d'un arc de cercle, en degrés, dans le sens des aiguilles d'une montre.
fn arc(x: f32, y: f32, radius: f32, from: f32, to: f32) -> impl Iterator<Item = (f32, f32)> {
    (0..=12).map(move |step| {
        let angle = (from + (to - from) * step as f32 / 12.0).to_radians();
        (x + radius * angle.cos(), y + radius * angle.sin())
    })
}

impl Glyph {
    /// Peint le dessin dans un carré de 16 pixels.
    pub fn paint(self, painter: &egui::Painter, center: Pos2, color: Color32) {
        self.paint_in(painter, center, GLYPH, color);
    }

    fn paint_in(self, painter: &egui::Painter, center: Pos2, side: f32, color: Color32) {
        let scale = side / 24.0;
        let at = |(x, y): (f32, f32)| center + vec2(x - 12.0, y - 12.0) * scale;
        let stroke = Stroke::new(1.4, color);
        let trace = |points: &mut dyn Iterator<Item = (f32, f32)>| {
            painter.add(Shape::line(points.map(at).collect(), stroke));
        };
        let line = |points: &[(f32, f32)]| trace(&mut points.iter().copied());
        let ring = |x: f32, y: f32, radius: f32| {
            painter.circle_stroke(at((x, y)), radius * scale, stroke);
        };
        // Un trait qui continue par un arc : d'un seul tenant, sans joint.
        let mirror = |(x, y): (f32, f32)| (24.0 - x, y);
        let back = || {
            [(4.0, 9.0)]
                .into_iter()
                .chain(arc(14.5, 14.5, 5.5, -90.0, 90.0))
                .chain([(11.0, 20.0)])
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
            Self::Search | Self::ZoomIn | Self::ZoomOut => {
                ring(11.0, 11.0, 7.5);
                line(&[(16.5, 16.5), (21.0, 21.0)]);
                if self != Self::Search {
                    line(&[(8.0, 11.0), (14.0, 11.0)]);
                }
                if self == Self::ZoomIn {
                    line(&[(11.0, 8.0), (11.0, 14.0)]);
                }
            }
            Self::Down => line(&[(6.0, 9.5), (12.0, 15.5), (18.0, 9.5)]),
            Self::Check => line(&[(5.0, 12.5), (10.0, 17.5), (19.0, 7.0)]),
            Self::Close => {
                line(&[(6.0, 6.0), (18.0, 18.0)]);
                line(&[(18.0, 6.0), (6.0, 18.0)]);
            }
            Self::Back => {
                line(&[(12.0, 19.0), (5.0, 12.0), (12.0, 5.0)]);
                line(&[(5.0, 12.0), (19.0, 12.0)]);
            }
            Self::Undo => {
                line(&[(9.0, 14.0), (4.0, 9.0), (9.0, 4.0)]);
                trace(&mut back());
            }
            Self::Redo => {
                line(&[(15.0, 14.0), (20.0, 9.0), (15.0, 4.0)]);
                trace(&mut back().map(mirror));
            }
            Self::Select => {
                let points = [(4.2, 4.2), (20.8, 11.0), (14.3, 13.0), (13.0, 14.3), (11.0, 20.8)];
                painter.add(Shape::closed_line(points.map(at).to_vec(), stroke));
            }
            Self::Hand => {
                // Trois doigts, puis le petit doigt, la paume et le pouce.
                for (x, top, low, foot) in [
                    (18.0, 6.0, 11.0, 6.0),
                    (14.0, 4.0, 10.0, 6.0),
                    (10.0, 6.0, 10.5, 14.0),
                ] {
                    let finger = arc(x - 2.0, top, 2.0, 0.0, -180.0);
                    trace(&mut [(x, low)].into_iter().chain(finger).chain([(x - 4.0, foot)]));
                }
                let palm = arc(20.0, 8.0, 2.0, 180.0, 360.0).chain(arc(14.0, 14.0, 8.0, 0.0, 90.0));
                let thumb = [(12.0, 22.0), (9.0, 21.5), (6.0, 19.7), (2.4, 16.1)];
                let tip = arc(3.8, 14.6, 2.0, 135.0, 315.0);
                trace(&mut palm.chain(thumb).chain(tip).chain([(7.0, 15.0)]));
            }
            Self::Arrange => {
                for (x, y, width, height) in [
                    (3.0, 3.0, 7.0, 9.0),
                    (14.0, 3.0, 7.0, 5.0),
                    (14.0, 12.0, 7.0, 9.0),
                    (3.0, 16.0, 7.0, 5.0),
                ] {
                    let place = Rect::from_min_max(at((x, y)), at((x + width, y + height)));
                    painter.rect_stroke(place, 0, stroke, StrokeKind::Middle);
                }
            }
            Self::Eye => {
                let lids = arc(12.0, 15.5, 10.5, 199.5, 340.5).chain(arc(12.0, 8.5, 10.5, 19.5, 160.5));
                painter.add(Shape::closed_line(lids.map(at).collect(), stroke));
                ring(12.0, 12.0, 3.0);
            }
            Self::More => {
                for x in [5.0, 12.0, 19.0] {
                    painter.circle_filled(at((x, 12.0)), 1.9 * scale, color);
                }
            }
            Self::Trash => {
                line(&[(3.0, 6.0), (21.0, 6.0)]);
                line(&[(19.0, 6.0), (18.5, 22.0), (5.5, 22.0), (5.0, 6.0)]);
                line(&[(8.0, 6.0), (8.0, 2.5), (16.0, 2.5), (16.0, 6.0)]);
                line(&[(10.0, 11.0), (10.0, 17.0)]);
                line(&[(14.0, 11.0), (14.0, 17.0)]);
            }
        }
    }
}

/// Aspect d'un bouton.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// Sans tour, dans un îlot.
    Bare,
    /// Avec un tour.
    Framed,
    /// Plein, à l'encre. Un seul par écran.
    Primary,
    /// Avec un tour de la couleur d'alerte : ce qui perd quelque chose.
    Danger,
}

/// Un bouton.
#[derive(Clone, Debug)]
pub struct Button<'a> {
    name: &'a str,
    text: Option<&'a str>,
    glyph: Option<Glyph>,
    look: Look,
    tip: Option<&'a str>,
    opens_list: bool,
    held: Option<bool>,
    width: Option<f32>,
    small: bool,
    tight: bool,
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
            tip: None,
            opens_list: false,
            held: None,
            width: None,
            small: false,
            tight: false,
            enabled: true,
        }
    }

    /// Un bouton sans texte. Son nom est lu, et montré au survol s'il n'a pas de bulle.
    pub fn glyph(name: &'a str, glyph: Glyph) -> Self {
        Self {
            text: None,
            glyph: Some(glyph),
            tip: Some(name),
            ..Self::text(name, Look::Bare)
        }
    }

    /// Affiche un autre texte que le nom lu.
    pub fn shows(mut self, text: &'a str) -> Self {
        self.text = Some(text);
        self
    }

    /// Ajoute un dessin devant le texte.
    pub fn with(mut self, glyph: Glyph) -> Self {
        self.glyph = Some(glyph);
        self
    }

    /// La bulle : montrée au survol, et quand le clavier s'arrête dessus.
    pub fn tip(mut self, tip: &'a str) -> Self {
        self.tip = Some(tip);
        self
    }

    /// Ajoute le chevron d'une liste.
    pub fn opens_list(mut self) -> Self {
        self.opens_list = true;
        self
    }

    /// Un outil : retenu ou non.
    pub fn held(mut self, held: bool) -> Self {
        self.held = Some(held);
        self
    }

    /// Fixe la largeur.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Un petit bouton, dans un message ou une question.
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    /// Des marges plus étroites, quand la fenêtre l'est.
    pub fn tight(mut self, tight: bool) -> Self {
        self.tight = tight;
        self
    }

    /// Rend le bouton inactif si `enabled` est faux. Le clavier s'y arrête quand même : on l'entend, et sa bulle dit pourquoi.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Un bouton d'un lot à venir : à sa place, mais inactif.
    pub fn soon(mut self) -> Self {
        self.enabled = false;
        self.tip = Some(SOON);
        self
    }

    fn pad(&self) -> f32 {
        if self.tight { 6.0 } else { 10.0 }
    }

    fn lettering(&self, ui: &Ui) -> Option<std::sync::Arc<egui::Galley>> {
        let font = if self.look == Look::Primary && self.enabled {
            strong(TEXT)
        } else {
            regular(TEXT)
        };
        let lay = |text: &str| {
            ui.painter()
                .layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER)
        };
        self.text.map(lay)
    }

    /// La largeur de ce que le bouton contient, sans ses marges.
    fn content(&self, text: Option<f32>) -> f32 {
        let parts = [
            self.glyph.map(|_| GLYPH),
            text,
            self.opens_list.then_some(CHEVRON),
        ];
        let count = parts.iter().flatten().count().max(1) as f32;
        parts.iter().flatten().sum::<f32>() + (count - 1.0) * INNER_GAP
    }

    /// La largeur que prendra le bouton.
    pub fn needs(&self, ui: &Ui) -> f32 {
        self.width.unwrap_or_else(|| {
            let text = self.lettering(ui).map(|galley| galley.size().x);
            let height = if self.small { SMALL_HEIGHT } else { HEIGHT };
            (self.content(text) + 2.0 * self.pad()).ceil().max(height)
        })
    }

    /// Pose le bouton.
    pub fn show(self, ui: &mut Ui, palette: &Palette) -> Response {
        let height = if self.small { SMALL_HEIGHT } else { HEIGHT };
        let size = vec2(self.needs(ui), height);
        let sense = if self.enabled {
            Sense::click()
        } else {
            Sense::focusable_noninteractive()
        };
        let (rect, response) = ui.allocate_exact_size(size, sense);
        response.widget_info(|| match self.held {
            Some(held) => WidgetInfo::selected(Role::Button, self.enabled, held, self.name),
            None => WidgetInfo::labeled(Role::Button, self.enabled, self.name),
        });
        if self.tip == Some(SOON) {
            ui.ctx().accesskit_node_builder(response.id, |node| {
                node.set_description(SOON.to_owned());
            });
        }

        let lit = self.enabled && (response.hovered() || self.held == Some(true));
        let (fill, ink) = match self.look {
            Look::Primary if self.enabled => (palette.ink, palette.on_ink),
            _ if lit => (palette.active, palette.on_active),
            Look::Danger => (palette.surface, palette.alert),
            Look::Framed => (palette.field, palette.ink),
            Look::Bare | Look::Primary => (Color32::TRANSPARENT, palette.ink),
        };
        let (ink, drawn) = if self.enabled {
            (ink, ink)
        } else {
            let faint = |share| palette.surface.lerp_to_gamma(palette.second, share);
            (faint(FAINT.0), faint(FAINT.1))
        };
        let painter = ui.painter();
        let corner = CornerRadius::same(RADIUS_TOUCH);
        painter.rect_filled(rect, corner, fill);
        let edge = match self.look {
            Look::Framed => Some(palette.border),
            Look::Danger => Some(palette.alert),
            Look::Bare | Look::Primary => None,
        };
        if let Some(edge) = edge {
            painter.rect_stroke(rect, corner, Stroke::new(1.0, edge), StrokeKind::Inside);
        }
        if self.held == Some(true) {
            let mark = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 2.0), rect.max);
            painter.rect_filled(mark, 0, palette.ink);
        }
        let galley = self.lettering(ui);
        let content = self.content(galley.as_ref().map(|galley| galley.size().x));
        // Le chevron d'un bouton élargi va au bord, son texte reste à gauche.
        let spread = self.opens_list && self.width.is_some();
        let mut left = if spread {
            rect.left() + self.pad()
        } else {
            rect.center().x - content / 2.0
        };
        if let Some(glyph) = self.glyph {
            glyph.paint(painter, pos2(left + GLYPH / 2.0, rect.center().y), drawn);
            left += GLYPH + INNER_GAP;
        }
        if let Some(galley) = galley {
            let top = rect.center().y - galley.size().y / 2.0;
            let next = left + galley.size().x + INNER_GAP;
            painter.galley(pos2(left, top), galley, ink);
            left = next;
        }
        if self.opens_list {
            let left = if spread {
                rect.right() - self.pad() - CHEVRON
            } else {
                left
            };
            let place = pos2(left + CHEVRON / 2.0, rect.center().y);
            Glyph::Down.paint_in(painter, place, CHEVRON, drawn);
        }
        focus_ring(ui, &response, rect, palette);
        // Entrée ouvre un menu dans cette même image : egui n'admet pas la bulle avec lui.
        let Some(tip) = self.tip.filter(|_| !response.clicked()) else {
            return response;
        };
        let keyed = ui.memory(|memory| memory.focused_via());
        let by_key = matches!(keyed, Some(FocusDirection::Next | FocusDirection::Previous));
        if response.has_focus() && by_key && !egui::Popup::is_any_open(ui.ctx()) {
            response.show_tooltip_text(tip);
            response
        } else {
            response.on_hover_text(tip)
        }
    }
}

/// Une ligne de menu ou de liste.
pub struct Line<'a> {
    role: Role,
    text: &'a str,
    key: Option<&'a str>,
    on: bool,
    enabled: bool,
    alert: bool,
    width: f32,
}

impl<'a> Line<'a> {
    /// Une ligne qui fait quelque chose.
    pub fn new(role: Role, text: &'a str, width: f32) -> Self {
        Self {
            role,
            text,
            key: None,
            on: false,
            enabled: true,
            alert: false,
            width,
        }
    }

    /// La marque si `on` est vrai : ligne retenue, au gras et au trait.
    pub fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }

    /// Montre sa touche à droite.
    pub fn key(mut self, key: &'a str) -> Self {
        self.key = Some(key);
        self
    }

    /// Une ligne qui retire quelque chose.
    pub fn alert(mut self) -> Self {
        self.alert = true;
        self
    }

    /// Une ligne d'un lot à venir : à sa place, mais inactive.
    pub fn soon(mut self) -> Self {
        self.enabled = false;
        self
    }

    /// Pose la ligne.
    pub fn show(self, ui: &mut Ui, palette: &Palette) -> Response {
        let sense = if self.enabled {
            Sense::click()
        } else {
            Sense::focusable_noninteractive()
        };
        let (rect, response) = ui.allocate_exact_size(vec2(self.width, 30.0), sense);
        response.widget_info(|| match self.role {
            Role::MenuItem => WidgetInfo::labeled(self.role, self.enabled, self.text),
            _ => WidgetInfo::selected(self.role, self.enabled, self.on, self.text),
        });
        ui.ctx().accesskit_node_builder(response.id, |node| {
            if self.role == Role::ListBoxOption {
                // egui décrit une case cochée ou non ; une ligne de liste est retenue ou non.
                node.clear_toggled();
                node.set_selected(self.on);
            }
            if let Some(key) = self.key {
                node.set_keyboard_shortcut(key.to_owned());
            }
            if !self.enabled {
                node.set_description(SOON.to_owned());
            }
        });
        let lit = self.on || self.enabled && (response.hovered() || response.has_focus());
        let painter = ui.painter();
        if lit {
            painter.rect_filled(rect, CornerRadius::same(RADIUS_TOUCH), palette.active);
        }
        let ink = match (self.enabled, lit, self.alert) {
            (false, _, _) => palette.surface.lerp_to_gamma(palette.second, FAINT.0),
            (true, true, false) => palette.on_active,
            // En contraste élevé, le fond du survol est blanc : l'alerte n'y tranche plus.
            (true, true, true) if palette.scene == Scene::Contrast => palette.on_active,
            (true, _, true) => palette.alert,
            (true, false, false) => palette.ink,
        };
        if self.on {
            let mark = Rect::from_min_size(rect.min, vec2(2.0, rect.height()));
            painter.rect_filled(mark, 0, palette.ink);
        }
        let font = if self.on { strong(TEXT) } else { regular(TEXT) };
        let mut end = rect.right() - 8.0;
        if let Some(key) = self.key {
            let color = if lit { ink } else { palette.second };
            let place = pos2(rect.right() - 10.0, rect.center().y);
            let place = painter.text(place, Align2::RIGHT_CENTER, key, regular(SMALL), color);
            end = place.left() - 8.0;
        }
        // Un nom trop long est coupé au bord de la ligne.
        let room = Rect::from_min_max(rect.min + vec2(8.0, 0.0), pos2(end, rect.bottom()));
        painter.with_clip_rect(room.intersect(ui.clip_rect())).text(
            pos2(rect.left() + 10.0, rect.center().y),
            Align2::LEFT_CENTER,
            self.text,
            font,
            ink,
        );
        focus_ring(ui, &response, rect, palette);
        if self.enabled {
            // Choisie avec Entrée, une ligne ferme son menu comme au clic.
            if self.role != Role::ListBoxOption && response.clicked() {
                ui.close();
            }
            response
        } else {
            response.on_hover_text(SOON)
        }
    }
}

/// Le nom d'un menu, en tête. Trop long, il est coupé par des points.
pub fn menu_title(ui: &mut Ui, palette: &Palette, text: &str, width: f32) {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 24.0), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), strong(SMALL), palette.second);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width - 20.0);
    let galley = ui.painter().layout_job(job);
    let top = rect.center().y - galley.size().y / 2.0;
    ui.painter()
        .galley(pos2(rect.left() + 10.0, top), galley, palette.second);
}

/// Un filet entre deux groupes de lignes.
pub fn menu_rule(ui: &mut Ui, palette: &Palette, width: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 7.0), Sense::hover());
    let line = Rect::from_center_size(rect.center(), vec2(width + 8.0, 1.0));
    ui.painter().rect_filled(line, 0, palette.rule);
}

/// Un filet entre deux groupes de boutons.
pub fn rule(ui: &mut Ui, palette: &Palette) {
    let (rect, _) = ui.allocate_exact_size(vec2(RULE, HEIGHT), Sense::hover());
    let line = Rect::from_center_size(rect.center(), vec2(1.0, HEIGHT - 12.0));
    ui.painter().rect_filled(line, 0, palette.rule);
}

/// La place que prend un filet entre deux boutons.
const RULE: f32 = 9.0;

/// La largeur d'un îlot qui contient ces boutons, et un filet à la place de chaque `None`.
pub fn strip_width<'a>(ui: &Ui, buttons: impl Iterator<Item = Option<&'a Button<'a>>>) -> f32 {
    let widths = buttons.map(|button| GAP + button.map_or(RULE, |button| button.needs(ui)));
    (widths.sum::<f32>() - GAP).max(0.0) + 2.0 * ISLAND_PAD
}

/// Met les boutons d'un îlot sur une ligne.
pub fn strip<R>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> R {
    ui.spacing_mut().item_spacing.x = GAP;
    ui.horizontal(content).inner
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

/// Fait dire un texte par le lecteur d'écran, sans couper ce qu'il dit. Le nœud existe toujours : seul son
/// changement est annoncé.
pub fn announce(ui: &Ui, name: &str, corner: Pos2, text: &str) {
    let rect = Rect::from_min_size(corner, vec2(1.0, 1.0));
    let node = ui.interact(rect, ui.scope_id().with(name), Sense::hover());
    node.widget_info(|| WidgetInfo::labeled(Role::Status, true, text));
    ui.ctx().accesskit_node_builder(node.id, |node| {
        node.set_live(Live::Polite);
    });
}
