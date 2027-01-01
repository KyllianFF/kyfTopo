//! Le signe d'un statut dans une image : un disque, puis des traits. Rien qu'un vieux lecteur de SVG ne sache lire.

use crate::svg::{Color, Number, Pair};
use kyf_scene::Token;
use kyf_scene::sign::{Drawn, RING};
use kyf_scene::theme::Theme;
use std::fmt::{self, Write as _};

pub fn write(out: &mut String, drawn: &Drawn, theme: Theme) -> fmt::Result {
    if let Some((center, radius, token)) = drawn.disc {
        for (radius, token) in [(radius + RING, Token::Plan), (radius, token)] {
            writeln!(
                out,
                "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"{}\"/>",
                Number(center.x),
                Number(center.y),
                Number(radius),
                Color(theme.color(token))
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
        Color(theme.color(drawn.token)),
        Number(drawn.width)
    )
}

/// Ce dessin, pâle : chaque couleur est mêlée à celle du plan. Opaque, il cache donc le câble qui passe derrière lui.
pub fn pale(drawing: &str, theme: Theme, kept: f64) -> String {
    let plan = theme.color(Token::Plan);
    let mut parts = drawing.split("=\"#");
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        out.push_str("=\"#");
        let color = part.get(..6).filter(|hex| part[hex.len()..].starts_with('"'));
        let Some(value) = color.and_then(|hex| u32::from_str_radix(hex, 16).ok()) else {
            // Un renvoi, pas une couleur.
            out.push_str(part);
            continue;
        };
        let [_, red, green, blue] = value.to_be_bytes();
        for (own, plan) in [red, green, blue].into_iter().zip(plan) {
            let mixed = f64::from(plan) + (f64::from(own) - f64::from(plan)) * kept;
            // Écrire dans une chaîne n'échoue jamais.
            let _ = write!(out, "{:02x}", mixed.round() as u8);
        }
        out.push_str(&part[6..]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seules_les_couleurs_palissent() {
        let own = r##"<path fill="#000000" stroke="url(#switch-a)"/><use xlink:href="#switch-b"/><stop stop-color="#ffffff"/>"##;
        let pale = pale(own, Theme::Light, 0.35);
        assert_eq!(
            pale,
            r##"<path fill="#a6a6a6" stroke="url(#switch-a)"/><use xlink:href="#switch-b"/><stop stop-color="#ffffff"/>"##
        );
        assert_eq!(super::pale(own, Theme::Dark, 1.0), own);
    }

    /// Tous les dessins du catalogue écrivent leurs couleurs ainsi : aucune n'échappe.
    #[test]
    fn chaque_dessin_du_catalogue_palit_en_entier() {
        for device in kyf_catalog::all() {
            let gone = pale(device.svg, Theme::Light, 0.0);
            let colors = gone.split("=\"#").skip(1).filter_map(|part| part.get(..6));
            assert!(colors.clone().count() > 0, "{}", device.key);
            for color in colors {
                assert_eq!(color, "ffffff", "{}", device.key);
            }
            for name in ["rgb", "hsl", "black", "style", "currentColor"] {
                assert!(!device.svg.contains(name), "{} {name}", device.key);
            }
        }
    }
}
