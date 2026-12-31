//! Ce qu'un lecteur d'écran trouve sous le doigt ou le pointeur, et ce qu'il peut atteindre.

use super::add::letters;
use super::modify::{at, click, focused, names_chosen};
use super::*;
use egui::accesskit::Point as Spot;
use egui_kittest::kittest::AccessKitNode;
use std::collections::BTreeMap;

/// Ce que répond Windows à « quel élément est à ce point ? » : le dernier enfant d'abord, comme `accesskit_consumer`.
fn found_at<'a>(node: &AccessKitNode<'a>, at: Spot) -> Option<AccessKitNode<'a>> {
    if node.is_hidden() {
        return None;
    }
    let inside = |child: AccessKitNode<'a>| found_at(&child, child.direct_transform().inverse() * at);
    let found = node.children().rev().find_map(inside);
    found.or_else(|| {
        let is_seen = !matches!(node.role(), Role::GenericContainer | Role::TextRun);
        let holds = node.raw_bounds().is_some_and(|bounds| bounds.contains(at));
        (is_seen && holds).then_some(*node)
    })
}

/// Cherche au milieu de tout ce qui sert à quelque chose. Rend ce qui a été trouvé à sa place.
fn check(window: &Window, scene: &str) -> Vec<String> {
    let root = window.root().accesskit_node();
    let density = f64::from(window.ctx.pixels_per_point());
    // Le panneau où egui dessine chaque élément ; les équipements et les câbles, eux, sont sur le plan.
    let layers: BTreeMap<_, _> = window.ctx.viewport(|viewport| {
        let layers = viewport.prev_pass.widgets.layers();
        let ids =
            layers.flat_map(|(layer, widgets)| widgets.iter().map(|own| (own.id.accesskit_id(), *layer)));
        ids.collect()
    });
    let mut found = Vec::new();
    for node in window.root().children_recursive() {
        let node = node.accesskit_node();
        let is_useful = matches!(
            node.role(),
            Role::Button
                | Role::TextInput
                | Role::CheckBox
                | Role::MenuItem
                | Role::MenuItemRadio
                | Role::ListBoxOption
        );
        // Défilé hors de son panneau, il n'a pas de place à l'écran.
        let Some(place) = node.bounding_box().filter(|_| is_useful) else {
            continue;
        };
        let at = Spot::new(
            f64::midpoint(place.x0, place.x1),
            f64::midpoint(place.y0, place.y1),
        );
        let name = node.label().unwrap_or_default();
        let layer = window
            .ctx
            .layer_id_at(pos2((at.x / density) as f32, (at.y / density) as f32));
        let own = layers
            .get(&node.locate().0)
            .copied()
            .unwrap_or(egui::LayerId::background());
        if layer.is_some_and(|layer| layer != own) {
            // Un autre panneau le cache aux yeux aussi.
            continue;
        }
        let there = found_at(&root, root.transform().inverse() * at);
        let there_name = there.and_then(|there| there.label());
        assert_eq!(
            there.map(|there| there.id()),
            Some(node.id()),
            "{scene} : {name:?} cache {there_name:?}"
        );
        found.push(name);
    }
    found
}

/// Le défaut vu dans la vraie fenêtre : au-dessus d'un bouton, Windows répondait le plan.
#[test]
fn chaque_element_se_trouve_a_sa_place() {
    type Act = fn(&mut Window);
    let scenes: [(&str, &[&str], Act); 7] = [
        ("repos", &["Ajouter", "Chercher un équipement", "Annuler"], |_| {}),
        (
            "catalogue",
            &["Ajouter : Switch administrable", "Famille : Tous"],
            |window| {
                letters(window, "a");
            },
        ),
        (
            "menu des câbles",
            &["Automatique (d'après les ports)", "Fibre multimode"],
            |window| {
                letters(window, "c");
                window.get_all_by_label("Connecter").next().unwrap().click();
            },
        ),
        (
            "ports",
            &["Libres seulement", "Fermer le menu des ports", "Port 1/3, libre"],
            |window| {
                letters(window, "c");
                let floor = at(window, "SW-Etage2");
                click(window, floor, Modifiers::NONE);
                window.run();
                // Des ports défilés passent sous le filtre et sous le bouton du bas.
                window.key_press(Key::End);
                window.run();
                window.key_press(Key::Home);
                window.key_press(Key::ArrowRight);
                window.key_press(Key::ArrowRight);
            },
        ),
        ("équipement choisi", &["Nom de l'équipement"], |window| {
            let core = at(window, "SW-Core");
            click(window, core, Modifiers::NONE);
        }),
        ("clic droit", &["Connecter", "Retirer"], |window| {
            let core = at(window, "SW-Core");
            window.hover_at(core);
            for pressed in [true, false] {
                window.event(button(PointerButton::Secondary, core, pressed));
                window.step();
            }
        }),
        ("recherche", &["SW-Core"], |window| {
            window.get_by_label("Chercher un équipement").focus();
            window.run();
            letters(window, "sw");
        }),
    ];
    for density in [1.0, 1.5] {
        for size in [[470.0, 540.0], [1280.0, 800.0]] {
            for (scene, wanted, act) in scenes {
                let mut window = build(builder(Theme::Light, size, density), Sample::Siege);
                act(&mut window);
                settle(&mut window);
                let scene = format!("{scene}, {size:?}, {density}");
                let found = check(&window, &scene);
                if scene.starts_with("repos") {
                    // Les équipements aussi, tous ceux qu'aucune barre ne cache.
                    let devices = window.state().session().document().devices().iter();
                    let names = devices.map(|device| format!("{}, ", device.name));
                    let seen = names.filter(|name| found.iter().any(|own| own.starts_with(name)));
                    assert!(seen.count() > 8, "{scene} : {found:?}");
                }
                for name in wanted {
                    assert!(
                        found.iter().any(|own| own == name),
                        "{scene} : {name} dans {found:?}"
                    );
                }
            }
        }
    }
}

/// Entre deux boutons d'une barre, c'est la barre que l'on trouve, pas le plan qui est derrière.
#[test]
fn chaque_panneau_a_une_place() {
    let window = window(Sample::Siege);
    let root = window.root().accesskit_node();
    // Les onglets couvrent toute leur rangée : on y trouve un onglet.
    for name in ISLANDS.into_iter().skip(1) {
        let place = area(&window, name);
        let edge = place.left_center() + vec2(2.0, 0.0);
        let found = found_at(&root, Spot::new(edge.x.into(), edge.y.into())).unwrap();
        assert_eq!(found.label().as_deref(), Some(name));
    }
}

/// Un lecteur d'écran trouve tous les équipements à l'écran, dans l'ordre où l'on lit, et agit sur chacun. Tab n'en connaît que
/// trois à la fois.
#[test]
fn chaque_equipement_s_atteint_et_se_choisit_au_lecteur_d_ecran() {
    let mut window = window(Sample::Siege);
    let devices = window.state().session().document().devices().to_vec();
    let nodes = |window: &Window| {
        let nodes = window.root().children_recursive();
        let names = nodes.filter_map(|node| node.accesskit_node().label());
        let known = |name: &String| {
            let mut devices = devices.iter();
            devices.any(|device| name.starts_with(&format!("{}, ", device.name)))
        };
        names.filter(known).collect::<Vec<_>>()
    };
    let all = nodes(&window);
    assert_eq!(all.len(), devices.len(), "{all:?}");
    assert!(all[0].starts_with("Internet, "), "{all:?}");
    for (rank, name) in all.iter().enumerate() {
        // Un sur deux par le clic, l'autre par le clavier donné.
        let node = window.get_by_label(name);
        if rank % 2 == 0 {
            node.click_accesskit();
        } else {
            node.focus();
        }
        window.run();
        let short = name.split(',').next().unwrap();
        assert!(focused(&window).unwrap().starts_with(short), "{name}");
        if rank % 2 == 0 {
            assert_eq!(names_chosen(&window), [short]);
        }
    }
    assert_eq!(nodes(&window).len(), devices.len());
}

/// Une image entière avec un nœud par équipement, sur le plus grand schéma.
#[test]
#[ignore = "ne contrôle rien : une mesure, à lancer seule et en release"]
fn mesurer_les_noeuds() {
    let mut window = window(Sample::Generated(2000));
    let mut times: Vec<_> = (0..200)
        .map(|_| {
            let start = Instant::now();
            window.step();
            start.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    times.sort_by(f64::total_cmp);
    println!("médiane {:.2} ms, 95 % {:.2} ms", times[100], times[190]);
}
