//! Les champs qui s'ouvrent sur le plan : à qui vont les touches, et rien de ce qui est tapé ne se perd.

use super::*;

const NAME: &str = "Nom de l'équipement";
const LINE: &str = "Insérer un équipement";
const SEARCH: &str = "Chercher un équipement";

/// Tous ces événements dans une seule image, comme les envoie une dictée ou un poste chargé. Tout se relâche à la suivante.
fn at_once(window: &mut Window, events: Vec<Event>) {
    let ups: Vec<Event> = events
        .iter()
        .filter_map(|event| match event.clone() {
            Event::Key {
                key,
                physical_key,
                repeat,
                modifiers,
                ..
            } => Some(Event::Key {
                key,
                physical_key,
                pressed: false,
                repeat,
                modifiers,
            }),
            Event::PointerButton { pos, button: own, .. } => Some(button(own, pos, false)),
            _ => None,
        })
        .collect();
    for events in [events, ups] {
        window.input_mut().events.extend(events);
        window.step();
    }
}

fn text(text: &str) -> Event {
    Event::Text(text.to_owned())
}

fn press(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

/// Un schéma ouvert, un équipement choisi.
fn chosen(size: [f32; 2], name: &str) -> Window {
    let mut window = build(builder(Theme::Light, size, 1.0), Sample::Siege);
    let place = at(&window, name);
    click(&mut window, place, Modifiers::NONE);
    settle(&mut window);
    window
}

fn double_click(window: &mut Window, name: &str) {
    let place = at(window, name);
    for _ in 0..2 {
        click(window, place, Modifiers::NONE);
    }
}

fn renames(window: &Window) -> bool {
    window.query_by_label("Renommer").is_some()
}

/// Ce qui est écrit dans la recherche du catalogue.
fn catalog_text(window: &Window) -> Option<String> {
    let fields = window.query_all_by_role_and_label(Role::TextInput, SEARCH);
    let field = fields.last().filter(|_| shows_catalog(window))?;
    Some(field.accesskit_node().value().unwrap_or_default())
}

fn shows_catalog(window: &Window) -> bool {
    window.query_by_label_contains("Famille : ").is_some()
}

fn has(window: &Window, name: &str) -> bool {
    all_names(window).iter().any(|own| own == name)
}

/// La souris ouvre un champ : le clavier y est, la première fois comme les suivantes.
#[test]
fn un_champ_ouvert_a_la_souris_a_toujours_le_clavier() {
    let mut window = window(Sample::Siege);
    for (rank, name) in ["SW-Core", "PC-101", "PC-201"].into_iter().enumerate() {
        double_click(&mut window, name);
        settle(&mut window);
        assert_eq!(focused(&window).as_deref(), Some(NAME), "{rank}");
        letters(&mut window, &format!("Nom {rank}"));
        window.key_press(Key::Enter);
        settle(&mut window);
        assert!(has(&window, &format!("Nom {rank}")));
        // Le double clic suivant n'est pas un triple clic.
        window.run_steps(60);
    }
    let count = devices(&window).len();
    for rank in 0..3 {
        let button = window.get_by_label("Ajouter").rect().center();
        click(&mut window, button, Modifiers::NONE);
        window.run();
        letters(&mut window, "nas");
        window.run();
        assert_eq!(catalog_text(&window).as_deref(), Some("nas"), "{rank}");
        window.key_press(Key::Delete);
        window.run();
        for _ in 0..2 {
            window.key_press(Key::Escape);
            window.run();
        }
        assert!(!shows_catalog(&window));
    }
    assert_eq!(devices(&window).len(), count);
    for (rank, name) in ["Nom 0", "Nom 1", "FW-1"].into_iter().enumerate() {
        let place = at(&window, name);
        click(&mut window, place, Modifiers::NONE);
        window.run_steps(60);
        settle(&mut window);
        let field = window.get_by_label(NAME).rect().center();
        click(&mut window, field, Modifiers::NONE);
        letters(&mut window, &format!("Barre {rank}"));
        window.key_press(Key::Enter);
        settle(&mut window);
        assert!(has(&window, &format!("Barre {rank}")));
    }
}

/// Le texte qui suit le clic à la même image est déjà pour le champ.
#[test]
fn le_texte_qui_suit_le_double_clic_n_est_pas_perdu() {
    let mut window = window(Sample::Siege);
    for (name, new) in [("SW-Core", "Coeur"), ("PC-101", "Accueil")] {
        let place = at(&window, name);
        click(&mut window, place, Modifiers::NONE);
        window.event(button(PointerButton::Primary, place, true));
        window.step();
        window
            .input_mut()
            .events
            .extend([button(PointerButton::Primary, place, false), text(new)]);
        window.step();
        window.run();
        window.key_press(Key::Enter);
        settle(&mut window);
        assert!(has(&window, new), "{new}");
        window.run_steps(60);
    }
}

/// Tant que le catalogue est ouvert, rien de ce qui se tape n'atteint le plan.
#[test]
fn le_catalogue_ouvert_garde_les_touches_pour_lui() {
    let mut window = window(Sample::Siege);
    letters(&mut window, "a");
    window.run();
    let tile = window.get_by_label(TILE).rect().center();
    click(&mut window, tile, Modifiers::SHIFT);
    settle(&mut window);
    let before = devices(&window);
    for key in [
        Key::Delete,
        Key::Backspace,
        Key::ArrowLeft,
        Key::Enter,
        Key::Space,
        Key::Menu,
    ] {
        window.key_press(key);
        settle(&mut window);
        assert!(shows_catalog(&window), "{key:?}");
        assert!(!egui::Popup::is_any_open(&window.ctx), "{key:?}");
        assert_eq!(names_chosen(&window), ["IMP 1"], "{key:?}");
    }
    letters(&mut window, "hsa");
    settle(&mut window);
    assert_eq!(catalog_text(&window).as_deref(), Some("hsa"));
    assert_eq!(focused(&window).as_deref(), Some(SEARCH));
    // Un clic dans son fond, puis la liste des familles refermée : pareil.
    window.key_press(Key::Escape);
    window.run();
    let edge = area(&window, "Catalogue").left_center() + vec2(4.0, 0.0);
    click(&mut window, edge, Modifiers::NONE);
    letters(&mut window, "serveur");
    window.run();
    assert_eq!(catalog_text(&window).as_deref(), Some("serveur"));
    window.key_press(Key::Escape);
    window.run();
    window.get_by_label("Famille : Tous").click();
    window.run();
    window.key_press(Key::Escape);
    window.run();
    letters(&mut window, "vf");
    settle(&mut window);
    assert_eq!(catalog_text(&window).as_deref(), Some("vf"));
    assert_eq!(devices(&window), before);
    // Ctrl et une touche visent toujours le schéma.
    window.key_press(Key::Escape);
    window.run();
    click(&mut window, edge, Modifiers::NONE);
    window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    settle(&mut window);
    assert_eq!(devices(&window).len(), before.len() - 1);
}

/// La petite barre n'a plus sa place : le nom qui s'y écrit reste, comme après un clic ailleurs.
#[test]
fn la_petite_barre_qui_s_en_va_garde_le_nom() {
    type Act = fn(&mut Window);
    let acts: [(&str, Act); 2] = [
        ("molette", |window| {
            window.hover_at(pos2(60.0, 600.0));
            window.step();
            wheel(window, MouseWheelUnit::Line, 0.0, 12.0);
        }),
        ("lecteur d'écran", |window| {
            window.get_by_label("Ajouter").click_accesskit();
        }),
    ];
    for (name, act) in acts {
        let mut window = chosen([900.0, 700.0], "SW-Core");
        window.get_by_label(NAME).click();
        window.run();
        letters(&mut window, "Coeur");
        act(&mut window);
        settle(&mut window);
        assert!(window.query_by_label("Équipement choisi").is_none(), "{name}");
        assert!(has(&window, "Coeur"), "{name}");
        assert!(message(&window).contains("Renommé : Coeur."), "{name}");
        window.key_press(Key::Escape);
        window.run();
        assert_eq!(steps(&mut window), 1);
    }
}

/// La dernière lettre et ce qui ferme le champ arrivent ensemble : la lettre compte.
#[test]
fn la_derniere_lettre_n_est_jamais_perdue() {
    let away = pos2(60.0, 300.0);
    let none = Modifiers::NONE;
    let ends = [
        ("Entrée", vec![press(Key::Enter, none)]),
        ("Tab", vec![press(Key::Tab, none)]),
        ("Maj+Tab", vec![press(Key::Tab, Modifiers::SHIFT)]),
        (
            "clic",
            vec![
                Event::PointerMoved(away),
                button(PointerButton::Primary, away, true),
            ],
        ),
    ];
    for on_plan in [true, false] {
        for (name, end) in &ends {
            let mut window = chosen([900.0, 700.0], "SW-Core");
            if on_plan {
                window.key_press(Key::F2);
            } else {
                window.get_by_label(NAME).click();
            }
            window.run();
            if !on_plan {
                window.key_press_modifiers(Modifiers::COMMAND, Key::A);
            }
            letters(&mut window, "Coex");
            let mut events = vec![press(Key::Backspace, none), text("u"), text("r")];
            events.extend(end.iter().cloned());
            at_once(&mut window, events);
            settle(&mut window);
            assert!(has(&window, "Coeur"), "{name} {on_plan} {:?}", all_names(&window));
            if renames(&window) {
                window.key_press(Key::Escape);
                window.run();
            }
            assert_eq!(steps(&mut window), 1, "{name} {on_plan}");
        }
        let mut window = chosen([900.0, 700.0], "SW-Core");
        window.key_press(Key::F2);
        window.run();
        letters(&mut window, "Coeu");
        window.input_mut().events.push(text("r"));
        ask_to_close(&mut window);
        settle(&mut window);
        assert!(has(&window, "Coeur"));
    }
}

/// F2, le nom et Entrée d'un seul coup : une dictée, ou un logiciel qui tape à la place des mains.
#[test]
fn f2_suivi_du_nom_l_ecrit() {
    let none = Modifiers::NONE;
    let (f2, enter) = (press(Key::F2, none), press(Key::Enter, none));
    // La première fois, puis la seconde : egui ne se comporte pas de même.
    let mut window = chosen([900.0, 700.0], "SW-Core");
    for name in ["Coeur", "Centre"] {
        at_once(&mut window, vec![f2.clone(), text(name), enter.clone()]);
        settle(&mut window);
        assert!(has(&window, name) && !renames(&window), "{name}");
    }
    for name in ["Un", "Deux"] {
        at_once(&mut window, vec![f2.clone(), text(name)]);
        window.run();
        assert_eq!(focused(&window).as_deref(), Some(NAME));
        // Le curseur est après ce qui est déjà écrit.
        letters(&mut window, " bis");
        window.key_press(Key::Enter);
        settle(&mut window);
        assert!(has(&window, &format!("{name} bis")), "{:?}", all_names(&window));
    }
    // Entrée à l'image qui suit F2.
    let mut window = chosen([900.0, 700.0], "SW-Core");
    window.key_press(Key::F2);
    window.step();
    at_once(&mut window, vec![text("Coeur"), enter.clone()]);
    settle(&mut window);
    assert!(has(&window, "Coeur") && !renames(&window));
    // Deux noms à la suite.
    let mut window = chosen([900.0, 700.0], "PC-101");
    let tab = press(Key::Tab, none);
    at_once(
        &mut window,
        vec![f2.clone(), text("Un"), tab, text("Deux"), enter.clone()],
    );
    settle(&mut window);
    assert!(has(&window, "Un") && has(&window, "Deux") && !renames(&window));
    // Rien que des espaces : refusé, comme d'habitude.
    let mut window = chosen([900.0, 700.0], "SW-Core");
    at_once(&mut window, vec![f2, text(" "), enter]);
    window.run();
    assert!(renames(&window) && message(&window).contains("Un équipement doit avoir un nom."));
    assert_eq!(focused(&window).as_deref(), Some(NAME));
}

/// Échap : le champ, puis la tuile en main, puis le choix.
#[test]
fn echap_quitte_le_champ_avant_de_reposer_la_tuile() {
    let armed = || {
        let mut window = chosen([900.0, 700.0], "SW-Core");
        letters(&mut window, "a");
        window.run();
        window.get_by_label(TILE).click();
        window.run();
        window
    };
    let holds = |window: &Window| window.state().tools().placing().is_some();
    let escape = |window: &mut Window| {
        window.key_press(Key::Escape);
        window.run();
    };
    let last = |mut window: Window, name: &str| {
        assert!(holds(&window), "{name}");
        escape(&mut window);
        assert!(!holds(&window), "{name}");
        assert_eq!(names_chosen(&window), ["SW-Core"], "{name}");
        escape(&mut window);
        assert!(names_chosen(&window).is_empty(), "{name}");
    };
    // Le nom.
    let mut window = armed();
    window.key_press(Key::F2);
    window.run();
    letters(&mut window, "Coeur");
    escape(&mut window);
    assert!(!renames(&window) && has(&window, "SW-Core"));
    last(window, "nom");
    // Le texte du catalogue, puis le catalogue.
    let mut window = armed();
    letters(&mut window, "a");
    window.run();
    letters(&mut window, "nas");
    window.run();
    // La liste des familles, avant tout cela.
    window.get_by_label("Famille : Tous").click();
    window.run();
    escape(&mut window);
    assert!(holds(&window) && catalog_text(&window).as_deref() == Some("nas"));
    escape(&mut window);
    assert!(holds(&window) && catalog_text(&window).as_deref() == Some(""));
    escape(&mut window);
    assert!(!shows_catalog(&window));
    last(window, "catalogue");
    // La recherche du haut.
    let mut window = armed();
    window.get_by_label(SEARCH).focus();
    window.run();
    letters(&mut window, "pc");
    escape(&mut window);
    assert!(window.state().searched().is_empty());
    last(window, "recherche");
}

/// Dans la petite barre, Tab garde le nom et passe au bouton suivant ; Maj+Tab revient au précédent.
#[test]
fn tab_sort_de_la_petite_barre() {
    let write = |text: &str, modifiers| {
        let mut window = chosen([900.0, 700.0], "SW-Core");
        window.get_by_label(NAME).click();
        window.run();
        window.key_press_modifiers(Modifiers::COMMAND, Key::A);
        window.key_press(Key::Delete);
        letters(&mut window, text);
        window.key_press_modifiers(modifiers, Key::Tab);
        settle(&mut window);
        assert!(!renames(&window));
        assert!(names_chosen(&window).len() == 1);
        window
    };
    let window = write("Coeur", Modifiers::NONE);
    assert!(has(&window, "Coeur"));
    assert_eq!(focused(&window).as_deref(), Some("Connecter"));
    let mut window = write("Coeur", Modifiers::SHIFT);
    assert!(has(&window, "Coeur"));
    // Encore Maj+Tab : on recule toujours, sans revenir au nom.
    for _ in 0..5 {
        let before = focused(&window);
        assert!(before.is_some() && before.as_deref() != Some(NAME));
        window.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
        settle(&mut window);
        assert_ne!(focused(&window), before);
    }
    assert_eq!(steps(&mut window), 1);
    // Vide : l'ancien nom, sans message.
    let window = write("", Modifiers::SHIFT);
    assert!(has(&window, "SW-Core") && !window.state().session().can_undo());
    assert_ne!(focused(&window).as_deref(), Some(NAME));
}

/// La ligne « / » garde le clavier tant qu'elle est là.
#[test]
fn la_ligne_garde_le_clavier_et_se_ferme_avec_la_fenetre() {
    let open = || {
        let mut window = window(Sample::Empty);
        window.hover_at(pos2(300.0, 300.0));
        window.step();
        letters(&mut window, "/na");
        window.run();
        window
    };
    let mut window = open();
    let place = area(&window, "Insérer");
    let help = pos2(place.center().x, place.bottom() - 12.0);
    click(&mut window, help, Modifiers::NONE);
    window.run();
    letters(&mut window, "s");
    window.key_press(Key::Enter);
    settle(&mut window);
    assert_eq!(all_names(&window), ["NAS 1"]);
    // Une autre fenêtre passe devant.
    let mut window = open();
    window.event(Event::WindowFocused(false));
    window.run();
    assert!(window.query_by_label(LINE).is_none());
    window.event(Event::WindowFocused(true));
    window.run();
    assert!(window.query_by_label(LINE).is_none() && all_names(&window).is_empty());
}

/// Un seul champ à la fois.
#[test]
fn f2_ferme_le_catalogue() {
    for size in [[470.0, 540.0], [900.0, 700.0]] {
        let mut window = build(builder(Theme::Light, size, 1.0), Sample::Empty);
        letters(&mut window, "a");
        window.run();
        let tile = window
            .get_by_label("Ajouter : Switch administrable")
            .rect()
            .center();
        click(&mut window, tile, Modifiers::SHIFT);
        settle(&mut window);
        window.key_press(Key::F2);
        window.run();
        assert!(renames(&window) && !shows_catalog(&window), "{size:?}");
        letters(&mut window, "Accueil");
        window.key_press(Key::Enter);
        settle(&mut window);
        assert_eq!(all_names(&window), ["Accueil"]);
    }
}

/// Un message se pousse : le nom qui s'écrit reste à découvert, et l'équipement aussi quand il y a la place.
#[test]
fn un_message_ne_couvre_pas_le_nom_qui_s_ecrit() {
    let mut moved = 0;
    for size in [[470.0, 540.0], [900.0, 700.0], [3440.0, 1440.0]] {
        let screen = egui::Rect::from_min_size(pos2(0.0, 0.0), size.into());
        for (zoom, height) in [
            (0.3, 0.8),
            (1.0, 0.7),
            (1.0, 0.8),
            (1.0, 0.85),
            (2.5, 0.7),
            (2.5, 0.8),
        ] {
            let mut window = chosen(size, "SW-Core");
            let device = window.state().session().selected().unwrap().clone();
            let origin = Point::new(
                device.position.x - f64::from(size[0]) * 0.5 / zoom,
                device.position.y - f64::from(size[1]) * height / zoom,
            );
            window.state_mut().session_mut().set_view(View { zoom, origin });
            settle(&mut window);
            window.key_press(Key::F2);
            window.run();
            letters(&mut window, "Coeur");
            window.key_press(Key::Enter);
            settle(&mut window);
            let usual = area(&window, "Message");
            window.key_press(Key::F2);
            window.run();
            let what = format!("{size:?} {zoom} {height}");
            assert!(renames(&window) && window.query_by_label("Message").is_some());
            let (said, name) = (area(&window, "Message"), area(&window, "Renommer"));
            assert!(!said.intersects(name), "{what} {said:?} {name:?}");
            assert!(screen.contains_rect(said), "{what} {said:?}");
            for island in ISLANDS {
                assert!(!said.intersects(area(&window, island)), "{what} {island}");
            }
            // Il ne bouge que s'il le faut.
            assert_eq!(said != usual, usual.intersects(name), "{what}");
            moved += usize::from(said != usual);
            // Un refus : la phrase non plus n'est pas couverte.
            window.key_press(Key::Delete);
            window.key_press(Key::Enter);
            window.run();
            let below = name.expand2(vec2(0.0, 30.0));
            assert!(!area(&window, "Message").intersects(below), "{what}");
        }
    }
    assert!(moved > 3, "{moved}");
}
