//! L'onglet « Général » d'un équipement (planche 2T) : ses câbles, à part de ses relations, et ce qui se replie.

use super::modify::names_chosen;
use super::ports::key;
use super::properties::{alt_enter, show, title, unfold_size, wide};
use super::*;
use kyf_app::model::{Document, End, Interface, Link, Medium, ObjectId};

pub(crate) fn id(text: &str) -> ObjectId {
    ObjectId::new(text)
}

/// `count` câbles de plus entre ces deux équipements. `has_ports` : chacun sur ses deux ports, « x1 » et « y1 ».
fn wired(window: &Window, names: [&str; 2], count: usize, has_ports: bool) -> Document {
    let document = window.state().session().document().clone();
    let mut devices = document.devices().to_vec();
    let mut links = document.links().to_vec();
    let ends = names.map(|name| devices.iter().position(|own| own.name == name).unwrap());
    for rank in 0..count {
        let end = |side: usize| End {
            device: devices[ends[side]].id.clone(),
            interface: has_ports.then(|| id(&format!("port-{side}-{rank}"))),
        };
        let link = Link::new(id(&format!("câble-{rank}")), end(0), end(1), Medium::Copper);
        links.push(link);
    }
    for (side, letter) in ["x", "y"].into_iter().enumerate().filter(|_| has_ports) {
        for rank in 0..count {
            let own = id(&format!("port-{side}-{rank}"));
            let port = Interface::new(own, format!("{letter}{}", rank + 1));
            devices[ends[side]].interfaces.push(port);
        }
    }
    let made = Document::new("Essai", devices, links).unwrap();
    made.with_vlans(document.vlans().to_vec()).unwrap()
}

/// Les câbles que montre le tiroir, comme le lecteur d'écran les dit.
fn cables(window: &Window) -> Vec<String> {
    let all = window.query_all_by_role(Role::Button);
    let all = all.filter_map(|own| own.accesskit_node().label());
    all.filter(|name| name.starts_with("Câble vers ")).collect()
}

fn open(window: &mut Window, document: Document, name: &str) {
    super::cable::put(window, document);
    let all = window.state().session().document().devices().iter();
    let own = all.clone().find(|own| own.name == name).unwrap().id.clone();
    window.state_mut().session_mut().select(Some(own));
    settle(window);
    alt_enter(window);
}

/// Un nom choisit l'équipement d'en face ; le reste de la ligne, le câble. Rien ne change dans le schéma.
#[test]
fn un_cable_se_lit_et_mene_aux_deux() {
    let mut window = wide();
    show(&mut window, "PC-101");
    let all = cables(&window);
    assert_eq!(all.len(), 1, "{all:?}");
    let said = "Câble vers SW-Etage1, Cuivre (Ethernet), port ";
    assert!(all[0].starts_with(said), "{all:?}");
    let row = window.get_by_role_and_label(Role::Button, &all[0]).rect();
    window
        .get_by_role_and_label(Role::Link, "Aller à SW-Etage1")
        .click();
    window.run();
    settle(&mut window);
    assert_eq!(names_chosen(&window), ["SW-Etage1"]);

    show(&mut window, "PC-101");
    super::modify::click(&mut window, row.right_center() - vec2(30.0, 0.0), Modifiers::NONE);
    settle(&mut window);
    let session = window.state().session();
    let chosen = session.selection().first().unwrap();
    assert!(session.link(chosen).is_some(), "{chosen:?}");
    assert!(!session.can_undo());
}

/// Au clavier : les flèches vont d'un câble à l'autre, Tab va au nom, et Entrée ouvre le câble dans le tiroir.
#[test]
fn les_cables_se_parcourent_au_clavier() {
    let mut window = wide();
    show(&mut window, "SW-Etage1");
    let all = cables(&window);
    assert!(all.len() > 2, "{all:?}");
    window
        .get_by_role_and_label(Role::Button, "Ajouter un câble")
        .focus();
    window.run();
    key(&mut window, Key::Tab);
    assert_eq!(super::modify::focused(&window).as_deref(), Some(&*all[0]));
    key(&mut window, Key::ArrowDown);
    assert_eq!(super::modify::focused(&window).as_deref(), Some(&*all[1]));
    key(&mut window, Key::Tab);
    assert!(super::modify::focused(&window).unwrap().starts_with("Aller à "));
    key(&mut window, Key::Tab);
    assert_eq!(
        super::modify::focused(&window).as_deref(),
        Some("Ajouter une relation")
    );
    window.get_by_role_and_label(Role::Button, &all[1]).focus();
    window.run();
    key(&mut window, Key::Enter);
    settle(&mut window);
    let session = window.state().session();
    assert!(session.link(session.selection().first().unwrap()).is_some());
    assert!(window.query_by_label("Actions sur le câble").is_some());
}

/// Huit au plus, puis le renvoi vers « Ports ». Des câbles sans port n'y seraient pas : ils se déplient ici.
#[test]
fn au_dela_de_huit_cables_ports_montre_le_reste() {
    for (has_ports, rest) in [
        (true, "Les 25 câbles, dans Ports"),
        (false, "Montrer les 25 câbles"),
    ] {
        let mut window = wide();
        let document = wired(&window, ["PC-101", "SW-Core"], 24, has_ports);
        open(&mut window, document, "PC-101");
        assert_eq!(cables(&window).len(), 8);
        assert!(window.query_by_label("Câbles 25").is_some());
        let rest = window.get_by_role_and_label(Role::Link, rest);
        rest.scroll_to_me();
        rest.click_accesskit();
        window.run();
        settle(&mut window);
        let is_there = window.query_by_label("Ajouter un port").is_some();
        assert_eq!(is_there, has_ports);
        if !has_ports {
            assert!(window.query_by_label_contains("Montrer les").is_none());
            assert!(super::modify::focused(&window).unwrap().starts_with("Câble vers"));
        }
    }
}

/// « Ajouter » prend l'outil Connecter depuis cet équipement. En lecture seule, tout se lit et rien ne s'ajoute.
#[test]
fn ajouter_un_cable_prend_l_outil_connecter() {
    let mut window = wide();
    show(&mut window, "PC-101");
    window
        .get_by_role_and_label(Role::Button, "Ajouter un câble")
        .click();
    settle(&mut window);
    // Ses ports se montrent : il est déjà le premier bout.
    let own = super::ports::id(&window, "PC-101");
    assert_eq!(window.state().tools().asks().unwrap().0, &own);

    let mut window = wide();
    let document = wired(&window, ["PC-101", "SW-Core"], 0, true);
    let links: Vec<_> = document.links().to_vec();
    let lone = id("seul");
    let mut devices = document.devices().to_vec();
    let mut own = devices[0].clone();
    (own.id, own.name, own.interfaces) = (lone, "Seul".to_owned(), Vec::new());
    devices.push(own);
    let document = Document::new("Essai", devices, links).unwrap();
    open(&mut window, document, "Seul");
    for text in ["Aucun câble.", "Aucune relation."] {
        assert!(window.query_by_label(text).is_some(), "{text}");
    }
    window.state_mut().session_mut().freeze(true);
    settle(&mut window);
    for text in ["Aucun câble.", "Aucune relation."] {
        assert!(window.query_by_label(text).is_some(), "{text}");
    }
    assert!(window.query_by_label("Ajouter un câble").is_none());
    assert!(window.query_by_label("Ajouter une relation").is_none());
    unfold_size(&mut window, "Normal");
    assert!(window.query_by_role(Role::RadioGroup).is_some());
}

/// La taille reste dépliée d'un équipement à l'autre, et se replie.
#[test]
fn la_taille_se_replie_et_s_en_souvient() {
    let mut window = wide();
    show(&mut window, "PC-101");
    unfold_size(&mut window, "Normal");
    show(&mut window, "SW-Core");
    assert!(title(&window).contains("SW-Core"));
    assert!(
        window
            .query_by_role_and_label(Role::RadioButton, "Petit")
            .is_some()
    );
    unfold_size(&mut window, "Normal");
    assert!(
        window
            .query_by_role_and_label(Role::RadioButton, "Petit")
            .is_none()
    );
}

/// Trois barres : pleines jusqu'au degré, cernées ensuite. Le mot reste, et lui seul se dit.
#[test]
fn la_criticite_a_ses_barres() {
    let mut window = wide();
    show(&mut window, "SW-Core");
    let bars = |window: &Window| {
        let place = window
            .query_all_by_label_contains("Criticité : ")
            .next()
            .unwrap()
            .rect();
        let all = window.output().shapes.iter();
        let all = all.filter_map(|own| match &own.shape {
            Shape::Rect(bar) if bar.rect.width() == 3.0 && place.contains_rect(bar.rect) => {
                Some(bar.fill.a() > 0)
            }
            _ => None,
        });
        all.collect::<Vec<_>>()
    };
    assert_eq!(bars(&window), [false; 0]);
    for (before, name, wanted) in [
        ("Non précisée", "Normale", [true, false, false]),
        ("Normale", "Importante", [true, true, false]),
        ("Importante", "Critique", [true, true, true]),
    ] {
        super::inventory::pick(&mut window, &format!("Criticité : {before}"), name);
        assert_eq!(bars(&window), wanted, "{name}");
    }
}
