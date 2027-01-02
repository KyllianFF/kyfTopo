//! Ajouter, copier, coller, dupliquer et renommer, dans l'application entière.

use super::attach::check_alone;
use super::modify::{ask_to_close, at, click, drag, focused, names_chosen, release, sent, written};
use super::*;

#[path = "writing.rs"]
mod writing;

const TILE: &str = "Ajouter : Imprimante ou multifonction";

fn devices(window: &Window) -> Vec<(String, f64, f64)> {
    let devices = window.state().session().document().devices().iter();
    let devices = devices.map(|device| (device.name.clone(), device.position.x, device.position.y));
    devices.collect()
}

/// Ce que dit le message.
pub(crate) fn message(window: &Window) -> String {
    let nodes = window.root().children_recursive();
    let said = nodes.filter_map(|node| {
        let node = node.accesskit_node();
        (node.role() == Role::Status).then(|| node.label()).flatten()
    });
    said.collect::<Vec<_>>().join(" | ")
}

pub(crate) fn letters(window: &mut Window, text: &str) {
    for letter in text.chars() {
        typed(window, &letter.to_string());
        window.step();
    }
}

/// Le dernier changement est arrivé dans le document, et lui seul.
fn steps(window: &mut Window) -> usize {
    let mut count = 0;
    while window.state().session().can_undo() {
        window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        window.run();
        count += 1;
    }
    count
}

fn catalog_is_open(window: &Window) -> bool {
    window.query_by_label("Famille : Tous").is_some()
}

/// Critère 12 : poser puis nommer, sans la souris.
#[test]
fn poser_puis_nommer_au_clavier_seul() {
    let mut window = window(Sample::Empty);
    window.key_press(Key::Tab);
    window.run();
    letters(&mut window, "aimp");
    window.run();
    window.key_press(Key::Tab);
    window.run();
    assert_eq!(focused(&window).as_deref(), Some(TILE));
    window.key_press(Key::Enter);
    settle(&mut window);
    assert!(!catalog_is_open(&window));
    assert_eq!(names_chosen(&window), ["IMP 1"]);
    assert!(message(&window).contains("Imprimante ou multifonction posé sur le plan : IMP 1."));
    assert_eq!(
        focused(&window).as_deref(),
        Some("IMP 1, Imprimante ou multifonction, choisi")
    );
    window.key_press(Key::F2);
    window.run();
    assert_eq!(focused(&window).as_deref(), Some("Nom de l'équipement"));
    letters(&mut window, "Imprimante");
    window.key_press(Key::Enter);
    settle(&mut window);
    assert_eq!(all_names(&window), ["Imprimante"]);
    assert!(message(&window).contains("Renommé : Imprimante."));
    assert_eq!(
        focused(&window).as_deref(),
        Some("Imprimante, Imprimante ou multifonction, choisi")
    );
    assert_eq!(steps(&mut window), 2);
}

/// Critère 5 : le signe compte, pas la touche.
#[test]
fn la_barre_oblique_s_ouvre_sur_tous_les_claviers() {
    let french = (Key::Colon, Modifiers::SHIFT);
    let american = (Key::Slash, Modifiers::NONE);
    for (key, modifiers) in [french, american] {
        let mut window = window(Sample::Empty);
        window.key_press_modifiers(modifiers, key);
        typed(&window, "/");
        window.run();
        assert!(window.query_by_label("Insérer un équipement").is_some());
        // Le signe qui ouvre la ligne n'y est pas écrit.
        let field = window.get_by_role_and_label(Role::TextInput, "Insérer un équipement");
        assert_eq!(field.accesskit_node().value().unwrap_or_default(), "");
    }
}

/// Critères 4 et 13.
#[test]
fn la_ligne_tient_dans_chaque_coin_et_pose_sous_le_pointeur() {
    let (wide, tall) = (470.0, 540.0);
    let screen = egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(wide, tall));
    let corners = [
        pos2(1.0, 120.0),
        pos2(wide - 1.0, 120.0),
        pos2(1.0, tall - 33.0),
        pos2(wide - 1.0, tall - 33.0),
        pos2(235.0, 300.0),
    ];
    for corner in corners {
        let mut window = build(builder(Theme::Light, [wide, tall], 1.0), Sample::Empty);
        window.hover_at(corner);
        window.step();
        letters(&mut window, "/");
        window.run();
        let line = area(&window, "Insérer");
        assert!(screen.contains_rect(line), "{corner:?}");
        for bar in [TITLE_BAR, FOOT] {
            assert!(!line.intersects(area(&window, bar)), "{corner:?} {bar} {line:?}");
        }
        let rows = window.root().children_recursive().filter_map(|node| {
            let node = node.accesskit_node();
            (node.role() == Role::ListBoxOption)
                .then(|| node.label())
                .flatten()
        });
        let wanted = [
            "Switch administrable",
            "Switch de cœur (core)",
            "Routeur",
            "Pare-feu",
            "Répartiteur de charge",
            "Point d'accès Wi-Fi",
        ];
        assert_eq!(rows.collect::<Vec<_>>(), wanted);
        // Le pointeur est maintenant sur la ligne : c'est l'ancienne place qui compte.
        let plan = window
            .state()
            .session()
            .view()
            .to_plan(Point::new(corner.x.into(), corner.y.into()));
        letters(&mut window, "SW");
        window.key_press(Key::Enter);
        settle(&mut window);
        let posed = devices(&window);
        let [(name, x, y)] = &posed[..] else {
            panic!("{posed:?}")
        };
        assert_eq!(name, "SW 1");
        assert!(
            (x - plan.x).abs() <= 10.0 && (y - plan.y).abs() <= 10.0,
            "{posed:?} {plan:?}"
        );
        assert!(window.query_by_label("Insérer un équipement").is_none());
    }
}

#[test]
fn la_ligne_choisit_en_boucle_au_clic_et_se_ferme() {
    let mut window = window(Sample::Empty);
    window.hover_at(pos2(300.0, 300.0));
    window.step();
    letters(&mut window, "/");
    window.run();
    window.key_press(Key::ArrowUp);
    window.run();
    window.key_press(Key::Enter);
    settle(&mut window);
    assert_eq!(names_chosen(&window), ["AP 1"]);
    letters(&mut window, "/");
    window.run();
    let row = window.get_by_role_and_label(Role::ListBoxOption, "Pare-feu");
    row.click();
    settle(&mut window);
    assert_eq!(names_chosen(&window), ["FW 1"]);
    // Échap ferme, et ne touche pas au choix ; un clic ailleurs aussi.
    letters(&mut window, "/zz");
    window.run();
    assert!(message(&window).contains("Aucun équipement ne correspond."));
    window.key_press(Key::Enter);
    window.run();
    window.key_press(Key::Escape);
    window.run();
    assert!(window.query_by_label("Insérer un équipement").is_none());
    assert_eq!(names_chosen(&window), ["FW 1"]);
    letters(&mut window, "/");
    window.run();
    // À côté de la ligne, où qu'elle se soit ouverte.
    let elsewhere = area(&window, "Insérer").right_top() + vec2(20.0, 20.0);
    click(&mut window, elsewhere, Modifiers::NONE);
    window.run();
    assert!(window.query_by_label("Insérer un équipement").is_none());
    assert_eq!(devices(&window).len(), 2);
}

/// Critère 6.
#[test]
fn maj_et_dix_clics_posent_dix_equipements_sans_fermer() {
    let mut window = window(Sample::Empty);
    window.get_by_label("Ajouter").click();
    window.run();
    assert_eq!(focused(&window).as_deref(), Some(CATALOG_SEARCH));
    for _ in 0..10 {
        let tile = window
            .get_by_label("Ajouter : Switch administrable")
            .rect()
            .center();
        click(&mut window, tile, Modifiers::SHIFT);
        window.run();
        assert!(catalog_is_open(&window));
    }
    let all = devices(&window);
    assert_eq!(all.len(), 10);
    // Le catalogue ne laisse qu'une bande du plan : ils s'y serrent plutôt que d'en sortir, sans se recouvrir ni cacher un nom.
    settle(&mut window);
    for (name, ..) in &all {
        check_alone(&window, name, "dix de suite");
    }
    window.key_press(Key::Escape);
    window.run();
    assert!(!catalog_is_open(&window));
    assert_eq!(names_chosen(&window), ["SW 10"]);
    assert_eq!(steps(&mut window), 10);
}

#[test]
fn une_tuile_armee_se_pose_au_clic_ou_s_oublie() {
    let mut window = window(Sample::Siege);
    let before = devices(&window).len();
    let arm = |window: &mut Window| {
        letters(window, "a");
        window.run();
        window.get_by_label(TILE).click();
        window.run();
    };
    arm(&mut window);
    assert!(!catalog_is_open(&window));
    let said = "Imprimante ou multifonction : cliquez sur le plan à l'endroit voulu. Échap pour renoncer.";
    assert!(message(&window).contains(said));
    // Sous le pointeur sur le plan, avec le nom de sa tuile ; pas sur une barre.
    let shows = |window: &Window| written(window).iter().any(|(text, _)| text == "Imprimante");
    window.hover_at(pos2(100.0, 200.0));
    window.run();
    assert!(shows(&window));
    let bar = area(&window, "Outils").center();
    window.hover_at(bar);
    window.run();
    assert!(!shows(&window));
    // La consigne reste : elle n'a pas la durée d'un message.
    window.run_steps(700);
    assert!(message(&window).contains(said));
    window.key_press(Key::Escape);
    window.run();
    assert!(!message(&window).contains(said));
    click(&mut window, pos2(100.0, 200.0), Modifiers::NONE);
    settle(&mut window);
    assert_eq!(devices(&window).len(), before);
    arm(&mut window);
    // « Ajouter » rouvre le catalogue ; la même tuile la repose.
    window.get_by_label("Ajouter").click();
    window.run();
    window.get_by_label(TILE).click();
    window.run();
    assert!(catalog_is_open(&window) && window.state().tools().placing().is_none());
    window.key_press(Key::Escape);
    window.run();
    arm(&mut window);
    click(&mut window, pos2(100.0, 200.0), Modifiers::NONE);
    settle(&mut window);
    assert_eq!(names_chosen(&window), ["IMP 1"]);
    assert!((at(&window, "IMP 1") - pos2(100.0, 200.0)).length() < 20.0);
    assert_eq!(steps(&mut window), 1);
}

#[test]
fn une_tuile_se_glisse_jusqu_au_plan() {
    let mut window = window(Sample::Siege);
    let before = devices(&window).len();
    letters(&mut window, "a");
    window.run();
    let bar = area(&window, "Outils").center();
    let plan = pos2(100.0, 200.0);
    let tile = window.get_by_label(TILE).rect().center();
    drag(&mut window, tile, bar);
    assert!(window.state().tools().placing().is_some());
    release(&mut window, bar);
    settle(&mut window);
    assert_eq!(devices(&window).len(), before);
    assert!(window.state().tools().placing().is_none() && catalog_is_open(&window));
    // Abandonnée par Échap, elle ne se pose pas en se relâchant.
    drag(&mut window, tile, plan);
    window.key_press(Key::Escape);
    window.step();
    release(&mut window, plan);
    settle(&mut window);
    assert_eq!(devices(&window).len(), before);
    drag(&mut window, tile, plan);
    assert!(window.state().tools().preview().is_some());
    release(&mut window, plan);
    settle(&mut window);
    assert_eq!(names_chosen(&window), ["IMP 1"]);
    assert!((at(&window, "IMP 1") - plan).length() < 20.0);
    assert!(!catalog_is_open(&window));
}

/// Tout ce qui arrive pendant une image lente, d'un coup. Ailleurs, l'essai donne une image à chaque événement.
pub(crate) fn at_once(window: &mut Window, events: Vec<Event>) {
    let mut events = events;
    loop {
        window.state_mut().pace(&mut events);
        if events.is_empty() {
            break;
        }
        window.input_mut().events.append(&mut events);
        window.step();
    }
}

#[test]
fn une_image_lente_ne_perd_ni_la_tuile_qui_glisse_ni_la_lettre_apres_un_clic() {
    let press = |pos, pressed| button(PointerButton::Primary, pos, pressed);
    let mut window = window(Sample::Empty);
    letters(&mut window, "aimp");
    window.run();
    let (from, to) = (window.get_by_label(TILE).rect().center(), pos2(360.0, 200.0));
    let mut events = vec![Event::PointerMoved(from), press(from, true)];
    events.extend((1..=6).map(|step| Event::PointerMoved(from.lerp(to, step as f32 / 6.0))));
    events.push(press(to, false));
    at_once(&mut window, events);
    settle(&mut window);
    assert_eq!(names_chosen(&window), ["IMP 1"]);
    assert!((at(&window, "IMP 1") - to).length() < 20.0 && !catalog_is_open(&window));

    // Le catalogue et le menu des ports prennent ce qui se tape, sauf dans la recherche du haut.
    for opener in ["a", "c"] {
        let mut window = build(builder(Theme::Light, [900.0, 700.0], 1.0), Sample::Siege);
        // La loupe : le champ qu'elle ouvre prend les lettres de la même image.
        let field = window.get_by_label(SEARCH).rect().center();
        let place = at(&window, "SW-Core");
        click(&mut window, place, Modifiers::NONE);
        letters(&mut window, opener);
        window.run();
        let mut events = vec![
            Event::PointerMoved(field),
            press(field, true),
            press(field, false),
        ];
        events.extend(["n", "a", "s"].map(|letter| Event::Text(letter.to_owned())));
        at_once(&mut window, events);
        window.run();
        assert_eq!(window.state().searched(), "nas", "{opener}");
    }
}

/// Rien ne clignote entre la pose et l'arrivée du plan calculé.
#[test]
fn ce_qui_se_pose_se_voit_a_chaque_image() {
    let mut window = window(Sample::Siege);
    animate(&mut window);
    letters(&mut window, "a");
    window.run();
    window.get_by_label(TILE).click();
    window.run();
    let place = pos2(100.0, 200.0);
    click(&mut window, place, Modifiers::NONE);
    let posed = at(&window, "IMP 1");
    for step in 0..30 {
        let near = pictures(&window).into_iter();
        let near = near.filter(|(rect, _)| (rect.center() - posed).length() < 10.0);
        // Le trait, le fond du relief, sa forme décalée, et l'icône.
        assert!(near.count() >= 3, "image {step}");
        window.step();
    }
}

#[test]
fn le_catalogue_cherche_range_et_se_parcourt_au_clavier() {
    let mut window = window(Sample::Siege);
    let tiles = |window: &Window| {
        let nodes = window.root().children_recursive();
        let names = nodes.filter_map(|node| node.accesskit_node().label());
        let tiles = names.filter_map(|name| name.strip_prefix("Ajouter : ").map(str::to_owned));
        tiles.collect::<Vec<_>>()
    };
    letters(&mut window, "a");
    window.run();
    assert_eq!(tiles(&window).len(), 52);
    // Critère 3.
    letters(&mut window, "COEUR");
    window.run();
    assert_eq!(tiles(&window), ["Switch de cœur (core)"]);
    // Échap vide d'abord, puis ferme ; Suppr et les lettres n'ont rien fait au schéma.
    window.key_press(Key::Escape);
    window.run();
    assert_eq!(tiles(&window).len(), 52);
    assert_eq!(focused(&window).as_deref(), Some(CATALOG_SEARCH));
    letters(&mut window, "zzz");
    window.run();
    assert!(tiles(&window).is_empty());
    let nobody = "Aucun équipement ne correspond. L'équipement « Générique » convient à tout le reste.";
    assert!(message(&window).contains(nobody));
    window.key_press(Key::Escape);
    window.run();
    // Une famille ; puis taper revient à toutes.
    window.get_by_label("Famille : Tous").click();
    window.run();
    window
        .get_by_role_and_label(Role::MenuItemRadio, "Stockage")
        .click();
    window.run();
    let stored = tiles(&window).len();
    assert!((1..20).contains(&stored));
    letters(&mut window, "switch");
    window.run();
    assert!(catalog_is_open(&window));
    window.key_press(Key::Escape);
    window.run();
    // Les flèches, Début et Fin ; un seul arrêt de Tab pour toutes les tuiles.
    window.key_press(Key::ArrowDown);
    window.run();
    let mut read = vec![focused(&window).unwrap_or_default()];
    for key in [
        Key::ArrowRight,
        Key::ArrowDown,
        Key::ArrowUp,
        Key::ArrowLeft,
        Key::End,
        Key::Home,
    ] {
        window.key_press(key);
        window.run();
        read.push(focused(&window).unwrap_or_default());
    }
    let all = tiles(&window);
    let wanted = [0, 1, 7, 1, 0, 51, 0].map(|rank: usize| format!("Ajouter : {}", all[rank]));
    assert_eq!(read, wanted);
    window.key_press(Key::ArrowUp);
    window.run();
    window.key_press(Key::Tab);
    window.run();
    assert_eq!(focused(&window), Some(wanted[0].clone()));
    // Taper depuis une tuile reprend la recherche.
    letters(&mut window, "nas");
    window.run();
    assert_eq!(tiles(&window)[0], "NAS");
    window.key_press(Key::Tab);
    window.run();
    window.key_press(Key::Tab);
    window.run();
    assert!(!focused(&window).unwrap_or_default().starts_with("Ajouter : "));
    assert!(!window.state().session().can_undo());
}

/// Une fenêtre presque refermée ne laisse aucune largeur : rien ne s'arrête, et le catalogue revient ensuite.
#[test]
fn une_fenetre_presque_refermee_n_arrete_rien() {
    let mut window = window(Sample::Siege);
    letters(&mut window, "a");
    window.run();
    let before = area(&window, "Catalogue");
    let whole = window.ctx.content_rect().size();
    for (width, height) in [
        (60.0, 60.0),
        (30.0, 700.0),
        (29.0, 30.0),
        (10.0, 10.0),
        (1.0, 1.0),
    ] {
        window.set_size(vec2(width, height));
        window.run();
    }
    window.set_size(whole);
    window.run();
    assert_eq!(area(&window, "Catalogue"), before);
}

#[test]
fn le_catalogue_tient_a_toutes_les_tailles() {
    for size in [[470.0, 540.0], [619.0, 540.0], [1440.0, 900.0], [3440.0, 1440.0]] {
        let mut window = build(builder(Theme::Light, size, 1.0), Sample::Siege);
        let screen = egui::Rect::from_min_size(pos2(0.0, 0.0), size.into());
        letters(&mut window, "a");
        window.run();
        let place = area(&window, "Catalogue");
        assert!(
            screen.contains_rect(place) && place.height() > 180.0,
            "{size:?} {place:?}"
        );
        for island in ISLANDS {
            assert!(!place.intersects(area(&window, island)), "{size:?} {island}");
        }
        // Posé sans pointeur : le message passe au-dessus du catalogue.
        let tile = window.get_by_label("Ajouter : Routeur").rect().center();
        click(&mut window, tile, Modifiers::SHIFT);
        settle(&mut window);
        let said = area(&window, "Message");
        assert!(
            screen.contains_rect(said) && !said.intersects(place),
            "{size:?} {said:?}"
        );
    }
}

/// Ce qui se pose sans pointeur se voit en entier, sans fermer le catalogue, tant qu'il y a la place.
#[test]
fn ce_qui_se_pose_sans_pointeur_se_voit_sans_fermer_le_catalogue() {
    for (size, count) in [([1280.0, 800.0], 8), ([470.0, 540.0], 3)] {
        let mut window = build(builder(Theme::Light, size, 1.0), Sample::Empty);
        letters(&mut window, "a");
        window.run();
        for _ in 0..count {
            let tile = window.get_by_label("Ajouter : Routeur").rect().center();
            click(&mut window, tile, Modifiers::SHIFT);
            settle(&mut window);
        }
        let mut covers: Vec<_> = ISLANDS.iter().map(|island| area(&window, island)).collect();
        covers.push(area(&window, "Catalogue"));
        covers.push(area(&window, "Message"));
        let screen = egui::Rect::from_min_size(pos2(0.0, 0.0), size.into());
        let session = window.state().session();
        assert_eq!(session.document().devices().len(), count);
        for device in session.document().devices() {
            let place = session.place(&device.id).unwrap();
            let pos = |point: Point| pos2(point.x as f32, point.y as f32);
            let place = egui::Rect::from_min_max(pos(place.min), pos(place.max));
            assert!(screen.contains_rect(place), "{size:?} {place:?}");
            for cover in &covers {
                assert!(
                    !cover.intersects(place),
                    "{size:?} {} {place:?} {cover:?}",
                    device.name
                );
            }
            let place = device.position;
            assert_eq!((place.x % 20.0, place.y % 20.0), (0.0, 0.0), "{size:?}");
        }
    }
}

/// Un appui sur Échap, un effet, du plus proche au plus lointain.
#[test]
fn echap_ferme_un_champ_a_la_fois() {
    let mut window = window(Sample::Siege);
    let core = at(&window, "SW-Core");
    let escape = |window: &mut Window| {
        window.key_press(Key::Escape);
        window.run();
    };
    let shows_search = |window: &Window| window.state().searched() == "sw" && is_shown(window, "Recherche");
    let search = |window: &mut Window| {
        seek(window);
        letters(window, "sw");
        window.run();
        assert!(shows_search(window));
    };
    search(&mut window);
    // Un clic sur le plan ferme la recherche, et choisit.
    click(&mut window, core, Modifiers::NONE);
    window.run();
    let chosen = |window: &Window| names_chosen(window) == ["SW-Core"];
    assert!(window.state().searched().is_empty() && chosen(&window));
    // Le nom, puis le choix.
    window.key_press(Key::F2);
    window.run();
    escape(&mut window);
    assert!(window.query_by_label("Renommer").is_none());
    assert!(chosen(&window));
    // La ligne « / », rien d'autre.
    letters(&mut window, "/");
    window.run();
    escape(&mut window);
    assert!(window.query_by_label("Insérer un équipement").is_none());
    assert!(chosen(&window));
    // La recherche ouverte par-dessus le catalogue, le texte du catalogue, le catalogue, le choix.
    letters(&mut window, "anas");
    window.run();
    assert!(window.query_by_label("Ajouter : Switch administrable").is_none());
    search(&mut window);
    escape(&mut window);
    assert!(chosen(&window) && window.state().searched().is_empty());
    assert!(window.query_by_label("Ajouter : Switch administrable").is_none());
    window
        .get_by_role_and_label(Role::TextInput, CATALOG_SEARCH)
        .focus();
    window.run();
    escape(&mut window);
    assert!(window.query_by_label("Ajouter : Switch administrable").is_some());
    escape(&mut window);
    assert!(!catalog_is_open(&window) && chosen(&window));
    escape(&mut window);
    assert!(names_chosen(&window).is_empty());
    // Un bouton hors du catalogue rend d'abord le clavier.
    letters(&mut window, "a");
    window.run();
    window.get_by_label("Tout voir").focus();
    window.run();
    escape(&mut window);
    assert!(catalog_is_open(&window));
    escape(&mut window);
    assert!(!catalog_is_open(&window));
}

/// Rien ne se perd sans question.
#[test]
fn fermer_pendant_un_renommage_ou_un_glissement_pose_la_question() {
    use egui::ViewportCommand::CancelClose;
    let stays = |window: &mut Window| {
        ask_to_close(window);
        assert!(sent(window, &CancelClose));
        window.run();
        assert!(window.query_by_label("Rester").is_some());
        window.key_press(Key::Escape);
        settle(window);
        assert!(window.query_by_label("Rester").is_none());
    };
    let rename = |text: &str| {
        let mut window = window(Sample::Siege);
        let core = at(&window, "SW-Core");
        click(&mut window, core, Modifiers::NONE);
        window.key_press(Key::F2);
        window.run();
        letters(&mut window, text);
        window.run();
        window
    };
    let mut named = rename("Coeur");
    stays(&mut named);
    assert!(all_names(&named).contains(&"Coeur".to_owned()));
    assert_eq!(steps(&mut named), 1);
    // Le même nom ne change rien : la fenêtre se ferme.
    let mut same = rename("SW-Core");
    ask_to_close(&mut same);
    assert!(!sent(&same, &CancelClose));

    let plan = pos2(100.0, 200.0);
    let carry = |to: egui::Pos2| {
        let mut window = window(Sample::Siege);
        letters(&mut window, "a");
        window.run();
        let tile = window.get_by_label(TILE).rect().center();
        drag(&mut window, tile, to);
        window
    };
    let mut carried = carry(plan);
    stays(&mut carried);
    release(&mut carried, plan);
    settle(&mut carried);
    assert_eq!(names_chosen(&carried), ["IMP 1"]);
    assert!(!catalog_is_open(&carried));
    assert_eq!(steps(&mut carried), 1);
    // Au-dessus d'une barre, elle ne se poserait pas : rien à perdre.
    let bar = area(&carried, "Outils").center();
    let mut nowhere = carry(bar);
    ask_to_close(&mut nowhere);
    assert!(!sent(&nowhere, &CancelClose));
}

/// La question passe devant ce qui s'écrit.
#[test]
fn les_lettres_ne_vont_a_aucun_champ_sous_la_question() {
    for open in ["a", "/"] {
        let mut window = window(Sample::Siege);
        // Dès le début : un plan lent laisserait le temps de garder un brouillon, et kyfTopo se fermerait sans rien demander.
        window
            .state_mut()
            .set_store(Box::new(kyf_desktop::store::Nowhere::new(false)));
        letters(&mut window, "s");
        settle(&mut window);
        letters(&mut window, open);
        window.run();
        ask_to_close(&mut window);
        window.run();
        assert!(window.query_by_label("Rester").is_some());
        letters(&mut window, "nas");
        window.run();
        assert_eq!(all_names(&window).len(), devices(&window).len());
        let writes = written(&window).iter().any(|(text, _)| text == "nas");
        assert!(!writes, "{open}");
        window.key_press(Key::Escape);
        window.run();
        assert!(window.query_by_label("Rester").is_none());
    }
}

/// Changer de schéma garde le nom en cours d'écriture, même sans clic : un lecteur d'écran n'en fait pas.
#[test]
fn changer_de_schema_garde_le_nom_en_cours() {
    let mut window = window(Sample::Siege);
    let core = at(&window, "SW-Core");
    click(&mut window, core, Modifiers::NONE);
    window.key_press(Key::F2);
    window.run();
    letters(&mut window, "Coeur");
    window.run();
    window.get_by_label("Nouveau schéma").click_accesskit();
    settle(&mut window);
    assert!(all_names(&window).is_empty());
    window
        .get_by_label("Nouveau schéma, onglet 1 sur 2, sans fichier")
        .click_accesskit();
    settle(&mut window);
    assert!(all_names(&window).contains(&"Coeur".to_owned()));
}

/// Le texte donné au presse-papiers à cette image.
fn copied(window: &Window) -> Option<String> {
    let commands = &window.output().platform_output.commands;
    commands.iter().find_map(|command| match command {
        egui::OutputCommand::CopyText(text) => Some(text.clone()),
        _ => None,
    })
}

#[test]
fn copier_donne_les_noms_a_windows_et_coller_ne_lit_que_la_copie_interne() {
    let mut window = window(Sample::Siege);
    for name in ["SW-Etage2", "PC-201"] {
        let place = at(&window, name);
        click(&mut window, place, Modifiers::COMMAND);
    }
    window.event(Event::Copy);
    window.step();
    assert_eq!(copied(&window).as_deref(), Some("SW-Etage2\r\nPC-201"));
    assert!(message(&window).contains("Copié (2) : Ctrl+V pour coller, ici ou dans un autre schéma."));
    window.event(Event::Cut);
    window.step();
    // Dans un autre schéma, quoi que Windows ait dans son presse-papiers.
    window.get_by_label("Nouveau schéma").click();
    window.run();
    let picture = std::sync::Arc::new(egui::ColorImage::filled([1, 1], egui::Color32::WHITE));
    for event in [Event::Paste("switch".to_owned()), Event::PasteImage(picture)] {
        window.event(event);
        settle(&mut window);
    }
    let names: Vec<_> = devices(&window).into_iter().map(|(name, ..)| name).collect();
    assert_eq!(
        names,
        [
            "SW-Etage2 copie",
            "PC-201 copie",
            "SW-Etage2 copie 2",
            "PC-201 copie 2"
        ]
    );
    assert_eq!(names_chosen(&window), ["SW-Etage2 copie 2", "PC-201 copie 2"]);
    assert_eq!(window.state().session().document().links().len(), 2);
    assert!(message(&window).contains("Collé."));
    window.key_press_modifiers(Modifiers::COMMAND, Key::D);
    settle(&mut window);
    assert_eq!(devices(&window).len(), 6);
    // Annuler puis Suppr : rien d'autre ne part.
    window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    window.key_press(Key::Delete);
    settle(&mut window);
    assert_eq!(devices(&window).len(), 4);
    // Dans un champ, copier et coller sont pour le champ.
    seek(&mut window);
    window.event(Event::Paste("pc".to_owned()));
    window.run();
    assert_eq!(window.state().searched(), "pc");
    assert_eq!(devices(&window).len(), 4);
}

fn key(key: Key, pressed: bool, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: Some(key),
        pressed,
        repeat: false,
        modifiers,
    }
}

/// eframe, quand la fenêtre est réduite : l'application ne se dessine pas, et l'entrée déjà passée par le crochet lui revient,
/// devant la nouvelle.
#[derive(Default)]
struct Host {
    pending: Vec<Event>,
    seen: Vec<Event>,
}

impl Host {
    fn frame(&mut self, window: &mut Window, new: Vec<Event>, is_visible: bool) {
        let mut events = std::mem::take(&mut self.pending);
        events.extend(new);
        window.state_mut().pace(&mut events);
        if is_visible {
            self.seen.extend(events.clone());
            window.input_mut().events.append(&mut events);
            window.step();
        } else {
            self.pending = events;
        }
    }
}

#[test]
fn une_fenetre_reduite_pendant_un_glisser_garde_l_ordre_des_gestes() {
    let press = |pos, pressed| button(PointerButton::Primary, pos, pressed);
    for hidden in [0, 1, 2, 3, 6, 40] {
        let mut window = window(Sample::Siege);
        let from = at(&window, "PC-201");
        let to = from + vec2(60.0, 40.0);
        let mut sent = vec![Event::PointerMoved(from), press(from, true)];
        sent.extend([
            Event::PointerMoved(to),
            press(to, false),
            Event::WindowFocused(false),
        ]);
        let mut host = Host::default();
        host.frame(&mut window, sent.clone(), hidden == 0);
        for _ in 1..hidden {
            host.frame(&mut window, Vec::new(), false);
        }
        sent.push(Event::WindowFocused(true));
        host.frame(&mut window, vec![Event::WindowFocused(true)], true);
        for _ in 0..4 {
            host.frame(&mut window, Vec::new(), true);
        }
        assert_eq!(format!("{:?}", host.seen), format!("{sent:?}"), "{hidden} images");
        assert!(
            !window.ctx.input(|input| input.pointer.any_down()),
            "{hidden} images"
        );
    }
}

/// Ce qui attend redemande une image, mais pas quand la fenêtre est réduite : elle tournerait sans fin.
#[test]
fn ce_qui_attend_ne_redemande_une_image_que_si_elle_se_voit() {
    let pos = pos2(400.0, 300.0);
    let mut window = window(Sample::Empty);
    settle(&mut window);
    let click = [true, false].map(|pressed| button(PointerButton::Primary, pos, pressed));
    let mut host = Host::default();
    host.frame(&mut window, click.to_vec(), false);
    assert!(!window.ctx.has_requested_repaint());
    host.frame(&mut window, Vec::new(), true);
    assert!(window.ctx.has_requested_repaint());
}

/// V relâchée sans que son appui soit arrivé ici ne suffit pas : seul Ctrl enfoncé ici, sur le plan, demande un collage.
#[test]
fn rien_ne_se_colle_sans_ctrl_v_sur_le_plan() {
    let held = Event::ModifiersChanged;
    let text = |text: &str| Event::Text(text.to_owned());
    let (ctrl, none) = (Modifiers::COMMAND, Modifiers::NONE);
    let (v, up) = (key(Key::V, true, none), |modifiers| key(Key::V, false, modifiers));
    let (f2, enter) = (key(Key::F2, true, none), key(Key::Enter, true, none));
    let win = |pressed, modifiers| key(Key::SuperLeft, pressed, modifiers);
    let focus = Event::WindowFocused;
    let cases = [
        ("la lettre v", vec![vec![v.clone(), text("v")], vec![up(none)]]),
        ("Win+V", vec![vec![held(none), win(true, none)], vec![up(none)]]),
        (
            "Ctrl+C, puis Win+V aussitôt",
            vec![
                vec![held(ctrl)],
                vec![held(none)],
                vec![held(none), win(true, none)],
                vec![up(none)],
            ],
        ),
        (
            "Ctrl+Win+V",
            vec![
                vec![held(ctrl)],
                vec![held(ctrl), win(true, ctrl)],
                vec![up(ctrl)],
            ],
        ),
        (
            "Win+Ctrl+V",
            vec![
                vec![held(none), win(true, none)],
                vec![held(ctrl)],
                vec![up(ctrl)],
            ],
        ),
        (
            "Ctrl+Maj+V pris par un autre logiciel",
            vec![
                vec![held(ctrl)],
                vec![held(ctrl | Modifiers::SHIFT)],
                vec![held(ctrl)],
                vec![up(ctrl)],
            ],
        ),
        (
            "V tenue ailleurs, relâchée ici",
            vec![vec![focus(false)], vec![focus(true)], vec![up(none)]],
        ),
        (
            "Ctrl et V tenues ailleurs, relâchées ici",
            vec![vec![focus(false)], vec![held(ctrl), focus(true)], vec![up(ctrl)]],
        ),
        (
            "Ctrl relâché depuis longtemps",
            vec![vec![held(ctrl)], vec![held(none)], vec![], vec![up(none)]],
        ),
        (
            "F2 et v dans une image, puis Entrée",
            vec![
                vec![f2.clone(), v.clone(), text("v")],
                vec![enter.clone()],
                vec![up(none)],
            ],
        ),
        (
            "F2, v et Entrée dans une image",
            vec![vec![f2.clone(), v, text("v"), enter.clone()], vec![up(none)]],
        ),
        (
            "Ctrl+V dans le champ, puis Entrée",
            vec![
                vec![f2.clone()],
                vec![held(ctrl)],
                vec![enter.clone()],
                vec![up(ctrl)],
            ],
        ),
        (
            "Ctrl+V et Entrée dans le champ, en une image",
            vec![vec![f2], vec![held(ctrl), enter], vec![up(ctrl)]],
        ),
    ];
    for (name, frames) in cases {
        let mut window = window(Sample::Siege);
        let place = at(&window, "PC-201");
        click(&mut window, place, none);
        window.event(Event::Copy);
        window.step();
        for events in frames {
            // Rien : le temps passe.
            let steps = if events.is_empty() { 40 } else { 1 };
            window.input_mut().events.extend(events);
            window.run_steps(steps);
        }
        settle(&mut window);
        assert_eq!(devices(&window).len(), 13, "{name}");
    }

    // Le clavier était à un menu, qu'Échap ferme avant que V ne se relâche.
    let mut window = window(Sample::Siege);
    let place = at(&window, "PC-201");
    click(&mut window, place, none);
    window.event(Event::Copy);
    window.step();
    for pressed in [true, false] {
        window.event(button(PointerButton::Secondary, place, pressed));
        window.step();
    }
    settle(&mut window);
    assert!(egui::Popup::is_any_open(&window.ctx));
    for event in [held(ctrl), key(Key::Escape, true, ctrl), up(ctrl)] {
        window.event(event);
        settle(&mut window);
    }
    assert!(!egui::Popup::is_any_open(&window.ctx));
    assert_eq!(devices(&window).len(), 13, "menu");
}

/// Quand Windows n'a ni texte ni image à donner, un fichier copié par exemple, egui avale l'appui de Ctrl+V : seul le
/// relâchement de V arrive.
#[test]
fn coller_sans_texte_ni_image_dans_windows_colle_la_copie_interne() {
    let held = Event::ModifiersChanged;
    let up = |modifiers| key(Key::V, false, modifiers);
    let text = || Event::Paste("d'ailleurs".to_owned());
    let (ctrl, none) = (Modifiers::COMMAND, Modifiers::NONE);
    let insert = Modifiers::SHIFT;
    for (name, events, copies) in [
        ("rien", vec![held(ctrl), up(ctrl)], 1),
        (
            "rien, Ctrl relâché avant V",
            vec![held(ctrl), held(none), up(none)],
            1,
        ),
        ("rien, deux fois", vec![held(ctrl), up(ctrl), up(ctrl)], 2),
        ("un texte", vec![held(ctrl), text(), up(ctrl)], 1),
        (
            "un texte, Ctrl relâché avant V",
            vec![held(ctrl), text(), held(none), up(none)],
            1,
        ),
        ("un texte, V tenu", vec![held(ctrl), text(), text(), up(ctrl)], 2),
        (
            "un texte, puis rien",
            vec![held(ctrl), text(), up(ctrl), up(ctrl)],
            2,
        ),
        (
            "Maj+Inser avec un texte, puis rien",
            vec![held(insert), text(), held(none), held(ctrl), up(ctrl)],
            2,
        ),
        (
            "Ctrl+Z, puis rien",
            vec![
                held(ctrl),
                key(Key::Z, true, ctrl),
                key(Key::Z, false, ctrl),
                up(ctrl),
            ],
            1,
        ),
    ] {
        for is_field in [false, true] {
            let mut window = window(Sample::Siege);
            let place = at(&window, "PC-201");
            click(&mut window, place, Modifiers::NONE);
            window.event(Event::Copy);
            window.step();
            if is_field {
                seek(&mut window);
            }
            for event in events.clone() {
                window.event(event);
                settle(&mut window);
            }
            let copies = if is_field { 0 } else { copies };
            assert_eq!(devices(&window).len(), 13 + copies, "{name}, champ {is_field}");
        }
    }
}

/// Les noms de tous les équipements, dans l'ordre du document.
pub(crate) fn all_names(window: &Window) -> Vec<String> {
    devices(window).into_iter().map(|(name, ..)| name).collect()
}

#[test]
fn renommer_sur_place_garde_refuse_ou_renonce() {
    let mut window = window(Sample::Siege);
    let start = all_names(&window);
    let is_open = |window: &Window| window.query_by_label("Renommer").is_some();
    let core = at(&window, "SW-Core");
    for _ in 0..2 {
        click(&mut window, core, Modifiers::NONE);
    }
    window.run();
    assert!(is_open(&window));
    // Échap : l'ancien nom, et l'équipement reste choisi.
    letters(&mut window, "Autre");
    window.key_press(Key::Escape);
    window.run();
    assert!(!is_open(&window));
    assert_eq!(
        (all_names(&window), names_chosen(&window)),
        (start.clone(), vec!["SW-Core".to_owned()])
    );
    // Vide : refusé, le champ reste ouvert, et Suppr y reste.
    window.key_press(Key::F2);
    window.run();
    window.key_press(Key::Delete);
    window.run();
    window.key_press(Key::Enter);
    window.run();
    assert!(is_open(&window) && message(&window).contains("Un équipement doit avoir un nom."));
    assert_eq!(focused(&window).as_deref(), Some("Nom de l'équipement"));
    // Un clic ailleurs, vide : l'ancien nom.
    click(&mut window, pos2(60.0, 300.0), Modifiers::NONE);
    settle(&mut window);
    assert!(!is_open(&window) && !window.state().session().can_undo());
    assert_eq!(all_names(&window), start);
    // Le même nom, avec des espaces autour : aucun pas.
    click(&mut window, core, Modifiers::NONE);
    window.key_press(Key::F2);
    window.run();
    letters(&mut window, " SW-Core ");
    window.key_press(Key::Enter);
    settle(&mut window);
    assert!(!window.state().session().can_undo());
    // Un clic ailleurs garde le nom, et fait ce qu'il fait d'habitude.
    window.key_press(Key::F2);
    window.run();
    letters(&mut window, "Coeur");
    let pc = at(&window, "PC-101");
    click(&mut window, pc, Modifiers::NONE);
    settle(&mut window);
    assert_eq!(names_chosen(&window), ["PC-101"]);
    assert!(all_names(&window).contains(&"Coeur".to_owned()) && !is_open(&window));
    assert_eq!(steps(&mut window), 1);
}

/// « Annuler » pendant que l'on renomme, sur le plan (F2) ou dans la petite barre, d'un clic ou par un lecteur d'écran. `text` remplace
/// le nom. Rend les noms qui restent, et si le pas d'avant est encore là.
fn undone(text: &str, in_bar: bool, by_reader: bool) -> (Vec<String>, bool) {
    let mut window = window(Sample::Siege);
    // Le pas d'avant.
    let pc = at(&window, "PC-101");
    click(&mut window, pc, Modifiers::NONE);
    window.key_press(Key::F2);
    window.run();
    letters(&mut window, "Avant");
    window.key_press(Key::Enter);
    settle(&mut window);
    let core = at(&window, "SW-Core");
    click(&mut window, core, Modifiers::NONE);
    settle(&mut window);
    if in_bar {
        window.get_by_label("Nom de l'équipement").focus();
    } else {
        window.key_press(Key::F2);
    }
    window.run();
    window.key_press_modifiers(Modifiers::COMMAND, Key::A);
    window.run();
    window.key_press(Key::Delete);
    window.run();
    if !text.is_empty() {
        letters(&mut window, text);
    }
    window.run();
    assert!(window.ctx.text_edit_focused());
    press_undo(&mut window, by_reader);
    let names = all_names(&window);
    let is_kept = names.contains(&"Avant".to_owned());
    // Plus rien n'est en cours : il défait le pas d'avant.
    press_undo(&mut window, by_reader);
    assert!(
        all_names(&window).contains(&"PC-101".to_owned()),
        "{text:?}, barre : {in_bar}, lecteur : {by_reader}"
    );
    (names, is_kept)
}

fn press_undo(window: &mut Window, by_reader: bool) {
    // Le message « renommé » a aussi le sien : celui de la barre est le plus haut.
    let all = window.query_all_by_role(Role::Button);
    let all = all.filter(|one| one.accesskit_node().label().as_deref() == Some("Annuler"));
    let button = all.min_by(|one, two| one.rect().top().total_cmp(&two.rect().top()));
    assert!(button.is_some());
    let Some(button) = button else { return };
    if by_reader {
        button.click_accesskit();
    } else {
        let place = button.rect().center();
        click(window, place, Modifiers::NONE);
    }
    window.run();
    settle(window);
}

/// Ce qui est tapé n'écrirait rien : « Annuler » l'abandonne, et ne défait pas le pas d'avant. Un vrai nouveau nom s'en va d'un seul clic.
#[test]
fn annuler_un_renommage_ne_defait_que_lui() {
    for in_bar in [false, true] {
        for by_reader in [false, true] {
            for text in ["SW-Core ", "", "Neuf"] {
                let (names, is_kept) = undone(text, in_bar, by_reader);
                let what = format!("{text:?}, barre : {in_bar}, lecteur : {by_reader}");
                assert!(is_kept, "{what}");
                assert!(names.contains(&"SW-Core".to_owned()), "{what} {names:?}");
            }
        }
    }
}

/// Le premier pas d'un schéma aussi : le bouton n'attend pas que le nom soit écrit.
#[test]
fn annuler_un_premier_renommage() {
    for by_reader in [false, true] {
        let mut window = window(Sample::Siege);
        let start = all_names(&window);
        let core = at(&window, "SW-Core");
        click(&mut window, core, Modifiers::NONE);
        window.key_press(Key::F2);
        window.run();
        letters(&mut window, "Neuf");
        press_undo(&mut window, by_reader);
        assert_eq!(all_names(&window), start, "{by_reader}");
        assert!(!window.state().session().can_undo());
    }
}

#[test]
fn tab_passe_d_un_nom_au_suivant() {
    let mut window = window(Sample::Siege);
    let one = at(&window, "PC-101");
    click(&mut window, one, Modifiers::NONE);
    window.key_press(Key::F2);
    window.run();
    letters(&mut window, "Un");
    window.key_press(Key::Tab);
    settle(&mut window);
    let next = names_chosen(&window);
    assert!(next != ["PC-101"] && next != ["Un"], "{next:?}");
    letters(&mut window, "Deux");
    window.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
    settle(&mut window);
    assert_eq!(names_chosen(&window), ["Un"]);
    assert_eq!(focused(&window).as_deref(), Some("Nom de l'équipement"));
    window.key_press(Key::Enter);
    settle(&mut window);
    let names = all_names(&window);
    assert!(names.contains(&"Un".to_owned()) && names.contains(&"Deux".to_owned()));
    assert_eq!(steps(&mut window), 2);
}

#[test]
fn la_petite_barre_renomme_et_se_cache_quand_il_faut() {
    for size in [[470.0, 540.0], [900.0, 700.0], [3440.0, 1440.0]] {
        let mut window = build(builder(Theme::Light, size, 1.0), Sample::Siege);
        let shows = |window: &Window| window.query_by_label("Équipement choisi").is_some();
        let core = at(&window, "SW-Core");
        assert!(!shows(&window));
        click(&mut window, core, Modifiers::NONE);
        settle(&mut window);
        assert!(shows(&window));
        let place = area(&window, "Équipement choisi");
        assert!(!place.contains(core));
        for island in ISLANDS {
            assert!(!place.intersects(area(&window, island)), "{size:?} {island}");
        }
        window.get_by_label("Nom de l'équipement").click();
        window.run();
        letters(&mut window, "Coeur");
        window.key_press(Key::Enter);
        settle(&mut window);
        assert_eq!(names_chosen(&window), ["Coeur"]);
        // Pendant un geste, puis avec deux équipements choisis : elle n'est plus là.
        drag(&mut window, core, core + vec2(40.0, 0.0));
        assert!(!shows(&window));
        window.key_press(Key::Escape);
        window.step();
        release(&mut window, core);
        window.key_press_modifiers(Modifiers::COMMAND, Key::A);
        window.run();
        assert!(!shows(&window));
        assert_eq!(steps(&mut window), 1);
    }
}

#[test]
fn un_schema_vide_dit_par_ou_commencer() {
    let mut window = window(Sample::Empty);
    let said = "Commencez par « Ajouter », en bas : choisissez un équipement, puis cliquez sur le plan. Ou tapez / sur le plan.";
    assert!(window.query_by_label(said).is_some());
    letters(&mut window, "s");
    settle(&mut window);
    assert_eq!(all_names(&window), ["SW 1"]);
    assert!(window.query_by_label(said).is_none());
    window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    settle(&mut window);
    assert!(window.query_by_label(said).is_some());
    // Le texte ne prend pas les clics.
    let place = window.get_by_label(said).rect().center();
    letters(&mut window, "a");
    window.run();
    window.get_by_label(TILE).click();
    window.run();
    click(&mut window, place, Modifiers::NONE);
    settle(&mut window);
    assert_eq!(all_names(&window), ["IMP 1"]);
}

/// Un clic droit sur un câble : rien à copier.
#[test]
fn des_cables_seuls_ne_se_copient_pas() {
    let mut window = window(Sample::Siege);
    let link = window.state().session().document().links()[0].id.clone();
    window.state_mut().session_mut().select_only([link]);
    window.run();
    window.key_press(Key::Menu);
    window.run();
    let lines = window.query_all_by_role(Role::MenuItem);
    let lines: Vec<_> = lines
        .map(|line| line.accesskit_node())
        .map(|line| (line.label().unwrap_or_default(), line.is_disabled()))
        .collect();
    let wanted = [("Propriétés", false), ("Retirer", false)];
    assert_eq!(lines, wanted.map(|(name, is_off)| (name.to_owned(), is_off)));
}

/// La petite barre va du côté où elle cache le moins, et n'en bouge pas toute seule.
#[test]
fn la_petite_barre_cache_le_moins_possible() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        for name in ["SW-Core", "FW-1", "FW-2", "PC-101", "SW-Etage1", "Internet"] {
            let mut window = build(builder(Theme::Light, size, 1.0), Sample::Siege);
            let place = at(&window, name);
            click(&mut window, place, Modifiers::NONE);
            settle(&mut window);
            let bar = area(&window, "Équipement choisi");
            let hidden = |bar: egui::Rect| {
                let point = |pos: egui::Pos2| Point::new(pos.x.into(), pos.y.into());
                let bar = kyf_scene::Rect::from_points(point(bar.min), point(bar.max));
                window.state().session().hidden_by(&bar)
            };
            let own = hidden(bar);
            // Les trois autres côtés, à la même distance : aucun ne ferait mieux.
            let free = egui::Rect::from_min_max(
                pos2(12.0, area(&window, FOOT).bottom() + 12.0),
                pos2(size[0] - 12.0, area(&window, "Outils").top() - 12.0),
            );
            let device = window.state().session().selected().unwrap().id.clone();
            let half = window.state().session().place(&device).unwrap().width() as f32 / 2.0;
            for (x, y) in [(0.0, -1.0), (0.0, 1.0), (1.0, 0.0), (-1.0, 0.0)] {
                let away = vec2(
                    x * (bar.width() / 2.0 + 20.0 + half),
                    y * (bar.height() / 2.0 + 20.0 + half),
                );
                let mut other = egui::Rect::from_center_size(place + away, bar.size());
                if x == 0.0 {
                    let slide =
                        (free.left() - other.left()).max(0.0) + (free.right() - other.right()).min(0.0);
                    other = other.translate(vec2(slide, 0.0));
                }
                if free.contains_rect(other) {
                    assert!(
                        own.0 <= hidden(other).0 + 40.0,
                        "{size:?} {name} {own:?} {other:?}"
                    );
                }
            }
            for pos in [pos2(5.0, 300.0), place, pos2(200.0, 330.0)] {
                window.hover_at(pos);
                window.run_steps(20);
                assert_eq!(area(&window, "Équipement choisi"), bar);
            }
        }
    }
}

/// Les images à regarder.
#[cfg(windows)]
mod images {
    use super::*;
    use std::path::PathBuf;
    use std::sync::PoisonError;

    /// Une place libre : près d'un alignement, et entre les barres même en fenêtre étroite.
    fn free_spot(window: &Window) -> egui::Pos2 {
        if window.ctx.content_rect().width() < 600.0 {
            return at(window, "SW-Core") + vec2(94.0, 2.0);
        }
        let (one, two) = (at(window, "PC-201"), at(window, "Tel-201"));
        one + (two - one) / 2.0 + vec2(3.0, 2.0)
    }

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_ajouter() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        type Act = fn(&mut Window);
        let scenes: [(&str, Sample, Act); 14] = [
            ("01-catalogue", Sample::Siege, |window| {
                letters(window, "a");
            }),
            ("02-catalogue-cherche", Sample::Siege, |window| {
                letters(window, "aswi");
                window.run();
                window.key_press(Key::Tab);
            }),
            ("03-catalogue-rien", Sample::Siege, |window| {
                letters(window, "azzz")
            }),
            ("04-familles", Sample::Siege, |window| {
                letters(window, "a");
                window.run();
                window.get_by_label("Famille : Tous").click();
            }),
            ("05-apercu", Sample::Siege, |window| {
                window.state_mut().session_mut().zoom_reset();
                settle(window);
                letters(window, "aimp");
                window.run();
                window.get_by_label(TILE).click();
                window.run();
                let place = free_spot(window);
                window.hover_at(place);
            }),
            ("06-pose-et-choisi", Sample::Siege, |window| {
                letters(window, "aimp");
                window.run();
                window.get_by_label(TILE).click();
                window.run();
                let place = free_spot(window);
                click(window, place, Modifiers::NONE);
                window.event(Event::PointerGone);
            }),
            ("07-ligne", Sample::Siege, |window| {
                window.hover_at(pos2(120.0, 200.0));
                window.step();
                letters(window, "/sw");
            }),
            ("08-ligne-en-bas-a-droite", Sample::Siege, |window| {
                let size = window.ctx.content_rect().size();
                window.hover_at(pos2(size.x - 6.0, size.y - 6.0));
                window.step();
                letters(window, "/");
            }),
            ("09-renommer", Sample::Siege, |window| {
                let core = at(window, "SW-Core");
                click(window, core, Modifiers::NONE);
                window.key_press(Key::F2);
            }),
            ("10-renommer-refus", Sample::Siege, |window| {
                let core = at(window, "SW-Core");
                click(window, core, Modifiers::NONE);
                window.key_press(Key::F2);
                window.run();
                window.key_press(Key::Backspace);
                window.run();
                window.key_press(Key::Enter);
            }),
            ("11-copies-collees", Sample::Siege, |window| {
                for name in ["SW-Etage2", "PC-201", "Tel-201"] {
                    let place = at(window, name);
                    click(window, place, Modifiers::COMMAND);
                }
                window.event(Event::Copy);
                window.step();
                for _ in 0..2 {
                    window.event(Event::Paste("rien".to_owned()));
                    window.step();
                }
                window.event(Event::PointerGone);
            }),
            ("12-choisi-petite-barre", Sample::Siege, |window| {
                let core = at(window, "SW-Core");
                click(window, core, Modifiers::NONE);
                window.event(Event::PointerGone);
            }),
            ("13-vide", Sample::Empty, |_| {}),
            ("14-vide-puis-trois", Sample::Empty, |window| {
                letters(window, "aswi");
                window.run();
                window.key_press(Key::Tab);
                window.run();
                for _ in 0..3 {
                    window.key_press_modifiers(Modifiers::SHIFT, Key::Enter);
                    window.run();
                }
            }),
        ];
        let only = std::env::var("KYFTOPO_SCENE").unwrap_or_default();
        for (theme, tone) in [
            (Theme::Light, "clair"),
            (Theme::Dark, "fonce"),
            (Theme::Dark, "contraste"),
        ] {
            for size in [[470.0, 540.0], [1280.0, 800.0], [3440.0, 1440.0]] {
                for (name, sample, act) in scenes {
                    // Le contraste élevé et l'ultra-large, sur quelques scènes seulement.
                    let is_rare = tone == "contraste" || size[0] > 3000.0;
                    let is_chosen = ["01", "05", "06", "07", "10", "13"].contains(&&name[..2]);
                    if is_rare && !is_chosen || !name.contains(&*only) {
                        continue;
                    }
                    let mut window = build(builder(theme, size, 1.0).wgpu(), sample);
                    if tone == "contraste" {
                        theme::set_contrast(&window.ctx, true);
                    }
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
