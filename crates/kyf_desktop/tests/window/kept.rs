//! Le tiroir des propriétés et les fichiers : ce qui s'y tape est dans le fichier, et rien n'y change en lecture seule.

use super::super::modify::focused;
use super::super::port_addresses::drawn;
use super::super::ports::{click_on, key};
use super::super::properties::{alt_enter, enter, is_open, tab, unfold_size, value};
use super::*;

/// Le siège, dans un fichier protégé.
fn locked() -> Bench {
    locked_in(builder(Theme::Light, [1280.0, 800.0], 1.0))
}

fn locked_in(builder: HarnessBuilder<App>) -> Bench {
    let mut bench = Bench::with(builder, Sample::Empty);
    let path = bench.file("Protege.kyftopo", Sample::Siege.document());
    bench.folder.lock("Protege.kyftopo", true);
    bench.open(&[&path]);
    assert!(matches!(state(&bench.window), State::ReadOnly(_)));
    settle(&mut bench.window);
    bench
}

/// Fonctionnel 5 : une adresse tapée puis Ctrl+S, sans quitter le champ, est dans le fichier. Le champ garde le clavier.
#[test]
fn une_adresse_tapee_est_dans_le_fichier() {
    let mut bench = Bench::with(builder(Theme::Light, [1280.0, 800.0], 1.0), Sample::Siege);
    let path = bench.folder.at("Siege.kyftopo");
    bench.save_as(&path);
    click_on(&mut bench.window, "PC-101");
    alt_enter(&mut bench.window);
    tab(&mut bench.window, "Réseau");
    enter(&mut bench.window, "Adresse de gestion");
    letters(&mut bench.window, "10.0.10.44");
    bench.key(CONTROL, Key::S);
    bench.until("enregistrer", |window| {
        message(window).contains("est enregistré.")
    });
    let saved = read(&path);
    let own = saved
        .devices()
        .iter()
        .find(|device| device.name == "PC-101")
        .unwrap();
    assert_eq!(own.address.as_deref(), Some("10.0.10.44"));
    assert_eq!(focused(&bench.window).as_deref(), Some("Adresse de gestion"));
    assert_eq!(value(&bench.window, "Adresse de gestion"), "10.0.10.44");
}

/// La croix de la fenêtre garde d'abord la saisie : elle est dans le fichier.
#[test]
fn une_adresse_tapee_puis_la_croix_est_dans_le_fichier() {
    use egui::ViewportCommand::Close;
    let mut bench = Bench::with(builder(Theme::Light, [1280.0, 800.0], 1.0), Sample::Siege);
    let path = bench.folder.at("Siege.kyftopo");
    bench.save_as(&path);
    click_on(&mut bench.window, "PC-101");
    alt_enter(&mut bench.window);
    tab(&mut bench.window, "Réseau");
    enter(&mut bench.window, "Adresse de gestion");
    letters(&mut bench.window, "10.0.10.45");
    close(&mut bench.window);
    if !sent(&bench.window, &Close) {
        bench.until("se fermer", |window| sent(window, &Close));
    }
    bench.window.state_mut().finish_files();
    let saved = read(&path);
    let mut devices = saved.devices().iter();
    let own = devices.find(|device| device.name == "PC-101").unwrap();
    assert_eq!(own.address.as_deref(), Some("10.0.10.45"));
}

/// L'adresse d'un port aussi : tapée puis Ctrl+S, elle est dans le fichier, et se relit dans sa rangée.
#[test]
fn l_adresse_d_un_port_est_dans_le_fichier() {
    let mut bench = Bench::with(builder(Theme::Light, [1280.0, 800.0], 1.0), Sample::Siege);
    let path = bench.folder.at("Siege.kyftopo");
    bench.save_as(&path);
    click_on(&mut bench.window, "PC-101");
    alt_enter(&mut bench.window);
    tab(&mut bench.window, "Réseau");
    enter(&mut bench.window, "Adresse du port Ethernet");
    bench.window.key_press_modifiers(CONTROL, Key::A);
    bench.window.step();
    letters(&mut bench.window, "10.0.10.46/24");
    bench.key(CONTROL, Key::S);
    bench.until("enregistrer", |window| {
        message(window).contains("est enregistré.")
    });
    let saved = read(&path);
    let own = saved.devices().iter().find(|device| device.name == "PC-101");
    let port = own
        .unwrap()
        .interfaces
        .iter()
        .find(|port| port.name == "Ethernet");
    assert_eq!(port.unwrap().address.as_deref(), Some("10.0.10.46/24"));
    assert_eq!(
        focused(&bench.window).as_deref(),
        Some("Adresse du port Ethernet")
    );
}

/// En lecture seule, tout se lit et se copie, rien ne change.
#[test]
fn en_lecture_seule_rien_ne_change() {
    let mut bench = locked();
    let window = &mut bench.window;
    let before = window.state().session().document().clone();
    click_on(window, "SW-Core");
    alt_enter(window);
    assert!(
        window
            .query_by_label("Lecture seule : rien ne se change ici.")
            .is_some()
    );
    enter(window, "Nom");
    typed(window, "zz");
    window.event(Event::Paste("collé".to_owned()));
    window.event(Event::Cut);
    window.run();
    key(window, Key::Backspace);
    window.key_press_modifiers(Modifiers::COMMAND, Key::A);
    window.run();
    window.event(Event::Copy);
    window.step();
    let copied = window
        .output()
        .platform_output
        .commands
        .iter()
        .any(|command| matches!(command, egui::OutputCommand::CopyText(text) if text == "SW-Core"));
    assert!(copied);
    window.run();
    unfold_size(window, "Normal");
    let large = window.get_by_role_and_label(Role::RadioButton, "Grand");
    assert!(large.accesskit_node().is_disabled());
    window.get_by_label("Actions sur l'équipement").click();
    window.run();
    for (name, is_ready) in [
        ("Verrouiller sa place", false),
        ("Copier", true),
        ("Dupliquer", false),
        ("Retirer", false),
    ] {
        let mut lines = window.query_all_by_role(Role::MenuItem);
        let line = lines.find(|line| {
            line.accesskit_node()
                .label()
                .unwrap_or_default()
                .starts_with(name)
        });
        assert_eq!(line.unwrap().accesskit_node().is_disabled(), !is_ready, "{name}");
    }
    key(window, Key::Escape);
    tab(window, "Réseau");
    enter(window, "Adresse de gestion");
    typed(window, "1");
    key(window, Key::Enter);
    assert_eq!(*window.state().session().document(), before);
    assert!(!window.state().session().can_undo());
    // Les adresses des ports se lisent, sans croix ni bouton.
    click_on(window, "PC-101");
    window.run();
    // Un exemple se lirait comme une adresse.
    let drawn = drawn(window);
    assert!(drawn.contains(&"Aucune".to_owned()), "{drawn:?}");
    assert!(!drawn.iter().any(|text| text.starts_with("Exemple")), "{drawn:?}");
    let address = value(window, "Adresse du port Ethernet");
    assert_eq!(address, "10.0.10.101/24");
    enter(window, "Adresse du port Ethernet");
    typed(window, "1");
    key(window, Key::Enter);
    assert_eq!(value(window, "Adresse du port Ethernet"), address);
    assert!(window.query_by_label("Retirer l'adresse de Ethernet").is_none());
    assert!(window.query_by_label("Donner une adresse à un port…").is_none());
    assert_eq!(*window.state().session().document(), before);
    bench.folder.lock("Protege.kyftopo", false);
}

/// Le schéma passe en lecture seule pendant la frappe : rien n'est écrit, c'est dit, et la saisie se copie.
#[test]
fn une_saisie_rattrapee_par_la_lecture_seule_se_copie() {
    let mut bench = locked();
    let window = &mut bench.window;
    let document = Sample::Siege.document();
    let locked = std::mem::replace(window.state_mut().session_mut(), Session::new(document));
    window.key_press_modifiers(CONTROL, Key::Num1);
    window.run();
    settle(window);
    let before = window.state().session().document().clone();
    click_on(window, "PC-101");
    alt_enter(window);
    tab(window, "Réseau");
    enter(window, "Adresse de gestion");
    letters(window, "10.0.0.5");
    *window.state_mut().session_mut() = locked;
    window.run();
    assert!(!is_open(window));
    assert_eq!(*window.state().session().document(), before);
    let said = "« 10.0.0.5 » n'a pas été gardé : lecture seule.";
    assert!(message(window).contains(said), "{}", message(window));
    window.get_by_label("Copier").click();
    let copies = |window: &Window| {
        let mut commands = window.output().platform_output.commands.iter();
        commands.any(|command| matches!(command, egui::OutputCommand::CopyText(text) if text == "10.0.0.5"))
    };
    let copied = (0..6).any(|_| {
        window.step();
        copies(window)
    });
    assert!(copied);
    bench.folder.lock("Protege.kyftopo", false);
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::sync::PoisonError;

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_le_tiroir_en_lecture_seule() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        for (theme, tone) in [
            (Theme::Light, "clair"),
            (Theme::Dark, "fonce"),
            (Theme::Dark, "contraste"),
        ] {
            for size in [[470.0, 540.0], [620.0, 540.0], [900.0, 700.0]] {
                for part in ["Général", "Réseau"] {
                    let mut bench = locked_in(builder(theme, size, 1.0).wgpu());
                    let window = &mut bench.window;
                    window.state_mut().draw_window(true);
                    theme::set_contrast(&window.ctx, tone == "contraste");
                    click_on(window, "PC-101");
                    alt_enter(window);
                    tab(window, part);
                    settle(window);
                    let name = if part == "Réseau" { "reseau" } else { "general" };
                    let file = format!("f-lecture-seule-{name}-{tone}-{}x{}.png", size[0], size[1]);
                    window.render().unwrap().save(folder.join(file)).unwrap();
                    bench.folder.lock("Protege.kyftopo", false);
                }
            }
        }
    }
}
