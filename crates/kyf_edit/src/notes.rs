//! Les textes et les notes : en poser, les écrire, et changer leur largeur ou leur sorte.

use crate::{Counted, Ids, Refusal, Report, Transaction, add, shift};
use kyf_model::{
    Change, Document, Extent, MAX_NOTE, MAX_SIDE, MIN_SIDE, Note, NoteKind, ObjectId, Patch, Position,
    many_lines,
};
use std::ops::RangeInclusive;

/// Les largeurs que l'on donne à une note. Un fichier peut en avoir d'autres : elles restent telles quelles.
pub const NOTE_WIDTHS: RangeInclusive<f64> = 120.0..=600.0;

/// Ce qui est voulu d'un texte ou d'une note. Les déplacer, les copier et les retirer se demandent comme pour un équipement. La hauteur
/// suit le texte : celle que l'on donne est gardée pour savoir où est leur centre.
#[derive(Clone, Debug, PartialEq)]
pub enum NoteCommand {
    /// Pose une note, au-dessus des autres. Sans texte, rien ne se pose.
    Add {
        /// Ce qu'elle est.
        kind: NoteKind,
        /// Son texte.
        text: String,
        /// Son coin en haut à gauche. Hors du plan, il est ramené au bord.
        at: Position,
        /// Sa largeur, ramenée à [`NOTE_WIDTHS`], et la hauteur de son texte.
        size: Extent,
    },
    /// Change son texte. Vide, elle s'en va.
    Write {
        /// La note.
        note: ObjectId,
        /// Le texte voulu : voir [`many_lines`].
        text: String,
        /// Sa largeur et la hauteur du nouveau texte.
        size: Extent,
    },
    /// Change sa largeur, et sa place avec : un bord reste où il est.
    Place {
        /// La note.
        note: ObjectId,
        /// Son coin en haut à gauche.
        at: Position,
        /// Sa largeur, ramenée à [`NOTE_WIDTHS`], et la hauteur de son texte.
        size: Extent,
    },
    /// Change la sorte de notes, sans toucher à leur texte.
    Kind {
        /// Les objets choisis. Ce qui n'est ni un texte ni une note ne change pas.
        objects: Vec<ObjectId>,
        /// La sorte voulue.
        kind: NoteKind,
    },
}

/// Vrai pour ce qui s'écrit sur le plan : ni une forme, ni une flèche, ni une image.
pub fn is_written(kind: NoteKind) -> bool {
    matches!(
        kind,
        NoteKind::Text | NoteKind::Note | NoteKind::Info | NoteKind::Warning | NoteKind::Routing
    )
}

pub(crate) fn plan(
    document: &Document,
    command: &NoteCommand,
    ids: &mut Ids,
) -> Result<Transaction, Refusal> {
    match command {
        NoteCommand::Add { kind, text, at, size } => {
            shift::readable(*at)?;
            let (text, size) = (written(text)?, new_size(*size)?);
            if text.is_empty() {
                return Ok(Transaction::default());
            }
            add::room(document, &[(Counted::Notes, 1)])?;
            let id = ids.draw("n", &mut Ids::taken(document));
            let place = shift::place(Position::default(), *at);
            let note = Note {
                size: Some(size),
                ..Note::new(id, *kind, text, place)
            };
            Ok(Transaction {
                report: Report {
                    drawn: vec![note.id.clone()],
                    ..Report::default()
                },
                patch: Patch {
                    notes: add::after(document.notes().len(), vec![note]),
                    ..Patch::default()
                },
            })
        }
        NoteCommand::Write { note, text, size } => {
            let (rank, before) = find(document, note)?;
            let text = written(text)?;
            if text.is_empty() {
                let mut done = only(vec![Change::removed(rank, before.clone())]);
                done.report.notes = 1;
                return Ok(done);
            }
            // Le même à l'œil : ce qu'un autre logiciel a écrit reste tel quel.
            if text == many_lines(&before.text) {
                return Ok(Transaction::default());
            }
            let after = Note {
                text,
                size: Some(readable(*size)?),
                ..before.clone()
            };
            Ok(only(vec![Change::replaced(rank, before.clone(), after)]))
        }
        NoteCommand::Place { note, at, size } => {
            shift::readable(*at)?;
            let (rank, before) = find(document, note)?;
            let after = Note {
                position: shift::place(Position::default(), *at),
                size: Some(new_size(*size)?),
                ..before.clone()
            };
            // La hauteur seule n'est pas un changement : elle ne se voit pas.
            let width = |note: &Note| note.size.map(|size| size.width);
            if after.position == before.position && width(&after) == width(before) {
                return Ok(Transaction::default());
            }
            Ok(only(vec![Change::replaced(rank, before.clone(), after)]))
        }
        NoteCommand::Kind { objects, kind } => {
            let chosen = crate::chosen(document, objects)?;
            let notes = document.notes().iter().enumerate();
            let notes = notes.filter(|(_, note)| {
                chosen.contains(&note.id) && note.kind != *kind && is_written(note.kind) && is_written(*kind)
            });
            let notes = notes.map(|(rank, before)| {
                let after = Note {
                    kind: *kind,
                    ..before.clone()
                };
                Change::replaced(rank, before.clone(), after)
            });
            Ok(only(notes.collect()))
        }
    }
}

fn only(notes: Vec<Change<Note>>) -> Transaction {
    Transaction {
        patch: Patch {
            notes,
            ..Patch::default()
        },
        ..Transaction::default()
    }
}

/// Le texte tel qu'il est gardé. Trop long, il est refusé entier : rien n'est coupé en silence.
fn written(text: &str) -> Result<String, Refusal> {
    let text = many_lines(text);
    let count = text.chars().count();
    if count > MAX_NOTE {
        return Err(Refusal::NoteTooLong { count });
    }
    Ok(text)
}

/// La taille, au millionième comme une place, dans les bornes du fichier.
fn readable(size: Extent) -> Result<Extent, Refusal> {
    if !(size.width.is_finite() && size.height.is_finite()) {
        return Err(Refusal::InvalidShift);
    }
    let side = |side: f64| (side.clamp(MIN_SIDE, MAX_SIDE) * 1e6).round() / 1e6;
    Ok(Extent {
        width: side(size.width),
        height: side(size.height),
    })
}

fn new_size(size: Extent) -> Result<Extent, Refusal> {
    let size = readable(size)?;
    Ok(Extent {
        width: size.width.clamp(*NOTE_WIDTHS.start(), *NOTE_WIDTHS.end()),
        ..size
    })
}

fn find<'a>(document: &'a Document, id: &ObjectId) -> Result<(usize, &'a Note), Refusal> {
    let mut notes = document.notes().iter().enumerate();
    let found = notes.find(|(_, note)| note.id == *id);
    found.ok_or_else(|| Refusal::UnknownObject(id.clone()))
}
