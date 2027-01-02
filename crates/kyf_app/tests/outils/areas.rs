//! Les zones, à la souris et au clavier : planche 2L.

use crate::{Bench, device, document, id, ids, trio};
use kyf_app::area_texts;
use kyf_app::focus::{Mark, Target};
use kyf_app::session::Session;
use kyf_app::session::{Handle, Insets, Refused};
use kyf_app::shortcuts::{Action, Arrow, Key, Mods};
use kyf_app::texts;
use kyf_app::tools::{Button, Cursor, Effect, Input, ORDINARY, Tools};
use kyf_app::{AreaCommand, AreaSetting, Command, PageCommand};
use kyf_model::{Area, AreaKind, Document, Extent, ObjectId, Position};
use kyf_scene::{Point, Rect, Shape};

fn area(name: &str, (x, y): (f64, f64), (width, height): (f64, f64)) -> Area {
    let mut area = Area::new(id(name), Position { x, y }, Extent { width, height });
    area.kind = AreaKind::Room;
    name.clone_into(&mut area.name);
    area
}

/// Le trio, avec `salle` autour de `a` et de `b`, et `site` autour de tout.
fn rooms() -> Document {
    let areas = vec![
        area("site", (220.0, 240.0), (900.0, 720.0)),
        area("salle", (200.0, 60.0), (600.0, 300.0)),
    ];
    trio().with_areas(areas).unwrap()
}

fn bench(document: Document) -> Bench {
    let mut bench = Bench::new(document, 1.0);
    bench.settle();
    bench
}

fn place(bench: &Bench, name: &str) -> (f64, f64, f64, f64) {
    let areas = bench.session.document().areas().iter();
    let own = areas.clone().find(|area| area.id == id(name)).unwrap();
    (own.position.x, own.position.y, own.size.width, own.size.height)
}

/// Appuie, va, relâche ; rend l'effet du relâchement.
fn sweep(bench: &mut Bench, from: (f64, f64), to: (f64, f64)) -> Effect {
    bench.press(from.0, from.1);
    bench.move_to(f64::midpoint(from.0, to.0), f64::midpoint(from.1, to.1));
    bench.move_to(to.0, to.1);
    let at = bench.screen(to.0, to.1);
    bench.release_at(at, Button::Primary)
}

fn sentence(effect: Effect) -> String {
    match effect {
        Effect::Say(notice) => notice.to_string(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn tracer_un_cadre_pose_une_zone_sur_la_grille_et_demande_son_nom() {
    let mut bench = bench(trio());
    assert!(bench.tools.take_area(AreaKind::Room, &mut bench.session));
    assert_eq!(bench.tools.cursor(&bench.session), Cursor::Cross);
    bench.press(-207.0, -203.0);
    bench.move_to(-50.0, -60.0);
    assert!(bench.tools.traced().is_some());
    bench.move_to(-12.0, -51.0);
    let at = bench.screen(-12.0, -51.0);
    let Effect::Rename(new) = bench.release_at(at, Button::Primary) else {
        panic!("le nom s'ouvre");
    };
    assert_eq!(place(&bench, new.as_str()), (-110.0, -130.0, 180.0, 140.0));
    let own = bench.session.area(&new).unwrap();
    assert_eq!(
        (own.name.as_str(), own.kind, own.color),
        ("Salle", AreaKind::Room, None)
    );
    assert_eq!(bench.chosen(), [new.as_str()]);
    // Un seul geste, un seul pas, et la main revient à Sélection.
    assert!(bench.tools.tracing().is_none() && bench.tools.traced().is_none());
    assert_eq!(bench.steps(), 1);
    // Z reprend la dernière sorte.
    bench.select("");
    bench.tap(Mods::NONE, Key::Char('z'));
    let pattern = bench.tools.tracing().unwrap();
    assert_eq!(
        area_texts::armed(pattern.kind).to_string(),
        "Salle : tracez le cadre, ou cliquez. Échap pour renoncer."
    );
}

#[test]
fn un_clic_ou_un_cadre_trop_petit_pose_une_zone_ordinaire() {
    for to in [(-200.0, -200.0), (-180.0, -100.0)] {
        let mut bench = bench(trio());
        bench.tools.take_area(AreaKind::Zone, &mut bench.session);
        let Effect::Rename(new) = sweep(&mut bench, (-200.0, -200.0), to) else {
            panic!("le nom s'ouvre");
        };
        let (_, _, width, height) = place(&bench, new.as_str());
        assert_eq!((width, height), (ORDINARY.width, ORDINARY.height));
        let own = bench.session.area(&new).unwrap();
        let middle = Position {
            x: f64::midpoint(-200.0, to.0),
            y: f64::midpoint(-200.0, to.1),
        };
        assert!(own.holds(middle) && (own.position.x - middle.x).abs() <= 10.0);
    }
}

#[test]
fn echap_et_un_second_appui_reposent_l_outil_sans_rien_laisser() {
    let mut bench = bench(trio());
    bench.select("");
    bench.tap(Mods::NONE, Key::Char('z'));
    assert!(bench.tools.tracing().is_some());
    assert_eq!(bench.tap(Mods::NONE, Key::Char('z')), Effect::Taken);
    assert!(bench.tools.tracing().is_none());
    bench.tools.take_area(AreaKind::Site, &mut bench.session);
    bench.press(-207.0, -203.0);
    bench.move_to(-50.0, -60.0);
    assert_eq!(bench.tap(Mods::NONE, Key::Escape), Effect::Taken);
    assert!(bench.tools.traced().is_none());
    bench.release(-50.0, -60.0);
    assert!(bench.session.document().areas().is_empty());
    bench.tap(Mods::NONE, Key::Escape);
    assert!(bench.tools.tracing().is_none());
    assert_eq!(bench.steps(), 0);
}

#[test]
fn z_entoure_les_equipements_choisis_avec_leurs_noms() {
    let mut bench = bench(trio());
    bench.select("a b");
    let Effect::Rename(new) = bench.tap(Mods::NONE, Key::Char('z')) else {
        panic!("le nom s'ouvre");
    };
    let own = bench.session.area(&new).unwrap().clone();
    let inside = bench.session.inside(std::slice::from_ref(&new));
    assert_eq!(inside, ids("a b"));
    // 24 autour des dessins de 56, 40 au-dessus.
    let (left, top) = (
        own.position.x - own.size.width / 2.0,
        own.position.y - own.size.height / 2.0,
    );
    assert!(left <= -28.0 - 24.0 && top <= -28.0 - 40.0, "{left} {top}");
    bench.settle();
    for item in &bench.session.scene().items {
        let Shape::Label(label) = &item.shape else {
            continue;
        };
        if (&*item.object == "a" || &*item.object == "b") && label.shows(1.0) {
            let area = label.area(1.0);
            assert!(area.max.y <= top + own.size.height && area.min.x >= left);
        }
    }
    assert_eq!(bench.steps(), 1);
}

#[test]
fn la_ligne_du_menu_compte_les_equipements() {
    assert_eq!(area_texts::surround(&["SW-Core"]), "Entourer SW-Core");
    assert_eq!(
        area_texts::surround(&["a", "b", "c"]),
        "Entourer les 3 équipements"
    );
}

/// Critère de FONCTIONNEL : déplacer la zone emmène ce qu'elle entoure, et un seul Ctrl+Z rend tout.
#[test]
fn une_zone_emporte_ce_qu_elle_contient_et_un_seul_pas_rend_tout() {
    let mut bench = bench(rooms());
    let before = bench.session.document().clone();
    // Le bord gauche de la salle, loin de tout.
    bench.press(-100.0, 150.0);
    assert_eq!(bench.chosen(), ["salle"]);
    bench.move_to(-60.0, 170.0);
    let (_, text) = bench.tools.following(&bench.session).unwrap();
    assert_eq!(text, "2 équipements suivent. Alt : la zone seule.");
    // Ce qui suit a le relief d'un voisin.
    let focus = bench.session.focus();
    assert_eq!(focus.mark(0), Some(Mark::Neighbour));
    assert!(!focus.fades());
    bench.move_to(-58.0, 189.0);
    bench.release(-58.0, 189.0);
    assert_eq!(bench.places(), [(40.0, 40.0), (440.0, 170.0), (210.0, 470.0)]);
    assert_eq!(place(&bench, "salle"), (240.0, 100.0, 600.0, 300.0));
    assert_eq!(place(&bench, "site"), (220.0, 240.0, 900.0, 720.0));
    assert_eq!(bench.steps(), 1);
    bench.session.undo().unwrap();
    assert_eq!(bench.session.document().areas(), before.areas());
    assert_eq!(bench.session.document().devices(), before.devices());
}

#[test]
fn alt_deplace_la_zone_seule_et_la_relacher_rend_son_contenu() {
    let mut bench = bench(rooms());
    bench.press(-100.0, 150.0);
    bench.move_to(-60.0, 150.0);
    bench.mods = Mods::ALT;
    bench.tick(0.0);
    assert!(bench.tools.following(&bench.session).is_none());
    bench.mods = Mods::NONE;
    bench.tick(0.0);
    assert!(bench.tools.following(&bench.session).is_some());
    bench.mods = Mods::ALT;
    bench.move_to(-40.0, 150.0);
    bench.release(-40.0, 150.0);
    assert_eq!(bench.places()[0], (0.0, 0.0));
    assert_eq!(place(&bench, "salle").0, 260.0);
    assert_eq!(bench.steps(), 1);
}

#[test]
fn un_objet_verrouille_reste_et_cela_se_dit() {
    let mut own = trio();
    let mut locked = own.devices()[0].clone();
    locked.locked = true;
    "SRV-Fichiers".clone_into(&mut locked.name);
    let others = own.devices()[1..].to_vec();
    own = document([vec![locked], others].concat(), own.links().to_vec());
    let mut bench = bench(own.with_areas(rooms().areas().to_vec()).unwrap());
    let said = sweep(&mut bench, (-100.0, 150.0), (-60.0, 150.0));
    assert_eq!(
        sentence(said),
        "salle déplacée. SRV-Fichiers est verrouillé : il n'a pas bougé."
    );
    assert_eq!(bench.places()[..2], [(0.0, 0.0), (440.0, 130.0)]);
    // Les flèches aussi le disent, quand on les lâche.
    bench.key(Mods::NONE, Key::Arrow(Arrow::Right));
    let said = bench.give(Input::KeyUp(Key::Arrow(Arrow::Right)));
    assert!(sentence(said).contains("est verrouillé"));
}

#[test]
fn une_zone_verrouillee_ne_bouge_pas_et_n_a_pas_de_poignees() {
    let mut areas = rooms().areas().to_vec();
    areas[1].locked = true;
    let mut bench = bench(trio().with_areas(areas).unwrap());
    let said = sweep(&mut bench, (-100.0, 150.0), (-40.0, 150.0));
    assert_eq!(sentence(said), "salle est verrouillée : elle ne bouge pas.");
    assert_eq!(bench.chosen(), ["salle"]);
    assert!(bench.session.handles().is_empty());
    bench.arrow(Mods::NONE, Arrow::Right);
    bench.arrow(Mods::CTRL, Arrow::Right);
    let removed = bench.act(Action::Delete);
    assert!(sentence(removed).contains("verrouillée : elle ne s'efface pas"));
    assert_eq!(bench.steps(), 0);
}

#[test]
fn dans_une_zone_le_plan_reste_vide_et_la_plus_petite_se_prend_d_abord() {
    let mut inner = rooms().areas().to_vec();
    // Un même bord à gauche pour les deux.
    inner[1].position.x = -230.0 + 300.0;
    let bench = bench(document(Vec::new(), Vec::new()).with_areas(inner).unwrap());
    let at = |x: f64, y: f64| bench.session.target_at(bench.screen(x, y));
    assert_eq!(at(100.0, 100.0), None);
    for off in [-5.0, 0.0, 5.0] {
        assert_eq!(at(-230.0 + off, 60.0), Some(Target::Area(1)), "{off}");
        assert_eq!(at(-230.0 + off, 500.0), Some(Target::Area(0)), "{off}");
    }
    assert_eq!(at(-238.0, 500.0), None);
    // Par son titre, aussi.
    assert_eq!(at(-215.0, -74.0), Some(Target::Area(1)));
}

#[test]
fn un_rectangle_de_selection_prend_les_zones_entieres() {
    let mut bench = bench(rooms());
    bench.drag((-150.0, -110.0), (520.0, 230.0));
    assert_eq!(bench.chosen(), ["a", "b", "salle"]);
}

#[test]
fn une_poignee_tire_un_bord_sur_la_grille_sans_rien_emporter() {
    let mut bench = bench(rooms());
    bench.select("salle");
    let corner = bench.screen(500.0, 210.0);
    assert_eq!(bench.session.handle_at(corner), Some(Handle { x: 1, y: 1 }));
    bench.move_at(corner);
    assert_eq!(
        bench.tools.cursor(&bench.session),
        Cursor::Size(Handle { x: 1, y: 1 })
    );
    assert_eq!(sweep(&mut bench, (500.0, 210.0), (553.0, 262.0)), Effect::None);
    assert_eq!(place(&bench, "salle"), (230.0, 85.0, 660.0, 350.0));
    assert_eq!(bench.places(), [(0.0, 0.0), (400.0, 130.0), (210.0, 470.0)]);
    assert_eq!(bench.steps(), 1);
    // Jamais plus petite que 40 : le bord d'en face ne bouge pas.
    sweep(&mut bench, (-100.0, 90.0), (900.0, 90.0));
    assert_eq!(place(&bench, "salle"), (540.0, 85.0, 40.0, 350.0));
}

#[test]
fn echap_rend_sa_taille_a_la_zone() {
    let mut bench = bench(rooms());
    bench.select("salle");
    bench.press(500.0, 210.0);
    bench.move_to(560.0, 260.0);
    assert!(bench.session.is_reshaping());
    assert_eq!(bench.tap(Mods::NONE, Key::Escape), Effect::Taken);
    bench.release(560.0, 260.0);
    assert!(!bench.session.is_reshaping());
    assert_eq!(bench.steps(), 0);
}

#[test]
fn le_clavier_deplace_et_change_la_taille() {
    let mut bench = bench(rooms());
    bench.select("salle");
    bench.arrow(Mods::NONE, Arrow::Right);
    assert_eq!(place(&bench, "salle").0, 220.0);
    assert_eq!(bench.places()[0], (20.0, 0.0));
    bench.key(Mods::CTRL, Key::Arrow(Arrow::Right));
    bench.repeat(Mods::CTRL, Key::Arrow(Arrow::Right));
    bench.give(Input::KeyUp(Key::Arrow(Arrow::Right)));
    assert_eq!(place(&bench, "salle"), (240.0, 60.0, 640.0, 300.0));
    assert_eq!(bench.places()[0], (20.0, 0.0));
    // Une touche tenue ne fait qu'un pas à annuler.
    assert_eq!(bench.steps(), 2);
    let shift = Mods {
        shift: true,
        ..Mods::CTRL
    };
    bench.arrow(shift, Arrow::Down);
    assert_eq!(place(&bench, "salle").3, 301.0);
}

#[test]
fn retirer_la_zone_ne_retire_rien_d_autre() {
    let mut bench = bench(rooms());
    bench.select("salle");
    let said = bench.tap(Mods::NONE, Key::Delete);
    assert_eq!(sentence(said), "salle retirée. Ce qu'elle contenait reste.");
    assert_eq!(bench.session.document().devices().len(), 3);
    assert_eq!(bench.session.document().areas().len(), 1);
    bench.select("a site");
    let said = bench.tap(Mods::NONE, Key::Delete);
    assert_eq!(
        sentence(said),
        "A retiré, avec 1 câble. 1 zone est retirée aussi."
    );
}

#[test]
fn copier_coller_et_dupliquer_une_zone_la_choisissent() {
    let mut bench = bench(rooms());
    bench.select("salle");
    bench.act(Action::Copy);
    bench.act(Action::Paste);
    assert_eq!(bench.session.document().areas().len(), 3);
    assert_eq!(bench.session.document().devices().len(), 3);
    let pasted = bench.session.selection().to_vec();
    assert!(pasted.len() == 1 && bench.session.selected_area().is_some());
    bench.select("salle");
    bench.act(Action::Duplicate);
    assert_eq!(bench.session.document().areas().len(), 4);
    let own = bench.session.selected_area().unwrap();
    assert!(own.position.x > 200.0 && own.name == "salle");
}

#[test]
fn un_double_clic_ou_f2_ouvre_son_nom() {
    let mut bench = bench(rooms());
    bench.select("salle");
    assert_eq!(bench.tap(Mods::NONE, Key::F2), Effect::Rename(id("salle")));
    bench.select("");
    for _ in 0..2 {
        bench.click(-100.0, 150.0);
    }
    let at = bench.screen(-100.0, 150.0);
    assert_eq!(bench.give(Input::DoubleClick { at }), Effect::Rename(id("salle")));
}

#[test]
fn en_lecture_seule_rien_ne_change() {
    let mut bench = bench(rooms());
    bench.session.freeze(true);
    let before = bench.session.version();
    assert!(!bench.session.changes());
    bench.select("salle");
    assert!(bench.session.handles().is_empty());
    bench.press(-100.0, 150.0);
    let at = bench.screen(0.0, 150.0);
    assert_eq!(bench.give(Input::Move { at }), Effect::Failed(Refused::ReadOnly));
    bench.release_at(at, Button::Primary);
    for key in [Key::Char('z'), Key::Arrow(Arrow::Right), Key::Delete] {
        for mods in [Mods::NONE, Mods::CTRL] {
            bench.key(mods, key);
            bench.give(Input::KeyUp(key));
        }
    }
    let _ = bench.tools.pose_area(AreaKind::Site, &mut bench.session);
    bench.select("a");
    let _ = bench.tools.surround(&mut bench.session);
    bench.tools.take_area(AreaKind::Site, &mut bench.session);
    let at = bench.screen(300.0, -300.0);
    assert!(bench.tools.tracing().is_none());
    bench.press_at(at, Button::Primary);
    bench.release_at(at, Button::Primary);
    assert_eq!(bench.session.version(), before);
}

#[test]
fn la_recherche_trouve_les_zones_sur_toutes_les_pages() {
    let mut bench = bench(rooms());
    let found = |bench: &Bench, text: &str| -> Vec<ObjectId> {
        let found = bench.session.search_areas(text, 10);
        found.into_iter().map(|found| found.area.id.clone()).collect()
    };
    assert_eq!(found(&bench, "SALLE"), ids("salle"));
    assert!(found(&bench, " ").is_empty());
    bench.session.reveal_area(&id("site"));
    assert_eq!(bench.chosen(), ["site"]);
    let free = Rect::from_points(
        bench.session.view().to_screen(bench.session.view().origin),
        kyf_scene::Point::new(1200.0, 1000.0),
    );
    let place = bench
        .session
        .place_of_area(bench.session.area(&id("site")).unwrap());
    assert!(free.contains(place.min) && free.contains(place.max));
}

#[test]
fn le_clavier_passe_par_les_zones_et_les_dit() {
    let mut bench = bench(rooms());
    bench.select("salle");
    assert_eq!(
        bench.session.name(&id("salle")).as_deref(),
        Some("salle, salle, 2 équipements, choisie")
    );
    bench.select("");
    assert_eq!(
        bench.session.name(&id("site")).as_deref(),
        Some("site, salle, 3 équipements")
    );
}

/// Ce qui change d'une zone se voit sans attendre le plan, et rien ne se voit deux fois.
#[test]
fn une_zone_se_voit_a_sa_place_sans_attendre_le_plan() {
    let mut bench = bench(rooms());
    let frames = |bench: &Bench| -> Vec<(String, Rect)> {
        let shown = bench.session.shown(5000.0, 5000.0, |_| false);
        let shown = shown.map(|shown| shown.item);
        let all = bench.session.late_frames().iter().chain(shown);
        let all = all.filter_map(|item| match &item.shape {
            Shape::Area(frame) => Some((item.object.to_string(), frame.rect)),
            _ => None,
        });
        all.collect()
    };
    assert_eq!(frames(&bench).len(), 2);
    assert!(bench.session.late_frames().is_empty());
    let change = Command::Areas(AreaCommand::Set {
        objects: ids("salle"),
        setting: AreaSetting::Kind(AreaKind::Site),
    });
    bench.session.play(&change).unwrap();
    assert_eq!(bench.session.late_frames().len(), 1);
    assert_eq!(frames(&bench).len(), 2);
    bench.settle();
    assert!(bench.session.late_frames().is_empty());
    bench.press(-100.0, 150.0);
    bench.move_to(-40.0, 150.0);
    let all = frames(&bench);
    assert_eq!(all.len(), 2);
    let own = all.iter().find(|(name, _)| name == "salle").unwrap();
    assert_eq!(own.1.min.x, -40.0);
    assert_eq!(bench.session.late_titles().len(), 1);
    bench.release(-40.0, 150.0);
    bench.session.undo().unwrap();
    assert_eq!(frames(&bench).len(), 2);
    bench.select("salle");
    bench.act(Action::Delete);
    assert_eq!(frames(&bench).len(), 1);
}

#[test]
fn un_nom_de_zone_trop_long_se_dit() {
    let mut bench = bench(rooms());
    let name = "x".repeat(121);
    let area = id("salle");
    let refused = bench
        .session
        .play(&Command::Areas(AreaCommand::Rename { area, name }));
    let refused: Refused = refused.unwrap_err();
    assert_eq!(
        texts::refused(&refused).to_string(),
        "Un nom de zone a 120 caractères au plus."
    );
}

#[test]
fn ranger_des_zones_les_aligne_avec_leur_contenu() {
    let areas = vec![
        area("un", (0.0, 0.0), (200.0, 200.0)),
        area("deux", (400.0, 130.0), (200.0, 200.0)),
    ];
    let mut bench = bench(trio().with_areas(areas).unwrap());
    let said = kyf_app::arrange::play(&mut bench.session, ids("un deux"), kyf_app::Arrange::Row);
    assert_eq!(said.unwrap().to_string(), "Zones alignées en ligne.");
    let (one, two) = (place(&bench, "un"), place(&bench, "deux"));
    assert_eq!(one.1, two.1);
    assert_eq!(bench.places()[0].1, one.1);
}

#[test]
fn cinq_mille_zones_restent_fluides() {
    let areas = (0..5000).map(|rank| {
        let (x, y) = (f64::from(rank % 100) * 220.0, f64::from(rank / 100) * 220.0);
        area(&format!("z{rank}"), (x, y), (200.0, 200.0))
    });
    let own = document(vec![device("a", 0.0, 0.0)], Vec::new());
    let own = own.with_areas(areas.collect()).unwrap();
    let start = std::time::Instant::now();
    let mut bench = bench(own);
    bench.press(-100.0, 50.0);
    assert_eq!(bench.chosen(), ["z0"]);
    for step in 0..60 {
        bench.move_to(-100.0 + f64::from(step) * 5.0, 50.0);
        let shown = bench.session.shown(1200.0, 1000.0, |_| false).count();
        assert!(shown < 200);
    }
    bench.release(195.0, 50.0);
    bench.act(Action::SelectAll);
    bench.arrow(Mods::NONE, Arrow::Right);
    bench.settle();
    let spent = start.elapsed();
    println!("5 000 zones : {spent:?}");
    assert!(spent.as_secs() < 20, "{spent:?}");
}

/// Un titre coupé à la largeur de sa zone se lit en entier au survol, et nulle part ailleurs.
#[test]
fn un_titre_coupe_se_donne_en_entier() {
    let name = "Salle des serveurs du troisième étage, côté cour";
    let areas = vec![
        area(name, (0.0, 0.0), (200.0, 160.0)),
        area("site", (600.0, 0.0), (400.0, 160.0)),
    ];
    let mut bench = bench(trio().with_areas(areas).unwrap());
    let titles = |bench: &Bench| -> Vec<Rect> {
        let items = bench.session.scene().items.iter();
        let titles = items.filter(|item| matches!(item.shape, Shape::Title(_)));
        titles
            .filter_map(|item| item.on_screen(&bench.session.view()))
            .collect()
    };
    let places = titles(&bench);
    assert_eq!(places.len(), 2);
    let said: Vec<Option<String>> = places
        .iter()
        .map(|place| {
            let entire = bench.session.entire(Some(place.center()));
            entire.map(|(_, text)| text.to_owned())
        })
        .collect();
    assert!(
        said.contains(&Some(name.to_owned())) && said.contains(&None),
        "{said:?}"
    );
    bench.settle();
    assert!(bench.session.entire(None).is_none());
}

fn named(bench: &Bench) -> Vec<String> {
    let areas = bench.session.sheet().areas().iter();
    areas.map(|area| area.name.clone()).collect()
}

/// Une zone est à la page où on la trace, où on la colle, et suit la sienne quand on la double ou la retire.
#[test]
fn les_zones_vont_et_viennent_avec_leur_page() {
    let mut bench = bench(rooms());
    let play = |bench: &mut Bench, command: PageCommand| {
        bench.session.play(&Command::Pages(command)).unwrap().unwrap();
        bench.settle();
    };
    let go = |bench: &mut Bench, page: usize| {
        bench.session.go_to_page(page);
        bench.settle();
    };
    play(&mut bench, PageCommand::Add { after: 0 });
    go(&mut bench, 1);
    assert!(bench.session.sheet().areas().is_empty());

    assert!(bench.tools.take_area(AreaKind::Building, &mut bench.session));
    let middle = bench.session.view().to_plan(Point::new(600.0, 500.0));
    let done = sweep(
        &mut bench,
        (middle.x - 90.0, middle.y - 70.0),
        (middle.x + 90.0, middle.y + 70.0),
    );
    assert!(matches!(done, Effect::Rename(_)));
    bench.settle();
    assert_eq!(named(&bench), ["Bâtiment"]);

    go(&mut bench, 0);
    assert_eq!(named(&bench), ["site", "salle"]);
    bench.select("salle");
    bench.act(Action::Copy);
    go(&mut bench, 1);
    bench.act(Action::Paste);
    bench.settle();
    assert_eq!(named(&bench), ["Bâtiment", "salle"]);

    play(&mut bench, PageCommand::Duplicate { page: 1 });
    go(&mut bench, 2);
    assert_eq!(named(&bench), ["Bâtiment", "salle"]);
    // La copie est une autre zone : la retirer laisse l'originale.
    let copy = bench.session.sheet().areas()[0].id.clone();
    bench.session.select_only([copy]);
    bench.act(Action::Delete);
    bench.settle();
    assert_eq!(named(&bench), ["salle"]);
    go(&mut bench, 1);
    assert_eq!(named(&bench), ["Bâtiment", "salle"]);

    play(&mut bench, PageCommand::Remove { page: 1 });
    assert_eq!(bench.session.document().page_count(), 2);
    assert_eq!(bench.session.document().areas().len(), 3);
    go(&mut bench, 0);
    assert_eq!(named(&bench), ["site", "salle"]);
    go(&mut bench, 1);
    assert_eq!(named(&bench), ["salle"]);
    assert!(bench.session.undo().unwrap());
    bench.settle();
    assert_eq!(bench.session.document().areas().len(), 5);
}

/// Un fichier à plusieurs pages, avec des zones : il s'ouvre, se modifie, et rien ne s'y perd.
#[test]
fn un_fichier_de_plusieurs_pages_avec_des_zones_se_modifie() {
    let mut first = Session::new(rooms());
    let add = Command::Pages(PageCommand::Duplicate { page: 0 });
    first.play(&add).unwrap().unwrap();
    let bytes = first.saving().bytes(None).unwrap();
    let mut session = kyf_app::files::open(&bytes).unwrap().session;
    assert!(session.changes());
    session.resize(1200.0, 1000.0);
    session.go_to_page(1);
    let own = session.sheet().areas()[0].clone();
    let set = Command::Areas(AreaCommand::Set {
        objects: vec![own.id.clone()],
        setting: AreaSetting::Kind(AreaKind::Building),
    });
    session.play(&set).unwrap().unwrap();
    let mut tools = Tools::default();
    let done = tools.pose_area(AreaKind::Room, &mut session);
    assert!(matches!(done, Effect::Rename(_)), "{done:?}");
    let again = kyf_app::files::open(&session.saving().bytes(None).unwrap()).unwrap();
    let document = again.session.document();
    assert_eq!(document, session.document());
    let count = |page: usize| session.shared().on_page(page).areas().len();
    assert_eq!([count(0), count(1)], [2, 3]);
}

#[test]
fn une_zone_etroite_garde_sa_largeur_quand_sa_hauteur_change() {
    let narrow = area("fin", (0.0, 0.0), (12.0, 200.0));
    let own = document(Vec::new(), Vec::new()).with_areas(vec![narrow]).unwrap();
    let mut bench = bench(own);
    bench.select("fin");
    sweep(&mut bench, (0.0, 100.0), (0.0, 150.0));
    assert_eq!(place(&bench, "fin"), (0.0, 30.0, 12.0, 260.0));
    bench.arrow(Mods::CTRL, Arrow::Down);
    let (x, _, width, height) = place(&bench, "fin");
    assert_eq!((x, width), (0.0, 12.0));
    assert!(height > 260.0);
}

/// Tab entre dans le plan par où l'on commence à lire, et Maj+Tab refait le chemin à l'envers.
#[test]
fn tab_entre_par_les_zones_puis_va_aux_equipements() {
    let mut bench = bench(rooms());
    let spots = bench.session.spots();
    let read = bench.session.in_sight(spots);
    let read: Vec<ObjectId> = read.into_iter().map(|(spot, _)| spot.id).collect();
    let is_area = |id: &ObjectId| bench.session.area(id).is_some();
    let areas = read.iter().take_while(|id| is_area(id)).count();
    assert!(areas > 0 && read[areas..].iter().all(|id| !is_area(id)));
    // Un câble à la main ne va qu'aux équipements.
    let held = bench.session.stops(true).current.unwrap();
    assert_eq!(held.id, read[areas]);
    let mut met = Vec::new();
    let mut spot = bench.session.spots().current;
    while let Some(here) = spot {
        bench.session.go_to(Some(&here.id), Insets::default());
        met.push(here.id);
        spot = bench.session.spots().next;
    }
    assert_eq!(met[..read.len()], read);
    let mut back = vec![met[met.len() - 1].clone()];
    while let Some(here) = bench.session.spots().previous {
        bench.session.go_to(Some(&here.id), Insets::default());
        back.push(here.id);
    }
    back.reverse();
    assert_eq!(back, met);
}

/// Ce que lit le lecteur d'écran ne coûte pas un parcours du schéma par zone, et compte comme pour une seule.
#[test]
fn cinq_mille_zones_se_disent_sans_attendre() {
    let areas = (0..5000).map(|rank| {
        let side = 100.0 + f64::from(rank);
        area(&format!("z{rank}"), (f64::from(rank % 7), 0.0), (side, side))
    });
    let devices = (0..5000).map(|rank| {
        let (x, y) = (f64::from(rank % 100) * 50.0, f64::from(rank / 100) * 50.0);
        device(&format!("d{rank}"), x - 2_500.0, y - 1_250.0)
    });
    let own = document(devices.collect(), Vec::new());
    let bench = bench(own.with_areas(areas.collect()).unwrap());
    let start = std::time::Instant::now();
    let read = bench.session.in_sight(bench.session.spots());
    let spent = start.elapsed();
    println!("5 000 zones dites : {spent:?}");
    let areas = read
        .iter()
        .filter(|(spot, _)| bench.session.area(&spot.id).is_some());
    let areas: Vec<_> = areas.collect();
    assert_eq!(areas.len(), 5000);
    for (spot, _) in areas.iter().step_by(97) {
        let inside = bench.session.inside(std::slice::from_ref(&spot.id));
        let inside = inside
            .iter()
            .filter(|id| bench.session.sheet().rank(id).is_some());
        let count = inside.count();
        let said = spot.name.split(", ").nth(2).unwrap();
        let said: String = said.chars().filter(char::is_ascii_digit).collect();
        assert_eq!(said.parse::<usize>().unwrap_or(0), count, "{}", spot.name);
        assert_eq!(bench.session.name(&spot.id).as_ref(), Some(&spot.name));
    }
    assert!(spent.as_millis() < 1_500, "{spent:?}");
}
