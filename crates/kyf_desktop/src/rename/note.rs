//! La petite barre d'un texte ou d'une note : sa sorte, « Écrire », sa corbeille (planche 2L).

use super::{Near, Rename, place_on};
use crate::notes;
use crate::theme::{Palette, shadow};
use crate::widgets::{Button, Glyph, HEIGHT, ISLAND_PAD, Look, bound, panel_frame, rule, strip, strip_width};
use eframe::egui::{self, Id, Pos2, Rect, Response, Ui, Vec2, accesskit::Role, pos2, vec2};
use kyf_app::model::{NoteKind, ObjectId};
use kyf_app::note_texts::{EDIT, KIND, kind_of};
use kyf_app::session::Session;
use kyf_scene::Point;

/// Entre la note et la barre, et de combien elle s'éloigne pour ne rien cacher.
const AWAY: f32 = 12.0;
/// Combien de fois, au plus : plus loin, on ne verrait plus de quoi elle parle.
const FURTHER: usize = 16;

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
        let Some(at) = self.beside_note(&note.id, session, (corner, place), size, free) else {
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

    /// Où tient la barre : là où elle cache le moins de notes, d'équipements et de noms, puis au plus près. Elle y reste tant que rien ne
    /// bouge. `None` : la note n'est pas à l'écran.
    fn beside_note(
        &mut self,
        id: &ObjectId,
        session: &Session,
        (corner, note): (Pos2, Rect),
        size: Vec2,
        free: Rect,
    ) -> Option<Pos2> {
        if !free.intersects(note) {
            return None;
        }
        let places = around(note, size, free);
        let before = self.near.take_if(|near| near.device == *id);
        let seen = (session.plan().version(), session.view(), note, free, [size; 2]);
        let before = before.filter(|near| near.seen == seen).and_then(|near| near.at);
        let at = before.or_else(|| {
            let hides = |at: Pos2| {
                let place = Rect::from_min_size(at, size).translate(-corner.to_vec2());
                let point = |pos: Pos2| Point::new(f64::from(pos.x), f64::from(pos.y));
                let place = kyf_scene::Rect::from_points(point(place.min), point(place.max));
                let (devices, written) = session.hidden_by(&place);
                devices + written
            };
            let mut best: Option<(f64, usize)> = None;
            for (rank, at) in places.iter().enumerate() {
                let cost = hides(*at);
                if best.is_none_or(|(least, _)| cost < least) {
                    best = Some((cost, rank));
                }
                if cost == 0.0 {
                    break;
                }
            }
            best.map(|(_, rank)| (rank, true))
        });
        self.near = Some(Near {
            device: id.clone(),
            seen,
            at,
            left: None,
        });
        let place = at.and_then(|(rank, _)| places.get(rank).copied());
        // Une note plus grande que la fenêtre : au-dedans, en bas.
        place.or_else(|| {
            let seen = note.intersect(free);
            let across = seen.left() + AWAY;
            Some(pos2(
                across.min(free.right() - size.x).max(free.left()),
                (free.bottom() - AWAY - size.y).max(free.top()),
            ))
        })
    }
}

/// Les places de la barre autour d'une note, de la plus proche à la plus lointaine : dessous, dessus, à droite, à gauche. Chacune tient
/// dans `free`.
fn around(note: Rect, size: Vec2, free: Rect) -> Vec<Pos2> {
    let inside = |value: f32, low: f32, high: f32| value.min(high - low).max(0.0) + low;
    let across = inside(note.left() - free.left(), free.left(), free.right() - size.x);
    let middle = note.center().y - size.y / 2.0;
    let down = inside(middle - free.top(), free.top(), free.bottom() - size.y);
    let steps = (0..=FURTHER).map(|step| AWAY + AWAY * step as f32);
    let all = steps.flat_map(|away| {
        [
            pos2(across, note.bottom() + away),
            pos2(across, note.top() - away - size.y),
            pos2(note.right() + away, down),
            pos2(note.left() - away - size.x, down),
        ]
    });
    all.filter(|at| free.contains_rect(Rect::from_min_size(*at, size)))
        .collect()
}
