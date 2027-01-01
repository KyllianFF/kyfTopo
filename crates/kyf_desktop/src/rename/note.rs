//! La petite barre d'un texte ou d'une note : sa sorte, « Écrire », sa corbeille (planche 2L).

use super::{Rename, place_on};
use crate::notes;
use crate::theme::{Palette, shadow};
use crate::widgets::{Button, Glyph, HEIGHT, ISLAND_PAD, Look, bound, panel_frame, rule, strip, strip_width};
use eframe::egui::{self, Id, Pos2, Rect, Response, Ui, accesskit::Role, vec2};
use kyf_app::model::NoteKind;
use kyf_app::note_texts::{EDIT, KIND, kind_of};
use kyf_app::session::Session;

/// Ce que demande la petite barre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// Une autre sorte.
    Kind(NoteKind),
    /// Reprendre le texte.
    Write,
    /// La retirer.
    Remove,
}

impl Rename {
    /// Pose la petite barre de la note choisie, si elle est seule. `free` : ce que les barres laissent du plan. Rend ce que demande un
    /// bouton ; `None` : il n'y a pas de note à elle seule.
    pub fn note_bar(
        &mut self,
        ui: &Ui,
        palette: &Palette,
        session: &Session,
        (corner, free): (Pos2, Rect),
    ) -> Option<Option<Change>> {
        let note = session.selected_note()?;
        let place = place_on(corner, &session.place_of_note(note)?);
        let kind = kind_of(note.kind);
        let name = if note.kind == NoteKind::Text {
            "Retirer le texte"
        } else {
            "Retirer la note"
        };
        let tip = format!("{name} (Suppr)");
        let parts = || {
            [
                Some(Button::text(&kind, Look::Bare).tip(KIND).opens_list()),
                None,
                Some(Button::text(EDIT, Look::Bare).with(Glyph::Pen).tip("Écrire (F2)")),
                Some(Button::glyph(name, Glyph::Trash).tip(&tip)),
            ]
        };
        let size = vec2(
            strip_width(ui, parts().iter().map(Option::as_ref)),
            HEIGHT + 2.0 * ISLAND_PAD,
        );
        let Some(at) = self.beside_area(&note.id, session, (corner, place), size, (free, false)) else {
            return Some(None);
        };
        self.area_bar = Some(Rect::from_min_size(at, size));
        let mut change = None;
        egui::Area::new(Id::unique("Note choisie"))
            .accessible_name("Note choisie")
            .role(Role::Group)
            .fixed_pos(at)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                panel_frame(palette).shadow(shadow(palette)).show(ui, |ui| {
                    strip(ui, |ui| {
                        let mut shown: Vec<Response> = Vec::new();
                        for part in parts() {
                            match part {
                                Some(button) => shown.push(button.show(ui, palette)),
                                None => rule(ui, palette),
                            }
                        }
                        if let [kind, write, remove] = &shown[..] {
                            change = notes::kinds(kind, palette, note.kind)
                                .map(Change::Kind)
                                .or_else(|| write.clicked().then_some(Change::Write))
                                .or_else(|| remove.clicked().then_some(Change::Remove));
                        }
                    });
                });
                bound(ui);
            });
        Some(change)
    }
}
