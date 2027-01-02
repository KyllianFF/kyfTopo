//! « Voisinage » (planche 2U) : ce que le plan montre, le nombre de câbles cachés, et ce qui en fait sortir, dans l'application entière.

use super::add::message;
use super::display::{bar_button, plain, press, undo};
use super::modify::{at, click, drag, names_chosen, release, written};
use super::ports::{click_on, id, key, places, view};
use super::review::{enter, sized, wait};
use super::*;
use kyf_app::model::{
    Area, Device, Document, Extent, Link, Medium, Note, NoteKind, ObjectId, Page, Position, Presence, VlanId,
};
use kyf_app::neighbours::texts;

const SIZES: [[f32; 2]; 5] = [
    [470.0, 540.0],
    [620.0, 540.0],
    [900.0, 590.0],
    [1280.0, 800.0],
    [3440.0, 1440.0],
];
const SEEN: [&str; 4] = ["PC-201", "SW-Core", "SW-Etage2", "Tel-201"];
const PASS: &str = "SW-Core, 4 autres câbles\u{a0}: passer à son voisinage";

/// La touche N, sur le plan.
fn turn(window: &mut Window) {
    typed(window, "n");
    window.run();
    settle(window);
}

/// Choisit cet équipement, puis montre son voisinage.
fn near(window: &mut Window, name: &str) {
    let device = id(window, name);
    window.state_mut().session_mut().select(Some(device));
    window.run();
    turn(window);
    assert!(is_near(window), "{name}");
}

fn is_near(window: &Window) -> bool {
    window.state().session().neighbours().is_some()
}

fn opened(size: [f32; 2]) -> Window {
    let mut window = plain(size);
    near(&mut window, "SW-Etage2");
    window
}

/// Les noms d'équipements écrits sur le plan, dans l'ordre des lettres.
fn drawn(window: &Window) -> Vec<String> {
    let devices = window.state().session().document().devices();
    let mut all: Vec<String> = written(window)
        .into_iter()
        .map(|(text, _)| text)
        .filter(|text| devices.iter().any(|device| device.name == *text))
        .collect();
    all.sort();
    all.dedup();
    all
}

fn button(window: &Window, name: &str) -> Option<egui::Rect> {
    let mut all = window.query_all_by_role_and_label(Role::Button, name);
    all.next().map(|node| node.rect())
}

/// Ceux des câbles cachés que l'on voit, et leur place.
fn counts(window: &Window) -> Vec<egui::Rect> {
    let all = window.query_all_by_role(Role::Button);
    let own = all.filter(|node| {
        let name = node.accesskit_node().label();
        name.is_some_and(|name| name.ends_with("passer à son voisinage"))
    });
    own.map(|node| node.rect()).collect()
}

/// N ne laisse que le centre et ses voisins ; N de nouveau rend la page, au même endroit, sans rien changer au schéma.
#[test]
fn n_ne_montre_que_les_voisins_puis_rend_la_page() {
    for is_locked in [false, true] {
        let mut window = plain([1280.0, 800.0]);
        window.state_mut().session_mut().freeze(is_locked);
        let whole = drawn(&window);
        assert!(whole.len() > SEEN.len());
        let (version, before) = (window.state().session().version(), view(&window));
        near(&mut window, "SW-Etage2");
        assert_eq!(drawn(&window), SEEN);
        assert!(view(&window).zoom <= 1.5 && view(&window) != before);
        assert!(message(&window).contains("Voisinage de SW-Etage2\u{a0}: 4 équipements sur 13."));
        assert_eq!(names_chosen(&window), ["SW-Etage2"]);
        let plan = window.get_by_role(Role::Canvas).accesskit_node().label().unwrap();
        assert!(plan.contains("4 équipements sur 13"), "{plan}");
        // Échap n'en sort pas.
        key(&mut window, Key::Escape);
        key(&mut window, Key::Escape);
        assert!(is_near(&window));
        turn(&mut window);
        assert!(!is_near(&window));
        assert_eq!((drawn(&window), view(&window)), (whole, before));
        assert!(message(&window).contains(texts::LEFT));
        let session = window.state().session();
        assert_eq!(session.version(), version);
        assert!(!session.can_undo() && !session.can_redo());
    }
}

/// Quand N ne peut rien montrer, il le dit, et rien ne change.
#[test]
fn n_dit_pourquoi_il_ne_montre_rien() {
    let alone = Device::new(
        ObjectId::new("seul"),
        "serveur",
        "SRV-Essai",
        Position { x: 300.0, y: 0.0 },
    );
    let siege = kyf_app::samples::siege().unwrap();
    let mut devices = siege.devices().to_vec();
    devices.push(alone);
    let document = Document::new("Siège", devices, siege.links().to_vec()).unwrap();
    let mut window = sized([1280.0, 800.0], document);
    let chooses = |window: &mut Window, names: &[&str]| {
        let ids: Vec<ObjectId> = names.iter().map(|name| id(window, name)).collect();
        window.state_mut().session_mut().select_only(ids);
        window.run();
    };
    for (names, why) in [
        (&[][..], "Choisissez d'abord un équipement."),
        (&["SW-Core", "FW-1"][..], "Choisissez un seul équipement."),
        (&["SRV-Essai"][..], "SRV-Essai n'a aucun câble sur cette page."),
    ] {
        chooses(&mut window, names);
        let before = view(&window);
        turn(&mut window);
        assert!(!is_near(&window), "{names:?}");
        assert_eq!(view(&window), before);
        assert!(message(&window).contains(why), "{why} : {}", message(&window));
    }
}

/// Ce qui est caché ne s'attrape pas : ni d'un clic, ni d'un cadre, ni par Ctrl+A, ni par Tab.
#[test]
fn ce_qui_est_cache_ne_se_choisit_pas() {
    let mut window = opened([1280.0, 800.0]);
    // FW-1 est au-dessus de SW-Core : on l'amène au milieu de la fenêtre.
    let by = pos2(640.0, 400.0) - at(&window, "FW-1");
    let session = window.state_mut().session_mut();
    session.pan_by(f64::from(by.x), f64::from(by.y));
    settle(&mut window);
    let place = at(&window, "FW-1");
    click(&mut window, place, Modifiers::NONE);
    window.run();
    assert!(names_chosen(&window).is_empty());
    drag(&mut window, place - vec2(60.0, 40.0), place + vec2(60.0, 40.0));
    release(&mut window, place + vec2(60.0, 40.0));
    window.run();
    assert!(names_chosen(&window).is_empty());
    window.key_press_modifiers(Modifiers::COMMAND, Key::A);
    window.run();
    let mut all = names_chosen(&window);
    all.sort();
    assert_eq!(all, SEEN);
    for _ in 0..12 {
        key(&mut window, Key::ArrowRight);
        let all = names_chosen(&window);
        assert!(all.iter().all(|name| SEEN.contains(&name.as_str())), "{all:?}");
    }
    assert!(is_near(&window));
}

/// « + 4 » à côté de SW-Core : sa bulle, et un clic passe à lui.
#[test]
fn le_nombre_passe_au_voisinage_de_l_autre() {
    let mut window = opened([1280.0, 800.0]);
    assert!(written(&window).iter().any(|(text, _)| text == "+\u{a0}4"));
    let place = button(&window, PASS).unwrap();
    let (icon, _) = places(&window, "SW-Core");
    assert!(place.right() <= icon.left() && icon.y_range().contains(place.center().y));
    window.hover_at(place.center());
    window.run_steps(60);
    assert!(window.query_by_label("4 autres câbles").is_some());
    click(&mut window, place.center(), Modifiers::NONE);
    settle(&mut window);
    assert_eq!(names_chosen(&window), ["SW-Core"]);
    let centre = window.state().session().neighbours().unwrap().centre.clone();
    assert_eq!(centre, id(&window, "SW-Core"));
    assert!(drawn(&window).contains(&"SW-Serveurs".to_owned()));
    assert!(message(&window).contains("Voisinage de SW-Core"));
    // Choisir un voisin ne change pas le centre, et le plan ne saute pas.
    let before = view(&window);
    click_on(&mut window, "SW-Etage2");
    settle(&mut window);
    assert_eq!(view(&window), before);
    assert_eq!(window.state().session().neighbours().unwrap().centre, centre);
}

/// Les nombres tiennent entre les barres, sans cacher ni un équipement, ni un nom, et rien ne dépasse du cadrage.
#[test]
fn les_nombres_tiennent_a_toutes_les_tailles() {
    for size in SIZES {
        for (name, is_legend) in [
            ("SW-Etage2", false),
            ("SW-Core", false),
            ("FW-1", false),
            ("SW-Etage2", true),
        ] {
            let mut window = plain(size);
            near(&mut window, name);
            if is_legend {
                typed(&window, "l");
                settle(&mut window);
            }
            let all = counts(&window);
            if size[0] >= 900.0 && !is_legend {
                let near = window.state().session().neighbours().unwrap();
                assert_eq!(all.len(), near.more.len(), "{name} {size:?}");
            }
            let whole = egui::Rect::from_min_size(egui::Pos2::ZERO, size.into());
            for place in &all {
                assert!(whole.contains_rect(*place), "{name} {size:?} {place:?}");
                let mut bars = bars(&window);
                bars.extend(is_legend.then(|| area(&window, "Légende")));
                assert!(
                    !bars.iter().any(|bar| bar.intersects(*place)),
                    "{name} {size:?} {place:?}"
                );
                for device in drawn(&window) {
                    let (icon, text) = places(&window, &device);
                    for other in [Some(icon), text].into_iter().flatten() {
                        assert!(
                            !other.shrink(1.0).intersects(*place),
                            "{name} {size:?} {device} {place:?} {other:?}"
                        );
                    }
                }
            }
        }
    }
}

/// Sur un plan serré, un nombre qui cacherait un texte ne se montre pas : il suffit d'approcher.
#[test]
fn un_nombre_ne_cache_jamais_un_texte() {
    let mut places = 0;
    for rank in 0..12 {
        let mut window = build(builder(Theme::Light, [470.0, 540.0], 1.0), Sample::Generated(50));
        let session = window.state_mut().session_mut();
        let device = session.document().devices()[rank].id.clone();
        session.select(Some(device));
        if session.turn_near(Default::default()).is_err() {
            continue;
        }
        for zoom in [0.45, 0.6, 0.8] {
            let session = window.state_mut().session_mut();
            session.zoom_to(zoom, Point::default());
            settle(&mut window);
            let all = counts(&window);
            let whole = Rect::from_points(Point::default(), Point::new(470.0, 540.0));
            let texts: Vec<egui::Rect> = window
                .state()
                .session()
                .readable(&whole)
                .filter(|(_, is_text)| *is_text)
                .map(|(own, _)| {
                    let corner = |own: Point| pos2(own.x as f32, own.y as f32);
                    egui::Rect::from_min_max(corner(own.min), corner(own.max))
                })
                .collect();
            for place in &all {
                let under = texts.iter().find(|text| text.intersects(*place));
                assert_eq!(under, None, "{rank} {zoom} {place:?}");
            }
            places += all.len();
        }
    }
    assert!(places > 20, "{places}");
}

/// Pendant que la main tient quelque chose, un clic sur un nombre est pour le plan.
#[test]
fn un_cable_en_main_passe_sur_un_nombre() {
    let mut window = opened([1280.0, 800.0]);
    assert!(button(&window, PASS).is_some());
    typed(&window, "c");
    window.run();
    click_on(&mut window, "PC-201");
    assert!(counts(&window).is_empty());
    assert!(written(&window).iter().any(|(text, _)| text == "+\u{a0}4"));
}

/// Chercher, la revue et l'adressage montrent ce qui est caché : on sort, sans revenir au cadrage d'avant.
#[test]
fn aller_a_un_equipement_cache_fait_sortir() {
    let mut window = opened([1280.0, 800.0]);
    seek(&mut window);
    typed(&window, "FW-1");
    window.run();
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert!(!is_near(&window));
    assert_eq!(names_chosen(&window), ["FW-1"]);

    // Un voisin, lui, se trouve sans sortir.
    let mut window = opened([1280.0, 800.0]);
    seek(&mut window);
    typed(&window, "PC-201");
    window.run();
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert!(is_near(&window));
    assert_eq!(names_chosen(&window), ["PC-201"]);

    // Le premier point de la planche met en cause PC-101, caché.
    let mut window = sized([1280.0, 800.0], super::review::planche());
    near(&mut window, "Tel-201");
    enter(&mut window);
    wait(&mut window);
    assert!(is_near(&window));
    for _ in 0..3 {
        key(&mut window, Key::ArrowDown);
        settle(&mut window);
    }
    assert!(!is_near(&window));
    let chosen = names_chosen(&window);
    let drawn = drawn(&window);
    assert!(chosen.iter().all(|name| drawn.contains(name)), "{chosen:?}");
}

/// Le point choisi dans la Revue écrit ses noms de loin. Caché, aucun.
#[test]
fn de_loin_un_point_de_la_revue_ne_nomme_rien_de_cache() {
    let mut window = sized([1280.0, 800.0], super::review::planche());
    enter(&mut window);
    for _ in 0..3 {
        key(&mut window, Key::ArrowDown);
        settle(&mut window);
        let chosen = names_chosen(&window);
        let centre = id(&window, "FW-2");
        let session = window.state_mut().session_mut();
        session.select(Some(centre));
        session.turn_near(Default::default()).unwrap();
        session.zoom_to(0.2, Point::default());
        settle(&mut window);
        let drawn = drawn(&window);
        let hides = |name: &String| window.state().session().hides(id(&window, name).as_str());
        assert!(!drawn.iter().any(hides), "{chosen:?} {drawn:?}");
        window.state_mut().session_mut().leave_near();
        settle(&mut window);
    }
}

/// Pendant que l'on déplace un voisin, ses câbles cachés ne se dessinent pas non plus.
#[test]
fn deplacer_un_voisin_ne_montre_pas_ses_cables_caches() {
    let mut window = opened([1280.0, 800.0]);
    let core = at(&window, "SW-Core");
    let by = pos2(640.0, 400.0) - core;
    let session = window.state_mut().session_mut();
    session.pan_by(f64::from(by.x), f64::from(by.y));
    settle(&mut window);
    // Entre SW-Core et SW-Etage1, juste dessous : un câble caché y passe, et rien d'autre.
    let (from, to) = (at(&window, "SW-Core"), at(&window, "SW-Etage1"));
    let spot = egui::Rect::from_center_size(to - vec2(0.0, 60.0), vec2(30.0, 30.0));
    let inked = |window: &Window| {
        let shapes = window.output().shapes.iter();
        let touches = |shape: &Shape| {
            let place = shape.visual_bounding_rect();
            place.intersects(spot) && place.width() < 700.0 && place.height() < 500.0
        };
        shapes.filter(|own| touches(&own.shape)).count()
    };
    assert!(from.y < spot.top());
    assert_eq!(inked(&window), 0);
    drag(&mut window, from, from + vec2(12.0, 8.0));
    assert_eq!(inked(&window), 0);
    release(&mut window, from + vec2(12.0, 8.0));
    settle(&mut window);
    assert!(is_near(&window));
    // Avec toute la page, un câble y passe bien.
    let (seen, hidden) = (view(&window), id(&window, "FW-1"));
    let session = window.state_mut().session_mut();
    session.uncover([&hidden]);
    session.set_view(seen);
    settle(&mut window);
    assert!(!is_near(&window) && inked(&window) > 0);
}

/// Là où le VLAN suivi s'arrête, l'alerte d'un câble caché ne se dessine pas.
#[test]
fn l_alerte_d_un_cable_cache_ne_se_voit_pas() {
    use super::follow::{one_sided, triangles};
    for (name, count) in [("SW-Serveurs", 0), ("SW-Etage2", 1)] {
        let mut window = sized([1280.0, 800.0], one_sided());
        window.state_mut().session_mut().follow(VlanId::new(30));
        settle(&mut window);
        assert_eq!(triangles(&window), 1);
        near(&mut window, name);
        assert_eq!(triangles(&window), count, "{name}");
        // De loin, l'étiquette laisse son triangle seul.
        let session = window.state_mut().session_mut();
        session.zoom_to(0.4, Point::default());
        session.fit(Default::default());
        session.zoom_to(0.4, Point::new(640.0, 400.0));
        settle(&mut window);
        assert_eq!(triangles(&window), count, "{name}, de loin");
    }
}

/// Le tiroir a fait glisser le plan : en sortant, on retrouve la vue d'avant lui.
#[test]
fn le_glissement_du_tiroir_ne_se_garde_pas() {
    let mut slides = 0;
    for name in ["Tel-201", "PC-201", "SW-Etage2", "FW-2"] {
        let mut window = plain([1000.0, 700.0]);
        let before = view(&window);
        click_on(&mut window, name);
        super::properties::alt_enter(&mut window);
        settle(&mut window);
        slides += usize::from(view(&window) != before);
        // Le plan reprend le clavier au tiroir.
        click_on(&mut window, name);
        turn(&mut window);
        assert!(is_near(&window), "{name}");
        turn(&mut window);
        assert!(!is_near(&window), "{name}");
        assert_eq!(view(&window), before, "{name}");
    }
    assert!(slides > 0);
}

/// Le VLAN suivi et le voisinage s'allument et s'éteignent l'un sans l'autre.
#[test]
fn le_vlan_suivi_reste_avec_le_voisinage() {
    let mut window = opened([1280.0, 800.0]);
    window.state_mut().session_mut().follow(VlanId::new(30));
    settle(&mut window);
    assert_eq!(drawn(&window), SEEN);
    press(&mut window, "VLAN suivant");
    assert!(is_near(&window));
    turn(&mut window);
    assert!(!is_near(&window));
    assert!(window.state().session().followed().is_some());
}

/// Retirer un voisin dit combien de ses câbles ne se voyaient pas. Annuler le rend ; annuler ce qui est caché fait sortir.
#[test]
fn modifier_dans_le_voisinage_se_dit() {
    let mut window = plain([1280.0, 800.0]);
    let (objects, by) = (vec![id(&window, "FW-1")], Position { x: 0.0, y: -30.0 });
    let session = window.state_mut().session_mut();
    session.play(&kyf_app::Command::Move { objects, by }).unwrap();
    settle(&mut window);
    near(&mut window, "SW-Etage2");
    click_on(&mut window, "SW-Core");
    key(&mut window, Key::Delete);
    settle(&mut window);
    let said = message(&window);
    assert!(said.contains("avec 5 câbles. 4 câbles étaient cachés."), "{said}");
    assert_eq!(drawn(&window), ["PC-201", "SW-Etage2", "Tel-201"]);
    undo(&mut window);
    assert_eq!(drawn(&window), SEEN);
    undo(&mut window);
    assert!(!is_near(&window));
    assert!(drawn(&window).contains(&"FW-1".to_owned()));
}

/// Ni dans un champ, ni pendant un aperçu du rangement, N et L ne changent le plan.
#[test]
fn n_et_l_ne_servent_que_sur_le_plan() {
    let mut window = opened([1280.0, 800.0]);
    seek(&mut window);
    for letter in ["n", "l"] {
        typed(&window, letter);
        window.run();
    }
    assert!(is_near(&window) && !is_legend(&window));
    let mut window = plain([1280.0, 800.0]);
    let core = id(&window, "SW-Core");
    window.state_mut().session_mut().select(Some(core));
    window.key_press_modifiers(Modifiers::NONE, Key::N);
    window.run();
    assert!(!is_near(&window), "la lettre, pas la touche");
}

fn is_legend(window: &Window) -> bool {
    is_shown(window, "Légende")
}

/// L montre la légende, puis la cache. L'outil en main y reste.
#[test]
fn l_montre_et_cache_la_legende() {
    for size in SIZES {
        let mut window = plain(size);
        for wanted in [true, false, true] {
            typed(&window, "l");
            settle(&mut window);
            assert_eq!(is_legend(&window), wanted, "{size:?}");
        }
    }
    let mut window = plain([1280.0, 800.0]);
    for letter in ["c", "l"] {
        typed(&window, letter);
        window.run();
    }
    assert!(is_legend(&window));
    click_on(&mut window, "SW-Core");
    assert!(is_shown(&window, "Ports"));
    // Le menu des ports a le clavier.
    typed(&window, "l");
    window.run();
    assert!(is_legend(&window));
}

/// Présenter montre la page entière, et l'on retrouve ensuite le voisinage.
#[test]
fn presenter_montre_la_page_entiere() {
    let mut window = opened([1280.0, 800.0]);
    typed(&window, "p");
    window.run_steps(30);
    settle(&mut window);
    assert!(window.state().presenting().is_some());
    assert!(drawn(&window).contains(&"FW-1".to_owned()));
    key(&mut window, Key::Escape);
    settle(&mut window);
    assert!(window.state().presenting().is_none() && is_near(&window));
    assert_eq!(drawn(&window), SEEN);
}

/// Un câble court, avec une zone et une note : le nombre, la zone et la note, à part du siège.
fn zoned() -> Document {
    let siege = kyf_app::samples::siege().unwrap();
    let place = |name: &str| {
        let mut all = siege.devices().iter();
        all.find(|device| device.name == name).unwrap().position
    };
    let (floor, phone) = (place("SW-Etage2"), place("Tel-201"));
    let middle = Position {
        x: floor.x,
        y: f64::midpoint(floor.y, phone.y) + 20.0,
    };
    let size = Extent {
        width: 440.0,
        height: phone.y - floor.y + 180.0,
    };
    let area = Area {
        name: "Étage 2".to_owned(),
        ..Area::new(ObjectId::new("etage"), middle, size)
    };
    let beside = Position {
        x: floor.x + 300.0,
        y: floor.y,
    };
    let note = Note::new(ObjectId::new("note"), NoteKind::Note, "À vérifier", beside);
    siege
        .clone()
        .with_areas(vec![area])
        .unwrap()
        .with_notes(vec![note])
        .unwrap()
}

/// Une zone autour d'un équipement montré se voit, mais ne se choisit pas : elle emporterait ce qui est caché. Une note se cache.
#[test]
fn une_zone_se_voit_sans_se_choisir_et_une_note_se_cache() {
    let mut window = plain([1280.0, 800.0]);
    *window.state_mut().session_mut() = Session::new(zoned());
    settle(&mut window);
    let writes = |window: &Window, wanted: &str| written(window).into_iter().find(|(text, _)| text == wanted);
    assert!(writes(&window, "À vérifier").is_some());
    near(&mut window, "SW-Etage2");
    assert!(writes(&window, "À vérifier").is_none());
    assert!(writes(&window, "Étage 2").is_some());
    // Son bord de gauche, où ne passe aucun câble.
    let edge = |window: &Window| {
        let session = window.state().session();
        let area = &session.document().areas()[0];
        let left = area.position.x - area.size.width / 2.0;
        let place = session
            .view()
            .to_screen(Point::new(left, area.position.y + area.size.height / 4.0));
        pos2(place.x as f32, place.y as f32)
    };
    let place = edge(&window);
    click(&mut window, place, Modifiers::NONE);
    settle(&mut window);
    assert!(window.state().session().selection().is_empty());
    turn(&mut window);
    assert!(!is_near(&window));
    let place = edge(&window);
    click(&mut window, place, Modifiers::NONE);
    settle(&mut window);
    assert_eq!(window.state().session().selection(), [ObjectId::new("etage")]);
}

/// Pendant l'aperçu d'un rangement, N ne change rien : on garde ou on refuse d'abord.
#[test]
fn pendant_un_apercu_n_ne_fait_rien() {
    let mut window = plain([1280.0, 800.0]);
    let core = id(&window, "SW-Core");
    window.state_mut().session_mut().select(Some(core));
    window.run();
    press(&mut window, "Réorganiser");
    press(&mut window, "Ranger par rôle…");
    let start = Instant::now();
    while bar_button(&window, "Refuser").is_none() {
        assert!(start.elapsed() < Duration::from_secs(30));
        std::thread::sleep(Duration::from_millis(1));
        window.step();
    }
    turn(&mut window);
    assert!(!is_near(&window) && bar_button(&window, "Refuser").is_some());
    press(&mut window, "Refuser");
    assert!(!is_near(&window));
}

/// A, B et C en file sur la première de deux pages ; B est aussi sur la seconde.
fn two_pages() -> Document {
    let pages = ["p1", "p2"].map(|name| Page {
        id: ObjectId::new(name),
        name: name.to_owned(),
    });
    let device = |name: &str, y: f64| Device {
        page: Some(pages[0].id.clone()),
        elsewhere: if name == "B" {
            vec![Presence {
                page: pages[1].id.clone(),
                position: Position { x: 0.0, y: 0.0 },
            }]
        } else {
            Vec::new()
        },
        ..Device::new(ObjectId::new(name), "switch", name, Position { x: 0.0, y })
    };
    let devices = vec![device("A", 0.0), device("B", 200.0), device("C", 400.0)];
    let link = |a: &str, b: &str| {
        Link::new(
            ObjectId::new(format!("{a}{b}")),
            ObjectId::new(a),
            ObjectId::new(b),
            Medium::Copper,
        )
    };
    let links = vec![link("A", "B"), link("B", "C")];
    Document::paged("Deux pages", pages.to_vec(), devices, links).unwrap()
}

/// « Retirer du schéma » compte aussi les câbles que l'on ne voyait pas.
#[test]
fn retirer_du_schema_dit_les_cables_caches() {
    let mut window = sized([1280.0, 800.0], two_pages());
    near(&mut window, "A");
    let place = at(&window, "B");
    window.event(Event::PointerMoved(place));
    window.event(super::button(PointerButton::Secondary, place, true));
    window.step();
    window.event(super::button(PointerButton::Secondary, place, false));
    window.run();
    press(&mut window, "Retirer du schéma");
    let said = message(&window);
    assert!(said.contains("1 câble était caché."), "{said}");
}

/// Sur un schéma à deux pages, changer de page en sort.
#[test]
fn changer_de_page_fait_sortir() {
    let mut window = sized([1280.0, 800.0], two_pages());
    near(&mut window, "A");
    assert_eq!(drawn(&window), ["A", "B"]);
    for page in [Key::PageDown, Key::PageUp] {
        window.key_press_modifiers(Modifiers::COMMAND, page);
        settle(&mut window);
        assert!(!is_near(&window));
    }
    assert_eq!(drawn(&window), ["A", "B", "C"]);
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::path::PathBuf;
    use std::sync::PoisonError;

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_le_voisinage() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        type Act = fn(&mut Window);
        let scenes: [(&str, Act); 8] = [
            ("b1-etage2", |window| near(window, "SW-Etage2")),
            ("b2-coeur", |window| near(window, "SW-Core")),
            ("b3-pare-feu", |window| near(window, "FW-1")),
            ("b4-vlan", |window| {
                near(window, "SW-Etage2");
                window.state_mut().session_mut().follow(VlanId::new(30));
            }),
            ("b5-survol", |window| {
                near(window, "SW-Etage2");
                if let Some(place) = button(window, PASS) {
                    window.hover_at(place.center());
                    window.run_steps(60);
                }
            }),
            ("b6-zone", |window| {
                *window.state_mut().session_mut() = Session::new(zoned());
                settle(window);
                near(window, "SW-Etage2");
            }),
            ("b7-legende", |window| {
                near(window, "SW-Etage2");
                typed(window, "l");
            }),
            ("b8-refus", |window| {
                let session = window.state_mut().session_mut();
                session.select(None);
                turn(window);
            }),
        ];
        for (tone, theme, is_high) in [
            ("clair", Theme::Light, false),
            ("fonce", Theme::Dark, false),
            ("contraste", Theme::Dark, true),
        ] {
            for (size, density) in [
                ([470.0, 540.0], 1.0),
                ([900.0, 590.0], 1.0),
                ([1280.0, 800.0], 1.0),
                ([3440.0, 1440.0], 1.0),
                // Le texte à 150 % : autant d'unités en moins, plus de pixels.
                ([853.0, 533.0], 1.5),
            ] {
                for (name, act) in scenes {
                    let mut window = build(builder(theme, size, density).wgpu(), Sample::Siege);
                    window.state_mut().draw_window(true);
                    if is_high {
                        theme::set_contrast(&window.ctx, true);
                    }
                    settle(&mut window);
                    act(&mut window);
                    settle(&mut window);
                    let image = window.render().unwrap();
                    let file = format!("{name}-{:.0}-{tone}.png", size[0]);
                    image.save(folder.join(file)).unwrap();
                }
            }
        }
    }
}
