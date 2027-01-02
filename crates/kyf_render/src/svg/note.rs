//! Les textes et les notes, dans un SVG : leur cadre, leur signe et leurs lignes.

use super::{Look, write_frame, write_line, write_square};
use crate::mark;
use kyf_scene::font::Face;
use kyf_scene::note::{LINE, NoteFrame, PlacedNote};
use std::collections::BTreeSet;
use std::fmt;

/// Une note est un texte que l'on a écrit : elle ne pâlit jamais. `faces` reçoit la police de ses lignes.
pub(super) fn write(
    out: &mut String,
    note: &NoteFrame,
    placed: &PlacedNote,
    look: Look,
    faces: &mut BTreeSet<Face>,
) -> fmt::Result {
    let theme = look.theme;
    match (note.look.ground(), note.look.line()) {
        (Some(ground), Some(line)) => {
            let (ground, line) = (theme.color(ground), theme.color(line));
            write_frame(
                out,
                &placed.place,
                placed.corner.max(LINE / 2.0),
                ground,
                (line, LINE),
            )?;
        }
        (Some(ground), None) => write_square(out, &placed.place, theme.color(ground))?,
        _ => {}
    }
    if let Some(sign) = &placed.sign {
        mark::write(out, sign, (theme, false))?;
    }
    for (line, written) in &placed.lines {
        if !line.text().trim().is_empty() {
            faces.insert(line.face());
            write_line(out, line, *written, theme.color(line.token()), look.is_file)?;
        }
    }
    Ok(())
}
