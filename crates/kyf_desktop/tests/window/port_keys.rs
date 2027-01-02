//! Le clavier dans l'onglet Ports : il ne se perd pas quand un port s'en va ou qu'un bouton change de texte, Ctrl+Z rend le port depuis le
//! filtre, et Ctrl+A choisit les ports montrés.

use super::add::letters;
use super::modify::{focused, names_chosen};
use super::port_list::{cell_with, check, ports, press, show, to_top, unfold};
use super::ports::key;
use super::properties::{DRAWER, device, enter, sized, value};
use super::vlan_filter::{give, only_30};
use super::*;
use kyf_app::{Command, VlanSetting};

const SIZES: [[f32; 2]; 2] = [[470.0, 540.0], [1280.0, 800.0]];
const FILTER: &str = "Filtrer les ports";
const DROP: &str = "Retirer le filtre VLAN 30";

fn at(window: &Window) -> String {
    focused(window).unwrap_or_default()
}

/// Cette touche avec Ctrl, comme on la tape.
fn with_ctrl(window: &mut Window, key: Key) {
    window.key_press_modifiers(Modifiers::COMMAND, key);
    window.run();
    settle(window);
}

fn count(window: &Window) -> usize {
    device(window, "SW-Core").interfaces.len()
}

fn says(window: &Window, text: &str) -> bool {
    window.query_all_by_label_contains(text).next().is_some()
}

/// Ajoute un port à SW-Core, et rend son nom.
fn add_one(window: &mut Window) -> String {
    let own = device(window, "SW-Core").id;
    let command = Command::AddPort { device: own };
    window.state_mut().session_mut().play(&command).unwrap();
    settle(window);
    device(window, "SW-Core").interfaces.last().unwrap().name.clone()
}

/// Ce qui a le clavier se voit, dans le tiroir.
#[track_caller]
fn is_in_view(window: &Window, what: &str) {
    let place = window.get_by(|node| node.is_focused()).rect();
    let drawer = area(window, DRAWER);
    assert!(
        drawer.contains_rect(place) && place.height() > 20.0,
        "{what} {place:?}"
    );
}

/// « Désactiver » des ports choisis devient « Activer » : Espace l'un après l'autre, sans rien rechercher.
#[test]
fn desactiver_les_ports_choisis_garde_le_clavier() {
    for size in SIZES {
        let mut window = sized(size, Sample::Siege);
        ports(&mut window, "SW-Core");
        check(&mut window, "1/6");
        window.get_by_role_and_label(Role::Button, "Désactiver").focus();
        window.run();
        for (name, is_off) in [("Activer", true), ("Désactiver", false), ("Activer", true)] {
            key(&mut window, Key::Enter);
            settle(&mut window);
            assert_eq!(
                device(&window, "SW-Core").interfaces[5].disabled,
                is_off,
                "{size:?}"
            );
            assert_eq!(at(&window), name, "{size:?}");
        }
    }
}

/// Annuler ou rétablir enlève le port qui a le clavier : il passe à la ligne voisine, depuis la ligne, ses réglages ou la façade.
#[test]
fn annuler_un_port_donne_le_clavier_a_son_voisin() {
    for size in SIZES {
        for place in ["ligne", "réglages", "façade"] {
            let mut window = sized(size, Sample::Siege);
            ports(&mut window, "SW-Core");
            let name = add_one(&mut window);
            let all = count(&window);
            match place {
                "façade" => cell_with(&mut window, &name, Modifiers::COMMAND),
                _ => unfold(&mut window, &name),
            }
            if place == "réglages" {
                enter(&mut window, "Nom du port");
            }
            with_ctrl(&mut window, Key::Z);
            let what = format!("{size:?} {place} {}", at(&window));
            assert_eq!(count(&window), all - 1, "{what}");
            assert!(at(&window).starts_with("Port 1/28,"), "{what}");
            is_in_view(&window, &what);
        }

        // Rétablir retire de même celui du milieu : la ligne d'après prend le clavier.
        let mut window = sized(size, Sample::Siege);
        ports(&mut window, "SW-Core");
        let own = device(&window, "SW-Core");
        let port = own.interfaces[9].id.clone();
        let command = Command::RemovePort { device: own.id, port };
        window.state_mut().session_mut().play(&command).unwrap();
        window.state_mut().session_mut().undo().unwrap();
        settle(&mut window);
        unfold(&mut window, "1/10");
        with_ctrl(&mut window, Key::Y);
        assert_eq!(count(&window), 27);
        assert!(at(&window).starts_with("Port 1/11,"), "{size:?} {}", at(&window));
        is_in_view(&window, "1/11");
    }
}

/// Sans autre ligne, le clavier va à ce qui cache les autres : le filtre, ou le VLAN montré.
#[test]
fn sans_ligne_voisine_le_clavier_va_au_filtre() {
    for size in SIZES {
        let mut window = sized(size, Sample::Siege);
        ports(&mut window, "SW-Core");
        let name = add_one(&mut window);
        enter(&mut window, FILTER);
        letters(&mut window, &name);
        settle(&mut window);
        key(&mut window, Key::ArrowDown);
        settle(&mut window);
        assert!(
            at(&window).starts_with(&format!("Port {name},")),
            "{}",
            at(&window)
        );
        with_ctrl(&mut window, Key::Z);
        assert_eq!((count(&window), at(&window)), (28, FILTER.to_owned()), "{size:?}");

        // Chaque ligne perd le VLAN à son tour, dès la première, où le clavier est arrivé.
        let mut window = sized(size, Sample::Siege);
        give(&mut window, 24);
        only_30(&mut window, "SW-Core");
        let own = device(&window, "SW-Core");
        for rank in 0..4 {
            let command = Command::SetPorts {
                device: own.id.clone(),
                ports: vec![own.interfaces[rank].id.clone()],
                setting: kyf_app::PortSetting::Vlans(VlanSetting::Unset),
            };
            window.state_mut().session_mut().play(&command).unwrap();
            settle(&mut window);
        }
        assert_eq!(at(&window), DROP, "{size:?}");

        // « Reliés », et plus aucun câble.
        let mut window = sized(size, Sample::Siege);
        give(&mut window, 24);
        ports(&mut window, "SW-Core");
        show(&mut window, "Reliés");
        enter(&mut window, FILTER);
        key(&mut window, Key::ArrowDown);
        settle(&mut window);
        assert!(at(&window).starts_with("Port 1/3,"), "{}", at(&window));
        let objects = vec![device(&window, "FW").id];
        let command = Command::Delete { objects };
        window.state_mut().session_mut().play(&command).unwrap();
        settle(&mut window);
        assert_eq!(at(&window), FILTER, "{size:?}");
    }
}

/// Le port retiré sous un filtre revient avec Ctrl+Z, depuis le filtre où le clavier est allé. Ce qui y est tapé se défait d'abord.
#[test]
fn ctrl_z_dans_un_filtre_intact_est_pour_le_schema() {
    for size in SIZES {
        let mut window = sized(size, Sample::Siege);
        ports(&mut window, "SW-Core");
        enter(&mut window, FILTER);
        letters(&mut window, "1/17");
        settle(&mut window);
        unfold(&mut window, "1/17");
        press(&mut window, "Retirer le port");
        assert_eq!((count(&window), at(&window)), (27, FILTER.to_owned()), "{size:?}");
        with_ctrl(&mut window, Key::Z);
        assert_eq!((count(&window), value(&window, FILTER)), (28, "1/17".to_owned()));
        with_ctrl(&mut window, Key::Y);
        assert_eq!(count(&window), 27, "{size:?} rétabli");
        with_ctrl(&mut window, Key::Z);

        // Ce qui est tapé d'abord, puis le schéma.
        let before = count(&window);
        add_one(&mut window);
        key(&mut window, Key::End);
        letters(&mut window, "x");
        settle(&mut window);
        assert_eq!(value(&window, FILTER), "1/17x");
        with_ctrl(&mut window, Key::Z);
        assert_eq!(
            (count(&window), value(&window, FILTER)),
            (before + 1, "1/17".to_owned())
        );
        with_ctrl(&mut window, Key::Y);
        assert_eq!(
            (count(&window), value(&window, FILTER)),
            (before + 1, "1/17x".to_owned())
        );
        with_ctrl(&mut window, Key::Z);
        with_ctrl(&mut window, Key::Z);
        assert_eq!(
            (count(&window), value(&window, FILTER)),
            (before, "1/17".to_owned())
        );

        // Vidé, il n'a rien à rendre.
        key(&mut window, Key::Escape);
        settle(&mut window);
        add_one(&mut window);
        with_ctrl(&mut window, Key::Z);
        assert_eq!((count(&window), value(&window, FILTER)), (before, String::new()));
    }
}

/// Ctrl+A choisit les ports que le filtre laisse passer, et le plan ne bouge pas. Dans un champ, c'est son texte.
#[test]
fn ctrl_a_choisit_les_ports_montres() {
    for size in SIZES {
        let mut window = sized(size, Sample::Siege);
        ports(&mut window, "SW-Core");
        show(&mut window, "Libres");
        // Déplié, 1/1 se montre, mais le filtre le cache : il n'est pas choisi.
        cell_with(&mut window, "1/1", Modifiers::NONE);
        with_ctrl(&mut window, Key::A);
        assert!(
            says(&window, "23 ports choisis") && !says(&window, "dont"),
            "{size:?}"
        );
        assert_eq!(names_chosen(&window), ["SW-Core"]);
        assert!(at(&window).starts_with("Port 1/1,"), "{}", at(&window));
        with_ctrl(&mut window, Key::A);
        assert!(
            says(&window, "23 ports choisis"),
            "une seconde fois ne change rien"
        );

        to_top(&mut window);
        enter(&mut window, FILTER);
        letters(&mut window, "1/2");
        settle(&mut window);
        with_ctrl(&mut window, Key::A);
        letters(&mut window, "1/7");
        settle(&mut window);
        assert_eq!(value(&window, FILTER), "1/7", "tout le texte est remplacé");
        assert_eq!(names_chosen(&window), ["SW-Core"]);

        // Sous un VLAN : les siens.
        let mut window = sized(size, Sample::Siege);
        give(&mut window, 24);
        only_30(&mut window, "SW-Core");
        with_ctrl(&mut window, Key::A);
        assert!(says(&window, "4 ports choisis, dont 1 relié"), "{size:?}");
        assert_eq!(names_chosen(&window), ["SW-Core"]);

        // En lecture seule, rien ne se choisit, ni ici ni sur le plan.
        let mut window = sized(size, Sample::Siege);
        window.state_mut().session_mut().freeze(true);
        ports(&mut window, "SW-Core");
        unfold(&mut window, "1/6");
        with_ctrl(&mut window, Key::A);
        assert!(!says(&window, "ports choisis"), "{size:?}");
        assert_eq!(names_chosen(&window), ["SW-Core"]);
    }
}
