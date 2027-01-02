//! Les textes et les notes : les poser, les écrire, leur largeur, leur sorte, et ce qui les suit.
#![allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]

use kyf_edit::{Clip, Command, Ids, NoteCommand, Refusal, Transaction, plan};
use kyf_model::{
    Counted, Document, Extent, MAX_COORDINATE, MAX_NOTE, MAX_OBJECTS, NOTE_WIDTH, Note, NoteKind, ObjectId,
    Position,
};
use std::sync::Arc;

fn id(text: &str) -> ObjectId {
    ObjectId::new(text)
}

fn at(x: f64, y: f64) -> Position {
    Position { x, y }
}

fn size(width: f64, height: f64) -> Extent {
    Extent { width, height }
}

/// Une note d'information, et une flèche venue d'un autre logiciel.
fn document() -> Document {
    let arrow = Note {
        tip: Some(at(90.0, 0.0)),
        ..Note::new(id("fleche"), NoteKind::Arrow, "", at(0.0, 0.0))
    };
    let info = Note::new(id("n"), NoteKind::Info, "Badge\nau poste", at(10.0, 20.0));
    let bare = Document::new("", Vec::new(), Vec::new()).unwrap();
    bare.with_notes(vec![arrow, info]).unwrap()
}

fn planned(document: &Document, command: NoteCommand) -> Transaction {
    plan(document, &Command::Notes(command), &mut Ids::seeded(1)).unwrap()
}

fn done(document: &Document, command: NoteCommand) -> Document {
    document.apply(&planned(document, command).patch).unwrap()
}

fn add(text: &str) -> NoteCommand {
    NoteCommand::Add {
        kind: NoteKind::Routing,
        text: text.to_owned(),
        at: at(40.0, 60.0),
        size: size(NOTE_WIDTH, 52.0),
    }
}

fn write(text: &str) -> NoteCommand {
    NoteCommand::Write {
        note: id("n"),
        text: text.to_owned(),
        size: size(NOTE_WIDTH, 34.0),
    }
}

#[test]
fn une_note_arrive_au_dessus_avec_son_texte_et_repart_d_un_pas() {
    let start = document();
    let new = planned(&start, add("10.0.10.0/24\tSW-Core\n0.0.0.0/0\t10.0.99.2\n"));
    let next = start.apply(&new.patch).unwrap();
    let own = next.notes().last().unwrap();
    assert_eq!(new.report.drawn, std::slice::from_ref(&own.id));
    assert!(own.id.as_str().starts_with("n_"));
    assert_eq!(own.text, "10.0.10.0/24  SW-Core\n0.0.0.0/0     10.0.99.2");
    assert_eq!(
        (own.kind, own.position, own.size),
        (NoteKind::Routing, at(40.0, 60.0), Some(size(250.0, 52.0)))
    );
    assert_eq!(next.apply(&new.patch.reversed()).unwrap(), start);
}

#[test]
fn neuve_et_vide_rien_ne_se_pose() {
    for text in ["", "  \n \n", "\u{202e}\u{200b}"] {
        let new = planned(&document(), add(text));
        assert!(new.patch.is_empty() && new.report.drawn.is_empty(), "{text:?}");
    }
}

#[test]
fn un_texte_vide_retire_la_note_et_cela_s_annule() {
    let start = document();
    let gone = planned(&start, write(" \n"));
    let next = start.apply(&gone.patch).unwrap();
    assert_eq!((next.notes().len(), gone.report.notes), (1, 1));
    assert_eq!(next.apply(&gone.patch.reversed()).unwrap(), start);
}

#[test]
fn ecrire_ne_change_que_le_texte_et_le_redire_ne_fait_rien() {
    let start = document();
    let next = done(&start, write("Badge au poste\u{202e}\r\nde garde"));
    assert_eq!(next.notes()[1].text, "Badge au poste\nde garde");
    assert_eq!(next.notes()[1].position, start.notes()[1].position);
    assert!(planned(&start, write("Badge\r\nau poste ")).patch.is_empty());
    let lost = NoteCommand::Write {
        note: id("parti"),
        text: "x".to_owned(),
        size: size(250.0, 34.0),
    };
    let refused = plan(&start, &Command::Notes(lost), &mut Ids::seeded(1));
    assert_eq!(refused.unwrap_err(), Refusal::UnknownObject(id("parti")));
}

#[test]
fn quatre_mille_signes_passent_et_un_de_plus_est_refuse_entier() {
    let start = document();
    let most = "é".repeat(MAX_NOTE);
    assert_eq!(done(&start, write(&most)).notes()[1].text, most);
    for command in [write(&format!("{most}é")), add(&format!("{most}é"))] {
        let refused = plan(&start, &Command::Notes(command), &mut Ids::seeded(1)).unwrap_err();
        assert_eq!(refused, Refusal::NoteTooLong { count: MAX_NOTE + 1 });
        assert_eq!(refused.code(), "EDT-046");
    }
}

#[test]
fn la_largeur_va_de_cent_vingt_a_six_cents() {
    let start = document();
    let place = |x: f64, width: f64| NoteCommand::Place {
        note: id("n"),
        at: at(x, 20.0),
        size: size(width, 34.0),
    };
    for (asked, kept) in [(3.0, 120.0), (300.0, 300.0), (1e9, 600.0)] {
        let next = done(&start, place(10.0, asked));
        assert_eq!(next.notes()[1].size.unwrap().width, kept);
        assert_eq!(next.notes()[1].text, start.notes()[1].text);
    }
    assert_eq!(
        done(&start, place(1e9, 200.0)).notes()[1].position.x,
        MAX_COORDINATE
    );
    let lost = Command::Notes(place(0.0, f64::NAN));
    let refused = plan(&start, &lost, &mut Ids::seeded(1)).unwrap_err();
    assert_eq!(refused, Refusal::InvalidShift);
}

#[test]
fn changer_de_sorte_garde_le_texte_et_laisse_les_formes() {
    let start = document();
    let command = NoteCommand::Kind {
        objects: vec![id("n"), id("fleche")],
        kind: NoteKind::Warning,
    };
    let next = done(&start, command.clone());
    assert_eq!(next.notes()[0], start.notes()[0]);
    assert_eq!(
        (next.notes()[1].kind, &next.notes()[1].text),
        (NoteKind::Warning, &start.notes()[1].text)
    );
    assert!(planned(&next, command).patch.is_empty());
}

#[test]
fn une_note_se_copie_se_double_se_deplace_et_se_retire() {
    let start = document();
    let clip = Clip::copy(&start, &[id("n")]).unwrap().unwrap();
    assert_eq!((clip.count(), &*clip.text()), (1, "Badge\nau poste"));
    let all = |command: Command| {
        let done = plan(&start, &command, &mut Ids::seeded(1)).unwrap();
        start.apply(&done.patch).unwrap()
    };
    let (clip, by) = (Arc::new(clip), at(500.0, 0.0));
    let pasted = all(Command::Paste { clip, by });
    assert_eq!(pasted.notes()[2].position, at(510.0, 20.0));
    let objects = vec![id("n")];
    let double = all(Command::Duplicate {
        objects: objects.clone(),
    });
    assert_eq!(double.notes().len(), 3);
    assert_ne!(double.notes()[2].position, start.notes()[1].position);
    let moved = all(Command::Move {
        objects: objects.clone(),
        by: at(5.0, 6.0),
    });
    assert_eq!(moved.notes()[1].position, at(15.0, 26.0));
    let gone = all(Command::Delete { objects });
    assert_eq!(gone.notes(), &start.notes()[..1]);
}

#[test]
fn un_schema_plein_refuse_une_note_de_plus() {
    let many =
        (0..MAX_OBJECTS).map(|rank| Note::new(id(&format!("n{rank}")), NoteKind::Text, "x", at(0.0, 0.0)));
    let full = Document::default().with_notes(many.collect()).unwrap();
    let refused = plan(&full, &Command::Notes(add("x")), &mut Ids::seeded(1));
    let most = MAX_OBJECTS;
    let what = Counted::Notes;
    assert_eq!(refused.unwrap_err(), Refusal::TooMany { what, most });
}
