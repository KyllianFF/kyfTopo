//! Les textes et les notes, à la souris et au clavier : planche 2L.

use crate::{Bench, device, document, id, trio};
use kyf_app::focus::{Mark, Target};
use kyf_app::session::{Handle, Pen, Refused};
use kyf_app::shortcuts::{Action, Arrow, Key, Mods};
use kyf_app::tools::{Button, Cursor, Effect, Input};
use kyf_app::{note_texts, texts};
use kyf_model::{Area, Document, Extent, Note, NoteKind, Position};
use kyf_scene::{Point, Rect, Shape};

fn note(name: &str, kind: NoteKind, (x, y): (f64, f64)) -> Note {
    Note {
        size: Some(Extent {
            width: 250.0,
            height: 35.0,
        }),
        ..Note::new(id(name), kind, format!("Note {name}"), Position { x, y })
    }
}

/// Le trio, une note sur le câble qui va de `a` à `b`, et un texte dans une zone.
fn noted() -> Document {
    let size = Extent {
        width: 400.0,
        height: 200.0,
    };
    let notes = vec![
        note("info", NoteKind::Info, (100.0, 50.0)),
        note("texte", NoteKind::Text, (-500.0, 300.0)),
    ];
    trio()
        .with_areas(vec![Area::new(id("z"), Position { x: -360.0, y: 320.0 }, size)])
        .and_then(|own| own.with_notes(notes))
        .unwrap()
}

fn bench(document: Document) -> Bench {
    let mut bench = Bench::new(document, 1.0);
    bench.settle();
    bench
}

fn place(bench: &Bench, name: &str) -> (f64, f64, f64) {
    let own = bench.session.note(&id(name)).unwrap();
    (own.position.x, own.position.y, own.size.unwrap().width)
}

/// Ce que l'écran montre des notes : chacune une fois.
fn shown(bench: &Bench) -> Vec<(String, Rect)> {
    let shown = bench.session.shown(5000.0, 5000.0, |_| false);
    let all = bench
        .session
        .late_notes()
        .iter()
        .chain(shown.map(|shown| shown.item));
    let all = all.filter_map(|item| match &item.shape {
        Shape::Note(frame) => Some((item.object.to_string(), frame.rect)),
        _ => None,
    });
    let mut all: Vec<_> = all.collect();
    all.sort_by(|(one, _), (other, _)| one.cmp(other));
    all
}

fn pen(effect: Effect) -> Pen {
    match effect {
        Effect::Write(pen) => pen,
        other => panic!("{other:?}"),
    }
}

#[test]
fn t_puis_un_clic_ecrit_sur_la_grille_et_rien_ne_se_pose_avant_la_fin() {
    let mut bench = bench(trio());
    assert_eq!(bench.tap(Mods::NONE, Key::Char('t')), Effect::Taken);
    assert_eq!(bench.tools.writing(), Some(NoteKind::Text));
    assert_eq!(bench.tools.cursor(&bench.session), Cursor::Text);
    bench.press(-207.0, -203.0);
    let at = bench.screen(-207.0, -203.0);
    let new = pen(bench.release_at(at, Button::Primary));
    assert_eq!(
        (new.note.clone(), new.kind, new.at, new.width),
        (None, NoteKind::Text, Point::new(-200.0, -200.0), 250.0)
    );
    assert!(bench.tools.writing().is_none(), "l'outil Sélection revient");
    assert_eq!(bench.steps(), 0);
    let done = bench.session.write(&new, "Site de Lyrane\nRez-de-chaussée");
    let own = done.unwrap().unwrap().drawn[0].clone();
    assert_eq!(bench.chosen(), [own.as_str()]);
    assert_eq!(bench.steps(), 1);
    // Elle se voit sans attendre le plan, à la hauteur de ses deux lignes.
    let (_, rect) = shown(&bench).remove(0);
    assert_eq!((rect.min, rect.width()), (Point::new(-200.0, -200.0), 250.0));
    assert!(rect.height() > 45.0, "{rect:?}");
    bench.settle();
    assert_eq!(shown(&bench), [(own.to_string(), rect)]);
}

#[test]
fn t_reprend_la_derniere_sorte_et_repose_l_outil() {
    let mut bench = bench(trio());
    assert!(bench.tools.take_note(NoteKind::Warning, &mut bench.session));
    assert_eq!(bench.tap(Mods::NONE, Key::Char('t')), Effect::Taken);
    assert!(bench.tools.writing().is_none());
    bench.tap(Mods::NONE, Key::Char('t'));
    assert_eq!(bench.tools.writing(), Some(NoteKind::Warning));
    assert_eq!(bench.tap(Mods::NONE, Key::Escape), Effect::Taken);
    assert!(bench.tools.writing().is_none() && bench.steps() == 0);
    // Une autre action repose l'outil, et Zone aussi.
    bench.tap(Mods::NONE, Key::Char('t'));
    bench.tap(Mods::NONE, Key::Char('z'));
    assert!(bench.tools.writing().is_none() && bench.tools.tracing().is_some());
    bench.tap(Mods::NONE, Key::Char('t'));
    assert!(bench.tools.tracing().is_none());
}

#[test]
fn un_texte_vide_ne_laisse_rien_et_vider_une_note_la_retire() {
    let mut bench = bench(noted());
    let new = Pen::new(NoteKind::Info, Point::default());
    assert_eq!(bench.session.write(&new, " \n ").unwrap(), None);
    assert_eq!(bench.steps(), 0);
    let (own, text) = bench.session.pen(&id("info")).unwrap();
    assert_eq!(text, "Note info");
    assert_eq!(bench.session.write(&own, &text).unwrap(), None, "rien n'a changé");
    let report = bench.session.write(&own, "").unwrap().unwrap();
    assert!(bench.session.note(&id("info")).is_none());
    let said = texts::removed(&report, bench.session.version()).unwrap();
    assert_eq!(said.to_string(), "1 note retirée.");
    assert_eq!(bench.steps(), 1);
    bench.session.undo().unwrap();
    assert!(bench.session.note(&id("info")).is_some());
}

#[test]
fn une_note_trop_longue_ne_se_coupe_pas_en_silence() {
    let mut bench = bench(noted());
    let (own, _) = bench.session.pen(&id("info")).unwrap();
    let refused: Refused = bench.session.write(&own, &"x".repeat(4_001)).unwrap_err();
    assert_eq!(
        texts::refused(&refused).to_string(),
        "Ce texte a 4\u{202f}001 signes, une note en garde 4\u{202f}000. Rien n'a changé."
    );
    assert_eq!(bench.steps(), 0);
}

/// Pendant la frappe, le champ la montre : le plan ne la montre plus, sinon l'ancienne dépasserait dessous.
#[test]
fn une_note_qui_s_ecrit_ne_se_voit_pas_deux_fois() {
    let mut bench = bench(noted());
    bench.select("info");
    assert_eq!(bench.session.handles().len(), 2);
    bench.session.set_writing(Some(&id("info")));
    assert_eq!(shown(&bench).len(), 1);
    assert!(bench.session.handles().is_empty());
    assert_ne!(
        bench.session.target_at(bench.screen(150.0, 70.0)),
        Some(Target::Note(0))
    );
    bench.session.set_writing(None);
    assert_eq!(shown(&bench).len(), 2);
}

#[test]
fn une_note_se_prend_avant_le_cable_qu_elle_couvre_et_se_deplace() {
    let mut bench = bench(noted());
    bench.click(150.0, 60.0);
    assert_eq!(bench.chosen(), ["info"]);
    assert!(
        bench.session.focus().mark(0).is_none(),
        "aucun équipement ne ressort"
    );
    bench.drag((150.0, 60.0), (193.0, 104.0));
    // Son coin va sur la grille.
    assert_eq!(place(&bench, "info"), (140.0, 100.0, 250.0));
    assert_eq!(bench.steps(), 1);
    assert_eq!(shown(&bench).len(), 2);
    bench.mods = Mods::ALT;
    bench.drag((250.0, 110.0), (259.0, 127.0));
    assert_eq!(place(&bench, "info"), (149.0, 117.0, 250.0));
    bench.mods = Mods::NONE;
    bench.settle();
    bench.arrow(Mods::NONE, Arrow::Right);
    assert_eq!(place(&bench, "info").0, 169.0);
    bench.arrow(Mods::SHIFT, Arrow::Up);
    assert_eq!(place(&bench, "info").1, 116.0);
}

#[test]
fn une_note_et_des_equipements_choisis_bougent_ensemble() {
    let mut bench = bench(noted());
    bench.select("a info");
    bench.drag((150.0, 60.0), (190.0, 60.0));
    assert_eq!(place(&bench, "info").0, 140.0);
    assert_eq!(bench.places()[0], (40.0, 10.0));
    assert_eq!(bench.steps(), 1);
}

#[test]
fn une_zone_emmene_ses_notes_et_le_dit() {
    let mut bench = bench(noted());
    bench.press(-560.0, 350.0);
    bench.move_to(-540.0, 350.0);
    bench.move_to(-520.0, 350.0);
    let (_, text) = bench.tools.following(&bench.session).unwrap();
    assert_eq!(text, "1 note suit. Alt : la zone seule.");
    bench.release(-520.0, 350.0);
    assert_eq!(place(&bench, "texte").0, -460.0);
    assert_eq!(bench.steps(), 1);
}

#[test]
fn les_deux_poignees_tiennent_la_largeur_entre_120_et_600() {
    let mut bench = bench(noted());
    bench.select("info");
    let handles = bench.session.handles();
    let own: Vec<Handle> = handles.iter().map(|(handle, _)| *handle).collect();
    assert_eq!(own, Handle::SIDES);
    let middle = 50.0 + shown(&bench)[0].1.height() / 2.0;
    bench.press(350.0, middle);
    assert_eq!(bench.tools.cursor(&bench.session), Cursor::Size(Handle::SIDES[1]));
    bench.move_to(390.0, middle);
    bench.move_to(412.0, middle);
    assert_eq!(shown(&bench)[0].1.width(), 320.0, "elle suit pendant le geste");
    bench.release(412.0, middle);
    assert_eq!(place(&bench, "info"), (100.0, 50.0, 320.0));
    assert_eq!(bench.steps(), 1);
    bench.settle();
    // À gauche, le côté droit ne bouge pas ; jamais au-delà des bornes.
    bench.drag((100.0, middle), (600.0, middle));
    assert_eq!(place(&bench, "info"), (300.0, 50.0, 120.0));
    bench.settle();
    let middle = 50.0 + shown(&bench)[0].1.height() / 2.0;
    bench.drag((420.0, middle), (1_900.0, middle));
    assert_eq!(place(&bench, "info"), (300.0, 50.0, 600.0));
    // Au clavier, d'un pas.
    bench.arrow(Mods::CTRL, Arrow::Left);
    assert_eq!(place(&bench, "info").2, 580.0);
    bench.arrow(Mods::CTRL, Arrow::Down);
    assert_eq!(place(&bench, "info"), (300.0, 50.0, 580.0));
}

/// Une carte de routage ne se fait pas plus étroite que ses lignes, et redevient étroite quand elles raccourcissent.
#[test]
fn une_carte_de_routage_suit_la_largeur_de_son_texte() {
    let mut bench = bench(noted());
    let pen = Pen::new(NoteKind::Routing, Point::new(600.0, 400.0));
    let wide = "10.20.0.0/16     192.0.2.1     vers le site de secours";
    bench.session.write(&pen, wide).unwrap();
    bench.settle();
    let own = bench.session.document().notes().last().unwrap().id.clone();
    let rect = |bench: &Bench| {
        let all = shown(bench);
        all.iter().find(|(id, _)| *id == own.as_str()).unwrap().1
    };
    let before = rect(&bench);
    assert!(before.width() > 400.0, "{before:?}");
    bench.select(own.as_str());
    let middle = before.center().y;
    bench.drag((before.min.x, middle), (before.min.x + 200.0, middle));
    let after = rect(&bench);
    let gaps = [after.min.x - before.min.x, after.max.x - before.max.x];
    assert!(
        gaps.iter().all(|gap| gap.abs() < 0.01),
        "aucun bord ne bouge : {after:?}"
    );
    bench.session.undo().unwrap();
    bench.settle();
    let (pen, _) = bench.session.pen(&own).unwrap();
    bench.session.write(&pen, "10.20.0.0/16").unwrap();
    bench.settle();
    assert!(rect(&bench).width() < 200.0, "{:?}", rect(&bench));
}

/// Une flèche d'un autre logiciel, que kyfTopo garde sans la dessiner : elle ne se choisit pas, et Suppr ne la retire pas.
#[test]
fn ce_qui_ne_se_dessine_pas_ne_se_choisit_ni_ne_se_retire() {
    let note =
        |name: &str, kind, text: &str| Note::new(id(name), kind, text, Position { x: -340.0, y: 300.0 });
    let arrow = Note {
        tip: Some(Position { x: -300.0, y: 320.0 }),
        ..note("fleche", NoteKind::Arrow, "")
    };
    let all = vec![
        arrow,
        note("vide", NoteKind::Text, " "),
        note("texte", NoteKind::Text, "Ici"),
    ];
    let size = Extent {
        width: 500.0,
        height: 300.0,
    };
    let area = Area::new(id("z"), Position { x: -300.0, y: 320.0 }, size);
    let own = trio().with_areas(vec![area]).unwrap().with_notes(all).unwrap();
    let mut bench = bench(own);
    bench.select("z");
    let content = bench.session.content(bench.session.selection());
    assert_eq!(content, [id("texte")]);
    // Ni en la nommant, ni avec tout le reste.
    bench.session.select_only([id("fleche"), id("vide"), id("texte")]);
    assert_eq!(bench.session.selection(), [id("texte")]);
    bench.session.select_all();
    assert!(!bench.session.selection().contains(&id("vide")));
    bench.tap(Mods::NONE, Key::Delete);
    let left = bench
        .session
        .document()
        .notes()
        .iter()
        .map(|note| note.id.clone());
    assert_eq!(left.collect::<Vec<_>>(), [id("fleche"), id("vide")]);
}

#[test]
fn echap_rend_sa_largeur_a_la_note() {
    let mut bench = bench(noted());
    bench.select("info");
    let middle = 50.0 + shown(&bench)[0].1.height() / 2.0;
    bench.press(350.0, middle);
    bench.move_to(500.0, middle);
    assert_eq!(bench.tap(Mods::NONE, Key::Escape), Effect::Taken);
    assert_eq!(shown(&bench)[0].1.width(), 250.0);
    assert_eq!(bench.steps(), 0);
}

#[test]
fn copier_dupliquer_et_retirer_une_note() {
    let mut bench = bench(noted());
    bench.select("info");
    let Effect::Copied { text, .. } = bench.act(Action::Copy) else {
        panic!("rien de copié");
    };
    assert!(text.contains("Note info"), "{text}");
    bench.act(Action::Paste);
    assert_eq!(bench.session.document().notes().len(), 3);
    assert!(bench.session.selected_note().is_some());
    bench.act(Action::Duplicate);
    assert_eq!(bench.session.document().notes().len(), 4);
    let Effect::Say(said) = bench.act(Action::Delete) else {
        panic!("rien de dit");
    };
    assert_eq!(said.to_string(), "1 note retirée.");
    assert_eq!(bench.session.document().notes().len(), 3);
}

#[test]
fn tout_choisir_et_un_cadre_prennent_les_notes() {
    let mut bench = bench(noted());
    bench.act(Action::SelectAll);
    assert_eq!(bench.chosen(), ["a", "b", "c", "z", "info", "texte"]);
    bench.select("");
    bench.drag((90.0, 40.0), (360.0, 100.0));
    assert_eq!(bench.chosen(), ["info"]);
    // Une forme que le plan ne dessine pas ne se choisit pas : elle s'effacerait sans se voir.
    let shape = note("forme", NoteKind::Cloud, (0.0, 0.0));
    let mut other = Bench::new(trio().with_notes(vec![shape]).unwrap(), 1.0);
    other.act(Action::SelectAll);
    assert_eq!(other.chosen(), ["a", "b", "c"]);
}

#[test]
fn un_double_clic_ou_f2_reprend_son_texte() {
    let mut bench = bench(noted());
    bench.select("info");
    assert_eq!(bench.tap(Mods::NONE, Key::F2), Effect::Rename(id("info")));
    for _ in 0..2 {
        bench.click(150.0, 60.0);
    }
    let at = bench.screen(150.0, 60.0);
    assert_eq!(bench.give(Input::DoubleClick { at }), Effect::Rename(id("info")));
}

#[test]
fn changer_de_sorte_garde_le_texte() {
    let mut bench = bench(noted());
    bench.select("info a");
    bench.session.set_note_kind(NoteKind::Routing).unwrap();
    let own = bench.session.note(&id("info")).unwrap();
    assert_eq!((own.kind, own.text.as_str()), (NoteKind::Routing, "Note info"));
    assert_eq!(bench.steps(), 1);
}

#[test]
fn en_lecture_seule_rien_ne_change() {
    let mut bench = bench(noted());
    bench.select("info");
    bench.session.freeze(true);
    let before = bench.session.version();
    assert!(bench.session.handles().is_empty());
    assert!(!bench.tools.take_note(NoteKind::Info, &mut bench.session));
    for key in [Key::Char('t'), Key::F2, Key::Delete] {
        assert!(matches!(bench.tap(Mods::NONE, key), Effect::Failed(_)), "{key:?}");
    }
    let (own, _) = bench.session.pen(&id("info")).unwrap();
    assert!(bench.session.write(&own, "autre").is_err());
    assert!(bench.session.set_note_kind(NoteKind::Text).is_err());
    assert_eq!(bench.session.version(), before);
}

#[test]
fn la_recherche_trouve_le_texte_des_notes() {
    let mut document = noted().notes().to_vec();
    document[0].text = "Accès\n  Badge requis après 19 h".to_owned();
    let mut bench = bench(trio().with_notes(document).unwrap());
    assert!(bench.session.search_notes("  ", 5).is_empty());
    let found = bench.session.search_notes("BADGE", 5);
    assert_eq!(found.len(), 1);
    assert_eq!(
        (found[0].line.as_str(), found[0].page),
        ("Badge requis après 19 h", None)
    );
    bench.session.reveal_note(&id("info"));
    assert_eq!(bench.chosen(), ["info"]);
}

#[test]
fn le_clavier_passe_par_les_notes_et_les_dit() {
    let mut bench = bench(noted());
    bench.select("info");
    let spots = bench.session.spots();
    let current = spots.current.unwrap();
    assert_eq!(current.name, "Note : info, Note info, choisie");
    bench.session.hold(&id("info"));
    let next = bench.session.spots().next.unwrap();
    assert_eq!(next.name, "Texte, Note texte");
    bench.session.hold(&id("texte"));
    bench.tap(Mods::NONE, Key::Enter);
    assert_eq!(bench.chosen(), ["texte"]);
    assert_eq!(note_texts::kind_of(NoteKind::Routing), "Note : routage");
}

#[test]
fn survoler_une_note_ne_fait_palir_personne() {
    let mut bench = bench(noted());
    let at = bench.screen(150.0, 60.0);
    bench.session.hover_at(Some(at));
    assert_eq!(bench.session.hovered(), Some(Target::Note(0)));
    assert!(!bench.session.focus().fades());
    bench.select("a info");
    assert_eq!(bench.session.focus().mark(0), Some(Mark::Selected));
}

/// Cinq mille notes, dont cent de quatre mille signes au même endroit : rien ne se fige.
#[test]
fn cinq_mille_notes_restent_fluides() {
    let notes = (0..5000).map(|rank| {
        let at = (f64::from(rank % 50) * 270.0, f64::from(rank / 50) * 60.0);
        let mut own = note(&format!("n{rank}"), NoteKind::Info, at);
        if rank % 50 == 0 {
            own.text = "mot \u{202e}".repeat(650);
        }
        own
    });
    let own = document(vec![device("a", -100.0, -100.0)], Vec::new());
    let own = own.with_notes(notes.collect()).unwrap();
    let start = std::time::Instant::now();
    let mut bench = bench(own);
    bench.press(280.0, 10.0);
    assert_eq!(bench.chosen(), ["n1"]);
    for step in 0..60 {
        bench.move_to(280.0 + f64::from(step) * 5.0, 10.0);
        assert!(bench.session.shown(1200.0, 1000.0, |_| false).count() < 2_000);
    }
    bench.release(575.0, 10.0);

    bench.act(Action::SelectAll);
    for _ in 0..5 {
        bench.arrow(Mods::NONE, Arrow::Right);
    }
    bench.settle();
    assert!(bench.session.search_notes("introuvable", 5).is_empty());
    let spent = start.elapsed();
    println!("5 000 notes : {spent:?}");
    assert!(spent.as_secs() < 20, "{spent:?}");
}
