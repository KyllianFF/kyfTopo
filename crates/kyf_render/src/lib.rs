//! De la scène à l'image, sans fenêtre : un SVG, un PNG, ou les feuilles d'un PDF.
//!
//! La seule police employée est livrée avec le programme : une image est la même sur chaque machine.

mod font;
mod mark;
mod pale;
mod pdf;
mod picture;
mod relation;
mod sheet;
mod svg;

#[cfg(test)]
mod tests;

pub use pdf::{About, pdf};
pub use picture::{Ground, Ink, Picture, Pixels};
pub use sheet::{Blank, Block, Entry, Mark, Paper, Sheet};

use kyf_scene::theme::Theme;
use kyf_scene::{Scene, View};
use resvg::usvg::{self, Options, Resolvers, Tree};
use resvg::{tiny_skia, usvg::Transform};
use std::fmt;
use svg::Look;

/// Nombre maximal de pixels d'un PNG, soit 400 Mo de mémoire.
pub const MAX_PIXELS: u64 = 100_000_000;

/// Pourquoi une image n'a pas été produite.
#[derive(Debug)]
pub enum RenderError {
    /// Un côté est nul, ou l'image a plus de [`MAX_PIXELS`].
    Size,
    /// Le SVG produit ne se relit pas : un défaut du programme.
    Svg(usvg::Error),
    /// L'écriture du PNG a échoué.
    Png(String),
    /// Une police livrée ne se lit pas : un défaut du programme.
    Font,
    /// Un dessin que le PDF ne sait pas encore écrire.
    Unknown,
    /// On a demandé de s'arrêter.
    Stopped,
}

impl RenderError {
    /// Code stable, à traduire par l'interface.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Size => "RND-001",
            Self::Svg(_) => "RND-002",
            Self::Png(_) => "RND-003",
            Self::Stopped => "RND-004",
            Self::Font => "RND-005",
            Self::Unknown => "RND-006",
        }
    }
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let code = self.code();
        match self {
            Self::Size => write!(f, "{code} : image vide ou trop grande"),
            Self::Svg(error) => write!(f, "{code} : dessin illisible ({error})"),
            Self::Png(error) => write!(f, "{code} : écriture impossible ({error})"),
            Self::Stopped => write!(f, "{code} : arrêté"),
            Self::Font => write!(f, "{code} : police illisible"),
            Self::Unknown => write!(f, "{code} : dessin inconnu"),
        }
    }
}

impl std::error::Error for RenderError {}

/// La partie de la scène que montre `view`, en SVG de `size` pixels (largeur, hauteur). La police y est jointe.
pub fn to_svg(scene: &Scene, view: &View, size: (u32, u32), theme: Theme) -> String {
    svg::write(scene, view, size, Look::of(theme, true), &[])
}

/// La même image, en PNG.
///
/// # Errors
/// Une taille refusée ; les autres erreurs seraient un défaut du programme.
pub fn to_png(scene: &Scene, view: &View, size: (u32, u32), theme: Theme) -> Result<Vec<u8>, RenderError> {
    if u64::from(size.0) * u64::from(size.1) > MAX_PIXELS {
        return Err(RenderError::Size);
    }
    let mut pixels = tiny_skia::Pixmap::new(size.0, size.1).ok_or(RenderError::Size)?;
    let resolvers = Resolvers {
        font: &font::Bundled,
        ..Resolvers::default()
    };
    let text = svg::write(scene, view, size, Look::of(theme, false), &[]);
    let tree = Tree::from_str(&text, &Options::default(), &resolvers).map_err(RenderError::Svg)?;
    resvg::render(&tree, Transform::default(), &mut pixels.as_mut());
    pixels
        .encode_png()
        .map_err(|error| RenderError::Png(error.to_string()))
}
