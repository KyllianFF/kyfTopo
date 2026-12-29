//! De petits calculs qui suivent à la lettre ceux de kyfRev : un arrondi différent déplacerait un câble d'un pixel.

use kyf_scene::Point;
use std::cmp::Ordering;

/// Arrondit à l'entier. Un demi va vers le haut, même négatif : −2,5 donne −2.
pub fn round(value: f64) -> f64 {
    let floor = value.floor();
    if value - floor >= 0.5 { floor + 1.0 } else { floor }
}

/// Le signe : −1, 0 ou 1.
pub fn sign(value: f64) -> f64 {
    if value > 0.0 {
        1.0
    } else if value < 0.0 {
        -1.0
    } else {
        0.0
    }
}

/// La distance de deux points, avec le `Math.hypot` de V8. Au dernier chiffre près, elle décide à quel bout d'une courbe
/// symétrique se pose l'ellipse d'un agrégat : `f64::hypot` en choisirait parfois l'autre.
pub fn distance(a: Point, b: Point) -> f64 {
    let (x, y) = ((b.x - a.x).abs(), (b.y - a.y).abs());
    let most = x.max(y);
    if most == 0.0 {
        return 0.0;
    }
    let (mut sum, mut rest) = (0.0, 0.0);
    for value in [x, y] {
        let share = value / most;
        let term = share * share - rest;
        let next = sum + term;
        rest = (next - sum) - term;
        sum = next;
    }
    sum.sqrt() * most
}

/// La longueur d'un tracé.
pub fn length(trace: &[Point]) -> f64 {
    trace.windows(2).map(|ends| distance(ends[0], ends[1])).sum()
}

/// Le point d'un tracé à cette distance de son départ, et la gauche du câble à cet endroit. `None` sans segment.
pub fn along(trace: &[Point], place: f64) -> Option<(Point, Point)> {
    let mut left = place;
    let mut found = None;
    for ends in trace.windows(2) {
        let (a, b) = (ends[0], ends[1]);
        let length = distance(a, b);
        let share = if length > 0.0 {
            (left / length).min(1.0)
        } else {
            0.0
        };
        let side = if length > 0.0 {
            Point::new(-(b.y - a.y) / length, (b.x - a.x) / length)
        } else {
            Point::new(0.0, -1.0)
        };
        found = Some((
            Point::new(a.x + (b.x - a.x) * share, a.y + (b.y - a.y) * share),
            side,
        ));
        if left <= length {
            break;
        }
        left -= length;
    }
    found
}

/// L'ordre de deux nombres finis ; les deux zéros sont égaux.
pub fn compare(a: f64, b: f64) -> Ordering {
    a.partial_cmp(&b).unwrap_or(Ordering::Equal)
}

/// L'ordre des mots pour deux identifiants : les signes, les chiffres, puis les lettres, minuscule avant majuscule
/// quand tout le reste est égal.
pub fn compare_words(a: &str, b: &str) -> Ordering {
    let rank = |c: char| match c {
        '_' => (0, '\0'),
        '-' => (1, '\0'),
        c if c.is_ascii_digit() => (3, c),
        c if c.is_alphabetic() => (4, c.to_lowercase().next().unwrap_or(c)),
        c => (2, c),
    };
    let keys = a.chars().map(rank).cmp(b.chars().map(rank));
    // Dans l'ordre des caractères, les majuscules sont devant.
    keys.then_with(|| b.cmp(a))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_demi_va_toujours_vers_le_haut() {
        let cases = [(2.5, 3.0), (-2.5, -2.0), (-0.5, 0.0), (0.49, 0.0), (-2.6, -3.0)];
        for (value, expected) in cases {
            assert_eq!(round(value), expected, "{value}");
        }
        // Le plus grand nombre sous un demi reste sous un demi.
        assert_eq!(round(0.499_999_999_999_999_94), 0.0);
    }

    #[test]
    fn une_distance_est_celle_de_v8() {
        let distance = |x, y| distance(Point::default(), Point::new(x, y));
        assert_eq!(distance(3.0, -4.0), 5.0);
        assert_eq!(distance(0.0, 0.0), 0.0);
        // Relevés avec Node 26 ; `f64::hypot` en diffère au dernier chiffre.
        assert_eq!(distance(0.009, 34.013), 34.01300119072118);
        assert_eq!(distance(387.182, 75.876), 394.54666200590265);
        assert_eq!(distance(35.819, 224.156), 226.99980858361977);
        assert_eq!(distance(232.892, 323.827), 398.8766846946559);
    }

    #[test]
    fn les_identifiants_se_rangent_comme_des_mots() {
        let mut ids = ["d_b", "D_a", "d-a", "d_10", "d_a", "d_2"];
        ids.sort_by(|a, b| compare_words(a, b));
        assert_eq!(ids, ["d_10", "d_2", "d_a", "D_a", "d_b", "d-a"]);
    }
}
