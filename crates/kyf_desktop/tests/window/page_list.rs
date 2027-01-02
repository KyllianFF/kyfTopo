//! La liste des pages, leurs actions, et « Montrer aussi sur… » (planche 2K).

use super::add::message;
use super::modify::{at, click, drag, focused, names_chosen, release, written};
use super::ports::{id, key};
use super::*;
use kyf_app::model::ObjectId;
use kyf_app::{Command, PageCommand};

const SIZES: [[f32; 2]; 4] = [[470.0, 540.0], [900.0, 700.0], [1280.0, 800.0], [3440.0, 1440.0]];
const LIST: &str = "Pages";
const MENU: &str = "Actions de la page";

/// Le siège en quatre pages : le cœur, puis la salle et les deux étages. On regarde la première.
pub(crate) fn four(builder: HarnessBuilder<App>) -> Window {
    let mut window = build(builder, Sample::Siege);
    let parts: [(&str, &[&str]); 3] = [
        ("Salle serveurs", &["SW-Serveurs", "SRV-Web", "SRV-Fichiers"]),
        ("Étage 1", &["SW-Etage1", "PC-101", "Borne-Etage1"]),
        ("Étage 2", &["SW-Etage2", "PC-201", "Tel-201"]),
    ];
    let session = window.state_mut().session_mut();
    let named = |session: &kyf_app::session::Session, names: &[&str]| {
        let devices = session.document().devices().iter();
        let own = devices.filter(|device| names.contains(&&*device.name));
        own.map(|device| device.id.clone()).collect::<Vec<ObjectId>>()
    };
    let play = |session: &mut kyf_app::session::Session, command| {
        session.play(&Command::Pages(command)).unwrap().unwrap();
    };
    for (rank, (name, devices)) in parts.into_iter().enumerate() {
        let (page, name) = (rank + 1, name.to_owned());
        play(session, PageCommand::Add { after: rank });
        play(session, PageCommand::Rename { page, name });
        let objects = named(session, devices);
        let (from, on) = (0, Some(page));
        play(session, PageCommand::Show { objects, from, on });
        assert!(session.go_to_page(0));
        let objects = named(session, &devices[1..]);
        session.play(&Command::Delete { objects }).unwrap().unwrap();
    }
    let name = "Vue d'ensemble".to_owned();
    play(session, PageCommand::Rename { page: 0, name });
    settle(&mut window);
    window.key_press_modifiers(Modifiers::COMMAND, Key::Num1);
    settle(&mut window);
    window
}

fn pages(window: &Window) -> Vec<String> {
    let document = window.state().session().document();
    let count = 0..document.page_count();
    count.map(|page| kyf_app::page_name(document, page)).collect()
}

fn page(window: &Window) -> usize {
    window.state().session().page()
}

/// Les onglets des pages, dans le pied : ce qu'ils disent, si c'est la page que l'on regarde, et leur place.
pub(crate) fn page_tabs(window: &Window) -> Vec<(String, bool, egui::Rect)> {
    let foot = area(window, FOOT);
    let all = window.query_all_by_role(Role::Tab);
    let all = all.filter(|node| foot.contains_rect(node.rect()));
    all.map(|node| {
        let own = node.accesskit_node();
        (
            own.label().unwrap_or_default(),
            own.is_selected() == Some(true),
            node.rect(),
        )
    })
    .collect()
}

/// L'onglet de la page que l'on regarde : il ouvre la liste.
fn pages_button(window: &Window) -> egui::Rect {
    let mut all = page_tabs(window).into_iter();
    all.find(|(_, is_here, _)| *is_here).unwrap().2
}

pub(crate) fn open_list(window: &mut Window) {
    let place = pages_button(window).center();
    click(window, place, Modifiers::NONE);
    window.run();
    assert!(is_shown(window, LIST));
}

/// Les lignes de la liste : ce qu'elles disent, et leur place.
fn rows(window: &Window) -> Vec<(String, egui::Rect)> {
    let place = area(window, LIST);
    let all = window.query_all_by_role(Role::ListBoxOption);
    // Ce qui a défilé plus loin n'a pas de place.
    let all = all.filter(|node| node.accesskit_node().data().bounds().is_some());
    let own = all.filter(|node| place.intersects(node.rect()));
    own.map(|node| (node.accesskit_node().label().unwrap_or_default(), node.rect()))
        .collect()
}

pub(crate) fn row(window: &Window, name: &str) -> egui::Rect {
    let rows = rows(window);
    let own = rows.iter().find(|(label, _)| label.starts_with(name));
    assert!(own.is_some(), "{name} n'est pas dans {rows:?}");
    own.unwrap().1
}

fn right_click(window: &mut Window, at: egui::Pos2) {
    // Le plan de ce qui vient de changer se calcule à part.
    settle(window);
    window.event(Event::PointerMoved(at));
    window.event(button(PointerButton::Secondary, at, true));
    window.step();
    window.event(button(PointerButton::Secondary, at, false));
    window.run();
}

/// Presse cette ligne d'un menu.
fn pick(window: &mut Window, name: &str) {
    let place = line(window, name);
    let all = window.query_all_by_role(Role::MenuItem);
    let all: Vec<_> = all.filter_map(|node| node.accesskit_node().label()).collect();
    assert!(place.is_some(), "{name} n'est pas dans le menu : {all:?}");
    let place = place.unwrap().1;
    click(window, place.center(), Modifiers::NONE);
    window.run();
}

/// Cette ligne d'un menu : si elle répond, et sa place.
fn line(window: &Window, name: &str) -> Option<(bool, egui::Rect)> {
    let mut all = window.query_all_by_role(Role::MenuItem);
    let own = all.find(|node| {
        let label = node.accesskit_node().label().unwrap_or_default();
        label == name || label.starts_with(&format!("{name}, "))
    })?;
    Some((!own.accesskit_node().is_disabled(), own.rect()))
}

fn with(window: &mut Window, held: Modifiers, pressed: Key) {
    window.key_press_modifiers(held, pressed);
    window.run();
}

fn light(size: [f32; 2]) -> HarnessBuilder<App> {
    builder(Theme::Light, size, 1.0)
}

#[test]
fn la_liste_montre_chaque_page_et_un_clic_y_mene() {
    let mut window = four(light([1280.0, 800.0]));
    assert_eq!(
        pages(&window),
        ["Vue d'ensemble", "Salle serveurs", "Étage 1", "Étage 2"]
    );
    open_list(&mut window);
    let said: Vec<String> = rows(&window).into_iter().map(|(label, _)| label).collect();
    let core = said[0].clone();
    assert!(core.starts_with("Vue d'ensemble, "), "{core}");
    assert_eq!(
        said[1..],
        [
            "Salle serveurs, 3 équipements",
            "Étage 1, 3 équipements",
            "Étage 2, 3 équipements"
        ]
    );
    let changes = window.state().session().version();
    let place = row(&window, "Étage 1").center();
    click(&mut window, place, Modifiers::NONE);
    window.run();
    assert_eq!(page(&window), 2);
    assert!(!is_shown(&window, LIST), "elle se ferme");
    assert_eq!(window.state().session().version(), changes, "ce n'est pas un pas");
    assert!(
        message(&window).contains("Page 3 sur 4 : Étage 1."),
        "{}",
        message(&window)
    );
    // Le même bouton l'ouvre, puis la ferme ; un clic ailleurs aussi.
    open_list(&mut window);
    let place = pages_button(&window).center();
    click(&mut window, place, Modifiers::NONE);
    window.run();
    assert!(!is_shown(&window, LIST));
    open_list(&mut window);
    click(&mut window, egui::pos2(900.0, 600.0), Modifiers::NONE);
    window.run();
    assert!(!is_shown(&window, LIST));
}

#[test]
fn ctrl_page_change_de_page_sans_ouvrir_la_liste() {
    let mut window = four(light([1280.0, 800.0]));
    for (pressed, expected) in [
        (Key::PageDown, 1),
        (Key::PageDown, 2),
        (Key::PageUp, 1),
        (Key::PageUp, 0),
        (Key::PageUp, 0),
    ] {
        with(&mut window, Modifiers::COMMAND, pressed);
        assert_eq!(page(&window), expected);
    }
    assert!(!is_shown(&window, LIST));
    // Un câble en main est reposé ; au bout, il le reste.
    key(&mut window, Key::C);
    typed(&window, "c");
    window.run();
    assert!(window.state().tools().cable().is_some());
    with(&mut window, Modifiers::COMMAND, Key::PageUp);
    assert!(window.state().tools().cable().is_some(), "aucune page avant");
    with(&mut window, Modifiers::COMMAND, Key::PageDown);
    assert!(window.state().tools().cable().is_none());
}

#[test]
fn la_liste_se_suit_au_clavier() {
    let mut window = four(light([1280.0, 800.0]));
    open_list(&mut window);
    key(&mut window, Key::ArrowDown);
    key(&mut window, Key::ArrowDown);
    assert!(focused(&window).unwrap().starts_with("Étage 1"));
    with(&mut window, Modifiers::ALT, Key::ArrowUp);
    assert_eq!(
        pages(&window),
        ["Vue d'ensemble", "Étage 1", "Salle serveurs", "Étage 2"]
    );
    assert!(
        focused(&window).unwrap().starts_with("Étage 1"),
        "le clavier la suit"
    );
    with(&mut window, Modifiers::ALT, Key::ArrowDown);
    assert_eq!(pages(&window)[2], "Étage 1");
    // « Nouvelle page » a son bouton dans le pied : la dernière ligne est une page.
    key(&mut window, Key::End);
    key(&mut window, Key::ArrowDown);
    assert!(focused(&window).unwrap().starts_with("Étage 2, 3"));
    // Les flèches n'ont rien déplacé sur le plan, et rien n'est parti.
    assert_eq!(page(&window), 0);
    key(&mut window, Key::Enter);
    assert_eq!(page(&window), 3);
    assert!(!is_shown(&window, LIST));
    assert_eq!(focused(&window).as_deref(), Some("Étage 2, page 4 sur 4"));
    key(&mut window, Key::Enter);
    assert!(is_shown(&window, LIST), "Entrée la rouvre");
    key(&mut window, Key::Escape);
    assert!(!is_shown(&window, LIST));
    assert_eq!(focused(&window).as_deref(), Some("Étage 2, page 4 sur 4"));
    // Le pied n'a pas la place de son bouton : « Nouvelle page » est en bas de la liste, et l'on en remonte.
    let mut window = four(light([470.0, 540.0]));
    open_list(&mut window);
    key(&mut window, Key::End);
    key(&mut window, Key::ArrowDown);
    assert_eq!(focused(&window).as_deref(), Some("Nouvelle page"));
    key(&mut window, Key::ArrowUp);
    assert!(focused(&window).unwrap().starts_with("Étage 2"));
}

#[test]
fn une_page_neuve_se_nomme_aussitot_en_deux_pas() {
    for size in SIZES {
        let mut window = four(light(size));
        with(&mut window, Modifiers::COMMAND, Key::PageDown);
        // Par le bouton du pied, ou par la liste s'il n'y est pas.
        if window.query_by_label("Nouvelle page").is_none() {
            open_list(&mut window);
            pick(&mut window, "Nouvelle page");
        } else {
            let place = window.get_by_label("Nouvelle page").rect();
            assert!(area(&window, FOOT).contains_rect(place), "{size:?}");
            click(&mut window, place.center(), Modifiers::NONE);
            window.run();
        }
        assert_eq!(page(&window), 2, "juste après celle que l'on regarde");
        assert_eq!(pages(&window)[2], "Page 5");
        assert_eq!(focused(&window).as_deref(), Some("Nom de la page"), "{size:?}");
        typed(&window, "Accueil");
        window.run();
        key(&mut window, Key::Enter);
        assert_eq!(pages(&window)[2], "Accueil");
        assert!(is_shown(&window, LIST) && focused(&window).unwrap().starts_with("Accueil"));
        key(&mut window, Key::Escape);
        with(&mut window, Modifiers::COMMAND, Key::Z);
        assert_eq!(pages(&window)[2], "Page 5");
        with(&mut window, Modifiers::COMMAND, Key::Z);
        assert_eq!(pages(&window).len(), 4);
    }
}

#[test]
fn echap_rend_le_nom_et_un_clic_ailleurs_le_garde() {
    let mut window = four(light([1280.0, 800.0]));
    open_list(&mut window);
    for (text, leaves, kept) in [
        ("Perdu", true, "Vue d'ensemble"),
        ("Cœur", false, "Cœur"),
        ("   ", false, "Cœur"),
    ] {
        if !is_shown(&window, LIST) {
            open_list(&mut window);
        }
        key(&mut window, Key::F2);
        typed(&window, text);
        window.run();
        if leaves {
            key(&mut window, Key::Escape);
            assert!(is_shown(&window, LIST), "un appui, un effet");
        } else {
            click(&mut window, egui::pos2(900.0, 600.0), Modifiers::NONE);
            window.run();
            assert!(!is_shown(&window, LIST));
        }
        assert_eq!(pages(&window)[0], kept);
    }
    // Le bouton et Ctrl+S gardent aussi ce qui s'écrit.
    open_list(&mut window);
    key(&mut window, Key::F2);
    typed(&window, "Siège");
    window.run();
    let place = pages_button(&window).center();
    click(&mut window, place, Modifiers::NONE);
    window.run();
    assert_eq!(pages(&window)[0], "Siège");
}

#[test]
fn le_menu_d_une_page_la_copie_la_range_et_la_retire() {
    let mut window = four(light([1280.0, 800.0]));
    open_list(&mut window);
    let place = row(&window, "Étage 2").center();
    right_click(&mut window, place);
    assert!(is_shown(&window, MENU) && is_shown(&window, LIST));
    assert_eq!(
        line(&window, "Descendre").map(|(on, _)| on),
        Some(false),
        "la dernière"
    );
    assert_eq!(line(&window, "Monter").map(|(on, _)| on), Some(true));
    key(&mut window, Key::Escape);
    assert!(
        !is_shown(&window, MENU) && is_shown(&window, LIST),
        "un appui, un effet"
    );
    let place = row(&window, "Étage 1").center();
    right_click(&mut window, place);
    pick(&mut window, "Dupliquer");
    assert_eq!(pages(&window)[3], "Étage 1 (copie)");
    assert_eq!(page(&window), 3);
    with(&mut window, Modifiers::SHIFT, Key::F10);
    assert!(is_shown(&window, MENU));
    pick(&mut window, "Retirer la page");
    assert_eq!(pages(&window).len(), 4);
    let said = message(&window);
    assert!(said.contains("Page Étage 1 (copie) retirée."), "{said}");
    // Suppr fait de même, sans question ; « Annuler » rend la page entière, et on y revient.
    let before = window.state().session().document().clone();
    let place = row(&window, "Étage 1").center();
    click(&mut window, place, Modifiers::NONE);
    window.run();
    open_list(&mut window);
    key(&mut window, Key::Delete);
    let said = message(&window);
    assert!(
        said.contains("Page Étage 1 retirée. 2 équipements n'étaient que là"),
        "{said}"
    );
    key(&mut window, Key::Escape);
    with(&mut window, Modifiers::COMMAND, Key::Z);
    assert!(*window.state().session().document() == before);
    assert_eq!(page(&window), 2);
}

#[test]
fn une_ligne_se_tire_et_echap_la_rend() {
    let mut window = four(light([1280.0, 800.0]));
    open_list(&mut window);
    let (from, to) = (
        row(&window, "Étage 2").center(),
        row(&window, "Salle serveurs").center(),
    );
    drag(&mut window, from, to);
    window.run_steps(20);
    assert_eq!(pages(&window)[3], "Étage 2", "rien n'est joué en route");
    assert!(row(&window, "Étage 1").top() > row(&window, "Salle serveurs").top());
    key(&mut window, Key::Escape);
    release(&mut window, to);
    window.run();
    assert_eq!(pages(&window)[3], "Étage 2");
    assert!(is_shown(&window, LIST) && page(&window) == 0);
    drag(&mut window, from, to);
    release(&mut window, to);
    window.run();
    assert_eq!(
        pages(&window),
        ["Vue d'ensemble", "Étage 2", "Salle serveurs", "Étage 1"]
    );
    assert_eq!(page(&window), 0, "on regarde la même");
    key(&mut window, Key::Escape);
    with(&mut window, Modifiers::COMMAND, Key::Z);
    assert_eq!(pages(&window)[3], "Étage 2", "un seul pas");
}

/// Beaucoup de pages, l'une au nom très long.
fn many(builder: HarnessBuilder<App>, count: usize) -> Window {
    let mut window = four(builder);
    let session = window.state_mut().session_mut();
    for after in 3..count - 1 {
        let add = PageCommand::Add { after };
        session.play(&Command::Pages(add)).unwrap().unwrap();
    }
    let name = "Bâtiment principal, deuxième étage, côté cour".to_owned();
    let page = 12;
    let rename = PageCommand::Rename { page, name };
    session.play(&Command::Pages(rename)).unwrap().unwrap();
    session.go_to_page(page);
    settle(&mut window);
    window
}

#[test]
fn beaucoup_de_pages_se_cherchent() {
    let mut window = many(light([1280.0, 800.0]), 30);
    open_list(&mut window);
    window.run_steps(5);
    let list = area(&window, LIST);
    let here = row(&window, "Bâtiment");
    assert!(
        list.contains_rect(here),
        "la page regardée se voit : {here:?} dans {list:?}"
    );
    assert!((list.width() - 340.0).abs() < 1.5, "{list:?}");
    // Dix lignes entières.
    let first = rows(&window)[0].1;
    assert!(
        first.height() > 31.0 && rows(&window).len() == 10,
        "{:?}",
        rows(&window)
    );
    // Ce qui se tape cherche, sans accent ni majuscule.
    typed(&window, "etage");
    window.run();
    assert_eq!(rows(&window).len(), 3, "{:?}", rows(&window));
    key(&mut window, Key::ArrowDown);
    key(&mut window, Key::ArrowDown);
    key(&mut window, Key::Enter);
    assert_eq!(page(&window), 3);
    open_list(&mut window);
    typed(&window, "zzz");
    window.run();
    assert!(rows(&window).is_empty());
    assert!(window.query_by_label("Aucune page de ce nom.").is_some());
    key(&mut window, Key::Enter);
    assert_eq!(page(&window), 3, "rien à ouvrir");
}

#[test]
fn a_deux_cents_pages_plus_aucune_ne_s_ajoute() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut window = many(light(size), 200);
        open_list(&mut window);
        // Dans la liste, où sa raison s'écrit, ou dans le pied.
        let mut all = window.query_all_by(|node| {
            node.label()
                .is_some_and(|label| label.starts_with("Nouvelle page"))
        });
        let own = all.next().unwrap();
        assert!(own.accesskit_node().is_disabled(), "{size:?}");
        assert!(all.next().is_none(), "{size:?} : à un seul endroit");
    }
    let mut window = many(light([1280.0, 800.0]), 200);
    open_list(&mut window);
    with(&mut window, Modifiers::SHIFT, Key::F10);
    assert_eq!(line(&window, "Dupliquer").map(|(on, _)| on), Some(false));
}

#[test]
fn en_lecture_seule_on_change_de_page_et_rien_d_autre() {
    let mut window = four(light([1280.0, 800.0]));
    window.state_mut().session_mut().freeze(true);
    settle(&mut window);
    let before = window.state().session().document().clone();
    open_list(&mut window);
    assert!(window.query_by_label("Nouvelle page").is_none());
    assert!(
        window
            .query_by_label("Lecture seule : rien ne se change ici.")
            .is_some()
    );
    let place = row(&window, "Étage 1").center();
    right_click(&mut window, place);
    assert!(!is_shown(&window, MENU));
    for (held, pressed) in [
        (Modifiers::NONE, Key::F2),
        (Modifiers::NONE, Key::Delete),
        (Modifiers::ALT, Key::ArrowDown),
        (Modifiers::SHIFT, Key::F10),
    ] {
        with(&mut window, held, pressed);
        assert!(is_shown(&window, LIST) && !is_shown(&window, MENU), "{pressed:?}");
    }
    let to = row(&window, "Salle serveurs").center();
    drag(&mut window, place, to);
    release(&mut window, to);
    window.run();
    assert!(*window.state().session().document() == before);
    if !is_shown(&window, LIST) {
        open_list(&mut window);
    }
    let place = row(&window, "Étage 2").center();
    click(&mut window, place, Modifiers::NONE);
    window.run();
    assert_eq!(page(&window), 3);
}

/// Une seule page : le bouton s'ouvre aussi, et elle ne se retire pas.
#[test]
fn la_seule_page_se_nomme_mais_ne_se_retire_pas() {
    let mut window = build(light([1280.0, 800.0]), Sample::Siege);
    open_list(&mut window);
    key(&mut window, Key::Delete);
    assert_eq!(pages(&window), ["Page 1"]);
    with(&mut window, Modifiers::SHIFT, Key::F10);
    for name in ["Retirer la page", "Monter", "Descendre"] {
        assert_eq!(line(&window, name).map(|(on, _)| on), Some(false), "{name}");
    }
    pick(&mut window, "Renommer");
    typed(&window, "Siège");
    window.run();
    key(&mut window, Key::Enter);
    assert_eq!(pages(&window), ["Siège"]);
}

/// Rien ne sort de la fenêtre, et les commandes du haut ne passent sous « ··· » qu'après le nom.
#[test]
fn a_toutes_les_tailles_la_liste_et_son_menu_tiennent() {
    for size in SIZES {
        let mut window = many(light(size), 30);
        let button = pages_button(&window);
        let whole = egui::Rect::from_min_size(egui::Pos2::ZERO, size.into());
        assert!(whole.contains_rect(button), "{size:?} {button:?}");
        assert!(area(&window, FOOT).contains_rect(button), "{size:?}");
        open_list(&mut window);
        with(&mut window, Modifiers::SHIFT, Key::F10);
        for name in [LIST, MENU] {
            let place = area(&window, name);
            assert!(whole.contains_rect(place), "{size:?} {name} {place:?}");
        }
    }
    // Entre les deux, l'onglet de la page reste assez large pour se lire, avec son rang.
    for step in 0..46 {
        let window = many(light([470.0 + 10.0 * step as f32, 700.0]), 14);
        let width = pages_button(&window).width();
        assert!(width >= 120.0, "{step} : {width}");
        let mut shapes = window.output().shapes.iter();
        let has_rank = |own: &egui::epaint::ClippedShape| matches!(&own.shape, Shape::Text(text) if text.galley.text() == "13/14");
        assert!(shapes.any(has_rank), "{step}");
    }
}

#[test]
fn montrer_aussi_ailleurs_laisse_sur_la_page() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut window = four(light(size));
        settle(&mut window);
        let place = at(&window, "SW-Core");
        right_click(&mut window, place);
        let own = line(&window, "Montrer aussi sur…").unwrap().1;
        click(&mut window, own.center(), Modifiers::NONE);
        window.run();
        assert_eq!(
            line(&window, "Vue d'ensemble").map(|(on, _)| on),
            Some(false),
            "cette page"
        );
        // Dans une petite fenêtre, elle est là où l'on vient de cliquer : plus tôt, ce serait le second clic d'un double.
        window.run_steps(32);
        pick(&mut window, "Étage 1");
        assert_eq!(page(&window), 0, "{size:?}");
        let said = message(&window);
        assert!(said.contains("SW-Core est aussi sur Étage 1."), "{said}");
        assert!(!is_shown(&window, "Menu du plan"));
        // Il y est : la ligne le dit, et il peut quitter cette page ou le schéma.
        settle(&mut window);
        let place = at(&window, "SW-Core");
        right_click(&mut window, place);
        assert!(line(&window, "Retirer du schéma").is_some());
        let own = line(&window, "Montrer aussi sur…").unwrap().1;
        click(&mut window, own.center(), Modifiers::NONE);
        window.run();
        assert_eq!(line(&window, "Étage 1").map(|(on, _)| on), Some(false), "déjà là");
        pick(&mut window, "Une nouvelle page");
        assert_eq!((page(&window), pages(&window).len()), (0, 5));
        settle(&mut window);
        let place = at(&window, "SW-Core");
        right_click(&mut window, place);
        pick(&mut window, "Retirer de cette page");
        let said = message(&window);
        assert!(
            said.contains("SW-Core retiré de cette page. Il reste sur 2 autres pages."),
            "{said}"
        );
        with(&mut window, Modifiers::COMMAND, Key::Z);
        settle(&mut window);
        let place = at(&window, "SW-Core");
        right_click(&mut window, place);
        pick(&mut window, "Retirer du schéma");
        let devices = window.state().session().document().devices();
        assert!(!devices.iter().any(|device| device.name == "SW-Core"));
        assert!(
            message(&window).contains("SW-Core retiré du schéma, avec "),
            "{}",
            message(&window)
        );
    }
}

#[test]
fn le_tiroir_propose_aussi_de_montrer_ailleurs() {
    let mut window = four(light([1280.0, 800.0]));
    let place = at(&window, "SW-Core");
    click(&mut window, place, Modifiers::NONE);
    window.run();
    with(&mut window, Modifiers::ALT, Key::Enter);
    let more = window.get_by_label("Actions sur l'équipement").rect().center();
    click(&mut window, more, Modifiers::NONE);
    window.run();
    let own = line(&window, "Montrer aussi sur…").unwrap().1;
    click(&mut window, own.center(), Modifiers::NONE);
    window.run();
    pick(&mut window, "Étage 2");
    let core = id(&window, "SW-Core");
    let document = window.state().session().document();
    let pages: Vec<usize> = document.pages_of(document.device(&core).unwrap()).collect();
    assert_eq!(pages, [0, 3]);
}

/// Dans une petite fenêtre, un clic dans un menu n'y est pas toujours un choix : un choix le ferme quand même.
#[test]
fn a_470_un_choix_ferme_toujours_le_menu() {
    let mut window = four(light([470.0, 540.0]));
    let place = at(&window, "SW-Core");
    right_click(&mut window, place);
    assert!(is_shown(&window, "Menu du plan"));
    pick(&mut window, "Copier");
    assert!(!is_shown(&window, "Menu du plan"));
    with(&mut window, Modifiers::ALT, Key::Enter);
    for name in ["Copier", "Étage 2"] {
        let more = window.get_by_label("Actions sur l'équipement").rect().center();
        click(&mut window, more, Modifiers::NONE);
        window.run();
        if name == "Étage 2" {
            pick(&mut window, "Montrer aussi sur…");
            assert!(line(&window, name).is_some(), "la liste prend sa place");
        }
        pick(&mut window, name);
        assert!(line(&window, name).is_none(), "{name}");
    }
}

/// Suppr ne retire que la page de la ligne qui a le clavier, et que l'on voit.
#[test]
fn suppr_ne_retire_que_la_page_de_sa_ligne() {
    let mut window = four(light([470.0, 540.0]));
    open_list(&mut window);
    for _ in 0..4 {
        key(&mut window, Key::ArrowDown);
    }
    assert_eq!(focused(&window).as_deref(), Some("Nouvelle page"));
    let others = [Key::Delete, Key::F2, Key::Menu];
    for pressed in others {
        key(&mut window, pressed);
        assert_eq!(pages(&window).len(), 4, "{pressed:?}");
        assert_eq!(focused(&window).as_deref(), Some("Nouvelle page"), "{pressed:?}");
    }
    with(&mut window, Modifiers::ALT, Key::ArrowUp);
    assert_eq!(pages(&window)[3], "Étage 2", "elle ne se range pas non plus");

    // Ce que la recherche cache ne part pas, où que soit le clavier.
    let mut window = many(light([1280.0, 800.0]), 30);
    open_list(&mut window);
    typed(&window, "etage");
    window.run();
    assert_eq!(rows(&window).len(), 3);
    let before = pages(&window);
    for _ in 0..8 {
        key(&mut window, Key::Tab);
        let on = focused(&window).unwrap_or_default();
        let is_row = rows(&window).iter().any(|(name, _)| *name == on);
        if !is_row {
            key(&mut window, Key::Delete);
            assert_eq!(pages(&window), before, "le clavier est à « {on} »");
        }
    }
    // Sur une ligne trouvée, elle seule part ; la suivante qui se voit prend le clavier.
    window.get_by_label("Chercher une page").focus();
    window.run();
    key(&mut window, Key::ArrowDown);
    assert!(focused(&window).unwrap().starts_with("Étage 1"));
    for (gone, next) in [("Étage 1", "Étage 2"), ("Étage 2", "Bâtiment")] {
        key(&mut window, Key::Delete);
        assert!(!pages(&window).iter().any(|name| name == gone));
        assert!(
            focused(&window).unwrap().starts_with(next),
            "{:?}",
            focused(&window)
        );
    }
    key(&mut window, Key::Delete);
    let count = pages(&window).len();
    assert_eq!((count, rows(&window).len()), (27, 0));
    for _ in 0..3 {
        key(&mut window, Key::Delete);
    }
    assert_eq!(pages(&window).len(), count, "plus rien ne se voit : rien ne part");
}

/// La molette a caché la ligne du clavier : Suppr la ramène, sans la retirer.
#[test]
fn suppr_ramene_une_ligne_que_l_on_ne_voit_plus() {
    let mut window = many(light([1280.0, 800.0]), 30);
    open_list(&mut window);
    window.run_steps(5);
    assert!(focused(&window).unwrap().starts_with("Bâtiment"));
    let over = rows(&window)[2].1.center();
    window.event(Event::PointerMoved(over));
    for _ in 0..12 {
        window.event(Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -60.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: Modifiers::NONE,
        });
        window.step();
    }
    window.run();
    let list = area(&window, LIST);
    assert!(!rows(&window).iter().any(|(name, _)| name.starts_with("Bâtiment")));
    key(&mut window, Key::Delete);
    window.run();
    assert_eq!(pages(&window).len(), 30);
    assert!(list.contains_rect(row(&window, "Bâtiment")));
    key(&mut window, Key::Delete);
    assert_eq!(pages(&window).len(), 29);
}

/// Un équipement verrouillé ne part pas, et la fenêtre le dit.
#[test]
fn retirer_du_schema_un_equipement_verrouille_le_dit() {
    let mut window = four(light([1280.0, 800.0]));
    let device = id(&window, "SW-Etage2");
    let lock = Command::SetDevice {
        objects: vec![device.clone()],
        setting: kyf_app::DeviceSetting::Locked(true),
    };
    window.state_mut().session_mut().play(&lock).unwrap().unwrap();
    for name in ["Retirer du schéma", "Retirer de cette page"] {
        settle(&mut window);
        let place = at(&window, "SW-Etage2");
        right_click(&mut window, place);
        pick(&mut window, name);
        let said = message(&window);
        assert!(said.contains("SW-Etage2"), "{name} : {said}");
        assert!(
            said.contains("est verrouillé : il ne s'efface pas."),
            "{name} : {said}"
        );
        assert!(window.state().session().document().device(&device).is_some());
    }
}

/// À 470, la liste qui prend la place d'un menu ne touche aucun bord de la fenêtre.
#[test]
fn a_470_montrer_aussi_tient_dans_la_fenetre() {
    for count in [4, 14] {
        let mut window = match count {
            4 => four(light([470.0, 540.0])),
            _ => many(light([470.0, 540.0]), count),
        };
        window.state_mut().session_mut().go_to_page(0);
        settle(&mut window);
        window.key_press_modifiers(Modifiers::COMMAND, Key::Num1);
        settle(&mut window);
        for name in ["SW-Core", "SW-Etage1", "SW-Serveurs"] {
            let place = at(&window, name);
            right_click(&mut window, place);
            pick(&mut window, "Montrer aussi sur…");
            window.run();
            let menu = area(&window, "Menu du plan");
            let last = line(&window, "Une nouvelle page").unwrap().1;
            assert!(menu.contains_rect(last), "{last:?} dans {menu:?}");
            assert!(
                menu.top() >= 8.0 && menu.bottom() <= 540.0 - 8.0,
                "{count} pages, {name} : {menu:?}"
            );
            key(&mut window, Key::Escape);
            assert!(!is_shown(&window, "Menu du plan"));
            // La barre de ce qui est choisi couvre ce qui est dessous.
            key(&mut window, Key::Escape);
        }
        // Le même, dans le tiroir.
        let place = at(&window, "SW-Core");
        click(&mut window, place, Modifiers::NONE);
        window.run();
        with(&mut window, Modifiers::ALT, Key::Enter);
        let more = window.get_by_label("Actions sur l'équipement").rect().center();
        click(&mut window, more, Modifiers::NONE);
        window.run();
        pick(&mut window, "Montrer aussi sur…");
        window.run();
        let last = line(&window, "Une nouvelle page").unwrap().1;
        assert!(last.bottom() <= 540.0 - 8.0 - 5.0, "{count} pages : {last:?}");
    }
}

/// Changer de page garde ce qui s'écrit, et rend le plan là où il était avant le tiroir.
#[test]
fn changer_de_page_garde_la_saisie_et_la_vue() {
    let mut window = four(light([1280.0, 800.0]));
    let before = window.state().session().view();
    let place = at(&window, "SW-Etage2");
    click(&mut window, place, Modifiers::NONE);
    window.run();
    with(&mut window, Modifiers::ALT, Key::Enter);
    with(&mut window, Modifiers::COMMAND, Key::A);
    typed(&window, "SW-Nord");
    window.run();
    open_list(&mut window);
    let place = row(&window, "Salle serveurs").center();
    click(&mut window, place, Modifiers::NONE);
    window.run();
    assert_eq!(page(&window), 1);
    id(&window, "SW-Nord");
    assert!(names_chosen(&window).is_empty());
    open_list(&mut window);
    let place = row(&window, "Vue d'ensemble").center();
    click(&mut window, place, Modifiers::NONE);
    window.run();
    let after = window.state().session().view();
    assert!((after.zoom - before.zoom).abs() < 1e-9);
    let gap = (after.origin.x - before.origin.x).hypot(after.origin.y - before.origin.y);
    assert!(gap < 1e-6, "{before:?} {after:?}");
}

/// Un renvoi mène à l'autre page, l'autre bout choisi.
#[test]
fn un_renvoi_se_suit_a_la_souris_et_au_clavier() {
    let mut window = four(light([1280.0, 800.0]));
    with(&mut window, Modifiers::COMMAND, Key::PageDown);
    let session = window.state().session();
    let exit = session.plan().exit(0).unwrap();
    let frame = session.view().exit(exit, true).frame.unwrap().center();
    let place = egui::pos2(frame.x as f32, frame.y as f32);
    assert!(
        written(&window).iter().any(|(text, _)| text == "SW-Core"),
        "{:?}",
        written(&window)
    );
    let changes = session.version();
    click(&mut window, place, Modifiers::NONE);
    window.run();
    assert_eq!(
        (page(&window), names_chosen(&window)),
        (0, vec!["SW-Core".to_owned()])
    );
    assert_eq!(window.state().session().version(), changes);
    with(&mut window, Modifiers::COMMAND, Key::PageDown);
    for _ in 0..60 {
        if focused(&window).is_some_and(|label| label.starts_with("Renvoi vers SW-Core")) {
            break;
        }
        key(&mut window, Key::Tab);
    }
    assert!(
        focused(&window)
            .unwrap()
            .starts_with("Renvoi vers SW-Core, page Vue d'ensemble")
    );
    key(&mut window, Key::Enter);
    assert_eq!(
        (page(&window), names_chosen(&window)),
        (0, vec!["SW-Core".to_owned()])
    );
}

/// La liste est celle d'un schéma : un autre onglet la ferme, et le nom qui s'écrivait reste au premier.
#[test]
fn un_autre_onglet_ferme_la_liste() {
    let mut window = four(light([1280.0, 800.0]));
    with(&mut window, Modifiers::COMMAND, Key::N);
    with(&mut window, Modifiers::COMMAND | Modifiers::SHIFT, Key::Tab);
    settle(&mut window);
    assert_eq!(pages(&window).len(), 4);
    open_list(&mut window);
    key(&mut window, Key::F2);
    typed(&window, "Siège");
    window.run();
    with(&mut window, Modifiers::COMMAND, Key::Tab);
    settle(&mut window);
    assert_eq!(pages(&window), ["Page 1"]);
    assert!(!is_shown(&window, LIST));
    with(&mut window, Modifiers::COMMAND, Key::Tab);
    settle(&mut window);
    assert_eq!(pages(&window)[0], "Siège");
}

/// Dans une petite fenêtre, un message sur deux lignes va d'un bord à l'autre.
#[test]
fn a_470_le_message_va_d_un_bord_a_l_autre() {
    let mut window = four(light([470.0, 540.0]));
    open_list(&mut window);
    key(&mut window, Key::End);
    key(&mut window, Key::Delete);
    key(&mut window, Key::Escape);
    settle(&mut window);
    let place = area(&window, "Message");
    assert!(
        (place.left() - 12.0).abs() < 1.5 && (place.right() - 458.0).abs() < 1.5,
        "{place:?}"
    );
}

/// Des touches et des clics au hasard : la liste, le menu et le schéma s'accordent toujours, et tout s'annule.
#[test]
fn au_hasard_la_liste_suit_le_schema() {
    const KEYS: [(Modifiers, Key); 16] = [
        (Modifiers::NONE, Key::ArrowDown),
        (Modifiers::NONE, Key::ArrowUp),
        (Modifiers::NONE, Key::End),
        (Modifiers::NONE, Key::Home),
        (Modifiers::ALT, Key::ArrowDown),
        (Modifiers::ALT, Key::ArrowUp),
        (Modifiers::NONE, Key::F2),
        (Modifiers::NONE, Key::Delete),
        (Modifiers::SHIFT, Key::F10),
        (Modifiers::NONE, Key::Enter),
        (Modifiers::NONE, Key::Escape),
        (Modifiers::COMMAND, Key::PageDown),
        (Modifiers::COMMAND, Key::PageUp),
        (Modifiers::COMMAND, Key::Z),
        (Modifiers::COMMAND, Key::Y),
        (Modifiers::NONE, Key::Tab),
    ];
    for seed in 1..=6_u64 {
        let size = SIZES[seed as usize % 3];
        let mut window = four(light(size));
        let start = build(light(size), Sample::Siege)
            .state()
            .session()
            .document()
            .clone();
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut pick = |most: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 33) as usize % most
        };
        for step in 0..120 {
            let (what, at) = (pick(20), pick(1000) as f32 / 1000.0);
            match what {
                0..=15 => {
                    let (held, pressed) = KEYS[what];
                    window.key_press_modifiers(held, pressed);
                }
                16 if !is_shown(&window, LIST) => {
                    // Le menu d'un onglet est parfois ouvert : ce clic ne fait alors que le fermer.
                    let place = pages_button(&window).center();
                    click(&mut window, place, Modifiers::NONE);
                }
                17 => typed(&window, "a"),
                _ => {
                    let place = area(&window, LIST);
                    let place = if place.is_positive() {
                        place
                    } else {
                        pages_button(&window)
                    };
                    let place = place.min + place.size() * egui::vec2(at, pick(1000) as f32 / 1000.0);
                    click(&mut window, place, Modifiers::NONE);
                }
            }
            window.run_steps(3);
            let count = pages(&window).len();
            assert!(page(&window) < count, "{seed} {step}");
            if is_shown(&window, LIST) && count < 11 && rows(&window).len() != count {
                // Sous le menu d'une page, ou pendant que l'on écrit, aucune ligne ne manque.
                panic!("{seed} {step} : {:?}, {count} pages", rows(&window));
            }
        }
        for _ in 0..4 {
            key(&mut window, Key::Escape);
        }
        for _ in 0..200 {
            if !window.state().session().can_undo() {
                break;
            }
            window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
            window.run_steps(2);
        }
        // Tout est revenu, jusqu'à la fabrique de l'essai : le siège, d'une page.
        assert!(!window.state().session().can_undo());
        assert!(*window.state().session().document() == start, "{seed}");
    }
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::path::PathBuf;
    use std::sync::PoisonError;

    type Act = fn(&mut Window);

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_pages() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        let scenes: [(&str, Act); 10] = [
            ("1-liste", |window| {
                open_list(window);
                let place = row(window, "Étage 1").center();
                window.event(Event::PointerMoved(place));
            }),
            ("2-nom", |window| {
                open_list(window);
                pick(window, "Nouvelle page");
            }),
            ("3-actions", |window| {
                open_list(window);
                let place = row(window, "Étage 1").center();
                right_click(window, place);
            }),
            ("4-tirer", |window| {
                open_list(window);
                let from = row(window, "Étage 1").center();
                drag(window, from, from - egui::vec2(0.0, 38.0));
                window.run_steps(20);
            }),
            ("5-renvoi", |window| {
                with(window, Modifiers::COMMAND, Key::PageDown);
                with(window, Modifiers::COMMAND, Key::PageDown);
                settle(window);
                let session = window.state().session();
                let exit = session.plan().exit(0).unwrap();
                let placed = session.view().exit(exit, true);
                let center = placed.frame.unwrap().center();
                window.event(Event::PointerMoved(egui::pos2(center.x as f32, center.y as f32)));
                window.run_steps(40);
            }),
            ("6-aussi", |window| {
                let place = at(window, "SW-Etage1");
                right_click(window, place);
                let own = line(window, "Montrer aussi sur…").unwrap().1;
                click(window, own.center(), Modifiers::NONE);
                window.run();
            }),
            ("7-retire", |window| {
                let place = at(window, "SW-Etage1");
                right_click(window, place);
                pick(window, "Retirer de cette page");
            }),
            ("8-page-retiree", |window| {
                open_list(window);
                key(window, Key::ArrowDown);
                key(window, Key::ArrowDown);
                key(window, Key::Delete);
                key(window, Key::Escape);
            }),
            ("11-suivi", |window| {
                let vlan = kyf_app::model::VlanId::new(30);
                window.state_mut().session_mut().follow(vlan);
                settle(window);
                with(window, Modifiers::COMMAND, Key::PageDown);
            }),
            ("9-lecture", |window| {
                window.state_mut().session_mut().freeze(true);
                settle(window);
                open_list(window);
            }),
        ];
        let only = std::env::var("KYFTOPO_SCENE").unwrap_or_default();
        for (theme, tone) in [
            (Theme::Light, "clair"),
            (Theme::Dark, "fonce"),
            (Theme::Dark, "contraste"),
        ] {
            for size in SIZES {
                let shot = |window: &mut Window, name: &str| {
                    settle(window);
                    let file = format!("{name}-{tone}-{}.png", size[0]);
                    window.render().unwrap().save(folder.join(file)).unwrap();
                };
                let dress = |window: &mut Window| {
                    if tone == "contraste" {
                        theme::set_contrast(&window.ctx, true);
                        settle(window);
                    }
                    window.state_mut().draw_window(true);
                };
                for (name, act) in scenes.iter().filter(|(name, _)| name.contains(&*only)) {
                    let mut window = four(builder(theme, size, 1.0).wgpu());
                    dress(&mut window);
                    act(&mut window);
                    shot(&mut window, name);
                }
                if "10-beaucoup".contains(&*only) {
                    let mut window = many(builder(theme, size, 1.0).wgpu(), 30);
                    dress(&mut window);
                    open_list(&mut window);
                    shot(&mut window, "10-beaucoup");
                }
            }
        }
    }
}
