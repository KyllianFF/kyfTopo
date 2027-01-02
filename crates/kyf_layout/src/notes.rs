//! Les textes et les notes : leur cadre, au-dessus des câbles et sous les équipements.

use kyf_model::{Document, NOTE_WIDTH, Note, NoteKind, many_lines};
use kyf_scene::note::{NoteFrame, NoteLook};
use kyf_scene::{Item, Point};
use std::sync::Arc;

/// Le dessin d'une sorte. `None` pour une forme, une flèche ou une image : elles ne se dessinent pas encore.
pub fn note_look(kind: NoteKind) -> Option<NoteLook> {
    match kind {
        NoteKind::Text => Some(NoteLook::Text),
        NoteKind::Note => Some(NoteLook::Plain),
        NoteKind::Info => Some(NoteLook::Info),
        NoteKind::Warning => Some(NoteLook::Warning),
        NoteKind::Routing => Some(NoteLook::Routing),
        NoteKind::Rectangle
        | NoteKind::Ellipse
        | NoteKind::Cloud
        | NoteKind::Cylinder
        | NoteKind::Arrow
        | NoteKind::Image => None,
    }
}

/// Le cadre d'une note. `None` si elle ne se dessine pas encore, ou si rien ne s'y verrait : un texte vide, sans fond.
pub fn note_frame(note: &Note) -> Option<NoteFrame> {
    let look = note_look(note.kind)?;
    // Celui d'un fichier a parfois des signes qui retournent une ligne, ou des tabulations.
    let text = many_lines(&note.text);
    if text.is_empty() && look == NoteLook::Text {
        return None;
    }
    let width = note.size.map_or(NOTE_WIDTH, |size| size.width);
    let corner = Point::new(note.position.x, note.position.y);
    Some(NoteFrame::new(corner, width, look, text))
}

/// Vrai si le plan montre cette note : ni une flèche ou une image, que l'on garde sans la dessiner, ni un texte vide.
pub fn is_drawn(note: &Note) -> bool {
    note_look(note.kind).is_some_and(|look| {
        let is_plain = || note.text.contains(|one: char| one.is_ascii_graphic());
        look != NoteLook::Text || is_plain() || !many_lines(&note.text).is_empty()
    })
}

/// Toutes, dans l'ordre du document : la dernière est au-dessus des autres.
pub(crate) fn draw(document: &Document) -> Vec<Item> {
    let notes = document.notes().iter();
    let items = notes.filter_map(|note| Some(Item::note(Arc::from(note.id.as_str()), note_frame(note)?)));
    items.collect()
}

#[cfg(test)]
mod tests {
    use crate::{Texts, layout};
    use kyf_model::{Area, Device, Document, Extent, Link, Medium, Note, NoteKind, ObjectId, Position};
    use kyf_scene::Shape;

    fn at(x: f64, y: f64) -> Position {
        Position { x, y }
    }

    fn id(text: &str) -> ObjectId {
        ObjectId::new(text)
    }

    fn document(notes: Vec<Note>) -> Document {
        let device = |name: &str, x: f64| Device::new(id(name), "switch", name, at(x, 0.0));
        let link = Link::new(id("c"), id("a"), id("b"), Medium::Copper);
        let size = Extent {
            width: 600.0,
            height: 300.0,
        };
        let devices = vec![device("a", 0.0), device("b", 400.0)];
        Document::new("", devices, vec![link])
            .and_then(|own| own.with_areas(vec![Area::new(id("z"), at(200.0, 0.0), size)]))
            .and_then(|own| own.with_notes(notes))
            .unwrap()
    }

    #[test]
    fn une_note_est_au_dessus_des_cables_et_sous_les_equipements() {
        let note = |name: &str, kind| Note::new(id(name), kind, "Badge", at(100.0, -10.0));
        let document = document(vec![note("n", NoteKind::Info), note("t", NoteKind::Text)]);
        let scene = layout(&document).write(&document, &Texts::of(&document)).scene;
        let order: Vec<u8> = scene
            .items
            .iter()
            .map(|item| match item.shape {
                Shape::Area(_) => 0,
                Shape::Path { .. } | Shape::Ring { .. } => 1,
                Shape::Title(_) => 2,
                Shape::Note(_) => 3,
                Shape::Icon { .. } => 4,
                Shape::Exit(_) => 5,
                Shape::Label(_) => 6,
            })
            .collect();
        assert!(order.is_sorted(), "{order:?}");
        let notes = scene
            .items
            .iter()
            .filter(|item| matches!(item.shape, Shape::Note(_)));
        assert_eq!(notes.map(|item| &*item.object).collect::<Vec<_>>(), ["n", "t"]);
    }

    /// Ce qui ne se dessine pas encore, et un texte vide, ne laissent pas de cadre vide.
    #[test]
    fn une_forme_ou_un_texte_vide_ne_se_montre_pas() {
        let arrow = Note {
            tip: Some(at(9.0, 9.0)),
            ..Note::new(id("f"), NoteKind::Arrow, "vers", at(0.0, 0.0))
        };
        let blank = Note::new(id("v"), NoteKind::Text, " \u{202e}\n", at(0.0, 0.0));
        let empty = Note::new(id("i"), NoteKind::Info, "", at(0.0, 0.0));
        let drawn = super::draw(&document(vec![arrow, blank, empty]));
        assert_eq!(drawn.iter().map(|item| &*item.object).collect::<Vec<_>>(), ["i"]);
    }

    #[test]
    fn un_texte_recu_ne_se_lit_pas_a_l_envers() {
        let note = Note::new(id("n"), NoteKind::Info, "a\u{202e}gnp.exe\tb", at(0.0, 0.0));
        let frame = super::note_frame(&note).unwrap();
        assert_eq!(&*frame.text, "agnp.exe  b");
        assert_eq!(frame.rect.width(), 250.0);
    }
}
