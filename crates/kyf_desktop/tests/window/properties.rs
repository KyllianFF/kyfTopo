//! Le tiroir des propriétés : quand il s'ouvre, ce qu'il suit, ce qui s'y tape, et ce qu'il laisse du plan.

use super::add::{letters, message};
use super::modify::{ask_to_close, at, click, drag, focused, names_chosen, release};
use super::ports::{click_on, id, key, places, put, view};
use super::*;
use kyf_app::model::{Device, Document};

pub(crate) const DRAWER: &str = "Propriétés";
const CLOSE: &str = "Fermer les propriétés";
const SMALL: &str = "Équipement choisi";

pub(crate) fn sized(size: [f32; 2], sample: Sample) -> Window {
    let app = App::with(sample, "Carte d'essai".to_owned());
    let mut window = fresh(builder(Theme::Light, size, 1.0), app);
    settle(&mut window);
    window
}

/// Une fenêtre où un clic ouvre le tiroir.
pub(crate) fn wide() -> Window {
    sized([1280.0, 800.0], Sample::Siege)
}

/// Laisse passer le délai d'un double clic.
pub(crate) fn calm(window: &mut Window) {
    window.run_steps(25);
    settle(window);
}

pub(crate) fn is_open(window: &Window) -> bool {
    is_shown(window, DRAWER)
}

/// Clique un équipement, et attend le tiroir.
#[track_caller]
pub(crate) fn show(window: &mut Window, name: &str) {
    click_on(window, name);
    calm(window);
    assert!(is_open(window), "{name}");
}

pub(crate) fn alt_enter(window: &mut Window) {
    window.key_press_modifiers(Modifiers::ALT, Key::Enter);
    window.run();
    settle(window);
}

/// Va à cet onglet. Dans « Réseau », ce que le calcul de l'adressage ajoute déplace la suite : un clic donné avant sa fin tomberait à côté.
pub(crate) fn tab(window: &mut Window, name: &str) {
    tab_at_once(window, name);
    if name == "Réseau" {
        super::addressing::wait(window);
    }
}

pub(crate) fn tab_at_once(window: &mut Window, name: &str) {
    let tab = window.query_all_by_role(Role::Tab).find(|tab| {
        let label = tab.accesskit_node().label().unwrap_or_default();
        label.starts_with(name)
    });
    tab.unwrap().click();
    window.run();
}

/// Va à l'adresse de gestion de cet équipement.
pub(crate) fn address_of(window: &mut Window, name: &str) {
    show(window, name);
    tab(window, "Réseau");
    enter(window, "Adresse de gestion");
}

#[track_caller]
pub(crate) fn enter(window: &mut Window, name: &str) {
    let place = window.get_by_role_and_label(Role::TextInput, name).rect();
    click(window, place.center(), Modifiers::NONE);
    window.run();
    assert_eq!(focused(window).as_deref(), Some(name));
}

/// Remplace tout ce qui est dans le champ.
pub(crate) fn retype(window: &mut Window, text: &str) {
    window.key_press_modifiers(Modifiers::COMMAND, Key::A);
    window.step();
    window.key_press(Key::Backspace);
    window.step();
    letters(window, text);
}

pub(crate) fn device(window: &Window, name: &str) -> Device {
    let mut devices = window.state().session().document().devices().iter();
    devices.find(|device| device.name == name).unwrap().clone()
}

pub(crate) fn address(window: &Window, name: &str) -> String {
    device(window, name).address.unwrap_or_default()
}

pub(crate) fn undo(window: &mut Window) {
    window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    window.run();
    settle(window);
}

/// Ce que le champ dit de sa valeur.
pub(crate) fn said(window: &Window, name: &str) -> String {
    let node = window.get_by_role_and_label(Role::TextInput, name);
    let node = node.accesskit_node();
    node.data().description().unwrap_or_default().to_owned()
}

pub(crate) fn value(window: &Window, name: &str) -> String {
    let node = window.get_by_role_and_label(Role::TextInput, name);
    node.accesskit_node().value().unwrap_or_default()
}

/// Déplie « Taille sur le plan ».
pub(crate) fn unfold_size(window: &mut Window, now: &str) {
    let name = format!("Taille sur le plan : {now}");
    window
        .get_by_role_and_label(Role::Button, &name)
        .click_accesskit();
    window.run();
    settle(window);
}

pub(crate) fn title(window: &Window) -> String {
    let place = window.query_all_by_role(Role::Heading);
    let titles = place.filter_map(|node| node.accesskit_node().label());
    // Ceux de ses rubriques ne sont pas le sien.
    let own = ["Câbles", "Relations", "VLAN de ses ports"];
    let titles = titles.filter(|title| !own.iter().any(|own| title.starts_with(own)));
    titles.collect::<Vec<_>>().join(" | ")
}

/// Un clic l'ouvre s'il y a la place de la barre du bas à côté ; sinon, il faut le demander.
#[test]
fn un_clic_ouvre_le_tiroir_quand_il_a_la_place() {
    for (size, opens) in [
        ([470.0, 540.0], false),
        ([620.0, 540.0], false),
        ([811.0, 700.0], false),
        ([817.0, 700.0], true),
        ([1280.0, 800.0], true),
        ([3440.0, 1440.0], true),
    ] {
        let mut window = sized(size, Sample::Siege);
        click_on(&mut window, "SW-Core");
        calm(&mut window);
        assert_eq!(is_open(&window), opens, "{size:?}");
        assert_eq!(names_chosen(&window), ["SW-Core"]);
        // Un clic ne prend pas le clavier.
        assert_ne!(focused(&window).as_deref(), Some("Nom"));
        alt_enter(&mut window);
        assert!(is_open(&window), "{size:?}");
        assert_eq!(focused(&window).as_deref(), Some("Nom"), "{size:?}");
        let (all, own) = (window.ctx.content_rect(), area(&window, DRAWER));
        assert!(all.contains_rect(own), "{size:?} {own:?}");
        let tools = area(&window, "Outils");
        if size[0] < 620.0 {
            assert_eq!(
                (own.width(), own.bottom()),
                (all.width(), area(&window, FOOT).top())
            );
            assert!(!is_shown(&window, "Outils") && !is_shown(&window, SMALL));
        } else {
            assert_eq!((own.width(), own.right()), (360.0, all.right() - 12.0));
            assert!(!own.intersects(tools), "{size:?} {own:?} {tools:?}");
            let middle = if opens {
                (size[0] - 372.0) / 2.0
            } else {
                size[0] / 2.0
            };
            assert!((tools.center().x - middle).abs() <= 1.0, "{size:?} {tools:?}");
        }
    }
}

/// Fermé par la croix ou par Échap, un clic ne le rouvre plus ; Alt+Entrée si. Rien de choisi, il s'efface et revient.
#[test]
fn ferme_expres_il_le_reste() {
    let mut window = wide();
    show(&mut window, "SW-Core");
    click(&mut window, pos2(30.0, 400.0), Modifiers::NONE);
    window.run();
    assert!(names_chosen(&window).is_empty() && !is_open(&window));
    show(&mut window, "PC-101");
    assert!(title(&window).contains("PC-101"));
    window.get_by_label(CLOSE).click();
    window.run();
    assert!(!is_open(&window));
    assert_eq!(names_chosen(&window), ["PC-101"]);
    click_on(&mut window, "SW-Core");
    calm(&mut window);
    assert!(!is_open(&window));
    alt_enter(&mut window);
    assert!(is_open(&window));
    // Échap : d'abord la saisie, puis le tiroir, puis le choix.
    letters(&mut window, "X");
    key(&mut window, Key::Escape);
    assert!(is_open(&window));
    assert_eq!(value(&window, "Nom"), "SW-Core");
    assert_eq!(focused(&window).as_deref(), Some("Nom"));
    key(&mut window, Key::Escape);
    assert!(!is_open(&window));
    assert_eq!(names_chosen(&window), ["SW-Core"]);
    assert!(
        focused(&window).unwrap().contains("SW-Core"),
        "{:?}",
        focused(&window)
    );
    key(&mut window, Key::Escape);
    assert!(names_chosen(&window).is_empty());
    assert!(!window.state().session().can_undo());
}

/// Sous 792, ne rien choisir le ferme pour de bon : un clic ne le ramène pas.
#[test]
fn etroit_il_se_ferme_quand_plus_rien_n_est_choisi() {
    for size in [[470.0, 700.0], [700.0, 700.0]] {
        let mut window = sized(size, Sample::Siege);
        click_on(&mut window, "SW-Core");
        alt_enter(&mut window);
        assert!(is_open(&window), "{size:?}");
        window.state_mut().session_mut().select(None);
        window.run();
        assert!(!is_open(&window), "{size:?}");
        let other = id(&window, "PC-101");
        window.state_mut().session_mut().select(Some(other));
        calm(&mut window);
        assert!(!is_open(&window), "{size:?}");
    }
}

/// Glisser, prendre au cadre, coller, chercher ou passer au clavier n'ouvrent rien. Ouvert, il suit à la fin du geste, au même onglet.
#[test]
fn seul_un_clic_l_ouvre_et_il_suit_le_choix() {
    let mut window = wide();
    let from = at(&window, "PC-101");
    drag(&mut window, from, from + vec2(-30.0, 50.0));
    release(&mut window, from + vec2(-30.0, 50.0));
    calm(&mut window);
    assert_eq!(names_chosen(&window), ["PC-101"]);
    assert!(!is_open(&window));
    undo(&mut window);
    window.state_mut().session_mut().select(None);
    let (one, two) = (at(&window, "PC-101"), at(&window, "Borne-Etage1"));
    let (from, to) = (pos2(one.x - 40.0, one.y - 12.0), two + vec2(12.0, 12.0));
    drag(&mut window, from, to);
    release(&mut window, to);
    calm(&mut window);
    assert!(!names_chosen(&window).is_empty() && !is_open(&window));
    window.state_mut().session_mut().select(None);
    key(&mut window, Key::Tab);
    key(&mut window, Key::Enter);
    calm(&mut window);
    assert_eq!(names_chosen(&window).len(), 1);
    assert!(!is_open(&window));
    show(&mut window, "SW-Core");
    tab(&mut window, "Réseau");
    let from = at(&window, "PC-101");
    drag(&mut window, from, from + vec2(0.0, 40.0));
    assert!(title(&window).contains("SW-Core"), "{}", title(&window));
    release(&mut window, from + vec2(0.0, 40.0));
    settle(&mut window);
    assert!(title(&window).contains("PC-101"), "{}", title(&window));
    assert!(window.query_by_label("Adresse de gestion").is_some());
}

/// Un double clic renomme toujours sur le plan : le tiroir n'arrive pas sous le pointeur entre les deux clics, et le plan ne bouge pas.
#[test]
fn un_double_clic_renomme_toujours() {
    for size in [[813.0, 700.0], [900.0, 700.0], [1280.0, 800.0]] {
        for name in ["PC-201", "SW-Core", "PC-101"] {
            let mut window = sized(size, Sample::Siege);
            let (place, before) = (at(&window, name), view(&window));
            click(&mut window, place, Modifiers::NONE);
            window.run_steps(6);
            assert_eq!(view(&window), before);
            click(&mut window, place, Modifiers::NONE);
            window.run_steps(2);
            assert!(is_shown(&window, "Renommer"), "{size:?} {name}");
        }
    }
}

/// Le plan glisse juste assez pour que l'équipement se voie à côté, et revient à la fermeture, sauf si on l'a bougé.
#[test]
fn le_plan_laisse_voir_l_equipement() {
    for size in [
        [470.0, 540.0],
        [620.0, 540.0],
        [813.0, 700.0],
        [900.0, 700.0],
        [1280.0, 800.0],
    ] {
        for moves in [false, true] {
            let mut window = sized(size, Sample::Siege);
            for name in ["PC-201", "SW-Core", "Borne-Etage1"] {
                let before = view(&window);
                let own = id(&window, name);
                window.state_mut().session_mut().select(Some(own));
                alt_enter(&mut window);
                let (icon, text) = places(&window, name);
                let whole = text.map_or(icon, |text| icon.union(text));
                let drawer = area(&window, DRAWER);
                let what = format!("{size:?} {name} : {whole:?} et {drawer:?}");
                assert!(!drawer.expand(23.0).intersects(whole), "{what}");
                if moves {
                    window.state_mut().session_mut().pan_by(7.0, -3.0);
                    window.run();
                }
                let moved = view(&window);
                key(&mut window, Key::Escape);
                settle(&mut window);
                assert!(!is_open(&window));
                let back = view(&window);
                let wanted = if moves { moved } else { before };
                let gap = (back.origin.x - wanted.origin.x).abs() + (back.origin.y - wanted.origin.y).abs();
                assert!(gap < 1e-6, "{what}");
            }
        }
    }
}

/// Un câble a son tiroir, à la place de celui de l'équipement. Fermé exprès, il le reste.
#[test]
fn un_cable_prend_le_tiroir() {
    let mut window = wide();
    show(&mut window, "SW-Core");
    let link = window.state().session().document().links()[0].id.clone();
    window.state_mut().session_mut().select(Some(link.clone()));
    window.run();
    assert!(is_open(&window));
    assert!(title(&window).starts_with("Câble, "), "{}", title(&window));
    let core = id(&window, "SW-Core");
    window.state_mut().session_mut().select(Some(core));
    window.run();
    assert!(title(&window).contains("SW-Core"));
    window.get_by_label(CLOSE).click();
    window.run();
    window.state_mut().session_mut().select(Some(link));
    window.run();
    assert!(!is_open(&window));
    alt_enter(&mut window);
    assert!(is_open(&window));
}

/// Des équipements et un câble : leurs noms, et rien à régler. En bas, le plan reste visible.
#[test]
fn des_equipements_et_un_cable_ne_se_reglent_pas() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut window = sized(size, Sample::Siege);
        click_on(&mut window, "SW-Core");
        alt_enter(&mut window);
        let mut all = ["PC-101", "PC-201", "SW-Core"]
            .map(|name| id(&window, name))
            .to_vec();
        all.push(window.state().session().document().links()[0].id.clone());
        window.state_mut().session_mut().select_only(all);
        window.run();
        assert!(title(&window).contains("4 éléments"), "{}", title(&window));
        assert!(title(&window).contains("PC-101, PC-201, SW-Core"));
        assert!(
            window
                .query_by_label("Choisissez-en un seul pour le régler.")
                .is_some()
        );
        assert!(window.query_by_label("Nom").is_none());
        assert!(window.query_by_label("Actions sur l'équipement").is_none());
        let own = area(&window, DRAWER);
        if size[0] < 620.0 {
            assert!(own.height() <= 100.0, "{own:?}");
        } else {
            assert!(own.height() > 400.0, "{own:?}");
        }
    }
}

/// Choisi puis perdu de vue, l'équipement revient quand ses propriétés s'ouvrent, et reste là quand elles se ferment.
#[test]
fn hors_de_la_vue_l_equipement_revient() {
    for size in [[470.0, 540.0], [620.0, 540.0], [900.0, 700.0], [1280.0, 800.0]] {
        for away in [
            vec2(-3000.0, 0.0),
            vec2(3000.0, 0.0),
            vec2(0.0, -3000.0),
            vec2(0.0, 3000.0),
        ] {
            for by_menu in [false, true] {
                let mut window = sized(size, Sample::Siege);
                let own = id(&window, "SW-Core");
                window.state_mut().session_mut().select(Some(own));
                let session = window.state_mut().session_mut();
                session.pan_by(f64::from(away.x), f64::from(away.y));
                settle(&mut window);
                if by_menu {
                    window.key_press_modifiers(Modifiers::SHIFT, Key::F10);
                    window.run();
                    let session = window.state_mut().session_mut();
                    session.pan_by(f64::from(away.x), f64::from(away.y));
                    window.run();
                    let line = window.get_by_role_and_label(Role::MenuItem, "Propriétés").rect();
                    click(&mut window, line.center(), Modifiers::NONE);
                    window.run();
                    settle(&mut window);
                } else {
                    alt_enter(&mut window);
                }
                let what = format!("{size:?} {away:?} {by_menu}");
                let seen = |window: &Window| {
                    let icon = places(window, "SW-Core").0;
                    let hides = [DRAWER, TITLE_BAR, FOOT, "Outils"];
                    let mut hides = hides.into_iter().filter(|name| is_shown(window, name));
                    let is_bare = hides.all(|name| !area(window, name).intersects(icon));
                    is_bare && window.ctx.content_rect().contains_rect(icon)
                };
                assert!(
                    is_open(&window) && seen(&window),
                    "{what} {:?}",
                    places(&window, "SW-Core").0
                );
                key(&mut window, Key::Escape);
                settle(&mut window);
                assert!(!is_open(&window) && seen(&window), "{what} : fermé");
            }
        }
    }
}

/// En bas, un résultat de recherche arrive au-dessus du tiroir, et celui-ci le montre.
#[test]
fn un_resultat_de_recherche_n_arrive_pas_sous_le_tiroir() {
    for size in [[470.0, 540.0], [900.0, 700.0]] {
        for name in ["SRV-Web", "Tel-201", "FW-2"] {
            let mut window = sized(size, Sample::Siege);
            click_on(&mut window, "SW-Core");
            alt_enter(&mut window);
            seek(&mut window);
            letters(&mut window, name);
            window.run();
            key(&mut window, Key::Enter);
            settle(&mut window);
            assert!(title(&window).contains(name), "{}", title(&window));
            let (icon, text) = places(&window, name);
            let whole = text.map_or(icon, |text| icon.union(text));
            let all = window.ctx.content_rect();
            assert!(
                !whole.intersects(area(&window, DRAWER)) && all.contains_rect(whole),
                "{size:?} {name} {whole:?}"
            );
        }
    }
}

/// Sous 620, la taille de la fenêtre le fait passer de côté en bas et revenir, sans perdre ce qui se tape.
#[test]
fn la_fenetre_change_de_taille_sans_perdre_la_saisie() {
    let mut window = wide();
    address_of(&mut window, "PC-101");
    letters(&mut window, "10.0");
    for (size, text) in [
        ([470.0, 540.0], ".1"),
        ([700.0, 600.0], ".2"),
        ([1280.0, 800.0], ".3"),
    ] {
        window.set_size(egui::Vec2::from(size));
        window.run();
        settle(&mut window);
        letters(&mut window, text);
        assert_eq!(
            focused(&window).as_deref(),
            Some("Adresse de gestion"),
            "{size:?}"
        );
        let (icon, _) = places(&window, "PC-101");
        assert!(!icon.intersects(area(&window, DRAWER)), "{size:?}");
    }
    assert_eq!(address(&window, "PC-101"), "");
    key(&mut window, Key::Enter);
    assert_eq!(address(&window, "PC-101"), "10.0.1.2.3");
}

/// Tiroir en bas, « Tout voir » cadre tout au-dessus de lui.
#[test]
fn tout_voir_cadre_au_dessus_du_tiroir() {
    let mut window = sized([470.0, 540.0], Sample::Siege);
    click_on(&mut window, "SW-Core");
    alt_enter(&mut window);
    // Dans un champ, le raccourci ne vise pas le plan.
    let blank = area(&window, DRAWER).left_bottom() + vec2(5.0, -20.0);
    click(&mut window, blank, Modifiers::NONE);
    window.key_press_modifiers(Modifiers::COMMAND, Key::Num1);
    window.run();
    settle(&mut window);
    let top = area(&window, DRAWER).top();
    for name in ["Internet", "SW-Core", "PC-101", "SRV-Web", "Tel-201"] {
        let place = places(&window, name).0;
        assert!(place.bottom() <= top, "{name} {place:?} {top}");
    }
}

/// Un champ revenu à son texte rend Ctrl+Z au schéma, sans défaire aussi la frappe.
#[test]
fn ctrl_z_d_un_champ_intact_ne_touche_que_le_schema() {
    let mut window = wide();
    show(&mut window, "PC-101");
    unfold_size(&mut window, "Normal");
    window.get_by_role_and_label(Role::RadioButton, "Grand").click();
    window.run();
    tab(&mut window, "Réseau");
    enter(&mut window, "Adresse de gestion");
    letters(&mut window, "7");
    window.run_steps(90);
    key(&mut window, Key::Backspace);
    window.run_steps(90);
    assert!(window.state().session().can_undo());
    undo(&mut window);
    assert!(!window.state().session().can_undo());
    assert_eq!(value(&window, "Adresse de gestion"), "");
}

/// Le menu « Affichage » resté ouvert, le clavier revenu dans un champ : un Ctrl+Z défait la frappe seule, puis le schéma.
#[test]
fn ctrl_z_menu_affichage_ouvert_ne_defait_qu_une_chose() {
    let mut window = wide();
    show(&mut window, "PC-101");
    unfold_size(&mut window, "Normal");
    window.get_by_role_and_label(Role::RadioButton, "Grand").click();
    window.run();
    let large = device(&window, "PC-101");
    let eye = window.get_by_role_and_label(Role::Button, "Affichage").rect();
    click(&mut window, eye.center(), Modifiers::NONE);
    window.run();
    window.get_by_role_and_label(Role::TextInput, "Nom").focus();
    window.run();
    let menu = "Affichage du plan";
    assert!(is_shown(&window, menu));
    window.key_press(Key::End);
    window.run();
    letters(&mut window, "Q");
    assert_eq!(value(&window, "Nom"), "PC-101Q");
    for _ in 0..3 {
        if value(&window, "Nom") == "PC-101" {
            break;
        }
        undo(&mut window);
        assert_eq!(device(&window, "PC-101"), large);
    }
    assert_eq!(value(&window, "Nom"), "PC-101");
    assert!(is_shown(&window, menu));
    // Intact, le champ rend les deux raccourcis au schéma.
    undo(&mut window);
    assert_ne!(device(&window, "PC-101"), large);
    window.key_press_modifiers(Modifiers::COMMAND, Key::Y);
    window.run();
    assert_eq!(device(&window, "PC-101"), large);
}

/// Vrai si le lecteur d'écran dit ce nouveau nom ; celui de l'équipement choisi, le plan le dit aussi.
fn renames(window: &Window, name: &str) -> bool {
    let all = message(window);
    let text = kyf_app::texts::renamed(name).text;
    all.split(" | ").any(|one| one == text)
}

/// Ce que le lecteur d'écran dit d'une saisie s'efface avec le tiroir, sauf ce que sa fermeture vient d'écrire.
#[test]
fn la_phrase_de_la_saisie_s_efface_avec_le_tiroir() {
    let mut window = wide();
    show(&mut window, "PC-101");
    enter(&mut window, "Nom");
    retype(&mut window, "PC-Accueil");
    key(&mut window, Key::Tab);
    assert!(renames(&window, "PC-Accueil"), "{}", message(&window));
    window.state_mut().session_mut().select(None);
    window.run();
    assert!(!is_open(&window));
    assert!(!renames(&window, "PC-Accueil"), "{}", message(&window));
    show(&mut window, "PC-Accueil");
    enter(&mut window, "Nom");
    retype(&mut window, "PC-Entree");
    // Un lecteur d'écran ferme sans quitter le champ.
    window.get_by_label(CLOSE).click_accesskit();
    window.run();
    assert!(!is_open(&window));
    assert!(renames(&window, "PC-Entree"), "{}", message(&window));
}

/// Le nom : Entrée l'écrit et reste, tout choisi ; quitté vide, il reprend l'ancien ; vide avec Entrée, il est refusé et rattrapable.
#[test]
fn le_nom_s_ecrit_et_se_refuse() {
    let mut window = wide();
    show(&mut window, "PC-101");
    enter(&mut window, "Nom");
    retype(&mut window, "PC-Accueil");
    assert_eq!(names_chosen(&window), ["PC-101"]);
    key(&mut window, Key::Enter);
    assert_eq!(names_chosen(&window), ["PC-Accueil"]);
    assert_eq!(focused(&window).as_deref(), Some("Nom"));
    // Dit au lecteur d'écran, sans message sur le plan : le nom s'y voit déjà.
    assert!(message(&window).contains("PC-Accueil"), "{}", message(&window));
    assert!(!is_shown(&window, "Message"));
    // Tout est choisi : ce qui se tape le remplace.
    letters(&mut window, "PC-102bis");
    key(&mut window, Key::Tab);
    assert_eq!(names_chosen(&window), ["PC-102bis"]);
    enter(&mut window, "Nom");
    retype(&mut window, "");
    let elsewhere = area(&window, DRAWER).center_bottom() - vec2(0.0, 20.0);
    click(&mut window, elsewhere, Modifiers::NONE);
    window.run();
    assert_eq!(names_chosen(&window), ["PC-102bis"]);
    assert_eq!(value(&window, "Nom"), "PC-102bis");
    assert!(!message(&window).contains("gardé"), "{}", message(&window));
    enter(&mut window, "Nom");
    retype(&mut window, "");
    key(&mut window, Key::Enter);
    assert!(!said(&window, "Nom").is_empty());
    assert_eq!(names_chosen(&window), ["PC-102bis"]);
    assert_eq!(focused(&window).as_deref(), Some("Nom"));
    letters(&mut window, "PC-103");
    assert!(said(&window, "Nom").is_empty());
    key(&mut window, Key::Enter);
    assert_eq!(names_chosen(&window), ["PC-103"]);
    for name in ["PC-102bis", "PC-Accueil", "PC-101"] {
        undo(&mut window);
        assert_eq!(names_chosen(&window), [name]);
        assert_eq!(value(&window, "Nom"), name);
    }
    assert!(!window.state().session().can_undo());
}

/// Ctrl+Z défait la frappe, puis le schéma quand le champ est intact.
#[test]
fn ctrl_z_defait_la_frappe_puis_le_schema() {
    let mut window = wide();
    address_of(&mut window, "PC-101");
    retype(&mut window, "10.0.20.5");
    key(&mut window, Key::Enter);
    assert_eq!(address(&window, "PC-101"), "10.0.20.5");
    window.key_press(Key::End);
    window.run();
    letters(&mut window, "0");
    assert_eq!(value(&window, "Adresse de gestion"), "10.0.20.50");
    for _ in 0..3 {
        if value(&window, "Adresse de gestion") == "10.0.20.5" {
            break;
        }
        undo(&mut window);
    }
    assert_eq!(value(&window, "Adresse de gestion"), "10.0.20.5");
    assert_eq!(address(&window, "PC-101"), "10.0.20.5");
    undo(&mut window);
    assert_eq!(address(&window, "PC-101"), "");
    assert_eq!(value(&window, "Adresse de gestion"), "");
    assert_eq!(focused(&window).as_deref(), Some("Adresse de gestion"));
}

/// Fonctionnel 1 : l'adresse du port, que montre le plan, est dite tant qu'il n'y a pas d'adresse de gestion.
#[test]
fn sans_adresse_de_gestion_la_phrase_cite_celle_du_port() {
    let note = "Le plan montre 10.0.10.101/24, du port Ethernet.";
    let mut window = wide();
    address_of(&mut window, "PC-101");
    assert_eq!(said(&window, "Adresse de gestion"), note);
    letters(&mut window, "10.0.99.7");
    key(&mut window, Key::Enter);
    assert_eq!(address(&window, "PC-101"), "10.0.99.7");
    assert!(!said(&window, "Adresse de gestion").contains("Le plan montre"));
    retype(&mut window, "");
    key(&mut window, Key::Enter);
    assert!(device(&window, "PC-101").address.is_none());
    assert_eq!(said(&window, "Adresse de gestion"), note);
}

/// Fonctionnel 2 : un doublon se dit après l'écriture, sans rien refuser, et jamais en route. Un clic mène à l'autre.
#[test]
fn une_adresse_deja_ailleurs_se_dit_et_s_ecrit() {
    let mut window = wide();
    show(&mut window, "Borne-Etage1");
    let tabs = window.query_all_by_role(Role::Tab);
    let tabs: Vec<_> = tabs.filter_map(|tab| tab.accesskit_node().label()).collect();
    assert!(tabs.contains(&"Réseau 1".to_owned()), "{tabs:?}");
    tab(&mut window, "Réseau");
    assert!(!said(&window, "Adresse de gestion").contains("Aussi sur"));
    // Entier à côté du tiroir.
    window.key_press_modifiers(Modifiers::COMMAND, Key::Num1);
    window.run();
    address_of(&mut window, "PC-201");
    for letter in "10.0.10.101".chars() {
        letters(&mut window, &letter.to_string());
        window.run();
        assert!(!said(&window, "Adresse de gestion").contains("Aussi sur"));
        assert!(window.query_by_label_contains("Aussi sur").is_none());
    }
    key(&mut window, Key::Enter);
    assert_eq!(address(&window, "PC-201"), "10.0.10.101", "{}", message(&window));
    assert!(said(&window, "Adresse de gestion").contains("Aussi sur PC-101."));
    // L'avis ne parle pas de ce qui se tape. Échap reprend l'ancien texte, et son avis.
    letters(&mut window, "10.0.10.9");
    assert!(!said(&window, "Adresse de gestion").contains("Aussi sur"));
    key(&mut window, Key::Escape);
    assert!(said(&window, "Adresse de gestion").contains("Aussi sur PC-101."));
    window
        .get_by_role_and_label(Role::Link, "Aussi sur PC-101.")
        .click();
    calm(&mut window);
    assert_eq!(names_chosen(&window), ["PC-101"]);
    assert!(title(&window).contains("PC-101"));
    assert!(window.query_by_label("Adresse de gestion").is_some());
}

/// Fonctionnel 6 : « Retirer » garde d'abord l'adresse tapée. Deux pas rendent l'équipement avec elle, puis l'ancienne.
#[test]
fn retirer_garde_d_abord_la_saisie() {
    let mut window = wide();
    address_of(&mut window, "PC-101");
    letters(&mut window, "10.0.10.77");
    window.get_by_label("Actions sur l'équipement").click();
    window.run();
    window.get_by_role_and_label(Role::MenuItem, "Retirer").click();
    window.run();
    settle(&mut window);
    assert!(!is_open(&window));
    let devices = window.state().session().document().devices();
    assert!(devices.iter().all(|device| device.name != "PC-101"));
    undo(&mut window);
    assert_eq!(address(&window, "PC-101"), "10.0.10.77");
    undo(&mut window);
    assert_eq!(address(&window, "PC-101"), "");
    assert!(!window.state().session().can_undo());
}

/// Chercher, ou fermer la fenêtre, garde d'abord la saisie.
#[test]
fn chercher_ou_quitter_garde_la_saisie() {
    for quits in [false, true] {
        let mut window = wide();
        address_of(&mut window, "PC-101");
        letters(&mut window, "10.0.10.88");
        if quits {
            ask_to_close(&mut window);
        } else {
            seek(&mut window);
        }
        assert_eq!(address(&window, "PC-101"), "10.0.10.88", "{quits}");
    }
}

/// En bas, il monte ; animations réduites, il est en place à la première image.
#[test]
fn en_bas_il_monte_sauf_animations_reduites() {
    for moves in [false, true] {
        let mut window = sized([470.0, 540.0], Sample::Siege);
        if moves {
            animate(&mut window);
        }
        click_on(&mut window, "SW-Core");
        window.key_press_modifiers(Modifiers::ALT, Key::Enter);
        for _ in 0..8 {
            window.step();
            if is_open(&window) {
                break;
            }
        }
        let name = |window: &Window| window.get_by_label(CLOSE).rect().top();
        let first = name(&window);
        settle(&mut window);
        let last = name(&window);
        assert_eq!(first > last + 50.0, moves, "{first} puis {last}");
    }
}

/// Deux onglets du même modèle ont les mêmes identifiants : ce qui se tape dans l'un n'arrive pas dans l'autre.
#[test]
fn une_saisie_ne_passe_pas_a_l_autre_onglet() {
    let mut window = sized([1280.0, 800.0], Sample::Empty);
    start_model(&mut window, Sample::Siege);
    start_model(&mut window, Sample::Siege);
    settle(&mut window);
    let other = window.state().session().document().clone();
    let twin = id(&window, "PC-101");
    window.state_mut().session_mut().select(Some(twin.clone()));
    window.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Tab);
    window.run();
    settle(&mut window);
    assert_eq!(id(&window, "PC-101"), twin);
    address_of(&mut window, "PC-101");
    letters(&mut window, "10.0.10.66");
    window.key_press_modifiers(Modifiers::COMMAND, Key::Tab);
    window.run();
    settle(&mut window);
    assert_eq!(*window.state().session().document(), other);
    assert_eq!(names_chosen(&window), ["PC-101"]);
    assert!(is_open(&window));
    assert_eq!(value(&window, "Adresse de gestion"), "");
    letters(&mut window, "1");
    window.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Tab);
    window.run();
    settle(&mut window);
    assert_eq!(address(&window, "PC-101"), "10.0.10.66");
    // Ce que dit le lecteur d'écran ne passe pas non plus à l'autre schéma.
    tab(&mut window, "Général");
    enter(&mut window, "Nom");
    retype(&mut window, "PC-Accueil");
    key(&mut window, Key::Tab);
    assert!(message(&window).contains("PC-Accueil"));
    window.key_press_modifiers(Modifiers::COMMAND, Key::Tab);
    window.run();
    settle(&mut window);
    assert!(!message(&window).contains("PC-Accueil"), "{}", message(&window));
    // Même si rien n'y était plus choisi.
    window.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Tab);
    window.run();
    enter(&mut window, "Nom");
    retype(&mut window, "PC-Salle");
    window.get_by_label(CLOSE).click_accesskit();
    window.run();
    assert!(renames(&window, "PC-Salle"), "{}", message(&window));
    window.state_mut().session_mut().select(None);
    window.run();
    window.key_press_modifiers(Modifiers::COMMAND, Key::Tab);
    window.run();
    settle(&mut window);
    assert!(!renames(&window, "PC-Salle"), "{}", message(&window));
}

/// Une touche, un clic et du texte arrivés à la même image ne perdent rien.
#[test]
fn une_image_lente_ne_perd_pas_la_saisie() {
    let mut window = wide();
    address_of(&mut window, "PC-101");
    let place = at(&window, "SW-Core");
    let mut events: Vec<_> = "10.0.1.9"
        .chars()
        .map(|letter| Event::Text(letter.to_string()))
        .collect();
    events.push(Event::PointerMoved(place));
    events.push(button(PointerButton::Primary, place, true));
    window.input_mut().events.append(&mut events);
    window.step();
    window.event(button(PointerButton::Primary, place, false));
    calm(&mut window);
    assert_eq!(address(&window, "PC-101"), "10.0.1.9");
    assert_eq!(names_chosen(&window), ["SW-Core"]);
    enter(&mut window, "Adresse de gestion");
    retype(&mut window, "");
    let mut events: Vec<_> = "10.0.0.2"
        .chars()
        .map(|letter| Event::Text(letter.to_string()))
        .collect();
    events.push(Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    window.input_mut().events.append(&mut events);
    window.step();
    window.run();
    assert_eq!(address(&window, "SW-Core"), "10.0.0.2");
}

/// Un nom venu d'un fichier perd ses signes cachés à l'écran, jamais dans le schéma.
#[test]
fn un_nom_aux_signes_caches_se_montre_sans_eux() {
    let mut window = wide();
    let document = window.state().session().document();
    let mut devices = document.devices().to_vec();
    let raw = "PC\u{202e}-101\u{200b}";
    devices.retain(|device| ["PC-101", "PC-201"].contains(&device.name.as_str()));
    raw.clone_into(&mut devices[0].name);
    let document = Document::new("Noms", devices, Vec::new()).unwrap();
    *window.state_mut().session_mut() = Session::new(document);
    settle(&mut window);
    let all: Vec<_> = window
        .state()
        .session()
        .document()
        .devices()
        .iter()
        .map(|device| device.id.clone())
        .collect();
    window.state_mut().session_mut().select(Some(all[0].clone()));
    alt_enter(&mut window);
    assert!(title(&window).starts_with("PC-101, "), "{:?}", title(&window));
    window.state_mut().session_mut().select_only(all);
    window.run();
    assert!(title(&window).contains("PC-101, PC-201"), "{:?}", title(&window));
    assert_eq!(window.state().session().document().devices()[0].name, raw);
}

/// Un texte collé perd ses lignes et ses signes cachés ; trop long, il est coupé et c'est dit.
#[test]
fn un_texte_colle_est_nettoye_et_borne() {
    let mut window = wide();
    show(&mut window, "PC-101");
    enter(&mut window, "Nom");
    window.key_press_modifiers(Modifiers::COMMAND, Key::A);
    window.run();
    window.event(Event::Paste("PC\u{202e}-\nA".to_owned()));
    window.run();
    assert_eq!(value(&window, "Nom"), "PC- A");
    window.key_press_modifiers(Modifiers::COMMAND, Key::A);
    window.run();
    window.event(Event::Paste("x".repeat(5000)));
    window.run();
    let most = value(&window, "Nom").chars().count();
    assert!(most < 200, "{most}");
    assert!(
        said(&window, "Nom").contains("caractères au plus"),
        "{}",
        said(&window, "Nom")
    );
    key(&mut window, Key::Enter);
    assert_eq!(names_chosen(&window), ["x".repeat(most)]);
}

/// La taille se choisit d'un clic ou aux flèches, et le verrou se pose depuis « ··· ». Chacun s'annule d'un pas.
#[test]
fn la_taille_et_le_verrou_s_annulent_d_un_pas() {
    let mut window = wide();
    show(&mut window, "SW-Core");
    let before = window.state().session().document().clone();
    // Repliée, elle dit la taille ; dépliée, elle le reste d'un équipement à l'autre.
    assert!(
        window
            .query_by_role_and_label(Role::RadioButton, "Grand")
            .is_none()
    );
    unfold_size(&mut window, "Normal");
    window.get_by_role_and_label(Role::RadioButton, "Grand").click();
    window.run();
    settle(&mut window);
    let chosen = |window: &Window, name: &str| {
        let part = window.get_by_role_and_label(Role::RadioButton, name);
        part.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)
    };
    assert!(chosen(&window, "Grand"));
    assert_ne!(*window.state().session().document(), before);
    undo(&mut window);
    assert_eq!(*window.state().session().document(), before);
    enter(&mut window, "Nom");
    for own in [
        "Description",
        "Statut : En service",
        "Criticité : Non précisée",
        "Ajouter un câble",
    ] {
        key(&mut window, Key::Tab);
        assert_eq!(focused(&window).as_deref(), Some(own));
    }
    // Une ligne et son nom pour les câbles, « Ajouter » pour les relations, puis la taille.
    for _ in 0..4 {
        key(&mut window, Key::Tab);
    }
    assert_eq!(focused(&window).as_deref(), Some("Taille sur le plan : Normal"));
    key(&mut window, Key::Tab);
    assert_eq!(focused(&window).as_deref(), Some("Normal"));
    key(&mut window, Key::ArrowRight);
    assert_eq!(focused(&window).as_deref(), Some("Grand"));
    assert!(chosen(&window, "Grand"));
    undo(&mut window);
    window.get_by_label("Actions sur l'équipement").click();
    window.run();
    window.get_by_label("Verrouiller sa place").click();
    window.run();
    assert!(device(&window, "SW-Core").locked);
    assert!(title(&window).contains("verrouillé"));
    undo(&mut window);
    assert_eq!(*window.state().session().document(), before);
}

/// Au clavier : Alt+Entrée va et vient sans fermer, les flèches changent d'onglet sans s'arrêter sur ceux à venir.
#[test]
fn le_clavier_suffit() {
    let mut window = wide();
    key(&mut window, Key::Tab);
    key(&mut window, Key::Enter);
    let first = names_chosen(&window).concat();
    alt_enter(&mut window);
    assert_eq!(focused(&window).as_deref(), Some("Nom"));
    alt_enter(&mut window);
    assert!(is_open(&window));
    assert!(
        focused(&window).unwrap().contains(&first),
        "{:?}",
        focused(&window)
    );
    alt_enter(&mut window);
    assert_eq!(focused(&window).as_deref(), Some("Nom"));
    window.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
    window.run();
    assert_eq!(focused(&window).as_deref(), Some("Général"));
    key(&mut window, Key::ArrowRight);
    assert!(focused(&window).unwrap().starts_with("Ports"));
    // Internet n'a pas de prise : sa liste vient sans façade.
    assert!(window.query_by_label("Ajouter un port").is_some());
    assert!(window.query_by_label("Façade").is_none());
    key(&mut window, Key::ArrowRight);
    assert!(focused(&window).unwrap().starts_with("Réseau"));
    assert!(window.query_by_label("Adresse de gestion").is_some());
    key(&mut window, Key::ArrowRight);
    assert_eq!(focused(&window).as_deref(), Some("Inventaire"));
    assert!(window.query_by_label("Numéro de série").is_some());
    key(&mut window, Key::ArrowRight);
    assert_eq!(focused(&window).as_deref(), Some("Inventaire"));
    for _ in 0..3 {
        key(&mut window, Key::ArrowLeft);
    }
    assert_eq!(focused(&window).as_deref(), Some("Général"));
    unfold_size(&mut window, "Normal");
    window
        .get_by_role_and_label(Role::Button, "Criticité : Non précisée")
        .focus();
    window.run();
    // « Ajouter » un câble, le câble et son nom, « Ajouter » une relation, le titre de la taille, puis elle.
    for _ in 0..6 {
        key(&mut window, Key::Tab);
    }
    assert!(
        window
            .query_all_by_role(Role::RadioButton)
            .any(|part| part.accesskit_node().is_focused())
    );
    // Un seul arrêt pour le choix court, puis la suite.
    key(&mut window, Key::Tab);
    assert!(
        !window
            .query_all_by_role(Role::RadioButton)
            .any(|part| part.accesskit_node().is_focused())
    );
}

/// Ce que lit un lecteur d'écran.
#[test]
fn le_lecteur_d_ecran_a_tout_ce_qui_se_voit() {
    let mut window = wide();
    show(&mut window, "SW-Core");
    // Le plan dit ce qui est choisi ; le tiroir n'y ajoute rien.
    assert!(!message(&window).contains("Propriétés"), "{}", message(&window));
    assert!(window.query_by_label("Propriétés de SW-Core").is_some());
    let tabs = window.get_by_role_and_label(Role::TabList, "Propriétés").rect();
    assert!(tabs.width() > 300.0);
    assert_eq!(window.query_all_by_label_contains("Configuration").count(), 0);
    let own = window.get_by_role_and_label(Role::Tab, "Général");
    assert_eq!(own.accesskit_node().is_selected(), Some(true));
    assert!(
        window
            .query_by_role_and_label(Role::TabPanel, "Général")
            .is_some()
    );
    unfold_size(&mut window, "Normal");
    assert!(
        window
            .query_by_role_and_label(Role::RadioGroup, "Taille sur le plan")
            .is_some()
    );
}

/// « Propriétés » est dans la petite barre tant que le tiroir est fermé, et au clic droit.
#[test]
fn proprietes_s_ouvre_de_la_petite_barre_et_du_clic_droit() {
    for size in [[620.0, 700.0], [1280.0, 800.0]] {
        let mut window = sized(size, Sample::Siege);
        let core = id(&window, "SW-Core");
        window.state_mut().session_mut().select(Some(core));
        // De près, la petite barre ne cache rien.
        window.key_press_modifiers(Modifiers::COMMAND, Key::Num0);
        window.run();
        let middle = window.ctx.content_rect().center();
        put(&mut window, "SW-Core", middle);
        let bar = area(&window, SMALL);
        window.get_by_role_and_label(Role::Button, DRAWER).click();
        window.run();
        settle(&mut window);
        assert!(is_open(&window));
        assert_ne!(focused(&window).as_deref(), Some("Nom"));
        assert!(window.query_by_role_and_label(Role::Button, DRAWER).is_none());
        if is_shown(&window, SMALL) {
            let now = area(&window, SMALL);
            assert!(now.width() < bar.width() - 50.0, "{bar:?} {now:?}");
            assert!(!now.intersects(area(&window, DRAWER)));
        }
        assert_bare(&window);
        window.get_by_label(CLOSE).click();
        window.run();
        settle(&mut window);
        let core = at(&window, "SW-Core");
        window.event(Event::PointerMoved(core));
        for pressed in [true, false] {
            window.event(button(PointerButton::Secondary, core, pressed));
            window.step();
        }
        window.run();
        let mut lines = window.query_all_by_role(Role::MenuItem);
        let line = lines.find(|line| {
            line.accesskit_node()
                .label()
                .unwrap_or_default()
                .starts_with(DRAWER)
        });
        line.unwrap().click();
        drop(lines);
        window.run();
        assert!(is_open(&window), "{size:?}");
    }
}

/// Le clic droit et Alt+Entrée l'offrent à toutes les tailles.
#[test]
fn proprietes_est_au_clic_droit_a_toutes_les_tailles() {
    for size in [
        [470.0, 540.0],
        [620.0, 540.0],
        [811.0, 600.0],
        [900.0, 700.0],
        [3440.0, 1440.0],
    ] {
        let mut window = sized(size, Sample::Siege);
        let core = at(&window, "SW-Core");
        window.event(Event::PointerMoved(core));
        for pressed in [true, false] {
            window.event(button(PointerButton::Secondary, core, pressed));
            window.step();
        }
        window.run();
        let mut lines = window.query_all_by_role(Role::MenuItem);
        let line = lines.find(|line| {
            let label = line.accesskit_node().label().unwrap_or_default();
            label.starts_with(DRAWER)
        });
        line.unwrap().click();
        drop(lines);
        window.run();
        assert!(is_open(&window), "{size:?}");
    }
}

/// La petite barre, s'il y en a une, ne cache ni équipement, ni nom, ni adresse.
#[track_caller]
fn assert_bare(window: &Window) {
    if !is_shown(window, SMALL) {
        return;
    }
    let bar = area(window, SMALL);
    for device in window.state().session().document().devices() {
        let (icon, text) = places(window, &device.name);
        assert!(!bar.intersects(icon), "{} {icon:?} {bar:?}", device.name);
        assert!(
            !text.is_some_and(|text| bar.intersects(text)),
            "{} {text:?} {bar:?}",
            device.name
        );
    }
}

/// Tiroir ouvert, la petite barre ne cache rien : elle se réduit au dessin de « Connecter », ou s'en va.
#[test]
fn tiroir_ouvert_la_petite_barre_ne_cache_rien() {
    let (mut whole, mut sign) = (0, 0);
    for size in [
        [620.0, 540.0],
        [813.0, 600.0],
        [900.0, 700.0],
        [1280.0, 800.0],
        [3440.0, 1440.0],
    ] {
        for name in ["SW-Core", "SW-Etage1", "PC-101", "PC-201", "FW-2", "Internet"] {
            let mut window = sized(size, Sample::Siege);
            let own = id(&window, name);
            window.state_mut().session_mut().select(Some(own));
            alt_enter(&mut window);
            assert_bare(&window);
            if !is_shown(&window, SMALL) {
                continue;
            }
            let bar = area(&window, SMALL);
            if bar.width() > 100.0 {
                whole += 1;
                continue;
            }
            sign += 1;
            click(&mut window, bar.center(), Modifiers::NONE);
            window.run();
            assert!(
                window
                    .state()
                    .session()
                    .document()
                    .device(&id(&window, name))
                    .is_some()
            );
            assert!(!is_open(&window), "{size:?} {name} : un câble part de lui");
        }
    }
    assert!(whole > 0 && sign > 0, "{whole} {sign}");
}

/// Verrouillé : le type se lit en entier, et le cadenas le dit en haut, à gauche des boutons.
#[test]
fn verrouille_ne_coupe_pas_le_type() {
    for name in ["SW-Etage1", "PC-101"] {
        let mut window = wide();
        show(&mut window, name);
        window.get_by_label("Actions sur l'équipement").click();
        window.run();
        window.get_by_label("Verrouiller sa place").click();
        window.run();
        settle(&mut window);
        assert!(title(&window).ends_with(", verrouillé"), "{}", title(&window));
        let kind = title(&window).split(", ").nth(1).unwrap().to_owned();
        let drawn: Vec<String> = window
            .output()
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect();
        assert!(drawn.contains(&kind), "{kind} {drawn:?}");
        // Au survol du cadenas, son mot.
        let more = window.get_by_label("Actions sur l'équipement").rect();
        window.event(Event::PointerMoved(more.center() - vec2(28.0, 0.0)));
        window.run_steps(60);
        let drawn = window.output().shapes.iter().any(
            |shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == "Verrouillé"),
        );
        assert!(drawn, "{name}");
    }
}

/// Étroit, le tiroir s'efface tant que le catalogue est ouvert ou qu'une tuile est en main, et revient.
#[test]
fn etroit_le_tiroir_laisse_la_place_au_catalogue() {
    for size in [[470.0, 700.0], [700.0, 700.0]] {
        let mut window = sized(size, Sample::Siege);
        click_on(&mut window, "SW-Core");
        alt_enter(&mut window);
        alt_enter(&mut window);
        typed(&window, "a");
        window.run();
        assert!(is_shown(&window, "Catalogue") && !is_open(&window), "{size:?}");
        key(&mut window, Key::Escape);
        assert!(!is_shown(&window, "Catalogue") && is_open(&window), "{size:?}");
    }
}

/// Tous les onglets tiennent sans être coupés, même avec un nombre à trois chiffres et la police la plus large.
#[test]
fn les_onglets_tiennent_avec_cent_vingt_huit_ports() {
    let mut window = wide();
    many(&mut window);
    let drawer = area(&window, DRAWER);
    let tabs: Vec<_> = window.query_all_by_role(Role::Tab).collect();
    let tabs: Vec<_> = tabs
        .iter()
        .filter(|tab| drawer.contains(tab.rect().center()))
        .collect();
    assert_eq!(tabs.len(), 4);
    let mut left = drawer.left();
    for tab in tabs {
        let place = tab.rect();
        assert!(
            place.left() >= left - 0.1 && place.right() <= drawer.right(),
            "{place:?} {drawer:?}"
        );
        left = place.right();
    }
}

/// Un équipement de cent vingt-huit ports, tiroir ouvert.
pub(crate) fn many(window: &mut Window) {
    let core = device(window, "SW-Core");
    let mut own = core.clone();
    let port = core.interfaces[0].clone();
    own.interfaces = (0..128)
        .map(|rank| {
            let mut port = port.clone();
            (port.id, port.name) = (ObjectId::new(format!("p{rank}")), format!("1/{rank}"));
            port
        })
        .collect();
    own.id = ObjectId::new("seul");
    let document = Document::new("Beaucoup de ports", vec![own], Vec::new()).unwrap();
    *window.state_mut().session_mut() = Session::new(document);
    settle(window);
    let only = id(window, "SW-Core");
    window.state_mut().session_mut().select(Some(only));
    alt_enter(window);
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::path::PathBuf;
    use std::sync::PoisonError;

    /// Choisit cet équipement et ouvre son tiroir, sans y laisser le clavier.
    fn open_on(window: &mut Window, name: &str) {
        let own = id(window, name);
        window.state_mut().session_mut().select(Some(own));
        alt_enter(window);
        alt_enter(window);
        settle(window);
    }

    fn network(window: &mut Window, name: &str) {
        open_on(window, name);
        tab(window, "Réseau");
        settle(window);
    }

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_le_tiroir() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        type Act = fn(&mut Window);
        let scenes: [(&str, Act); 14] = [
            ("1-general", |window| open_on(window, "SW-Core")),
            ("2-reseau", |window| network(window, "SW-Core")),
            ("3-port", |window| network(window, "PC-101")),
            ("4-doublon", |window| {
                network(window, "PC-201");
                enter(window, "Adresse de gestion");
                letters(window, "10.0.10.101");
                key(window, Key::Enter);
            }),
            ("5-refuse", |window| {
                open_on(window, "SW-Core");
                enter(window, "Nom");
                retype(window, "");
                key(window, Key::Enter);
            }),
            ("6-nom-long", |window| {
                open_on(window, "SW-Core");
                enter(window, "Nom");
                retype(window, &"Commutateur de la salle des serveurs ".repeat(4)[..120]);
                key(window, Key::Enter);
            }),
            ("7-plusieurs", |window| {
                open_on(window, "SW-Core");
                let all = ["PC-101", "PC-201", "SW-Core"].map(|name| id(window, name));
                window.state_mut().session_mut().select_only(all);
            }),
            ("8-menu", |window| {
                open_on(window, "SW-Core");
                window.get_by_label("Actions sur l'équipement").click();
            }),
            ("9-verrouille", |window| {
                open_on(window, "SW-Etage1");
                window.get_by_label("Actions sur l'équipement").click();
                window.run();
                window.get_by_label("Verrouiller sa place").click();
            }),
            ("a-clavier", |window| {
                let own = id(window, "SW-Core");
                window.state_mut().session_mut().select(Some(own));
                alt_enter(window);
                window.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
                window.run();
            }),
            ("b-ports", |window| {
                open_on(window, "SW-Core");
                typed(window, "c");
                window.run();
                key(window, Key::Enter);
            }),
            ("c-petite-barre", |window| {
                window.state_mut().refuse_properties();
                let core = id(window, "SW-Core");
                window.state_mut().session_mut().select(Some(core));
                window.key_press_modifiers(Modifiers::COMMAND, Key::Num0);
                window.run();
                let middle = window.ctx.content_rect().center();
                put(window, "SW-Core", middle);
            }),
            ("d-catalogue", |window| {
                let core = id(window, "SW-Core");
                window.state_mut().session_mut().select(Some(core));
                alt_enter(window);
                key(window, Key::Escape);
                alt_enter(window);
                let blank = area(window, DRAWER).center_bottom() - vec2(0.0, 20.0);
                click(window, blank, Modifiers::NONE);
                typed(window, "a");
            }),
            ("e-cent-ports", many),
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
                [811.0, 600.0],
                [813.0, 600.0],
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
