//! Les textes et les notes de la page : où ils sont en ce moment, ce que l'on en vise, et comment ils s'écrivent.
//!
//! Comme les zones, une note se dessine sans calcul : ce qui en change se voit tout de suite, dans [`Session::late_notes`].

use super::{Live, Refused, Session};
use crate::focus::Target;
use crate::note_texts;
use kyf_edit::{Command, NOTE_WIDTHS, NoteCommand, Report};
use kyf_layout::note_frame;
use kyf_model::{Extent, NOTE_WIDTH, Note, NoteKind, ObjectId, Position, fold};
use kyf_scene::note::NoteFrame;
use kyf_scene::{Item, Point, Rect, Shape};
use std::collections::HashSet;
use std::sync::Arc;

/// Un texte que l'on écrit : où, et ce qu'il est. Le texte lui-même est dans le champ de la fenêtre jusqu'à ce que l'on termine.
#[derive(Clone, Debug, PartialEq)]
pub struct Pen {
    /// La note reprise. `None` : elle n'est pas encore dans le schéma.
    pub note: Option<ObjectId>,
    /// Sa sorte.
    pub kind: NoteKind,
    /// Son coin en haut à gauche, dans le plan.
    pub at: Point,
    /// Sa largeur, dans l'unité du plan.
    pub width: f64,
}

impl Pen {
    /// Une note neuve, son coin là.
    pub fn new(kind: NoteKind, at: Point) -> Self {
        Self {
            note: None,
            kind,
            at,
            // Une carte de routage prend la largeur de ce que l'on y écrit.
            width: if kind == NoteKind::Routing {
                *NOTE_WIDTHS.start()
            } else {
                NOTE_WIDTH
            },
        }
    }

    /// Son cadre, avec ce texte : plus large que voulu, si ses adresses le demandent. Un texte vide garde une ligne.
    pub fn frame(&self, text: &str) -> NoteFrame {
        NoteFrame::new(self.at, self.width, note_texts::look(self.kind), text)
    }
}

/// Une note trouvée.
#[derive(Clone, Debug, PartialEq)]
pub struct FoundNote<'a> {
    /// La note.
    pub note: &'a Note,
    /// Sa ligne qui contient le texte cherché.
    pub line: String,
    /// Sa page, si ce n'est pas celle que l'on regarde.
    pub page: Option<usize>,
}

/// Une largeur que l'on donne à une note.
pub(crate) fn allowed(width: f64) -> f64 {
    width.clamp(*NOTE_WIDTHS.start(), *NOTE_WIDTHS.end())
}

/// Ce qu'en garde le schéma : la largeur voulue, et non celle que son texte demande aujourd'hui.
fn size(width: f64, frame: &NoteFrame) -> Extent {
    Extent {
        width,
        height: frame.rect.height(),
    }
}

impl Session {
    /// Une note de la page.
    pub fn note(&self, id: &ObjectId) -> Option<&Note> {
        let notes = self.sheet.notes();
        let known = self.plan.notes.get(id).and_then(|rank| notes.get(*rank));
        known
            .filter(|note| note.id == *id)
            .or_else(|| notes.iter().find(|note| note.id == *id))
    }

    /// La note choisie, si elle est seule.
    pub fn selected_note(&self) -> Option<&Note> {
        self.note(self.alone()?)
    }

    /// Les notes choisies, dans l'ordre du schéma.
    pub fn selected_notes(&self) -> Vec<&Note> {
        if self.sheet.notes().is_empty() || self.selection.is_empty() {
            return Vec::new();
        }
        let chosen: HashSet<&ObjectId> = self.selection.iter().collect();
        let notes = self.sheet.notes().iter();
        notes.filter(|note| chosen.contains(&note.id)).collect()
    }

    /// Les notes entières dans cette place du plan, dans l'ordre du document.
    pub fn notes_in(&self, place: &Rect) -> Vec<ObjectId> {
        let inside = |note: &&Note| {
            let own = self.rect_of_note(note);
            own.is_some_and(|own| place.contains(own.min) && place.contains(own.max))
        };
        let notes = self.sheet.notes().iter().filter(inside);
        let notes = notes.filter(|note| !self.hides(note.id.as_str()));
        notes.map(|note| note.id.clone()).collect()
    }

    /// Cherche des notes par leur texte, sur toutes les pages, comme [`Session::search`].
    pub fn search_notes(&self, text: &str, limit: usize) -> Vec<FoundNote<'_>> {
        let wanted = fold(text.trim());
        if wanted.is_empty() {
            return Vec::new();
        }
        let notes = self.document.notes().iter();
        let found = notes.filter_map(|note| {
            kyf_layout::note_look(note.kind)?;
            let line = note_texts::line_with(note, &wanted)?;
            let page = self.document.page_rank(note.page.as_ref());
            let page = page.filter(|page| *page != self.page());
            Some(FoundNote { note, line, page })
        });
        found.take(limit).collect()
    }

    /// Choisit une note et la montre, en allant à sa page si elle n'est pas sur celle-ci.
    pub fn reveal_note(&mut self, id: &ObjectId) {
        if self.note(id).is_none() {
            let mut all = self.document.notes().iter();
            let page = all.find(|note| note.id == *id);
            let Some(page) = page.and_then(|note| self.document.page_rank(note.page.as_ref())) else {
                return;
            };
            self.go_to_page(page);
        }
        if let Some(place) = self.note(id).and_then(|note| self.rect_of_note(note)) {
            self.uncover([id]);
            self.look_closer(&place);
            self.select_only([id.clone()]);
        }
    }

    /// Le cadre d'une note en ce moment : le geste en cours compte. `None` si elle ne se dessine pas.
    pub(crate) fn frame_of_note(&self, note: &Note) -> Option<NoteFrame> {
        if let Some((_, own)) = self.late.reshaped.as_ref().filter(|(id, _)| *id == note.id) {
            let now = Note {
                size: Some(Extent {
                    width: own.width(),
                    height: own.height(),
                }),
                position: Position {
                    x: own.min.x,
                    y: own.min.y,
                },
                ..note.clone()
            };
            return note_frame(&now);
        }
        let mut frame = match self.drawn_frame(note) {
            Some(frame) => frame.clone(),
            None => note_frame(note)?,
        };
        let moves = self.live().is_some_and(|live| live.touches(&note.id));
        let by = self.dragged().filter(|_| moves).unwrap_or_default();
        let corner = Point::new(note.position.x + by.x, note.position.y + by.y);
        let (width, height) = (frame.rect.width(), frame.rect.height());
        frame.rect = Rect {
            min: corner,
            max: Point::new(corner.x + width, corner.y + height),
        };
        Some(frame)
    }

    /// Le cadre que montre le plan, si seule sa place a changé depuis : son texte n'est pas à refaire.
    fn drawn_frame(&self, note: &Note) -> Option<&NoteFrame> {
        let rank = *self.plan.notes.get(&note.id)?;
        let shown = self.plan.document().notes().get(rank)?;
        let width = |note: &Note| note.size.map(|size| size.width);
        if shown.kind != note.kind || width(shown) != width(note) || shown.text != note.text {
            return None;
        }
        match &self.plan.note_item(rank)?.shape {
            Shape::Note(frame) => Some(frame),
            _ => None,
        }
    }

    pub(crate) fn rect_of_note(&self, note: &Note) -> Option<Rect> {
        self.frame_of_note(note).map(|frame| frame.rect)
    }

    /// La place d'une note à l'écran. `None` si elle ne se dessine pas.
    pub fn place_of_note(&self, note: &Note) -> Option<Rect> {
        Some(self.view.rect_to_screen(&self.rect_of_note(note)?))
    }

    /// Ce que le plan ne montre pas encore des notes, à dessiner par-dessus les câbles et sous les équipements.
    pub fn late_notes(&self) -> &[Item] {
        &self.late.notes
    }

    /// Refait la liste des notes que le plan ne montre pas là où elles sont, et rend les rangs de celles qu'il montre à tort.
    pub(super) fn redraw_notes(&self) -> (Vec<Item>, Vec<usize>) {
        let shown = self.plan.document().notes();
        let hidden = self.late.hidden.as_ref();
        let is_late = self.live().is_some()
            || self.late.reshaped.is_some()
            || hidden.is_some()
            || self.seen != self.plan.version();
        if !is_late || shown.is_empty() && self.sheet.notes().is_empty() {
            return (Vec::new(), Vec::new());
        }
        let is_touched = |id: &ObjectId| {
            let reshaped = self.late.reshaped.as_ref().is_some_and(|(own, _)| own == id);
            reshaped || self.drag.is_some() && self.live().is_some_and(|live: &Live| live.touches(id))
        };
        let (mut items, mut still) = (Vec::new(), vec![false; shown.len()]);
        for note in self.sheet.notes() {
            if hidden == Some(&note.id) || self.hides(note.id.as_str()) {
                continue;
            }
            let rank = self.plan.notes.get(&note.id).copied();
            let is_same = rank
                .and_then(|rank| shown.get(rank))
                .is_some_and(|own| own == note);
            if let Some(known) = rank.and_then(|rank| still.get_mut(rank))
                && is_same
                && !is_touched(&note.id)
            {
                *known = true;
            } else if let Some(frame) = self.frame_of_note(note) {
                items.push(Item::note(Arc::from(note.id.as_str()), frame));
            }
        }
        let gone = still.iter().enumerate().filter(|(_, is_still)| !**is_still);
        (items, gone.map(|(rank, _)| rank).collect())
    }

    /// La note sous ce point, la plus en avant. Trop petite, elle se prend dans une cible de même taille que les autres.
    pub(super) fn note_at(&self, point: Point) -> Option<Target> {
        let near = Rect::square(self.view.to_plan(point), super::MIN_TARGET / self.view.zoom);
        let holds = |item: &Item| {
            let place = item.on_screen(&self.view);
            let place = place.map(|own| own.union(&Rect::square(own.center(), super::MIN_TARGET)));
            matches!(item.shape, Shape::Note(_)) && place.is_some_and(|place| place.contains(point))
        };
        // Celle que l'on vient de déplacer ou d'écrire se prend là où elle se voit, sans attendre le plan.
        let late = self.late.notes.iter().rev().find(|item| holds(item));
        if let Some(target) = late.and_then(|item| self.plan.target(&item.object)) {
            return Some(target);
        }
        let found = self.plan.index.candidates(&near);
        let found = found.filter(|rank| self.scene().items.get(*rank).is_some_and(holds));
        found.filter_map(|rank| self.owner(rank)).last()
    }

    /// De quoi reprendre le texte d'une note, et ce texte. `None` si elle ne s'écrit pas.
    pub fn pen(&self, id: &ObjectId) -> Option<(Pen, String)> {
        let note = self.note(id)?;
        kyf_layout::note_look(note.kind)?;
        let pen = Pen {
            note: Some(id.clone()),
            kind: note.kind,
            at: Point::new(note.position.x, note.position.y),
            width: note.size.map_or(NOTE_WIDTH, |size| size.width),
        };
        Some((pen, kyf_model::many_lines(&note.text)))
    }

    /// Vrai si cette note s'écrit : voir [`Session::set_writing`].
    pub fn is_writing(&self, note: &Note) -> bool {
        self.late.hidden.as_ref() == Some(&note.id)
    }

    /// Cette note s'écrit : le champ la montre, et le plan ne la montre plus. `None` : aucune.
    pub fn set_writing(&mut self, note: Option<&ObjectId>) {
        if self.late.hidden.as_ref() != note {
            self.late.hidden = note.cloned();
            self.look_again();
        }
    }

    /// Ce texte est terminé : un seul pas à annuler. Vide, la note s'en va, ou ne se pose pas. Inchangé, rien ne se passe.
    ///
    /// # Errors
    /// Un texte trop long, trop de notes, ou un schéma en lecture seule : rien ne change.
    pub fn write(&mut self, pen: &Pen, text: &str) -> Result<Option<Report>, Refused> {
        let size = size(pen.width, &pen.frame(text));
        let text = text.to_owned();
        self.play(&Command::Notes(match &pen.note {
            None => NoteCommand::Add {
                kind: pen.kind,
                text,
                at: Position {
                    x: pen.at.x,
                    y: pen.at.y,
                },
                size,
            },
            Some(note) => NoteCommand::Write {
                note: note.clone(),
                text,
                size,
            },
        }))
    }

    /// Donne une autre sorte aux notes choisies.
    ///
    /// # Errors
    /// Un schéma en lecture seule : rien ne change.
    pub fn set_note_kind(&mut self, kind: NoteKind) -> Result<Option<Report>, Refused> {
        let objects = self.selection.clone();
        self.play(&Command::Notes(NoteCommand::Kind { objects, kind }))
    }

    /// Donne au schéma la place de la note dont on tirait un bord.
    pub(crate) fn place_note(&mut self, id: &ObjectId, rect: &Rect) -> Result<Option<Report>, Refused> {
        let Some(frame) = self.note(id).and_then(|note| self.frame_of_note(note)) else {
            return Ok(None);
        };
        self.play(&Command::Notes(NoteCommand::Place {
            note: id.clone(),
            at: Position {
                x: rect.min.x,
                y: rect.min.y,
            },
            size: size(rect.width(), &frame),
        }))
    }

    /// Cette place pour une note dont on tire un bord, sans rien couper de son texte. Le bord d'en face ne bouge pas.
    pub(super) fn held(&self, note: &Note, rect: Rect) -> Rect {
        let asked = Note {
            size: Some(Extent {
                width: rect.width(),
                height: rect.height(),
            }),
            ..note.clone()
        };
        let most = note_frame(&asked).map_or(0.0, |frame| frame.rect.width());
        let mut own = rect;
        if most > own.width() {
            if own.min.x == note.position.x {
                own.max.x = own.min.x + most;
            } else {
                own.min.x = own.max.x - most;
            }
        }
        own
    }

    /// La note sous ce point et sa place, si une partie de son texte ne s'y lit pas.
    pub fn entire_note(&self, point: Point) -> Option<(Rect, &NoteFrame)> {
        let Some(Target::Note(rank)) = self.note_at(point) else {
            return None;
        };
        let note = self.note(&self.plan.document().notes().get(rank)?.id)?;
        let frame = self.drawn_frame(note)?;
        let placed = self.view.note(&NoteFrame {
            rect: self.rect_of_note(note)?,
            ..frame.clone()
        });
        (!placed.is_whole).then_some((placed.place, frame))
    }

    /// Ce que dit d'une note le lecteur d'écran.
    pub(super) fn spoken_note(&self, note: &Note, chosen: bool) -> String {
        // Le plan a déjà nettoyé son texte : il le demande à chaque image, pour chaque note.
        let text = self.drawn_frame(note).map(|frame| Arc::clone(&frame.text));
        let text = text.unwrap_or_else(|| kyf_model::many_lines(&note.text).into());
        note_texts::spoken(note.kind, &text, chosen)
    }
}
