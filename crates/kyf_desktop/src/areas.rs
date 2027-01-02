//! Le menu « Zone » de la barre des outils, et les choix que la petite barre d'une zone en reprend (planche 2L).

use crate::bar::{drop_down_until, key};
use crate::properties::pieces::{choice, steps};
use crate::theme::{self, Palette, RADIUS_TOUCH};
use crate::widgets::{Glyph, Line, clip_node, focus_ring, menu_rule, menu_title};
use eframe::egui::{
    Id, Painter, PointerButton, PopupCloseBehavior, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui,
    UiBuilder, Vec2, WidgetInfo, accesskit::Role, pos2, vec2,
};
use kyf_app::AreaSetting;
use kyf_app::area_texts::{self, COLORS, KINDS, SHAPE, SHAPES};
use kyf_app::details::shade;
use kyf_app::model::{Area, AreaKind, AreaShape};
use kyf_app::session::Session;
use kyf_app::shortcuts::Action;
use kyf_app::tools::Pattern;
use kyf_scene::Token;
use kyf_scene::theme::Theme;

/// Largeur du menu « Zone », de celui des sortes, puis de celui des couleurs.
const MENU: f32 = 262.0;
const KIND: f32 = 180.0;
const COLOR: f32 = 256.0;
/// Le cadre qui dit une couleur, et ce qu'il prend avant le nom.
pub const SAMPLE: Vec2 = vec2(18.0, 13.0);
const INDENT: f32 = 27.0;
/// La place d'une couleur, et l'écart entre deux.
const SHADE: (f32, f32) = (30.0, 4.0);
/// Ce qui entoure les choix dans un menu.
const PAD: f32 = 10.0;

/// Ce que demande le menu « Zone ».
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    /// Entourer les équipements choisis.
    Surround,
    /// Tracer une zone de cette sorte ; vrai : au clavier, la poser au milieu de ce qui se voit.
    Kind(AreaKind, bool),
    /// Donner cette forme aux prochaines.
    Shape(AreaShape),
}

/// Le menu, sur son bouton.
pub fn menu(button: &Response, palette: &Palette, session: &Session, pattern: Pattern) -> Option<Pick> {
    let mut picked = None;
    let closes = PopupCloseBehavior::CloseOnClickOutside;
    drop_down_until(button, palette, area_texts::NAME, closes, |ui| {
        let sheet = session.sheet();
        let chosen = session.selection().iter().filter_map(|id| sheet.device(id));
        let names: Vec<&str> = chosen.map(|device| &*device.name).collect();
        let key = key(Action::Area);
        if names.is_empty() {
            menu_title(ui, palette, area_texts::TRACE, MENU);
        } else {
            let text = area_texts::surround(&names);
            let line = Line::new(Role::MenuItem, &text, MENU)
                .key(&key)
                .with(Glyph::Frame);
            if line.show(ui, palette).clicked() {
                picked = Some(Pick::Surround);
                ui.close();
            }
            menu_rule(ui, palette, MENU);
            menu_title(ui, palette, area_texts::OR_TRACE, MENU);
        }
        for kind in KINDS {
            let mut line = Line::new(Role::MenuItem, area_texts::kind(kind), MENU).indent(INDENT);
            if names.is_empty() && kind == pattern.kind {
                line = line.key(&key);
            }
            let response = line.show(ui, palette);
            kind_sample(ui, palette, kind, &response, false);
            if response.clicked() {
                picked = Some(Pick::Kind(kind, !response.clicked_by(PointerButton::Primary)));
                ui.close();
            }
        }
        menu_rule(ui, palette, MENU);
        picked = shapes(ui, palette, pattern.shape, MENU)
            .map(Pick::Shape)
            .or(picked);
    });
    picked
}

/// Le cadre de la couleur de cette sorte, devant sa ligne.
fn kind_sample(ui: &Ui, palette: &Palette, kind: AreaKind, line: &Response, is_on: bool) {
    let left = line.rect.left() + 10.0 + SAMPLE.x / 2.0;
    let is_lit = line.hovered() || line.has_focus() || is_on;
    let token = kyf_app::kind_token(kind);
    sample(
        ui.painter(),
        palette,
        token,
        pos2(left, line.rect.center().y),
        is_lit,
    );
}

/// Un petit cadre de cette couleur, comme une zone du plan. `is_lit` : sur un fond de survol, blanc en contraste élevé.
pub fn sample(painter: &Painter, palette: &Palette, token: Token, center: Pos2, is_lit: bool) {
    let place = Rect::from_center_size(center, SAMPLE);
    let color = match palette.scene {
        Theme::Contrast if is_lit => palette.on_active,
        scene => theme::color(scene, token),
    };
    if palette.scene != Theme::Contrast {
        painter.rect_filled(place, 1, theme::tint(palette.scene, token));
    }
    painter.rect_stroke(place, 1, Stroke::new(1.4, color), StrokeKind::Inside);
}

/// Les deux formes, sous leur titre.
fn shapes(ui: &mut Ui, palette: &Palette, own: AreaShape, width: f32) -> Option<AreaShape> {
    menu_title(ui, palette, SHAPE, width);
    let (rect, _) = ui.allocate_exact_size(vec2(width, 38.0), Sense::hover());
    let place = Rect::from_min_size(rect.min + vec2(PAD, 2.0), vec2(width - 2.0 * PAD, 30.0));
    let ui = &mut ui.new_child(UiBuilder::new().max_rect(place));
    let names = SHAPES.map(|(_, name)| name);
    let chosen = SHAPES.iter().position(|(shape, _)| *shape == own);
    let id = Id::unique("Forme d'une zone");
    let asked = choice(ui, palette, (SHAPE, id), &names, chosen, true, &mut Vec::new());
    asked.and_then(|rank| SHAPES.get(rank)).map(|(shape, _)| *shape)
}

/// Les sortes, sur le bouton de la petite barre.
pub fn kinds(button: &Response, palette: &Palette, area: &Area) -> Option<AreaSetting> {
    let mut picked = None;
    let closes = PopupCloseBehavior::CloseOnClick;
    drop_down_until(button, palette, area_texts::KIND, closes, |ui| {
        menu_title(ui, palette, area_texts::KIND, KIND);
        for kind in KINDS {
            let is_on = kind == area.kind;
            let line = Line::new(Role::MenuItemRadio, area_texts::kind(kind), KIND);
            let response = line.indent(INDENT).on(is_on).show(ui, palette);
            kind_sample(ui, palette, kind, &response, is_on);
            if response.clicked() {
                picked = Some(AreaSetting::Kind(kind));
            }
        }
    });
    picked
}

/// Les couleurs et les formes, sur le bouton de la petite barre. Le menu reste ouvert : on compare.
pub fn colors(button: &Response, palette: &Palette, area: &Area) -> Option<AreaSetting> {
    let mut picked = None;
    let title = area_texts::color_of(area);
    let closes = PopupCloseBehavior::CloseOnClickOutside;
    drop_down_until(button, palette, &title, closes, |ui| {
        menu_title(ui, palette, &title, COLOR);
        picked = shades(ui, palette, area_texts::color_rank(area))
            .and_then(|rank| COLORS.get(rank))
            .map(|(color, _)| AreaSetting::Color(Some(*color)));
        menu_rule(ui, palette, COLOR);
        let shape = shapes(ui, palette, area.shape, COLOR);
        picked = shape.map(AreaSetting::Shape).or(picked);
    });
    picked
}

/// Les sept couleurs, en rangée : un seul arrêt du clavier, et les flèches vont de l'une à l'autre.
fn shades(ui: &mut Ui, palette: &Palette, chosen: Option<usize>) -> Option<usize> {
    let (side, gap) = SHADE;
    let (whole, _) = ui.allocate_exact_size(vec2(COLOR, side + 8.0), Sense::hover());
    let id = |rank: usize| Id::unique(("Couleur d'une zone", rank));
    let (mut picked, mut rings) = (None, None);
    for (rank, (color, name)) in COLORS.iter().enumerate() {
        let left = whole.left() + PAD + rank as f32 * (side + gap);
        let rect = Rect::from_min_size(pos2(left, whole.top() + 2.0), Vec2::splat(side));
        let is_on = chosen == Some(rank);
        let has_keyboard = ui.memory(|memory| memory.has_focus(id(rank)));
        let is_stop = is_on || chosen.is_none() && rank == 0 || has_keyboard;
        let sense = if is_stop { Sense::click() } else { Sense::CLICK };
        let response = ui.interact(rect, id(rank), sense);
        response.widget_info(|| WidgetInfo::selected(Role::MenuItemRadio, true, is_on, *name));
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_position_in_set(rank);
            node.set_size_of_set(COLORS.len());
        });
        clip_node(ui, &response);
        if response.clicked() {
            picked = Some(rank);
            ui.memory_mut(|memory| memory.request_focus(id(rank)));
        }
        if let Some(forward) = steps(ui, &response) {
            let count = COLORS.len();
            let next = if forward { rank + 1 } else { rank + count - 1 } % count;
            picked = Some(next);
            ui.memory_mut(|memory| memory.request_focus(id(next)));
        }
        // La même teinte que sur le plan.
        let token = shade(*color);
        let fill = theme::tint(palette.scene, token);
        let line = Stroke::new(1.5, theme::color(palette.scene, token));
        let box_ = Rect::from_center_size(rect.center(), Vec2::splat(20.0));
        ui.painter()
            .rect(box_, RADIUS_TOUCH, fill, line, StrokeKind::Inside);
        if is_on {
            let edge = Stroke::new(2.0, palette.ink);
            ui.painter()
                .rect_stroke(rect.shrink(1.0), RADIUS_TOUCH, edge, StrokeKind::Inside);
            Glyph::Check.paint_in(ui.painter(), rect.center(), 12.0, palette.ink);
        }
        if response.has_focus() {
            rings = Some((response.clone(), rect));
        }
        response.on_hover_text(*name);
    }
    if let Some((response, rect)) = rings {
        focus_ring(ui, &response, rect, palette);
    }
    picked
}
