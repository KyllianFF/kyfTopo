//! Les réglages gardés d'un lancement à l'autre : le thème, que le menu « ··· » choisit.

use super::*;

const MENU: &str = "Menu de kyfTopo";
const FOLLOW: &str = "Suivre le thème de Windows";

/// Un lancement, avec les réglages de ce dossier, quand Windows est dans ce thème.
fn launch(folder: &Folder, windows: Theme) -> Window {
    let app = App::with(Sample::Siege, "Carte d'essai".to_owned());
    let mut window = mount(builder(Theme::Light, [470.0, 540.0], 1.0), app);
    window.ctx.set_theme(egui::ThemePreference::System);
    window.input_mut().system_theme = Some(windows);
    window.step();
    let ctx = window.ctx.clone();
    window.state_mut().set_settings(&folder.folders(), &ctx);
    window
}

/// Ferme la fenêtre, une fois ses réglages écrits.
fn leave(mut window: Window) {
    window.state_mut().finish_files();
}

/// La même chose, quand ce choix doit être écrit : kyfTopo ne laisse que deux secondes au disque, qui peut en vouloir plus.
fn leave_with(window: Window, folder: &Folder, theme: &str) {
    leave(window);
    let (file, start) = (folder.folders().settings.join("reglages.json"), Instant::now());
    while !std::fs::read_to_string(&file).is_ok_and(|text| text.contains(theme)) {
        assert!(start.elapsed() < super::PATIENCE, "{theme} : jamais écrit");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Presse cette ligne du menu.
fn press(window: &mut Window, line: &str) {
    window.get_by_label(MENU).click();
    window.run();
    window.get_by_role_and_label(Role::MenuItem, line).click();
    window.run();
}

/// Vrai si le menu propose de revenir au thème de Windows.
fn offers_windows(window: &mut Window) -> bool {
    window.get_by_label(MENU).click();
    window.run();
    let is_there = window.query_by_role_and_label(Role::MenuItem, FOLLOW).is_some();
    window.key_press(Key::Escape);
    window.run();
    is_there
}

#[test]
fn le_theme_choisi_revient_au_lancement_suivant() {
    let folder = Folder::new();
    let mut window = launch(&folder, Theme::Light);
    window.run();
    press(&mut window, "Passer au thème foncé");
    assert_eq!(window.ctx.theme(), Theme::Dark);
    leave_with(window, &folder, "dark");

    // Foncé avant même sa première image, et Windows n'y change rien.
    let mut window = launch(&folder, Theme::Light);
    assert_eq!(window.ctx.theme(), Theme::Dark);
    window.run();
    let dark = theme::background(&window.ctx);
    press(&mut window, "Passer au thème clair");
    assert_ne!(theme::background(&window.ctx), dark);
    leave_with(window, &folder, "light");

    let mut window = launch(&folder, Theme::Dark);
    assert_eq!(window.ctx.theme(), Theme::Light);
    press(&mut window, FOLLOW);
    assert_eq!(window.ctx.theme(), Theme::Dark);
    leave_with(window, &folder, "system");
    assert_eq!(launch(&folder, Theme::Dark).ctx.theme(), Theme::Dark);
    assert_eq!(launch(&folder, Theme::Light).ctx.theme(), Theme::Light);
}

/// Sans choix, le thème est celui de Windows, même s'il change en cours de route. Rien ne s'écrit.
#[test]
fn sans_choix_la_fenetre_suit_windows() {
    let folder = Folder::new();
    let mut window = launch(&folder, Theme::Light);
    window.run();
    assert!(!offers_windows(&mut window));
    for theme in [Theme::Dark, Theme::Light] {
        window.input_mut().system_theme = Some(theme);
        window.run();
        assert_eq!(window.ctx.theme(), theme);
    }
    // Choisi, il ne bouge plus ; revenu à Windows, il suit de nouveau.
    press(&mut window, "Passer au thème foncé");
    for theme in [Theme::Dark, Theme::Light] {
        window.input_mut().system_theme = Some(theme);
        window.run();
        assert_eq!(window.ctx.theme(), Theme::Dark);
    }
    assert!(offers_windows(&mut window));
    press(&mut window, FOLLOW);
    assert_eq!(window.ctx.theme(), Theme::Light);
    assert!(!offers_windows(&mut window));

    let other = Folder::new();
    let mut window = launch(&other, Theme::Dark);
    window.run();
    leave(window);
    assert!(!other.folders().settings.exists());
}

/// Le thème choisi est aussi celui de Windows : rien ne change à l'œil, mais il reste à revenir à Windows. Au plan comme à l'accueil.
#[test]
fn un_choix_pareil_a_windows_reste_un_choix() {
    let folder = Folder::new();
    for (windows, line) in [
        (Theme::Dark, "Passer au thème foncé"),
        (Theme::Light, "Passer au thème clair"),
    ] {
        let mut window = launch(&folder, Theme::Light);
        window.run();
        press(&mut window, line);
        window.input_mut().system_theme = Some(windows);
        window.run();
        assert_eq!(window.ctx.theme(), windows);
        assert!(offers_windows(&mut window));
        window.get_by_label("Mes schémas").click();
        window.run();
        assert!(offers_windows(&mut window));
        leave(window);
    }
}

/// Le contraste élevé est celui de Windows : aucun thème ne s'y propose, et celui qui est choisi revient après.
#[test]
fn le_contraste_eleve_passe_avant_le_choix() {
    let folder = Folder::new();
    let mut window = launch(&folder, Theme::Light);
    window.run();
    press(&mut window, "Passer au thème foncé");
    theme::set_contrast(&window.ctx, true);
    window.run();
    assert!(!offers_windows(&mut window));
    window.get_by_label(MENU).click();
    window.run();
    assert!(window.query_by_label_contains("Passer au thème").is_none());
    window.key_press(Key::Escape);
    theme::set_contrast(&window.ctx, false);
    window.run();
    assert_eq!(window.ctx.theme(), Theme::Dark);
}

/// Un disque qui refuse n'empêche pas de changer de thème.
#[test]
fn sans_disque_le_choix_vaut_pour_cette_fenetre() {
    let folder = Folder::new();
    // Un fichier à la place du dossier : rien ne peut s'y écrire.
    let place = folder.folders().settings;
    std::fs::create_dir_all(place.parent().unwrap()).unwrap();
    std::fs::write(&place, b"autre chose").unwrap();
    let mut window = launch(&folder, Theme::Light);
    window.run();
    press(&mut window, "Passer au thème foncé");
    assert_eq!(window.ctx.theme(), Theme::Dark);
    leave(window);
    assert_eq!(std::fs::read(&place).unwrap(), b"autre chose");
    assert_eq!(launch(&folder, Theme::Light).ctx.theme(), Theme::Light);
}

/// Au clavier seul, la ligne s'atteint et se presse.
#[test]
fn la_ligne_se_presse_au_clavier() {
    let folder = Folder::new();
    let mut window = launch(&folder, Theme::Light);
    window.run();
    press(&mut window, "Passer au thème foncé");
    window.get_by_label(MENU).focus();
    window.key_press(Key::Enter);
    window.run();
    for _ in 0..40 {
        if focused(&window).as_deref() == Some(FOLLOW) {
            break;
        }
        window.key_press(Key::ArrowDown);
        window.run();
    }
    assert_eq!(focused(&window).as_deref(), Some(FOLLOW));
    window.key_press(Key::Enter);
    window.run();
    assert_eq!(window.ctx.theme(), Theme::Light);
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::sync::PoisonError;

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_le_menu() {
        let target = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&target).unwrap();
        for (size, chosen, tone) in [
            ([470.0, 540.0], Theme::Light, "etroit-clair"),
            ([1280.0, 600.0], Theme::Dark, "large-fonce"),
        ] {
            let mut app = App::with(Sample::Siege, "Carte d'essai".to_owned());
            app.draw_window(true);
            let mut window = crate::open(builder(chosen, size, 1.0).wgpu(), app);
            settle(&mut window);
            window.get_by_label(MENU).click();
            window.event(Event::PointerGone);
            settle(&mut window);
            let image = window.render().unwrap();
            image.save(target.join(format!("theme-{tone}.png"))).unwrap();
        }
    }
}
