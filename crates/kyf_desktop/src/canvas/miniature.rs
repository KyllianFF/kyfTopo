//! La petite image d'un schéma : ses câbles et ses équipements, sans leurs noms.

use super::{Brush, Mesh, Screen};
use crate::drawings::Drawings;
use crate::relief::Relief;
use crate::theme::Palette;
use eframe::egui::{self, Rect, pos2};
use kyf_app::focus::Focus;
use kyf_app::session::Session;
use kyf_scene::{Point, Shape, View};

/// Côté d'un dessin, du plus petit au plus grand, en pixels.
const SIDES: [f32; 3] = [8.0, 11.0, 16.0];
/// Au-delà de ce nombre d'équipements, chacun est un carré de sa couleur.
const DRAWN: usize = 60;
/// En dessous de ce zoom aussi : les dessins se couvriraient.
const LEAST: f64 = 0.04;
/// Marge autour du schéma.
const PAD: f32 = 7.0;

/// De quoi peindre des petites images, toutes les mêmes d'une image de la fenêtre à l'autre.
#[derive(Default)]
pub struct Miniatures {
    drawings: Drawings,
    focus: Focus,
    relief: Relief,
}

impl Miniatures {
    /// À appeler avant les petites images de chaque image de la fenêtre.
    pub fn begin(&mut self, ctx: &egui::Context) {
        let density = f64::from(ctx.pixels_per_point());
        self.drawings
            .begin(SIDES.map(|side| f64::from(side) * density), false);
    }

    /// Peint ce schéma dans ce cadre, sur la couleur du plan. Ne l'agrandit jamais.
    pub fn paint(&mut self, painter: &egui::Painter, rect: Rect, session: &Session) {
        let ctx = painter.ctx().clone();
        let colors = Palette::now(&ctx).scene;
        let painter = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
        painter.rect_filled(rect, 0, crate::theme::color(colors, kyf_scene::Token::Plan));
        let items = || {
            let items = session.scene().items.iter();
            items.filter(|item| !matches!(item.shape, Shape::Label(_)))
        };
        let whole = View::default();
        let places = items().filter_map(|item| item.on_screen(&whole));
        let Some(all) = places.reduce(|all, one| all.union(&one)) else {
            return;
        };
        let inside = rect.shrink(PAD);
        let share = |room: f32, needs: f64| f64::from(room.max(1.0)) / needs.max(1.0);
        let zoom = share(inside.width(), all.width())
            .min(share(inside.height(), all.height()))
            .min(1.0);
        let center = all.center();
        let view = View {
            zoom,
            origin: Point::new(
                center.x - f64::from(rect.width()) / 2.0 / zoom,
                center.y - f64::from(rect.height()) / 2.0 / zoom,
            ),
        };
        let devices = session.document().devices();
        self.drawings.learn(devices.iter().map(|device| &*device.kind));
        let is_drawn = devices.len() <= DRAWN && zoom >= LEAST;
        let screen = Screen::new(&view, rect, f64::from(ctx.pixels_per_point()));
        let mut brush = Brush {
            ctx: &ctx,
            rect,
            view,
            screen,
            colors,
            focus: &self.focus,
            relief: &self.relief,
            drawings: &mut self.drawings,
            moving: false,
            still: true,
            shapes: Vec::new(),
            quads: Mesh::default(),
            points: Vec::new(),
            steps: Vec::new(),
        };
        let is_cable = |item: &&kyf_scene::Item| !matches!(item.shape, Shape::Icon { .. });
        brush.layer(items().filter(is_cable).map(|item| (item, None, 1.0)));
        for item in items() {
            let Shape::Icon { kind, rect: place } = &item.shape else {
                continue;
            };
            let side = (place.width() * zoom) as f32;
            let side = SIDES.into_iter().find(|one| *one >= side).unwrap_or(SIDES[2]);
            if !is_drawn {
                brush.drawing(kind, place, None, 0.0);
                continue;
            }
            brush.flush();
            painter.extend(std::mem::take(&mut brush.shapes));
            let at = view.to_screen(place.center());
            let at = rect.min + pos2(at.x as f32, at.y as f32).to_vec2();
            brush.drawings.paint(&painter, kind, at, side);
        }
        brush.flush();
        painter.extend(brush.shapes);
        if self.drawings.late() {
            ctx.request_repaint();
        }
    }
}
