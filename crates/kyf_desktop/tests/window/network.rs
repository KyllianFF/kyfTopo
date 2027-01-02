//! L'onglet « Réseau » et l'onglet « Inventaire » de la planche 2T : le masque, la passerelle, les DNS, les VLAN de ses ports.

use super::inventory::pick;
use super::modify::focused;
use super::ports::key;
use super::properties::{alt_enter, device, enter, retype, show, sized, tab, title, undo, wide};
use super::*;
use kyf_app::model::{DeviceDetails, PortMode, PortVlans};

const GRANT: &str = "Ajouter un VLAN à des ports";
const NOW: &str = "Ajouter ce VLAN";
const GATEWAY: &str = "Passerelle par défaut";

fn network(window: &mut Window, name: &str) {
    let own = device(window, name).id;
    window.state_mut().session_mut().select(Some(own));
    alt_enter(window);
    tab(window, "Réseau");
    settle(window);
}

fn details(window: &Window, name: &str) -> DeviceDetails {
    let own = device(window, name).details;
    own.as_deref().cloned().unwrap_or_default()
}

fn vlans(window: &Window, name: &str, port: &str) -> Option<PortVlans> {
    let own = device(window, name);
    let port = own.interfaces.iter().find(|known| known.name == port);
    port.and_then(|port| port.vlans.clone())
}

/// Vrai si une phrase de la fenêtre a ce texte.
fn reads(window: &Window, text: &str) -> bool {
    let all = window.root().children_recursive();
    let mut all = all.filter_map(|node| node.accesskit_node().label().or(node.accesskit_node().value()));
    all.any(|own| own.contains(text))
}

fn press(window: &mut Window, name: &str) {
    window.get_by_role_and_label(Role::Button, name).click_accesskit();
    window.run();
    settle(window);
}

/// Le masque suit ce qui se tape ; la passerelle et les DNS s'écrivent, chacun d'un seul pas, même hors du sous-réseau.
#[test]
fn la_passerelle_et_les_dns_s_ecrivent() {
    let mut window = wide();
    network(&mut window, "SW-Etage1");
    enter(&mut window, "Adresse de gestion");
    retype(&mut window, "10.0.99.11/25");
    window.run();
    assert!(reads(&window, "255.255.255.128"));
    key(&mut window, Key::Escape);
    let before = window.state().session().document().clone();

    enter(&mut window, GATEWAY);
    retype(&mut window, "192.0.2.1");
    key(&mut window, Key::Enter);
    super::addressing::wait(&mut window);
    assert_eq!(details(&window, "SW-Etage1").gateway, "192.0.2.1");
    enter(&mut window, "Serveurs DNS");
    retype(&mut window, "10.0.20.10, 10.0.20.11");
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert_eq!(details(&window, "SW-Etage1").dns, "10.0.20.10, 10.0.20.11");
    // Quitté inchangé : aucun pas.
    enter(&mut window, GATEWAY);
    key(&mut window, Key::Enter);
    undo(&mut window);
    undo(&mut window);
    assert_eq!(*window.state().session().document(), before);
}

/// L'avis ne bloque rien, et s'en va quand la passerelle est bonne.
#[test]
fn une_passerelle_hors_du_sous_reseau_se_dit_sans_bloquer() {
    let mut window = wide();
    network(&mut window, "SW-Etage1");
    enter(&mut window, "Adresse de gestion");
    retype(&mut window, "10.0.99.11/24");
    key(&mut window, Key::Enter);
    super::addressing::wait(&mut window);
    for (typed, doubts) in [("10.0.98.1", true), ("10.0.99.1", false)] {
        enter(&mut window, GATEWAY);
        retype(&mut window, typed);
        key(&mut window, Key::Enter);
        super::addressing::wait(&mut window);
        assert_eq!(details(&window, "SW-Etage1").gateway, typed);
        assert_eq!(reads(&window, "n'est pas dans 10.0.99.0/24."), doubts, "{typed}");
    }
}

/// Un clic sur un VLAN montre son premier port, dans « Ports ».
#[test]
fn un_vlan_mene_a_ses_ports() {
    let mut window = wide();
    network(&mut window, "SW-Core");
    assert!(title(&window).contains("SW-Core"));
    let all = window.query_all_by_role(Role::Button);
    let names = all.filter_map(|own| own.accesskit_node().label());
    let first = names
        .into_iter()
        .find(|name| name.starts_with("VLAN ") && name.contains(" port"))
        .unwrap();
    press(&mut window, &first);
    assert!(window.query_by_label("Ajouter un port").is_some(), "{first}");
    // Le clavier arrive sur la ligne du port, et pas dans le vide.
    let on = focused(&window).unwrap_or_default();
    let ports = device(&window, "SW-Core").interfaces;
    let own = ports.iter().find(|own| on.contains(&own.name));
    assert!(own.is_some(), "{on:?}");
    key(&mut window, Key::ArrowDown);
    assert_ne!(focused(&window).unwrap_or_default(), on);
}

/// Choisir un autre équipement met le formulaire de côté ; il revient avec le sien, et lui seul.
#[test]
fn ce_que_l_on_donnait_attend_le_retour() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut window = sized(size, Sample::Siege);
        network(&mut window, "SW-Core");
        press(&mut window, GRANT);
        pick(&mut window, "VLAN : Choisir…", "99 Gestion");
        window.event(Event::Text("1/21-1/24".to_owned()));
        window.run();
        network(&mut window, "SW-Etage1");
        assert!(
            window.query_by_role_and_label(Role::Button, NOW).is_none(),
            "{size:?}"
        );
        network(&mut window, "SW-Core");
        assert!(reads(&window, "VLAN : 99 Gestion"), "{size:?}");
        assert!(reads(&window, "1/21-1/24"), "{size:?}");
    }
}

/// Collés et validés dans la même image, les ports attendent que leurs effets se soient lus.
#[test]
fn rien_ne_s_ecrit_avant_d_avoir_ete_dit() {
    let mut window = wide();
    network(&mut window, "SW-Core");
    press(&mut window, GRANT);
    pick(&mut window, "VLAN : Choisir…", "99 Gestion");
    window
        .get_by_role_and_label(Role::RadioButton, "Tagué")
        .click_accesskit();
    window.run();
    window.get_by_role_and_label(Role::TextInput, "Ports").focus();
    window.run();
    let before = window.state().session().document().clone();
    // `event` et `key_press` prennent une image chacun : ici, tout arrive dans la même.
    let enter = Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    let both = [Event::Text("1/21-1/24".to_owned()), enter];
    window.input_mut().events.extend(both);
    window.run();
    assert_eq!(*window.state().session().document(), before);
    assert!(reads(&window, "4 ports passent en trunk."));
    key(&mut window, Key::Enter);
    assert_ne!(*window.state().session().document(), before);
}

/// Au clavier, à toutes les tailles : le VLAN, les ports, comment, puis un seul Ctrl+Z.
#[test]
fn un_vlan_se_donne_a_une_suite_de_ports() {
    for size in [[470.0, 540.0], [900.0, 700.0], [3440.0, 1440.0]] {
        let mut window = sized(size, Sample::Siege);
        network(&mut window, "SW-Core");
        let before = window.state().session().document().clone();
        let names: Vec<String> = device(&window, "SW-Core")
            .interfaces
            .iter()
            .map(|own| own.name.clone())
            .collect();
        let (from, to) = (&names[names.len() - 3], &names[names.len() - 1]);
        press(&mut window, GRANT);
        assert_eq!(focused(&window).as_deref(), Some("VLAN : Choisir…"), "{size:?}");
        let is_ready = |window: &Window| {
            !window
                .get_by_role_and_label(Role::Button, NOW)
                .accesskit_node()
                .is_disabled()
        };
        assert!(!is_ready(&window));
        pick(&mut window, "VLAN : Choisir…", "99 Gestion");
        assert_eq!(focused(&window).as_deref(), Some("Ports"), "{size:?}");
        window.event(Event::Text(format!("{from}-zz")));
        window.run();
        assert!(
            !is_ready(&window) && reads(&window, "n'est pas un port"),
            "{size:?}"
        );
        retype(&mut window, &format!("{from}-{to}"));
        window
            .get_by_role_and_label(Role::RadioButton, "Tagué")
            .click_accesskit();
        window.run();
        assert!(is_ready(&window));
        // Ce que cela change se voit avant d'être écrit, même dans la plus petite fenêtre.
        settle(&mut window);
        let told = window.query_all_by_role(Role::Label).find(|node| {
            let text = node.accesskit_node().label().or(node.accesskit_node().value());
            text.is_some_and(|text| text.ends_with("en trunk."))
        });
        let screen = window.ctx.content_rect();
        assert!(
            told.is_some_and(|node| screen.contains_rect(node.rect())),
            "{size:?}"
        );
        assert!(
            screen.contains_rect(window.get_by_role_and_label(Role::Button, NOW).rect()),
            "{size:?}"
        );
        assert_eq!(
            *window.state().session().document(),
            before,
            "rien avant « Ajouter »"
        );
        press(&mut window, NOW);
        for name in &names[names.len() - 3..] {
            let own = vlans(&window, "SW-Core", name).unwrap();
            assert_eq!(own.mode, PortMode::Trunk);
            assert!(own.tagged.unwrap().to_string().contains("99"));
        }
        assert!(window.query_by_role_and_label(Role::Button, NOW).is_none());
        assert_eq!(focused(&window).as_deref(), Some(GRANT), "{size:?}");
        assert!(reads(&window, "VLAN 99, Gestion : 3 ports réglés."));
        undo(&mut window);
        assert_eq!(*window.state().session().document(), before);
    }
}

/// Échap abandonne sans rien écrire.
#[test]
fn echap_referme_le_formulaire() {
    let mut window = wide();
    network(&mut window, "SW-Core");
    let before = window.state().session().document().clone();
    press(&mut window, GRANT);
    pick(&mut window, "VLAN : Choisir…", "99 Gestion");
    window.event(Event::Text("1/1".to_owned()));
    window.run();
    key(&mut window, Key::Escape);
    settle(&mut window);
    assert!(window.query_by_role_and_label(Role::Button, NOW).is_none());
    assert_eq!(*window.state().session().document(), before);
}

/// En lecture seule, tout se lit, rien ne s'ajoute.
#[test]
fn en_lecture_seule_les_vlan_se_lisent() {
    let mut window = wide();
    window.state_mut().session_mut().freeze(true);
    network(&mut window, "SW-Core");
    assert!(window.query_by_label(GRANT).is_none());
    assert!(window.query_by_label(GATEWAY).is_some());
    assert!(reads(&window, "VLAN de ses ports"));
    enter(&mut window, GATEWAY);
    window.event(Event::Text("10.0.99.1".to_owned()));
    window.run();
    assert_eq!(details(&window, "SW-Core").gateway, "");
}

/// Où il est, ce qu'il est, puis ses notes : sur plusieurs lignes, et d'un seul pas.
#[test]
fn l_inventaire_commence_par_l_emplacement() {
    let mut window = sized([1280.0, 1100.0], Sample::Siege);
    show(&mut window, "SW-Core");
    tab(&mut window, "Inventaire");
    settle(&mut window);
    let top = |name: &str| {
        let node = window.query_all_by_label(name).find(|node| {
            let role = node.accesskit_node().role();
            matches!(role, Role::TextInput | Role::MultilineTextInput)
        });
        node.unwrap().rect().top()
    };
    let all = [
        "Site",
        "Baie",
        "Fabricant",
        "Numéro de série",
        "Fin de garantie",
        "Notes techniques",
    ]
    .map(top);
    assert!(all.is_sorted(), "{all:?}");
    let before = window.state().session().document().clone();
    window
        .get_by_role_and_label(Role::MultilineTextInput, "Notes techniques")
        .focus();
    window.run();
    window.event(Event::Text("Console à gauche".to_owned()));
    window.run();
    tab(&mut window, "Général");
    assert_eq!(details(&window, "SW-Core").notes, "Console à gauche");
    undo(&mut window);
    assert_eq!(*window.state().session().document(), before);
}
