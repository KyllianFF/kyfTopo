//! Le clavier dans l'onglet Ports : il ne se perd pas quand un port s'en va ou qu'un bouton change de texte, Ctrl+Z rend le port depuis le
//! filtre, et Ctrl+A choisit les ports montrés.

use super::add::letters;
use super::modify::{at as center, click, focused, names_chosen};
use super::port_list::{cell_with, check, off_rows, ports, press, show, to_top, unfold};
use super::ports::{id, key, put};
use super::properties::{DRAWER, alt_enter, calm, device, enter, is_open, sized, tab, value};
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
    let own = window.get_by(|node| node.is_focused());
    assert!(own.accesskit_node().raw_bounds().is_some(), "{what}");
    let (place, drawer) = (own.rect(), area(window, DRAWER));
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
        off_rows(&mut window);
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

/// Alt ou Ctrl tenue, Entrée et Espace ne pressent pas le bouton qui a le clavier. Alt+Entrée y mène au plan, comme
/// ailleurs dans le tiroir.
#[test]
fn une_entree_avec_alt_ou_ctrl_ne_presse_aucun_bouton() {
    for (held, own) in [
        (Modifiers::ALT, Key::Enter),
        (Modifiers::COMMAND, Key::Enter),
        (Modifiers::COMMAND, Key::Space),
    ] {
        let mut window = sized([1280.0, 800.0], Sample::Siege);
        ports(&mut window, "SW-Core");
        check(&mut window, "1/6");
        off_rows(&mut window);
        window.get_by_role_and_label(Role::Button, "Désactiver").focus();
        window.run();
        let before = window.state().session().document().clone();
        window.key_press_modifiers(held, own);
        settle(&mut window);
        assert_eq!(*window.state().session().document(), before, "{held:?} {own:?}");
        let stays = held != Modifiers::ALT;
        assert_eq!(at(&window) == "Désactiver", stays, "{held:?} {own:?}");
        assert!(is_open(&window), "{held:?} {own:?}");
    }
}

/// D'un bouton du pied, de l'en-tête ou des outils, Alt+Entrée ouvre les propriétés sans le presser.
#[test]
fn alt_entree_ouvre_les_proprietes_depuis_un_bouton() {
    for name in ["Annuler", "Légende", "Relation"] {
        let mut window = sized([1280.0, 800.0], Sample::Siege);
        let moved = Command::Move {
            objects: vec![id(&window, "FW-1")],
            by: kyf_app::model::Position { x: 7.0, y: 0.0 },
        };
        window.state_mut().session_mut().play(&moved).unwrap().unwrap();
        let own = id(&window, "SW-Core");
        window.state_mut().session_mut().select(Some(own));
        calm(&mut window);
        if is_open(&window) {
            window.get_by_label("Fermer les propriétés").click();
            window.run();
        }
        assert!(!is_open(&window));
        let before = window.state().session().document().clone();
        window.get_by_role_and_label(Role::Button, name).focus();
        window.run();
        alt_enter(&mut window);
        assert!(is_open(&window), "{name}");
        assert_eq!(*window.state().session().document(), before, "{name}");
        assert!(!egui::Popup::is_any_open(&window.ctx), "{name}");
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

/// Un clic de la souris là, et c'est tout : les touches suivent aussitôt.
fn hit(window: &mut Window, place: egui::Pos2) {
    click(window, place, Modifiers::NONE);
    window.run();
}

/// La case qui choisit tous les ports montrés.
fn hit_all(window: &mut Window) {
    to_top(window);
    let all = window.get_by_role_and_label(Role::CheckBox, "Tous les ports");
    let place = all.rect().center();
    hit(window, place);
}

/// Combien de cadres magenta du clavier se voient dans le tiroir.
fn rings(window: &Window) -> usize {
    let drawer = area(window, DRAWER);
    let color = kyf_desktop::theme::Palette::of(Theme::Light).focus;
    let shapes = window.output().shapes.iter();
    let rings = shapes.filter(|one| match &one.shape {
        egui::Shape::Rect(rect) => rect.stroke.color == color && drawer.contains_rect(rect.rect),
        _ => false,
    });
    rings.count()
}

/// À la souris, tout ce qui commande la liste y laisse le clavier, sur la ligne cliquée, sinon sur la première. Suppr n'y fait rien, Ctrl+A
/// reste dans la liste, et le cadre du clavier attend une touche.
#[test]
fn un_clic_dans_les_ports_laisse_le_clavier_a_la_liste() {
    type Act = fn(&mut Window);
    let acts: [(&str, &str, Act); 11] = [
        ("une case", "1/6", |window| check(window, "1/6")),
        ("une ligne", "1/6", |window| unfold(window, "1/6")),
        ("tous les ports", "1/1", hit_all),
        ("Reliés", "1/3", |window| show(window, "Reliés")),
        ("Libres", "1/1", |window| show(window, "Libres")),
        ("Tous", "1/1", |window| show(window, "Tous")),
        ("la façade", "1/5", |window| {
            cell_with(window, "1/5", Modifiers::NONE)
        }),
        ("la façade et Ctrl", "1/5", |window| {
            cell_with(window, "1/5", Modifiers::COMMAND);
        }),
        ("un vide", "1/1", |window| {
            let drawer = area(window, DRAWER);
            hit(window, drawer.left_bottom() + vec2(5.0, -5.0));
        }),
        ("un réglage", "1/6", |window| {
            unfold(window, "1/6");
            let name = "Trunk";
            window
                .get_by_role_and_label(Role::RadioButton, name)
                .scroll_to_me();
            window.run();
            settle(window);
            let place = window.get_by_role_and_label(Role::RadioButton, name).rect();
            hit(window, place.center());
            settle(window);
            let own = device(window, "SW-Core").interfaces[5].vlans.clone();
            assert_eq!(own.unwrap().mode, kyf_app::model::PortMode::Trunk);
        }),
        ("la bande", "1/6", |window| {
            check(window, "1/6");
            press(window, "Désactiver");
        }),
    ];
    for size in SIZES {
        for (what, name, act) in acts {
            let mut window = sized(size, Sample::Siege);
            give(&mut window, 24);
            ports(&mut window, "SW-Core");
            act(&mut window);
            let on = format!("{size:?} {what} : {}", at(&window));
            assert!(at(&window).starts_with(&format!("Port {name},")), "{on}");
            assert_eq!(rings(&window), 0, "{on}");
            stays_in_list(&mut window, &on);
            key(&mut window, Key::ArrowDown);
            settle(&mut window);
            assert_eq!(rings(&window), 1, "{on}");
        }

        // Le titre, au-dessus : rien n'y prend le clavier, et Ctrl+A reste pour les ports.
        let mut window = sized(size, Sample::Siege);
        give(&mut window, 24);
        ports(&mut window, "SW-Core");
        let top = area(&window, DRAWER).center_top();
        hit(&mut window, top + vec2(0.0, 4.0));
        stays_in_list(&mut window, "le titre");

        // La croix du VLAN montré.
        let mut window = sized(size, Sample::Siege);
        give(&mut window, 24);
        only_30(&mut window, "SW-Core");
        to_top(&mut window);
        press(&mut window, DROP);
        let on = format!("{size:?} {}", at(&window));
        assert!(at(&window).starts_with("Port 1/1,"), "{on}");
        assert_eq!(rings(&window), 0, "{on}");
        stays_in_list(&mut window, &on);
    }
}

/// Suppr ne retire rien, et Ctrl+A choisit des ports.
#[track_caller]
fn stays_in_list(window: &mut Window, what: &str) {
    let before = window.state().session().document().clone();
    key(window, Key::Delete);
    with_ctrl(window, Key::A);
    assert!(says(window, "ports choisis"), "{what}");
    assert_eq!(names_chosen(window), ["SW-Core"], "{what}");
    key(window, Key::Delete);
    assert_eq!(*window.state().session().document(), before, "{what}");
}

/// Ce qui se clique au clavier, lui, le garde : Espace sur « Reliés », puis les flèches.
#[test]
fn au_clavier_le_choix_des_ports_garde_le_clavier() {
    let mut window = sized(SIZES[1], Sample::Siege);
    ports(&mut window, "SW-Core");
    window.get_by_role_and_label(Role::RadioButton, "Tous").focus();
    window.run();
    key(&mut window, Key::ArrowRight);
    settle(&mut window);
    assert_eq!(at(&window), "Reliés");
    key(&mut window, Key::Space);
    settle(&mut window);
    assert_eq!(at(&window), "Reliés");
}

/// Après un clic n'importe où dans le tiroir, Suppr ne retire pas l'équipement, même si rien n'y prend le clavier. Un clic sur le plan, ou Tab
/// jusqu'à lui, le lui rend.
#[test]
fn apres_un_clic_dans_le_tiroir_suppr_ne_retire_pas_l_equipement() {
    type Act = fn(&mut Window);
    let acts: [(&str, Act); 9] = [
        ("le titre", |window| {
            let drawer = area(window, DRAWER);
            hit(window, drawer.center_top() + vec2(0.0, 4.0));
        }),
        ("le bas", |window| {
            let drawer = area(window, DRAWER);
            hit(window, drawer.left_bottom() + vec2(5.0, -5.0));
        }),
        ("un onglet", |window| tab(window, "Inventaire")),
        ("à côté d'un menu ouvert", |window| {
            press(window, "Criticité : Non précisée");
            assert!(
                window
                    .query_by_role_and_label(Role::MenuItemRadio, "Critique")
                    .is_some()
            );
            let drawer = area(window, DRAWER);
            hit(window, drawer.center_top() + vec2(0.0, 4.0));
            settle(window);
        }),
        ("le même onglet", |window| tab(window, "Général")),
        ("Réseau", |window| {
            tab(window, "Réseau");
            let drawer = area(window, DRAWER);
            hit(window, drawer.center());
        }),
        ("un VLAN", |window| only_30(window, "SW-Core")),
        ("le vide des ports", |window| {
            tab(window, "Ports");
            settle(window);
            let drawer = area(window, DRAWER);
            hit(window, drawer.left_bottom() + vec2(5.0, -5.0));
        }),
        ("la liste d'un réglage", |window| {
            press(window, "Criticité : Non précisée");
            window
                .get_by_role_and_label(Role::MenuItemRadio, "Critique")
                .click();
            window.run();
            settle(window);
        }),
    ];
    for size in SIZES {
        for (what, act) in acts {
            let mut window = sized(size, Sample::Siege);
            give(&mut window, 24);
            put(&mut window, "SW-Core", pos2(150.0, 150.0));
            let own = id(&window, "SW-Core");
            window.state_mut().session_mut().select(Some(own));
            // Le clavier est sur le plan, puis un clic va dans le tiroir.
            alt_enter(&mut window);
            key(&mut window, Key::Escape);
            settle(&mut window);
            alt_enter(&mut window);
            assert!(is_open(&window), "{size:?} {what}");
            act(&mut window);
            let on = format!("{size:?} {what} : {}", at(&window));
            let before = window.state().session().document().clone();
            key(&mut window, Key::Delete);
            settle(&mut window);
            assert_eq!(*window.state().session().document(), before, "{on}");

            // Même avec tout le plan choisi entre-temps.
            with_ctrl(&mut window, Key::A);
            key(&mut window, Key::Delete);
            settle(&mut window);
            assert_eq!(*window.state().session().document(), before, "{on}");

            // Le plan, lui, le reprend d'un clic.
            let own = id(&window, "SW-Core");
            window.state_mut().session_mut().select(Some(own));
            window.run();
            let place = center(&window, "SW-Core");
            click(&mut window, place, Modifiers::NONE);
            calm(&mut window);
            key(&mut window, Key::Delete);
            settle(&mut window);
            let names = window.state().session().document().devices().iter();
            let names: Vec<_> = names.map(|own| own.name.clone()).collect();
            assert_eq!(names, ["FW"], "{on}");
        }
    }
}

/// Un câble cliqué dans « Général » prend le clavier sur le plan : Suppr retire ce câble, jamais l'équipement.
#[test]
fn un_cable_clique_dans_general_se_retire_seul() {
    for size in SIZES {
        let mut window = sized(size, Sample::Siege);
        give(&mut window, 24);
        let own = id(&window, "SW-Core");
        window.state_mut().session_mut().select(Some(own));
        alt_enter(&mut window);
        let all = window.query_all_by_role(Role::Button);
        let all = all.filter_map(|node| node.accesskit_node().label());
        let all: Vec<String> = all.collect();
        let cable = all
            .iter()
            .find(|name| name.contains("1/3") && name.contains("FW"));
        press(&mut window, cable.unwrap_or_else(|| panic!("{all:?}")));
        key(&mut window, Key::Delete);
        settle(&mut window);
        let document = window.state().session().document();
        assert_eq!(
            (document.devices().len(), document.links().len()),
            (2, 1),
            "{size:?}"
        );
    }
}
