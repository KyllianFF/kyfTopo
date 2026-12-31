//! Le trait de chaque support : sa couleur, son épaisseur et ses tirets. Deux supports d'une même couleur ont des tirets
//! différents, sauf radio et cellulaire, console et USB, cuivre et support personnalisé.

use kyf_model::{LineStyle, Link, Medium};
use kyf_scene::{Dash, Stroke, Token};

const fn even(full: f64, gap: f64) -> Dash {
    [full, gap, full, gap]
}

/// Le trait d'un câble : celui de son support, sauf les tirets choisis pour lui.
pub fn of(link: &Link) -> Stroke {
    let own = medium_stroke(Some(link.medium));
    let dash = match link.style {
        Some(LineStyle::Dashed) => Some(even(8.0, 5.0)),
        Some(LineStyle::Dotted) => Some(even(1.0, 5.0)),
        None => own.dash,
    };
    Stroke { dash, ..own }
}

/// Le trait d'un support ; `None` : celui du câble « Automatique », dont les ports décideront.
pub fn medium_stroke(medium: Option<Medium>) -> Stroke {
    let Some(medium) = medium else {
        return Stroke {
            token: Token::Copper,
            width: 2.0,
            dash: Some(even(3.0, 3.0)),
        };
    };
    let (token, width, dash) = match medium {
        Medium::Copper | Medium::Custom => (Token::Copper, 2.0, None),
        Medium::SingleModeFiber => (Token::Fiber, 3.5, None),
        Medium::MultiModeFiber => (Token::Fiber, 3.5, Some(even(14.0, 3.0))),
        Medium::Dac => (Token::Direct, 3.0, None),
        // Un écart avec kyfRev, qui le dessine comme le DAC. Le vide est assez large pour se voir à tous les zooms.
        Medium::Aoc => (Token::Direct, 3.0, Some(even(8.0, 7.0))),
        Medium::FibreChannel => (Token::FibreChannel, 3.5, Some([2.0, 2.0, 10.0, 2.0])),
        Medium::Radio | Medium::Cellular => (Token::Radio, 2.0, Some(even(1.0, 6.0))),
        Medium::Virtual => (Token::Virtual, 2.0, Some(even(6.0, 4.0))),
        Medium::Wan => (Token::Wan, 2.5, Some(even(12.0, 6.0))),
        Medium::HighAvailability => (Token::HighAvailability, 3.0, Some([16.0, 4.0, 3.0, 4.0])),
        Medium::Console | Medium::Usb => (Token::Console, 1.5, Some(even(3.0, 3.0))),
    };
    Stroke { token, width, dash }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Les bouts ronds dépassent d'une demi-épaisseur de chaque côté : un vide plus court que le trait disparaîtrait.
    #[test]
    fn les_vides_serres_ont_des_bouts_droits() {
        let flat = |width, dash| {
            Stroke {
                token: Token::Fiber,
                width,
                dash,
            }
            .flat_dashes()
        };
        assert!(flat(3.5, Some(even(14.0, 3.0))));
        assert!(flat(3.5, Some([2.0, 2.0, 10.0, 2.0])));
        assert!(!flat(2.5, Some(even(12.0, 6.0))));
        assert!(!flat(3.5, None));
    }
}
