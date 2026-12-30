//! Les polices du plan, livrées avec le programme. Leurs licences sont à côté, dans `assets/fonts`.
//!
//! Elles sont ici parce que la place d'un texte dépend de sa largeur, et que l'écran, les images et le clic doivent
//! s'accorder sur cette place.

use skrifa::instance::{LocationRef, Size};
use skrifa::{FontRef, MetadataProvider};
use std::sync::LazyLock;

/// Une des polices du plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Face {
    /// Texte appuyé : les noms.
    Strong,
    /// Texte courant.
    Regular,
    /// Chasse fixe : les adresses.
    Mono,
}

impl Face {
    /// Toutes.
    pub const ALL: [Self; 3] = [Self::Strong, Self::Regular, Self::Mono];

    /// Son nom dans un SVG.
    pub const fn family(self) -> &'static str {
        match self {
            Self::Strong | Self::Regular => "Atkinson Hyperlegible Next",
            Self::Mono => "Atkinson Hyperlegible Mono",
        }
    }

    /// Sa graisse dans un SVG.
    pub const fn weight(self) -> u16 {
        match self {
            Self::Strong => 600,
            Self::Regular | Self::Mono => 400,
        }
    }

    /// Son fichier.
    pub const fn bytes(self) -> &'static [u8] {
        match self {
            Self::Strong => include_bytes!("../../../assets/fonts/AtkinsonHyperlegibleNext-SemiBold.ttf"),
            Self::Regular => include_bytes!("../../../assets/fonts/AtkinsonHyperlegibleNext-Regular.ttf"),
            Self::Mono => include_bytes!("../../../assets/fonts/AtkinsonHyperlegibleMono-Regular.ttf"),
        }
    }
}

/// Largeur d'une lettre qu'aucune police ne donne, pour une taille de 1.
const UNKNOWN: f64 = 0.6;

/// Une police lue, et la largeur de ses lettres les plus courantes : un grand schéma en mesure des dizaines de milliers.
struct Measure {
    font: Option<FontRef<'static>>,
    ascii: [f64; 128],
}

impl Measure {
    fn new(face: Face) -> Self {
        let font = FontRef::new(face.bytes()).ok();
        let ascii = std::array::from_fn(|code| advance(font.as_ref(), char::from(code as u8)));
        Self { font, ascii }
    }
}

static MEASURES: LazyLock<[Measure; 3]> = LazyLock::new(|| Face::ALL.map(Measure::new));

fn advance(font: Option<&FontRef<'static>>, letter: char) -> f64 {
    let Some(font) = font else {
        return UNKNOWN;
    };
    let glyph = font.charmap().map(letter).unwrap_or_default();
    // À une taille de 1, une largeur est une part du cadratin.
    let metrics = font.glyph_metrics(Size::new(1.0), LocationRef::default());
    metrics.advance_width(glyph).map_or(UNKNOWN, f64::from)
}

/// Largeur d'une lettre pour une taille de 1.
pub fn letter(face: Face, letter: char) -> f64 {
    let measure = &MEASURES[face as usize];
    match measure.ascii.get(letter as usize) {
        Some(width) => *width,
        None => advance(measure.font.as_ref(), letter),
    }
}

/// Largeur d'un texte pour une taille de 1.
pub fn width(face: Face, text: &str) -> f64 {
    text.chars().map(|one| letter(face, one)).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_police_a_les_signes_des_etiquettes() {
        for face in Face::ALL {
            let font = FontRef::new(face.bytes()).unwrap();
            for sign in "éœÉ’·–—×…«»? \u{2009}".chars() {
                assert!(
                    font.charmap().map(sign).is_some_and(|glyph| glyph.to_u32() > 0),
                    "{face:?} {sign:?}"
                );
            }
        }
    }
}
