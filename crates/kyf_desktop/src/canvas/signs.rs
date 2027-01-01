//! Le signe d'un statut, peint sur le plan, dans la légende et dans les listes : la même forme partout, voir [`kyf_scene::sign`].

use crate::theme::{Palette, color};
use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, vec2};
use kyf_app::model::Status;
use kyf_scene::sign::{Drawn, RING, Sign};
use kyf_scene::{Point, Token};

/// Côté d'un signe dans une liste.
pub const SIDE: f32 = 18.0;
/// Le carré plein de ce qui est en service, et le rayon de ses coins : il ne se voit que dans les listes.
const ACTIVE: (f32, f32) = (11.0, 1.5);

/// Les formes d'un signe, décalées de `shift`. `ink` donne la couleur de chaque partie.
pub fn shapes(drawn: &Drawn, shift: Vec2, ink: impl Fn(Token) -> Color32) -> Vec<Shape> {
    let at = |point: &Point| Pos2::new(point.x as f32, point.y as f32) + shift;
    let mut all = Vec::with_capacity(drawn.strokes.len() + 2);
    if let Some((center, radius, token)) = drawn.disc {
        for (radius, token) in [(radius + RING, Token::Plan), (radius, token)] {
            all.push(Shape::circle_filled(at(&center), radius as f32, ink(token)));
        }
    }
    let line = Stroke::new(drawn.width as f32, ink(drawn.token));
    let strokes = drawn.strokes.iter();
    all.extend(strokes.map(|stroke| Shape::line(stroke.iter().map(at).collect(), line)));
    all
}

/// Le signe d'un statut, devant son nom. « En service » en a un ici, pour que la liste soit d'aplomb.
/// `ink` : la couleur du texte à côté, qui s'inverse sur une ligne choisie en contraste élevé.
pub fn paint(painter: &Painter, palette: &Palette, ink: Color32, center: Pos2, status: Status) {
    let sign = match status {
        Status::Active => {
            let square = Rect::from_center_size(center, Vec2::splat(ACTIVE.0));
            painter.rect(square, ACTIVE.1, ink, Stroke::NONE, StrokeKind::Inside);
            return;
        }
        Status::Planned => Sign::Planned,
        Status::Maintenance => Sign::Maintenance,
        Status::Down => Sign::Down,
    };
    let drawn = sign.alone(Point::default(), f64::from(SIDE));
    let shift = vec2(center.x, center.y);
    let of = |token| {
        if token == Token::Text {
            ink
        } else {
            color(palette.scene, token)
        }
    };
    painter.extend(shapes(&drawn, shift, of));
}
