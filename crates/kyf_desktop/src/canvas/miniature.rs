//! La petite image d'un schéma : ses câbles et ses équipements, sans leurs noms.

use super::{Brush, Faded, Mesh, Screen, notes};
use crate::drawings::Drawings;
use crate::relief::Relief;
use crate::theme::{Palette, strong};
use eframe::egui::{self, Align2, Galley, Rect, Vec2, pos2, vec2};
use kyf_app::device_side;
use kyf_app::focus::Focus;
use kyf_app::model::DeviceSize;
use kyf_app::session::Session;
use kyf_scene::{Point, Shape, View};
use std::sync::Arc;

/// Côté d'un dessin, du plus petit au plus grand, en pixels.
const SIDES: [f32; 3] = [8.0, 11.0, 16.0];
/// Au-delà de ce nombre d'équipements, chacun est un carré de sa couleur.
const DRAWN: usize = 60;
/// En dessous de ce zoom aussi : les dessins se couvriraient.
const LEAST: f64 = 0.04;
/// Marge autour du schéma.
const PAD: f32 = 7.0;
/// Côté d'un dessin dans un aperçu, du plus petit au plus grand.
const LARGE: [f32; 3] = [20.0, 28.0, 40.0];
/// Taille des noms d'un aperçu.
const NAME: f32 = 12.0;
/// Sous un dessin, avant son nom.
const UNDER: f32 = 1.0;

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
        self.begin_at(ctx, SIDES);
    }

    fn begin_at(&mut self, ctx: &egui::Context, sides: [f32; 3]) {
        let density = f64::from(ctx.pixels_per_point());
        self.drawings
            .begin(sides.map(|side| f64::from(side) * density), false);
    }

    /// Peint ce schéma dans ce cadre, sur la couleur du plan. Ne l'agrandit jamais.
    pub fn paint(&mut self, painter: &egui::Painter, rect: Rect, session: &Session) {
        let ctx = painter.ctx().clone();
        let colors = Palette::now(&ctx).scene;
        let painter = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
        painter.rect_filled(rect, 0, crate::theme::color(colors, kyf_scene::Token::Plan));
        let items = || {
            let items = session.scene().items.iter();
            items.filter(|item| !matches!(item.shape, Shape::Label(_) | Shape::Exit(_) | Shape::Title(_)))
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
        let devices = session.sheet().devices();
        self.drawings.learn(devices.iter().map(|device| &*device.kind));
        let is_drawn = devices.len() <= DRAWN && zoom >= LEAST;
        let mut brush = self.brush(&ctx, rect, view);
        let is_cable = |item: &&kyf_scene::Item| !matches!(item.shape, Shape::Icon { .. });
        brush.layer(items().filter(is_cable).map(|item| (item, None, 1.0)));
        for item in items() {
            let Shape::Icon {
                kind, rect: place, ..
            } = &item.shape
            else {
                continue;
            };
            let side = (place.width() * zoom) as f32;
            let side = SIDES.into_iter().find(|one| *one >= side).unwrap_or(SIDES[2]);
            if !is_drawn {
                brush.drawing(kind, place, None, None, Faded::NOT);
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

    fn brush<'a>(&'a mut self, ctx: &'a egui::Context, rect: Rect, view: View) -> Brush<'a> {
        Brush {
            ctx,
            rect,
            view,
            screen: Screen::new(&view, rect, f64::from(ctx.pixels_per_point())),
            colors: Palette::now(ctx).scene,
            session: None,
            focus: &self.focus,
            relief: &self.relief,
            drawings: &mut self.drawings,
            exit: None,
            moving: false,
            still: true,
            words: notes::WORDS,
            shapes: Vec::new(),
            signs: Vec::new(),
            quads: Mesh::default(),
            points: Vec::new(),
            steps: Vec::new(),
        }
    }

    /// Le même, plus grand et avec les noms : les dessins et les noms gardent une taille qui se lit, et le schéma se resserre autour
    /// d'eux. Un nom qui en couvrirait un autre va à côté de son dessin, ou ne s'écrit pas.
    pub fn paint_named(&mut self, painter: &egui::Painter, rect: Rect, session: &Session) {
        let ctx = painter.ctx().clone();
        let devices = session.sheet().devices();
        if devices.len() > DRAWN {
            self.begin(&ctx);
            self.paint(painter, rect, session);
            return;
        }
        let palette = Palette::now(&ctx);
        let ground = crate::theme::color(palette.scene, kyf_scene::Token::Plan);
        let painter = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
        painter.rect_filled(rect, 0, ground);
        let items = session.scene().items.iter();
        let notes = items.filter_map(|item| match &item.shape {
            Shape::Note(note) => Some(note.rect),
            _ => None,
        });
        let frames = session.sheet().areas().iter();
        let frames = frames.map(|area| kyf_app::area_frame(area).rect);
        let frames: Vec<_> = frames.chain(notes).collect();
        if devices.is_empty() && frames.is_empty() {
            return;
        }
        let lay = |name: &str| painter.layout_no_wrap(name.to_owned(), strong(NAME), palette.ink);
        let all: Vec<Placed> = devices
            .iter()
            .map(|device| Placed {
                kind: &device.kind,
                center: Point::new(device.position.x, device.position.y),
                name: lay(&device.name),
            })
            .collect();
        let room = rect.shrink(PAD + 2.0).size();
        let zoom = fit((&all, &frames), room);
        let side = side(zoom);
        let place = bounds((&all, &frames), zoom);
        let middle = place.center();
        let view = View {
            zoom,
            origin: Point::new(
                f64::from(middle.x - rect.width() / 2.0) / zoom,
                f64::from(middle.y - rect.height() / 2.0) / zoom,
            ),
        };
        self.begin_at(&ctx, LARGE);
        self.drawings.learn(all.iter().map(|one| one.kind));
        let mut brush = self.brush(&ctx, rect, view);
        let is_cable = |item: &&kyf_scene::Item| {
            matches!(
                item.shape,
                Shape::Path { .. } | Shape::Ring { .. } | Shape::Area(_) | Shape::Note(_)
            )
        };
        let items = session.scene().items.iter();
        brush.layer(items.filter(is_cable).map(|item| (item, None, 1.0)));
        brush.flush();
        painter.extend(std::mem::take(&mut brush.shapes));
        let at = |point: Point| {
            let at = view.to_screen(point);
            rect.min + vec2(at.x as f32, at.y as f32)
        };
        let icon = |one: &Placed<'_>| Rect::from_center_size(at(one.center), Vec2::splat(side));
        let icons: Vec<Rect> = all.iter().map(icon).collect();
        let mut names: Vec<Rect> = Vec::new();
        for (rank, one) in all.iter().enumerate() {
            let (icon, size) = (icons[rank], one.name.size());
            let ways = [
                Align2::CENTER_TOP.anchor_size(icon.center_bottom() + vec2(0.0, UNDER), size),
                Align2::LEFT_CENTER.anchor_size(icon.right_center() + vec2(3.0, 0.0), size),
                Align2::RIGHT_CENTER.anchor_size(icon.left_center() - vec2(3.0, 0.0), size),
                Align2::CENTER_BOTTOM.anchor_size(icon.center_top() - vec2(0.0, UNDER), size),
            ];
            let is_free = |place: &Rect| {
                let own = place.shrink(0.5);
                let others = icons.iter().enumerate().filter(|(other, _)| *other != rank);
                rect.contains_rect(own)
                    && !names.iter().any(|name| name.intersects(own))
                    && !others
                        .map(|(_, icon)| icon)
                        .any(|icon| icon.shrink(3.0).intersects(own))
            };
            let Some(way) = ways.into_iter().find(is_free) else {
                continue;
            };
            names.push(way);
            // Un câble passe derrière un nom, jamais à travers.
            painter.rect_filled(way.expand2(vec2(2.0, 0.0)), 0, ground);
            painter.galley(way.min, Arc::clone(&one.name), palette.ink);
        }
        for (one, icon) in all.iter().zip(&icons) {
            brush.drawings.paint(&painter, one.kind, icon.center(), side);
        }
        if self.drawings.late() {
            ctx.request_repaint();
        }
    }
}

/// Un équipement d'un aperçu.
struct Placed<'a> {
    kind: &'a str,
    center: Point,
    name: Arc<Galley>,
}

/// Le côté des dessins à ce zoom : un peu plus grands que sur le plan.
fn side(zoom: f64) -> f32 {
    let wanted = (device_side(DeviceSize::Normal) * zoom * 1.3) as f32;
    let fits = LARGE.into_iter().rev().find(|side| *side <= wanted);
    fits.unwrap_or(LARGE[0])
}

/// La place de tous les dessins, de leurs noms et des zones à ce zoom.
fn bounds((all, frames): (&[Placed<'_>], &[kyf_scene::Rect]), zoom: f64) -> Rect {
    let half = side(zoom) / 2.0;
    let place = |one: &Placed<'_>| {
        let at = pos2((one.center.x * zoom) as f32, (one.center.y * zoom) as f32);
        let wide = half.max(one.name.size().x / 2.0);
        let low = half + UNDER + one.name.size().y;
        Rect::from_min_max(at - vec2(wide, half), at + vec2(wide, low))
    };
    let pos = |point: Point| pos2((point.x * zoom) as f32, (point.y * zoom) as f32);
    let frames = frames
        .iter()
        .map(|own| Rect::from_min_max(pos(own.min), pos(own.max)));
    all.iter()
        .map(place)
        .chain(frames)
        .fold(Rect::NOTHING, Rect::union)
}

/// Le plus grand zoom où tout tient dans cette place, sans dépasser la taille du plan.
fn fit(all: (&[Placed<'_>], &[kyf_scene::Rect]), room: Vec2) -> f64 {
    let (mut low, mut high) = (0.01, 1.0);
    for _ in 0..18 {
        let middle = f64::midpoint(low, high);
        let needs = bounds(all, middle).size();
        if needs.x <= room.x && needs.y <= room.y {
            low = middle;
        } else {
            high = middle;
        }
    }
    low
}

#[cfg(test)]
mod tests {
    use super::*;
    use kyf_app::model::{Area, Device, Document, Extent, ObjectId, Position};

    /// Les deux aperçus montrent toute la zone, même plus large que ses équipements ou seule sur la page.
    #[test]
    fn un_apercu_montre_les_zones_entieres() {
        let size = Extent {
            width: 1200.0,
            height: 600.0,
        };
        let area = Area::new(ObjectId::new("z"), Position { x: 500.0, y: 0.0 }, size);
        let device = Device::new(ObjectId::new("a"), "switch", "SW-1", Position::default());
        for devices in [vec![device], Vec::new()] {
            let document = Document::new("Plan", devices, Vec::new()).unwrap();
            let session = Session::new(document.with_areas(vec![area.clone()]).unwrap());
            for is_named in [false, true] {
                let frame = Rect::from_min_size(pos2(20.0, 20.0), vec2(320.0, 200.0));
                let (mut own, mut has_fonts) = (Miniatures::default(), false);
                let window = egui_kittest::Harness::new_ui(|ui| {
                    if !std::mem::replace(&mut has_fonts, true) {
                        crate::theme::install(ui.ctx());
                        return;
                    }
                    own.begin(ui.ctx());
                    if is_named {
                        own.paint_named(ui.painter(), frame, &session);
                    } else {
                        own.paint(ui.painter(), frame, &session);
                    }
                });
                let drawn = window.output().shapes.iter().any(|shape| {
                    let egui::Shape::Rect(own) = &shape.shape else {
                        return false;
                    };
                    let is_same = (own.rect.width() - 2.0 * own.rect.height()).abs() < 5.0;
                    is_same && own.rect.width() > 100.0 && frame.contains_rect(own.rect)
                });
                assert!(drawn, "{is_named}");
            }
        }
    }
}
