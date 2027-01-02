//! Les relations d'une image : des arcs fins en tirets courts, sous tout le reste. Leurs mots s'écrivent à la fin, avec les étiquettes.

use crate::svg::{Color, Number, Pair};
use kyf_scene::relation::{DASH, Ink, PlacedRelation, Relation};
use kyf_scene::theme::Theme;
use kyf_scene::{Point, Rect, View};
use std::fmt::{self, Write as _};

/// Les arcs et leurs flèches, chacun sur sa ligne.
pub fn write(
    out: &mut String,
    all: &[Relation],
    view: &View,
    (screen, theme): (&Rect, Theme),
) -> fmt::Result {
    let placed = all.iter().filter_map(|own| view.relation(own));
    for placed in placed.filter(|placed| placed.bounds().intersects(screen)) {
        arc(out, &placed, theme)?;
    }
    Ok(())
}

/// L'arc, puis ses flèches : un seul objet, sur une seule ligne.
fn arc(out: &mut String, placed: &PlacedRelation, theme: Theme) -> fmt::Result {
    let ink = Ink::PLAIN;
    let [from, bend, to] = placed.curve;
    write!(
        out,
        "<g fill=\"none\" stroke=\"{}\"><path stroke-width=\"{}\" stroke-dasharray=\"{} {}\" d=\"M{}Q{} {}\"/>",
        Color(theme.color(ink.token)),
        Number(ink.line),
        Number(DASH.0),
        Number(DASH.1),
        Pair(from),
        Pair(bend),
        Pair(to)
    )?;
    for [first, tip, last] in placed.arrows.iter().flatten() {
        write!(
            out,
            "<path stroke-width=\"{}\" stroke-linejoin=\"round\" d=\"M{}L{}L{}\"/>",
            Number(ink.arrow),
            Pair(*first),
            Pair(*tip),
            Pair(*last)
        )?;
    }
    writeln!(out, "</g>")
}

/// Une relation toute droite, pour une légende.
pub fn sample(out: &mut String, [from, to]: [Point; 2], is_mutual: bool, theme: Theme) -> fmt::Result {
    match Relation::sample([from, to], is_mutual) {
        Some(placed) => arc(out, &placed, theme),
        None => Ok(()),
    }
}
