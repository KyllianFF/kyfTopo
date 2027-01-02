//! La barre de titre : sa place, ce qu'elle laisse à Windows, ses trois boutons, la loupe et le clavier.

use super::super::add::at_once;
use super::*;
use eframe::egui::ViewportCommand;

const HEIGHT: f32 = 40.0;
const BUTTONS: [&str; 3] = ["Réduire", "Agrandir", "Fermer"];

/// Comme sous Windows : la barre est celle de la fenêtre.
fn ours(theme: Theme, size: [f32; 2], sample: Sample) -> Window {
    let mut app = App::with(sample, "Carte d'essai".to_owned());
    app.draw_window(true);
    crate::open(builder(theme, size, 1.0), app)
}

fn zones(window: &mut Window) -> kyf_desktop::title::Zones {
    window.state_mut().title_bar().zones().clone()
}

/// Vrai si un appui à cet endroit est pour Windows : l'application ne le voit pas, et un second clic y agrandirait la fenêtre.
fn is_for_windows(window: &mut Window, at: egui::Pos2) -> bool {
    let zones = zones(window);
    let maximize = zones.maximize.into_iter();
    zones
        .drag
        .into_iter()
        .chain(maximize)
        .any(|zone| zone.contains(at))
}

fn place(window: &Window, name: &str) -> egui::Rect {
    window.get_by_role_and_label(Role::Button, name).rect()
}

/// Va à l'accueil, par son bouton ou par le menu de kyfTopo.
fn go_home(window: &mut Window) {
    let name = in_header(window, "Mes schémas", "Mes schémas");
    window.get_by_label(name).click();
    window.run();
}

/// Les boutons et les onglets de la barre, avec leur place.
fn touchable(window: &Window) -> Vec<(String, egui::Rect)> {
    let nodes = window.root().children_recursive();
    let nodes = nodes.filter(|node| {
        let role = node.accesskit_node().role();
        matches!(role, Role::Button | Role::Tab) && node.rect().center().y < HEIGHT
    });
    nodes
        .map(|node| (node.accesskit_node().label().unwrap(), node.rect()))
        .collect()
}

/// À toutes les tailles, avec un onglet, plusieurs et beaucoup : la fenêtre se prend toujours, jamais sur un bouton.
#[test]
fn le_vide_est_a_windows_et_les_boutons_sont_a_nous() {
    for count in [1, 3, 15] {
        for width in [470.0, 619.0, 620.0, 900.0, 1440.0, 3440.0] {
            let mut window = ours(Theme::Light, [width, 700.0], Sample::Siege);
            for _ in 1..count {
                window.key_press_modifiers(CONTROL, Key::N);
                window.run();
            }
            wait(&mut window, 0.6);
            let what = format!("{count} onglets à {width}");
            let zones = zones(&mut window);
            let [drag] = &*zones.drag else {
                panic!("{what} : {zones:?}")
            };
            assert!(
                drag.width() >= 48.0 && drag.height() == HEIGHT,
                "{what} : {drag:?}"
            );
            assert_eq!(zones.maximize, Some(place(&window, "Agrandir")), "{what}");
            let all = touchable(&window);
            for (name, place) in &all {
                assert!(!place.shrink(0.1).intersects(*drag), "{what} : {name}");
                assert!(
                    place.right() <= width + 0.1 && place.bottom() <= HEIGHT,
                    "{what} : {name}"
                );
            }
            for name in ["Annuler", "Rétablir", "Menu de kyfTopo"].iter().chain(&BUTTONS) {
                assert!(all.iter().any(|(own, _)| own == name), "{what} : {name}");
            }
            // Le champ, ou la loupe ; « Mes schémas », ou sa ligne dans le menu de kyfTopo.
            let field = window.query_by_role_and_label(Role::TextInput, SEARCH);
            let is_there = field.map(|field| field.rect()).or_else(|| {
                let loupe = window.query_by_role_and_label(Role::Button, SEARCH);
                loupe.map(|loupe| loupe.rect())
            });
            let finder = is_there.unwrap();
            assert!(!finder.intersects(*drag) && finder.bottom() <= HEIGHT, "{what}");
            in_header(&mut window, "Mes schémas", "Mes schémas");
            window.get_by_label("Mes schémas");
            assert_eq!(place(&window, "Fermer").right_top(), pos2(width, 0.0), "{what}");
        }
    }
}

/// Windows garde sa barre : la nôtre reste, sans les trois boutons, et ne lui laisse rien.
#[test]
fn sans_l_ecouteur_les_trois_boutons_ne_sont_pas_la() {
    let mut window = window(Sample::Siege);
    for name in BUTTONS {
        assert!(window.query_by_role_and_label(Role::Button, name).is_none());
    }
    assert_eq!(zones(&mut window), kyf_desktop::title::Zones::default());
    let more = place(&window, "Menu de kyfTopo");
    assert_eq!(more.left_top(), pos2(0.0, 0.0), "{more:?}");
    // « Présenter » va au bord : la place des trois boutons est rendue.
    let last = place(&window, "Présenter");
    assert!((890.0..900.0).contains(&last.right()), "{last:?}");
}

/// Fermer vite plusieurs onglets : le vide, ou « + », arrive sous le pointeur, mais aucun de ces clics n'est pour lui ni pour Windows.
#[test]
fn fermer_vite_plusieurs_onglets_n_agrandit_ni_n_en_ouvre_jamais() {
    for (width, ends_on_plus) in [(1440.0, true), (1480.0, false)] {
        let mut window = ours(Theme::Light, [width, 700.0], Sample::Siege);
        for _ in 1..6 {
            window.key_press_modifiers(CONTROL, Key::N);
            window.run();
        }
        wait(&mut window, 0.6);
        let last = window.query_all_by_role(Role::Tab).last().unwrap().rect();
        let cross = pos2(last.right() - 16.0, last.center().y);
        let mut closed = 0;
        for _ in 0..8 {
            let what = format!("{width}, après {closed} fermetures");
            assert!(!is_for_windows(&mut window, cross), "{what}");
            let before = window.state().tabs().all().len();
            for pressed in [true, false] {
                window.event(button(PointerButton::Primary, cross, pressed));
                window.step();
                assert!(!sent(&window, &ViewportCommand::Maximized(true)));
            }
            // Presque le temps d'un double clic : ils durent plus que lui, tous ensemble.
            window.run_steps(12);
            let left = window.state().tabs().all().len();
            assert!(left <= before, "{what} : un schéma s'est ouvert");
            closed += before - left;
        }
        assert!(closed >= 1);
        // Plus aucun second clic possible : ce qui est là répond, et tout le vide revient à Windows, sans que rien ne bouge.
        wait(&mut window, 0.7);
        let plus = place(&window, "Nouveau schéma");
        assert_eq!(plus.contains(cross), ends_on_plus, "{width} {plus:?}");
        let empty = if ends_on_plus {
            plus.right_center() + vec2(30.0, 0.0)
        } else {
            cross
        };
        assert!(is_for_windows(&mut window, empty), "{width}");
        assert_eq!(zones(&mut window).drag.len(), 1);
        if ends_on_plus {
            let before = window.state().tabs().all().len();
            click(&mut window, cross, Modifiers::NONE);
            window.run();
            assert_eq!(window.state().tabs().all().len(), before + 1);
        }
    }
}

/// Un menu ouvert se ferme d'un clic dans le vide : ce clic n'est pas pour Windows.
#[test]
fn un_menu_ouvert_se_ferme_d_un_clic_dans_le_vide() {
    let mut window = ours(Theme::Light, [900.0, 700.0], Sample::Siege);
    let empty = zones(&mut window).drag[0].center();
    window.get_by_label("Menu de kyfTopo").click();
    window.run();
    assert!(window.query_by_label("Enregistrer sous…").is_some() && !is_for_windows(&mut window, empty));
    // Les mesures ne sont pas un geste de tous les jours : F12 seulement.
    assert!(window.query_by_label("Mesures").is_none());
    click(&mut window, empty, Modifiers::NONE);
    window.run();
    assert!(window.query_by_label("Enregistrer sous…").is_none());
    wait(&mut window, 0.7);
    assert!(is_for_windows(&mut window, empty));
}

/// La recherche aussi, et Windows reprend le vide ensuite.
#[test]
fn la_recherche_se_ferme_d_un_clic_dans_le_vide() {
    let mut window = ours(Theme::Light, [900.0, 700.0], Sample::Siege);
    let empty = zones(&mut window).drag[0].center();
    seek(&mut window);
    typed(&window, "sw");
    window.run();
    assert!(is_shown(&window, "Recherche") && !is_for_windows(&mut window, empty));
    click(&mut window, empty, Modifiers::NONE);
    window.run();
    assert!(!is_shown(&window, "Recherche") && window.state().searched().is_empty());
    wait(&mut window, 0.7);
    assert!(is_for_windows(&mut window, empty));
}

/// Échap ferme la recherche du premier coup, où que soit le clavier dans son panneau, et rien d'autre : le câble reste en main, et le menu
/// des ports ouvert.
#[test]
fn echap_sur_un_resultat_ferme_la_recherche() {
    let mut window = ours(Theme::Light, [620.0, 700.0], Sample::Siege);
    let core = at(&window, "SW-Core");
    click(&mut window, core, Modifiers::NONE);
    let is_chosen = |window: &Window| super::super::modify::names_chosen(window) == ["SW-Core"];
    let has_cable = |window: &Window| window.query_by_label_contains("Départ").is_some();
    // Dans le champ, un lecteur d'écran entend la première ligne : la suivante n'a le clavier que par Tab.
    let clear = "Effacer la recherche";
    let (first, next) = ("SW-Core, 10.0.99.1/24", "SW-Serveurs, 10.0.99.11/24");
    for (tabs, on, cable, ports) in [
        (1, clear, false, false),
        (3, next, false, false),
        (0, first, false, true),
        (1, clear, false, true),
        (3, next, false, true),
        (0, first, true, false),
        (3, next, true, false),
    ] {
        if ports && !is_shown(&window, "Ports") {
            typed(&window, "c");
            window.run();
            click(&mut window, core, Modifiers::NONE);
            window.run();
        }
        if cable && !has_cable(&window) {
            // Le port proposé, dans le menu resté ouvert.
            window.key_press(Key::Enter);
            window.run();
        }
        let shown = |window: &Window| (has_cable(window), is_shown(window, "Ports"));
        assert_eq!(shown(&window), (cable, ports), "{tabs}");
        seek(&mut window);
        typed(&window, "sw");
        window.run();
        for _ in 0..tabs {
            window.key_press(Key::Tab);
            window.run();
        }
        let keyboard = focused(&window);
        assert_eq!(keyboard.as_deref(), Some(on), "{cable} {ports}");
        window.key_press(Key::Escape);
        window.run();
        assert!(!is_shown(&window, "Recherche"), "{tabs} {cable} {ports}");
        assert_eq!(shown(&window), (cable, ports), "{tabs}");
        assert!(cable || ports || is_chosen(&window), "{tabs}");
    }
}

/// La recherche encore ouverte, le clavier déjà ailleurs : Échap la ferme d'abord. Le choix, le câble et le catalogue attendent le suivant.
#[test]
fn echap_ferme_la_recherche_avant_le_reste() {
    for (letter, with_cable) in [("", false), ("c", true), ("a", false)] {
        let mut window = ours(Theme::Light, [620.0, 700.0], Sample::Siege);
        let core = at(&window, "SW-Core");
        if with_cable {
            typed(&window, letter);
            window.run();
        }
        click(&mut window, core, Modifiers::NONE);
        if with_cable {
            window.key_press(Key::Enter);
        } else if !letter.is_empty() {
            typed(&window, letter);
        }
        window.run();
        seek(&mut window);
        // Tab sort de la recherche, qui reste ouverte, et va jusqu'à un équipement ou un bouton.
        let fields = ["Chercher un équipement", "Nom de l'équipement", ""];
        for _ in 0..12 {
            if !fields.contains(&&*focused(&window).unwrap_or_default()) {
                break;
            }
            window.key_press(Key::Tab);
            window.run();
        }
        let state = |window: &Window| {
            (
                super::super::modify::names_chosen(window),
                window.state().tools().cable().is_some(),
                is_shown(window, "Catalogue"),
            )
        };
        let (before, keyboard) = (state(&window), focused(&window));
        assert_eq!((before.1, before.2), (with_cable, letter == "a"), "{letter}");
        assert!(is_shown(&window, "Recherche"), "{letter}");
        window.key_press(Key::Escape);
        window.run();
        assert!(!is_shown(&window, "Recherche"), "{letter} {keyboard:?}");
        assert_eq!(state(&window), before, "{letter}");
        assert_eq!(focused(&window), keyboard, "{letter}");
    }
}

/// Une barre des tâches cachée en haut ou à droite prend deux pixels à la fenêtre agrandie : poussée dans le coin de l'écran, la souris est
/// alors juste hors du contenu, et la croix répond encore.
#[test]
fn la_croix_repond_juste_hors_du_contenu() {
    for density in [1.0, 1.5, 2.0] {
        for (right, up) in [(1.0, 2.0), (-2.0, 1.0)] {
            let mut app = App::with(Sample::Siege, "Carte d'essai".to_owned());
            app.draw_window(true);
            let mut window = crate::open(builder(Theme::Light, [900.0, 700.0], density), app);
            let corner = place(&window, "Fermer").right_top();
            let at = corner + egui::vec2(-right, -up) / density;
            // Comme winit : elle quitte le contenu, puis bouge encore.
            window.event(Event::PointerMoved(corner + egui::vec2(-9.0, 9.0)));
            window.step();
            window.event(Event::PointerGone);
            window.event(Event::PointerMoved(at));
            window.step();
            window.event(button(PointerButton::Primary, at, true));
            window.step();
            window.event(button(PointerButton::Primary, at, false));
            window.step();
            assert!(sent(&window, &ViewportCommand::Close), "{density} {at:?}");
        }
    }
}

/// En contraste élevé, la ligne du thème manque, et son trait avec elle : « ··· » finit comme dans les autres thèmes.
#[test]
fn aucun_trait_ne_finit_un_menu() {
    let after_last = |theme: Theme, is_contrast: bool, is_home: bool, size: [f32; 2]| {
        let mut window = ours(theme, size, Sample::Siege);
        theme::set_contrast(&window.ctx, is_contrast);
        if is_home {
            go_home(&mut window);
        }
        window.run();
        window.get_by_label("Menu de kyfTopo").click();
        window.run();
        let lines = window.query_all_by_role(Role::MenuItem);
        let lines: Vec<egui::Rect> = lines.map(|line| line.rect()).collect();
        let last = lines.iter().map(|line| line.bottom()).fold(0.0, f32::max);
        let layer = window.ctx.layer_id_at(lines[0].center()).unwrap();
        let menu = window.ctx.memory(|memory| memory.area_rect(layer.id)).unwrap();
        menu.bottom() - last
    };
    for size in [[900.0, 700.0], [470.0, 700.0]] {
        for is_home in [true, false] {
            let usual = after_last(Theme::Light, false, is_home, size);
            let own = after_last(Theme::Light, true, is_home, size);
            assert!(
                (usual - own).abs() < 1.5,
                "{size:?} {is_home} : {own} pour {usual}"
            );
        }
    }
}

/// Réduire, Agrandir et Restaurer, Fermer : chacun demande ce qu'il dit.
#[test]
fn les_trois_boutons_repondent() {
    let mut window = ours(Theme::Light, [900.0, 700.0], Sample::Siege);
    let mut press = |name: &str, command: ViewportCommand| {
        let at = place(&window, name).center();
        window.event(Event::PointerMoved(at));
        window.event(button(PointerButton::Primary, at, true));
        window.step();
        window.event(button(PointerButton::Primary, at, false));
        window.step();
        assert!(sent(&window, &command), "{name}");
    };
    press("Réduire", ViewportCommand::Minimized(true));
    press("Agrandir", ViewportCommand::Maximized(true));
    press("Fermer", ViewportCommand::Close);

    let root = egui::ViewportId::ROOT;
    window.input_mut().viewports.entry(root).or_default().maximized = Some(true);
    window.run();
    assert!(window.query_by_label("Agrandir").is_none());
    window.get_by_label("Restaurer").click();
    window.step();
    window.step();
    assert!(window.query_by_label("Restaurer").is_some());
}

/// Une question ouverte : la fenêtre se déplace, ses trois boutons répondent, les onglets attendent, et Tab reste dans la question.
#[test]
fn pendant_une_question_la_fenetre_repond_encore() {
    let mut app = App::with(Sample::Siege, "Carte d'essai".to_owned());
    app.draw_window(true);
    let mut window = crate::open(builder(Theme::Light, [900.0, 700.0], 1.0), app);
    window.key_press_modifiers(CONTROL, Key::N);
    window.run();
    window.get_by_label("Menu de kyfTopo").click();
    window.run();
    window
        .get_by_role_and_label(Role::MenuItem, "Importer un schéma…")
        .click();
    window.run();
    assert!(window.query_by_role(Role::AlertDialog).is_some());
    let question = window.ctx.memory(|memory| {
        let layer = memory.layer_id_at(pos2(450.0, 368.0)).unwrap();
        memory.area_rect(layer.id).unwrap()
    });
    assert!(question.top() >= HEIGHT);
    // Le milieu de la place sous la barre, et non celui de la fenêtre.
    assert!(
        (question.center().y - (HEIGHT + 700.0) / 2.0).abs() < 1.5,
        "{question:?}"
    );
    wait(&mut window, 0.6);
    let empty = zones(&mut window).drag[0];
    assert!(empty.width() >= 48.0);

    let shown = window.state().tabs().shown().unwrap().work();
    // Les pages, dans le pied, sont aussi des onglets.
    let first = window
        .query_all_by_role(Role::Tab)
        .map(|tab| tab.rect())
        .find(|tab| tab.bottom() <= HEIGHT)
        .unwrap()
        .center();
    click(&mut window, first, Modifiers::NONE);
    window.run();
    assert_eq!(window.state().tabs().shown().unwrap().work(), shown);
    let loupe = place(&window, SEARCH).center();
    click(&mut window, loupe, Modifiers::NONE);
    window.run();
    assert!(window.query_by_role_and_label(Role::TextInput, SEARCH).is_none());

    for _ in 0..12 {
        window.key_press(Key::Tab);
        window.run();
        let name = focused(&window).unwrap_or_default();
        assert!(!BUTTONS[..2].contains(&&*name), "{name}");
    }
    // À la souris, puis comme le ferait un lecteur d'écran.
    let at = place(&window, "Réduire").center();
    window.event(Event::PointerMoved(at));
    window.event(button(PointerButton::Primary, at, true));
    window.step();
    window.event(button(PointerButton::Primary, at, false));
    window.step();
    assert!(sent(&window, &ViewportCommand::Minimized(true)));
    window.get_by_label("Agrandir").click_accesskit();
    window.step();
    assert!(sent(&window, &ViewportCommand::Maximized(true)));
    assert!(window.query_by_role(Role::AlertDialog).is_some());
}

/// Une autre fenêtre devant : rien ne change de place.
#[test]
fn passer_derriere_ne_deplace_rien() {
    let mut window = ours(Theme::Light, [900.0, 700.0], Sample::Siege);
    let before = touchable(&window);
    window.input_mut().focused = false;
    window.event(Event::WindowFocused(false));
    window.run();
    assert_eq!(touchable(&window), before);
}

/// La loupe et Ctrl+F ouvrent la même recherche ; elle se ferme d'un clic ailleurs, de la loupe, d'Échap et en quittant le plan.
#[test]
fn la_recherche_s_ouvre_et_se_ferme() {
    let mut window = ours(Theme::Light, [620.0, 700.0], Sample::Siege);
    let is_open = |window: &Window| {
        let field = window.query_by_role_and_label(Role::TextInput, SEARCH);
        field.is_some_and(|field| field.accesskit_node().is_focused())
    };
    let loupe = place(&window, SEARCH);
    let toggle = |window: &mut Window| {
        click(window, loupe.center(), Modifiers::NONE);
        window.run();
    };
    assert!(!is_open(&window));
    toggle(&mut window);
    assert!(is_open(&window));
    // Sous la barre, le bord droit contre celui de la loupe.
    let panel = area(&window, "Recherche");
    assert!(
        panel.top() >= HEIGHT && (panel.right() - loupe.right()).abs() < 1.0,
        "{panel:?}"
    );
    toggle(&mut window);
    assert!(!is_open(&window));

    // Ctrl+F et la suite, à la même image.
    let key = |pressed| Event::Key {
        key: Key::F,
        physical_key: Some(Key::F),
        pressed,
        repeat: false,
        modifiers: CONTROL,
    };
    let mut events = vec![key(true), key(false)];
    events.extend(["n", "a", "s"].map(|letter| Event::Text(letter.to_owned())));
    at_once(&mut window, events);
    window.run();
    typed(&window, "z");
    window.run();
    assert_eq!(window.state().searched(), "nasz");
    assert!(is_open(&window));
    // Une seconde fois : le texte est choisi, la suite le remplace.
    seek(&mut window);
    typed(&window, "pc");
    window.run();
    assert_eq!(window.state().searched(), "pc");
    let beside = pos2(310.0, 560.0);
    click(&mut window, beside, Modifiers::NONE);
    window.run();
    assert!(!is_open(&window) && window.state().searched().is_empty());

    seek(&mut window);
    window.key_press_modifiers(CONTROL, Key::N);
    window.run();
    assert!(!is_open(&window));
    seek(&mut window);
    window.key_press(Key::Escape);
    window.run();
    go_home(&mut window);
    // L'accueil a la sienne, et pas de loupe.
    assert!(window.query_by_label(SEARCH).is_none());
    window.key_press_modifiers(CONTROL, Key::F);
    window.run();
    assert_eq!(focused(&window).as_deref(), Some("Chercher un schéma"));
}

/// Ctrl+F pendant que l'on renomme : le nom tapé est gardé.
#[test]
fn chercher_en_renommant_garde_le_nom() {
    let mut window = ours(Theme::Light, [900.0, 700.0], Sample::Siege);
    let core = super::super::modify::at(&window, "SW-Core");
    click(&mut window, core, Modifiers::NONE);
    window.key_press(Key::F2);
    window.run();
    window.key_press_modifiers(CONTROL, Key::A);
    typed(&window, "Coeur");
    window.run();
    seek(&mut window);
    assert!(window.query_by_label("Renommer").is_none());
    assert!(all_names(&window).contains(&"Coeur".to_owned()));
}

/// Tab atteint tout ce que montre la barre, dans l'ordre de l'écran.
#[test]
fn tab_atteint_toute_la_barre() {
    for size in [[470.0, 540.0], [900.0, 700.0]] {
        for at_home in [false, true] {
            let mut window = ours(Theme::Light, size, Sample::Siege);
            window.key_press_modifiers(CONTROL, Key::N);
            window.run();
            if at_home {
                go_home(&mut window);
            }
            let mut missing: Vec<String> = Vec::new();
            for (name, _) in touchable(&window) {
                // Un seul arrêt pour tous les onglets ; leur croix se fait par Ctrl+W.
                if !name.contains(", onglet ") && !name.starts_with("Fermer «") {
                    missing.push(name);
                }
            }
            assert!(missing.len() >= 6, "{missing:?}");
            let mut seen = Vec::new();
            for _ in 0..120 {
                window.key_press(Key::Tab);
                window.run();
                seen.extend(focused(&window));
            }
            missing.retain(|name| !seen.contains(name));
            assert!(missing.is_empty(), "{size:?} {at_home} : {missing:?}");
            assert!(seen.iter().any(|name| name.contains(", onglet ")));
        }
    }
}

/// Alt+Espace demande le menu de la fenêtre, une fois, et ne presse ni n'écrit rien.
#[test]
fn alt_espace_demande_le_menu_de_la_fenetre() {
    let events = [
        Event::Key {
            key: Key::Space,
            physical_key: Some(Key::Space),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::ALT,
        },
        Event::Text(" ".to_owned()),
    ];
    let mut window = ours(Theme::Light, [900.0, 700.0], Sample::Siege);
    seek(&mut window);
    at_once(&mut window, events.to_vec());
    window.run();
    assert_eq!(window.state().searched(), "");
    assert!(window.state_mut().title_bar().take_menu());
    assert!(!window.state_mut().title_bar().take_menu());
    // Sans notre barre, rien n'est retenu.
    let mut window = self::window(Sample::Siege);
    at_once(&mut window, events.to_vec());
    window.run();
    assert!(!window.state_mut().title_bar().take_menu());
}

/// Un double clic dans le vide n'a pas deux réponses : l'application n'y fait rien, Windows s'en charge.
#[test]
fn le_vide_ne_repond_pas_deux_fois() {
    let mut window = ours(Theme::Light, [900.0, 700.0], Sample::Siege);
    let empty = zones(&mut window).drag[0].center();
    for _ in 0..2 {
        click(&mut window, empty, Modifiers::NONE);
        assert!(!sent(&window, &ViewportCommand::Maximized(true)));
    }
    assert!(window.state().session().selection().is_empty());
}

/// Les images à regarder, dans les trois thèmes.
#[cfg(windows)]
mod images {
    use super::*;
    use kyf_desktop::title::Hover;
    use std::sync::PoisonError;

    fn tabs(window: &mut Window, count: usize) {
        for sample in Sample::MODELS.into_iter().cycle().take(count) {
            window.key_press_modifiers(CONTROL, Key::N);
            window.run();
            let card = format!("Partir du modèle « {} »", sample.name());
            // La fenêtre est basse : le modèle est peut-être défilé.
            window.get_by_label(&card).click_accesskit();
            window.run();
        }
        window.event(Event::PointerGone);
        window.run();
    }

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_la_barre() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        type Act = fn(&mut Window);
        let scenes: [(&str, [f32; 2], Act); 14] = [
            ("01-onglets-et-loupe", [1280.0, 320.0], |window| {
                tabs(window, 7);
                window.get_by_role_and_label(Role::Button, SEARCH).click();
                window.run();
                typed(window, "sw");
            }),
            ("02-etroit", [470.0, 540.0], |window| tabs(window, 2)),
            ("03-etroit-liste", [470.0, 540.0], |window| {
                tabs(window, 2);
                let list = window.query_all_by_role(Role::Button);
                let mut list = list.filter(|node| {
                    let label = node.accesskit_node().label().unwrap_or_default();
                    label.contains("autres fichiers ouverts")
                });
                list.next().unwrap().click();
            }),
            ("04-etroit-recherche", [470.0, 540.0], |window| {
                seek(window);
                typed(window, "sw");
            }),
            ("05-etroit-menu", [470.0, 640.0], |window| {
                window.get_by_label("Menu de kyfTopo").click();
            }),
            ("06-accueil-etroit", [470.0, 540.0], |window| {
                window.get_by_label("Mes schémas").click();
                window.event(Event::PointerGone);
            }),
            ("07-accueil-menu", [1280.0, 600.0], |window| {
                tabs(window, 2);
                window.get_by_label("Mes schémas").click();
                window.run();
                window.get_by_label("Menu de kyfTopo").click();
            }),
            ("08-un-onglet", [1280.0, 320.0], |_| {}),
            ("09-agrandie", [1280.0, 320.0], |window| {
                let root = egui::ViewportId::ROOT;
                window.input_mut().viewports.entry(root).or_default().maximized = Some(true);
            }),
            ("10-derriere", [1280.0, 320.0], |window| {
                tabs(window, 2);
                window.input_mut().focused = false;
                window.event(Event::WindowFocused(false));
            }),
            ("11-question", [900.0, 600.0], |window| {
                window.get_by_label("Menu de kyfTopo").click();
                window.run();
                window.get_by_label("Importer un schéma…").click();
                window.run();
                window.event(Event::PointerGone);
            }),
            ("12-fermer-survole", [900.0, 320.0], |window| {
                let close = place(window, "Fermer").center();
                window.hover_at(close);
                window.state_mut().title_bar().over = Hover::Over;
            }),
            ("13-fermer-enfonce", [900.0, 320.0], |window| {
                let close = place(window, "Fermer").center();
                window.hover_at(close);
                window.event(button(PointerButton::Primary, close, true));
                window.state_mut().title_bar().over = Hover::Pressed;
            }),
            ("14-tres-large", [3440.0, 400.0], |window| tabs(window, 2)),
        ];
        let only = std::env::var("KYFTOPO_SCENE").unwrap_or_default();
        for (theme, tone) in [
            (Theme::Light, "clair"),
            (Theme::Dark, "fonce"),
            (Theme::Dark, "contraste"),
        ] {
            for (name, size, act) in scenes.iter().filter(|(name, ..)| name.contains(&*only)) {
                let mut app = App::with(Sample::Siege, "Carte d'essai".to_owned());
                app.draw_window(true);
                let mut window = crate::open(builder(theme, *size, 1.0).wgpu(), app);
                theme::set_contrast(&window.ctx, tone == "contraste");
                settle(&mut window);
                act(&mut window);
                settle(&mut window);
                let image = window.render().unwrap();
                image.save(folder.join(format!("t-{name}-{tone}.png"))).unwrap();
            }
        }
    }
}
