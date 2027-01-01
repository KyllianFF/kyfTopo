//! Le menu « Affichage » (planche 2H), dans l'application entière.

use super::add::message;
use super::modify::{click, focused, written};
use super::ports::key;
use super::*;
use kyf_app::display::Level;
use kyf_app::model::{CableShape, Cabling, LabelSettings, VlanLabels};
use kyf_desktop::theme::Palette;

const MENU: &str = "Affichage du plan";
const MIXED: LabelSettings = LabelSettings {
    ports: true,
    vlans: VlanLabels::All,
    addresses: false,
    bundle_speeds: true,
    compact: false,
};

pub(crate) fn with(theme: Theme, size: [f32; 2], labels: LabelSettings) -> Window {
    let mut window = build(builder(theme, size, 1.0), Sample::Siege);
    set(&mut window, labels);
    window
}

pub(crate) fn plain(size: [f32; 2]) -> Window {
    with(Theme::Light, size, LabelSettings::default())
}

/// Le même schéma, avec ces étiquettes, comme s'il s'ouvrait ainsi.
pub(crate) fn set(window: &mut Window, labels: LabelSettings) {
    let session = window.state_mut().session_mut();
    let view = session.view();
    *session = Session::new(session.document().clone().with_labels(labels));
    settle(window);
    window.state_mut().session_mut().set_view(view);
    settle(window);
}

/// L'ouvre à la souris, par son bouton ou par « ··· ».
pub(crate) fn show(window: &mut Window) {
    if bar_button(window, "Affichage").is_none() {
        press(window, "Autres commandes du plan");
    }
    press(window, "Affichage");
    assert!(is_shown(window, MENU));
}

/// Un bouton des barres. Ouvert, son menu porte le même nom.
pub(crate) fn bar_button<'a>(window: &'a Window, name: &'a str) -> Option<egui_kittest::Node<'a>> {
    let mut all = window.query_all_by_label(name);
    all.find(|node| node.accesskit_node().role() == Role::Button)
}

pub(crate) fn press(window: &mut Window, name: &str) {
    let place = match bar_button(window, name) {
        Some(button) => button.rect().center(),
        None => window.get_by_label(name).rect().center(),
    };
    click(window, place, Modifiers::NONE);
    window.run();
    settle(window);
}

fn labels(window: &Window) -> LabelSettings {
    window.state().session().document().labels()
}

fn cabling(window: &Window) -> Cabling {
    window.state().session().document().cabling()
}

/// Les lignes du menu : leur nom, et si elles sont retenues.
fn rows(window: &Window) -> Vec<(String, bool)> {
    let nodes = window.root().children_recursive();
    let rows = nodes.filter_map(|node| {
        let node = node.accesskit_node();
        let is_on = node.toggled() == Some(egui::accesskit::Toggled::True);
        (node.role() == Role::MenuItemRadio).then(|| (node.label().unwrap_or_default(), is_on))
    });
    rows.collect()
}

fn on(window: &Window) -> Vec<String> {
    let rows = rows(window).into_iter().filter(|(_, is_on)| *is_on);
    rows.map(|(name, _)| name).collect()
}

pub(crate) fn undo(window: &mut Window) {
    window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    settle(window);
}

#[test]
fn un_schema_s_ouvre_a_tout_et_chaque_niveau_change_le_plan() {
    let mut window = plain([1280.0, 800.0]);
    window.state_mut().session_mut().zoom_reset();
    settle(&mut window);
    show(&mut window);
    assert_eq!(on(&window), ["Tout, ports dès 150\u{a0}%", "À angle"]);
    let has = |window: &Window, text: &str| written(window).iter().any(|(own, _)| own.contains(text));
    let first = written(&window);
    assert!(has(&window, "SW-Core") && has(&window, "10.0.") && has(&window, "U 10"));
    press(&mut window, "Noms");
    assert!(has(&window, "SW-Core") && !has(&window, "10.0.") && !has(&window, "U 10"));
    // Il reste ouvert, pour comparer.
    assert_eq!(on(&window), ["Noms", "À angle"]);
    assert!(message(&window).contains("Le plan montre les noms."));
    press(&mut window, "Adresses et VLAN");
    assert!(has(&window, "10.0.") && has(&window, "U 10"));
    assert!(message(&window).contains("Le plan montre les adresses et les VLAN."));
    press(&mut window, "Tout, ports dès 150\u{a0}%");
    assert_eq!(labels(&window), LabelSettings::default());
    assert_eq!(written(&window).len(), first.len());
    // Un pas chacun, menu ouvert ; choisir ce qui l'est déjà n'en fait aucun.
    press(&mut window, "Tout, ports dès 150\u{a0}%");
    for level in [Level::Addresses, Level::Names, Level::All] {
        undo(&mut window);
        assert_eq!(Level::of(labels(&window)), Some(level));
        assert!(is_shown(&window, MENU));
    }
    assert!(!window.state().session().can_undo());
    // Rétablir marche aussi, menu ouvert.
    for level in [Level::Names, Level::Addresses, Level::All] {
        window.key_press_modifiers(Modifiers::COMMAND, Key::Y);
        settle(&mut window);
        assert_eq!(Level::of(labels(&window)), Some(level));
        assert!(is_shown(&window, MENU));
    }
}

#[test]
fn de_pres_les_ports_suivent_le_niveau() {
    let mut window = plain([1280.0, 800.0]);
    let center = Point::new(640.0, 400.0);
    window.state_mut().session_mut().zoom_by(3.0, center);
    settle(&mut window);
    let ports = |window: &Window| {
        let texts = written(window).into_iter();
        texts.filter(|(text, _)| text.starts_with("1/")).count()
    };
    assert!(ports(&window) > 0);
    show(&mut window);
    press(&mut window, "Adresses et VLAN");
    assert_eq!(ports(&window), 0);
}

#[test]
fn un_melange_du_fichier_a_sa_ligne_et_revient_en_annulant() {
    let compact = LabelSettings {
        compact: true,
        ..LabelSettings::default()
    };
    for (own, said) in [
        (MIXED, "Tous les VLAN, sans les adresses"),
        (compact, "Étiquettes courtes"),
    ] {
        let mut window = with(Theme::Light, [1280.0, 800.0], own);
        show(&mut window);
        let line = format!("Réglé dans le fichier, {said}");
        assert_eq!(on(&window), [line.as_str(), "À angle"]);
        // La choisir encore ne change rien.
        press(&mut window, &line);
        assert!(!window.state().session().can_undo());
        press(&mut window, "Tout, ports dès 150\u{a0}%");
        assert!(rows(&window).iter().all(|(name, _)| !name.starts_with("Réglé")));
        assert!(!labels(&window).compact);
        assert_eq!(labels(&window).bundle_speeds, own.bundle_speeds);
        undo(&mut window);
        assert_eq!(labels(&window), own);
        assert_eq!(on(&window)[0], line);
    }
}

#[test]
fn la_forme_des_cables_change_d_un_pas_et_garde_le_peigne() {
    let mut window = plain([1280.0, 800.0]);
    let before = cabling(&window);
    show(&mut window);
    press(&mut window, "Courbes");
    let shape = CableShape::Curved;
    assert_eq!(cabling(&window), Cabling { shape, ..before });
    assert!(message(&window).contains("Les câbles sont courbes."));
    assert_eq!(on(&window)[1], "Courbes");
    undo(&mut window);
    assert_eq!(cabling(&window), before);
    assert!(!window.state().session().can_undo());
}

#[test]
fn les_cables_qui_gardent_leurs_ports_se_disent() {
    let mut window = plain([1280.0, 800.0]);
    let session = window.state_mut().session_mut();
    let document = session.document().clone();
    let mut links = document.links().to_vec();
    links[0].shows_ports = Some(true);
    links[1].shows_ports = Some(true);
    let made = kyf_app::model::Document::new("Siège", document.devices().to_vec(), links).unwrap();
    *session = Session::new(made.with_vlans(document.vlans().to_vec()).unwrap());
    settle(&mut window);
    show(&mut window);
    let said = "2 câbles montrent encore leurs ports.";
    assert!(window.query_by_label(said).is_none());
    window.get_by_label("Change le plan, pas ce que le fichier contient.");
    press(&mut window, "Noms");
    window.get_by_label(said);
}

#[test]
fn en_lecture_seule_le_menu_s_ouvre_et_rien_ne_change() {
    let mut window = plain([1280.0, 800.0]);
    window.state_mut().session_mut().freeze(true);
    settle(&mut window);
    let before = window.state().session().document().clone();
    show(&mut window);
    window.get_by_label("Lecture seule\u{a0}: seule la légende se change.");
    assert!(
        window
            .query_by_label("Un câble réglé à part garde la sienne.")
            .is_none()
    );
    let said = message(&window);
    for name in ["Noms", "Adresses et VLAN", "Droits", "Courbes"] {
        press(&mut window, name);
        // La ligne ne répond pas : rien n'est tenté, donc rien n'est refusé.
        assert_eq!(message(&window), said, "{name}");
        assert!(window.get_by_label(name).accesskit_node().is_disabled(), "{name}");
    }
    assert_eq!(*window.state().session().document(), before);
    assert!(!window.state().session().can_undo());
    assert!(is_shown(&window, MENU));
}

#[test]
fn echap_ou_un_clic_ailleurs_le_ferme() {
    let mut window = plain([1280.0, 800.0]);
    show(&mut window);
    key(&mut window, Key::Escape);
    assert!(!is_shown(&window, MENU));
    show(&mut window);
    click(&mut window, pos2(640.0, 300.0), Modifiers::NONE);
    settle(&mut window);
    assert!(!is_shown(&window, MENU));
    // Son bouton l'ouvre, puis le ferme.
    show(&mut window);
    press(&mut window, "Affichage");
    assert!(!is_shown(&window, MENU));
}

/// Les flèches vont d'une ligne à l'autre, Entrée choisit, Échap rend le clavier au bouton.
#[test]
fn le_menu_se_suit_au_clavier() {
    let mut window = plain([1280.0, 800.0]);
    window.get_by_label("Affichage").focus();
    window.run();
    key(&mut window, Key::Enter);
    assert!(is_shown(&window, MENU));
    // Sur ce qui est retenu : Entrée deux fois de suite ne change rien.
    assert_eq!(focused(&window).as_deref(), Some("Tout, ports dès 150\u{a0}%"));
    key(&mut window, Key::ArrowUp);
    assert_eq!(focused(&window).as_deref(), Some("Adresses et VLAN"));
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert_eq!(Level::of(labels(&window)), Some(Level::Addresses));
    assert_eq!(focused(&window).as_deref(), Some("Adresses et VLAN"));
    for _ in 0..2 {
        key(&mut window, Key::ArrowDown);
    }
    assert_eq!(focused(&window).as_deref(), Some("Droits"));
    for (arrow, name) in [
        (Key::ArrowRight, "À angle"),
        (Key::ArrowRight, "Courbes"),
        (Key::ArrowRight, "Courbes"),
        (Key::ArrowLeft, "À angle"),
    ] {
        key(&mut window, arrow);
        assert_eq!(focused(&window).as_deref(), Some(name));
    }
    key(&mut window, Key::Escape);
    assert!(!is_shown(&window, MENU));
    assert_eq!(focused(&window).as_deref(), Some("Affichage"));
}

#[test]
fn dans_une_petite_fenetre_il_se_pose_en_bas() {
    let mut window = plain([470.0, 540.0]);
    assert!(window.query_by_label("Affichage").is_none());
    show(&mut window);
    let place = area(&window, MENU);
    assert_eq!(
        (place.left(), place.right(), place.bottom()),
        (12.0, 458.0, 528.0)
    );
    // La première flèche va à la première ligne : la croix vient en dernier.
    key(&mut window, Key::ArrowDown);
    assert_eq!(focused(&window).as_deref(), Some("Noms"));
    press(&mut window, "Noms");
    assert_eq!(Level::of(labels(&window)), Some(Level::Names));
    assert!(is_shown(&window, MENU));
    press(&mut window, "Fermer");
    assert!(!is_shown(&window, MENU));
    // Au clavier, il s'ouvre sur ce qui est retenu, et rend le clavier d'où il vient.
    window.get_by_label("Autres commandes du plan").focus();
    window.run();
    key(&mut window, Key::Enter);
    for _ in 0..10 {
        if focused(&window).as_deref() == Some("Affichage") {
            break;
        }
        key(&mut window, Key::ArrowDown);
    }
    key(&mut window, Key::Enter);
    window.run();
    assert!(is_shown(&window, MENU));
    assert_eq!(focused(&window).as_deref(), Some("Noms"));
    key(&mut window, Key::Escape);
    assert_eq!(focused(&window).as_deref(), Some("Autres commandes du plan"));
}

/// À toutes les tailles, avec tout ce qu'il peut dire : entier dans la fenêtre, et le bouton du bas dessous.
#[test]
fn le_menu_tient_dans_la_fenetre() {
    for size in [
        [470.0, 540.0],
        [619.0, 540.0],
        [620.0, 540.0],
        [900.0, 590.0],
        [3440.0, 1440.0],
    ] {
        let mut window = with(Theme::Dark, size, MIXED);
        show(&mut window);
        let place = area(&window, MENU);
        let all = window.ctx.content_rect();
        assert!(all.shrink(4.0).contains_rect(place), "{size:?} : {place:?}");
        if size[0] >= 620.0 {
            let tools = area(&window, "Outils");
            assert!(place.bottom() <= tools.top(), "{size:?} : {place:?} {tools:?}");
        }
        for (name, _) in rows(&window) {
            let row = window.get_by_label(&name).rect();
            assert!(place.contains_rect(row), "{size:?} {name}");
        }
    }
}

/// Le magenta ne dit que le clavier.
#[test]
fn rien_n_y_est_magenta_sans_le_clavier() {
    let mut window = plain([1280.0, 800.0]);
    show(&mut window);
    let (place, focus) = (area(&window, MENU), Palette::now(&window.ctx).focus);
    let count = |window: &Window| {
        let shapes = window.output().shapes.iter();
        let rings = shapes.filter(|clipped| match &clipped.shape {
            Shape::Rect(rect) => rect.stroke.color == focus && place.intersects(rect.rect),
            _ => false,
        });
        rings.count()
    };
    assert_eq!(count(&window), 0);
    key(&mut window, Key::ArrowDown);
    assert_eq!(count(&window), 1);
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::path::PathBuf;
    use std::sync::PoisonError;

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_affichage() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        type Act = fn(&mut Window);
        let scenes: [(&str, Act); 6] = [
            ("a1-tout", |window| {
                set(window, LabelSettings::default());
                show(window);
                window.event(Event::PointerGone);
            }),
            ("a6-export", |window| {
                let session = window.state_mut().session_mut();
                let command = Level::Names.command(session.document());
                session.play(&command).unwrap();
                settle(window);
                if window.query_by_label("Exporter…").is_none() {
                    press(window, "Autres commandes");
                }
                press(window, "Exporter…");
                for _ in 0..100 {
                    std::thread::sleep(Duration::from_millis(10));
                    window.step();
                }
            }),
            ("a2-noms", |window| {
                show(window);
                press(window, "Noms");
                window.event(Event::PointerGone);
            }),
            ("a3-fichier", |window| {
                set(window, MIXED);
                show(window);
                window.event(Event::PointerGone);
            }),
            ("a4-lecture-seule", |window| {
                window.state_mut().session_mut().freeze(true);
                show(window);
            }),
            ("a5-clavier", |window| {
                show(window);
                key(window, Key::ArrowDown);
                key(window, Key::ArrowDown);
                key(window, Key::Enter);
                window.event(Event::PointerGone);
            }),
        ];
        let only = std::env::var("KYFTOPO_SCENE").unwrap_or_default();
        for (theme, tone) in [
            (Theme::Light, "clair"),
            (Theme::Dark, "fonce"),
            (Theme::Dark, "contraste"),
        ] {
            for size in [[470.0, 540.0], [900.0, 700.0], [1280.0, 800.0], [3440.0, 1440.0]] {
                for (name, act) in scenes {
                    let file = format!("{name}-{tone}-{}x{}.png", size[0], size[1]);
                    if !only.split(',').all(|part| file.contains(part)) {
                        continue;
                    }
                    let mut window = build(builder(theme, size, 1.0).wgpu(), Sample::Siege);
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
