//! L'outil Texte : où écrire, et la largeur d'une note.

use super::area::snapped;
use crate::session::{Handle, Pen, Session};
use kyf_model::{NOTE_WIDTH, NoteKind};
use kyf_scene::Point;

/// De quoi écrire là où l'on a cliqué, à l'écran.
pub fn at(kind: NoteKind, place: Point, is_free: bool, session: &Session) -> Pen {
    Pen::new(kind, snapped(session.view().to_plan(place), is_free))
}

/// De quoi écrire au milieu de ce qui se voit.
pub fn in_sight(kind: NoteKind, session: &Session) -> Pen {
    let middle = session.free_area().center();
    let corner = Point::new(middle.x - NOTE_WIDTH / 2.0, middle.y - NOTE_WIDTH / 4.0);
    Pen::new(kind, snapped(corner, false))
}

/// Une flèche, avec Ctrl : le côté droit de la note choisie va d'un pas. Faux s'il n'y a pas de note à changer.
pub fn step(by: f64, session: &mut Session) -> bool {
    let note = session.selected_note();
    let Some((id, rect)) = note.and_then(|note| Some((note.id.clone(), session.rect_of_note(note)?))) else {
        return false;
    };
    if by != 0.0 {
        let [_, right] = Handle::SIDES;
        let to = Point::new(rect.max.x + by, rect.max.y);
        session.reshape(Some((id, right.widen(&rect, to))));
    }
    true
}
