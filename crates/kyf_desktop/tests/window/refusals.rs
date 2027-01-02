//! Un champ refusé et sa raison se voient ensemble, même dans une petite fenêtre et même si le champ était au bord du bas.

use super::cable::{both, cable, find, press};
use super::modify::click;
use super::ports::{click_on, key};
use super::properties::{alt_enter, calm, enter, retype, said, sized, tab};
use super::*;

const SIZES: [[f32; 2]; 3] = [[470.0, 540.0], [900.0, 700.0], [1280.0, 800.0]];
const DRAWER: &str = "Propriétés";
const VLANS: &str = "VLAN du schéma";

/// La place de ce texte, s'il se voit en entier.
fn seen(window: &Window, text: &str) -> Option<egui::Rect> {
    fn place(shape: &egui::Shape, text: &str) -> Option<egui::Rect> {
        match shape {
            egui::Shape::Vec(all) => all.iter().find_map(|shape| place(shape, text)),
            egui::Shape::Text(own) if own.galley.text() == text => Some(own.visual_bounding_rect()),
            _ => None,
        }
    }
    let mut shapes = window.output().shapes.iter();
    shapes
        .find_map(|own| place(&own.shape, text).filter(|rect| own.clip_rect.contains_rect(rect.shrink(1.0))))
}

/// Fait défiler jusqu'à ce que le champ touche le bas du panneau, si le panneau défile assez.
fn to_the_edge(window: &mut Window, panel: &str, field: &str) {
    if find(window, Role::TextInput, field).is_none() {
        window
            .get_by_role_and_label(Role::TextInput, field)
            .scroll_to_me();
        window.run();
        settle(window);
    }
    let own = find(window, Role::TextInput, field).unwrap().rect();
    let by = area(window, panel).bottom() - 2.0 - own.bottom();
    wheel(window, panel, by);
}

/// La molette sur ce panneau : vers le haut du contenu si `by` est positif.
fn wheel(window: &mut Window, panel: &str, by: f32) {
    let place = area(window, panel);
    window.event(Event::PointerMoved(place.center_bottom() - vec2(0.0, 6.0)));
    window.event(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, by),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    });
    window.run();
    settle(window);
}

/// Refuse ce texte dans ce champ, puis regarde.
#[track_caller]
fn refuses(window: &mut Window, (panel, field): (&str, &str), text: &str, size: [f32; 2]) {
    to_the_edge(window, panel, field);
    enter(window, field);
    retype(window, text);
    key(window, Key::Enter);
    calm(window);
    let why = said(window, field);
    assert!(!why.is_empty(), "{size:?} {field} : « {text} » n'est pas refusé");
    let first = why.split_inclusive(". ").next().unwrap().trim_end();
    let why = seen(window, &why).or_else(|| seen(window, first));
    let panel = area(window, panel);
    assert!(why.is_some(), "{size:?} {field} : la raison ne se voit pas");
    let why = why.unwrap();
    let own = find(window, Role::TextInput, field).unwrap().rect();
    assert!(
        own.height() > 20.0 && panel.contains_rect(own),
        "{size:?} {field} {own:?}"
    );
    assert!(panel.contains_rect(why), "{size:?} {field} {why:?}");
    // Échap rend ce qui était écrit.
    key(window, Key::Escape);
    settle(window);
}

#[test]
fn la_raison_d_un_champ_de_cable_se_voit() {
    for size in SIZES {
        for (field, text) in [
            ("VLAN tagués", "4095"),
            ("VLAN non tagué", "4095"),
            ("Débit nominal (Mbit/s)", "abc"),
        ] {
            let mut window = sized(size, Sample::Siege);
            cable(&mut window, "SW-Etage2");
            refuses(&mut window, (DRAWER, field), text, size);
        }
    }
}

#[test]
fn la_raison_d_un_champ_de_port_se_voit() {
    for size in SIZES {
        for (field, text) in [
            ("VLAN tagués", "4095"),
            ("VLAN non tagué", "4095"),
            ("Débit (Mbit/s)", "abc"),
        ] {
            let mut window = sized(size, Sample::Siege);
            click_on(&mut window, "SW-Core");
            alt_enter(&mut window);
            tab(&mut window, "Ports");
            settle(&mut window);
            let header = |window: &Window| {
                window
                    .get_by_role_and_label(Role::CheckBox, "Tous les ports")
                    .rect()
            };
            // Dans la petite fenêtre, la première ligne est plus bas que ce que le tiroir montre.
            let under = header(&window).bottom() + 40.0 - area(&window, DRAWER).bottom();
            if under > 0.0 {
                wheel(&mut window, DRAWER, -under);
            }
            let header = header(&window);
            click(
                &mut window,
                header.left_bottom() + vec2(60.0, 16.0),
                Modifiers::NONE,
            );
            window.run();
            settle(&mut window);
            refuses(&mut window, (DRAWER, field), text, size);
        }
    }
}

#[test]
fn la_raison_d_une_adresse_se_voit() {
    for size in SIZES {
        let mut window = sized(size, Sample::Siege);
        click_on(&mut window, "SW-Core");
        alt_enter(&mut window);
        tab(&mut window, "Réseau");
        settle(&mut window);
        refuses(&mut window, (DRAWER, "Adresse de gestion"), "x y", size);
    }
}

#[test]
fn la_raison_d_un_vlan_du_schema_se_voit() {
    for size in SIZES {
        let mut window = sized(size, Sample::Siege);
        cable(&mut window, "SW-Etage2");
        press(&mut window, Role::Link, "VLAN du schéma…");
        press(&mut window, Role::Button, "Ajouter un VLAN");
        refuses(&mut window, (VLANS, "Numéro"), "4095", size);
    }
}

/// Le numéro est passé au-dessus, et « Déclarer » est encore là : un clic le ramène, avec sa raison.
#[test]
fn declarer_ramene_le_numero_qui_ne_va_pas() {
    let mut window = sized([470.0, 540.0], Sample::Siege);
    cable(&mut window, "SW-Etage2");
    press(&mut window, Role::Link, "VLAN du schéma…");
    press(&mut window, Role::Button, "Ajouter un VLAN");
    enter(&mut window, "Nom");
    super::add::letters(&mut window, "Voix");
    wheel(&mut window, VLANS, -90.0);
    let hidden = find(&window, Role::TextInput, "Numéro").map(|node| node.rect());
    assert!(hidden.is_none_or(|own| own.height() < 20.0), "{hidden:?}");
    press(&mut window, Role::Button, "Déclarer");
    calm(&mut window);
    let own = find(&window, Role::TextInput, "Numéro").unwrap().rect();
    assert!(own.height() > 20.0, "{own:?}");
    assert!(seen(&window, "Un numéro, de 1 à 4094.").is_some());
}

#[test]
fn la_raison_d_un_nom_d_agregat_se_voit() {
    for size in SIZES {
        let mut window = sized(size, Sample::Siege);
        both(&mut window);
        press(&mut window, Role::Button, "Réunir en agrégat…");
        refuses(&mut window, (DRAWER, "Nom sur SW-Core"), "", size);
    }
}
