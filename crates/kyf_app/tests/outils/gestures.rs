//! La souris : les critères 1 à 6, 8 et 9 de la spécification, et ses cas limites.

use crate::{Bench, device, document, id, ids, link, trio};
use kyf_app::session::Session;
use kyf_app::shortcuts::{Action, Arrow, Key, Mods};
use kyf_app::tools::{Button, Cursor, Effect, Input, Tool};
use kyf_model::{Aggregate, Device, Document, End, Interface, Landing, Link, Medium, Position};
use kyf_scene::Point;

/// Critère 1.
#[test]
fn un_petit_mouvement_n_est_pas_un_glissement() {
    for zoom in [0.5, 1.0, 2.0] {
        for (pixels, moves) in [(2.0, false), (4.0, true)] {
            let mut bench = Bench::new(trio(), zoom);
            bench.mods = Mods::ALT;
            let from = bench.screen(0.0, 0.0);
            bench.press_at(from, Button::Primary);
            bench.move_at(Point::new(from.x + pixels, from.y));
            assert_eq!(bench.tools.cursor(&bench.session) == Cursor::Move, moves);
            bench.release_at(Point::new(from.x + pixels, from.y), Button::Primary);
            let expected = if moves { pixels / zoom } else { 0.0 };
            assert_eq!(bench.places()[0], (expected, 0.0), "{pixels} px à {zoom}");
            assert_eq!(bench.steps(), usize::from(moves));
            assert_eq!(bench.chosen(), ["a"]);
        }
    }
}

/// Critère 2.
#[test]
fn un_equipement_lache_tombe_sur_la_grille_sauf_avec_alt() {
    for zoom in [0.5, 1.0, 2.0] {
        let mut bench = Bench::new(trio(), zoom);
        bench.drag((0.0, 0.0), (47.0, 33.0));
        assert_eq!(bench.places()[0], (40.0, 40.0));
        let mut bench = Bench::new(trio(), zoom);
        bench.mods = Mods::ALT;
        bench.drag((0.0, 0.0), (47.3, 32.6));
        assert_eq!(bench.places()[0], (47.0, 33.0));
    }
    // À mi-chemin, comme dans kyfRev : vers la droite et le bas.
    let mut bench = Bench::new(trio(), 1.0);
    bench.drag((0.0, 0.0), (30.0, -30.0));
    assert_eq!(bench.places()[0], (40.0, -20.0));
}

/// Critère 3.
#[test]
fn un_voisin_attire_sur_un_axe_a_moins_de_huit_pixels() {
    // Le voisin est à 407, 1013 : loin en hauteur, et hors de la grille.
    let near = || {
        document(
            vec![device("a", 0.0, 0.0), device("b", 407.0, 1013.0)],
            Vec::new(),
        )
    };
    for (zoom, away, x) in [
        (1.0, 7.0, 407.0),
        (1.0, 9.0, 400.0),
        (2.0, 3.5, 407.0),
        (2.0, 4.5, 400.0),
        (0.5, 15.0, 407.0),
        (0.5, 17.0, 420.0),
    ] {
        let mut bench = Bench::new(near(), zoom);
        let to = if zoom < 1.0 { 407.0 + away } else { 407.0 - away };
        bench.press(0.0, 0.0);
        bench.move_to(to, 103.0);
        let guides: Vec<_> = bench.tools.guides().collect();
        bench.release(to, 103.0);
        assert_eq!(bench.places()[0], (x, 100.0), "{away} à {zoom}");
        if x == 407.0 {
            assert_eq!(guides, [(Point::new(407.0, 100.0), Point::new(407.0, 1013.0))]);
        } else {
            assert!(guides.is_empty());
        }
        assert_eq!(bench.tools.guides().count(), 0);
    }
}

#[test]
fn le_centre_le_plus_proche_gagne_et_ce_qui_bouge_n_attire_pas() {
    let devices = vec![
        device("a", 0.0, 0.0),
        device("b", 303.0, 400.0),
        device("c", 306.0, 700.0),
        device("d", 306.0, -330.0),
        device("e", 300.0, 1.0),
    ];
    let mut bench = Bench::new(document(devices, Vec::new()), 1.0);
    // `e` est choisi avec `a` : il part avec lui, et ne sert pas de repère.
    bench.select("a e");
    bench.press(0.0, 0.0);
    bench.move_to(305.0, -100.0);
    // Des deux centres à 306, celui qui est le plus près en hauteur sert de repère.
    let guide = (Point::new(306.0, -100.0), Point::new(306.0, -330.0));
    assert_eq!(bench.tools.guides().collect::<Vec<_>>(), [guide]);
    bench.move_to(302.0, -100.0);
    bench.release(302.0, -100.0);
    let places = bench.places();
    assert_eq!((places[0], places[4]), ((303.0, -100.0), (603.0, -99.0)));
}

/// La place de départ vaut un point de la grille, axe par axe.
#[test]
fn hors_de_la_grille_un_equipement_retrouve_sa_place() {
    let start = |x: f64, y: f64| {
        let devices = vec![device("a", x, y), device("b", 900.0, 903.0)];
        Bench::new(document(devices, Vec::new()), 1.0)
    };
    for (x, y) in [(47.0, 33.0), (47.3, 33.123_456)] {
        let mut bench = start(x, y);
        let at = bench.screen(x, y);
        bench.press_at(at, Button::Primary);
        bench.move_at(Point::new(at.x + 200.0, at.y + 200.0));
        assert_ne!(bench.session.dragged(), Some(Point::default()));
        bench.move_at(at);
        assert_eq!(bench.session.dragged(), Some(Point::default()));
        assert_eq!(bench.tools.guides().count(), 0);
        bench.release_at(at, Button::Primary);
        assert_eq!((bench.places()[0], bench.steps()), ((x, y), 0));
    }
    // Tiré tout droit, ou presque : l'autre axe garde sa place.
    for wobble in [0.0, 2.0, -2.0] {
        let mut bench = start(-425.0, 130.0);
        bench.drag((-425.0, 130.0), (-425.0 + wobble, 333.0));
        assert_eq!(bench.places()[0], (-425.0, 340.0));
        let mut bench = start(-425.0, 130.0);
        bench.drag((-425.0, 130.0), (-201.0, 130.0 + wobble));
        assert_eq!(bench.places()[0], (-200.0, 130.0));
    }
    let mut bench = start(-425.0, 130.0);
    bench.drag((-425.0, 130.0), (-434.0, 333.0));
    assert_eq!(bench.places()[0], (-440.0, 340.0));
    // De loin, un pas de grille se fait en quelques pixels : le départ ne le retient pas.
    for zoom in [0.1, 0.25, 0.5, 1.0] {
        let mut bench = Bench::new(document(vec![device("a", 0.0, 0.0)], Vec::new()), zoom);
        bench.drag((0.0, 0.0), (80.0, 20.0));
        assert_eq!(bench.places()[0], (80.0, 20.0), "{zoom}");
    }
    // Le plus proche gagne. Un voisin déjà aligné au départ le reste, et ses tirets se voient.
    for (x, wanted, landed, guides) in [
        (894.0, 896.0, 894.0, 0),
        (894.0, 898.0, 900.0, 1),
        (900.0, 903.0, 900.0, 1),
    ] {
        let mut bench = start(x, 0.0);
        bench.press(x, 0.0);
        bench.move_to(wanted, 200.0);
        assert_eq!(bench.tools.guides().count(), guides);
        bench.release(wanted, 200.0);
        assert_eq!(bench.places()[0], (landed, 200.0));
    }
}

/// Critère 4.
#[test]
fn un_groupe_garde_ses_ecarts() {
    let devices = vec![
        device("a", 3.0, 7.0),
        device("b", 151.5, 92.25),
        device("c", -87.1, 160.3),
        device("loin", 800.0, 800.0),
    ];
    let mut bench = Bench::new(document(devices, Vec::new()), 1.0);
    bench.select("a b c");
    bench.press(151.5, 92.25);
    // Un clic sur l'un d'eux garde tout.
    assert_eq!(bench.chosen(), ["a", "b", "c"]);
    bench.move_to(271.5, 122.25);
    bench.release(271.5, 122.25);
    // Celui qu'on tient est sur la grille, les autres gardent leur place par rapport à lui.
    assert_eq!(
        bench.places(),
        [(131.5, 34.75), (280.0, 120.0), (41.4, 188.05), (800.0, 800.0)]
    );
    assert_eq!((bench.steps(), bench.chosen().len()), (1, 3));
}

/// Critère 5.
#[test]
fn le_cadre_prend_les_centres_et_aucun_cable() {
    for zoom in [0.5, 1.0] {
        let mut bench = Bench::new(trio(), zoom);
        bench.press(-90.0, -90.0);
        assert!(bench.tools.frame().is_none());
        // Le bord de `b` y est, pas son centre.
        bench.move_to(390.0, 200.0);
        let frame = bench.tools.frame().unwrap();
        assert!((frame.min.x + 90.0).abs() < 1e-9 && (frame.max.y - 200.0).abs() < 1e-9);
        bench.release(390.0, 200.0);
        assert_eq!(bench.chosen(), ["a"]);
        // Dans l'autre sens, en ajoutant.
        bench.mods = Mods::SHIFT;
        bench.drag((450.0, 520.0), (150.0, 100.0));
        assert_eq!(bench.chosen(), ["a", "b", "c"]);
        // Sans rien tenir, il remplace.
        bench.mods = Mods::NONE;
        bench.drag((300.0, 520.0), (150.0, 400.0));
        assert_eq!(bench.chosen(), ["c"]);
        assert_eq!(bench.steps(), 0);
    }
}

#[test]
fn un_clic_dans_le_vide_lache_tout_sauf_avec_maj_ou_ctrl() {
    for (mods, left) in [(Mods::NONE, 0), (Mods::SHIFT, 2), (Mods::CTRL, 2)] {
        let mut bench = Bench::new(trio(), 1.0);
        bench.select("a ab");
        bench.mods = mods;
        // Trois pixels de côté : c'est encore un clic.
        bench.press(-90.0, -90.0);
        bench.move_to(-87.0, -87.0);
        bench.release(-87.0, -87.0);
        assert_eq!(bench.chosen().len(), left);
    }
}

/// Critère 6.
#[test]
fn maj_ou_ctrl_ajoute_puis_retire() {
    for mods in [Mods::SHIFT, Mods::CTRL] {
        let mut bench = Bench::new(trio(), 1.0);
        bench.select("c");
        bench.mods = mods;
        bench.click(0.0, 0.0);
        assert_eq!(bench.chosen(), ["c", "a"]);
        bench.click(200.0, 65.0);
        assert_eq!(bench.chosen(), ["c", "a", "ab"]);
        bench.click(200.0, 65.0);
        bench.click(0.0, 0.0);
        assert_eq!(bench.chosen(), ["c"]);
        // Il ne commence pas un glissement.
        bench.drag((0.0, 0.0), (200.0, 200.0));
        assert_eq!((bench.places()[0], bench.steps()), ((0.0, 0.0), 0));
    }
}

#[test]
fn un_cable_se_choisit_seul_et_ne_se_tire_pas() {
    let mut bench = Bench::new(trio(), 1.0);
    bench.select("a b");
    bench.drag((200.0, 65.0), (260.0, 240.0));
    assert_eq!((bench.steps(), bench.chosen()), (0, vec!["ab"]));
    let focus = bench.session.focus();
    assert!(focus.is_chosen_cable(0) && !focus.fades());
    assert_eq!(focus.cables().collect::<Vec<_>>(), [0]);
    assert_eq!(focus.devices().count(), 0);
    // Aucun équipement n'est choisi seul.
    assert!(bench.session.selected().is_none());
}

/// Un agrégat de deux câbles, et deux câbles parallèles aux mêmes VLAN.
fn grouped() -> Document {
    let port = |rank: usize| Interface::new(id(&format!("p{rank}")), format!("1/{rank}"));
    let with_ports = |device: Device| Device {
        interfaces: (0..4).map(port).collect(),
        ..device
    };
    let devices = vec![
        device("a", 0.0, 0.0),
        device("b", 500.0, 0.0),
        device("c", 0.0, 400.0),
    ];
    let end = |device: &str, rank: usize| End {
        device: id(device),
        interface: Some(id(&format!("p{rank}"))),
    };
    let cable =
        |name: &str, to: &str, rank| Link::new(id(name), end("a", rank), end(to, rank), Medium::Copper);
    let links = vec![
        cable("g0", "b", 0),
        cable("g1", "b", 1),
        cable("p2", "c", 2),
        cable("p3", "c", 3),
    ];
    let aggregates = ["a", "b"].map(|name| {
        let members = vec![id("p0"), id("p1")];
        Aggregate::new(id(&format!("po-{name}")), id(name), "Po1", members)
    });
    Document::new("Groupes", devices.into_iter().map(with_ports).collect(), links)
        .unwrap()
        .with_aggregates(aggregates.to_vec())
        .unwrap()
}

#[test]
fn un_agregat_se_choisit_en_entier() {
    let mut bench = Bench::new(grouped(), 1.0);
    bench.click(250.0, 0.0);
    assert_eq!(bench.chosen(), ["g0", "g1"]);
    // La barre compte comme le message : ce qui partira du document.
    assert_eq!(kyf_app::texts::elements(bench.chosen().len()), "2 éléments");
    // Il compte pour un trait à l'écran : c'est un choix seul.
    assert_eq!(bench.session.focus().chosen_cables().collect::<Vec<_>>(), [0]);
    let Effect::Say(notice) = bench.act(Action::Delete) else {
        panic!("aucun message");
    };
    assert_eq!(notice.to_string(), "2 câbles retirés.");
    // Les réglages des deux équipements restent.
    assert_eq!(bench.session.document().aggregates().len(), 2);
    bench.session.undo().unwrap();
    bench.settle();
    // Maj prend ou retire l'agrégat d'un bloc.
    bench.mods = Mods::SHIFT;
    bench.click(250.0, 0.0);
    assert_eq!(bench.chosen(), ["g0", "g1"]);
    bench.click(250.0, 0.0);
    assert!(bench.chosen().is_empty());
}

#[test]
fn une_etiquette_choisit_ce_dont_elle_parle() {
    use kyf_app::focus::Target;
    let mut sets = 0;
    for document in [grouped(), kyf_app::samples::bundles().unwrap()] {
        let mut bench = Bench::new(document, 1.0);
        let labels: Vec<(Target, Point)> = bench
            .session
            .shown(1e9, 1e9, |_| false)
            .filter(|shown| matches!(shown.item.shape, kyf_scene::Shape::Label(_)))
            .filter_map(|shown| {
                let place = shown.item.on_screen(&bench.session.view())?;
                Some((shown.target?, place.center()))
            })
            .collect();
        assert!(!labels.is_empty());
        for (target, at) in labels {
            bench.session.select(None);
            if bench.session.target_at(at) != Some(target) {
                continue;
            }
            bench.press_at(at, Button::Primary);
            bench.release_at(at, Button::Primary);
            assert_eq!(bench.session.selection(), bench.session.objects(target));
            assert!(!bench.session.selection().is_empty());
            sets += usize::from(matches!(target, Target::Cables(_)));
        }
    }
    assert!(sets > 0);
}

/// Critère 8, à la souris. Aux flèches, voir `keyboard.rs`.
#[test]
fn les_points_de_passage_suivent_les_deux_bouts() {
    let with_route = || {
        let mut ab = link("ab", "a", "b");
        ab.waypoints = vec![Position { x: 200.0, y: 300.0 }];
        let mut bc = link("bc", "b", "c");
        bc.landing = Some(Landing::Horizontal(290.0));
        document(trio().devices().to_vec(), vec![ab, bc])
    };
    let mut bench = Bench::new(with_route(), 1.0);
    bench.drag((0.0, 0.0), (-60.0, -40.0));
    assert_eq!(bench.session.document().links(), with_route().links());
    let mut bench = Bench::new(with_route(), 1.0);
    bench.select("a b c");
    bench.drag((0.0, 0.0), (-60.0, -40.0));
    let links = bench.session.document().links();
    assert_eq!(links[0].waypoints, [Position { x: 140.0, y: 260.0 }]);
    assert_eq!(links[1].landing, Some(Landing::Horizontal(250.0)));
}

/// Critère 9 : tout revient, et le choix reste.
#[test]
fn echap_ou_la_fenetre_perdue_abandonne_le_glissement() {
    for lost in [false, true] {
        let mut bench = Bench::new(trio(), 1.0);
        bench.drag((0.0, 0.0), (0.0, 200.0));
        bench.settle();
        let before = bench.session.document().clone();
        bench.press(0.0, 200.0);
        bench.move_to(-120.0, 260.0);
        assert!(bench.session.dragged().is_some() && bench.tools.is_busy());
        let effect = if lost {
            bench.give(Input::FocusLost)
        } else {
            bench.key(Mods::NONE, Key::Escape)
        };
        assert_eq!(effect, Effect::Taken);
        assert!(bench.session.dragged().is_none() && !bench.tools.is_busy());
        // Le bouton est encore tenu : plus rien ne suit la souris.
        bench.move_to(-300.0, 0.0);
        bench.release(-300.0, 0.0);
        assert_eq!(bench.session.document(), &before);
        assert_eq!((bench.steps(), bench.chosen()), (1, vec!["a"]));
        // Un second Échap n'est plus au geste.
        assert_eq!(bench.key(Mods::NONE, Key::Escape), Effect::Window(Action::Cancel));
    }
}

/// Alt, Maj ou Ctrl peuvent servir au geste : Échap les ignore.
#[test]
fn echap_agit_quelles_que_soient_les_touches_tenues() {
    let all = Mods {
        ctrl: true,
        shift: true,
        alt: true,
    };
    for mods in [Mods::NONE, Mods::SHIFT, Mods::CTRL, Mods::ALT, all] {
        let mut bench = Bench::new(trio(), 1.0);
        bench.press(0.0, 0.0);
        bench.mods = mods;
        bench.move_to(100.0, 100.0);
        assert_eq!(bench.key(mods, Key::Escape), Effect::Taken);
        bench.release(100.0, 100.0);
        assert_eq!((bench.places()[0], bench.steps()), ((0.0, 0.0), 0));

        let mut bench = Bench::new(trio(), 1.0);
        bench.select("c");
        bench.mods = mods;
        bench.press(-90.0, -90.0);
        bench.move_to(500.0, 200.0);
        assert_eq!(bench.key(mods, Key::Escape), Effect::Taken);
        assert!(bench.tools.frame().is_none());
        bench.release(500.0, 200.0);
        assert_eq!(bench.chosen(), ["c"]);

        bench.key(Mods::NONE, Key::Arrow(Arrow::Right));
        assert_eq!(bench.key(mods, Key::Escape), Effect::Taken);
        bench.give(Input::KeyUp(Key::Arrow(Arrow::Right)));
        assert_eq!(bench.steps(), 0);
        assert_eq!(bench.key(mods, Key::Escape), Effect::Window(Action::Cancel));
    }
}

#[test]
fn echap_pendant_un_cadre_rend_le_choix_d_avant() {
    for lost in [false, true] {
        let mut bench = Bench::new(trio(), 1.0);
        bench.select("c ab");
        bench.press(-90.0, -90.0);
        assert!(bench.chosen().is_empty());
        bench.move_to(500.0, 200.0);
        if lost {
            bench.give(Input::FocusLost);
        } else {
            bench.key(Mods::NONE, Key::Escape);
        }
        assert_eq!(bench.chosen(), ["c", "ab"]);
        bench.release(500.0, 200.0);
        assert_eq!(bench.chosen(), ["c", "ab"]);
    }
}

#[test]
fn relache_au_depart_ne_laisse_aucun_pas() {
    let mut bench = Bench::new(trio(), 1.0);
    bench.press(0.0, 0.0);
    bench.move_to(200.0, 0.0);
    bench.move_to(3.0, -2.0);
    bench.release(3.0, -2.0);
    assert_eq!((bench.places()[0], bench.steps()), ((0.0, 0.0), 0));
    assert!(bench.session.live().is_none());
}

fn with_locked(names: &str) -> Document {
    let locked = ids(names);
    let start = trio();
    let devices = start.devices().iter().cloned().map(|device| Device {
        locked: locked.contains(&device.id),
        ..device
    });
    document(devices.collect(), start.links().to_vec())
}

#[test]
fn un_equipement_verrouille_reste() {
    // Seul, il se choisit et rien ne bouge.
    let mut bench = Bench::new(with_locked("a"), 1.0);
    bench.press(0.0, 0.0);
    bench.move_to(100.0, 100.0);
    assert!(bench.session.live().is_none() && bench.tools.cursor(&bench.session) == Cursor::Arrow);
    bench.release(100.0, 100.0);
    assert_eq!((bench.steps(), bench.chosen()), (0, vec!["a"]));
    // Avec d'autres, ils bougent sans lui, sur la grille et sans se déformer, même si c'est lui qu'on tient.
    for from in [(0.0, 0.0), (400.0, 130.0)] {
        let mut bench = Bench::new(with_locked("a"), 1.0);
        bench.select("a b c");
        bench.drag(from, (from.0 + 63.0, from.1 + 9.0));
        assert_eq!(bench.places(), [(0.0, 0.0), (460.0, 140.0), (270.0, 480.0)]);
    }
}

#[test]
fn un_autre_bouton_pendant_un_geste_est_ignore() {
    let mut bench = Bench::new(trio(), 1.0);
    bench.press(0.0, 0.0);
    bench.move_to(100.0, 0.0);
    let away = bench.screen(-90.0, -90.0);
    for button in [Button::Secondary, Button::Middle] {
        assert_eq!(bench.press_at(away, button), Effect::None);
        assert_eq!(bench.release_at(away, button), Effect::None);
    }
    bench.move_to(200.0, 0.0);
    bench.release(200.0, 0.0);
    assert_eq!((bench.places()[0], bench.chosen()), ((200.0, 0.0), vec!["a"]));
}

#[test]
fn un_bouton_relache_hors_de_la_fenetre_termine_le_geste() {
    let mut bench = Bench::new(trio(), 1.0);
    bench.press(0.0, 0.0);
    bench.move_to(100.0, 60.0);
    // Le relâchement n'arrive jamais ; l'image suivante dit que le bouton n'est plus tenu.
    bench.buttons.primary = false;
    bench.tick(0.016);
    assert!(!bench.tools.is_busy());
    assert_eq!((bench.places()[0], bench.steps()), ((100.0, 60.0), 1));
}

/// Relâché puis rappuyé dans la même image, sans que le relâchement arrive : l'ancien geste est abandonné.
#[test]
fn un_second_appui_abandonne_le_geste_en_cours() {
    let mut bench = Bench::new(trio(), 1.0);
    bench.press(0.0, 0.0);
    bench.move_to(100.0, 0.0);
    bench.press(400.0, 130.0);
    assert!(bench.session.dragged().is_none());
    bench.move_to(500.0, 130.0);
    bench.release(500.0, 130.0);
    assert_eq!(bench.places()[..2], [(0.0, 0.0), (500.0, 130.0)]);
    assert_eq!((bench.steps(), bench.chosen()), (1, vec!["b"]));
    // Un cadre abandonné rend le choix d'avant ; Maj y ajoute.
    bench.press(-90.0, -90.0);
    bench.move_to(50.0, 50.0);
    bench.mods = Mods::SHIFT;
    bench.press(210.0, 470.0);
    bench.release(210.0, 470.0);
    assert_eq!(bench.chosen(), ["b", "c"]);
}

#[test]
fn alt_agit_sans_bouger_la_souris() {
    let mut bench = Bench::new(trio(), 1.0);
    bench.press(0.0, 0.0);
    bench.move_to(47.0, 33.0);
    assert_eq!(bench.session.dragged(), Some(Point::new(40.0, 40.0)));
    bench.mods = Mods::ALT;
    bench.tick(0.016);
    assert_eq!(bench.session.dragged(), Some(Point::new(47.0, 33.0)));
    bench.mods = Mods::NONE;
    bench.tick(0.016);
    assert_eq!(bench.session.dragged(), Some(Point::new(40.0, 40.0)));
}

/// « Aimantation » éteinte vaut Alt tenue, pour ce que l'on déplace et pour ce que l'on pose. Elle le reste quand les outils repartent de
/// rien.
#[test]
fn sans_aimantation_tout_va_au_pixel_pres() {
    let mut bench = Bench::new(trio(), 1.0);
    bench.tools.set_snap(false);
    bench.tools.reset();
    bench.press(0.0, 0.0);
    bench.move_to(47.0, 33.0);
    assert_eq!(bench.session.dragged(), Some(Point::new(47.0, 33.0)));
    bench.release(47.0, 33.0);
    bench
        .tools
        .arm(kyf_app::catalog::find("nas").unwrap(), &mut bench.session);
    bench.move_to(407.0, 293.0);
    assert_eq!(bench.tools.preview().unwrap().1, Point::new(407.0, 293.0));
    bench.tools.set_snap(true);
    bench.tick(0.016);
    assert_eq!(bench.tools.preview().unwrap().1, Point::new(400.0, 300.0));
}

/// 720 pixels par seconde au bord, quel que soit le nombre d'images.
#[test]
fn pres_du_bord_le_plan_defile_a_la_meme_vitesse() {
    let after = |images: usize, at: Point| {
        let mut bench = Bench::new(trio(), 1.0);
        bench.press(0.0, 0.0);
        bench.move_at(at);
        let before = bench.session.view().origin;
        for _ in 0..images {
            bench.tick(0.5 / images as f64);
        }
        assert_eq!(bench.tools.scrolls(), bench.session.view().origin != before);
        let origin = bench.session.view().origin;
        // L'équipement est resté sous le pointeur, à la grille près.
        let place = bench.session.view().to_plan(at);
        let by = bench.session.dragged().unwrap();
        assert!((by.x - place.x).abs() <= 10.0 && (by.y - place.y).abs() <= 10.0);
        bench.release_at(at, Button::Primary);
        assert!(!bench.tools.scrolls());
        (origin.x - before.x, origin.y - before.y)
    };
    let near =
        |(x, y): (f64, f64), (right, down): (f64, f64)| (x - right).abs() < 1e-6 && (y - down).abs() < 1e-6;
    for images in [10, 30, 72] {
        assert!(near(after(images, Point::new(1200.0, 500.0)), (360.0, 0.0)));
        assert!(near(after(images, Point::new(1180.0, 990.0)), (180.0, 270.0)));
        // Hors de la fenêtre, pas plus vite qu'au bord.
        assert!(near(after(images, Point::new(-300.0, 500.0)), (-360.0, 0.0)));
        assert!(near(after(images, Point::new(1160.0, 500.0)), (0.0, 0.0)));
    }
    // Après un blocage, le plan ne saute pas.
    assert!(near(after(1, Point::new(1200.0, 500.0)), (72.0, 0.0)));
}

#[test]
fn le_cadre_fait_defiler_le_plan_et_garde_son_coin() {
    let mut bench = Bench::new(trio(), 2.0);
    bench.press(-90.0, -90.0);
    let edge = Point::new(1200.0, 1000.0);
    bench.move_at(edge);
    for _ in 0..60 {
        bench.tick(0.05);
    }
    bench.release_at(edge, Button::Primary);
    assert_eq!(bench.chosen(), ["a", "b", "c"]);
}

/// Sans avoir encore de cadre, ni rien qui bouge, un appui près du bord ne fait rien défiler.
#[test]
fn un_simple_appui_pres_du_bord_ne_fait_rien_defiler() {
    // Dans le vide, puis sur `c`, amené sous le pointeur.
    for origin in [Point::new(5_000.0, 5_000.0), Point::new(-980.0, -520.0)] {
        let mut bench = Bench::new(trio(), 1.0);
        bench.session.set_view(kyf_scene::View { zoom: 1.0, origin });
        let view = bench.session.view();
        bench.press_at(Point::new(1190.0, 990.0), Button::Primary);
        for x in [1190.0, 1191.0, 1192.0] {
            bench.move_at(Point::new(x, 990.0));
            for _ in 0..10 {
                bench.tick(0.05);
                assert!(!bench.tools.scrolls());
            }
        }
        assert_eq!(bench.session.view(), view);
        bench.release_at(Point::new(1192.0, 990.0), Button::Primary);
        assert_eq!(bench.chosen().len(), usize::from(origin.x < 0.0));
    }
}

/// Au-delà de la limite du plan, il n'y a plus rien à voir ni à atteindre.
#[test]
fn le_defilement_s_arrete_a_la_limite_du_plan() {
    let far = kyf_model::MAX_COORDINATE;
    for zoom in [1.0, 0.05] {
        for side in [1.0, -1.0] {
            // Un équipement, puis un cadre.
            for from in [0.0, 150.0] {
                let place = side * (far - 2_000.0);
                let start = document(vec![device("a", place, 0.0)], Vec::new());
                let mut bench = Bench::new(start, zoom);
                bench.session.set_view(kyf_scene::View {
                    zoom,
                    origin: Point::new(place - 600.0 / zoom, -500.0 / zoom),
                });
                bench.press_at(Point::new(600.0, 500.0 + from), Button::Primary);
                let edge = Point::new(600.0 + side * 600.0, 500.0);
                bench.move_at(edge);
                assert_eq!(bench.tools.scrolls(), zoom == 1.0);
                for _ in 0..600 {
                    bench.tick(0.016);
                }
                assert!(!bench.tools.scrolls());
                let under = bench.session.view().to_plan(edge).x * side;
                assert!(under >= far && under <= far + 12.0 / zoom + 10_000.0, "{under}");
                let view = bench.session.view();
                bench.tick(0.016);
                assert_eq!(bench.session.view(), view);
                if from == 0.0 {
                    assert_eq!(bench.session.dragged(), Some(Point::new(side * 2_000.0, 0.0)));
                }
                // L'autre axe défile encore, et l'on revient par l'autre bord.
                bench.move_at(Point::new(edge.x, 1000.0));
                bench.tick(0.016);
                assert!(bench.tools.scrolls());
                assert_eq!(bench.session.view().origin.x, view.origin.x);
                bench.move_at(Point::new(1200.0 - edge.x, 500.0));
                assert!(bench.tools.scrolls());
            }
        }
    }
}

/// Seule la souris commence un geste : le zoom et le défilement déplacent le plan sous elle, pas l'objet.
#[test]
fn zoomer_sans_bouger_la_souris_ne_commence_rien() {
    for (x, y) in [(400.0, 130.0), (-90.0, -90.0)] {
        for keys in ["+", "-", "+++", "---+"] {
            let mut bench = Bench::new(trio(), 1.0);
            let at = bench.screen(x, y);
            bench.press_at(at, Button::Primary);
            bench.tick(0.016);
            for key in keys.chars() {
                bench.tap(Mods::NONE, Key::Char(key));
                bench.move_at(at);
            }
            bench.session.pan_by(70.0, 0.0);
            bench.move_at(Point::new(at.x + 2.0, at.y));
            assert!(bench.session.dragged().is_none() && bench.tools.frame().is_none());
            // Assez loin, le geste commence, et l'objet revient sous le pointeur.
            let away = Point::new(at.x + 30.0, at.y + 30.0);
            bench.mods = Mods::ALT;
            bench.move_at(away);
            let under = bench.session.view().to_plan(away);
            if x > 0.0 {
                let by = bench.session.dragged().unwrap();
                assert!((x + by.x - under.x).abs() <= 0.5 && (y + by.y - under.y).abs() <= 0.5);
            } else {
                let frame = bench.tools.frame().unwrap();
                assert_eq!(frame, kyf_scene::Rect::from_points(Point::new(x, y), under));
            }
            bench.key(Mods::NONE, Key::Escape);
            bench.release_at(away, Button::Primary);
            // Sans avoir bougé, c'est un clic.
            let mut bench = Bench::new(trio(), 1.0);
            bench.select("c");
            bench.press_at(at, Button::Primary);
            bench.tap(Mods::NONE, Key::Char('+'));
            bench.release_at(at, Button::Primary);
            let chosen = if x > 0.0 { vec!["b"] } else { Vec::new() };
            assert_eq!((bench.steps(), bench.chosen()), (0, chosen));
        }
    }
}

/// Un cadre ouvert le reste quand le plan a défilé et que le pointeur revient où il était.
#[test]
fn un_cadre_ouvert_ne_se_referme_pas_au_point_d_appui() {
    let mut bench = Bench::new(trio(), 1.0);
    bench.press(-90.0, -90.0);
    let at = bench.screen(-90.0, -90.0);
    bench.move_to(100.0, 100.0);
    bench.session.pan_by(-300.0, -300.0);
    bench.move_at(at);
    assert!(bench.tools.frame().is_some());
    bench.release_at(at, Button::Primary);
    assert_eq!(bench.chosen(), ["a"]);
}

#[test]
fn la_molette_pendant_un_glissement_laisse_l_objet_sous_le_pointeur() {
    let mut bench = Bench::new(trio(), 1.0);
    bench.mods = Mods::ALT;
    bench.press(0.0, 0.0);
    bench.move_to(100.0, 50.0);
    let at = bench.screen(100.0, 50.0);
    bench.session.pan_by(-300.0, 40.0);
    bench.session.zoom_by(0.5, at);
    bench.tick(0.016);
    let place = bench.session.view().to_plan(at);
    let by = bench.session.dragged().unwrap();
    assert!((by.x - place.x).abs() <= 0.5 && (by.y - place.y).abs() <= 0.5);
}

#[test]
fn un_groupe_s_arrete_au_bord_du_plan() {
    let far = kyf_model::MAX_COORDINATE;
    let devices = vec![device("a", far - 200.0, 0.0), device("b", far - 50.0, 60.0)];
    let mut bench = Bench::new(document(devices, Vec::new()), 1.0);
    bench.session.set_view(kyf_scene::View {
        zoom: 1.0,
        origin: Point::new(far - 600.0, -500.0),
    });
    bench.select("a b");
    bench.drag((far - 200.0, 0.0), (far - 20.0, 0.0));
    assert_eq!(bench.places(), [(far - 150.0, 0.0), (far, 60.0)]);
}

#[test]
fn le_plan_se_deplace_au_milieu_avec_espace_ou_avec_la_main() {
    let pan = |bench: &mut Bench, button| {
        let before = bench.session.view().origin;
        let (from, to) = (bench.screen(0.0, 0.0), Point::new(700.0, 480.0));
        bench.press_at(from, button);
        assert_eq!(bench.tools.cursor(&bench.session), Cursor::Closed);
        bench.move_at(to);
        bench.release_at(to, button);
        let after = bench.session.view().origin;
        assert_eq!(
            (before.x - after.x, before.y - after.y),
            (to.x - from.x, to.y - from.y)
        );
        assert!(bench.chosen().is_empty());
        assert_eq!(bench.steps(), 0);
        bench.session.set_view(kyf_scene::View {
            zoom: 1.0,
            origin: before,
        });
    };
    let mut bench = Bench::new(trio(), 1.0);
    pan(&mut bench, Button::Middle);
    bench.key(Mods::NONE, Key::Space);
    assert_eq!(bench.tools.cursor(&bench.session), Cursor::Open);
    pan(&mut bench, Button::Primary);
    bench.give(Input::KeyUp(Key::Space));
    assert_eq!(bench.tools.cursor(&bench.session), Cursor::Arrow);
    bench.tap(Mods::NONE, Key::Char('h'));
    assert_eq!(bench.tools.tool(), Tool::Hand);
    pan(&mut bench, Button::Primary);
    bench.tap(Mods::NONE, Key::Char('v'));
    bench.click(0.0, 0.0);
    assert_eq!(bench.chosen(), ["a"]);
    // Espace tenue quand la fenêtre se perd est relâchée au retour.
    bench.key(Mods::NONE, Key::Space);
    bench.give(Input::FocusLost);
    assert_eq!(bench.tools.cursor(&bench.session), Cursor::Arrow);
}

#[test]
fn le_clic_droit_choisit_d_abord_puis_ouvre_le_menu() {
    let mut bench = Bench::new(trio(), 1.0);
    let right = |bench: &mut Bench, x: f64, y: f64| {
        let at = bench.screen(x, y);
        assert_eq!(bench.press_at(at, Button::Secondary), Effect::None);
        (bench.release_at(at, Button::Secondary), at)
    };
    bench.select("c");
    let (effect, at) = right(&mut bench, 0.0, 0.0);
    assert_eq!((effect, bench.chosen()), (Effect::Menu { at }, vec!["a"]));
    // Choisi avec d'autres, il les garde.
    bench.select("c a");
    let (effect, at) = right(&mut bench, 0.0, 0.0);
    assert_eq!((effect, bench.chosen()), (Effect::Menu { at }, vec!["c", "a"]));
    let (effect, at) = right(&mut bench, 200.0, 65.0);
    assert_eq!((effect, bench.chosen()), (Effect::Menu { at }, vec!["ab"]));
    let (effect, _) = right(&mut bench, -90.0, -90.0);
    assert_eq!((effect, bench.chosen()), (Effect::None, vec!["ab"]));
}

/// Avec plusieurs équipements choisis, seule leur marque se voit : rien ne pâlit, aucun câble ne s'épaissit.
#[test]
fn plusieurs_choix_ne_palissent_rien() {
    use kyf_app::focus::Mark;
    let mut session = Session::new(trio());
    session.resize(1200.0, 1000.0);
    session.select_only(ids("a"));
    assert_eq!(session.focus().cables().count(), 1);
    session.select_only(ids("a b"));
    let focus = session.focus();
    assert_eq!(
        [0, 1, 2].map(|rank| focus.mark(rank)),
        [Some(Mark::Selected), Some(Mark::Selected), None]
    );
    assert_eq!(focus.cables().count(), 0);
    session.hover_at(Some(Point::new(210.0, 470.0)));
    let focus = session.focus();
    assert!(!focus.fades());
    assert_eq!(focus.mark(2), Some(Mark::Hovered));
    // Un objet inconnu, ou donné deux fois, ne compte pas.
    session.select_only(ids("a a zz ab"));
    assert_eq!(session.selection(), ids("a ab"));
}
