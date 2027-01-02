//! Le signe d'un statut, peint sur le plan, dans la légende et dans les listes : la même forme partout, voir [`kyf_scene::sign`].

use crate::theme::{Palette, RADIUS_PANEL, color};
use eframe::egui::epaint::{RoundedRect, tessellator::path::rounded_rectangle};
use eframe::egui::{Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, vec2};
use kyf_app::model::Status;
use kyf_scene::sign::{Drawn, RING, Sign};
use kyf_scene::{Point, Token};

/// Côté d'un signe dans une liste.
pub const SIDE: f32 = 18.0;
/// Le carré plein de ce qui est en service, et le rayon de ses coins : il ne se voit que dans les listes.
const ACTIVE: (f32, f32) = (11.0, 1.5);
/// Le trait du cadre d'une image, ses tirets, puis la pastille à son coin : son côté, et de combien son centre en est rentré.
const FRAME: f32 = 1.5;
const DASHES: (f32, f32) = (4.0, 3.0);
const BADGE: (f64, Vec2) = (15.0, vec2(3.0, 4.0));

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

/// Le signe du plan pour ce statut. « En service » n'en a pas.
fn sign_of(status: Status) -> Option<Sign> {
    match status {
        Status::Active => None,
        Status::Planned => Some(Sign::Planned),
        Status::Maintenance => Some(Sign::Maintenance),
        Status::Down => Some(Sign::Down),
    }
}

/// Le cadre de l'image d'un équipement, dans l'en-tête du tiroir : sa couleur et son trait disent le statut, avec [`badge`]. Jamais la
/// couleur seule.
pub fn frame(painter: &Painter, palette: &Palette, place: Rect, status: Status) {
    let edge = match status {
        Status::Active => palette.running,
        Status::Planned => palette.ink,
        Status::Maintenance => color(palette.scene, Token::Warning),
        Status::Down => color(palette.scene, Token::Alert),
    };
    let line = Stroke::new(FRAME, edge);
    painter.rect_filled(place, RADIUS_PANEL, palette.field);
    if status == Status::Planned {
        let mut path = Vec::new();
        let corners = CornerRadius::same(RADIUS_PANEL);
        rounded_rectangle(&mut path, RoundedRect::new(place.shrink(FRAME / 2.0), corners));
        path.extend(path.first().copied());
        painter.extend(Shape::dashed_line(&path, line, DASHES.0, DASHES.1));
    } else {
        painter.rect_stroke(place, RADIUS_PANEL, line, StrokeKind::Inside);
    }
}

/// La pastille au coin de ce cadre : celle du plan. « Prévu » n'en a pas, son cadre est en tirets.
pub fn badge(painter: &Painter, palette: &Palette, place: Rect, status: Status) {
    let Some(sign) = sign_of(status).filter(|sign| *sign != Sign::Planned) else {
        return;
    };
    let drawn = sign.alone(Point::default(), BADGE.0);
    let center = place.right_bottom() - BADGE.1;
    painter.extend(shapes(&drawn, center.to_vec2(), |token| {
        // Son filet et son dessin ont la couleur du panneau, pas celle du plan.
        if token == Token::Plan {
            palette.surface
        } else {
            color(palette.scene, token)
        }
    }));
}

/// Le signe d'un statut, devant son nom. « En service » en a un ici, pour que la liste soit d'aplomb.
/// `ink` : la couleur du texte à côté, qui s'inverse sur une ligne choisie en contraste élevé.
pub fn paint(painter: &Painter, palette: &Palette, ink: Color32, center: Pos2, status: Status) {
    let Some(sign) = sign_of(status) else {
        // Sur une ligne dont les couleurs s'inversent, le vert ne se lirait plus.
        let fill = if ink == palette.ink { palette.running } else { ink };
        let square = Rect::from_center_size(center, Vec2::splat(ACTIVE.0));
        painter.rect(square, ACTIVE.1, fill, Stroke::NONE, StrokeKind::Inside);
        return;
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
