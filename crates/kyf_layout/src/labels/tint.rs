//! La couleur d'un VLAN : une teinte du thème, jamais la valeur du fichier.

use kyf_model::Color;
use kyf_scene::Token;

/// Sous cette saturation, une couleur est un gris.
const GRAY: f64 = 0.2;
/// Sous cet écart entre deux de ses composantes, presque noire ou presque blanche, aussi.
const FAINT: u8 = 24;

/// La teinte du thème la plus proche d'une couleur choisie. Le fichier en permet des millions, dont beaucoup se liraient
/// mal sur un des deux fonds : seule sa famille est reprise.
pub fn tint(color: Color) -> Token {
    let Color([red, green, blue]) = color;
    let (most, least) = (red.max(green).max(blue), red.min(green).min(blue));
    let spread = f64::from(most - least);
    let sum = f64::from(most) + f64::from(least);
    let saturation = spread / sum.min(510.0 - sum).max(1.0);
    if most - least < FAINT || saturation < GRAY {
        return Token::VlanGray;
    }
    let side = |a: u8, b: u8| (f64::from(a) - f64::from(b)) / spread * 60.0;
    let hue = if most == red {
        side(green, blue).rem_euclid(360.0)
    } else if most == green {
        side(blue, red) + 120.0
    } else {
        side(red, green) + 240.0
    };
    match hue {
        ..20.0 => Token::VlanRed,
        ..45.0 => Token::VlanOrange,
        ..110.0 => Token::VlanOlive,
        ..185.0 => Token::VlanGreen,
        ..240.0 => Token::VlanBlue,
        ..290.0 => Token::VlanViolet,
        ..345.0 => Token::VlanPlum,
        _ => Token::VlanRed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_couleur_prend_la_teinte_la_plus_proche() {
        for (color, expected) in [
            // Les sept couleurs que kyfRev propose.
            ("#1f62b0", Token::VlanBlue),
            ("#c0392b", Token::VlanRed),
            ("#167a5a", Token::VlanGreen),
            ("#a35a00", Token::VlanOrange),
            ("#6a3fb0", Token::VlanViolet),
            ("#b7950b", Token::VlanOlive),
            ("#4b5563", Token::VlanGray),
            // Des couleurs libres.
            ("#ff0000", Token::VlanRed),
            ("#e6005c", Token::VlanPlum),
            ("#ff0033", Token::VlanRed),
            ("#ff69b4", Token::VlanPlum),
            ("#00ffff", Token::VlanGreen),
            ("#000000", Token::VlanGray),
            ("#ffffff", Token::VlanGray),
            ("#00000a", Token::VlanGray),
            ("#fdfeff", Token::VlanGray),
        ] {
            assert_eq!(tint(Color::parse(color).unwrap()), expected, "{color}");
        }
    }
}
