//! Ce qui fait une barre de titre, pour tout programme de kyfTopo : son fond, son signe, et les boutons de la fenêtre. Ce qui se range entre
//! les deux est à chaque programme.

use crate::echo;
use crate::theme::Palette;
use crate::widgets::{Glyph, bound, focus_ring};
use eframe::egui::{
    self, Color32, Context, Id, Order, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui,
    ViewportCommand, WidgetInfo,
    accesskit::{NodeId, Role},
    vec2,
};
use kyf_scene::theme::Theme as Scene;

/// Hauteur de la barre de titre.
pub const HEIGHT: f32 = 36.0;
/// Largeur d'un bouton de la fenêtre, celle de Windows.
pub const CONTROL: f32 = 46.0;

/// Où en est la souris sur Agrandir, dont Windows garde les gestes pour lui.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hover {
    /// Ailleurs.
    #[default]
    Away,
    /// Dessus.
    Over,
    /// Dessus, enfoncée.
    Pressed,
}

/// Ce que la barre laisse à Windows, en points depuis le coin de la fenêtre.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Zones {
    /// Où la fenêtre se prend.
    pub drag: Vec<Rect>,
    /// Le bouton Agrandir.
    pub maximize: Option<Rect>,
}

/// Un bouton de la fenêtre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    /// Réduire.
    Minimize,
    /// Agrandir, ou Restaurer.
    Maximize,
    /// Fermer.
    Close,
}

impl Control {
    fn id(self) -> Id {
        Id::unique(("Bouton de la fenêtre", self as usize))
    }

    /// Son nom, son dessin et le côté de celui-ci.
    fn look(self, is_whole: bool) -> (&'static str, Glyph, f32) {
        match self {
            Self::Minimize => ("Réduire", Glyph::Minus, 15.0),
            Self::Maximize if is_whole => ("Restaurer", Glyph::Restore, 12.0),
            Self::Maximize => ("Agrandir", Glyph::Maximize, 12.0),
            Self::Close => ("Fermer", Glyph::Close, 16.0),
        }
    }
}

/// Les boutons de la fenêtre, pour un lecteur d'écran : ils répondent même pendant une question.
pub fn nodes() -> [NodeId; 3] {
    [Control::Minimize, Control::Maximize, Control::Close].map(|control| control.id().accesskit_id())
}

/// Pose les boutons de la fenêtre, côte à côte. Une question (`asks`) ne les arrête pas : ils passent alors devant elle, sans que Tab y mène.
/// `over` : où en est la souris sur Agrandir.
pub fn controls(ui: &Ui, palette: &Palette, places: &[(Control, Rect)], over: Hover, asks: bool) {
    let ctx = ui.ctx();
    let is_whole = ctx.input(|input| input.viewport().maximized == Some(true));
    let place = places
        .iter()
        .fold(Rect::NOTHING, |all, (_, place)| all.union(*place));
    let (order, sense) = if asks {
        (Order::Tooltip, Sense::CLICK)
    } else {
        (Order::Middle, Sense::click())
    };
    egui::Area::new(Id::unique("Boutons de la fenêtre"))
        .accessible_name("Fenêtre")
        .role(Role::Group)
        .order(order)
        .fixed_pos(place.min)
        .fade_in(false)
        .show(ctx, |ui| {
            ui.allocate_exact_size(place.size(), Sense::CLICK);
            ground(ui.painter(), place, palette);
            for (control, place) in places.iter().copied() {
                let (name, glyph, side) = control.look(is_whole);
                let response = ui.interact(place, control.id(), sense);
                response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
                let hover = if response.is_pointer_button_down_on() && response.hovered() {
                    Hover::Pressed
                } else if response.hovered() {
                    Hover::Over
                } else if control == Control::Maximize {
                    over
                } else {
                    Hover::Away
                };
                let ink = paint(ui.painter(), place, palette, hover, control == Control::Close);
                // Un trait couché au milieu d'une hauteur paire baverait sur deux rangées de pixels.
                let up = if control == Control::Minimize { 0.5 } else { 0.0 };
                glyph.paint_in(ui.painter(), place.center() - vec2(0.0, up), side, ink);
                focus_ring(ui, &response, place.shrink(3.0), palette);
                if response.clicked() {
                    ctx.send_viewport_cmd(match control {
                        Control::Minimize => ViewportCommand::Minimized(true),
                        Control::Maximize => ViewportCommand::Maximized(!is_whole),
                        // Par le même chemin que la croix de Windows : la question du travail non enregistré passe d'abord.
                        Control::Close => ViewportCommand::Close,
                    });
                }
            }
            bound(ui);
        });
}

/// Où la fenêtre se prend, dans ce vide. Il reste à nous là où l'on vient de cliquer, le temps d'un second clic : ce que l'on y fermait a pu
/// s'en aller, et Windows agrandirait la fenêtre.
pub fn drag(ctx: &Context, empty: Rect) -> Vec<Rect> {
    match echo::around(ctx) {
        Some((hole, left)) if hole.intersects(empty) => {
            ctx.request_repaint_after_secs(left as f32 + 0.01);
            cut(empty, hole)
        }
        _ => vec![empty],
    }
}

/// Ce qui reste d'un rectangle quand on en ôte un autre.
fn cut(whole: Rect, hole: Rect) -> Vec<Rect> {
    let hole = whole.intersect(hole);
    if !hole.is_positive() {
        return vec![whole];
    }
    let beside = [
        whole.with_max_x(hole.left()),
        whole.with_min_x(hole.right()),
        hole.with_min_y(whole.top()).with_max_y(hole.top()),
        hole.with_min_y(hole.bottom()).with_max_y(whole.bottom()),
    ];
    beside.into_iter().filter(|part| part.is_positive()).collect()
}

/// Le fond de la barre, et le trait qui la sépare du plan.
pub fn ground(painter: &Painter, place: Rect, palette: &Palette) {
    painter.rect_filled(place, 0, palette.surface);
    painter.rect_filled(place.with_min_y(place.bottom() - 1.0), 0, palette.outline);
}

/// Le fond d'un bouton de la fenêtre. Rend la couleur de son dessin.
fn paint(painter: &Painter, place: Rect, palette: &Palette, hover: Hover, is_close: bool) -> Color32 {
    // Le trait du bas reste entier.
    let place = place.with_max_y(place.bottom() - 1.0);
    let is_contrast = palette.scene == Scene::Contrast;
    let (fill, ink) = match hover {
        Hover::Away => return palette.ink,
        Hover::Pressed if is_contrast => {
            let line = Stroke::new(3.0, palette.ink);
            painter.rect_stroke(place, 0, line, StrokeKind::Inside);
            return palette.ink;
        }
        Hover::Over | Hover::Pressed if is_contrast || !is_close => {
            let fill = if hover == Hover::Over {
                palette.active
            } else {
                palette.outline
            };
            (fill, palette.on_active)
        }
        Hover::Over => (palette.alert, palette.surface),
        Hover::Pressed => (palette.surface.lerp_to_gamma(palette.alert, 0.8), palette.surface),
    };
    painter.rect_filled(place, 0, fill);
    ink
}

/// Le signe de kyfTopo, de ce côté : une feuille devant l'autre, et deux équipements reliés. La feuille est toujours foncée et ses traits
/// clairs.
pub fn sign(painter: &Painter, center: Pos2, side: f32) {
    // Il ne pâlit pas avec les textes.
    let palette = Palette::now(painter.ctx());
    let (sheet, line) = if palette.scene == Scene::Light {
        (palette.ink, palette.on_ink)
    } else {
        (palette.field, palette.ink)
    };
    let magenta = palette.focus;
    let scale = side / 16.0;
    let at = |x: f32, y: f32| center + vec2(x - 8.0, y - 8.0) * scale;
    let place =
        |x: f32, y: f32, width: f32, height: f32| Rect::from_min_max(at(x, y), at(x + width, y + height));
    let stroke = Stroke::new(scale, line);
    let behind = [(4.0, 0.5), (14.9, 1.9), (15.6, 2.6), (14.2, 13.0), (3.0, 13.0)];
    let behind = behind.map(|(x, y)| at(x, y)).to_vec();
    painter.add(Shape::convex_polygon(behind, magenta, Stroke::NONE));
    painter.rect(place(0.5, 3.5, 13.0, 12.0), 2, sheet, stroke, StrokeKind::Middle);
    painter.add(Shape::line(
        vec![at(5.0, 7.5), at(9.5, 7.5), at(9.5, 10.0)],
        stroke,
    ));
    painter.rect_filled(place(2.5, 6.0, 3.0, 3.0), 0, line);
    painter.rect_filled(place(8.0, 10.0, 3.0, 3.0), 0, magenta);
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    #[test]
    fn le_trou_laisse_tout_le_reste() {
        let whole = Rect::from_min_max(pos2(100.0, 0.0), pos2(200.0, 36.0));
        for center in [
            pos2(150.0, 18.0),
            pos2(98.0, 2.0),
            pos2(210.0, 30.0),
            pos2(150.0, 90.0),
        ] {
            let hole = Rect::from_center_size(center, vec2(40.0, 20.0));
            let parts = cut(whole, hole);
            for x in 95..205 {
                for y in 0..40 {
                    let at = pos2(x as f32 + 0.5, y as f32 + 0.5);
                    let count = parts.iter().filter(|part| part.contains(at)).count();
                    let is_left = whole.contains(at) && !hole.contains(at);
                    assert_eq!(count, usize::from(is_left), "{center:?} {at:?}");
                }
            }
        }
    }
}
