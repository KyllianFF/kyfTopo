//! L'onglet Réseau du tiroir : les adresses des ports, et la liste qui en ajoute une.

use super::add::{letters, message};
use super::modify::{at, click, focused, names_chosen, release};
use super::ports::{id, key};
use super::properties::{
    DRAWER, alt_enter, device, enter, is_open, many, retype, said, show, sized, tab, undo, value, wide,
};
use super::*;
use kyf_app::Command;
use kyf_app::model::Document;
use kyf_app::session::Session;

const ADD: &str = "Donner une adresse à un port…";
const FILTER: &str = "Filtrer les ports";

/// Le nom du champ de ce port.
fn field(port: &str) -> String {
    format!("Adresse du port {port}")
}

fn cross(port: &str) -> String {
    format!("Retirer l'adresse de {port}")
}

/// L'adresse de ce port dans le schéma.
fn written(window: &Window, name: &str, port: &str) -> Option<String> {
    let own = device(window, name);
    let port = own.interfaces.iter().find(|known| known.name == port);
    port.unwrap().address.clone()
}

/// Écrit l'adresse d'un port sans passer par le tiroir.
fn give(window: &mut Window, name: &str, port: &str, address: &str) {
    let own = device(window, name);
    let port = own.interfaces.iter().find(|known| known.name == port);
    let command = Command::SetAddress {
        device: own.id.clone(),
        port: Some(port.unwrap().id.clone()),
        address: address.to_owned(),
    };
    window.state_mut().session_mut().play(&command).unwrap();
    window.run();
    settle(window);
}

/// Le tiroir de cet équipement, à l'onglet Réseau.
fn network(window: &mut Window, name: &str) {
    let own = id(window, name);
    window.state_mut().session_mut().select(Some(own));
    alt_enter(window);
    tab(window, "Réseau");
    settle(window);
}

fn press(window: &mut Window, name: &str) {
    let place = window.get_by_role_and_label(Role::Button, name).rect().center();
    click(window, place, Modifiers::NONE);
    window.run();
}

/// Les rangées, de haut en bas.
fn rows(window: &Window) -> Vec<String> {
    let all = window.query_all_by_role(Role::TextInput);
    let all = all.filter_map(|node| node.accesskit_node().label());
    all.filter_map(|name| Some(name.strip_prefix("Adresse du port ")?.to_owned()))
        .collect()
}

/// Ctrl+Tab, et le temps d'arriver.
fn other_tab(window: &mut Window) {
    window.key_press_modifiers(Modifiers::COMMAND, Key::Tab);
    window.run();
    settle(window);
}

/// Deux schémas du même modèle ont les mêmes équipements et les mêmes ports : le champ de l'un n'est pas celui de l'autre.
fn leaves_with_its_tab(name: &str) {
    let mut window = sized([1280.0, 800.0], Sample::Empty);
    for _ in 0..2 {
        start_model(&mut window, Sample::Siege);
        settle(&mut window);
        let core = id(&window, "SW-Core");
        window.state_mut().session_mut().select(Some(core));
        window.run();
    }
    network(&mut window, "SW-Core");
    match name {
        "Nom" => {
            tab(&mut window, "Général");
            enter(&mut window, name);
        }
        "Adresse de gestion" => enter(&mut window, name),
        _ => {
            press(&mut window, ADD);
            letters(&mut window, "1/7");
            key(&mut window, Key::Enter);
        }
    }
    window.key_press_modifiers(Modifiers::COMMAND, Key::A);
    window.run();
    letters(&mut window, "10.1.1.1");
    assert_eq!(focused(&window).as_deref(), Some(name));
    other_tab(&mut window);
    let before = window.state().session().document().clone();
    assert!(
        device(&window, "SW-Core")
            .interfaces
            .iter()
            .all(|port| port.address.is_none())
    );
    assert!(is_open(&window), "{name}");
    assert_eq!(rows(&window), Vec::<String>::new(), "{name}");
    assert_ne!(focused(&window).as_deref(), Some(name));
    letters(&mut window, "8");
    key(&mut window, Key::Enter);
    assert!(*window.state().session().document() == before, "{name}");
    assert_eq!(rows(&window), Vec::<String>::new(), "{name}");
    // L'autre schéma a gardé ce qui y était tapé.
    other_tab(&mut window);
    assert!(*window.state().session().document() != before, "{name}");
}

#[test]
fn changer_d_onglet_quitte_le_nom() {
    leaves_with_its_tab("Nom");
}

#[test]
fn changer_d_onglet_quitte_l_adresse_de_gestion() {
    leaves_with_its_tab("Adresse de gestion");
}

#[test]
fn changer_d_onglet_quitte_l_adresse_d_un_port() {
    leaves_with_its_tab("Adresse du port 1/7");
}

/// La croix non plus : Entrée retirerait l'adresse de l'autre schéma.
#[test]
fn changer_d_onglet_quitte_la_croix() {
    let mut window = sized([1280.0, 800.0], Sample::Empty);
    for _ in 0..2 {
        start_model(&mut window, Sample::Siege);
        settle(&mut window);
        give(&mut window, "SW-Core", "1/5", "10.0.254.1");
        network(&mut window, "SW-Core");
    }
    window.get_by_role_and_label(Role::Button, &cross("1/5")).focus();
    window.run();
    other_tab(&mut window);
    assert_ne!(focused(&window), Some(cross("1/5")));
    key(&mut window, Key::Enter);
    assert!(written(&window, "SW-Core", "1/5").is_some());
}

/// La liste ouverte ne suit pas non plus : ses ports sont ceux de l'autre schéma.
#[test]
fn changer_d_onglet_ferme_la_liste() {
    let mut window = sized([1280.0, 800.0], Sample::Empty);
    for _ in 0..2 {
        start_model(&mut window, Sample::Siege);
        settle(&mut window);
        network(&mut window, "SW-Core");
    }
    press(&mut window, ADD);
    assert!(filters(&window));
    other_tab(&mut window);
    assert!(!filters(&window) && window.query_by_label(FILTER).is_none());
}

/// Ce qui est tapé n'écrirait rien : « Annuler » l'abandonne, et ne défait pas le pas d'avant.
#[test]
fn annuler_une_saisie_qui_n_ecrit_rien() {
    for by_reader in [false, true] {
        for (name, text) in [("Adresse du port 1/5", "10.0.254.1 "), ("Nom", "")] {
            let mut window = wide();
            give(&mut window, "SW-Core", "1/5", "10.0.254.1");
            let before = window.state().session().document().clone();
            network(&mut window, "SW-Core");
            if name == "Nom" {
                tab(&mut window, "Général");
            }
            enter(&mut window, name);
            window.key_press_modifiers(Modifiers::COMMAND, Key::A);
            window.run();
            key(&mut window, Key::Backspace);
            if !text.is_empty() {
                letters(&mut window, text);
            }
            let click = |window: &mut Window| {
                if by_reader {
                    window
                        .get_by_role_and_label(Role::Button, "Annuler")
                        .click_accesskit();
                    window.run();
                } else {
                    press(window, "Annuler");
                }
            };
            click(&mut window);
            assert!(
                *window.state().session().document() == before,
                "{name} {by_reader}"
            );
            let shown = value(&window, name);
            assert_eq!(shown, if name == "Nom" { "SW-Core" } else { "10.0.254.1" });
            // Plus rien n'est en cours : il défait le pas d'avant.
            click(&mut window);
            assert_eq!(written(&window, "SW-Core", "1/5"), None, "{name} {by_reader}");
        }
    }
}

/// Un texte énorme collé dans un filtre n'y entre pas en entier : la fenêtre se figerait.
#[test]
fn les_filtres_ont_une_limite() {
    let mut window = wide();
    network(&mut window, "SW-Core");
    press(&mut window, ADD);
    window.event(Event::Paste("a".repeat(100_000)));
    window.run();
    assert_eq!(value(&window, FILTER).chars().count(), 80);
    // Le menu des ports d'un câble, puis la recherche.
    for (is_menu, name) in [(true, FILTER), (false, "Chercher un équipement")] {
        let mut window = wide();
        if is_menu {
            letters(&mut window, "c");
            let place = at(&window, "SW-Core");
            click(&mut window, place, Modifiers::NONE);
        } else {
            window.key_press_modifiers(Modifiers::COMMAND, Key::F);
        }
        window.run();
        if is_menu {
            letters(&mut window, "1");
        }
        assert_eq!(focused(&window).as_deref(), Some(name));
        window.event(Event::Paste("1".repeat(100_000)));
        window.run();
        assert_eq!(value(&window, name).chars().count(), 80, "{name}");
    }
    // Le catalogue, « Insérer un équipement », puis l'accueil.
    for (keys, name) in [
        ("a", "Chercher un équipement"),
        ("/", "Insérer un équipement"),
        ("", "Chercher un schéma"),
    ] {
        let mut window = wide();
        if keys.is_empty() {
            window.get_by_label("Accueil").click();
            window.run();
            window.get_by_label(name).focus();
        } else {
            letters(&mut window, keys);
        }
        window.run();
        assert!(window.ctx.text_edit_focused(), "{name}");
        window.event(Event::Paste("1".repeat(100_000)));
        window.run();
        assert_eq!(value(&window, name).chars().count(), 80, "{name}");
    }
}

/// Un signe du fichier qui retournerait le texte ne se voit pas dans une adresse. Entrer dans son champ et en sortir n'écrit rien.
#[test]
fn une_adresse_du_fichier_se_montre_sans_signe_cache() {
    let mut window = wide();
    let mut devices = window.state().session().document().devices().to_vec();
    let own = devices.iter_mut().find(|one| one.name == "SW-Core").unwrap();
    own.address = Some("10.0.99.1\u{202e}/24".to_owned());
    own.interfaces[0].address = Some("10.0.0.1\u{202e}9".to_owned());
    let port = field(&own.interfaces[0].name);
    let document = Document::new("Signes", devices, Vec::new()).unwrap();
    *window.state_mut().session_mut() = Session::new(document);
    settle(&mut window);
    let before = window.state().session().document().clone();
    network(&mut window, "SW-Core");
    for (name, shown) in [
        ("Adresse de gestion", "10.0.99.1/24"),
        (port.as_str(), "10.0.0.19"),
    ] {
        assert_eq!(value(&window, name), shown);
        enter(&mut window, name);
        key(&mut window, Key::Tab);
    }
    assert!(*window.state().session().document() == before);
}

/// Les textes dessinés.
pub(crate) fn drawn(window: &Window) -> Vec<String> {
    let shapes = window.output().shapes.iter();
    let texts = shapes.filter_map(|shape| match &shape.shape {
        egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
        _ => None,
    });
    texts.collect()
}

/// Vrai si ce qui se tape va au filtre. Le lecteur d'écran, lui, suit la ligne retenue.
fn filters(window: &Window) -> bool {
    window.query_by_label(FILTER).is_some() && window.ctx.text_edit_focused()
}

/// Les ports que montre la liste ouverte.
fn listed(window: &Window) -> Vec<String> {
    let all = window.query_all_by_role(Role::ListBoxOption);
    all.filter_map(|node| node.accesskit_node().label()).collect()
}

fn network_tab(window: &Window) -> String {
    let mut all = window
        .query_all_by_role(Role::Tab)
        .filter_map(|tab| tab.accesskit_node().label());
    all.find(|name| name.starts_with("Réseau")).unwrap()
}

/// Filtrer, Entrée, taper, Entrée : l'adresse est écrite d'un seul pas, et le chiffre de l'onglet suit.
#[test]
fn une_adresse_s_ajoute_a_un_port() {
    for size in [
        [470.0, 540.0],
        [620.0, 540.0],
        [900.0, 700.0],
        [1280.0, 800.0],
        [3440.0, 1440.0],
    ] {
        let mut window = sized(size, Sample::Siege);
        network(&mut window, "SW-Core");
        assert_eq!(network_tab(&window), "Réseau 1", "{size:?}");
        assert!(window.query_by_label("Aucun port n'a d'adresse.").is_some());
        window.get_by_label(ADD).scroll_to_me();
        window.run();
        press(&mut window, ADD);
        assert!(filters(&window), "{size:?}");
        let list = window
            .get_by_role_and_label(Role::ListBox, "Adresses des ports")
            .rect();
        assert!(window.ctx.content_rect().contains_rect(list), "{size:?} {list:?}");
        let all = listed(&window);
        assert_eq!(all.len(), device(&window, "SW-Core").interfaces.len());
        assert!(
            all.iter().any(|line| line.contains("vers SW-Serveurs")),
            "{all:?}"
        );
        assert!(all.iter().any(|line| line.ends_with(", libre")), "{all:?}");
        letters(&mut window, "1/24");
        assert_eq!(listed(&window).len(), 1);
        key(&mut window, Key::Enter);
        assert!(listed(&window).is_empty());
        assert_eq!(focused(&window), Some(field("1/24")), "{size:?}");
        assert!(!window.state().session().can_undo());
        // La rangée se voit, même en bas d'une petite fenêtre.
        let row = window.get_by_label(&field("1/24")).rect();
        assert!(area(&window, DRAWER).contains_rect(row), "{size:?} {row:?}");
        letters(&mut window, "10.0.254.1/30");
        key(&mut window, Key::Enter);
        assert_eq!(
            written(&window, "SW-Core", "1/24").as_deref(),
            Some("10.0.254.1/30")
        );
        assert_eq!(focused(&window), Some(field("1/24")));
        assert_eq!(network_tab(&window), "Réseau 2");
        assert!(
            window
                .query_by_label("Gardées dans le fichier, pas écrites sur le plan.")
                .is_some()
        );
        undo(&mut window);
        assert_eq!(written(&window, "SW-Core", "1/24"), None);
        assert!(!window.state().session().can_undo());
    }
}

/// Une rangée quittée vide s'en va sans pas à annuler : à la souris, par Tab, par Échap ou par sa croix.
#[test]
fn une_rangee_vide_s_en_va_sans_pas() {
    for way in ["souris", "tab", "échap", "croix", "blanc", "onglet"] {
        let mut window = wide();
        network(&mut window, "SW-Core");
        press(&mut window, ADD);
        key(&mut window, Key::Enter);
        let [port] = rows(&window).try_into().unwrap();
        assert_eq!(focused(&window), Some(field(&port)));
        match way {
            "souris" => {
                let blank = area(&window, DRAWER).center_bottom() - vec2(0.0, 20.0);
                click(&mut window, blank, Modifiers::NONE);
            }
            "tab" => {
                key(&mut window, Key::Tab);
                // Encore dans la rangée.
                assert_eq!(focused(&window), Some(cross(&port)));
                key(&mut window, Key::Tab);
                assert_eq!(focused(&window).as_deref(), Some(ADD));
            }
            "échap" => {
                key(&mut window, Key::Escape);
                assert_eq!(focused(&window).as_deref(), Some(ADD));
            }
            "croix" => press(&mut window, &cross(&port)),
            "blanc" => {
                letters(&mut window, "  ");
                key(&mut window, Key::Tab);
                key(&mut window, Key::Tab);
            }
            _ => {
                tab(&mut window, "Général");
                tab(&mut window, "Réseau");
            }
        }
        window.run();
        settle(&mut window);
        assert!(rows(&window).is_empty(), "{way}");
        assert!(is_open(&window), "{way}");
        assert!(!window.state().session().can_undo(), "{way}");
        assert!(!message(&window).contains("gardé"), "{way} {}", message(&window));
    }
}

/// La croix retire l'adresse d'un pas ; un texte effacé aussi. Au clavier, on retrouve le bouton qui la rendrait.
#[test]
fn une_adresse_se_change_et_se_retire() {
    let mut window = wide();
    give(&mut window, "SW-Core", "1/3", "10.0.253.1/30");
    give(&mut window, "SW-Core", "1/24", "10.0.254.1/30");
    network(&mut window, "SW-Core");
    assert_eq!(rows(&window), ["1/3", "1/24"]);
    enter(&mut window, &field("1/24"));
    retype(&mut window, "10.0.254.5/30");
    key(&mut window, Key::Tab);
    assert_eq!(
        written(&window, "SW-Core", "1/24").as_deref(),
        Some("10.0.254.5/30")
    );
    assert_eq!(focused(&window), Some(cross("1/24")));
    key(&mut window, Key::Enter);
    assert_eq!(written(&window, "SW-Core", "1/24"), None);
    assert_eq!(rows(&window), ["1/3"]);
    assert_eq!(focused(&window).as_deref(), Some(ADD));
    assert!(
        message(&window).contains("Adresse du port 1/24 retirée."),
        "{}",
        message(&window)
    );
    undo(&mut window);
    assert_eq!(rows(&window), ["1/3", "1/24"]);
    // Effacée, la rangée reste tant que l'on y est : Ctrl+Z la remplit.
    enter(&mut window, &field("1/3"));
    retype(&mut window, "");
    key(&mut window, Key::Enter);
    assert_eq!(written(&window, "SW-Core", "1/3"), None);
    assert_eq!(focused(&window), Some(field("1/3")));
    undo(&mut window);
    assert_eq!(value(&window, &field("1/3")), "10.0.253.1/30");
    retype(&mut window, "");
    key(&mut window, Key::Tab);
    key(&mut window, Key::Tab);
    assert_eq!(rows(&window), ["1/24"]);
    assert_eq!(focused(&window), Some(field("1/24")));
}

/// Fonctionnel 7 : un texte tapé, puis l'appui sur la croix d'une rangée du dessous. Ce qui est gardé ajoute une phrase, ou retire une
/// rangée, mais rien ne glisse sous le pointeur : c'est bien la croix visée qui agit.
#[test]
fn le_clic_qui_garde_la_saisie_ne_glisse_pas() {
    for text in ["10.0.10.101", "", "pas une adresse"] {
        let mut window = wide();
        for (port, address) in [
            ("1/3", "10.0.251.1/30"),
            ("1/4", "10.0.252.1/30"),
            ("1/5", "10.0.253.1/30"),
        ] {
            give(&mut window, "SW-Core", port, address);
        }
        network(&mut window, "SW-Core");
        enter(&mut window, &field("1/3"));
        retype(&mut window, text);
        let aimed = window.get_by_label(&cross("1/4")).rect();
        window.event(Event::PointerMoved(aimed.center()));
        window.event(button(PointerButton::Primary, aimed.center(), true));
        window.run_steps(5);
        let kept = written(&window, "SW-Core", "1/3").unwrap_or_default();
        assert_eq!(kept, text);
        assert_eq!(window.get_by_label(&cross("1/4")).rect(), aimed, "{text:?}");
        release(&mut window, aimed.center());
        window.run();
        assert_eq!(written(&window, "SW-Core", "1/4"), None, "{text:?}");
        assert!(written(&window, "SW-Core", "1/5").is_some(), "{text:?}");
        let first: &[&str] = if text.is_empty() {
            &["1/5"]
        } else {
            &["1/3", "1/5"]
        };
        assert_eq!(rows(&window), first);
        if text == "10.0.10.101" {
            assert!(said(&window, &field("1/3")).contains("Aussi sur PC-101."));
        }
        // Deux pas : la croix, puis la saisie.
        undo(&mut window);
        assert!(written(&window, "SW-Core", "1/4").is_some());
        undo(&mut window);
        assert_eq!(
            written(&window, "SW-Core", "1/3").as_deref(),
            Some("10.0.251.1/30")
        );
    }
}

/// Le même soin pour le bouton du bas : la première adresse d'un port ajoute une phrase au-dessus de lui.
#[test]
fn le_bouton_ne_glisse_pas_sous_le_pointeur() {
    let mut window = wide();
    network(&mut window, "SW-Core");
    press(&mut window, ADD);
    key(&mut window, Key::Enter);
    letters(&mut window, "10.0.254.1/30");
    let aimed = window.get_by_label(ADD).rect();
    window.event(Event::PointerMoved(aimed.center()));
    window.event(button(PointerButton::Primary, aimed.center(), true));
    window.run_steps(5);
    assert!(window.state().session().can_undo());
    assert_eq!(window.get_by_label(ADD).rect(), aimed);
    release(&mut window, aimed.center());
    window.run();
    assert!(filters(&window));
    let moved = window.get_by_role_and_label(Role::Button, ADD).rect();
    assert_ne!(moved, aimed);
}

/// Un avis ne refuse rien : il dit un texte étonnant, un autre équipement, ou un autre port du même. L'adresse de gestion n'en est pas un.
#[test]
fn chaque_rangee_dit_ce_qui_etonne() {
    let mut window = wide();
    give(&mut window, "SW-Core", "1/3", "10.0.253.1/30");
    give(&mut window, "SW-Core", "1/4", "10.0.254.1/30");
    network(&mut window, "SW-Core");
    let own = value(&window, "Adresse de gestion");
    for (text, note) in [
        ("10.0.254", "Ne ressemble pas à une adresse IP."),
        ("10.0.254.1/33", "/33 : le préfixe va de 0 à 32."),
        ("10.0.253.1", "Aussi sur le port 1/3."),
        ("10.0.10.101", "Aussi sur PC-101."),
        ("DHCP", ""),
        (&own, ""),
    ] {
        enter(&mut window, &field("1/4"));
        retype(&mut window, text);
        assert_eq!(said(&window, &field("1/4")), "", "{text}");
        key(&mut window, Key::Enter);
        assert_eq!(written(&window, "SW-Core", "1/4").as_deref(), Some(text));
        assert_eq!(said(&window, &field("1/4")), note, "{text}");
    }
    assert_eq!(network_tab(&window), "Réseau 2");
    enter(&mut window, &field("1/4"));
    retype(&mut window, "10.0.10.101");
    key(&mut window, Key::Enter);
    window
        .get_by_role_and_label(Role::Link, "Aussi sur PC-101.")
        .click();
    super::properties::calm(&mut window);
    assert_eq!(names_chosen(&window), ["PC-101"]);
    assert!(window.query_by_label(&field("Ethernet")).is_some());
}

/// La liste au clavier : les flèches choisissent, Échap la ferme seule et rend son bouton, un clic ailleurs aussi la ferme.
#[test]
fn la_liste_des_ports_au_clavier() {
    let mut window = wide();
    network(&mut window, "SW-Core");
    window.get_by_label(ADD).focus();
    window.run();
    key(&mut window, Key::Enter);
    assert!(filters(&window));
    let all = listed(&window);
    assert!(
        message(&window).contains("28 ports, 1/1, "),
        "{}",
        message(&window)
    );
    key(&mut window, Key::ArrowUp);
    let chosen = |window: &Window| {
        let mut lines = window.query_all_by_role(Role::ListBoxOption);
        let line = lines.find(|line| line.accesskit_node().is_selected() == Some(true));
        let line = line.unwrap();
        (line.accesskit_node().label().unwrap(), line.rect())
    };
    let (last, place) = chosen(&window);
    assert_eq!(Some(&last), all.last());
    let list = window
        .get_by_role_and_label(Role::ListBox, "Adresses des ports")
        .rect();
    assert!(list.expand(1.0).contains_rect(place), "{list:?} {place:?}");
    key(&mut window, Key::ArrowDown);
    key(&mut window, Key::ArrowDown);
    assert_eq!(chosen(&window).0, all[1]);
    letters(&mut window, "serveurs");
    assert_eq!(listed(&window).len(), 1, "{:?}", listed(&window));
    letters(&mut window, "zzz");
    assert!(listed(&window).is_empty());
    assert!(window.query_by_label("Aucun port ne correspond.").is_some());
    // Rien à prendre : Entrée ne fait rien.
    key(&mut window, Key::Enter);
    assert!(filters(&window));
    key(&mut window, Key::Escape);
    assert!(window.query_by_label(FILTER).is_none());
    assert!(is_open(&window));
    assert_eq!(focused(&window).as_deref(), Some(ADD));
    // Rouverte, elle repart de zéro.
    press(&mut window, ADD);
    assert_eq!(listed(&window), all);
    click(&mut window, pos2(30.0, 400.0), Modifiers::NONE);
    window.run();
    assert!(window.query_by_label(FILTER).is_none());
    assert!(!window.state().session().can_undo());
}

/// Un clic sur une ligne prend ce port, et le clavier arrive dans sa rangée.
#[test]
fn la_liste_des_ports_a_la_souris() {
    let mut window = wide();
    network(&mut window, "SW-Core");
    press(&mut window, ADD);
    let third = listed(&window).swap_remove(2);
    let line = window.get_by_role_and_label(Role::ListBoxOption, &third);
    let place = line.rect().center();
    click(&mut window, place, Modifiers::NONE);
    window.run();
    assert_eq!(focused(&window), Some(field("1/3")));
    letters(&mut window, "10.0.9.9");
    press(&mut window, ADD);
    assert_eq!(written(&window, "SW-Core", "1/3").as_deref(), Some("10.0.9.9"));
    // Ce port a son adresse : la liste ne le propose plus.
    assert!(!listed(&window).iter().any(|line| line.starts_with("1/3,")));
}

/// Cent vingt-huit ports : la liste défile, et la rangée prise se voit.
#[test]
fn cent_vingt_huit_ports_en_bas_d_une_petite_fenetre() {
    let mut window = sized([470.0, 540.0], Sample::Siege);
    many(&mut window);
    for rank in 0..12 {
        give(
            &mut window,
            "SW-Core",
            &format!("1/{rank}"),
            &format!("10.9.{rank}.1/24"),
        );
    }
    tab(&mut window, "Réseau");
    window.get_by_label(ADD).scroll_to_me();
    window.run();
    press(&mut window, ADD);
    letters(&mut window, "1/127");
    key(&mut window, Key::Enter);
    let row = window.get_by_label(&field("1/127")).rect();
    let drawer = area(&window, DRAWER);
    assert!(drawer.contains_rect(row), "{row:?} {drawer:?}");
    // Maj+Tab remonte les rangées : chacune se montre.
    for _ in 0..8 {
        window.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
        window.run();
        let mut nodes = window.root().children_recursive();
        let own = nodes.find(|node| node.accesskit_node().is_focused()).unwrap();
        assert!(
            drawer.contains_rect(own.rect()),
            "{:?}",
            own.accesskit_node().label()
        );
    }
}

/// Tous les ports ont une adresse : le bouton est éteint. Sans port, il n'y en a pas.
#[test]
fn sans_port_a_remplir_rien_ne_s_ajoute() {
    let mut window = wide();
    for (rank, port) in device(&window, "PC-101").interfaces.iter().enumerate() {
        give(
            &mut window,
            "PC-101",
            &port.name,
            &format!("10.0.10.{}", rank + 101),
        );
    }
    network(&mut window, "PC-101");
    let button = window.get_by_label(ADD);
    assert!(button.accesskit_node().is_disabled());
    let mut own = device(&window, "PC-101");
    own.interfaces.clear();
    let document = Document::new("Sans port", vec![own], Vec::new()).unwrap();
    *window.state_mut().session_mut() = Session::new(document);
    settle(&mut window);
    network(&mut window, "PC-101");
    assert!(window.query_by_label("Cet équipement n'a pas de port.").is_some());
    assert!(window.query_by_label(ADD).is_none());
}

/// Des noms de ports comme en ont les grands switchs.
fn long_names(window: &mut Window) {
    let mut own = device(window, "SW-Core");
    for (rank, port) in own.interfaces.iter_mut().enumerate() {
        port.name = format!("GigabitEthernet1/0/{}", rank + 1);
        port.address = (rank < 3).then(|| format!("10.0.25{rank}.1/30"));
    }
    let document = Document::new("Noms longs", vec![own], Vec::new()).unwrap();
    *window.state_mut().session_mut() = Session::new(document);
    settle(window);
    network(window, "SW-Core");
}

/// Un nom trop long perd son milieu : la fin dit quel port c'est.
#[test]
fn un_nom_de_port_trop_long_garde_sa_fin() {
    let mut window = wide();
    long_names(&mut window);
    let drawn = drawn(&window);
    for end in ["1/0/1", "1/0/2", "1/0/3"] {
        let is_short = |text: &&String| text.starts_with("Giga") && text.contains('…') && text.ends_with(end);
        assert!(drawn.iter().any(|text| is_short(&text)), "{end} {drawn:?}");
    }
    let name = "GigabitEthernet1/0/2";
    let row = window.get_by_label(&field(name)).rect();
    assert!(window.query_by_label(&cross(name)).is_some());
    // La bulle dit le nom entier.
    assert!(!drawn.contains(&name.to_owned()));
    window.event(Event::PointerMoved(pos2(row.left() - 40.0, row.center().y)));
    window.run_steps(60);
    assert!(super::port_addresses::drawn(&window).contains(&name.to_owned()));
}

/// En bas d'une fenêtre étroite, il y a la place du nom entier, et le champ garde la sienne. De côté, des noms courts ne la prennent pas.
#[test]
fn la_colonne_des_noms_prend_la_place_qu_il_y_a() {
    let mut window = sized([470.0, 540.0], Sample::Siege);
    long_names(&mut window);
    let name = "GigabitEthernet1/0/2";
    assert!(drawn(&window).contains(&name.to_owned()), "{:?}", drawn(&window));
    // Les VLAN des ports sont au-dessus : la rangée peut être plus bas que le bord.
    window.get_by_label(&field(name)).focus();
    window.run();
    settle(&mut window);
    let wide_row = window.get_by_label(&field(name)).rect();
    assert!(wide_row.width() >= 160.0, "{wide_row:?}");
    let mut short = sized([470.0, 540.0], Sample::Siege);
    give(&mut short, "SW-Core", "1/3", "10.0.253.1/30");
    network(&mut short, "SW-Core");
    short.get_by_label(&field("1/3")).focus();
    short.run();
    settle(&mut short);
    let short_row = short.get_by_label(&field("1/3")).rect();
    assert!(short_row.left() < wide_row.left() && short_row.width() > wide_row.width());
}

/// La liste s'ouvre vers le bas dès que quatre lignes y tiennent, sinon vers le haut. Elle se réduit à ce que le filtre trouve, et le champ
/// du filtre ne bouge pas.
#[test]
fn la_liste_se_reduit_sans_bouger_le_filtre() {
    for (size, rows, is_below) in [
        ([470.0, 540.0], 3, false),
        ([620.0, 540.0], 3, false),
        ([620.0, 540.0], 0, false),
        // Le doublon de 1/6 propose aussi la prochaine libre : le bouton est plus bas.
        ([900.0, 700.0], 3, false),
        ([1280.0, 800.0], 0, true),
        ([1280.0, 1100.0], 3, true),
    ] {
        let mut window = sized(size, Sample::Siege);
        network(&mut window, "SW-Core");
        let all = [("1/7", "10.0.254.1"), ("1/6", "10.0.10.101"), ("1/24", "abc")];
        for (port, address) in all.into_iter().take(rows) {
            give(&mut window, "SW-Core", port, address);
        }
        // La prochaine libre arrive d'un autre fil, et pousse le bouton : elle est là avant que la liste ne s'ouvre.
        let start = Instant::now();
        while rows > 0 && window.query_by_label("La donner à SW-Core").is_none() {
            assert!(start.elapsed() < Duration::from_secs(60), "{size:?}");
            std::thread::sleep(Duration::from_millis(1));
            window.step();
        }
        window.run();
        // Le bouton peut être plus bas que le bord : il vient sous les yeux avec sa liste, et y reste.
        window.get_by_role_and_label(Role::Button, ADD).click_accesskit();
        window.run();
        settle(&mut window);
        let button = window.get_by_role_and_label(Role::Button, ADD).rect();
        assert!(
            window.ctx.content_rect().contains_rect(button),
            "{size:?} {button:?}"
        );
        let filter = |window: &Window| window.get_by_role_and_label(Role::TextInput, FILTER).rect();
        let list = |window: &Window| {
            let list = window.get_by_role_and_label(Role::ListBox, "Adresses des ports");
            list.rect()
        };
        let (place, whole) = (filter(&window), list(&window));
        assert_eq!(
            whole.top() > button.bottom(),
            is_below,
            "{size:?} {whole:?} {button:?}"
        );
        assert!(whole.height() >= 4.0 * 30.0, "{size:?} {whole:?}");
        assert!(
            window.ctx.content_rect().contains_rect(whole),
            "{size:?} {whole:?}"
        );
        // Le filtre est contre le bouton, et la liste de l'autre côté.
        if is_below {
            assert!(place.top() - button.bottom() < 12.0 && place.bottom() < whole.top());
        } else {
            assert!(button.top() - place.bottom() < 12.0 && whole.bottom() < place.top());
        }
        // Le lecteur d'écran lit le filtre d'abord, et le premier port est en haut.
        let order = |name: &str, role: Role| {
            let mut nodes = window.root().children_recursive();
            let is_it = |node: egui_kittest::kittest::AccessKitNode<'_>| {
                node.role() == role && node.label().as_deref() == Some(name)
            };
            nodes.position(|node| is_it(node.accesskit_node())).unwrap()
        };
        assert!(order(FILTER, Role::TextInput) < order("Adresses des ports", Role::ListBox));
        let lines = window.query_all_by_role(Role::ListBoxOption);
        let tops: Vec<f32> = lines.take(3).map(|line| line.rect().top()).collect();
        assert!(tops.is_sorted() && tops[0] == whole.top(), "{tops:?}");
        // Bas et Haut suivent ce que l'on voit.
        let chosen = |window: &Window| {
            let mut lines = window.query_all_by_role(Role::ListBoxOption);
            let line = lines.find(|line| line.accesskit_node().is_selected() == Some(true));
            line.unwrap().rect().top()
        };
        let first = chosen(&window);
        key(&mut window, Key::ArrowDown);
        assert_eq!(chosen(&window), first + 30.0);
        key(&mut window, Key::ArrowUp);
        assert_eq!(chosen(&window), first);
        let edge = |rect: egui::Rect| if is_below { rect.top() } else { rect.bottom() };
        for (text, lines) in [("etage", 2.0), ("2", 1.0), ("zzz", 1.0)] {
            window.event(Event::Text(text.to_owned()));
            window.step();
            // Dès la première image.
            assert_eq!(filter(&window), place, "{size:?} {text}");
            assert_eq!(edge(list(&window)), edge(whole), "{size:?} {text}");
            window.run();
            settle(&mut window);
            assert_eq!(filter(&window), place, "{size:?} {text}");
            assert_eq!(window.get_by_role_and_label(Role::Button, ADD).rect(), button);
            assert_eq!(list(&window).height(), lines * 30.0, "{size:?} {text}");
            assert_eq!(edge(list(&window)), edge(whole), "{size:?} {text}");
        }
    }
}

/// Ctrl+Y dans un champ intact rétablit le schéma, comme Ctrl+Z l'annule.
#[test]
fn ctrl_y_d_un_champ_intact_retablit_le_schema() {
    let mut window = wide();
    give(&mut window, "SW-Core", "1/3", "10.0.253.1/30");
    network(&mut window, "SW-Core");
    enter(&mut window, &field("1/3"));
    retype(&mut window, "10.0.253.5/30");
    key(&mut window, Key::Enter);
    for _ in 0..2 {
        undo(&mut window);
        assert_eq!(value(&window, &field("1/3")), "10.0.253.1/30");
        window.key_press_modifiers(Modifiers::COMMAND, Key::Y);
        window.run();
        settle(&mut window);
        assert_eq!(value(&window, &field("1/3")), "10.0.253.5/30");
        assert_eq!(
            written(&window, "SW-Core", "1/3").as_deref(),
            Some("10.0.253.5/30")
        );
    }
    // Une saisie en cours a son propre Ctrl+Y : le schéma ne bouge pas.
    undo(&mut window);
    letters(&mut window, "7");
    window.key_press_modifiers(Modifiers::COMMAND, Key::Y);
    window.run();
    assert_eq!(
        written(&window, "SW-Core", "1/3").as_deref(),
        Some("10.0.253.1/30")
    );
}

/// Suppr et Retour arrière sur un bouton du tiroir ne retirent pas l'équipement. Sur le plan, si.
#[test]
fn suppr_dans_le_tiroir_ne_retire_rien() {
    let mut window = wide();
    give(&mut window, "SW-Core", "1/3", "10.0.253.1/30");
    network(&mut window, "SW-Core");
    let count = |window: &Window| window.state().session().document().devices().len();
    let before = count(&window);
    for name in [
        ADD,
        &cross("1/3"),
        "Fermer les propriétés",
        "Actions sur l'équipement",
    ] {
        window.get_by_label(name).focus();
        window.run();
        assert_eq!(focused(&window).as_deref(), Some(name));
        for key in [Key::Delete, Key::Backspace] {
            window.key_press(key);
            window.run();
            assert_eq!(count(&window), before, "{name}");
        }
    }
    alt_enter(&mut window);
    key(&mut window, Key::Delete);
    assert_eq!(count(&window), before - 1);
}

/// « Annuler » n'est pas gris pendant la première saisie : un clic la garde, puis la défait.
#[test]
fn annuler_sert_pendant_la_premiere_saisie() {
    let mut window = wide();
    show(&mut window, "PC-101");
    tab(&mut window, "Réseau");
    let is_off = |window: &Window| {
        let button = window.get_by_role_and_label(Role::Button, "Annuler");
        button.accesskit_node().is_disabled()
    };
    assert!(is_off(&window));
    enter(&mut window, "Adresse de gestion");
    assert!(is_off(&window));
    letters(&mut window, "10.0.0.9");
    assert!(!is_off(&window));
    press(&mut window, "Annuler");
    settle(&mut window);
    assert_eq!(device(&window, "PC-101").address, None);
    assert!(window.state().session().can_redo());
    assert!(is_off(&window));
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::path::PathBuf;
    use std::sync::PoisonError;

    /// Trois ports qui ont une adresse, dont une ailleurs et une qui n'en est pas une.
    fn three(window: &mut Window) {
        give(window, "SW-Core", "1/5", "10.0.254.1/30");
        give(window, "SW-Core", "1/6", "10.0.10.101");
        give(window, "SW-Core", "1/24", "10.0.254");
        network(window, "SW-Core");
    }

    /// Ouvre la liste.
    fn list(window: &mut Window) {
        window.get_by_label(ADD).scroll_to_me();
        window.run();
        press(window, ADD);
    }

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_les_adresses_des_ports() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        type Act = fn(&mut Window);
        let scenes: [(&str, Act); 7] = [
            ("1-aucune", |window| network(window, "SW-Core")),
            ("2-avis", three),
            ("3-liste", |window| {
                network(window, "SW-Core");
                list(window);
            }),
            ("4-filtre", |window| {
                three(window);
                list(window);
                letters(window, "etage");
            }),
            ("5-neuve", |window| {
                network(window, "SW-Core");
                list(window);
                letters(window, "1/24");
                key(window, Key::Enter);
            }),
            ("6-noms-longs", long_names),
            ("7-liste-longue", |window| {
                long_names(window);
                list(window);
            }),
        ];
        let only = std::env::var("KYFTOPO_SCENE").unwrap_or_default();
        for (theme, tone) in [
            (Theme::Light, "clair"),
            (Theme::Dark, "fonce"),
            (Theme::Dark, "contraste"),
        ] {
            for size in [
                [470.0, 540.0],
                [620.0, 540.0],
                [900.0, 700.0],
                [1280.0, 800.0],
                [3440.0, 1440.0],
            ] {
                for (name, act) in scenes {
                    let file = format!("{name}-{tone}-{}x{}.png", size[0], size[1]);
                    if !only.split(',').all(|part| file.contains(part)) {
                        continue;
                    }
                    let app = App::with(Sample::Siege, "Carte d'essai".to_owned());
                    let mut window = fresh(builder(theme, size, 1.0).wgpu(), app);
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
