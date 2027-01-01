//! Le signe d'un statut dans une image : un disque, puis des traits. Rien qu'un vieux lecteur de SVG ne sache lire.

use crate::pale;
use crate::svg::{Color, Number, Pair};
use kyf_scene::Token;
use kyf_scene::pale as kept;
use kyf_scene::sign::{Drawn, RING};
use kyf_scene::theme::Theme;
use std::fmt::{self, Write as _};

/// `is_pale` : hors du VLAN suivi, il pâlit comme un nom, et se lit encore.
pub fn write(out: &mut String, drawn: &Drawn, (theme, is_pale): (Theme, bool)) -> fmt::Result {
    let ink = |token| Color(pale::color(theme, theme.color(token), kept::name(theme), is_pale));
    if let Some((center, radius, token)) = drawn.disc {
        for (radius, token) in [(radius + RING, Token::Plan), (radius, token)] {
            writeln!(
                out,
                "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"{}\"/>",
                Number(center.x),
                Number(center.y),
                Number(radius),
                ink(token)
            )?;
        }
    }
    let mut data = String::new();
    for stroke in &drawn.strokes {
        for (rank, point) in stroke.iter().enumerate() {
            write!(data, "{}{}", if rank == 0 { 'M' } else { 'L' }, Pair(*point))?;
        }
    }
    writeln!(
        out,
        "<path fill=\"none\" stroke=\"{}\" stroke-width=\"{}\" stroke-linecap=\"butt\" stroke-linejoin=\"round\" d=\"{data}\"/>",
        ink(drawn.token),
        Number(drawn.width)
    )
}
