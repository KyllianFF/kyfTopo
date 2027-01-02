//! Choisir, déplacer, supprimer et annuler, dans l'application entière.

use super::*;

#[path = "edges.rs"]
mod edges;

/// Le milieu de l'équipement qui porte ce nom, à l'écran.
pub(crate) fn at(window: &Window, name: &str) -> egui::Pos2 {
    let session = window.state().session();
    let mut devices = session.document().devices().iter();
    let device = devices.find(|device| device.name == name);
    let place = device.and_then(|device| session.place(&device.id));
    assert!(place.is_some(), "{name} n'est pas dans ce schéma");
    let place = place.map_or(Point::default(), |place| place.center());
    pos2(place.x as f32, place.y as f32)
}

pub(crate) fn click(window: &mut Window, pos: egui::Pos2, modifiers: Modifiers) {
    window.event(Event::PointerMoved(pos));
    for pressed in [true, false] {
        let button = PointerButton::Primary;
        window.event_modifiers(
            Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers,
            },
            modifiers,
        );
        window.step();
    }
}

/// Appuie et glisse, sans relâcher.
pub(crate) fn drag(window: &mut Window, from: egui::Pos2, to: egui::Pos2) {
    window.event(Event::PointerMoved(from));
    window.event(button(PointerButton::Primary, from, true));
    window.step();
    for step in 1..=4 {
        window.event(Event::PointerMoved(from + (to - from) * step as f32 / 4.0));
        window.step();
    }
}

pub(crate) fn release(window: &mut Window, pos: egui::Pos2) {
    window.event(button(PointerButton::Primary, pos, false));
    window.step();
}

/// Demande la fermeture, comme la croix de la fenêtre.
pub(crate) fn ask_to_close(window: &mut Window) {
    // Rien ne se garde : sinon, kyfTopo se ferme sans rien demander.
    let nowhere = kyf_desktop::store::Nowhere::new(false);
    window.state_mut().set_store(Box::new(nowhere));
    let info = window.input_mut().viewports.entry(egui::ViewportId::ROOT);
    info.or_default().events.push(egui::ViewportEvent::Close);
    window.step();
}

pub(crate) fn names_chosen(window: &Window) -> Vec<String> {
    let session = window.state().session();
    let chosen = session.selection().iter();
    let devices = chosen.filter_map(|id| session.document().device(id));
    devices.map(|device| device.name.clone()).collect()
}

/// Les textes écrits sur le plan, barres exclues.
pub(crate) fn written(window: &Window) -> Vec<(String, egui::Pos2)> {
    let bars = bars(window);
    let shapes = window.output().shapes.iter();
    let texts = shapes.filter_map(|clipped| match &clipped.shape {
        Shape::Text(text) if bars.iter().any(|bar| bar.contains(text.pos)) => None,
        Shape::Text(text) => Some((text.galley.text().to_owned(), text.pos)),
        _ => None,
    });
    texts.collect()
}

pub(crate) fn focused(window: &Window) -> Option<String> {
    let mut nodes = window.root().children_recursive();
    let node = nodes.find(|node| node.accesskit_node().is_focused())?;
    node.accesskit_node().label()
}

/// Vrai si la fenêtre a envoyé cette commande à la dernière image.
pub(crate) fn sent(window: &Window, command: &egui::ViewportCommand) -> bool {
    let sent = &window.output().viewport_output[&egui::ViewportId::ROOT].commands;
    sent.contains(command)
}

#[test]
fn glisser_dans_le_vide_prend_ce_que_le_cadre_contient() {
    let mut window = window(Sample::Siege);
    let (one, two) = (at(&window, "PC-101"), at(&window, "Borne-Etage1"));
    let from = pos2(one.x - 40.0, one.y - 12.0);
    drag(&mut window, from, two + vec2(12.0, 12.0));
    let ink = theme::color(kyf_scene::theme::Theme::Light, kyf_scene::Token::Selection);
    let frame = window
        .output()
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            Shape::Rect(rect) if rect.stroke == egui::Stroke::new(1.0, ink) => Some(rect.rect),
            _ => None,
        });
    let frame = frame.unwrap();
    assert!((frame.min - from).length() < 0.01 && (frame.max - two).length() < 20.0);
    release(&mut window, two + vec2(12.0, 12.0));
    settle(&mut window);
    assert_eq!(names_chosen(&window), ["PC-101", "Borne-Etage1"]);
    window.get_by_label("2 éléments choisis");
    // La vue n'a pas bougé, et rien n'est à annuler.
    assert_eq!(at(&window, "PC-101"), one);
    assert!(!window.state().session().can_undo());
}

#[test]
fn un_equipement_se_deplace_avec_son_nom_sans_image_vide_ni_saut() {
    for animated in [false, true] {
        let mut window = window(Sample::Siege);
        if animated {
            animate(&mut window);
        }
        let from = at(&window, "PC-101");
        let to = from + vec2(-40.0, 60.0);
        let place = |window: &Window, name: &str| {
            let texts = written(window);
            texts.into_iter().find(|(text, _)| text == name).map(|(_, at)| at)
        };
        let icon = |window: &Window, at: egui::Pos2| {
            let mut pictures = pictures(window).into_iter();
            pictures.any(|(place, _)| (place.center() - at).length() < 6.0)
        };
        let before = written(&window);
        let name = place(&window, "PC-101").unwrap();
        let count = |window: &Window, text: &str| {
            let texts = written(window);
            texts.iter().filter(|(own, _)| own == text).count()
        };
        assert_eq!(count(&window, "U 10"), 2);
        drag(&mut window, from, to);
        // L'aimant a pu l'arrêter un peu avant.
        let pointer = to;
        let to = at(&window, "PC-101");
        assert!((to - pointer).length() < 12.0);
        // Son nom le suit, l'étiquette de son câble s'efface, et aucune autre ne bouge.
        assert!((place(&window, "PC-101").unwrap() - name - (to - from)).length() < 1.5);
        assert!(icon(&window, to) && !icon(&window, from));
        assert_eq!(count(&window, "U 10"), 1);
        for text in ["SW-Core", "Borne-Etage1", "T 20,99", "U 30"] {
            let own = before.iter().find(|(own, _)| own == text).unwrap();
            assert_eq!(place(&window, text), Some(own.1), "{text}");
        }
        release(&mut window, pointer);
        // Jusqu'au nouveau plan, puis une fois arrivé : l'icône et le nom sont là à chaque image.
        let start = Instant::now();
        let mut left = 20;
        while left > 0 {
            assert!(icon(&window, to), "l'icône a disparu");
            assert_eq!(count(&window, "PC-101"), 1);
            assert!(!cables(&window).is_empty(), "les câbles ont disparu");
            assert!((place(&window, "PC-101").unwrap() - name - (to - from)).length() < 1.5);
            if window.state().is_settled() {
                left -= 1;
            }
            assert!(start.elapsed() < Duration::from_secs(60));
            window.step();
        }
        // La petite barre de l'équipement choisi peut couvrir une étiquette.
        window.state_mut().session_mut().select(None);
        settle(&mut window);
        assert_eq!(count(&window, "U 10"), 2);
        assert!(window.state().session().can_undo());
        window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        settle(&mut window);
        assert_eq!(written(&window), before);
        assert!(!window.state().session().can_undo());
    }
}

#[test]
fn echap_ou_une_autre_fenetre_abandonnent_le_geste() {
    for stop in [
        Event::WindowFocused(false),
        Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        },
    ] {
        let mut window = window(Sample::Siege);
        let from = at(&window, "PC-101");
        drag(&mut window, from, from + vec2(80.0, 0.0));
        assert!(window.state().tools().is_busy());
        window.event(stop);
        window.step();
        assert!(!window.state().tools().is_busy());
        release(&mut window, from + vec2(80.0, 0.0));
        settle(&mut window);
        assert_eq!(at(&window, "PC-101"), from);
        assert!(!window.state().session().can_undo());
        // Échap s'est arrêté au geste : le choix reste.
        assert_eq!(names_chosen(&window), ["PC-101"]);
    }
}

#[test]
fn un_appui_sur_une_barre_ne_touche_pas_au_plan() {
    let mut window = window(Sample::Siege);
    let bar = area(&window, "Outils");
    drag(
        &mut window,
        bar.left_center() + vec2(2.0, 0.0),
        pos2(300.0, 300.0),
    );
    assert!(!window.state().tools().is_busy());
    assert!(window.state().tools().frame().is_none());
}

#[test]
fn supprimer_montre_un_message_qui_annule() {
    let mut window = window(Sample::Siege);
    let before = window.state().session().document().clone();
    let core = at(&window, "SW-Core");
    click(&mut window, core, Modifiers::NONE);
    window.key_press(Key::Delete);
    settle(&mut window);
    let said = "SW-Core retiré, avec 5 câbles. Ctrl+Z annule.";
    let node = window.get_by_role_and_label(Role::Status, said);
    assert_eq!(node.accesskit_node().live(), egui::accesskit::Live::Polite);
    let place = area(&window, "Message");
    assert!(place.is_positive() && !place.intersects(area(&window, "Outils")));
    let button = |window: &Window| {
        let mut all = window.query_all_by_label("Annuler").map(|node| node.rect());
        all.find(|rect| place.contains_rect(*rect))
    };
    window.hover_at(button(&window).unwrap().center());
    // Le pointeur dessus : il reste.
    window.run_steps(60 * 7);
    assert!(window.query_by_role_and_label(Role::Status, said).is_some());
    let place = button(&window).unwrap().center();
    click(&mut window, place, Modifiers::NONE);
    settle(&mut window);
    assert_eq!(*window.state().session().document(), before);
    assert!(window.query_by_role_and_label(Role::Status, said).is_none());

    // Sans rien toucher : cinq secondes. Une autre action : tout de suite.
    for acts in [false, true] {
        click(&mut window, core, Modifiers::NONE);
        window.key_press(Key::Delete);
        window.hover_at(pos2(20.0, 300.0));
        window.step();
        window.run_steps(60 * 4);
        assert!(window.query_by_role_and_label(Role::Status, said).is_some());
        if acts {
            window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
            window.run_steps(2);
        } else {
            window.run_steps(75);
        }
        assert!(window.query_by_role_and_label(Role::Status, said).is_none());
        if !acts {
            window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        }
        settle(&mut window);
    }
}

#[test]
fn le_clic_droit_ouvre_le_menu_et_echap_ne_ferme_que_lui() {
    let mut window = window(Sample::Siege);
    let core = at(&window, "SW-Core");
    window.event(Event::PointerMoved(core));
    window.event(button(PointerButton::Secondary, core, true));
    window.step();
    window.event(button(PointerButton::Secondary, core, false));
    window.run();
    assert_eq!(names_chosen(&window), ["SW-Core"]);
    for name in ["Copier", "Dupliquer"] {
        let line = window.get_by_role_and_label(Role::MenuItem, name);
        assert!(!line.accesskit_node().is_disabled(), "{name}");
    }
    window.key_press(Key::Escape);
    window.run();
    assert!(window.query_by_label("Copier").is_none());
    assert_eq!(names_chosen(&window), ["SW-Core"]);

    window.key_press(Key::Menu);
    window.run();
    // Aux flèches, puis Entrée. Une ligne inactive se lit aussi.
    let mut read = Vec::new();
    while read.last().map(String::as_str) != Some("Retirer") {
        window.key_press(Key::ArrowDown);
        window.run();
        read.extend(focused(&window));
        assert!(read.len() < 8, "{read:?}");
    }
    assert!(read.iter().any(|name| name == "Copier"), "{read:?}");
    window.key_press(Key::Enter);
    settle(&mut window);
    let session = window.state().session();
    assert!(
        session
            .document()
            .devices()
            .iter()
            .all(|device| device.name != "SW-Core")
    );
    assert!(window.query_by_label("Retirer").is_none());
}

/// Critère 14 de la spécification.
#[test]
fn ce_qui_se_tape_dans_la_recherche_ne_change_pas_le_schema() {
    let mut window = window(Sample::Siege);
    let before = window.state().session().document().clone();
    let pc = at(&window, "PC-101");
    click(&mut window, pc, Modifiers::NONE);
    seek(&mut window);
    typed(&window, "sw h v");
    for key in [Key::ArrowLeft, Key::ArrowDown, Key::Delete, Key::Backspace] {
        window.key_press(key);
        window.run();
    }
    window.key_press_modifiers(Modifiers::COMMAND, Key::A);
    window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    window.run();
    assert_eq!(*window.state().session().document(), before);
    assert_eq!(names_chosen(&window), ["PC-101"]);
    assert_eq!(window.state().tools().tool(), kyf_app::tools::Tool::Select);
    assert_eq!(at(&window, "PC-101"), pc);
}

/// Critère 15 : tout au clavier, et tout se lit dans l'arbre d'accessibilité.
#[test]
fn choisir_deplacer_supprimer_et_annuler_au_clavier_seul() {
    let mut window = window(Sample::Siege);
    let before = window.state().session().document().clone();
    window.key_press(Key::Tab);
    window.run();
    let first = focused(&window).unwrap();
    window.key_press(Key::Tab);
    window.run();
    let second = focused(&window).unwrap();
    assert_ne!(first, second);
    window.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
    window.run();
    assert_eq!(focused(&window).unwrap(), first);

    window.key_press(Key::Enter);
    window.run();
    let chosen = names_chosen(&window);
    assert_eq!(chosen.len(), 1);
    window.get_by_label(&format!("Équipement choisi : {}", chosen[0]));
    assert!(focused(&window).unwrap().contains(&chosen[0]));

    let from = at(&window, &chosen[0]);
    window.key_press(Key::ArrowRight);
    settle(&mut window);
    assert!(at(&window, &chosen[0]).x > from.x);
    assert!(focused(&window).unwrap().contains(&chosen[0]));
    let undo = |window: &Window| {
        let node = window.get_by_role_and_label(Role::Button, "Annuler");
        !node.accesskit_node().is_disabled()
    };
    assert!(undo(&window));
    window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    settle(&mut window);
    assert_eq!(*window.state().session().document(), before);
    assert!(!undo(&window));

    window.key_press(Key::Delete);
    settle(&mut window);
    assert_eq!(
        window.state().session().document().devices().len() + 1,
        before.devices().len()
    );
    let said = format!("{} retiré", chosen[0]);
    let mut nodes = window.root().children_recursive();
    assert!(nodes.any(|node| {
        let node = node.accesskit_node();
        node.role() == Role::Status && node.label().is_some_and(|label| label.starts_with(&said))
    }));
    drop(nodes);
    window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    settle(&mut window);
    assert_eq!(*window.state().session().document(), before);
}

/// Après le dernier objet, Tab sort du plan vers les barres, sans jamais y rester pris.
#[test]
fn tab_parcourt_tout_le_plan_puis_en_sort() {
    let mut window = window(Sample::Siege);
    let document = window.state().session().document();
    let objects = document.devices().len() + document.links().len();
    let mut seen = Vec::new();
    for _ in 0..=objects {
        window.key_press(Key::Tab);
        window.run();
        seen.push(focused(&window).unwrap());
    }
    // Les outils viennent juste après le plan, puis le pied et l'en-tête.
    assert_eq!(seen.last().unwrap(), "Sélection");
    assert!(window.state().session().current().is_none());
    seen.sort();
    seen.dedup();
    assert!(seen.len() > document_names(&window), "{seen:?}");
    // Et l'on y revient.
    window.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
    window.run();
    assert!(window.state().session().current().is_some());
    // Aucun nœud de trop : trois au plus pour le plan.
    let nodes = window.root().children_recursive().count();
    assert!(nodes < 95, "{nodes}");
}

fn document_names(window: &Window) -> usize {
    window.state().session().document().devices().len()
}

#[test]
fn tous_les_boutons_des_barres_servent() {
    let mut window = build(builder(Theme::Light, [1440.0, 900.0], 1.0), Sample::Siege);
    for name in [
        "Menu de kyfTopo",
        "Mes schémas",
        "Adresses",
        "Revue",
        "Exporter",
        "Présenter",
        "Nouvelle page",
        "Vue\u{a0}: Physique",
        "Légende",
        "Sélection",
        "Ajouter",
        "Connecter",
        "Relation",
        "Zone",
        "Texte",
        "Déplacer le plan",
        "Zoom avant",
        "Zoom arrière",
        "Tout voir",
        "Réorganiser",
        "Affichage",
    ] {
        let node = window.get_by_role_and_label(Role::Button, name);
        assert!(!node.accesskit_node().is_disabled(), "{name}");
    }
    let held = |window: &Window, name: &str| {
        let node = window.get_by_role_and_label(Role::Button, name);
        node.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)
    };
    assert!(held(&window, "Sélection") && !held(&window, "Déplacer le plan"));
    window.get_by_label("Déplacer le plan").click();
    window.run();
    assert!(!held(&window, "Sélection") && held(&window, "Déplacer le plan"));
}

/// Critère 16 : à toutes les tailles, avec le message, rien ne déborde ni ne se recouvre.
#[test]
fn le_message_tient_a_toutes_les_tailles() {
    for size in [
        [470.0, 540.0],
        [619.0, 540.0],
        [620.0, 540.0],
        [979.0, 700.0],
        [980.0, 700.0],
        [1440.0, 900.0],
        [3440.0, 1440.0],
        [640.0, 400.0],
    ] {
        for theme in [Theme::Light, Theme::Dark] {
            let mut window = build(builder(theme, size, 1.0), Sample::Siege);
            let core = at(&window, "SW-Core");
            click(&mut window, core, Modifiers::NONE);
            window.key_press(Key::Delete);
            settle(&mut window);
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size.into());
            let all = ISLANDS.iter().chain(&["Message"]);
            let all: Vec<_> = all.map(|name| (*name, area(&window, name))).collect();
            for (rank, (name, place)) in all.iter().enumerate() {
                assert!(
                    place.is_positive() && screen.contains_rect(*place),
                    "{size:?} {name} {place:?}"
                );
                for (other, taken) in &all[rank + 1..] {
                    assert!(!place.intersects(*taken), "{size:?} : {name} sur {other}");
                }
            }
            // Annuler et Rétablir ne se replient jamais.
            for name in ["Annuler", "Rétablir"] {
                let file = area(&window, TITLE_BAR);
                let mut nodes = window.query_all_by_label(name);
                assert!(
                    nodes.any(|node| file.contains_rect(node.rect())),
                    "{size:?} {name}"
                );
            }
            for node in window.root().children_recursive() {
                let node = node.accesskit_node();
                let Some(place) = node.bounding_box() else {
                    continue;
                };
                let corner = |x: f64, y: f64| pos2(x as f32, y as f32);
                let place = egui::Rect::from_min_max(corner(place.x0, place.y0), corner(place.x1, place.y1));
                assert!(
                    screen.expand(0.5).contains_rect(place),
                    "{size:?} {:?} {place:?}",
                    node.label()
                );
            }
        }
    }
}

/// Ce qui ne tient pas dans une barre est dans un de ses menus : rien ne se perd.
#[test]
fn ce_que_la_barre_ne_montre_pas_est_dans_son_menu() {
    let mut window = build(builder(Theme::Light, [470.0, 540.0], 1.0), Sample::Siege);
    window.get_by_label("Menu de kyfTopo").click();
    window.run();
    for (name, is_soon) in [("Adresses", false), ("Présenter", false), ("Exporter…", false)] {
        let line = window.get_by_role_and_label(Role::MenuItem, name);
        assert_eq!(line.accesskit_node().is_disabled(), is_soon, "{name}");
    }
    window.get_by_label("Passer au thème foncé").click();
    window.run();
    assert_eq!(window.ctx.theme(), Theme::Dark);
    for name in ["Relation", "Zone", "Texte", "Réorganiser", "Affichage"] {
        window.get_by_role_and_label(Role::Button, name);
    }
    // Le pourcentage ouvre les trois pas du zoom.
    for (name, grows) in [("Zoom avant", true), ("Zoom arrière", false)] {
        assert!(window.query_by_role_and_label(Role::Button, name).is_none());
        let zoom = window.state().session().view().zoom;
        let percent = format!("{:.0}\u{a0}%", zoom * 100.0);
        window.get_by_label_contains(&percent).click();
        window.run();
        window.get_by_role_and_label(Role::MenuItem, name).click();
        window.run();
        let now = window.state().session().view().zoom;
        assert!(now != zoom && (now > zoom) == grows, "{name} : {zoom} puis {now}");
    }
    // La légende est dans « Affichage ».
    window.get_by_role_and_label(Role::Button, "Affichage").click();
    window.run();
    window.get_by_role_and_label(Role::MenuItemCheckBox, "Légende");
}

#[test]
fn changer_de_schema_garde_ses_changements_et_ses_annulations() {
    let mut window = window(Sample::Siege);
    let before = window.state().session().document().clone();
    let core = at(&window, "SW-Core");
    click(&mut window, core, Modifiers::NONE);
    window.key_press(Key::Delete);
    window.run();
    let changed = window.state().session().document().clone();
    let lab = Sample::Template(kyf_app::samples::Template::Lab);
    // Le calcul du premier est peut-être encore en route : il ne doit pas arriver dans le second.
    start_model(&mut window, lab);
    settle(&mut window);
    assert_eq!(*window.state().session().document(), lab.document());
    assert!(!window.state().session().can_undo());
    window
        .get_by_label("Nouveau schéma, onglet 1 sur 2, sans fichier")
        .click();
    settle(&mut window);
    assert_eq!(*window.state().session().document(), changed);
    window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    settle(&mut window);
    assert_eq!(*window.state().session().document(), before);
}

#[test]
fn fermer_demande_seulement_si_quelque_chose_serait_perdu() {
    use egui::ViewportCommand::{CancelClose, Close};
    let mut window = window(Sample::Siege);
    ask_to_close(&mut window);
    assert!(!sent(&window, &CancelClose));
    window.run();
    assert!(window.query_by_label("Rester").is_none());

    let mut window = self::window(Sample::Siege);
    let core = at(&window, "SW-Core");
    click(&mut window, core, Modifiers::NONE);
    window.key_press(Key::Delete);
    settle(&mut window);
    for answer in ["Échap", "Rester", "Fermer sans garder"] {
        ask_to_close(&mut window);
        assert!(sent(&window, &CancelClose));
        window.run();
        assert_eq!(focused(&window).as_deref(), Some("Rester"));
        let dialog = window.get_by_role(Role::AlertDialog);
        assert_eq!(
            dialog.accesskit_node().label().as_deref(),
            Some("«\u{a0}Nouveau schéma\u{a0}» n'est pas enregistré")
        );
        // Rien ne se fait dans le plan pendant la question.
        window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        window.run();
        assert!(window.state().session().can_undo());
        if answer == "Échap" {
            window.key_press(Key::Escape);
        } else {
            // Le temps de lire : avant, aucun clic ne répond.
            window.run_steps(36);
            window.get_by_label(answer).click();
        }
        let mut closes = false;
        for _ in 0..4 {
            window.step();
            closes |= sent(&window, &Close);
        }
        assert_eq!(closes, answer == "Fermer sans garder", "{answer}");
        if !closes {
            assert!(window.query_by_label("Rester").is_none(), "{answer}");
        }
    }
    // La réponse est donnée : la fermeture qui suit passe.
    ask_to_close(&mut window);
    assert!(!sent(&window, &CancelClose));
}

#[test]
fn un_calcul_qui_plante_se_dit_et_s_annule() {
    let mut window = window(Sample::Siege);
    window.state_mut().compute_with(|_| panic!("panne voulue"));
    let from = at(&window, "PC-101");
    drag(&mut window, from, from + vec2(60.0, 40.0));
    release(&mut window, from + vec2(60.0, 40.0));
    let said = "Le plan ne peut pas se redessiner avec ce changement. Ctrl+Z annule.";
    let start = Instant::now();
    while window.query_by_role_and_label(Role::Status, said).is_none() {
        assert!(start.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(1));
        window.step();
    }
    // La fenêtre vit : l'équipement est où on l'a mis, et l'annulation rend l'ancien plan.
    assert!((at(&window, "PC-101") - from).length() > 40.0);
    window.state_mut().compute_with(kyf_app::plan::Draft::compute);
    window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    settle(&mut window);
    assert_eq!(at(&window, "PC-101"), from);
    assert!(window.query_by_role_and_label(Role::Status, said).is_none());
}

#[test]
fn en_contraste_eleve_le_choix_a_son_cadre_et_les_couleurs_suivent() {
    let mut window = window(Sample::Siege);
    theme::set_contrast(&window.ctx, true);
    let core = at(&window, "SW-Core");
    click(&mut window, core, Modifiers::NONE);
    settle(&mut window);
    assert_eq!(theme::background(&window.ctx), egui::Color32::BLACK);
    let ink = theme::color(kyf_scene::theme::Theme::Contrast, kyf_scene::Token::Selection);
    let frames = window.output().shapes.iter().filter(|clipped| {
        matches!(&clipped.shape, Shape::Rect(rect) if rect.stroke.color == ink && rect.rect.contains(core))
    });
    assert!(frames.count() >= 2);
    theme::set_contrast(&window.ctx, false);
    window.run();
    assert_ne!(theme::background(&window.ctx), egui::Color32::BLACK);
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::path::PathBuf;
    use std::sync::PoisonError;

    /// Les états de la planche 1A et de ses suivantes, à regarder dans le dossier que nomme `KYFTOPO_CAPTURES`.
    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_modifier() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        type Act = fn(&mut Window);
        let scenes: [(&str, Act); 12] = [
            ("1-barre", |window| {
                let place = window.get_by_label("Connecter").rect().center();
                window.hover_at(place);
                // La bulle attend une demi-seconde.
                window.run_steps(45);
            }),
            ("2-un-choisi", |window| {
                let core = at(window, "SW-Core");
                click(window, core, Modifiers::NONE);
            }),
            ("3-plusieurs", |window| {
                for name in ["SW-Core", "SW-Etage1", "PC-101"] {
                    let place = at(window, name);
                    click(window, place, Modifiers::COMMAND);
                }
            }),
            ("4-cadre", |window| {
                let core = at(window, "SW-Core");
                let zoom = window.state().session().view().zoom as f32;
                drag(
                    window,
                    core + vec2(-240.0, 100.0) * zoom,
                    core + vec2(150.0, 320.0) * zoom,
                );
            }),
            ("5-deplacement", |window| {
                let zoom = window.state().session().view().zoom as f32;
                let place = at(window, "PC-101");
                drag(window, place, place + vec2(88.0, 3.0) * zoom);
            }),
            ("6-message", |window| {
                let core = at(window, "SW-Core");
                click(window, core, Modifiers::NONE);
                window.key_press(Key::Delete);
            }),
            ("7-menu", |window| {
                let core = at(window, "SW-Core");
                window.event(Event::PointerMoved(core));
                window.event(button(PointerButton::Secondary, core, true));
                window.step();
                window.event(button(PointerButton::Secondary, core, false));
            }),
            ("8-fermeture", |window| {
                let core = at(window, "SW-Core");
                click(window, core, Modifiers::NONE);
                window.key_press(Key::Delete);
                window.run();
                ask_to_close(window);
            }),
            ("9-cable", |window| {
                let core = at(window, "SW-Core");
                let zoom = window.state().session().view().zoom as f32;
                click(window, core + vec2(-90.0, 70.0) * zoom, Modifiers::NONE);
                window.event(Event::PointerGone);
            }),
            ("10-clavier", |window| {
                for _ in 0..4 {
                    window.key_press(Key::Tab);
                    window.run();
                }
            }),
            ("11-contraste", |window| {
                theme::set_contrast(&window.ctx, true);
                let core = at(window, "SW-Core");
                click(window, core, Modifiers::NONE);
                window.get_by_label("Menu de kyfTopo").click();
            }),
            ("12-de-loin", |window| {
                window
                    .state_mut()
                    .session_mut()
                    .zoom_to(0.2, Point::new(300.0, 200.0));
                window.key_press_modifiers(Modifiers::COMMAND, Key::A);
            }),
        ];
        for (theme, tone) in [(Theme::Light, "clair"), (Theme::Dark, "fonce")] {
            for size in [[640.0, 400.0], [1200.0, 800.0], [2560.0, 1080.0]] {
                for (name, act) in scenes {
                    let mut window = build(builder(theme, size, 1.0).wgpu(), Sample::Siege);
                    act(&mut window);
                    settle(&mut window);
                    let image = window.render().unwrap();
                    let file = format!("{name}-{tone}-{}x{}.png", size[0], size[1]);
                    image.save(folder.join(file)).unwrap();
                }
            }
        }
    }
}
