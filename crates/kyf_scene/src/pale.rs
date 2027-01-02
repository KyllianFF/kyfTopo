//! Ce que devient, quand le plan suit un VLAN, tout ce où il ne passe pas. L'écran et les images lisent ces mêmes règles.
//!
//! Une couleur pâlie est mêlée à celle du plan : elle reste opaque, et rien ne se voit au travers.

use crate::theme::{Rgb, Theme};
use crate::{Stroke, Token};

/// La part de ses couleurs que garde une icône.
pub const ICON: f64 = 0.35;
/// Entre deux points d'un câble pâli en contraste élevé, en épaisseurs de trait.
const DOTS_APART: f64 = 3.0;

/// La part de sa couleur que garde une relation quand un équipement est choisi et que ce n'est pas le sien.
pub const RELATION: f64 = 0.30;

/// La part de sa couleur que garde un câble. En contraste élevé, il la garde toute : il passe en points.
pub const fn cable(theme: Theme) -> f64 {
    match theme {
        Theme::Light | Theme::Dark => 0.30,
        Theme::Contrast => 1.0,
    }
}

/// La part de sa couleur que garde un nom ou une adresse : il se lit encore.
pub const fn name(theme: Theme) -> f64 {
    match theme {
        Theme::Light => 0.76,
        Theme::Dark | Theme::Contrast => 0.80,
    }
}

/// Cette couleur, mêlée à celle du plan. `kept` : la part qu'elle garde.
pub fn mix(theme: Theme, color: Rgb, kept: f64) -> Rgb {
    let plan = theme.color(Token::Plan);
    std::array::from_fn(|rank| {
        let (plan, color) = (f64::from(plan[rank]), f64::from(color[rank]));
        (plan + (color - plan) * kept).round() as u8
    })
}

/// Le trait d'un câble pâli : en points en contraste élevé, le sien sinon.
pub fn stroke(theme: Theme, stroke: &Stroke) -> Stroke {
    let gap = DOTS_APART * stroke.width;
    // Des bouts ronds sur un plein presque nul : des points.
    let dots = [0.1, gap, 0.1, gap];
    Stroke {
        dash: if theme == Theme::Contrast {
            Some(dots)
        } else {
            stroke.dash
        },
        ..*stroke
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::contrast;

    const THEMES: [Theme; 3] = [Theme::Light, Theme::Dark, Theme::Contrast];

    #[test]
    fn un_nom_pali_se_lit_encore() {
        for theme in THEMES {
            let plan = theme.color(Token::Plan);
            for token in [Token::Text, Token::Second] {
                let pale = mix(theme, theme.color(token), name(theme));
                assert!(contrast(pale, plan) >= 4.5, "{theme:?} {token:?}");
            }
            assert_eq!(mix(theme, [10, 20, 30], 1.0), [10, 20, 30]);
            assert_eq!(mix(theme, [10, 20, 30], 0.0), plan);
        }
    }

    #[test]
    fn un_cable_pali_s_efface_et_passe_en_points_en_contraste_eleve() {
        let own = Stroke {
            token: Token::Fiber,
            width: 2.0,
            dash: None,
        };
        for theme in [Theme::Light, Theme::Dark] {
            assert_eq!(stroke(theme, &own), own);
            let plan = theme.color(Token::Plan);
            for token in Token::CABLES {
                let pale = mix(theme, theme.color(token), cable(theme));
                assert!(contrast(pale, plan) < contrast(theme.color(token), plan) / 1.5);
            }
        }
        let dots = stroke(Theme::Contrast, &own);
        assert!(dots.dash.is_some() && !dots.flat_dashes());
        assert_eq!(cable(Theme::Contrast), 1.0);
    }
}
