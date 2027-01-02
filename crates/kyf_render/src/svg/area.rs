//! Les zones, dans un SVG : leur cadre, sous tout le reste, et leur titre.

use super::{Color, Look, Number, write_line, write_square};
use kyf_scene::View;
use kyf_scene::area::{AreaFrame, AreaTitle, LINE, PlacedTitle};
use kyf_scene::theme::{Theme, WASH};
use std::fmt::{self, Write as _};

/// Le trait est au-dedans, et opaque ; le fond laisse voir ce qui est dessous. En contraste élevé, il n'y a que le trait.
pub(super) fn frame(out: &mut String, view: &View, frame: &AreaFrame, theme: Theme) -> fmt::Result {
    let (place, corner) = view.area(frame);
    let place = place.expand(-LINE / 2.0);
    let color = Color(theme.color(frame.token));
    write!(
        out,
        "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" ",
        Number(place.min.x),
        Number(place.min.y),
        Number(place.width()),
        Number(place.height()),
        Number((corner - LINE / 2.0).max(0.0))
    )?;
    if theme == Theme::Contrast {
        write!(out, "fill=\"none\"")?;
    } else {
        write!(out, "fill=\"{color}\" fill-opacity=\"{WASH}\"")?;
    }
    writeln!(out, " stroke=\"{color}\" stroke-width=\"{}\"/>", Number(LINE))
}

/// Le titre a un fond de la couleur de ce qui est dessous : les câbles s'arrêtent à ses bords.
pub(super) fn title(out: &mut String, title: &AreaTitle, placed: &PlacedTitle, look: Look) -> fmt::Result {
    let theme = look.theme;
    let under = if placed.is_inside {
        &title.inside
    } else {
        &title.above
    };
    write_square(out, &placed.place, theme.washed(under))?;
    let color = theme.title(placed.name.token());
    write_line(out, &placed.name, placed.written, color, look.is_file)
}
