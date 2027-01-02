//! Zones, notes et relations ensemble : chacune se prend, se copie et s'efface sans que les autres l'en empêchent.

use crate::{Bench, id, trio};
use kyf_app::shortcuts::Action;
use kyf_app::tools::Effect;
use kyf_model::{Area, Document, Extent, Note, NoteKind, Position, Relation, RelationKind};
use kyf_scene::{Point, Shape};

/// Le trio dans une zone, une note à l'écart, et une relation de `a` à `c`.
fn all() -> Document {
    let size = |width, height| Extent { width, height };
    let zone = Area::new(id("z"), Position { x: 200.0, y: 235.0 }, size(900.0, 900.0));
    let note = Note {
        size: Some(size(160.0, 40.0)),
        ..Note::new(id("n"), NoteKind::Info, "ici", Position { x: 300.0, y: -150.0 })
    };
    let own = Relation {
        name: "SQL".to_owned(),
        ..Relation::new(id("r"), RelationKind::Monitoring, id("a"), id("c"))
    };
    trio()
        .with_areas(vec![zone])
        .and_then(|own| own.with_notes(vec![note]))
        .and_then(|made| made.with_relations(vec![own]))
        .unwrap()
}

fn bench() -> Bench {
    let mut bench = Bench::new(all(), 1.0);
    bench.settle();
    bench
}

fn counts(bench: &Bench) -> [usize; 5] {
    let own = bench.session.document();
    [
        own.devices().len(),
        own.links().len(),
        own.areas().len(),
        own.notes().len(),
        own.relations().len(),
    ]
}

fn said(effect: Effect) -> String {
    let Effect::Say(said) = effect else {
        panic!("rien de dit : {effect:?}")
    };
    said.to_string()
}

#[test]
fn tout_se_copie_et_se_duplique_ensemble() {
    for action in [Action::Paste, Action::Duplicate] {
        let mut bench = bench();
        bench.act(Action::SelectAll);
        bench.act(Action::Copy);
        bench.act(action);
        assert_eq!(counts(&bench), [6, 4, 2, 2, 2], "{action:?}");
        let document = bench.session.document();
        let copy = &document.relations()[1];
        assert_eq!((copy.kind, &*copy.name), (RelationKind::Monitoring, "SQL"));
        assert!(copy.a != id("a") && document.device(&copy.a).is_some());
        assert_eq!(bench.steps(), 1);
        bench.act(Action::Undo);
        assert_eq!(*bench.session.document(), all());
    }
}

/// Ce qui part se dit en entier, et revient d'un seul pas.
#[test]
fn chaque_suppression_dit_tout_ce_qui_part() {
    let cases = [
        ("r", "a surveille c : relation retirée."),
        (
            "r n z",
            "a surveille c : relation retirée. 1 zone est retirée aussi. 1 note retirée.",
        ),
        (
            "r ab z",
            "1 câble et 1 relation retirés. 1 zone est retirée aussi.",
        ),
        ("a n", "a retiré, avec 1 câble et 1 relation. 1 note retirée."),
        (
            "z n",
            "Zone sans nom retirée. Ce qu'elle contenait reste. 1 note retirée.",
        ),
    ];
    for (chosen, wanted) in cases {
        let mut bench = bench();
        bench.select(chosen);
        let text = said(bench.act(Action::Delete));
        assert_eq!(text.to_lowercase(), wanted.to_lowercase(), "{chosen}");
        bench.act(Action::Undo);
        assert_eq!(*bench.session.document(), all(), "{chosen}");
    }
}

/// Une note posée sur un arc se prend d'abord ; à côté, l'arc se prend, même au milieu d'une zone.
#[test]
fn la_note_se_prend_avant_l_arc_et_l_arc_avant_la_zone() {
    let mut bench = bench();
    let arc = bench.session.scene().relations[0].clone();
    let shown = |share: f64| {
        let [a, b] = arc.centers;
        let mid = arc.bend;
        let part = |a: f64, m: f64, b: f64| {
            (1.0 - share).powi(2) * a + 2.0 * (1.0 - share) * share * m + share * share * b
        };
        Point::new(part(a.x, mid.x, b.x), part(a.y, mid.y, b.y))
    };
    let at = shown(0.3);
    bench.click(at.x, at.y);
    assert_eq!(bench.chosen(), ["r"]);
    bench.select("n");
    let middle = bench.session.note(&id("n")).unwrap().position;
    // La note vient sur l'arc.
    bench.drag((middle.x + 80.0, middle.y + 20.0), (at.x, at.y));
    bench.settle();
    bench.select("");
    bench.click(at.x, at.y);
    assert_eq!(bench.chosen(), ["n"]);
    // Son mot, lui, ne passe pas sous la note.
    let scene = bench.session.scene();
    let note = scene.items.iter().find_map(|item| match &item.shape {
        Shape::Note(note) => Some(note.rect),
        _ => None,
    });
    let word = scene.relations[0].word.as_ref();
    assert!(word.is_none_or(|word| !word.area(1.0).intersects(&note.unwrap())));
}
