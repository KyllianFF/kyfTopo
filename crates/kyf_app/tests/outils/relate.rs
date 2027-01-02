//! L'outil Relation : d'un équipement à l'autre, sur la même page ou non, à la souris et au clavier ; et ce qui se choisit d'un arc.

use crate::{Bench, device, id, ids, trio};
use kyf_app::focus::Target;
use kyf_app::relations::{OTHERS, WORDS, word_of};
use kyf_app::session::relations::{Relations, Strength};
use kyf_app::session::{Insets, Way};
use kyf_app::shortcuts::{Action, Key, Mods};
use kyf_app::tools::{Button, Cursor, Effect, Input, Tip, Tool};
use kyf_model::{Device, Document, Page, Relation, RelationKind};
use kyf_scene::Point;

fn said(effect: Effect) -> String {
    match effect {
        Effect::Say(notice) => notice.to_string(),
        other => panic!("{other:?}"),
    }
}

impl Bench {
    fn hint_of_relation(&self) -> String {
        self.tools.relation_hint(&self.session).unwrap().to_string()
    }

    /// Les relations : leurs deux bouts, leur sorte et leur nom.
    fn relations(&self) -> Vec<(String, RelationKind, String)> {
        let all = self.session.document().relations().iter();
        all.map(|own| (format!("{} {}", own.a, own.b), own.kind, own.name.clone()))
            .collect()
    }

    fn take(&mut self, rank: usize) -> Effect {
        self.tools.take_relation(&WORDS[rank], false, &mut self.session)
    }

    fn click_there(&mut self, x: f64, y: f64) -> Effect {
        let at = self.screen(x, y);
        self.press_at(at, Button::Primary);
        self.release_at(at, Button::Primary)
    }
}

fn related(all: &[(&str, &str, &str)]) -> Document {
    let all = all
        .iter()
        .map(|(own, a, b)| Relation::new(id(own), RelationKind::Dependency, id(a), id(b)));
    trio().with_relations(all.collect()).unwrap()
}

#[test]
fn deux_clics_font_une_relation_choisie() {
    let mut bench = Bench::new(trio(), 1.0);
    let start = bench.session.document().clone();
    assert_eq!(bench.tap(Mods::NONE, Key::Char('r')), Effect::None);
    assert_eq!(
        bench.hint_of_relation(),
        "Utilise : cliquez le premier équipement, puis le second. Échap pour renoncer."
    );
    assert_eq!(bench.tools.cursor(&bench.session), Cursor::Plug);
    bench.click(0.0, 0.0);
    assert_eq!(
        bench.hint_of_relation(),
        "A utilise… cliquez le second, ici ou sur une autre page. Échap pour renoncer."
    );
    bench.move_to(100.0, 300.0);
    let (from, tip) = bench.tools.relation_line(&bench.session).unwrap();
    assert_eq!((from, tip), (id("a"), Tip::At(bench.screen(100.0, 300.0))));
    bench.move_to(210.0, 470.0);
    let (_, tip) = bench.tools.relation_line(&bench.session).unwrap();
    assert_eq!(tip, Tip::On(id("c")));
    assert_eq!(*bench.session.document(), start);
    assert_eq!(
        said(bench.click_there(210.0, 470.0)),
        "A utilise C : relation notée."
    );
    assert!(bench.tools.relating().is_none() && bench.tools.tool() == Tool::Select);
    assert_eq!(
        bench.relations(),
        [("a c".to_owned(), RelationKind::Dependency, String::new())]
    );
    let own = bench.session.document().relations()[0].id.clone();
    assert_eq!(bench.chosen(), [own.as_str()]);
    assert_eq!(bench.session.only_relations(), [own]);
    assert_eq!(bench.steps(), 1);
    bench.act(Action::Undo);
    assert_eq!(*bench.session.document(), start);
}

/// Glisser de l'un à l'autre marche aussi. Dans le vide, le premier reste désigné ; glisser dans le vide fait glisser le plan.
#[test]
fn glisser_de_l_un_a_l_autre_marche_aussi() {
    let mut bench = Bench::new(trio(), 1.0);
    bench.take(2);
    bench.press(0.0, 0.0);
    bench.move_to(100.0, 200.0);
    bench.release(100.0, 200.0);
    assert!(bench.relations().is_empty() && bench.hint_of_relation().starts_with("A se sauvegarde vers…"));
    let view = bench.session.view();
    bench.drag((100.0, 300.0), (140.0, 340.0));
    assert!(bench.session.view() != view && bench.tools.relating().is_some());
    bench.give(Input::KeyDown {
        chord: kyf_app::shortcuts::Chord::key(Key::Escape),
        repeat: false,
    });
    assert!(bench.tools.relating().is_none());

    bench.take(2);
    bench.press(0.0, 0.0);
    bench.move_to(200.0, 65.0);
    bench.move_to(400.0, 130.0);
    let at = bench.screen(400.0, 130.0);
    assert_eq!(
        said(bench.release_at(at, Button::Primary)),
        "A se sauvegarde vers B : relation notée."
    );
    assert_eq!(
        bench.relations(),
        [("a b".to_owned(), RelationKind::DataFlow, "Sauvegarde".to_owned())]
    );
}

#[test]
fn deux_equipements_choisis_un_clic_suffit() {
    for (is_turned, ends) in [(false, "c a"), (true, "a c")] {
        let mut bench = Bench::new(trio(), 1.0);
        bench.select("c a");
        let done = bench
            .tools
            .take_relation(&OTHERS[0], is_turned, &mut bench.session);
        assert!(matches!(done, Effect::Say(_)) && bench.tools.relating().is_none());
        assert_eq!(
            bench.relations(),
            [(ends.to_owned(), RelationKind::Storage, String::new())]
        );
        // La touche reprend la dernière sorte.
        bench.select("b c");
        bench.tap(Mods::NONE, Key::Char('R'));
        assert_eq!(
            bench.relations()[1],
            ("b c".to_owned(), RelationKind::Storage, String::new())
        );
    }
    // Un seul : elle en part.
    let mut bench = Bench::new(trio(), 1.0);
    bench.select("b");
    bench.take(0);
    assert!(bench.hint_of_relation().starts_with("B utilise…") && bench.chosen().is_empty());
}

#[test]
fn un_refus_laisse_l_outil_en_main() {
    let mut bench = Bench::new(related(&[("r", "a", "b")]), 1.0);
    bench.take(0);
    bench.click(0.0, 0.0);
    assert_eq!(
        said(bench.click_there(0.0, 0.0)),
        "Une relation va d'un équipement à un autre."
    );
    assert_eq!(
        said(bench.click_there(400.0, 130.0)),
        "A utilise déjà B. Donnez un nom pour les distinguer."
    );
    assert!(bench.tools.relating().is_some());
    assert!(matches!(bench.click_there(210.0, 470.0), Effect::Say(_)));
    assert_eq!(bench.relations().len(), 2);
}

/// « R », Tab, Entrée, Tab, Entrée. Les câbles et les relations ne sont alors pas des arrêts.
#[test]
fn au_clavier_d_un_equipement_a_l_autre() {
    let mut bench = Bench::new(related(&[("r", "b", "c")]), 1.0);
    bench.session.go_to(Some(&id("a")), Insets::default());
    bench.tap(Mods::NONE, Key::Char('r'));
    assert_eq!(bench.tap(Mods::NONE, Key::Enter), Effect::None);
    let next = bench.session.stops(true).next.unwrap().id;
    assert_eq!(next, id("b"));
    bench.session.go_to(Some(&next), Insets::default());
    assert!(matches!(bench.tap(Mods::NONE, Key::Enter), Effect::Say(_)));
    assert_eq!(bench.relations().len(), 2);
}

#[test]
fn en_lecture_seule_rien_ne_se_prend() {
    let mut bench = Bench::new(trio(), 1.0);
    bench.session.freeze(true);
    assert!(!bench.session.allows(Action::Relate));
    assert!(matches!(bench.tap(Mods::NONE, Key::Char('r')), Effect::Failed(_)));
    assert!(matches!(bench.take(0), Effect::Failed(_)));
    assert!(bench.tools.relating().is_none());
}

/// Un équipement, puis un câble, passent avant ; l'arc se prend à six pixels, son mot partout.
#[test]
fn un_arc_se_choisit_d_un_clic() {
    let mut bench = Bench::new(related(&[("r", "a", "c")]), 1.0);
    let arc = bench.session.scene().relations[0].clone();
    let middle = bench.session.view().to_screen(arc.at(0.5));
    let word = arc.word.as_ref().unwrap();
    let word = bench.session.view().label(word).unwrap().place;
    let at = bench.session.view().to_screen(arc.at(0.3));
    let (next, before) = (arc.at(0.31), arc.at(0.29));
    let length = (next.x - before.x).hypot(next.y - before.y);
    let side = |away: f64| {
        let (x, y) = (-(next.y - before.y) / length, (next.x - before.x) / length);
        bench
            .session
            .target_at(Point::new(at.x + x * away, at.y + y * away))
    };
    for away in [0.0, 5.8, -5.8] {
        assert_eq!(side(away), Some(Target::Relation(0)), "{away}");
    }
    assert_eq!((side(7.0), side(-7.0)), (None, None));
    assert_eq!(bench.session.target_at(word.center()), Some(Target::Relation(0)));
    assert_eq!(
        bench.session.target_at(bench.screen(0.0, 0.0)),
        Some(Target::Device(0))
    );

    bench.press_at(middle, Button::Primary);
    bench.release_at(middle, Button::Primary);
    assert_eq!(bench.chosen(), ["r"]);
    let seen = |bench: &Bench| {
        bench
            .session
            .seen_relations()
            .iter()
            .map(|own| own.strength)
            .collect::<Vec<_>>()
    };
    assert_eq!(seen(&bench), [Strength::Chosen]);
    // Choisie, elle se voit toujours.
    bench.session.show_relations(Relations::Hidden);
    assert_eq!(seen(&bench), [Strength::Chosen]);
    bench.session.select(None);
    assert!(seen(&bench).is_empty() && bench.session.target_at(middle).is_none());

    bench.session.show_relations(Relations::All);
    bench.session.hover_at(Some(middle));
    assert!(bench.session.focus().keeps(Target::Relation(0)) && bench.session.focus().fades());
    assert!(
        bench.session.focus().keeps(Target::Device(0)) && !bench.session.focus().keeps(Target::Device(1))
    );
    bench.session.select(Some(id("r")));
    let report = bench.session.delete_selection().unwrap();
    assert_eq!(report.relations.len(), 1);
    assert!(bench.chosen().is_empty() && bench.session.document().relations().is_empty());
}

/// Le clavier s'arrête sur les relations que l'on voit, après les câbles, et dit la phrase entière.
#[test]
fn tab_s_arrete_sur_une_relation_que_l_on_voit() {
    let mut bench = Bench::new(related(&[("r", "a", "c")]), 1.0);
    bench.session.go_to(Some(&id("bc")), Insets::default());
    let spot = bench.session.spots().next.unwrap();
    assert_eq!(
        (spot.id, &*spot.name),
        (id("r"), "Relation : A utilise C. En service.")
    );
    bench.session.go_to(Some(&id("r")), Insets::default());
    assert_eq!(bench.tap(Mods::NONE, Key::Enter), Effect::None);
    assert_eq!(bench.chosen(), ["r"]);
    assert_eq!(
        bench.session.name(&id("r")).unwrap(),
        "Relation : A utilise C. En service. Choisie."
    );
    bench.session.select(None);
    bench.session.go_to(Some(&id("bc")), Insets::default());
    bench.session.show_relations(Relations::Chosen);
    assert_eq!(bench.session.spots().next, None);
    bench.session.select(Some(id("c")));
    assert_eq!(bench.session.spots().next.unwrap().id, id("r"));
}

/// Trois entre les deux mêmes : un seul arc, qui les choisit toutes.
#[test]
fn un_arc_de_trois_les_choisit_toutes() {
    let mut document = related(&[("r0", "a", "c"), ("r1", "a", "c"), ("r2", "c", "a")]);
    let mut all = document.relations().to_vec();
    for (rank, own) in all.iter_mut().enumerate() {
        own.name = format!("flux {rank}");
    }
    document = trio().with_relations(all).unwrap();
    let mut bench = Bench::new(document, 1.0);
    let middle = bench.session.scene().relations[0].at(0.5);
    bench.click(middle.x, middle.y);
    assert_eq!(bench.session.only_relations(), ids("r0 r1 r2"));
    assert_eq!(
        bench.session.name(&id("r0")).unwrap(),
        "3 relations entre A et C. Choisie."
    );
    bench.session.select(Some(id("r1")));
    assert!(bench.session.name(&id("r1")).unwrap().contains("flux 1"));
    bench.session.select_only(ids("r1 a"));
    assert!(bench.session.only_relations().is_empty());
}

fn two_pages(relations: Vec<Relation>) -> Document {
    let page = |name: &str| Page {
        id: id(name),
        name: name.to_owned(),
    };
    let on = |device: Device, page: &str| Device {
        page: Some(id(page)),
        ..device
    };
    let devices = vec![
        on(device("a", 0.0, 0.0), "p1"),
        on(device("b", 400.0, 130.0), "p1"),
        on(device("c", 0.0, 0.0), "p2"),
    ];
    let pages = vec![page("p1"), page("p2")];
    let document = Document::paged("", pages, devices, vec![]).unwrap();
    document.with_relations(relations).unwrap()
}

/// Le second équipement peut être sur une autre page : l'outil reste en main en y allant.
#[test]
fn le_second_peut_etre_sur_une_autre_page() {
    let mut bench = Bench::new(two_pages(vec![]), 1.0);
    bench.take(0);
    bench.click(0.0, 0.0);
    assert_eq!(bench.act(Action::NextPage), Effect::Window(Action::NextPage));
    let view = bench.session.view();
    bench.session.go_to_page(1);
    bench.settle();
    bench.session.set_view(view);
    assert_eq!(bench.tools.relation_line(&bench.session), None);
    assert!(bench.hint_of_relation().starts_with("A utilise…"));
    assert_eq!(said(bench.click_there(0.0, 0.0)), "A utilise C : relation notée.");
    assert_eq!(bench.relations()[0].0, "a c");
    assert_eq!(bench.session.only_relations().len(), 1);
}

/// Un clic sur le renvoi d'une relation mène à son autre équipement. Choisir la relation le montre aussi.
#[test]
fn un_clic_sur_un_renvoi_y_mene() {
    let own = Relation::new(id("r"), RelationKind::Dependency, id("a"), id("c"));
    let mut bench = Bench::new(two_pages(vec![own]), 1.0);
    for chosen in ["a", "r"] {
        bench.select(chosen);
        bench.settle();
        let [leading] = bench.session.leading_relations() else {
            panic!("{chosen}")
        };
        let frame = bench.session.view().exit(&leading.exit, true).frame.unwrap();
        bench.move_at(frame.center());
        assert_eq!(bench.tools.lead(&bench.session), Some(&id("c")));
        assert_eq!(bench.tools.cursor(&bench.session), Cursor::Point);
        bench.press_at(frame.center(), Button::Primary);
        let way = Way {
            page: 1,
            objects: vec![id("c")],
        };
        assert_eq!(bench.release_at(frame.center(), Button::Primary), Effect::Go(way));
        assert_eq!(bench.chosen(), [chosen]);
    }
    assert!(bench.session.place(&id("r")).is_some());
}

/// Chaque sorte que le format connaît est dans le menu, et s'y retrouve.
#[test]
fn le_menu_a_toutes_les_sortes() {
    let all: Vec<_> = WORDS.iter().chain(OTHERS).collect();
    assert_eq!((WORDS.len(), OTHERS.len()), (7, 8));
    for own in &all {
        assert_eq!(word_of(own.kind, own.name), Some(*own));
        assert_eq!(own.kind.is_mutual(), own.text.ends_with(" avec"), "{}", own.text);
    }
    let text = |kind, name| word_of(kind, name).unwrap().text;
    assert_eq!(text(RelationKind::DataFlow, "SQL"), "Flux vers");
    assert_eq!(text(RelationKind::DataFlow, " Sauvegarde "), "Sauvegarde vers");
    assert_eq!(text(RelationKind::Dependency, "Sauvegarde"), "Utilise");
}
