//! Les images de la fenêtre, rendues une fois pour chaque taille.

use eframe::egui::{Color32, ColorImage, Painter, Rect, TextureHandle, TextureOptions, pos2};
use kyf_ui::drawings;
use std::collections::HashMap;

/// Une image.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Picture {
    /// Le signe de kyfTopo.
    Sign,
    /// Un fichier de schéma.
    Schema,
    /// Un équipement du catalogue.
    Device(&'static str),
}

/// Celles déjà rendues. `None` : elle est illisible.
#[derive(Default)]
pub struct Pictures(HashMap<(Picture, u32, bool), Option<TextureHandle>>);

impl Pictures {
    /// Pose une image sur les pixels. `is_gray` : sans ses couleurs.
    pub fn paint(&mut self, painter: &Painter, picture: Picture, place: Rect, is_gray: bool, opacity: f32) {
        let density = painter.pixels_per_point();
        let side = (place.width() * density).round().max(1.0) as u32;
        let texture = self.0.entry((picture, side, is_gray)).or_insert_with(|| {
            let image = match picture {
                Picture::Sign => {
                    drawings::picture(include_str!("../../../../assets/app/kyftopo-256.svg"), side)
                }
                Picture::Schema => drawings::picture(include_str!("../../../../assets/app/schema.svg"), side),
                Picture::Device(kind) => drawings::device(kind, side),
            }?;
            let image = if is_gray { gray(&image) } else { image };
            let name = format!("{picture:?}-{side}-{is_gray}");
            Some(painter.ctx().load_texture(name, image, TextureOptions::LINEAR))
        });
        let Some(texture) = texture else { return };
        let round = |value: f32| (value * density).round() / density;
        let corner = pos2(round(place.left()), round(place.top()));
        let place = Rect::from_min_size(corner, eframe::egui::Vec2::splat(side as f32 / density));
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        painter.image(texture.id(), place, whole, Color32::WHITE.gamma_multiply(opacity));
    }
}

/// La même image, sans couleur, aussi claire à l'œil.
fn gray(image: &ColorImage) -> ColorImage {
    let pixels = image.pixels().iter().map(|pixel| {
        let [red, green, blue, alpha] = pixel.to_array().map(f32::from);
        let light = (0.2126 * red + 0.7152 * green + 0.0722 * blue).round() as u8;
        Color32::from_rgba_premultiplied(light, light, light, alpha as u8)
    });
    ColorImage::new(image.resolution(), pixels.collect())
}
