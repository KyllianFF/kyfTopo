//! Le clavier : les critères 7, 8 et 10 à 13 de la spécification, et Tab.

use crate::{Bench, device, document, id, ids, link, trio};
use kyf_app::samples;
use kyf_app::session::Insets;
use kyf_app::shortcuts::{Action, Arrow, Key, Mods};
use kyf_app::tools::{Button, Effect, Input};
use kyf_model::{Device, Position};
use kyf_scene::Point;

const RIGHT: Key = Key::Arrow(Arrow::Right);

/// Critère 7.
#[test]
fn les_fleches_deplacent_de_vingt_ou_de_un() {
    let mut bench = Bench::new(trio(), 1.0);
    bench.select("a c");
    bench.arrow(Mods::NONE, Arrow::Right);
    bench.arrow(Mods::NONE, Arrow::Down);
    bench.arrow(Mods::SHIFT, Arrow::Left);
    bench.arrow(Mods::SHIFT, Arrow::Up);
    assert_eq!(bench.places(), [(19.0, 19.0), (400.0, 130.0), (229.0, 489.0)]);
    // Quatre appuis, quatre pas.
    assert_eq!(bench.steps(), 4);
}

/// Critère 7, suite. L'écran suit pendant que la touche est tenue.
#[test]
fn une_fleche_tenue_ne_fait_qu_un_pas() {
    let mut bench = Bench::new(trio(), 1.0);
    bench.select("a");
    bench.key(Mods::NONE, RIGHT);
    for times in 1..=10 {
        assert_eq!(
            bench.session.live().unwrap().by(),
            Point::new(20.0 * f64::from(times), 0.0)
        );
        bench.repeat(Mods::NONE, RIGHT);
        bench.tick(0.016);
    }
    assert_eq!(bench.places()[0], (0.0, 0.0));
    bench.give(Input::KeyUp(RIGHT));
    assert_eq!((bench.places()[0], bench.steps()), ((220.0, 0.0), 1));
    bench.arrow(Mods::NONE, Arrow::Right);
    assert_eq!((bench.places()[0], bench.steps()), ((240.0, 0.0), 2));
}

#[test]
fn deux_fleches_tenues_ensemble_font_un_seul_geste() {
    let mut bench = Bench::new(trio(), 1.0);
    bench.select("a");
    bench.key(Mods::NONE, RIGHT);
    bench.key(Mods::NONE, Key::Arrow(Arrow::Down));
    bench.give(Input::KeyUp(RIGHT));
    assert!(bench.session.dragged().is_some());
    bench.repeat(Mods::SHIFT, Key::Arrow(Arrow::Down));
    bench.give(Input::KeyUp(Key::Arrow(Arrow::Down)));
    assert_eq!((bench.places()[0], bench.steps()), ((20.0, 21.0), 1));
}

#[test]
fn echap_ou_la_fenetre_perdue_abandonne_une_fleche_tenue() {
    for lost in [false, true] {
        let mut bench = Bench::new(trio(), 1.0);
        bench.select("a");
        bench.key(Mods::NONE, RIGHT);
        let effect = if lost {
            bench.give(Input::FocusLost)
        } else {
            bench.key(Mods::NONE, Key::Escape)
        };
        assert_eq!(effect, Effect::Taken);
        // La touche est encore tenue : ses répétitions ne recommencent rien.
        bench.repeat(Mods::NONE, RIGHT);
        bench.give(Input::KeyUp(RIGHT));
        assert_eq!((bench.places()[0], bench.steps()), ((0.0, 0.0), 0));
        assert_eq!(bench.chosen(), ["a"]);
    }
}

/// Une autre action termine d'abord le déplacement : rien ne se perd.
#[test]
fn une_autre_action_termine_d_abord_la_fleche() {
    let mut bench = Bench::new(trio(), 1.0);
    bench.select("a");
    bench.key(Mods::NONE, RIGHT);
    assert!(matches!(bench.key(Mods::NONE, Key::Delete), Effect::Say(_)));
    assert_eq!(bench.session.document().devices().len(), 2);
    // La flèche est encore tenue, mais plus rien n'est choisi : le plan ne part pas pour autant.
    let view = bench.session.view();
    bench.repeat(Mods::NONE, RIGHT);
    assert_eq!(bench.session.view(), view);
    assert_eq!(bench.steps(), 2);
    let mut bench = Bench::new(trio(), 1.0);
    bench.select("a");
    bench.key(Mods::NONE, RIGHT);
    bench.click(400.0, 130.0);
    assert_eq!((bench.places()[0], bench.chosen()), ((20.0, 0.0), vec!["b"]));
}

#[test]
fn les_fleches_sans_equipement_a_deplacer() {
    let mut bench = Bench::new(trio(), 2.0);
    let before = bench.session.view().origin;
    bench.key(Mods::NONE, RIGHT);
    bench.repeat(Mods::NONE, RIGHT);
    bench.give(Input::KeyUp(RIGHT));
    bench.arrow(Mods::SHIFT, Arrow::Up);
    let after = bench.session.view().origin;
    // Des pixels d'écran : la moitié à 200 %.
    assert_eq!((after.x - before.x, after.y - before.y), (80.0, -200.0));
    // Un câble seul, ou un équipement verrouillé : rien ne bouge, plan compris.
    bench.select("ab");
    bench.arrow(Mods::NONE, Arrow::Right);
    assert_eq!((bench.session.view().origin, bench.steps()), (after, 0));
    let locked = Device {
        locked: true,
        ..device("a", 0.0, 0.0)
    };
    let mut bench = Bench::new(document(vec![locked], Vec::new()), 1.0);
    bench.select("a");
    bench.arrow(Mods::NONE, Arrow::Right);
    assert_eq!((bench.places()[0], bench.steps()), ((0.0, 0.0), 0));
}

/// Critère 8, aux flèches : kyfRev oublie alors les points de passage.
#[test]
fn les_points_de_passage_suivent_aussi_aux_fleches() {
    let mut ab = link("ab", "a", "b");
    ab.waypoints = vec![Position { x: 200.0, y: 300.0 }];
    let start = document(trio().devices().to_vec(), vec![ab]);
    let place = |bench: &Bench| bench.session.document().links()[0].waypoints[0];
    let mut bench = Bench::new(start.clone(), 1.0);
    bench.select("a");
    bench.arrow(Mods::NONE, Arrow::Right);
    assert_eq!(place(&bench), Position { x: 200.0, y: 300.0 });
    let mut bench = Bench::new(start, 1.0);
    bench.select("a b");
    bench.arrow(Mods::NONE, Arrow::Right);
    bench.arrow(Mods::SHIFT, Arrow::Down);
    assert_eq!(place(&bench), Position { x: 220.0, y: 301.0 });
}

fn said(effect: &Effect) -> String {
    match effect {
        Effect::Say(notice) => notice.to_string(),
        other => panic!("{other:?}"),
    }
}

/// Critères 11 et 12.
#[test]
fn supprimer_dit_ce_qui_part_et_le_message_vaut_jusqu_a_l_action_suivante() {
    let mut bench = Bench::new(trio(), 1.0);
    let start = bench.session.document().clone();
    bench.select("b");
    let effect = bench.tap(Mods::NONE, Key::Delete);
    assert_eq!(said(&effect), "B retiré, avec 2 câbles.");
    let Effect::Say(notice) = effect else { return };
    assert_eq!(notice.name.as_deref(), Some("B"));
    assert_eq!(notice.undoes, Some(bench.session.version()));
    bench.act(Action::Undo);
    assert_eq!(bench.session.document(), &start);
    // Ce qui revient n'est pas choisi.
    assert!(bench.chosen().is_empty());
    assert_ne!(notice.undoes, Some(bench.session.version()));

    // Deux équipements reliés entre eux : leur câble compte une fois, même choisi.
    bench.select("a ab b");
    assert_eq!(
        said(&bench.tap(Mods::NONE, Key::Backspace)),
        "2 équipements retirés, avec 2 câbles."
    );
    assert!(bench.chosen().is_empty());
    bench.act(Action::Undo);
    bench.select("ab");
    assert_eq!(said(&bench.act(Action::Delete)), "Câble entre A et B retiré.");
    bench.act(Action::Undo);
    bench.session.select(None);
    assert_eq!(bench.tap(Mods::NONE, Key::Delete), Effect::None);
    bench.select("a");
    assert_eq!(said(&bench.act(Action::Delete)), "A retiré, avec 1 câble.");
}

/// Le choix courant demeure, moins ce qui a disparu : ce qui se supprime ensuite est toujours ce que l'on voit choisi.
#[test]
fn annuler_et_retablir_gardent_le_choix_courant() {
    let mut bench = Bench::new(trio(), 1.0);
    bench.select("a");
    bench.arrow(Mods::NONE, Arrow::Right);
    bench.select("b ab");
    bench.tap(Mods::CTRL, Key::Char('z'));
    assert_eq!((bench.places()[0], bench.chosen()), ((0.0, 0.0), vec!["b", "ab"]));
    bench.tap(Mods::CTRL, Key::Char('y'));
    assert_eq!(bench.chosen(), ["b", "ab"]);
    bench.select("b");
    let effect = bench.tap(Mods::NONE, Key::Delete);
    assert_eq!(said(&effect), "B retiré, avec 2 câbles.");
    bench.tap(Mods::CTRL, Key::Char('z'));
    // Rétablir une suppression retire du choix ce qui repart, et rien d'autre.
    bench.select("c bc b a");
    bench.tap(Mods::CTRL, Key::Char('y'));
    assert_eq!(bench.chosen(), ["c", "a"]);
}

#[test]
fn un_equipement_verrouille_ne_s_efface_pas_et_le_message_le_dit() {
    let mut devices = trio().devices().to_vec();
    devices[0].locked = true;
    let mut bench = Bench::new(document(devices, trio().links().to_vec()), 1.0);
    bench.select("a");
    let effect = bench.tap(Mods::NONE, Key::Delete);
    assert_eq!(said(&effect), "« A » est verrouillé : il ne s'efface pas.");
    assert!(matches!(effect, Effect::Say(notice) if notice.undoes.is_none()));
    assert_eq!((bench.steps(), bench.chosen()), (0, vec!["a"]));
    bench.session.select_all();
    let effect = bench.tap(Mods::NONE, Key::Delete);
    let text = "2 équipements retirés, avec 2 câbles. « A » est verrouillé : il ne s'efface pas.";
    assert_eq!(said(&effect), text);
    assert_eq!((bench.steps(), bench.chosen()), (1, vec!["a"]));
}

/// Critère 13.
#[test]
fn deux_cents_pas_s_annulent_au_clavier() {
    let mut bench = Bench::new(trio(), 1.0);
    bench.select("a");
    for _ in 0..201 {
        bench.arrow(Mods::SHIFT, Arrow::Right);
    }
    let last = bench.session.document().clone();
    bench.key(Mods::CTRL, Key::Char('z'));
    for _ in 0..299 {
        bench.repeat(Mods::CTRL, Key::Char('z'));
    }
    assert_eq!(bench.places()[0], (1.0, 0.0));
    for _ in 0..300 {
        bench.key(Mods::CTRL, Key::Char('y'));
    }
    assert_eq!(bench.session.document(), &last);
}

#[test]
fn pendant_un_glissement_seuls_echap_et_le_zoom_agissent() {
    let mut bench = Bench::new(trio(), 1.0);
    bench.press(0.0, 0.0);
    bench.move_to(100.0, 0.0);
    for (mods, key) in [
        (Mods::CTRL, Key::Char('z')),
        (Mods::CTRL, Key::Char('a')),
        (Mods::NONE, Key::Delete),
        (Mods::NONE, Key::Char('h')),
        (Mods::NONE, Key::Enter),
        (Mods::NONE, Key::Menu),
        (Mods::NONE, RIGHT),
        (Mods::NONE, Key::Space),
    ] {
        assert_eq!(bench.tap(mods, key), Effect::None, "{key:?}");
        assert_eq!(bench.session.dragged(), Some(Point::new(100.0, 0.0)));
        assert_eq!(bench.chosen(), ["a"]);
    }
    bench.key(Mods::NONE, Key::Char('+'));
    assert_eq!(bench.session.view().zoom, 1.25);
    let at = Point::new(700.0, 500.0);
    bench.release_at(at, Button::Primary);
    assert_eq!(bench.steps(), 1);
}

#[test]
fn ctrl_a_prend_les_equipements_sans_les_cables() {
    let mut bench = Bench::new(trio(), 1.0);
    bench.select("bc");
    bench.key(Mods::CTRL, Key::Char('a'));
    assert_eq!(bench.chosen(), ["a", "b", "c"]);
}

/// Les noms lus d'un bout à l'autre du plan, par Tab.
fn walk(bench: &mut Bench) -> Vec<String> {
    let mut names = Vec::new();
    let mut spot = bench.session.spots().current;
    while let Some(here) = spot {
        bench.session.go_to(Some(&here.id), Insets::default());
        names.push(here.id.as_str().to_owned());
        let spots = bench.session.spots();
        assert_eq!(spots.current.as_ref().map(|spot| &spot.id), Some(&here.id));
        // Le suivant ramène ici.
        if let Some(next) = &spots.next {
            bench.session.go_to(Some(&next.id), Insets::default());
            assert_eq!(bench.session.spots().previous.map(|spot| spot.id), Some(here.id));
        }
        spot = spots.next;
    }
    names
}

#[test]
fn tab_suit_les_rangees_puis_les_cables_et_sort_du_plan() {
    let devices = vec![
        device("e", 0.0, 300.0),
        device("c", 500.0, 12.0),
        device("a", -200.0, 9.0),
        // Un peu plus bas que ses voisins : la même rangée.
        device("b", 100.0, 0.0),
        device("d", 900.0, 5.0),
    ];
    let links = vec![link("de", "d", "e"), link("ba", "b", "a"), link("ce", "c", "e")];
    let mut bench = Bench::new(document(devices, links), 1.0);
    assert_eq!(walk(&mut bench), ["a", "b", "c", "d", "e", "ba", "ce", "de"]);
    // Au bout, plus rien : Tab sort.
    assert!(bench.session.spots().next.is_none());
}

#[test]
fn tab_atteint_tout_ce_qui_se_dessine() {
    for start in [
        samples::siege().unwrap(),
        samples::bundles().unwrap(),
        samples::generated(50).unwrap(),
    ] {
        let mut bench = Bench::new(start, 1.0);
        let names = walk(&mut bench);
        assert!(names.len() > bench.session.document().devices().len());
        let mut once = names.clone();
        once.sort();
        once.dedup();
        assert_eq!(once.len(), names.len());
    }
}

#[test]
fn chaque_objet_se_dit_et_se_choisit_au_clavier() {
    let mut core = Device {
        address: Some("10.0.99.1".to_owned()),
        ..Device::new(id("core"), "switch-coeur", "SW-Core", Position { x: 0.0, y: 0.0 })
    };
    core.locked = true;
    let start = document(vec![core, device("b", 300.0, 0.0)], vec![link("l", "core", "b")]);
    let mut bench = Bench::new(start, 1.0);
    // Sans le clavier, une seule zone.
    let spots = bench.session.spots();
    assert!(spots.previous.is_none() && spots.next.is_none());
    let core = spots.current.unwrap();
    assert_eq!(core.name, "SW-Core, Switch de cœur (core), 10.0.99.1, verrouillé");
    bench.key(Mods::NONE, Key::Enter);
    assert!(bench.chosen().is_empty());

    bench.session.go_to(Some(&core.id), Insets::default());
    bench.key(Mods::NONE, Key::Enter);
    let spots = bench.session.spots();
    assert_eq!(bench.chosen(), ["core"]);
    let name = spots.current.unwrap().name;
    assert_eq!(
        name,
        "SW-Core, Switch de cœur (core), 10.0.99.1, verrouillé, choisi"
    );
    // Espace choisit en se relâchant, sauf si elle a servi à déplacer le plan.
    bench.session.go_to(Some(&id("b")), Insets::default());
    bench.key(Mods::NONE, Key::Space);
    assert_eq!(bench.chosen(), ["core"]);
    bench.click(-90.0, -90.0);
    bench.give(Input::KeyUp(Key::Space));
    assert_eq!(bench.chosen(), ["core"]);
    // Échap y renonce, même tenue ensuite.
    bench.key(Mods::NONE, Key::Space);
    bench.key(Mods::NONE, Key::Escape);
    bench.repeat(Mods::NONE, Key::Space);
    bench.give(Input::KeyUp(Key::Space));
    assert_eq!(bench.chosen(), ["core"]);
    bench.tap(Mods::NONE, Key::Space);
    assert_eq!(bench.chosen(), ["b"]);
    let cable = bench.session.spots().next.unwrap();
    assert_eq!(cable.name, "Câble entre SW-Core et B, cuivre");
    bench.session.go_to(Some(&cable.id), Insets::default());
    bench.key(Mods::CTRL, Key::Enter);
    assert_eq!(bench.chosen(), ["b", "l"]);
    bench.key(Mods::SHIFT, Key::Enter);
    assert_eq!(bench.chosen(), ["b"]);
    // Le menu s'ouvre sous l'objet qui a le clavier, choisi d'abord.
    let place = bench.session.place(&cable.id).unwrap();
    let at = Point::new(place.center().x, place.max.y);
    assert_eq!(bench.key(Mods::SHIFT, Key::F10), Effect::Menu { at });
    assert_eq!(bench.chosen(), ["l"]);
}

/// La vue glisse d'abord, comme avec Tab. D'un câble plus long que l'écran, le menu prend le point visible le plus proche.
#[test]
fn le_menu_au_clavier_s_ouvre_toujours_a_l_ecran() {
    for zoom in [0.3, 1.0, 4.0] {
        for name in ["a", "b", "ab", "bc"] {
            for (x, y) in [(0.0, 0.0), (-3_000.0, 0.0), (900.0, 5_000.0), (0.0, -700.0)] {
                for has_keyboard in [false, true] {
                    let mut bench = Bench::new(trio(), zoom);
                    if has_keyboard {
                        bench.session.go_to(Some(&id(name)), Insets::default());
                    } else {
                        bench.select(name);
                    }
                    bench.session.pan_by(x, y);
                    let Effect::Menu { at } = bench.key(Mods::NONE, Key::Menu) else {
                        panic!("aucun menu");
                    };
                    assert!(
                        (0.0..=1200.0).contains(&at.x) && (0.0..=1000.0).contains(&at.y),
                        "{at:?}"
                    );
                    let place = bench.session.place(&id(name)).unwrap();
                    let is_device = name.len() == 1;
                    let gap = (at.x - place.center().x).hypot(at.y - place.max.y);
                    assert!(!is_device || gap < 1e-6);
                    assert!(place.min.x <= 1200.0 && place.max.x >= 0.0);
                    assert!(place.min.y <= 1000.0 && place.max.y >= 0.0);
                    assert_eq!(bench.chosen(), [name]);
                }
            }
        }
    }
}

#[test]
fn la_vue_glisse_juste_assez_pour_montrer_l_objet() {
    let mut bench = Bench::new(trio(), 2.0);
    let insets = Insets {
        left: 20.0,
        right: 20.0,
        top: 60.0,
        bottom: 70.0,
    };
    let before = bench.session.view();
    bench.session.go_to(Some(&id("a")), insets);
    assert_eq!(bench.session.view(), before);
    // Trop bas et trop à droite : il arrive au bord, pas au milieu.
    bench.session.go_to(Some(&id("c")), insets);
    let place = bench.session.place(&id("c")).unwrap();
    assert!((place.max.y - 930.0).abs() < 1e-9 && place.max.x < 1180.0);
    assert_eq!(bench.session.view().origin.x, before.origin.x);
}

#[test]
fn apres_une_suppression_tab_repart_du_suivant() {
    let mut bench = Bench::new(trio(), 1.0);
    bench.session.go_to(Some(&id("b")), Insets::default());
    bench.key(Mods::NONE, Key::Enter);
    bench.key(Mods::NONE, Key::Delete);
    assert_eq!(bench.session.current(), Some(&id("c")));
    // Le plan n'est pas encore là : ce qui est parti ne se dit déjà plus.
    assert_eq!(bench.session.spots().previous.unwrap().id, id("a"));
    assert!(bench.session.spots().next.is_none());
    bench.settle();
    assert_eq!(bench.session.spots().previous.unwrap().id, id("a"));
    // Le dernier de tous : le précédent le remplace, puis plus rien.
    bench.session.select_only(ids("c"));
    bench.key(Mods::NONE, Key::Delete);
    assert_eq!(bench.session.current(), Some(&id("a")));
    bench.session.select_only(ids("a"));
    bench.key(Mods::NONE, Key::Delete);
    assert_eq!(bench.session.current(), None);
    assert!(bench.session.spots().current.is_none());
}
