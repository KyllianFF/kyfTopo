//! Le signe du statut d'un équipement, sur le plan, dans les images, dans la légende et dans les listes : le même partout. Sa forme le
//! dit, jamais sa couleur seule. « En service » n'en a pas.

use crate::label::{GAP, TEXT_SIZE, text_size};
use crate::theme::Theme;
use crate::{NAMES_FROM, Point, Rect, Token, View};
use std::f64::consts::FRAC_PI_2;

/// Largeur d'un équipement de taille normale, sur laquelle les mesures qui suivent sont prises.
const WIDTH: f64 = 56.0;
/// Du centre de l'équipement à celui de la pastille : une part suit le zoom, l'autre non.
const BADGE: (f64, f64) = (21.0, 3.0);
/// Diamètre de la pastille, de près puis de loin.
const SIZES: (f64, f64) = (18.0, 15.0);
/// En dessous de ce zoom, elle est vue de loin.
const NEAR: f64 = 0.55;
/// Ce qu'elle laisse autour de son dessin, de chaque côté.
const INSIDE: f64 = 3.0;
/// Le filet de la couleur du plan autour d'elle.
pub const RING: f64 = 1.5;
/// Ce que le cadre en tirets laisse à côté de l'équipement, puis au-dessus et au-dessous.
const AWAY: (f64, f64) = (6.0, 5.0);
/// Le trait du cadre et le rayon de ses coins.
const FRAME: (f64, f64) = (1.5, 3.0);
/// Un tiret et son vide : sur le plan, puis dans une liste.
const DASHES: [(f64, f64); 2] = [(4.0, 3.0), (3.0, 2.2)];
/// Côté du cadre d'une liste, pour un signe de 18.
const SMALL: f64 = 14.0;
/// Épaisseur du dessin d'une pastille.
const INK: f64 = 1.3;
/// Ce que les noms laissent à droite du centre pour la pastille, et au-dessus de l'équipement.
const ROOM: (f64, f64) = (33.0, 14.0);

/// La clé, dans un carré de 24 : celle de Lucide, aplatie.
const WRENCH: [(f64, f64); 34] = [
    (14.70, 6.30),
    (14.49, 6.62),
    (14.41, 7.00),
    (14.49, 7.38),
    (14.70, 7.70),
    (16.30, 9.30),
    (16.62, 9.51),
    (17.00, 9.59),
    (17.38, 9.51),
    (17.70, 9.30),
    (21.47, 5.53),
    (22.00, 7.87),
    (21.57, 10.24),
    (20.25, 12.25),
    (18.24, 13.57),
    (15.87, 14.00),
    (13.53, 13.47),
    (6.62, 20.38),
    (5.82, 20.88),
    (4.88, 20.99),
    (3.99, 20.68),
    (3.32, 20.01),
    (3.01, 19.12),
    (3.12, 18.18),
    (3.62, 17.38),
    (10.53, 10.47),
    (10.00, 8.13),
    (10.43, 5.76),
    (11.75, 3.75),
    (13.76, 2.43),
    (16.13, 2.00),
    (18.47, 2.53),
    (14.71, 6.29),
    (14.49, 6.62),
];
/// Les deux traits de la croix.
const CROSS: [[(f64, f64); 2]; 2] = [[(6.0, 6.0), (18.0, 18.0)], [(18.0, 6.0), (6.0, 18.0)]];

/// Un statut qui se voit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sign {
    /// Pas encore là : un cadre en tirets.
    Planned,
    /// En travaux : une pastille et sa clé.
    Maintenance,
    /// Arrêté : une pastille et sa croix, sur un dessin pâle.
    Down,
}

/// Le signe d'un équipement, et ce que son dessin occupe dans le plan.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    /// Son signe.
    pub sign: Sign,
    /// Ce qu'occupe son dessin.
    pub body: Rect,
}

/// Un signe prêt à se peindre, en pixels d'écran : son disque d'abord, ses traits ensuite.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    /// Centre, rayon et couleur du disque d'une pastille. Autour, un filet de [`RING`] de la couleur du plan.
    pub disc: Option<(Point, f64, Token)>,
    /// Des traits ouverts, à bouts droits.
    pub strokes: Vec<Vec<Point>>,
    /// Leur couleur.
    pub token: Token,
    /// Leur épaisseur.
    pub width: f64,
}

impl Drawn {
    /// La place qu'il prend.
    pub fn bounds(&self) -> Option<Rect> {
        let disc = self
            .disc
            .map(|(center, radius, _)| Rect::square(center, 2.0 * (radius + RING)));
        let points = self.strokes.iter().flatten();
        let points = points.map(|point| Rect::square(*point, self.width));
        disc.into_iter().chain(points).reduce(|all, one| all.union(&one))
    }
}

impl Sign {
    /// Tous, dans l'ordre des listes.
    pub const ALL: [Self; 3] = [Self::Planned, Self::Maintenance, Self::Down];

    /// Le signe seul, pour une liste ou la légende.
    pub fn alone(self, center: Point, side: f64) -> Drawn {
        let scale = side / SIZES.0;
        match self {
            Self::Planned => {
                let (dash, gap) = DASHES[1];
                let place = Rect::square(center, SMALL * scale);
                frame(&place, 2.0 * scale, (dash * scale, gap * scale), FRAME.0 * scale)
            }
            Self::Maintenance | Self::Down => self.badge(center, side),
        }
    }

    fn badge(self, center: Point, size: f64) -> Drawn {
        let scale = (size - 2.0 * INSIDE) / 24.0;
        let at =
            |(x, y): &(f64, f64)| Point::new(center.x + (x - 12.0) * scale, center.y + (y - 12.0) * scale);
        let (token, strokes) = match self {
            Self::Down => (
                Token::Alert,
                CROSS.iter().map(|line| line.iter().map(at).collect()).collect(),
            ),
            _ => (Token::Warning, vec![WRENCH.iter().map(at).collect()]),
        };
        Drawn {
            disc: Some((center, size / 2.0, token)),
            strokes,
            token: Token::Plan,
            width: INK * size / SIZES.0,
        }
    }
}

/// Ce qu'un signe dépasse de son équipement, au plus, à tous les zooms, en pixels d'écran.
pub const REACH: f64 = 32.0;

impl Mark {
    /// La place que les noms laissent à ce signe, autour de l'équipement posé dans `rect`. Une pastille ne compte qu'à droite : au-dessus,
    /// voir [`Self::above`].
    pub fn room(&self, rect: &Rect) -> Rect {
        let body = self.body;
        if self.sign == Sign::Planned {
            return self.frame(rect);
        }
        Rect {
            max: Point::new(body.max.x.max(right(rect)), body.max.y),
            ..body
        }
    }

    /// Ce qu'une pastille prend au-dessus de l'équipement.
    pub fn above(&self) -> f64 {
        if self.sign == Sign::Planned { 0.0 } else { ROOM.1 }
    }

    fn frame(&self, rect: &Rect) -> Rect {
        Rect {
            min: Point::new(rect.min.x - AWAY.0, self.body.min.y - AWAY.1),
            max: Point::new(rect.max.x + AWAY.0, self.body.max.y + AWAY.1),
        }
    }
}

impl View {
    /// Le signe d'un équipement posé dans `rect`. `None` de trop loin : il n'y a plus de noms non plus.
    pub fn mark(&self, mark: &Mark, rect: &Rect) -> Option<Drawn> {
        if self.zoom < NAMES_FROM {
            return None;
        }
        // De près, il grandit comme les textes.
        let more = text_size(TEXT_SIZE, self.zoom) / TEXT_SIZE;
        if mark.sign == Sign::Planned {
            let place = self.rect_to_screen(&mark.frame(rect));
            let (dash, gap) = DASHES[0];
            return Some(frame(
                &place,
                FRAME.1 * more,
                (dash * more, gap * more),
                FRAME.0 * more,
            ));
        }
        let center = self.to_screen(rect.center());
        let top = self.to_screen(mark.body.min).y;
        let (along, apart) = BADGE;
        let x = center.x + along * rect.width() / WIDTH * self.zoom + apart * more;
        let size = if self.zoom < NEAR { SIZES.1 } else { SIZES.0 * more };
        // De loin, elle se resserre contre l'équipement : un nom commence juste à côté.
        let room = self.to_screen(Point::new(right(rect), 0.0)).x + GAP;
        let x = x.min(room - size / 2.0 - RING);
        Some(mark.sign.badge(Point::new(x, top), size))
    }

    /// Ce qu'un équipement garde de ses couleurs à ce zoom : hors service, il est pâle, mais encore lisible sur un fond sombre.
    pub fn kept(&self, sign: Option<Sign>, theme: Theme) -> f64 {
        match (sign, theme) {
            (Some(Sign::Down), _) if self.zoom < NAMES_FROM => 1.0,
            (Some(Sign::Down), Theme::Light) => 0.35,
            (Some(Sign::Down), _) => 0.55,
            _ => 1.0,
        }
    }
}

/// Jusqu'où une pastille peut aller à droite, avant le vide qui précède un nom.
fn right(rect: &Rect) -> f64 {
    rect.center().x + ROOM.0 * (rect.width() / WIDTH).max(1.0)
}

/// Un cadre en tirets à coins ronds. Ses tirets se répètent un nombre entier de fois : aucun n'est coupé là où le tour se referme.
fn frame(place: &Rect, radius: f64, (dash, gap): (f64, f64), width: f64) -> Drawn {
    let radius = radius.min(place.width() / 2.0).min(place.height() / 2.0);
    let corners = [
        (place.max.x - radius, place.min.y + radius, -FRAC_PI_2),
        (place.max.x - radius, place.max.y - radius, 0.0),
        (place.min.x + radius, place.max.y - radius, FRAC_PI_2),
        (place.min.x + radius, place.min.y + radius, 2.0 * FRAC_PI_2),
    ];
    let mut around: Vec<Point> = corners
        .into_iter()
        .flat_map(|(x, y, from)| {
            (0..=3).map(move |part| {
                let (sin, cos) = (from + FRAC_PI_2 * f64::from(part) / 3.0).sin_cos();
                Point::new(x + radius * cos, y + radius * sin)
            })
        })
        .collect();
    around.extend(around.first().copied());
    let length = |a: &Point, b: &Point| (b.x - a.x).hypot(b.y - a.y);
    let whole: f64 = around.windows(2).map(|ends| length(&ends[0], &ends[1])).sum();
    let count = (whole / (dash + gap)).round().max(1.0);
    let period = whole / count;
    let full = period * dash / (dash + gap);
    let mut strokes: Vec<Vec<Point>> = Vec::new();
    // Ce qui reste du plein ou du vide en cours.
    let (mut is_full, mut left) = (false, 0.0);
    for ends in around.windows(2) {
        let (a, b, side) = (ends[0], ends[1], length(&ends[0], &ends[1]));
        let at = |along: f64| {
            let share = if side > 0.0 { along / side } else { 0.0 };
            Point::new(a.x + (b.x - a.x) * share, a.y + (b.y - a.y) * share)
        };
        let mut along = 0.0;
        loop {
            if left <= 1e-9 {
                is_full = !is_full;
                left = if is_full { full } else { period - full };
                if is_full {
                    // Le dernier tour tombe juste au départ : rien à y commencer.
                    if strokes.len() as f64 >= count {
                        break;
                    }
                    strokes.push(vec![at(along)]);
                }
            }
            let step = left.min(side - along);
            along += step;
            left -= step;
            if let Some(stroke) = strokes.last_mut().filter(|_| is_full) {
                stroke.push(at(along));
            }
            if side - along <= 1e-9 {
                break;
            }
        }
    }
    Drawn {
        disc: None,
        strokes,
        token: Token::Text,
        width,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect() -> Rect {
        Rect::square(Point::new(100.0, 50.0), 56.0)
    }

    fn mark(sign: Sign) -> Mark {
        Mark {
            sign,
            body: Rect::from_points(Point::new(74.0, 30.0), Point::new(126.0, 70.0)),
        }
    }

    fn view(zoom: f64) -> View {
        View {
            zoom,
            origin: Point::new(-20.0, -30.0),
        }
    }

    #[test]
    fn les_signes_ont_les_mesures_de_la_planche() {
        let drawn = view(1.0).mark(&mark(Sign::Maintenance), &rect()).unwrap();
        assert_eq!(drawn.disc, Some((Point::new(144.0, 60.0), 9.0, Token::Warning)));
        let far = view(0.5).mark(&mark(Sign::Down), &rect()).unwrap();
        let (center, radius, token) = far.disc.unwrap();
        assert_eq!(
            (center.x, center.y, radius, token),
            (73.5, 30.0, 7.5, Token::Alert)
        );
        let drawn = view(1.0).mark(&mark(Sign::Planned), &rect()).unwrap();
        let place = drawn.bounds().unwrap().expand(-FRAME.0 / 2.0);
        for (own, wanted) in [
            (place.min.x, 120.0 - 34.0),
            (place.max.x, 120.0 + 34.0),
            (place.min.y, 80.0 - 25.0),
            (place.max.y, 80.0 + 25.0),
        ] {
            assert!((own - wanted).abs() < 1e-6, "{own} {wanted}");
        }
        assert_eq!((drawn.width, drawn.token, drawn.disc), (1.5, Token::Text, None));
    }

    /// Chaque tiret a la même longueur, à un dixième près, tout autour.
    #[test]
    fn les_tirets_font_tout_le_tour() {
        for zoom in [0.34, 0.6, 1.0, 1.7, 4.0] {
            let drawn = view(zoom).mark(&mark(Sign::Planned), &rect()).unwrap();
            let long = |stroke: &Vec<Point>| -> f64 {
                stroke
                    .windows(2)
                    .map(|ends| (ends[1].x - ends[0].x).hypot(ends[1].y - ends[0].y))
                    .sum()
            };
            let all: Vec<f64> = drawn.strokes.iter().map(long).collect();
            assert!(all.len() > 8, "{zoom}");
            for one in &all {
                assert!((one - all[0]).abs() < 1e-6, "{zoom} {all:?}");
                assert!(
                    (one / (4.0 * drawn.width / 1.5) - 1.0).abs() < 0.1,
                    "{zoom} {one}"
                );
            }
        }
    }

    #[test]
    fn de_trop_loin_aucun_signe_et_rien_n_est_pale() {
        for sign in Sign::ALL {
            let own = mark(sign);
            assert_eq!(view(0.33).mark(&own, &rect()), None);
            assert!(view(0.34).mark(&own, &rect()).is_some());
            assert_eq!(view(0.33).kept(Some(own.sign), Theme::Light), 1.0);
            let kept = |theme| view(1.0).kept(Some(own.sign), theme);
            let all = [Theme::Light, Theme::Dark, Theme::Contrast].map(kept);
            let wanted = if sign == Sign::Down {
                [0.35, 0.55, 0.55]
            } else {
                [1.0; 3]
            };
            assert_eq!(all, wanted);
        }
    }

    #[test]
    fn un_signe_tient_dans_sa_place() {
        for sign in Sign::ALL {
            for side in [14.0, 18.0, 30.0] {
                let drawn = sign.alone(Point::new(9.0, 9.0), side);
                let place = drawn.bounds().unwrap();
                assert!(Rect::square(Point::new(9.0, 9.0), side + 2.0 * RING).contains(place.min));
                assert!(Rect::square(Point::new(9.0, 9.0), side + 2.0 * RING).contains(place.max));
            }
        }
    }
}
