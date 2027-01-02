//! La page « Paramètres » (planche 4A) : comment l'on y va, ce que chaque réglage change, et comment l'on en revient.

use super::*;
use crate::modify::names_chosen;
use kyf_app::settings::LAST_WAIT;

const NAME: &str = "Paramètres";

/// Une fenêtre avec les réglages de ce dossier.
fn launch(folder: &Folder, size: [f32; 2], theme: Theme, app: App) -> Window {
    let mut window = mount(builder(theme, size, 1.0), app);
    let ctx = window.ctx.clone();
    window.state_mut().set_settings(&folder.folders(), &ctx);
    window.run();
    window
}

fn with_model() -> App {
    App::with(Sample::Siege, "Carte d'essai".to_owned())
}

/// Ouvre la page au clavier.
fn enter(window: &mut Window) {
    window.key_press_modifiers(CONTROL, Key::Comma);
    window.run();
    assert!(window.state().is_in_settings());
}

/// Va à cette catégorie.
fn go(window: &mut Window, category: &str) {
    window.get_by_role_and_label(Role::Tab, category).click();
    window.run();
}

fn bench(size: [f32; 2]) -> Bench {
    let mut bench = Bench::with(builder(Theme::Light, size, 1.0), Sample::Siege);
    keep(&mut bench);
    bench
}

/// Donne à cette fenêtre les réglages de son dossier.
fn keep(bench: &mut Bench) {
    let (folders, ctx) = (bench.folder.folders(), bench.window.ctx.clone());
    bench.window.state_mut().set_settings(&folders, &ctx);
    settle(&mut bench.window);
}

fn press(window: &mut Window, role: Role, name: &str) {
    window.get_by_role_and_label(role, name).click();
    window.run();
}

fn has(window: &Window, name: &str) -> bool {
    window.query_all_by_label(name).next().is_some()
}

/// La question posée.
#[track_caller]
fn asks(window: &Window, title: &str) {
    assert!(
        window.query_by_role_and_label(Role::AlertDialog, title).is_some(),
        "{title}"
    );
}

/// Vrai si ce choix est retenu.
fn is_on(window: &Window, role: Role, name: &str) -> bool {
    let node = window.get_by_role_and_label(role, name);
    let node = node.accesskit_node();
    node.toggled() == Some(egui::accesskit::Toggled::True) || node.is_selected() == Some(true)
}

/// Ctrl+virgule mène à la page, « ← », Échap ou Ctrl+virgule en reviennent : même endroit, même zoom, même choix, rien de modifié.
#[test]
fn la_page_s_ouvre_et_rend_le_plan_tel_quel() {
    let mut window = mount(builder(Theme::Light, [1280.0, 800.0], 1.0), with_model());
    settle(&mut window);
    let core = at(&window, "SW-Core");
    click(&mut window, core, Modifiers::NONE);
    window.key_press_modifiers(CONTROL, Key::Plus);
    settle(&mut window);
    let state = |window: &Window| {
        let app = window.state();
        (
            app.session().view(),
            app.session().selection().to_vec(),
            app.session().document().clone(),
        )
    };
    let before = state(&window);
    for way in 0..3 {
        enter(&mut window);
        assert!(has(&window, NAME));
        assert_eq!(focused(&window).as_deref(), Some("Apparence"));
        match way {
            0 => window.key_press(Key::Escape),
            1 => window.get_by_role_and_label(Role::Button, "Retour").click(),
            _ => window.key_press_modifiers(CONTROL, Key::Comma),
        }
        window.run();
        assert!(!window.state().is_in_settings());
        assert!(state(&window) == before, "par {way}");
    }
}

/// « Paramètres » est dans « ··· », et l'accueil a aussi sa roue. On revient là d'où l'on vient.
#[test]
fn le_menu_et_l_accueil_y_menent() {
    for size in [[1280.0, 800.0], [470.0, 540.0]] {
        let mut bench = bench(size);
        let window = &mut bench.window;
        press(window, Role::Button, "Menu de kyfTopo");
        press(window, Role::MenuItem, NAME);
        assert!(window.state().is_in_settings());
        press(window, Role::Button, "Retour");
        assert!(!window.state().is_in_settings() && !window.state().is_home());
        bench.go_home();
        let window = &mut bench.window;
        window.run();
        press(window, Role::Button, NAME);
        assert!(window.state().is_in_settings());
        // La marque ramène à l'accueil, même si c'est lui qui est derrière.
        press(window, Role::Button, "Mes schémas");
        assert!(window.state().is_home() && !window.state().is_in_settings());
        press(window, Role::Button, "Menu de kyfTopo");
        press(window, Role::MenuItem, NAME);
        window.key_press(Key::Escape);
        window.run();
        assert!(window.state().is_home() && !window.state().is_in_settings());
    }
}

/// Ouverte par le menu au clavier, la page rend le clavier au bouton du menu.
#[test]
fn le_clavier_revient_d_ou_il_vient() {
    let mut window = mount(builder(Theme::Light, [1280.0, 800.0], 1.0), with_model());
    settle(&mut window);
    window.get_by_label("Menu de kyfTopo").focus();
    window.run();
    window.key_press(Key::Enter);
    window.run();
    for _ in 0..30 {
        if focused(&window).as_deref() == Some(NAME) {
            break;
        }
        window.key_press(Key::ArrowDown);
        window.run();
    }
    window.key_press(Key::Enter);
    window.run();
    assert!(window.state().is_in_settings());
    assert_eq!(focused(&window).as_deref(), Some("Apparence"));
    window.key_press(Key::Escape);
    window.run();
    assert_eq!(focused(&window).as_deref(), Some("Menu de kyfTopo"));
}

/// Échap revient d'un cran : la recherche, les licences, puis la page.
#[test]
fn echap_revient_d_un_cran() {
    let mut window = mount(builder(Theme::Light, [1280.0, 800.0], 1.0), with_model());
    settle(&mut window);
    enter(&mut window);
    window.key_press_modifiers(CONTROL, Key::F);
    window.run();
    assert_eq!(focused(&window).as_deref(), Some("Chercher un réglage"));
    typed(&window, "grille");
    window.run();
    assert!(has(&window, "Résultats") && has(&window, "Grille") && !has(&window, "Thème"));
    typed(&window, "zéphyr");
    window.run();
    assert!(shows(&window, "Aucun réglage ne correspond."));
    window.key_press(Key::Escape);
    window.run();
    assert!(window.state().is_in_settings() && !has(&window, "Résultats"));
    assert_eq!(focused(&window).as_deref(), Some("Chercher un réglage"));
    go(&mut window, "À propos");
    press(&mut window, Role::Button, "Lire…");
    assert!(shows(&window, "MIT License"));
    window.key_press(Key::Escape);
    window.run();
    assert!(window.state().is_in_settings() && !shows(&window, "MIT License"));
    window.key_press(Key::Escape);
    window.run();
    assert!(!window.state().is_in_settings());
}

/// Tout se fait au clavier : les flèches vont d'une catégorie à l'autre, puis d'un choix à l'autre, et Espace choisit.
#[test]
fn tout_se_regle_au_clavier() {
    let mut window = mount(builder(Theme::Light, [1280.0, 800.0], 1.0), with_model());
    settle(&mut window);
    enter(&mut window);
    window.key_press(Key::ArrowDown);
    window.run();
    assert_eq!(focused(&window).as_deref(), Some("Plan"));
    assert!(is_on(&window, Role::Tab, "Plan"));
    window.key_press(Key::End);
    window.run();
    assert_eq!(focused(&window).as_deref(), Some("À propos"));
    window.key_press(Key::Home);
    window.run();
    for _ in 0..12 {
        if focused(&window).as_deref() == Some("Comme Windows") {
            break;
        }
        window.key_press(Key::Tab);
        window.run();
    }
    for _ in 0..2 {
        window.key_press(Key::ArrowRight);
        window.run();
    }
    assert_eq!(focused(&window).as_deref(), Some("Foncé"));
    window.key_press(Key::Space);
    window.run();
    assert_eq!(window.ctx.theme(), Theme::Dark);
}

/// Chaque réglage change quelque chose tout de suite, et se retrouve au lancement suivant.
#[test]
fn chaque_reglage_a_un_effet_et_se_garde() {
    let folder = Folder::new();
    let mut window = launch(&folder, [1280.0, 800.0], Theme::Light, with_model());
    settle(&mut window);
    enter(&mut window);
    press(&mut window, Role::RadioButton, "Foncé");
    press(&mut window, Role::RadioButton, "115\u{a0}%");
    press(&mut window, Role::RadioButton, "Aucune");
    assert_eq!(window.ctx.theme(), Theme::Dark);
    assert!((window.ctx.zoom_factor() - 1.15).abs() < 0.001);
    assert!(window.ctx.global_style().animation_time == 0.0);
    go(&mut window, "Plan");
    press(&mut window, Role::Switch, "Grille");
    press(&mut window, Role::Switch, "Aimantation");
    press(&mut window, Role::RadioButton, "Courbes");
    press(&mut window, Role::RadioButton, "Noms");
    go(&mut window, "Fichiers et sécurité");
    press(&mut window, Role::CheckBox, "Adresses");
    let now = window.state().settings().clone();
    // Un schéma neuf suit les deux réglages du plan.
    window.key_press_modifiers(CONTROL, Key::N);
    window.run();
    assert!(!window.state().is_in_settings());
    let look = |document: &Document| {
        let level = kyf_app::display::Level::of(document.labels());
        (document.cabling().shape, level)
    };
    let wanted = (now.look.shape, Some(now.look.level));
    assert_eq!(look(window.state().session().document()), wanted);
    assert_ne!(look(&Document::default()), wanted);
    window.state_mut().finish_files();
    let window = launch(&folder, [1280.0, 800.0], Theme::Light, with_model());
    assert!(*window.state().settings() == now);
    assert!(now.hidden.addresses && !now.hidden.names && !now.has_grid && !now.snaps);
    assert_eq!(window.ctx.theme(), Theme::Dark);
}

/// Sans quadrillage, le plan perd ce dessin-là et rien d'autre. Sans aimantation, un équipement suit la souris au pixel près.
#[test]
fn la_grille_et_l_aimantation_se_voient_sur_le_plan() {
    let mut window = mount(builder(Theme::Light, [1280.0, 800.0], 1.0), with_model());
    settle(&mut window);
    let shapes = |window: &Window| window.output().shapes.len();
    // De combien l'équipement a bougé, en pixels d'écran et en pas de grille.
    let moved = |window: &mut Window| {
        let from = at(window, "SW-Core");
        drag(window, from, from + egui::vec2(33.0, 27.0));
        let session = window.state().session();
        let (by, zoom) = (session.dragged().unwrap(), session.view().zoom);
        window.key_press(Key::Escape);
        window.step();
        release(window, from);
        settle(window);
        (by.x * zoom, by.x / 10.0)
    };
    let (_, steps) = moved(&mut window);
    // Le nombre de la Revue est déjà là : il ne compte pas dans ce qui change.
    rest(&mut window);
    assert!((steps - steps.round()).abs() < 1e-6, "{steps}");
    window.event(Event::PointerGone);
    settle(&mut window);
    let before = shapes(&window);
    enter(&mut window);
    go(&mut window, "Plan");
    press(&mut window, Role::Switch, "Grille");
    press(&mut window, Role::Switch, "Aimantation");
    window.key_press(Key::Escape);
    window.event(Event::PointerGone);
    settle(&mut window);
    assert_eq!(shapes(&window) + 1, before);
    let (pixels, _) = moved(&mut window);
    // À l'unité du plan près.
    assert!((pixels - 33.0).abs() < 0.6, "{pixels}");
}

/// Une fenêtre trop petite pour le texte choisi le montre moins grand, le dit, et garde le choix.
#[test]
fn un_grand_texte_ne_coupe_pas_une_petite_fenetre() {
    let folder = Folder::new();
    let mut window = launch(&folder, [620.0, 700.0], Theme::Light, with_model());
    settle(&mut window);
    enter(&mut window);
    go(&mut window, "Apparence");
    press(&mut window, Role::RadioButton, "150\u{a0}%");
    assert_eq!(window.state().settings().text_size, 150);
    let share = window.ctx.zoom_factor();
    assert!(share < 1.5, "{share}");
    assert!(shows(&window, "Cette fenêtre est trop petite pour 150"));
}

/// Ce qui se masque d'office a été perdu : kyfTopo le dit dès le lancement, et la page aussi, tant que l'on n'a pas choisi.
#[test]
fn un_masque_perdu_se_dit() {
    let folder = Folder::new();
    let place = folder.folders().settings;
    std::fs::create_dir_all(&place).unwrap();
    std::fs::write(
        place.join("reglages.json"),
        b"{ ceci n'est pas un fichier de reglages",
    )
    .unwrap();
    let mut window = launch(&folder, [1280.0, 800.0], Theme::Light, with_model());
    settle(&mut window);
    assert!(message(&window).contains("n'ont pas pu être relus"));
    enter(&mut window);
    go(&mut window, "Fichiers et sécurité");
    assert!(is_on(&window, Role::CheckBox, "Adresses") && is_on(&window, Role::CheckBox, "Noms"));
    assert!(shows(&window, "Tout se masque"));
    press(&mut window, Role::Button, "Garder ainsi");
    assert!(!shows(&window, "Tout se masque"));
    assert!(!window.state().settings().is_hidden_lost);
    assert!(window.state().settings().hidden.names);
}

/// Un autre programme tient le fichier : les cases ne mentent pas, kyfTopo le dit, et tout s'écrit dès qu'il le rend.
#[test]
fn un_reglage_qui_ne_s_ecrit_pas_se_dit() {
    let mut bench = bench([1280.0, 800.0]);
    // Un dossier à sa place : rien ne s'y écrit.
    let place = bench.folder.folders().settings.join("reglages.json");
    std::fs::create_dir_all(&place).unwrap();
    enter(&mut bench.window);
    go(&mut bench.window, "Fichiers et sécurité");
    press(&mut bench.window, Role::CheckBox, "Adresses");
    press(&mut bench.window, Role::CheckBox, "Noms");
    let line = "Pas encore enregistré.";
    bench.until("le refus", |window| shows(window, line));
    bench.until("le message", |window| {
        message(window).contains("Vos réglages ne s'enregistrent pas encore")
    });
    std::fs::remove_dir(&place).unwrap();
    bench.until("l'écriture", |window| !shows(window, line));
    bench.until("la suite", |window| {
        message(window).contains("Vos réglages sont enregistrés.")
    });
    let next = launch(&bench.folder, [1280.0, 800.0], Theme::Light, with_model());
    let hidden = next.state().settings().hidden;
    assert!(hidden.names && hidden.addresses);
}

/// Un choix fait juste avant de fermer, et un disque lent : la fenêtre part sans attendre, et le choix s'écrit ensuite.
#[test]
fn un_disque_lent_ne_perd_pas_le_dernier_choix() {
    let folder = Folder::new();
    let mut window = launch(&folder, [1280.0, 800.0], Theme::Light, with_model());
    settle(&mut window);
    let place = folder.folders().settings.join("reglages.json");
    std::fs::create_dir_all(&place).unwrap();
    enter(&mut window);
    go(&mut window, "Apparence");
    press(&mut window, Role::RadioButton, "Foncé");
    let slow = std::thread::spawn({
        let place = place.clone();
        move || {
            std::thread::sleep(Duration::from_secs(4));
            std::fs::remove_dir(&place).unwrap();
        }
    });
    let ending = window.state().ending();
    eframe::App::on_exit(window.state_mut());
    let was_waiting = place.is_dir();
    drop(window);
    // Ce que fait ensuite le programme, sa fenêtre partie.
    ending.wait(LAST_WAIT, &|| false);
    let on_time = std::fs::read(&place);
    slow.join().unwrap();
    assert!(was_waiting, "la fenêtre a attendu le disque");
    assert!(on_time.is_ok(), "le choix est perdu");
}

/// Le nombre de versions est perdu : toutes se gardent, la page le dit, et en choisir un demande d'abord.
#[test]
fn un_nombre_de_versions_perdu_se_dit() {
    let folder = Folder::new();
    let place = folder.folders().settings;
    std::fs::create_dir_all(&place).unwrap();
    std::fs::write(place.join("reglages.json"), b"{\"keptVersions\":\"?\"}").unwrap();
    let mut window = launch(&folder, [1280.0, 800.0], Theme::Light, with_model());
    settle(&mut window);
    enter(&mut window);
    go(&mut window, "Fichiers et sécurité");
    assert!(shows(&window, "Aucune ne s'efface"));
    press(&mut window, Role::Button, "Versions gardées\u{a0}: Toutes");
    press(&mut window, Role::MenuItemRadio, "Les 50 dernières");
    asks(&window, "Ne garder que les 50 dernières\u{a0}?");
}

/// Sur une page qui couvre le plan, le message d'une suppression n'a pas de bouton qui ne ferait rien. De retour, il le retrouve.
#[test]
fn annuler_ne_se_propose_que_sur_le_plan() {
    for is_home in [false, true] {
        let mut window = mount(builder(Theme::Light, [1280.0, 800.0], 1.0), with_model());
        settle(&mut window);
        let core = at(&window, "SW-Core");
        click(&mut window, core, Modifiers::NONE);
        window.key_press(Key::Delete);
        window.run_steps(3);
        // « Annuler » est aussi dans la barre du plan.
        let undo = |window: &Window| window.query_all_by_label("Annuler").count();
        let before = undo(&window);
        let ctx = window.ctx.clone();
        if is_home {
            window.state_mut().go_home(&ctx);
        } else {
            window.key_press_modifiers(CONTROL, Key::Comma);
        }
        window.run_steps(3);
        assert!(message(&window).contains("SW-Core"), "{}", message(&window));
        assert_eq!(undo(&window), 0, "accueil : {is_home}");
        if !is_home {
            window.key_press(Key::Escape);
            window.run_steps(4);
            assert_eq!(undo(&window), before);
        }
    }
}

/// L'export part avec ce qui se masque d'office. Décoché, c'est pour cette fois seulement.
#[test]
fn l_export_masque_d_office() {
    let mut bench = exporting::siege(builder(Theme::Light, [1280.0, 800.0], 1.0));
    keep(&mut bench);
    enter(&mut bench.window);
    go(&mut bench.window, "Fichiers et sécurité");
    press(&mut bench.window, Role::CheckBox, "Adresses");
    bench.window.key_press(Key::Escape);
    bench.window.run();
    for _ in 0..2 {
        exporting::begin(&mut bench);
        let label = exporting::to_hide(&bench.window, "adresses IP et MAC");
        assert!(is_on(&bench.window, Role::CheckBox, &label), "{label}");
        press(&mut bench.window, Role::CheckBox, &label);
        bench.window.key_press(Key::Escape);
        settle(&mut bench.window);
    }
}

/// Le masque d'office vaut sur chaque page : l'export compte alors ce qu'elle montre, et le coche.
#[test]
fn le_masque_d_office_vaut_pour_chaque_page() {
    let mut bench = exporting::siege(builder(Theme::Light, [1280.0, 800.0], 1.0));
    let session = bench.window.state_mut().session_mut();
    let devices = session.document().devices().iter();
    let objects = devices.take(3).map(|device| device.id.clone()).collect();
    let (from, on) = (0, None);
    let show = kyf_app::PageCommand::Show { objects, from, on };
    session.play(&kyf_app::Command::Pages(show)).unwrap().unwrap();
    session.go_to_page(0);
    settle(&mut bench.window);
    keep(&mut bench);
    enter(&mut bench.window);
    go(&mut bench.window, "Fichiers et sécurité");
    press(&mut bench.window, Role::CheckBox, "Adresses");
    bench.window.key_press(Key::Escape);
    bench.window.run();
    let mut told = Vec::new();
    for page in [0, 1] {
        bench.window.state_mut().session_mut().go_to_page(page);
        settle(&mut bench.window);
        exporting::begin(&mut bench);
        exporting::choose(&mut bench, exporting::SVG, "Image SVG");
        let label = exporting::to_hide(&bench.window, "adresses IP et MAC");
        assert!(is_on(&bench.window, Role::CheckBox, &label), "{label}");
        told.push(label);
        bench.window.key_press(Key::Escape);
        settle(&mut bench.window);
    }
    assert_ne!(told[0], told[1]);
}

/// Les numéros suivent la même règle : masqués d'office dès que les réglages masquent quelque chose, et décochés pour une fois.
#[test]
fn les_numeros_se_masquent_d_office_aussi() {
    let mut bench = exporting::siege(builder(Theme::Light, [1280.0, 800.0], 1.0));
    bench.start_from(exporting::inventory());
    keep(&mut bench);
    enter(&mut bench.window);
    go(&mut bench.window, "Fichiers et sécurité");
    press(&mut bench.window, Role::CheckBox, "Noms");
    bench.window.key_press(Key::Escape);
    bench.window.run();
    for _ in 0..2 {
        exporting::begin(&mut bench);
        exporting::choose(&mut bench, exporting::CSV, "Tableau (.csv)");
        let label = exporting::to_hide(&bench.window, "numéros de série et d'inventaire");
        assert!(is_on(&bench.window, Role::CheckBox, &label), "{label}");
        press(&mut bench.window, Role::CheckBox, &label);
        bench.window.key_press(Key::Escape);
        settle(&mut bench.window);
    }
}

/// Le dossier choisi sert d'abord, et « Documents\Schémas » se retrouve d'un bouton.
#[test]
fn le_dossier_par_defaut_se_choisit() {
    let mut bench = bench([1280.0, 800.0]);
    enter(&mut bench.window);
    go(&mut bench.window, "Fichiers et sécurité");
    assert!(shows(&bench.window, "Documents\\Schémas"));
    let folder = bench.folder.at("plans");
    std::fs::create_dir(&folder).unwrap();
    bench.plan(&[&folder]);
    press(&mut bench.window, Role::Button, "Changer…");
    bench.until("le dossier", |window| window.state().settings().folder.is_some());
    assert!(matches!(
        bench.planned.wanted.lock().unwrap().last(),
        Some(Wanted::Folder(None))
    ));
    assert_eq!(bench.window.state().settings().folder.as_ref(), Some(&folder));
    bench.window.run();
    // Renoncer ne change rien.
    bench.plan(&[]);
    press(&mut bench.window, Role::Button, "Changer…");
    settle(&mut bench.window);
    assert_eq!(bench.window.state().settings().folder.as_ref(), Some(&folder));
    press(
        &mut bench.window,
        Role::Button,
        kyf_app::settings::page::words::USUAL,
    );
    assert_eq!(bench.window.state().settings().folder, None);
}

/// Effacer des versions demande d'abord, et Échap n'efface rien. La dernière de chaque schéma reste.
#[test]
fn effacer_des_versions_demande_d_abord() {
    let mut bench = bench([1280.0, 800.0]);
    // Trois versions d'un schéma, et une d'un autre. Leur nom dit tout : rien ne les ouvre.
    for (folder, dates) in [
        (1, &[1_700_000_000, 1_700_100_000, 1_700_200_000][..]),
        (2, &[1_700_000_000]),
    ] {
        let place = bench.folder.folders().versions.join(format!("{folder:016x}"));
        std::fs::create_dir_all(&place).unwrap();
        for date in dates {
            let name = format!("{date:012}-opened-0123456789abcdef.kyftopo");
            std::fs::write(place.join(name), b"une version inventee").unwrap();
        }
    }
    let before = bench.folder.kept().1;
    assert_eq!(before, 4);
    enter(&mut bench.window);
    go(&mut bench.window, "Fichiers et sécurité");
    let erase = "Effacer des versions…";
    bench.until("la place", |window| {
        let node = window.get_by_role_and_label(Role::Button, erase);
        !node.accesskit_node().is_disabled()
    });
    press(&mut bench.window, Role::Button, erase);
    asks(&bench.window, "Effacer les versions anciennes\u{a0}?");
    bench.window.key_press(Key::Escape);
    settle(&mut bench.window);
    assert!(bench.window.state().is_in_settings());
    assert_eq!(bench.folder.kept().1, before);
    press(&mut bench.window, Role::Button, erase);
    asks(&bench.window, "Effacer les versions anciennes\u{a0}?");
    bench.reads();
    let yes = kyf_app::file_texts::Button::EraseVersions.text();
    press(&mut bench.window, Role::Button, yes);
    bench.until("effacer", |window| message(window).contains("effacée"));
    assert_eq!(bench.folder.kept().1, 2);
    assert!(message(&bench.window).contains("2 versions ont été effacées."));
}

/// Garder moins de versions demande d'abord. En garder plus, non.
#[test]
fn garder_moins_de_versions_demande_d_abord() {
    let mut bench = bench([1280.0, 800.0]);
    enter(&mut bench.window);
    go(&mut bench.window, "Fichiers et sécurité");
    let choose = |bench: &mut Bench, from: usize, to: usize| {
        let name = format!("Versions gardées\u{a0}: Les {from} dernières");
        press(&mut bench.window, Role::Button, &name);
        press(
            &mut bench.window,
            Role::MenuItemRadio,
            &format!("Les {to} dernières"),
        );
    };
    choose(&mut bench, 50, 200);
    assert_eq!(bench.window.state().settings().kept_versions, 200);
    choose(&mut bench, 200, 100);
    asks(&bench.window, "Ne garder que les 100 dernières\u{a0}?");
    bench.window.key_press(Key::Escape);
    bench.window.run();
    assert_eq!(bench.window.state().settings().kept_versions, 200);
    choose(&mut bench, 200, 100);
    bench.reads();
    let yes = kyf_app::file_texts::Button::KeepFewer(100).text();
    press(&mut bench.window, Role::Button, yes);
    assert_eq!(bench.window.state().settings().kept_versions, 100);
}

/// Étroite, la page est d'abord une liste, puis une catégorie.
#[test]
fn en_fenetre_etroite_la_liste_mene_a_une_page() {
    let mut window = mount(builder(Theme::Light, [470.0, 540.0], 1.0), with_model());
    settle(&mut window);
    // Entrée, encore tenue depuis le menu qui a ouvert la page, n'y choisit rien.
    let hold = |window: &mut Window, pressed: bool| {
        window.event(Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        window.run();
    };
    hold(&mut window, true);
    enter(&mut window);
    hold(&mut window, true);
    hold(&mut window, false);
    assert!(!has(&window, "Thème") && window.query_by_role_and_label(Role::Tab, "Plan").is_some());
    window.key_press(Key::ArrowDown);
    window.run();
    window.key_press(Key::Enter);
    window.run();
    assert!(window.query_by_role_and_label(Role::Switch, "Grille").is_some());
    assert!(window.query_by_role_and_label(Role::Tab, "Apparence").is_none());
    window.key_press(Key::Escape);
    window.run();
    assert_eq!(focused(&window).as_deref(), Some("Plan"));
    window.key_press(Key::Escape);
    window.run();
    assert!(!window.state().is_in_settings());
}

/// À toutes les tailles, rien ne sort de la fenêtre ni ne passe sur autre chose, et chaque commande a un nom.
#[test]
fn la_page_tient_a_toutes_les_tailles() {
    for (size, contrast) in [
        ([470.0, 540.0], false),
        ([560.0, 600.0], false),
        ([699.0, 620.0], true),
        ([713.0, 640.0], false),
        ([919.0, 500.0], true),
        ([1280.0, 800.0], false),
        ([3440.0, 1440.0], false),
    ] {
        let folder = Folder::new();
        let mut window = launch(&folder, size, Theme::Dark, with_model());
        theme::set_contrast(&window.ctx, contrast);
        settle(&mut window);
        enter(&mut window);
        for category in [
            "Apparence",
            "Plan",
            "Fichiers et sécurité",
            "Raccourcis",
            "À propos",
        ] {
            go(&mut window, category);
            let mut places: Vec<(String, egui::Rect)> = Vec::new();
            for node in window.root().children_recursive() {
                let own = node.accesskit_node();
                let role = own.role();
                let is_control = matches!(
                    role,
                    Role::Button
                        | Role::RadioButton
                        | Role::Switch
                        | Role::CheckBox
                        | Role::Tab
                        | Role::TextInput
                );
                if !is_control {
                    continue;
                }
                let name = own.label().unwrap_or_default();
                assert!(!name.is_empty(), "{size:?} {category} : {role:?} sans nom");
                // Plus bas que la fenêtre : il y vient avec le clavier, voir dessous.
                if own.raw_bounds().is_none() {
                    continue;
                }
                let place = node.rect();
                // Les onglets, au-dessus, ont leurs propres essais.
                if place.top() < 40.0 {
                    continue;
                }
                assert!(
                    place.left() >= 0.0 && place.right() <= size[0] + 0.5,
                    "{size:?} {category} : {name} {place:?}"
                );
                places.push((name, place));
            }
            for (rank, (name, place)) in places.iter().enumerate() {
                for (other, own) in &places[rank + 1..] {
                    let both = place.shrink(1.0).intersect(own.shrink(1.0));
                    assert!(!both.is_positive(), "{size:?} {category} : {name} sur {other}");
                }
            }
            // Le texte d'une ligne ne passe pas sous ce qui s'y règle, et garde de quoi se lire.
            for node in window.query_all_by_role(Role::Label) {
                let Some(name) = node.accesskit_node().value() else {
                    continue;
                };
                if node.accesskit_node().raw_bounds().is_none() || !name.contains(". ") {
                    continue;
                }
                let place = node.rect();
                assert!(place.width() >= 130.0, "{size:?} {category} : {name} {place:?}");
                for (other, own) in &places {
                    let both = place.shrink(1.0).intersect(own.shrink(1.0));
                    assert!(!both.is_positive(), "{size:?} {category} : {name} sous {other}");
                }
            }
            if category == "Fichiers et sécurité" {
                let last = |window: &Window| {
                    let node = window.get_by_role_and_label(Role::CheckBox, "Noms");
                    node.accesskit_node().raw_bounds().is_some()
                };
                window.get_by_role_and_label(Role::CheckBox, "Noms").focus();
                window.run();
                assert!(last(&window), "{size:?} : la dernière case ne vient pas");
            }
            if size[0] < 700.0 {
                window.key_press(Key::Escape);
                window.run();
            }
        }
    }
}

/// Derrière la page, le schéma ne change pas : ni touche, ni collage, ni glisser ne l'atteint.
#[test]
fn rien_n_atteint_le_schema_derriere() {
    let mut window = mount(builder(Theme::Light, [1280.0, 800.0], 1.0), with_model());
    settle(&mut window);
    let core = at(&window, "SW-Core");
    click(&mut window, core, Modifiers::NONE);
    window.key_press_modifiers(CONTROL, Key::C);
    window.run();
    enter(&mut window);
    let before = window.state().session().document().clone();
    let (chosen, view) = (names_chosen(&window), window.state().session().view());
    for key in [Key::Delete, Key::Backspace, Key::F2, Key::ArrowLeft] {
        window.key_press(key);
        window.run();
    }
    for key in [Key::Z, Key::Y, Key::V, Key::A, Key::D, Key::X, Key::G] {
        window.key_press_modifiers(CONTROL, key);
        window.run();
    }
    window.event(Event::Paste("SW-Autre".to_owned()));
    for sign in ["s", "f", "c", "/", "a"] {
        typed(&window, sign);
        window.run();
    }
    drag(&mut window, core, core + egui::vec2(60.0, 40.0));
    release(&mut window, core + egui::vec2(60.0, 40.0));
    window.run();
    assert!(window.state().is_in_settings());
    assert_eq!(*window.state().session().document(), before);
    assert_eq!(names_chosen(&window), chosen);
    assert_eq!(window.state().session().view(), view);
}

/// Un fichier qui s'ouvre, un onglet que l'on presse ou Ctrl+Tab quittent la page : ce que l'on demande se voit.
#[test]
fn ce_que_l_on_ouvre_quitte_la_page() {
    let mut bench = bench([1280.0, 800.0]);
    let path = bench.file("Agence.kyftopo", template(0));
    enter(&mut bench.window);
    bench.open(&[&path]);
    assert!(!bench.window.state().is_in_settings());
    assert_eq!(bench.shown(), "Agence");
    enter(&mut bench.window);
    bench.key(CONTROL, Key::Tab);
    assert!(!bench.window.state().is_in_settings());
    enter(&mut bench.window);
    bench.window.get_by_label_contains("Agence, onglet").click();
    bench.window.run();
    assert!(!bench.window.state().is_in_settings());
    assert_eq!(bench.shown(), "Agence");
}

/// Une page immobile ne redessine rien.
#[test]
fn la_page_se_repose() {
    let mut window = mount(builder(Theme::Light, [1280.0, 800.0], 1.0), with_model());
    settle(&mut window);
    enter(&mut window);
    window.run();
    let wait = window.output().viewport_output[&egui::ViewportId::ROOT].repaint_delay;
    assert!(wait > Duration::from_millis(500), "{wait:?}");
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::sync::PoisonError;

    const CATEGORIES: [&str; 5] = [
        "Apparence",
        "Plan",
        "Fichiers et sécurité",
        "Raccourcis",
        "À propos",
    ];

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_les_parametres() {
        let target = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&target).unwrap();
        let folder = Folder::new();
        for (size, tone, name) in [
            ([470.0, 540.0], "clair", "470"),
            ([470.0, 540.0], "fonce", "470"),
            ([470.0, 540.0], "contraste", "470"),
            ([940.0, 620.0], "clair", "940"),
            ([1280.0, 800.0], "clair", "1280"),
            ([1280.0, 800.0], "fonce", "1280"),
            ([1280.0, 800.0], "contraste", "1280"),
            ([3440.0, 1000.0], "fonce", "3440"),
        ] {
            let theme = if tone == "clair" {
                Theme::Light
            } else {
                Theme::Dark
            };
            let mut app = with_model();
            app.draw_window(true);
            let mut window = mount(builder(theme, size, 1.0).wgpu(), app);
            theme::set_contrast(&window.ctx, tone == "contraste");
            let ctx = window.ctx.clone();
            window.state_mut().set_settings(&folder.folders(), &ctx);
            ctx.set_theme(if theme == Theme::Light {
                egui::ThemePreference::Light
            } else {
                egui::ThemePreference::Dark
            });
            settle(&mut window);
            enter(&mut window);
            let save = |window: &mut Window, what: &str| {
                window.event(Event::PointerGone);
                window.run();
                let image = window.render().unwrap();
                image
                    .save(target.join(format!("{name}-{tone}-{what}.png")))
                    .unwrap();
            };
            save(&mut window, "0-ouverte");
            if (size[0], tone) == (1280.0, "clair") {
                window.key_press(Key::Escape);
                window.run();
                window.state_mut().go_home(&ctx);
                settle(&mut window);
                save(&mut window, "8-accueil");
                press(&mut window, Role::Button, "Menu de kyfTopo");
                save(&mut window, "9-menu-accueil");
                window.key_press(Key::Escape);
                window.run();
                enter(&mut window);
            }
            for (rank, category) in CATEGORIES.iter().enumerate() {
                go(&mut window, category);
                save(
                    &mut window,
                    &format!(
                        "{}-{}",
                        rank + 1,
                        ["apparence", "plan", "fichiers", "raccourcis", "a-propos"][rank]
                    ),
                );
                if size[0] < 700.0 {
                    window.get_by_role_and_label(Role::Button, "Retour").click();
                    window.run();
                }
            }
            go(&mut window, "À propos");
            window.get_by_label("Lire…").click();
            window.run();
            save(&mut window, "6-licences");
            window.key_press(Key::Escape);
            window.run();
            window.key_press_modifiers(CONTROL, Key::F);
            window.run();
            typed(&window, "vers");
            window.run();
            save(&mut window, "7-recherche");
        }
        // Le choix perdu, à 150 %, avec des versions à effacer, et la question.
        for (size, tone) in [([1280.0, 860.0], "clair"), ([720.0, 820.0], "fonce")] {
            let folder = Folder::new();
            let place = folder.folders().settings;
            std::fs::create_dir_all(&place).unwrap();
            let lost = br#"{"hideNames": 3, "textSize": 130, "keptVersions": 200}"#;
            std::fs::write(place.join("reglages.json"), lost).unwrap();
            let theme = if tone == "clair" {
                Theme::Light
            } else {
                Theme::Dark
            };
            let mut app = with_model();
            app.draw_window(true);
            let mut window = mount(builder(theme, size, 1.0).wgpu(), app);
            let ctx = window.ctx.clone();
            window.state_mut().set_settings(&folder.folders(), &ctx);
            ctx.set_theme(theme);
            settle(&mut window);
            let save = |window: &mut Window, what: &str| {
                window.event(Event::PointerGone);
                window.run();
                let image = window.render().unwrap();
                image
                    .save(target.join(format!("perdu-{tone}-{what}.png")))
                    .unwrap();
            };
            save(&mut window, "1-plan");
            enter(&mut window);
            go(&mut window, "Fichiers et sécurité");
            save(&mut window, "2-page");
            window.get_by_label_contains("Versions gardées\u{a0}:").click();
            window.run();
            save(&mut window, "3-liste");
            window.key_press(Key::Escape);
            window.run();
            window.get_by_label_contains("Versions gardées\u{a0}:").click();
            window.run();
            press(&mut window, Role::MenuItemRadio, "Les 50 dernières");
            save(&mut window, "4-question");
            // Puis un disque qui refuse, et le nombre de versions perdu aussi.
            window.key_press(Key::Escape);
            window.run();
            window.state_mut().finish_files();
            let file = place.join("reglages.json");
            std::fs::write(&file, b"{").unwrap();
            window.state_mut().set_settings(&folder.folders(), &ctx);
            // Ce fichier-là ne dit plus le thème, et l'essai n'a pas de Windows à suivre.
            ctx.set_theme(theme);
            std::fs::remove_file(&file).unwrap();
            std::fs::create_dir(&file).unwrap();
            window.run();
            press(&mut window, Role::Button, "Garder ainsi");
            let start = Instant::now();
            while !shows(&window, "Pas encore enregistré.") {
                assert!(start.elapsed() < Duration::from_secs(30));
                std::thread::sleep(Duration::from_millis(5));
                window.step();
            }
            window.run();
            save(&mut window, "5-refus");
        }
    }
}
