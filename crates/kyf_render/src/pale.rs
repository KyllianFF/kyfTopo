//! Ce qui pâlit dans une image, quand le plan suit un VLAN. Les parts sont celles de [`kyf_scene::pale`], les mêmes qu'à l'écran.

use kyf_scene::pale;
use kyf_scene::theme::{Rgb, Theme};
use kyf_scene::{Item, Shape};

/// Les éléments à dessiner, du fond vers l'avant, et s'ils pâlissent. Les câbles pâles passent derrière les autres : aucun ne les coupe.
/// `pale` : pour chacun, s'il pâlit ; vide, rien ne pâlit, et l'ordre est celui de la scène.
pub fn in_order<'a>(items: &'a [Item], pale: &[bool]) -> impl Iterator<Item = (&'a Item, bool)> {
    let all = items
        .iter()
        .enumerate()
        .map(|(rank, item)| (item, pale.get(rank).copied().unwrap_or(false)));
    let is_behind = |(item, is_pale): &(&Item, bool)| {
        *is_pale && matches!(item.shape, Shape::Path { .. } | Shape::Ring { .. })
    };
    let behind = all.clone().filter(move |one| is_behind(one));
    behind.chain(all.filter(move |one| !is_behind(one)))
}

/// Une couleur, pâlie ou non.
pub fn color(theme: Theme, color: Rgb, kept: f64, is_pale: bool) -> Rgb {
    if is_pale {
        pale::mix(theme, color, kept)
    } else {
        color
    }
}

/// Un dessin du catalogue, dont chaque couleur garde `kept` d'elle-même, mêlée à celle du plan. Il reste opaque : un câble ne se voit pas au travers.
pub fn drawing(theme: Theme, svg: &str, kept: f64) -> String {
    let mut out = String::with_capacity(svg.len());
    let mut rest = svg;
    while let Some(at) = rest.find('#') {
        let (before, after) = rest.split_at(at + 1);
        out.push_str(before);
        rest = after;
        // « url(#dalle) » n'est pas une couleur.
        let digits = after.bytes().take_while(u8::is_ascii_hexdigit).count();
        let value = after.get(..6).filter(|_| digits == 6);
        if let Some(value) = value.and_then(|value| u32::from_str_radix(value, 16).ok()) {
            let [_, red, green, blue] = value.to_be_bytes();
            let [red, green, blue] = pale::mix(theme, [red, green, blue], kept);
            out.push_str(&format!("{red:02x}{green:02x}{blue:02x}"));
            rest = &after[6..];
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_dessin_pali_garde_ses_formes_et_change_toutes_ses_couleurs() {
        let plain =
            "<stop stop-color=\"#102030\"/><path fill=\"url(#dalle)\" stroke=\"#ffffff\" d=\"M0 0\"/>";
        let pale = drawing(Theme::Light, plain, pale::ICON);
        assert_eq!(
            pale,
            "<stop stop-color=\"#abb1b7\"/><path fill=\"url(#dalle)\" stroke=\"#ffffff\" d=\"M0 0\"/>"
        );
        // Aucun dessin du catalogue n'écrit une couleur autrement.
        for device in kyf_catalog::all() {
            let pale = drawing(Theme::Dark, device.svg, pale::ICON);
            assert_eq!(pale.len(), device.svg.len());
            assert_ne!(pale, device.svg, "{}", device.key);
            // Aucune couleur n'échappe : tout est blanc si rien n'en reste.
            let gone = drawing(Theme::Light, device.svg, 0.0);
            for color in gone.split("=\"#").skip(1).filter_map(|part| part.get(..6)) {
                assert_eq!(color, "ffffff", "{}", device.key);
            }
            for name in ["hsl", "black", "currentColor"] {
                assert!(!device.svg.contains(name), "{} {name}", device.key);
            }
            assert!(
                !device.svg.contains("rgb(") && !device.svg.contains("style="),
                "{}",
                device.key
            );
        }
    }
}
