//! La police des noms, livrée avec le programme. Sa licence est à côté, dans `assets/fonts`.
//!
//! Elle est ici parce que la place d'un nom dépend de sa largeur, et que l'écran, les images et le clic
//! doivent s'accorder sur cette place.

use skrifa::instance::{LocationRef, Size};
use skrifa::{FontRef, MetadataProvider};
use std::sync::LazyLock;

/// Le nom de la police dans un SVG.
pub const FAMILY: &str = "Atkinson Hyperlegible Next";
/// Le fichier de la police.
pub static BYTES: &[u8] = include_bytes!("../../../assets/fonts/AtkinsonHyperlegibleNext-SemiBold.ttf");

static FONT: LazyLock<Option<FontRef<'static>>> = LazyLock::new(|| FontRef::new(BYTES).ok());

/// Largeur d'un texte pour une taille de 1.
pub fn width(text: &str) -> f64 {
    let Some(font) = &*FONT else {
        return text.chars().count() as f64 * 0.6;
    };
    let charmap = font.charmap();
    // À une taille de 1, une largeur est une part du cadratin.
    let metrics = font.glyph_metrics(Size::new(1.0), LocationRef::default());
    text.chars()
        .map(|c| {
            let glyph = charmap.map(c).unwrap_or_default();
            f64::from(metrics.advance_width(glyph).unwrap_or(0.6))
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_police_a_les_signes_des_etiquettes() {
        let charmap = FONT.as_ref().unwrap().charmap();
        for sign in "éœÉ’·–—×…«»? \u{2009}".chars() {
            assert!(
                charmap.map(sign).is_some_and(|glyph| glyph.to_u32() > 0),
                "{sign:?}"
            );
        }
    }
}
