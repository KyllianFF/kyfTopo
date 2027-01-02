//! Le menu « Réorganiser » (planche 2I) et les mêmes lignes au clic droit, dans l'application entière.

use super::add::message;
use super::display::{bar_button, press};
use super::modify::{at, click, focused, names_chosen};
use super::ports::{click_on, id, key};
use super::*;
use kyf_app::model::{Device, Document, End, Link, Medium, ObjectId, Position};

const MENU: &str = "Réorganiser le plan";
const CONTEXT: &str = "Menu du plan";
const LINES: [&str; 3] = ["Aligner en ligne", "Aligner en colonne", "Espacer également"];
const NONE: &str = "Choisissez d'abord deux équipements, ou trois pour espacer.";
const PAIR: &str = "Choisissez un troisième équipement pour espacer.";
const LOCKED: &str = "Lecture seule : rien ne se change ici.";
const THREE: [&str; 3] = ["SW-Coeur", "SW-Etage", "SW-Atelier"];

/// Quatre équipements de travers, et un câble plié à la main entre les deux premiers.
fn askew() -> Document {
    let device = |(name, kind, x, y): (&str, &str, f64, f64)| {
        Device::new(ObjectId::new(name), kind, name, Position { x, y })
    };
    let devices = [
        ("SW-Coeur", "switch-core", 0.0, 0.0),
        ("SW-Etage", "switch", 160.0, 60.0),
        ("SW-Atelier", "switch", 480.0, -40.0),
        ("SRV-Web", "server", 480.0, 240.0),
    ];
    let end = |name: &str| End {
        device: ObjectId::new(name),
        interface: None,
    };
    let bent = Link {
        waypoints: vec![Position { x: 80.0, y: 120.0 }],
        ..Link::new(
            ObjectId::new("plié"),
            end("SW-Coeur"),
            end("SW-Etage"),
            Medium::Copper,
        )
    };
    Document::new("Atelier", devices.map(device).to_vec(), vec![bent]).unwrap()
}

fn open_askew(builder: HarnessBuilder<App>, chosen: &[&str]) -> Window {
    let mut window = build(builder, Sample::Siege);
    *window.state_mut().session_mut() = Session::new(askew());
    settle(&mut window);
    // Tout se voit, entre les barres.
    let insets = kyf_app::session::Insets {
        left: 24.0,
        right: 24.0,
        top: 120.0,
        bottom: 80.0,
    };
    window.state_mut().session_mut().fit(insets);
    settle(&mut window);
    let all: Vec<ObjectId> = chosen.iter().map(|name| id(&window, name)).collect();
    window.state_mut().session_mut().select_only(all);
    settle(&mut window);
    window
}

fn plain(chosen: &[&str]) -> Window {
    open_askew(builder(Theme::Light, [1280.0, 800.0], 1.0), chosen)
}

/// L'ouvre à la souris, par son bouton ou par « ··· ».
fn show(window: &mut Window) {
    if bar_button(window, "Réorganiser").is_none() {
        press(window, "Autres commandes du plan");
    }
    press(window, "Réorganiser");
    assert!(is_shown(window, MENU));
}

/// Le menu du clic droit, sur cet équipement.
fn show_context(window: &mut Window, name: &str) {
    let place = at(window, name);
    for pressed in [true, false] {
        window.event(Event::PointerMoved(place));
        window.event(button(PointerButton::Secondary, place, pressed));
        window.step();
    }
    window.run();
    assert!(is_shown(window, CONTEXT));
}

/// Arrête la souris sur cette ligne, le temps qu'une bulle vienne.
fn hover(window: &mut Window, name: &str) {
    let place = window.get_by_role_and_label(Role::MenuItem, name).rect().center();
    window.event(Event::PointerMoved(place));
    window.run_steps(90);
}

fn document(window: &Window) -> Document {
    window.state().session().document().clone()
}

fn places(window: &Window) -> Vec<(f64, f64)> {
    let document = document(window);
    let devices = document.devices().iter();
    devices
        .map(|device| (device.position.x, device.position.y))
        .collect()
}

/// Ce que dit une ligne au lecteur d'écran : pourquoi elle est grisée, ou rien.
fn why(window: &Window, name: &str) -> Option<String> {
    let line = window.get_by_role_and_label(Role::MenuItem, name);
    let line = line.accesskit_node();
    assert_eq!(line.is_disabled(), line.description().is_some(), "{name}");
    line.description()
}

fn lock(window: &mut Window, names: &[&str]) {
    let before = document(window);
    let devices = before.devices().iter().map(|device| Device {
        locked: names.contains(&&*device.name),
        ..device.clone()
    });
    let made = Document::new("Atelier", devices.collect(), before.links().to_vec()).unwrap();
    let chosen = window.state().session().selection().to_vec();
    let view = window.state().session().view();
    *window.state_mut().session_mut() = Session::new(made);
    settle(window);
    window.state_mut().session_mut().set_view(view);
    window.state_mut().session_mut().select_only(chosen);
    settle(window);
}

#[test]
fn chaque_ligne_range_en_un_pas_et_le_menu_se_ferme() {
    for (name, said, after) in [
        (
            LINES[0],
            "Équipements alignés en ligne.",
            [(0.0, 0.0), (160.0, 0.0), (480.0, 0.0)],
        ),
        (
            LINES[2],
            "Équipements espacés à égale distance.",
            [(0.0, 0.0), (240.0, 60.0), (480.0, -40.0)],
        ),
    ] {
        let mut window = plain(&THREE);
        let before = document(&window);
        show(&mut window);
        window.get_by_label("Les 3 équipements choisis");
        press(&mut window, name);
        assert!(!is_shown(&window, MENU));
        assert!(message(&window).contains(said), "{}", message(&window));
        assert_eq!(places(&window)[..3], after);
        assert_eq!(places(&window)[3], (480.0, 240.0));
        assert_eq!(names_chosen(&window).len(), 3);
        // Un seul pas, qui rend aussi les coudes.
        window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        settle(&mut window);
        assert_eq!(document(&window), before);
        assert!(!window.state().session().can_undo());
    }
}

#[test]
fn deja_range_rien_ne_change() {
    let mut window = plain(&THREE);
    for (name, said) in [(LINES[0], "Déjà aligné."), (LINES[2], "Déjà espacé.")] {
        show(&mut window);
        press(&mut window, name);
        let (before, version) = (document(&window), window.state().session().version());
        show(&mut window);
        press(&mut window, name);
        assert!(message(&window).contains(said), "{}", message(&window));
        assert_eq!(document(&window), before);
        assert_eq!(window.state().session().version(), version);
    }
}

#[test]
fn un_refus_dit_pourquoi_et_rien_ne_bouge() {
    let pair: &[&str] = &["SW-Atelier", "SRV-Web"];
    for (chosen, locked, name, said) in [
        (
            pair,
            &[][..],
            LINES[0],
            "SRV-Web et SW-Atelier se toucheraient\u{a0}: rien n'a bougé.",
        ),
        (
            &THREE[..],
            &["SW-Coeur", "SW-Etage"][..],
            LINES[1],
            "SW-Coeur et SW-Etage sont verrouillés sur des colonnes différentes\u{a0}: rien n'a bougé.",
        ),
        (
            &THREE[..],
            &["SW-Etage"][..],
            LINES[2],
            "SW-Etage est verrouillé au milieu\u{a0}: rien n'a bougé.",
        ),
    ] {
        let mut window = plain(chosen);
        lock(&mut window, locked);
        let before = document(&window);
        show(&mut window);
        press(&mut window, name);
        assert!(message(&window).contains(said), "{}", message(&window));
        assert_eq!(document(&window), before);
        assert!(!window.state().session().can_undo());
    }
}

/// Grisée, une ligne dit ce qui manque, à l'écran et au lecteur d'écran, et ne répond pas.
#[test]
fn trop_peu_choisi_ou_en_lecture_seule_les_lignes_sont_grisees() {
    for (chosen, frozen, whys, said) in [
        (&[][..], false, [Some(NONE); 3], Some(NONE)),
        (&THREE[..1], false, [Some(NONE); 3], Some(NONE)),
        (&THREE[..2], false, [None, None, Some(PAIR)], Some(PAIR)),
        (&THREE[..], false, [None; 3], None),
        (&THREE[..], true, [Some(LOCKED); 3], Some(LOCKED)),
    ] {
        let mut window = plain(chosen);
        window.state_mut().session_mut().freeze(frozen);
        settle(&mut window);
        let before = document(&window);
        show(&mut window);
        for (name, why_not) in LINES.into_iter().zip(whys) {
            assert_eq!(why(&window, name).as_deref(), why_not, "{name}");
            if why_not.is_some() {
                press(&mut window, name);
                assert!(is_shown(&window, MENU), "{name}");
            }
        }
        for text in [NONE, PAIR, LOCKED] {
            assert_eq!(
                window.query_by_label(text).is_some(),
                said == Some(text),
                "{text}"
            );
        }
        assert_eq!(document(&window), before);
    }
}

#[test]
fn le_clic_droit_a_les_memes_lignes_pour_plusieurs_equipements() {
    // Un seul équipement : rien à ranger.
    let mut window = plain(&[]);
    show_context(&mut window, "SW-Etage");
    assert!(window.query_by_label(LINES[0]).is_none());
    key(&mut window, Key::Escape);
    // Deux : les aligner, pas les espacer.
    let mut window = plain(&THREE[..2]);
    show_context(&mut window, "SW-Etage");
    assert_eq!(
        LINES.map(|name| why(&window, name)),
        [None, None, Some(PAIR.to_owned())]
    );
    // La souris s'y arrête : la raison vient en bulle.
    assert!(window.query_by_label(PAIR).is_none());
    hover(&mut window, LINES[2]);
    window.get_by_label(PAIR);
    let mut window = plain(&THREE);
    let before = document(&window);
    show_context(&mut window, "SW-Etage");
    press(&mut window, LINES[2]);
    assert!(!is_shown(&window, CONTEXT));
    assert_eq!(places(&window)[1], (240.0, 60.0));
    assert!(message(&window).contains("Équipements espacés à égale distance."));
    window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    settle(&mut window);
    assert_eq!(document(&window), before);
    // En lecture seule, elles disent pourquoi.
    window.state_mut().session_mut().freeze(true);
    settle(&mut window);
    show_context(&mut window, "SW-Etage");
    for name in LINES {
        assert_eq!(why(&window, name).as_deref(), Some(LOCKED));
    }
    // En bas du menu, et dans la bulle de la ligne.
    let said = |window: &Window| window.query_all_by_label(LOCKED).count();
    assert_eq!(said(&window), 1);
    hover(&mut window, LINES[0]);
    assert_eq!(said(&window), 2);
}

/// Elle se lit à droite du menu, ou dessous s'il n'y a pas la place : jamais sur une autre ligne.
#[test]
fn la_bulle_du_clic_droit_ne_couvre_pas_le_menu() {
    for (size, is_beside) in [
        ([470.0, 540.0], false),
        ([900.0, 700.0], true),
        ([1280.0, 800.0], true),
    ] {
        let mut window = open_askew(builder(Theme::Light, size, 1.0), &THREE[..2]);
        show_context(&mut window, "SW-Coeur");
        hover(&mut window, LINES[2]);
        let (menu, bubble) = (area(&window, CONTEXT), window.get_by_label(PAIR).rect());
        assert!(
            window.ctx.content_rect().contains_rect(bubble),
            "{size:?} {bubble:?}"
        );
        assert!(!menu.intersects(bubble), "{size:?} {menu:?} {bubble:?}");
        assert_eq!(bubble.left() > menu.right(), is_beside, "{size:?}");
    }
}

#[test]
fn le_menu_se_suit_au_clavier() {
    let mut window = plain(&THREE);
    let before = document(&window);
    window.get_by_label("Réorganiser").focus();
    window.run();
    key(&mut window, Key::Enter);
    assert!(is_shown(&window, MENU));
    assert_eq!(focused(&window).as_deref(), Some("Redresser…"));
    for name in ["Ranger par rôle…"].iter().chain(&LINES) {
        key(&mut window, Key::ArrowDown);
        assert_eq!(focused(&window).as_deref(), Some(*name));
    }
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert!(!is_shown(&window, MENU));
    assert_eq!(places(&window)[1], (240.0, 60.0));
    // Le clavier revient au bouton, et Ctrl+Z défait.
    assert_eq!(focused(&window).as_deref(), Some("Réorganiser"));
    window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    settle(&mut window);
    assert_eq!(document(&window), before);
    key(&mut window, Key::Enter);
    key(&mut window, Key::Escape);
    assert!(!is_shown(&window, MENU));
    assert_eq!(focused(&window).as_deref(), Some("Réorganiser"));
    assert_eq!(names_chosen(&window).len(), 3);
}

#[test]
fn dans_une_petite_fenetre_il_se_pose_en_bas() {
    let mut window = open_askew(builder(Theme::Light, [470.0, 540.0], 1.0), &THREE);
    assert!(window.query_by_label("Réorganiser").is_none());
    show(&mut window);
    let place = area(&window, MENU);
    assert_eq!(
        (place.left(), place.right(), place.bottom()),
        (12.0, 458.0, 528.0)
    );
    // La première flèche va à la première ligne : la croix vient en dernier.
    key(&mut window, Key::ArrowDown);
    assert_eq!(focused(&window).as_deref(), Some("Redresser…"));
    press(&mut window, "Fermer");
    assert!(!is_shown(&window, MENU));
    show(&mut window);
    press(&mut window, LINES[0]);
    assert!(!is_shown(&window, MENU));
    assert_eq!(places(&window)[1], (160.0, 0.0));
    // « Affichage » s'ouvre toujours, seul.
    press(&mut window, "Autres commandes du plan");
    press(&mut window, "Affichage");
    assert!(is_shown(&window, "Affichage du plan") && !is_shown(&window, MENU));
    press(&mut window, "Fermer");
    // Au clavier aussi, et il rend le clavier d'où il vient.
    window.get_by_label("Autres commandes du plan").focus();
    window.run();
    key(&mut window, Key::Enter);
    for _ in 0..10 {
        if focused(&window).as_deref() == Some("Réorganiser") {
            break;
        }
        key(&mut window, Key::ArrowDown);
    }
    key(&mut window, Key::Enter);
    window.run();
    assert!(is_shown(&window, MENU));
    assert_eq!(focused(&window).as_deref(), Some("Redresser…"));
    key(&mut window, Key::Escape);
    assert_eq!(focused(&window).as_deref(), Some("Autres commandes du plan"));
}

/// À toutes les tailles, avec sa phrase la plus longue.
#[test]
fn le_menu_tient_dans_la_fenetre() {
    for size in [
        [470.0, 540.0],
        [619.0, 540.0],
        [620.0, 540.0],
        [900.0, 590.0],
        [3440.0, 1440.0],
    ] {
        let mut window = open_askew(builder(Theme::Dark, size, 1.0), &[]);
        show(&mut window);
        let (place, all) = (area(&window, MENU), window.ctx.content_rect());
        assert!(all.shrink(4.0).contains_rect(place), "{size:?} : {place:?}");
        if size[0] >= 620.0 {
            let tools = area(&window, "Outils");
            assert!(place.bottom() <= tools.top(), "{size:?} : {place:?} {tools:?}");
        }
        for name in LINES.into_iter().chain([NONE]) {
            let row = window.get_by_label(name).rect();
            assert!(place.contains_rect(row), "{size:?} {name}");
        }
    }
}

/// Choisir au plan puis ranger : le menu suit ce qui est choisi.
#[test]
fn le_menu_suit_ce_qui_est_choisi_au_plan() {
    let mut window = plain(&[]);
    click_on(&mut window, "SW-Coeur");
    let other = at(&window, "SW-Etage");
    click(&mut window, other, Modifiers::SHIFT);
    settle(&mut window);
    assert_eq!(names_chosen(&window).len(), 2);
    show(&mut window);
    window.get_by_label("Les 2 équipements choisis");
    press(&mut window, LINES[0]);
    assert_eq!(places(&window)[1], (160.0, 0.0));
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::path::PathBuf;
    use std::sync::PoisonError;

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_reorganiser() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        type Act = fn(&mut Window);
        let scenes: [(&str, &[&str], Act); 12] = [
            ("r1-trois", &THREE, |window| {
                show(window);
                window.event(Event::PointerGone);
            }),
            ("r2-rien", &[], show),
            ("r3-deux", &THREE[..2], show),
            ("r4-lecture-seule", &THREE, |window| {
                window.state_mut().session_mut().freeze(true);
                show(window);
            }),
            ("r12-lecture-clic-droit", &THREE, |window| {
                window.state_mut().session_mut().freeze(true);
                settle(window);
                show_context(window, "SW-Etage");
                hover(window, LINES[0]);
            }),
            ("r5-ligne", &THREE, |window| {
                show(window);
                press(window, LINES[0]);
                window.event(Event::PointerGone);
            }),
            ("r8-colonne", &["SW-Coeur", "SW-Etage", "SRV-Web"], |window| {
                show(window);
                press(window, LINES[1]);
                window.event(Event::PointerGone);
            }),
            ("r9-espacer", &THREE, |window| {
                show(window);
                press(window, LINES[2]);
                window.event(Event::PointerGone);
            }),
            ("r10-refus", &["SW-Atelier", "SRV-Web"], |window| {
                show(window);
                press(window, LINES[0]);
                window.event(Event::PointerGone);
            }),
            ("r11-bulle", &THREE[..2], |window| {
                show_context(window, "SW-Coeur");
                hover(window, LINES[2]);
            }),
            ("r6-clavier", &THREE, |window| {
                show(window);
                key(window, Key::ArrowDown);
                window.event(Event::PointerGone);
            }),
            ("r7-clic-droit", &THREE[..2], |window| {
                show_context(window, "SW-Coeur");
                window.event(Event::PointerGone);
            }),
        ];
        let only = std::env::var("KYFTOPO_SCENE").unwrap_or_default();
        for (theme, tone) in [
            (Theme::Light, "clair"),
            (Theme::Dark, "fonce"),
            (Theme::Dark, "contraste"),
        ] {
            for size in [[470.0, 540.0], [900.0, 700.0], [1280.0, 800.0], [3440.0, 1440.0]] {
                for (name, chosen, act) in scenes {
                    let file = format!("{name}-{tone}-{}x{}.png", size[0], size[1]);
                    if !only.split(',').all(|part| file.contains(part)) {
                        continue;
                    }
                    let mut window = open_askew(builder(theme, size, 1.0).wgpu(), chosen);
                    window.state_mut().draw_window(true);
                    if tone == "contraste" {
                        theme::set_contrast(&window.ctx, true);
                    }
                    settle(&mut window);
                    act(&mut window);
                    settle(&mut window);
                    window.render().unwrap().save(folder.join(file)).unwrap();
                }
            }
        }
    }
}
