//! Un schéma que l'on regarde seulement : rien ne propose de le modifier, et chaque refus dit pourquoi.

use super::add::{letters, message};
use super::legend::open_legend;
use super::modify::{at, click, focused, names_chosen};
use super::ports::{click_on, key};
use super::properties::{DRAWER, alt_enter};
use super::swap::choose;
use super::*;

const WHY: &str = "Lecture seule : rien ne se change ici.";
const SIZES: [[f32; 2]; 4] = [[470.0, 540.0], [900.0, 700.0], [1280.0, 800.0], [3440.0, 1440.0]];
/// Ce qui s'ouvre pour modifier.
const PANELS: [&str; 5] = [
    "Équipement choisi",
    "Câble choisi",
    "Catalogue",
    "Insérer",
    "Ports",
];

fn locked(size: [f32; 2]) -> Window {
    let mut window = build(builder(Theme::Light, size, 1.0), Sample::Siege);
    window.state_mut().session_mut().freeze(true);
    settle(&mut window);
    window
}

fn shown(window: &Window) -> Vec<&'static str> {
    PANELS.into_iter().filter(|name| is_shown(window, name)).collect()
}

/// Les boutons posés dans cet îlot.
pub(crate) fn buttons_in(window: &Window, name: &str) -> Vec<String> {
    let place = area(window, name);
    let all = window.query_all_by_role(Role::Button);
    let own = all.filter(|node| place.contains_rect(node.rect()));
    own.filter_map(|node| node.accesskit_node().label()).collect()
}

/// La couleur de ce texte, tel qu'il est peint.
fn inked(window: &Window, text: &str) -> egui::Color32 {
    fn find(shape: &egui::Shape, text: &str) -> Option<egui::Color32> {
        match shape {
            egui::Shape::Vec(all) => all.iter().find_map(|shape| find(shape, text)),
            egui::Shape::Text(own) if own.galley.text() == text => own
                .galley
                .job
                .sections
                .first()
                .map(|section| section.format.color),
            _ => None,
        }
    }
    let mut shapes = window.output().shapes.iter().rev();
    shapes.find_map(|own| find(&own.shape, text)).unwrap()
}

/// Un bouton de la barre du bas : s'il répond, puis ce qu'il dit de plus.
fn tool(window: &Window, name: &str) -> (bool, Option<String>) {
    let tools = area(window, "Outils");
    let mut all = window.query_all_by_role(Role::Button);
    let own = all.find(|node| {
        let is_named = node.accesskit_node().label().as_deref() == Some(name);
        is_named && tools.contains_rect(node.rect())
    });
    let own = own.unwrap();
    let node = own.accesskit_node();
    (!node.is_disabled(), node.data().description().map(str::to_owned))
}

/// Ni petite barre, ni « + » sur un équipement. La barre d'un câble se lit, sans rien qui se presse. Tout revient quand le schéma se modifie de nouveau.
#[test]
fn rien_ne_se_propose_sur_ce_qui_est_choisi() {
    for size in SIZES {
        let mut window = locked(size);
        click_on(&mut window, "SW-Core");
        window.run_steps(30);
        assert_eq!(names_chosen(&window), ["SW-Core"], "{size:?}");
        assert!(shown(&window).is_empty(), "{size:?} {:?}", shown(&window));
        assert!(window.state().tools().grips().is_empty(), "{size:?}");
        choose(&mut window, "SW-Core", "SW-Etage2");
        settle(&mut window);
        assert_eq!(shown(&window), ["Câble choisi"], "{size:?}");
        assert_eq!(
            buttons_in(&window, "Câble choisi"),
            Vec::<String>::new(),
            "{size:?}"
        );
        window.get_by_role_and_label(Role::Label, "SW-Core 1/5 — SW-Etage2 1/25");
        window.get_by_role_and_label(Role::Label, "Fibre multimode");
        assert!(window.state().tools().grips().is_empty(), "{size:?}");
        window.state_mut().session_mut().freeze(false);
        settle(&mut window);
        assert_eq!(shown(&window), ["Câble choisi"], "{size:?}");
        click_on(&mut window, "SW-Core");
        window.run_steps(30);
        assert_eq!(shown(&window), ["Équipement choisi"], "{size:?}");
        // Trop petit, l'équipement n'a pas la place d'un « + ».
        let has_grips = !window.state().tools().grips().is_empty();
        assert!(has_grips || size[0] < 620.0, "{size:?}");
    }
}

/// « Ajouter » et « Connecter » se grisent sans bouger, et disent pourquoi.
#[test]
fn les_outils_qui_modifient_se_grisent_et_disent_pourquoi() {
    for size in SIZES {
        let mut window = locked(size);
        let place = area(&window, "Outils");
        for name in ["Ajouter", "Connecter"] {
            assert_eq!(
                tool(&window, name),
                (false, Some(WHY.to_owned())),
                "{size:?} {name}"
            );
            let at = window.get_by_label(name).rect().center();
            click(&mut window, at, Modifiers::NONE);
            settle(&mut window);
            assert!(shown(&window).is_empty(), "{size:?} {name}");
            assert!(!egui::Popup::is_any_open(&window.ctx), "{size:?} {name}");
            // La bulle, au survol. Un clic l'avait fermée.
            window.event(Event::PointerMoved(pos2(at.x, 300.0)));
            window.run_steps(5);
            window.event(Event::PointerMoved(at));
            window.run_steps(60);
            assert!(window.query_by_label(WHY).is_some(), "{size:?} {name}");
        }
        window.state_mut().session_mut().freeze(false);
        settle(&mut window);
        assert!(tool(&window, "Ajouter").0 && tool(&window, "Connecter").0);
        // « Relation » revient : la barre s'élargit, sans monter ni descendre.
        assert_eq!(area(&window, "Outils").y_range(), place.y_range(), "{size:?}");
    }
}

/// Les touches qui modifient n'ouvrent rien, et le refus se dit.
#[test]
fn les_touches_qui_modifient_repondent() {
    type Act = fn(&mut Window);
    let all: [(&str, Act); 7] = [
        ("a", |window| letters(window, "a")),
        ("c", |window| letters(window, "c")),
        ("/", |window| letters(window, "/")),
        ("F2", |window| key(window, Key::F2)),
        ("Suppr", |window| key(window, Key::Delete)),
        ("Ctrl+D", |window| {
            window.key_press_modifiers(Modifiers::COMMAND, Key::D)
        }),
        ("double clic", |window| {
            let place = at(window, "SW-Core");
            click(window, place, Modifiers::NONE);
            click(window, place, Modifiers::NONE);
        }),
    ];
    for (name, act) in all {
        let mut window = locked([1280.0, 800.0]);
        let before = window.state().session().document().clone();
        click_on(&mut window, "SW-Core");
        window.run_steps(40);
        act(&mut window);
        settle(&mut window);
        assert!(shown(&window).is_empty(), "{name} {:?}", shown(&window));
        assert!(window.state().tools().cable().is_none(), "{name}");
        assert!(window.query_by_label("Nom de l'équipement").is_none(), "{name}");
        assert!(
            message(&window).contains("Lecture seule"),
            "{name} : {}",
            message(&window)
        );
        assert_eq!(*window.state().session().document(), before, "{name}");
    }
}

/// Le clic droit garde « Propriétés » et « Copier », et dit pourquoi il refuse le reste.
#[test]
fn le_clic_droit_grise_ce_qui_modifie() {
    for is_locked in [true, false] {
        let mut window = locked([900.0, 700.0]);
        window.state_mut().session_mut().freeze(is_locked);
        click_on(&mut window, "SW-Core");
        window.key_press_modifiers(Modifiers::SHIFT, Key::F10);
        window.run();
        for (name, changes) in [
            ("Connecter", true),
            ("Propriétés", false),
            ("Copier", false),
            ("Dupliquer", true),
            ("Retirer", true),
        ] {
            let mut lines = window.query_all_by_role(Role::MenuItem);
            let line = lines.find(|line| line.accesskit_node().label().as_deref() == Some(name));
            let line = line.unwrap();
            let node = line.accesskit_node();
            let refuses = is_locked && changes;
            assert_eq!(node.is_disabled(), refuses, "{is_locked} {name}");
            assert_eq!(
                node.data().description(),
                refuses.then_some(WHY),
                "{is_locked} {name}"
            );
        }
        // Le raccourci d'une ligne grisée est gris comme elle.
        for (name, pressed) in [("Connecter", "C"), ("Dupliquer", "Ctrl+D"), ("Retirer", "Suppr")] {
            let is_same = inked(&window, name) == inked(&window, pressed);
            assert_eq!(is_same, is_locked, "{name}");
        }
        assert_ne!(inked(&window, "Copier"), inked(&window, "Ctrl+C"));
        // La raison se lit en bas, sans survoler.
        let said = window.query_by_role_and_label(Role::Label, WHY);
        assert_eq!(said.is_some(), is_locked);
        let last = window.get_by_role_and_label(Role::MenuItem, "Retirer").rect();
        assert!(said.is_none_or(|said| said.rect().top() >= last.bottom()));
        // Sur une ligne.
        let said = window.query_by_role_and_label(Role::Label, WHY);
        assert!(said.is_none_or(|said| said.rect().height() < 30.0));
    }
}

/// Annuler et rétablir changeraient le schéma : ils se grisent avec le reste.
#[test]
fn annuler_se_grise_aussi() {
    let mut window = build(builder(Theme::Light, [1280.0, 800.0], 1.0), Sample::Siege);
    click_on(&mut window, "PC-101");
    key(&mut window, Key::Delete);
    settle(&mut window);
    let undo = |window: &Window| {
        let steps = area(window, FOOT);
        let all = window.query_all_by_role(Role::Button);
        let mut all = all.filter(|node| steps.contains_rect(node.rect()));
        !all.next().unwrap().accesskit_node().is_disabled()
    };
    assert!(undo(&window));
    window.state_mut().session_mut().freeze(true);
    settle(&mut window);
    assert!(!undo(&window));
    window.state_mut().session_mut().freeze(false);
    settle(&mut window);
    assert!(undo(&window));
}

/// Le fichier se verrouille pendant que l'on ajoute, que l'on relie ou que l'on choisit un port : ce qui était ouvert se range.
#[test]
fn ce_qui_etait_ouvert_se_range() {
    type Act = fn(&mut Window);
    let all: [(&str, Act); 4] = [
        ("catalogue", |window| letters(window, "a")),
        ("ligne", |window| letters(window, "/")),
        ("câble", |window| letters(window, "c")),
        ("ports", |window| {
            choose(window, "SW-Core", "SW-Etage2");
            settle(window);
            let mut all = window.query_all_by_role(Role::Button);
            let port = all.find(|node| {
                let label = node.accesskit_node().label().unwrap_or_default();
                label.starts_with("Port de SW-Core")
            });
            port.unwrap().click();
        }),
    ];
    for (name, act) in all {
        let mut window = build(builder(Theme::Light, [1280.0, 800.0], 1.0), Sample::Siege);
        act(&mut window);
        settle(&mut window);
        let is_busy = |window: &Window| !shown(window).is_empty() || window.state().tools().cable().is_some();
        assert!(is_busy(&window), "{name}");
        let before = window.state().session().document().clone();
        window.state_mut().session_mut().freeze(true);
        settle(&mut window);
        // Le câble choisi se lit encore.
        let left: &[&str] = if name == "ports" { &["Câble choisi"] } else { &[] };
        assert_eq!(shown(&window), left, "{name}");
        assert!(window.state().tools().cable().is_none(), "{name}");
        assert!(window.state().tools().asks().is_none(), "{name}");
        assert_eq!(*window.state().session().document(), before);
    }
}

/// Choisir, chercher, copier, ouvrir les propriétés, montrer la légende et exporter restent possibles.
#[test]
fn regarder_reste_possible() {
    let mut window = locked([1280.0, 800.0]);
    window.key_press_modifiers(Modifiers::COMMAND, Key::F);
    window.run();
    letters(&mut window, "pc-201");
    window.run();
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert_eq!(names_chosen(&window), ["PC-201"]);
    assert!(focused(&window).unwrap().starts_with("PC-201"));
    window.event(Event::Copy);
    window.step();
    let mut commands = window.output().platform_output.commands.iter();
    assert!(commands.any(|command| matches!(command, egui::OutputCommand::CopyText(_))));
    alt_enter(&mut window);
    assert!(is_shown(&window, DRAWER));
    window.get_by_label("Fermer les propriétés").click();
    window.run();
    open_legend(&mut window);
    assert!(is_shown(&window, "Légende"));
    let export = window.get_by_role_and_label(Role::Button, "Exporter");
    assert!(!export.accesskit_node().is_disabled());
}

/// Un schéma vide que l'on ne peut pas remplir n'invite pas à « Ajouter ».
#[test]
fn vide_il_n_invite_pas_a_ajouter() {
    let mut window = build(builder(Theme::Light, [1280.0, 800.0], 1.0), Sample::Empty);
    let invites = |window: &Window| {
        let mut nodes = window.root().children_recursive();
        nodes.any(|node| {
            let node = node.accesskit_node();
            let text = node.label().or(node.value()).unwrap_or_default();
            text.starts_with("Commencez par")
        })
    };
    assert!(invites(&window));
    window.state_mut().session_mut().freeze(true);
    settle(&mut window);
    assert!(!invites(&window));
}

#[cfg(windows)]
mod images {
    use super::super::swap::{bundled, long_names, replace};
    use super::*;
    use std::path::PathBuf;
    use std::sync::PoisonError;

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_lecture_seule() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        type Act = fn(&mut Window);
        let scenes: [(&str, Act); 6] = [
            ("l1-equipement", |window| click_on(window, "SW-Core")),
            ("l2-cable", |window| choose(window, "SW-Core", "SW-Etage2")),
            ("l5-faisceau", |window| {
                choose(window, "SW-Core", "SW-Etage2");
                bundled(window, 2);
                window.state_mut().session_mut().freeze(true);
                settle(window);
                let button = window.get_by_role_and_label(Role::Button, "2 câbles").rect();
                click(window, button.center(), Modifiers::NONE);
                window.event(Event::PointerGone);
            }),
            ("l6-noms-longs", |window| {
                choose(window, "SW-Core", "SW-Etage2");
                replace(window, long_names);
                window.state_mut().session_mut().freeze(true);
            }),
            ("l3-bulle", |window| {
                let place = window.get_by_label("Ajouter").rect().center();
                window.event(Event::PointerMoved(place));
                window.run_steps(60);
            }),
            ("l4-clic-droit", |window| {
                click_on(window, "SW-Core");
                window.key_press_modifiers(Modifiers::SHIFT, Key::F10);
                window.run();
            }),
        ];
        let only = std::env::var("KYFTOPO_SCENE").unwrap_or_default();
        for (theme, tone) in [
            (Theme::Light, "clair"),
            (Theme::Dark, "fonce"),
            (Theme::Dark, "contraste"),
        ] {
            for size in [[470.0, 540.0], [900.0, 700.0], [1280.0, 800.0]] {
                for (name, act) in scenes {
                    let file = format!("{name}-{tone}-{}x{}.png", size[0], size[1]);
                    if !only.split(',').all(|part| file.contains(part)) {
                        continue;
                    }
                    let mut window = build(builder(theme, size, 1.0).wgpu(), Sample::Siege);
                    window.state_mut().draw_window(true);
                    window.state_mut().session_mut().freeze(true);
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
