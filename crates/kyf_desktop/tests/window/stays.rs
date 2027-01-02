//! Seuls un clic sans bouger et une demande montrent le tiroir. Un geste ne l'ouvre pas, ni pendant ni après, et le plan ne glisse pas
//! dessous.

use super::add::letters;
use super::areas;
use super::modify::{at, click, drag, names_chosen, release};
use super::notes;
use super::ports::{click_on, id, key, places, view};
use super::properties::{DRAWER, alt_enter, calm, is_open, show, sized, title, undo};
use super::swap::{choose, link};
use super::*;
use kyf_app::focus::Target;
use kyf_app::model::ObjectId;

const TILE: &str = "Ajouter : Imprimante ou multifonction";
const SIZES: [[f32; 2]; 3] = [[470.0, 540.0], [1280.0, 800.0], [3440.0, 1440.0]];

/// Clique à un endroit du plan où il n'y a rien.
fn click_void(window: &mut Window) {
    for at in [
        pos2(30.0, 400.0),
        pos2(30.0, 180.0),
        pos2(440.0, 150.0),
        pos2(20.0, 130.0),
    ] {
        click(window, at, Modifiers::NONE);
        calm(window);
        if window.state().session().selection().is_empty() {
            return;
        }
    }
    unreachable!("aucun vide");
}

/// Le tiroir s'est ouvert, puis un clic dans le vide l'a fermé.
fn close(window: &mut Window) {
    click_on(window, "SW-Core");
    calm(window);
    if !is_open(window) {
        alt_enter(window);
    }
    assert!(is_open(window));
    click_void(window);
    assert!(!is_open(window));
}

fn closed(size: [f32; 2]) -> Window {
    let mut window = sized(size, Sample::Siege);
    close(&mut window);
    window
}

/// Une image de plus, sans tiroir.
#[track_caller]
fn bare(window: &mut Window) {
    window.step();
    assert!(!is_open(window), "{}", title(window));
}

/// Glisse d'un point à l'autre, et attend : le tiroir ne se montre à aucune image, et le plan ne bouge pas.
#[track_caller]
fn carry(window: &mut Window, from: egui::Pos2, to: egui::Pos2) {
    let before = view(window);
    window.event(Event::PointerMoved(from));
    window.event(button(PointerButton::Primary, from, true));
    bare(window);
    for step in 1..=6 {
        window.event(Event::PointerMoved(from + (to - from) * step as f32 / 6.0));
        bare(window);
    }
    window.event(button(PointerButton::Primary, to, false));
    bare(window);
    for _ in 0..40 {
        bare(window);
    }
    settle(window);
    assert!(!is_open(window));
    assert_eq!(view(window), before, "le plan a glissé");
}

/// Ce que la vidéo montre : un équipement que rien n'avait choisi se déplace, le tiroir reste fermé. Un clic sur lui l'ouvre.
#[test]
fn deplacer_un_equipement_ne_montre_pas_le_tiroir() {
    for size in SIZES {
        let mut window = closed(size);
        for name in ["SW-Etage1", "SW-Core", "SW-Etage1"] {
            let from = at(&window, name);
            carry(&mut window, from, from + vec2(24.0, 30.0));
            assert!((at(&window, name) - from).length() > 20.0, "{size:?} {name}");
            assert_eq!(names_chosen(&window), [name], "{size:?}");
        }
        click_on(&mut window, "SW-Etage1");
        calm(&mut window);
        let has_room = size[0] > 812.0;
        assert_eq!(is_open(&window), has_room, "{size:?}");
        alt_enter(&mut window);
        assert!(title(&window).contains("SW-Etage1"), "{size:?}");
    }
}

/// Il se voyait déjà : il reste, à chaque image, et montre à la fin l'équipement déplacé. Le plan ne bouge pas, même si son nom est dessous.
#[test]
fn ouvert_il_reste_et_montre_l_equipement_deplace() {
    for size in SIZES {
        let mut window = sized(size, Sample::Siege);
        show_any(&mut window, "SW-Core");
        let (from, drawer) = (at(&window, "FW-1"), area(&window, DRAWER));
        let to = if size[0] < 620.0 {
            pos2(from.x, drawer.top() - 14.0)
        } else {
            pos2(drawer.left() - 14.0, from.y + 30.0)
        };
        let before = view(&window);
        drag(&mut window, from, to);
        assert!(is_open(&window) && title(&window).contains("SW-Core"));
        release(&mut window, to);
        for _ in 0..40 {
            window.step();
            assert!(is_open(&window), "{size:?}");
        }
        settle(&mut window);
        assert!(title(&window).contains("FW-1"), "{size:?} {}", title(&window));
        let (icon, _) = places(&window, "FW-1");
        assert!(
            icon.expand(24.0).intersects(drawer),
            "{size:?} {icon:?} {drawer:?}"
        );
        assert_eq!(view(&window), before, "{size:?} : le plan a glissé");
    }
}

fn show_any(window: &mut Window, name: &str) {
    click_on(window, name);
    calm(window);
    if !is_open(window) {
        alt_enter(window);
    }
}

#[test]
fn prendre_au_cadre_et_deplacer_plusieurs_equipements() {
    let mut window = closed([1280.0, 800.0]);
    let (one, two) = (at(&window, "PC-101"), at(&window, "Borne-Etage1"));
    carry(&mut window, one - vec2(40.0, 12.0), two + vec2(12.0, 12.0));
    assert_eq!(names_chosen(&window).len(), 2);
    carry(&mut window, one, one + vec2(0.0, 40.0));
    assert_eq!(names_chosen(&window).len(), 2);
}

/// Ctrl ou Maj ajoute au choix sans rien ouvrir.
#[test]
fn ajouter_au_choix_ne_montre_pas_le_tiroir() {
    for keys in [Modifiers::COMMAND, Modifiers::SHIFT] {
        let mut window = closed([1280.0, 800.0]);
        for name in ["SW-Etage1", "PC-101"] {
            let place = at(&window, name);
            click(&mut window, place, keys);
            for _ in 0..40 {
                bare(&mut window);
            }
        }
        assert_eq!(names_chosen(&window).len(), 2);
    }
}

/// Une zone n'a pas de tiroir : celui de l'équipement d'avant ne revient pas pour le suivant.
#[test]
fn deplacer_une_zone_puis_un_equipement() {
    let mut window = sized([1280.0, 800.0], Sample::Siege);
    areas::around(&mut window, "Étage 1");
    show(&mut window, "SW-Core");
    let grip = areas::grip(&window, "Étage 1");
    click(&mut window, grip, Modifiers::NONE);
    calm(&mut window);
    assert!(!is_open(&window));
    carry(&mut window, grip, grip + vec2(20.0, 30.0));
    let from = at(&window, "SW-Etage2");
    carry(&mut window, from, from + vec2(0.0, 30.0));
    assert_eq!(names_chosen(&window), ["SW-Etage2"]);
}

#[test]
fn deplacer_une_note_ne_montre_pas_le_tiroir() {
    let mut window = notes::sized(Theme::Light, [1280.0, 800.0], notes::noted());
    close(&mut window);
    let own = notes::noted().notes()[0].id.to_string();
    let from = notes::place(&window, &own).center();
    carry(&mut window, from, from + vec2(20.0, 30.0));
    let moved = notes::place(&window, &own).center() - from;
    assert!(moved.length() > 15.0, "{moved:?}");
    assert_eq!(window.state().session().selection(), [ObjectId::new(own)]);
}

/// Le bout d'un câble se reprend sans ouvrir son tiroir.
#[test]
fn rebrancher_un_cable_ne_montre_pas_le_tiroir() {
    let mut window = sized([1280.0, 800.0], Sample::Siege);
    choose(&mut window, "SW-Core", "SW-Etage2");
    let own = link(&window).id;
    close(&mut window);
    let ends = window.state().session().ends(&own).unwrap();
    let [from, to] = ends.map(|end| pos2(end.x as f32, end.y as f32));
    let middle = (4..28).find_map(|part| {
        let spot = from + (to - from) * (part as f32 / 32.0);
        window.event(Event::PointerMoved(spot));
        window.run();
        let session = window.state().session();
        match session.hovered() {
            Some(Target::Cable(rank)) if session.document().links()[rank].id == own => Some(spot),
            _ => None,
        }
    });
    click(&mut window, middle.unwrap(), Modifiers::COMMAND);
    for _ in 0..40 {
        bare(&mut window);
    }
    assert_eq!(window.state().session().selection(), std::slice::from_ref(&own));
    let ends = window.state().session().ends(&own).unwrap();
    let grip = pos2(ends[1].x as f32, ends[1].y as f32);
    let other = at(&window, "SW-Etage1");
    carry(&mut window, grip, other);
    key(&mut window, Key::Escape);
    bare(&mut window);
}

#[test]
fn les_fleches_deplacent_sans_montrer_le_tiroir() {
    let mut window = closed([1280.0, 800.0]);
    let place = at(&window, "PC-101");
    click(&mut window, place, Modifiers::COMMAND);
    bare(&mut window);
    for _ in 0..3 {
        window.key_press(Key::ArrowDown);
        bare(&mut window);
    }
    settle(&mut window);
    assert!(at(&window, "PC-101").y > place.y && !is_open(&window));
}

#[test]
fn coller_et_dupliquer_ne_montrent_pas_le_tiroir() {
    let mut window = closed([1280.0, 800.0]);
    let place = at(&window, "PC-101");
    click(&mut window, place, Modifiers::COMMAND);
    bare(&mut window);
    window.key_press_modifiers(Modifiers::COMMAND, Key::D);
    settle(&mut window);
    assert_eq!(names_chosen(&window), ["PC-101 copie"]);
    assert!(!is_open(&window));
    window.event(Event::Copy);
    window.run();
    click_void(&mut window);
    window.event(Event::Paste("kyfTopo".to_owned()));
    settle(&mut window);
    assert!(!is_open(&window));
}

/// Posé d'un clic ou glissé depuis le catalogue : il est choisi, et le tiroir attend qu'on le demande. Étroit aussi, où le catalogue l'avait
/// couvert.
#[test]
fn poser_depuis_le_catalogue_ne_montre_pas_le_tiroir() {
    for (size, covers) in [
        ([1280.0, 800.0], false),
        ([470.0, 700.0], false),
        ([470.0, 700.0], true),
    ] {
        for slides in [false, true] {
            let mut window = closed(size);
            if covers {
                show_any(&mut window, "SW-Core");
                // Le clavier quitte le champ où il est arrivé.
                alt_enter(&mut window);
                assert!(is_open(&window));
            }
            letters(&mut window, "a");
            window.run();
            assert!(!is_open(&window));
            let tile = window.get_by_label(TILE).rect().center();
            let plan = pos2(60.0, 200.0);
            if slides {
                carry(&mut window, tile, plan);
            } else {
                click(&mut window, tile, Modifiers::NONE);
                window.run();
                click(&mut window, plan, Modifiers::NONE);
                for _ in 0..40 {
                    bare(&mut window);
                }
            }
            assert_eq!(names_chosen(&window), ["IMP 1"], "{size:?} {covers} {slides}");
        }
    }
}

#[test]
fn annuler_et_retablir_ne_montrent_pas_le_tiroir() {
    let mut window = closed([1280.0, 800.0]);
    let from = at(&window, "PC-101");
    carry(&mut window, from, from + vec2(0.0, 40.0));
    undo(&mut window);
    assert!(!is_open(&window));
    window.key_press_modifiers(Modifiers::COMMAND, Key::Y);
    settle(&mut window);
    assert!(!is_open(&window));
    // Retiré alors que son tiroir se voyait : il revient sans lui.
    show(&mut window, "SW-Etage2");
    let place = at(&window, "SW-Etage2");
    click(&mut window, place, Modifiers::NONE);
    window.key_press(Key::Delete);
    settle(&mut window);
    assert!(!is_open(&window));
    undo(&mut window);
    assert!(!is_open(&window), "{}", title(&window));
}

/// Un clic près du tiroir attend la fin d'un double clic. Si l'on reprend l'équipement pour le déplacer, il ne s'ouvre plus.
#[test]
fn un_clic_qui_attend_cede_a_un_deplacement() {
    let all = [
        "Borne-Etage1",
        "PC-201",
        "Tel-201",
        "SRV-Web",
        "FW-2",
        "SW-Serveurs",
    ];
    let clicked = |name: &str| {
        let mut window = sized([813.0, 700.0], Sample::Siege);
        let place = at(&window, name);
        click(&mut window, place, Modifiers::NONE);
        (window, place)
    };
    let mut tried = 0;
    for name in all {
        // À quelle image il s'ouvre, si l'on ne fait rien.
        let (mut window, _) = clicked(name);
        let wait = (0..60).find(|_| {
            window.step();
            is_open(&window)
        });
        let wait = wait.unwrap();
        if wait < 10 {
            continue;
        }
        tried += 1;
        for early in [1, 2, 5] {
            let (mut window, place) = clicked(name);
            for _ in early..wait {
                bare(&mut window);
            }
            // Le bouton s'enfonce à l'image où l'attente finit, ou un peu avant : le pointeur en prend une pour arriver.
            carry(&mut window, place, place + vec2(-30.0, 30.0));
        }
    }
    assert!(tried > 0);
}

/// Il attend dans le schéma où il était ouvert, et ne s'ouvre pas pour autant dans l'autre.
#[test]
fn le_tiroir_d_un_schema_ne_s_ouvre_pas_dans_l_autre() {
    let mut window = sized([1280.0, 800.0], Sample::Empty);
    for _ in 0..2 {
        start_model(&mut window, Sample::Siege);
        settle(&mut window);
    }
    show(&mut window, "SW-Core");
    let turn = |window: &mut Window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::Tab);
        window.run();
        settle(window);
    };
    turn(&mut window);
    assert!(!is_open(&window));
    let from = at(&window, "PC-101");
    carry(&mut window, from, from + vec2(0.0, 40.0));
    turn(&mut window);
    assert!(title(&window).contains("SW-Core"));
    let own = id(&window, "SW-Core");
    assert_eq!(window.state().session().selection(), [own]);
}
