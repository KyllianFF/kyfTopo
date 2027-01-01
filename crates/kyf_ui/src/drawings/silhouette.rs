//! La silhouette d'un dessin, élargie en rond et sans flou.
//!
//! Un disque est posé en chaque point du bord. Le bord est retrouvé entre les pixels, d'après leur transparence : un
//! filet d'un pixel garde la même épaisseur tout autour.

use super::draw;
use eframe::egui::{Color32, ColorImage};
use resvg::usvg;

/// Pixels vides laissés au-delà du plus grand rayon.
const ROOM: f32 = 1.0;
/// Ce dont un dessin peut dépasser de son carré, en part de celui-ci : le trait du switch le fait.
const OVERFLOW: f32 = 1.0 / 64.0;
/// Demi-longueur du bord suivi dans chaque pixel : sans elle, des disques posés de pixel en pixel feraient des bosses.
const HALF_EDGE: f32 = 0.45;

/// Deux formes blanches, l'une au-dessus de l'autre : le dessin de `side` pixels, élargi de chacun des deux rayons.
pub fn widen(tree: &usvg::Tree, side: u32, radii: [f32; 2]) -> Option<ColorImage> {
    let most = radii[0].max(radii[1]);
    let margin = (most + ROOM + side as f32 * OVERFLOW).ceil() as u32;
    let drawing = draw(tree, side, margin)?;
    let width = drawing.width() as usize;
    let alpha: Vec<f32> = drawing
        .pixels()
        .iter()
        .map(|pixel| f32::from(pixel.alpha()) / 255.0)
        .collect();
    let distances = distances(&alpha, width, most + ROOM);
    let pixels = radii
        .iter()
        .flat_map(|radius| {
            alpha.iter().zip(&distances).map(move |(alpha, distance)| {
                let cover = (radius + 0.5 - distance).clamp(0.0, 1.0).max(*alpha);
                Color32::from_white_alpha((cover * 255.0).round() as u8)
            })
        })
        .collect();
    Some(ColorImage::new([width, 2 * width], pixels))
}

/// La distance de chaque pixel au bord de la forme, exacte jusqu'à `reach` et infinie au-delà. `width` : largeur de
/// l'image, qui est carrée.
fn distances(alpha: &[f32], width: usize, reach: f32) -> Vec<f32> {
    let mut distances = vec![f32::INFINITY; alpha.len()];
    let at = |x: usize, y: usize| alpha.get(y * width + x).copied().unwrap_or_default();
    let steps = reach.ceil() as usize + 1;
    // Le tour de l'image est vide : le bord n'y passe pas.
    for y in 1..width.saturating_sub(1) {
        for x in 1..width.saturating_sub(1) {
            let own = at(x, y);
            let empty = |x, y| at(x, y) == 0.0;
            let edge = empty(x - 1, y) || empty(x + 1, y) || empty(x, y - 1) || empty(x, y + 1);
            if own == 0.0 || !(edge || own < 1.0) {
                continue;
            }
            // Vers où la forme s'arrête.
            let row = |y| at(x - 1, y) + 2.0 * at(x, y) + at(x + 1, y);
            let column = |x| at(x, y - 1) + 2.0 * at(x, y) + at(x, y + 1);
            let (out_x, out_y) = (column(x - 1) - column(x + 1), row(y - 1) - row(y + 1));
            let length = out_x.hypot(out_y);
            // Un trait plus fin qu'un pixel n'a pas de côté : son bord est un point.
            let (out_x, out_y, half) = if length > 0.0 {
                (out_x / length, out_y / length, HALF_EDGE)
            } else {
                (0.0, 0.0, 0.0)
            };
            for near_y in y.saturating_sub(steps)..(y + steps + 1).min(width) {
                for near_x in x.saturating_sub(steps)..(x + steps + 1).min(width) {
                    let (from_x, from_y) = (near_x as f32 - x as f32, near_y as f32 - y as f32);
                    // Dans les axes du bord : en travers, puis le long.
                    let across = from_x * out_x + from_y * out_y - (own - 0.5);
                    let along = (from_y * out_x - from_x * out_y).abs() - half;
                    let distance = if half > 0.0 {
                        across.hypot(along.max(0.0))
                    } else {
                        from_x.hypot(from_y)
                    };
                    if let Some(nearest) = distances.get_mut(near_y * width + near_x) {
                        *nearest = nearest.min(distance);
                    }
                }
            }
        }
    }
    distances
}

#[cfg(test)]
mod tests {
    use super::*;
    use kyf_catalog as catalog;

    /// Les rayons du voisin, du survol et du choix, sur un écran ordinaire puis sur un écran dense.
    const RADII: [[f32; 2]; 6] = [
        [1.0, 2.0],
        [1.0, 2.5],
        [1.0, 3.25],
        [1.5, 3.0],
        [2.0, 5.0],
        [2.0, 6.5],
    ];

    fn tree(svg: &str) -> usvg::Tree {
        usvg::Tree::from_str(svg, &usvg::Options::default(), &usvg::Resolvers::default()).unwrap()
    }

    #[test]
    fn aucune_silhouette_n_est_coupee() {
        for device in catalog::all() {
            let tree = tree(device.svg);
            for side in [16, 21, 64, 200] {
                for radii in RADII {
                    let image = widen(&tree, side, radii).unwrap();
                    let [width, height] = image.resolution();
                    assert_eq!(height, 2 * width);
                    let alpha = |x: usize, y: usize| image.pixels()[y * width + x].a();
                    for place in 0..width {
                        for top in [0, width] {
                            let around = [
                                alpha(place, top),
                                alpha(place, top + width - 1),
                                alpha(0, top + place),
                                alpha(width - 1, top + place),
                            ];
                            assert_eq!(around, [0; 4], "{} à {side}, {radii:?}", device.key);
                        }
                    }
                    // Le dessin est dans le filet, et le filet dans le liseré.
                    let margin = (width - side as usize) / 2;
                    let drawing = draw(&tree, side, margin as u32).unwrap();
                    for (rank, pixel) in drawing.pixels().iter().enumerate() {
                        let (inner, outer) =
                            (image.pixels()[rank].a(), image.pixels()[rank + width * width].a());
                        assert!(pixel.alpha() <= inner && inner <= outer, "{}", device.key);
                    }
                }
            }
        }
    }

    /// Un disque élargi reste un disque : même épaisseur dans tous les sens, sans creux ni bosse.
    #[test]
    fn le_lisere_a_la_meme_epaisseur_tout_autour() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><circle cx="32.3" cy="31.8" r="20" fill="#000"/></svg>"##;
        for radii in RADII {
            let image = widen(&tree(svg), 64, radii).unwrap();
            let width = image.resolution()[0];
            let margin = (width as f32 - 64.0) / 2.0;
            for (rank, radius) in radii.into_iter().enumerate() {
                for y in 0..width {
                    for x in 0..width {
                        let from = (x as f32 + 0.5 - margin - 32.3).hypot(y as f32 + 0.5 - margin - 31.8);
                        let wanted = (20.0 + radius + 0.5 - from).clamp(0.0, 1.0);
                        let found = f32::from(image.pixels()[(rank * width + y) * width + x].a()) / 255.0;
                        assert!(
                            (found - wanted).abs() < 0.25,
                            "{radius} en {x}, {y} : {found} pour {wanted}"
                        );
                    }
                }
            }
        }
    }
}
