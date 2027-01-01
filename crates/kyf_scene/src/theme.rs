//! La valeur de chaque couleur, selon le thème. L'écran et les images lisent cette table.

use crate::Token;

/// Part de sa couleur dans le fond d'une étiquette.
const TINT: f64 = 0.2;
/// Part de sa couleur dans le fond d'une zone.
pub const WASH: f64 = 0.07;
/// Part de sa couleur dans le titre d'une zone ; le reste est celle du texte.
const TITLE: f64 = 0.75;

/// Une couleur opaque : rouge, vert, bleu.
pub type Rgb = [u8; 3];

/// L'apparence du plan.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Theme {
    /// Fond blanc.
    #[default]
    Light,
    /// Fond gris foncé.
    Dark,
    /// Fond noir, textes et traits blancs : pour qui a choisi un thème à contraste élevé dans Windows.
    Contrast,
}

impl Theme {
    /// La valeur d'une couleur nommée.
    pub const fn color(self, token: Token) -> Rgb {
        let (light, dark) = match token {
            Token::Plan => (0xff_ff_ff, 0x23_23_23),
            Token::Surface => (0xf0_f0_f0, 0x30_30_30),
            Token::Border => (0x6b_6b_6b, 0xa3_a3_a3),
            Token::Notice => (0xf0_e2_cc, 0x44_35_22),
            Token::Grid => (0xf2_f2_f2, 0x2a_2a_2a),
            Token::Text => (0x1a_1a_1a, 0xf0_f0_f0),
            Token::Second | Token::Copper | Token::Radio | Token::Console | Token::VlanGray => {
                (0x49_49_49, 0xc6_c6_c6)
            }
            Token::Fiber => (0xb0_6a_00, 0xd9_9a_2b),
            Token::Direct | Token::VlanBlue => (0x1f_5f_c4, 0x82_b1_ff),
            Token::FibreChannel | Token::VlanRed => (0xc4_55_3a, 0xe8_8a_72),
            Token::Virtual | Token::VlanGreen => (0x1b_73_50, 0x6f_ce_9b),
            Token::Wan | Token::VlanOlive => (0x4f_7a_2e, 0x8f_bf_60),
            Token::HighAvailability | Token::VlanPlum => (0x8b_5d_8f, 0xc7_9a_cb),
            Token::Selection => (0xc9_0f_78, 0xf4_37_89),
            Token::Warning => (0x8a_4b_00, 0xf0_ab_55),
            Token::Alert => (0xa5_30_1e, 0xf5_a0_90),
            Token::VlanViolet => (0x6d_3f_d0, 0xb7_9c_f5),
            Token::VlanOrange => (0x9a_52_00, 0xf0_ab_55),
        };
        let value: u32 = match self {
            Self::Light => light,
            Self::Dark => dark,
            Self::Contrast => match token {
                // Le quadrillage ne se voit pas.
                Token::Plan | Token::Grid | Token::Surface | Token::Notice => 0x00_00_00,
                Token::Selection => 0xff_7a_d1,
                Token::Warning => 0xff_e0_66,
                Token::Alert => 0xff_a8_a0,
                Token::Text
                | Token::Border
                | Token::Second
                | Token::Copper
                | Token::Radio
                | Token::Console
                | Token::VlanGray => 0xff_ff_ff,
                _ => dark,
            },
        };
        let [_, red, green, blue] = value.to_be_bytes();
        [red, green, blue]
    }

    /// Le fond d'une étiquette de cette couleur : une teinte légère, mêlée à celle du plan. Le texte y garde son contraste. En
    /// contraste élevé, celle du plan.
    pub fn tint(self, token: Token) -> Rgb {
        let (plan, color) = (self.color(Token::Plan), self.color(token));
        if self == Self::Contrast {
            return plan;
        }
        mix(plan, color, TINT)
    }

    /// Ce que voit l'œil là où ces zones se recouvrent, de la plus grande à la plus petite. En contraste élevé, elles n'ont pas de fond.
    pub fn washed(self, tokens: &[Token]) -> Rgb {
        let plan = self.color(Token::Plan);
        if self == Self::Contrast {
            return plan;
        }
        let over = |back, token: &Token| mix(back, self.color(*token), WASH);
        tokens.iter().fold(plan, over)
    }

    /// Le titre d'une zone de cette couleur. En contraste élevé, celle du texte.
    pub fn title(self, token: Token) -> Rgb {
        let text = self.color(Token::Text);
        if self == Self::Contrast {
            return text;
        }
        mix(text, self.color(token), TITLE)
    }
}

/// `from`, avec cette part de `to`.
fn mix(from: Rgb, to: Rgb, share: f64) -> Rgb {
    std::array::from_fn(|rank| {
        let (from, to) = (f64::from(from[rank]), f64::from(to[rank]));
        (from + (to - from) * share).round() as u8
    })
}

/// Le contraste entre deux couleurs, de 1 à 21 (calcul du WCAG 2).
pub fn contrast(a: Rgb, b: Rgb) -> f64 {
    let luminance = |color: Rgb| {
        let [red, green, blue] = color.map(|channel| {
            let value = f64::from(channel) / 255.0;
            if value <= 0.040_45 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * red + 0.7152 * green + 0.0722 * blue
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_contraste_va_de_un_a_vingt_et_un() {
        assert!((contrast([0; 3], [255; 3]) - 21.0).abs() < 1e-9);
        assert!((contrast([90, 10, 200], [90, 10, 200]) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn tout_se_distingue_du_plan_dans_chaque_theme() {
        for theme in [Theme::Light, Theme::Dark, Theme::Contrast] {
            let plan = theme.color(Token::Plan);
            for token in [Token::Text, Token::Second] {
                assert!(contrast(theme.color(token), plan) >= 7.0, "{theme:?} {token:?}");
            }
            for token in Token::CABLES.into_iter().chain(Token::VLANS).chain([
                Token::Selection,
                Token::Warning,
                Token::Alert,
            ]) {
                assert!(contrast(theme.color(token), plan) >= 3.0, "{theme:?} {token:?}");
            }
            for (ground, line) in [
                (Token::Surface, Token::Border),
                (Token::Notice, Token::Warning),
                (Token::Plan, Token::Second),
            ] {
                let [ground, line] = [ground, line].map(|token| theme.color(token));
                assert!(contrast(theme.color(Token::Text), ground) >= 7.0, "{theme:?}");
                assert!(contrast(line, ground) >= 3.0, "{theme:?}");
                assert!(contrast(line, plan) >= 3.0, "{theme:?}");
            }
            for token in Token::VLANS {
                let back = theme.tint(token);
                let ink = theme.color(Token::Text);
                assert!(contrast(ink, back) >= 7.0, "{theme:?} {token:?}");
                assert_eq!(back == plan, theme == Theme::Contrast, "{theme:?} {token:?}");
                // Le titre d'une zone, même dans deux autres.
                for tokens in [&[][..], &[token], &[token, token, token]] {
                    let back = theme.washed(tokens);
                    assert!(contrast(theme.title(token), back) >= 4.5, "{theme:?} {token:?}");
                }
            }
        }
    }
}
