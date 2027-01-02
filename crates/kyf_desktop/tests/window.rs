//! Essais de l'application entière, sans fenêtre ni carte graphique : événements en entrée, formes en sortie.

use eframe::egui::accesskit::Role;
use eframe::egui::{
    self, Event, Key, Modifiers, MouseWheelUnit, PointerButton, Shape, Theme, TouchPhase, pos2, vec2,
};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::{Harness, HarnessBuilder};
use kyf_app::Texts;
use kyf_app::model::ObjectId;
use kyf_app::session::Session;
use kyf_desktop::app::{App, Sample};
use kyf_desktop::theme;
use kyf_scene::font::Face;
use kyf_scene::label::{Align, NAME_SIZE, TEXT_SIZE, text_size};
use kyf_scene::path::{Pen, Step};
use kyf_scene::{Point, Rect, View};
use skrifa::instance::{LocationRef, Size};
use skrifa::{FontRef, MetadataProvider};
use std::time::{Duration, Instant};

#[path = "window/add.rs"]
mod add;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/addressing.rs"]
mod addressing;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/areas.rs"]
mod areas;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/arrange.rs"]
mod arrange;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/attach.rs"]
mod attach;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/blanks.rs"]
mod blanks;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/cable.rs"]
mod cable;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/display.rs"]
mod display;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/drawer.rs"]
mod drawer;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/files.rs"]
mod files;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/follow.rs"]
mod follow;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/foot.rs"]
mod foot;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/general.rs"]
mod general;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/heading.rs"]
mod heading;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/ignoring.rs"]
mod ignoring;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/inventory.rs"]
mod inventory;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/legend.rs"]
mod legend;
#[path = "window/link.rs"]
mod link;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/locked.rs"]
mod locked;
#[path = "window/modify.rs"]
mod modify;
#[path = "window/names.rs"]
mod names;
#[path = "window/natural.rs"]
mod natural;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/neighbours.rs"]
mod neighbours;
#[path = "window/network.rs"]
mod network;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/notes.rs"]
mod notes;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/page_list.rs"]
mod page_list;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/pages.rs"]
mod pages;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/port_addresses.rs"]
mod port_addresses;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/port_keys.rs"]
mod port_keys;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/port_list.rs"]
mod port_list;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/port_open.rs"]
mod port_open;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/ports.rs"]
mod ports;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/properties.rs"]
mod properties;
#[path = "window/reach.rs"]
mod reach;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/refusals.rs"]
mod refusals;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/relating.rs"]
mod relating;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/relations.rs"]
mod relations;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/review.rs"]
mod review;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/settled.rs"]
mod settled;
#[path = "window/spoken.rs"]
mod spoken;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/stays.rs"]
mod stays;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/subnets.rs"]
mod subnets;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/swap.rs"]
mod swap;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/tidying.rs"]
mod tidying;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/under_mouse.rs"]
mod under_mouse;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/vlan_filter.rs"]
mod vlan_filter;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/vlans.rs"]
mod vlans;
#[allow(
    clippy::unwrap_used,
    reason = "un module d'essai : ses fonctions d'aide aussi"
)]
#[path = "window/voice.rs"]
mod voice;

type Window = Harness<'static, App>;

fn builder(theme: Theme, size: [f32; 2], density: f32) -> HarnessBuilder<App> {
    Harness::builder()
        .with_size(size)
        .with_pixels_per_point(density)
        .with_theme(theme)
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(200)
        .with_render_cursor(false)
        .with_context_setup(|ctx| {
            theme::install(ctx);
            spoken::listen(ctx);
        })
}

fn build(builder: HarnessBuilder<App>, sample: Sample) -> Window {
    open(builder, App::with(sample, "Carte d'essai".to_owned()))
}

/// La même chose, avec un schéma qui n'est pas dans le menu.
fn open(builder: HarnessBuilder<App>, app: App) -> Window {
    let mut window = mount(builder, app);
    window.run();
    window
}

/// Ses premières images seulement, autant que cette fenêtre en permet. Le tiroir des propriétés y est déjà fermé, comme par sa croix : un
/// clic ne l'ouvre pas.
fn mount(builder: HarnessBuilder<App>, mut app: App) -> Window {
    app.refuse_properties();
    fresh(builder, app)
}

/// La même chose, telle qu'au premier lancement.
fn fresh(builder: HarnessBuilder<App>, app: App) -> Window {
    builder.build_ui_state(
        |ui, app| {
            // Comme dans la vraie fenêtre : sans marge, sur la couleur dont elle s'efface.
            let all = ui.ctx().content_rect();
            ui.set_clip_rect(all);
            ui.painter().rect_filled(all, 0, theme::background(ui.ctx()));
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(all));
            app.turn(ui.ctx());
            app.show(&mut ui, Some(0.004));
        },
        app,
    )
}

/// Laisse passer le délai du rendu exact, puis attend le repos et le plan calculé sur l'autre fil.
fn settle(window: &mut Window) {
    window.run_steps(12);
    window.run();
    let start = Instant::now();
    let mut frames = 0;
    while !window.state().is_settled() {
        assert!(start.elapsed() < Duration::from_secs(60), "le plan n'arrive pas");
        // Chaque image avance l'horloge de la fenêtre : trop d'images, et un message s'efface avant d'être lu.
        std::thread::sleep(Duration::from_millis(if frames < 60 { 1 } else { 50 }));
        frames += 1;
        window.step();
    }
    window.run();
}

/// Les îlots, là où ils sont.
const ISLANDS: [&str; 3] = [TITLE_BAR, FOOT, "Outils"];
/// L'en-tête et le pied.
const TITLE_BAR: &str = "En-tête";
const FOOT: &str = "Pied de page";

/// Les îlots, et la petite barre de l'équipement choisi si elle est là : tout ce qui n'est pas le plan.
fn bars(window: &Window) -> Vec<egui::Rect> {
    let small = window.query_by_label("Équipement choisi");
    let small = small.map(|_| "Équipement choisi");
    ISLANDS
        .into_iter()
        .chain(["Recherche"])
        .chain(small)
        .filter(|name| is_shown(window, name))
        .map(|name| area(window, name))
        .collect()
}

fn area(window: &Window, name: &str) -> egui::Rect {
    let id = egui::Id::unique(name);
    let place = window.ctx.memory(|memory| memory.area_rect(id));
    place.unwrap_or(egui::Rect::NOTHING)
}

/// Vrai si ce panneau se voit : egui se souvient aussi de la place de ceux qui sont partis.
fn is_shown(window: &Window, name: &str) -> bool {
    let id = egui::Id::unique(name);
    let shown = window.ctx.memory(|memory| memory.areas().visible_layer_ids());
    shown.iter().any(|layer| layer.id == id)
}

/// Un bouton de la souris qui s'enfonce ou se relâche.
fn button(button: PointerButton, pos: egui::Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

/// Ouvre la recherche au clavier : son champ le prend.
#[track_caller]
fn seek(window: &mut Window) {
    window.key_press_modifiers(Modifiers::COMMAND, Key::F);
    window.run();
    let mut fields = window.query_all_by_role_and_label(Role::TextInput, SEARCH);
    assert!(fields.any(|field| field.accesskit_node().is_focused()));
}

/// Le nom de la recherche, champ ou loupe, puis de celle du catalogue.
const SEARCH: &str = "Chercher un équipement";
const CATALOG_SEARCH: &str = "Chercher un équipement à ajouter";

/// Ce bouton de l'en-tête, ou sa ligne dans le menu de kyfTopo s'il n'y a pas la place : le menu s'ouvre alors. Rend son nom.
#[track_caller]
fn in_header(window: &mut Window, button: &'static str, line: &'static str) -> &'static str {
    window.run();
    if window.query_by_role_and_label(Role::Button, button).is_some() {
        return button;
    }
    window
        .get_by_role_and_label(Role::Button, "Menu de kyfTopo")
        .click();
    window.run();
    line
}

/// Ouvre ce modèle dans un onglet de plus, depuis un schéma vide.
#[track_caller]
fn start_model(window: &mut Window, sample: Sample) {
    window.key_press_modifiers(Modifiers::COMMAND, Key::N);
    window.run();
    let card = format!("Partir du modèle « {} »", sample.name());
    window.get_by_label(&card).click();
    window.run();
}

/// Ce que dit « Revue », dans l'en-tête ou le menu : son nom, et le nombre de points s'il est su. `None` : ce rôle ne le dit pas.
fn review_name(window: &Window, role: Role) -> Option<String> {
    let all = window.query_all_by_role(role);
    let mut all = all.filter_map(|node| node.accesskit_node().label());
    all.find(|name| name == "Revue" || name.starts_with("Revue, "))
}

/// Attend que le nombre de la Revue soit su : il se compte une seconde après le dernier changement, et réveille la fenêtre.
fn rest(window: &mut Window) {
    let start = Instant::now();
    while !window
        .state()
        .review()
        .points()
        .is_some_and(|points| points.is_sure)
    {
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "le nombre n'arrive pas"
        );
        std::thread::sleep(Duration::from_millis(1));
        window.step();
    }
    window.run();
}

fn window(sample: Sample) -> Window {
    build(builder(Theme::Light, [900.0, 700.0], 1.0), sample)
}

fn wheel(window: &Window, unit: MouseWheelUnit, x: f32, y: f32) {
    window.event(Event::MouseWheel {
        unit,
        delta: vec2(x, y),
        phase: TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    });
}

/// Les essais vont sans animations ; ceux-là les veulent, comme dans la vraie fenêtre.
fn animate(window: &mut Window) {
    window.ctx.all_styles_mut(|style| style.animation_time = 0.1);
}

/// Un texte frappé, tel que Windows l'envoie après la touche.
fn typed(window: &Window, text: &str) {
    window.event(Event::Text(text.to_owned()));
}

/// Rouvre le schéma avec une adresse inventée par équipement.
fn address(window: &mut Window) {
    let session = window.state_mut().session_mut();
    let (view, document) = (session.view(), session.document().clone());
    let addresses = (0..document.devices().len())
        .map(|rank| Some(format!("10.{}.99.{}/24", rank / 250, rank % 250 + 1).into()))
        .collect();
    *session = Session::with_texts(
        document,
        &Texts {
            addresses,
            cables: true,
            ..Texts::default()
        },
    );
    session.set_view(view);
    window.run();
}

/// Les noms écrits sur le plan : le texte, sa taille, son coin et sa largeur.
fn names(window: &Window) -> Vec<(String, f32, egui::Pos2, f32)> {
    let bars = bars(window);
    window
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            Shape::Text(text) if bars.iter().any(|bar| bar.contains(text.pos)) => None,
            Shape::Text(text) => {
                let font = &text.galley.job.sections.first()?.format.font_id;
                (font.family == theme::strong(1.0).family).then(|| {
                    let galley = &text.galley;
                    (galley.text().to_owned(), font.size, text.pos, galley.size().x)
                })
            }
            _ => None,
        })
        .collect()
}

#[test]
fn la_molette_zoome_autour_du_pointeur() {
    let mut window = window(Sample::Siege);
    window.hover_at(pos2(300.0, 420.0));
    window.run();
    let before = window.state().session().view();
    let fixed = before.to_plan(Point::new(300.0, 420.0));
    wheel(&window, MouseWheelUnit::Line, 0.0, 3.0);
    window.run();
    let after = window.state().session().view();
    assert!(after.zoom > before.zoom * 1.3);
    let now = after.to_plan(Point::new(300.0, 420.0));
    assert!((now.x - fixed.x).abs() < 1e-6 && (now.y - fixed.y).abs() < 1e-6);
}

#[test]
fn le_pave_tactile_deplace_et_pince() {
    let mut window = window(Sample::Siege);
    window.hover_at(pos2(300.0, 420.0));
    window.run();
    let before = window.state().session().view();
    wheel(&window, MouseWheelUnit::Point, 30.0, -50.0);
    window.run();
    let after = window.state().session().view();
    assert_eq!(after.zoom, before.zoom);
    assert!(after.origin.x < before.origin.x && after.origin.y > before.origin.y);
    window.event(Event::Zoom(1.5));
    window.run();
    assert!((window.state().session().view().zoom / before.zoom - 1.5).abs() < 0.01);
}

#[test]
fn le_milieu_la_main_et_espace_deplacent_le_plan() {
    for (own, key) in [
        (PointerButton::Middle, None),
        (PointerButton::Primary, Some(Key::H)),
        (PointerButton::Primary, Some(Key::Space)),
    ] {
        let mut window = window(Sample::Siege);
        match key {
            // Une lettre arrive par son texte.
            Some(Key::H) => typed(&window, "h"),
            Some(key) => window.key_down(key),
            None => {}
        }
        window.step();
        let press = |pos, pressed| button(own, pos, pressed);
        let before = window.state().session().view();
        window.event(Event::PointerMoved(pos2(200.0, 300.0)));
        window.event(press(pos2(200.0, 300.0), true));
        window.step();
        window.event(Event::PointerMoved(pos2(240.0, 330.0)));
        window.step();
        window.event(press(pos2(240.0, 330.0), false));
        window.run();
        let after = window.state().session().view();
        let moved = (before.origin.x - after.origin.x) * after.zoom;
        assert!((moved - 40.0).abs() < 1.0, "{own:?} {key:?} : {moved}");
        assert!(window.state().session().selection().is_empty());
    }
}

#[test]
fn le_clavier_regle_le_zoom_meme_en_azerty() {
    let mut window = window(Sample::Generated(500));
    let fitted = window.state().session().view().zoom;
    typed(&window, "+");
    window.run();
    assert!(window.state().session().view().zoom > fitted);
    typed(&window, "-");
    typed(&window, "-");
    window.run();
    assert!(window.state().session().view().zoom < fitted);

    // En AZERTY, la touche « 0 » porte « à » et la touche « 1 » porte « & » : egui ne donne que leur place.
    let place = |key| Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    };
    window.event_modifiers(place(Key::Num0), Modifiers::COMMAND);
    window.run();
    assert_eq!(window.state().session().view().zoom, 1.0);
    window.event_modifiers(place(Key::Num1), Modifiers::COMMAND);
    window.run();
    assert!((window.state().session().view().zoom - fitted).abs() < 1e-9);
}

#[test]
fn les_accents_arrivent_justes_dans_le_champ() {
    let mut window = window(Sample::Siege);
    seek(&mut window);
    let letters = "éèêïÊçà@€";
    for letter in letters.chars() {
        typed(&window, &letter.to_string());
        window.step();
    }
    assert_eq!(window.state().searched(), letters);
    // Un signe écrit dans le champ ne touche pas au plan.
    let zoom = window.state().session().view().zoom;
    typed(&window, "+");
    window.step();
    assert_eq!(window.state().session().view().zoom, zoom);
}

#[test]
fn chercher_puis_entree_centre_et_annonce_l_equipement() {
    let mut window = window(Sample::Siege);
    assert!(window.query_by_label("Aucun équipement choisi").is_some());
    seek(&mut window);
    typed(&window, "ETAGE");
    window.run();
    let lines = window.query_all_by_role(Role::ListBoxOption);
    let is_wanted = |label: String| label.starts_with("SW-Etage2");
    let lines = lines.filter(|line| line.accesskit_node().label().is_some_and(is_wanted));
    assert_eq!(lines.count(), 1);
    window.key_press(Key::ArrowDown);
    window.key_press(Key::Enter);
    window.run();
    let session = window.state().session();
    let chosen = session.selected().unwrap().clone();
    let place = session
        .view()
        .to_screen(Point::new(chosen.position.x, chosen.position.y));
    assert!((place.x - 450.0).abs() < 1e-6 && (place.y - 350.0).abs() < 1e-6);
    assert_eq!(window.state().searched(), "");
    let label = format!("Équipement choisi : {}", chosen.name);
    let node = window.get_by_label(&label);
    assert_eq!(node.accesskit_node().live(), egui::accesskit::Live::Polite);
}

#[test]
fn echap_ferme_la_recherche_puis_deselectionne() {
    let mut window = window(Sample::Siege);
    let id = window.state().session().document().devices()[0].id.clone();
    window.state_mut().session_mut().select(Some(id));
    seek(&mut window);
    typed(&window, "sw");
    window.run();
    window.key_press(Key::Escape);
    window.run();
    assert_eq!(window.state().searched(), "");
    assert!(window.state().session().selected().is_some());
    window.key_press(Key::Escape);
    window.run();
    assert!(window.state().session().selected().is_none());
}

#[test]
fn chaque_bouton_et_chaque_equipement_a_un_nom() {
    let mut window = window(Sample::Generated(2000));
    window.key_press(Key::F12);
    window.run();
    let nodes: Vec<_> = window.root().children_recursive().collect();
    // Un nœud par équipement à l'écran, et ceux de la fenêtre : l'en-tête, les outils, le pied et les mesures.
    assert!((2000..2110).contains(&nodes.len()), "{} nœuds", nodes.len());
    for node in &nodes {
        let node = node.accesskit_node();
        if matches!(
            node.role(),
            egui::accesskit::Role::Button | egui::accesskit::Role::TextInput
        ) {
            assert!(node.label().is_some_and(|label| !label.is_empty()));
        }
    }
    for name in [
        "Tout voir",
        "Menu de kyfTopo",
        "Lancer l'essai",
        "Copier les mesures",
    ] {
        assert!(window.query_by_label(name).is_some(), "{name}");
    }
}

#[test]
fn rien_ne_se_redessine_au_repos() {
    for sample in [Sample::Siege, Sample::Generated(500)] {
        let mut window = window(sample);
        rest(&mut window);
        for closer in [true, true, false] {
            window.state_mut().session_mut().zoom_step(closer);
            settle(&mut window);
        }
        let delay = window.output().viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        assert_eq!(delay, Duration::MAX);
    }
}

#[test]
fn chaque_nom_a_la_largeur_de_la_police() {
    // La référence : le même texte mis en page à 1 000 pixels, où l'arrondi ne compte plus, puis ramené à la taille.
    const BIG: f32 = 1000.0;
    let bytes = include_bytes!("../../../assets/fonts/AtkinsonHyperlegibleNext-SemiBold.ttf");
    let font = FontRef::new(bytes).unwrap();
    let metrics = font.glyph_metrics(Size::new(BIG), LocationRef::default());
    let reference = |window: &Window, text: &str| {
        window.ctx.fonts_mut(|fonts| {
            fonts
                .layout_no_wrap(text.to_owned(), theme::strong(BIG), egui::Color32::WHITE)
                .size()
                .x
        })
    };
    for density in [1.0, 1.25, 1.5, 2.0] {
        for zoom in [0.37, 1.0, 2.5] {
            let mut window = build(builder(Theme::Light, [2560.0, 1440.0], density), Sample::Siege);
            // La référence elle-même, contre les chasses lues dans le fichier : « PC-101 » n'a pas de crénage.
            let read: f32 = "PC-101"
                .chars()
                .map(|letter| {
                    let glyph = font.charmap().map(letter).unwrap();
                    metrics.advance_width(glyph).unwrap()
                })
                .sum();
            assert!((reference(&window, "PC-101") - read).abs() < 2.0);

            let middle = window.state().session().scene().bounds().unwrap().center();
            window.state_mut().session_mut().set_view(View {
                zoom,
                origin: Point::new(middle.x - 1280.0 / zoom, middle.y - 720.0 / zoom),
            });
            settle(&mut window);
            let found = names(&window);
            assert!(found.len() >= 5);
            let mut worst = 0.0_f32;
            for (text, size, corner, width) in &found {
                // Les VLAN sont dans la même police, plus petits.
                let sizes = [NAME_SIZE, TEXT_SIZE].map(|size| text_size(size, zoom));
                assert!(
                    sizes
                        .iter()
                        .any(|wanted| (f64::from(*size) - wanted).abs() < 1e-4)
                );
                // Le coin tombe sur un pixel : aucun flou ne vient de la place du texte.
                for edge in [corner.x * density, corner.y * density] {
                    assert!((edge - edge.round()).abs() < 1e-2, "{text} : {edge}");
                }
                let expected = reference(&window, text) * size / BIG;
                worst = worst.max((width - expected).abs() * density);
            }
            println!(
                "échelle {density}, zoom {zoom} : {} noms, écart {worst:.2} px",
                found.len()
            );
            assert!(worst <= 1.0, "échelle {density}, zoom {zoom} : {worst}");
        }
    }
}

#[test]
fn a_l_arret_chaque_dessin_est_pose_pixel_pour_pixel() {
    for density in [1.0, 1.25, 1.5] {
        for zoom in [0.37, 1.0, 2.5] {
            let mut window = build(builder(Theme::Dark, [900.0, 700.0], density), Sample::Siege);
            let session = window.state_mut().session_mut();
            session.zoom_to(zoom, Point::new(450.0, 350.0));
            settle(&mut window);
            let mut count = 0;
            for clipped in &window.output().shapes {
                let Shape::Mesh(mesh) = &clipped.shape else {
                    continue;
                };
                if mesh.texture_id == egui::TextureId::default() {
                    continue;
                }
                let manager = window.ctx.tex_manager();
                let sheet = manager.read().meta(mesh.texture_id).unwrap().resolution;
                let sheet = vec2(sheet[0] as f32, sheet[1] as f32);
                for quad in mesh.vertices.chunks(4) {
                    let shown = (quad[3].pos - quad[0].pos) * density;
                    let stored = (quad[3].uv - quad[0].uv) * sheet;
                    assert!((shown - stored).length() < 0.01, "{shown:?} pour {stored:?}");
                    let corner = quad[0].pos.to_vec2() * density;
                    assert!((corner - corner.round()).length() < 0.01);
                    count += 1;
                }
            }
            assert!(count > 0);
        }
    }
}

#[test]
fn l_essai_va_au_bout_et_rend_la_vue() {
    let mut window = window(Sample::Generated(50));
    let before = window.state().session().view();
    window.key_press(Key::F12);
    window.run();
    window.get_by_label("Lancer l'essai").click();
    window.run_steps(60);
    assert_ne!(window.state().session().view(), before);
    window.run_steps(560);
    assert_eq!(window.state().session().view(), before);
    let verdict = "Essai tenu : le plan suit à 60 images par seconde";
    assert!(window.query_by_label(verdict).is_some());
    window.get_by_label("Copier les mesures").click();
    window.step();
    let commands = &window.output().platform_output.commands;
    let copied = commands.iter().find_map(|command| match command {
        egui::OutputCommand::CopyText(text) => Some(text),
        _ => None,
    });
    assert!(copied.is_some_and(|text| text.contains("Carte d'essai") && text.contains(verdict)));
}

#[test]
fn deux_doigts_deplacent_aussi_quand_windows_compte_en_crans() {
    let mut window = window(Sample::Siege);
    window.hover_at(pos2(300.0, 420.0));
    window.run();
    let before = window.state().session().view();
    // Un geste de pavé : des fractions de cran, dont une tombe juste sur un cran entier.
    for y in [-0.05, -0.4, -1.0, -0.3] {
        wheel(&window, MouseWheelUnit::Line, 0.0, y);
        window.run_steps(3);
    }
    wheel(&window, MouseWheelUnit::Line, 0.25, 0.0);
    window.run();
    let after = window.state().session().view();
    assert_eq!(after.zoom, before.zoom);
    assert!(after.origin.x < before.origin.x && after.origin.y > before.origin.y);

    // Le geste fini, la molette d'une souris zoome de nouveau.
    window.run_steps(60);
    wheel(&window, MouseWheelUnit::Line, 0.0, 1.0);
    window.run();
    assert!(window.state().session().view().zoom > before.zoom * 1.1);
}

#[test]
fn pincer_le_pave_zoome() {
    let mut window = window(Sample::Siege);
    window.hover_at(pos2(300.0, 420.0));
    window.run();
    let before = window.state().session().view();
    // Windows rend le pincement comme Ctrl et la molette.
    let pinch = Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        delta: vec2(0.0, 0.4),
        phase: TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: Modifiers::COMMAND,
    };
    window.event_modifiers(pinch, Modifiers::COMMAND);
    window.run();
    assert!(window.state().session().view().zoom > before.zoom);
}

/// Les carrés de couleur posés sur le plan, sans le quadrillage.
fn squares(window: &Window) -> Vec<egui::Rect> {
    window
        .output()
        .shapes
        .iter()
        .skip_while(|clipped| !matches!(clipped.shape, Shape::Mesh(_)))
        .skip(1)
        .filter_map(|clipped| match &clipped.shape {
            Shape::Mesh(mesh) if mesh.texture_id == egui::TextureId::default() => Some(mesh),
            _ => None,
        })
        .flat_map(|mesh| mesh.vertices.chunks(4))
        .map(|quad| egui::Rect::from_two_pos(quad[0].pos, quad[3].pos))
        .collect()
}

#[test]
fn tout_voir_montre_les_2000_equipements_entre_les_barres() {
    for (size, density) in [
        ([470.0, 540.0], 1.0),
        ([1280.0, 800.0], 1.0),
        ([470.0, 540.0], 1.5),
    ] {
        let window = build(builder(Theme::Light, size, density), Sample::Generated(2000));
        let squares = squares(&window);
        assert_eq!(squares.len(), 2000);
        let (header, tools) = (area(&window, TITLE_BAR), area(&window, "Outils"));
        let between = egui::Rect::from_min_max(
            pos2(12.0, header.bottom() + 12.0),
            pos2(size[0] - 12.0, tools.top()),
        );
        for square in squares {
            assert!(between.contains_rect(square), "{square:?} hors de {between:?}");
            assert!(square.width() * density >= 1.99, "{square:?}");
        }
    }
}

#[test]
fn la_recherche_se_dit_au_lecteur_d_ecran() {
    let mut window = window(Sample::Siege);
    seek(&mut window);
    typed(&window, "sw");
    window.run();
    let found = window.state().session().search("sw", usize::MAX);
    // Le nom, puis l'adresse à droite.
    let line = |device: &kyf_app::model::Device| match device.shown_address() {
        Some(address) => format!("{}, {address}", device.name),
        None => device.name.clone(),
    };
    let names: Vec<_> = found.iter().map(|found| line(found.device)).collect();
    assert!(names.len() > 1 && names.len() <= 8);
    let said = format!("{} équipements, {}", names.len(), names[0]);
    let status = window.get_by_label(&said);
    assert_eq!(status.accesskit_node().live(), egui::accesskit::Live::Polite);

    for name in &names[..2] {
        let row = window.get_by_role_and_label(egui::accesskit::Role::ListBoxOption, name);
        assert_eq!(row.accesskit_node().is_selected(), Some(true));
        let node = window.get_by_role_and_label(Role::TextInput, SEARCH);
        let active = node.accesskit_node().data().active_descendant();
        assert_eq!(active, Some(row.accesskit_node().locate().0));
        window.key_press(Key::ArrowDown);
        window.run();
    }

    typed(&window, "zzz");
    window.run();
    let nobody = window.get_all_by_label("Aucun équipement trouvé");
    assert!(
        nobody
            .into_iter()
            .any(|node| node.accesskit_node().live() == egui::accesskit::Live::Polite)
    );
    let node = window.get_by_role_and_label(Role::TextInput, SEARCH);
    assert_eq!(node.accesskit_node().data().active_descendant(), None);
}

#[test]
fn un_bouton_qui_a_le_focus_ne_prend_pas_les_signes() {
    let mut window = window(Sample::Siege);
    window.get_by_label("Tout voir").focus();
    window.run();
    let before = window.state().session().view().zoom;
    typed(&window, "+");
    window.run();
    assert!(window.state().session().view().zoom > before);
}

#[test]
fn ctrl_et_un_signe_zooment_le_plan_pas_l_interface() {
    let mut window = window(Sample::Siege);
    let key = |key| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    };
    // « = » : la touche du signe + sur un clavier français, sans Maj.
    for (more, factor) in [(Key::Plus, 1.0), (Key::Equals, 1.0), (Key::Minus, -1.0)] {
        let before = window.state().session().view().zoom;
        window.event_modifiers(key(more), Modifiers::COMMAND);
        window.run();
        let after = window.state().session().view().zoom;
        assert!(
            (after - before) * factor > 0.0,
            "{more:?} : {before} puis {after}"
        );
        assert_eq!(window.ctx.zoom_factor(), 1.0);
    }
}

#[test]
fn mille_types_inconnus_n_arretent_pas_l_application() {
    use kyf_app::model::{Device, Document, ObjectId, Position};
    let devices = (0..1000)
        .map(|rank| {
            let position = Position {
                x: f64::from(rank % 40) * 100.0,
                y: f64::from(rank / 40) * 100.0,
            };
            let id = ObjectId::new(format!("d{rank}"));
            Device::new(id, format!("inconnu-{rank}"), "", position)
        })
        .collect();
    let document = Document::new("Types inconnus", devices, Vec::new()).unwrap();
    let mut window = builder(Theme::Light, [900.0, 700.0], 1.0)
        .build_ui_state(|ui, app| app.show(ui, None), App::open(document, String::new()));
    for zoom in [0.3, 1.0, 2.5, 4.0] {
        window.state_mut().session_mut().set_view(View {
            zoom,
            origin: Point::default(),
        });
        settle(&mut window);
    }
    assert!(window.state().painted() > 0);
}

#[test]
fn chaque_etiquette_a_l_ecran_est_celle_de_la_scene() {
    // `View::label` décide aussi du SVG : l'écran et le fichier disent donc la même chose au même endroit.
    for (density, zoom) in [(1.0, 0.37), (1.25, 0.6), (1.25, 1.0), (1.5, 2.5)] {
        let mut window = build(builder(Theme::Light, [900.0, 700.0], density), Sample::Siege);
        address(&mut window);
        look_at(&mut window, "SW-Core", zoom);
        window.state_mut().session_mut().select(None);
        settle(&mut window);
        let session = window.state().session();
        let view = session.view();
        let shapes: Vec<&Shape> = window
            .output()
            .shapes
            .iter()
            .map(|clipped| &clipped.shape)
            .collect();
        // Un pixel d'écran d'écart au plus : tout se cale sur la grille.
        let close = |a: f32, b: f64| (f64::from(a) - b).abs() * f64::from(density) <= 1.01;
        let screen = Rect::from_points(Point::default(), Point::new(900.0, 700.0));
        let (mut count, mut mono) = (0, 0);
        for item in &session.scene().items {
            let kyf_scene::Shape::Label(label) = &item.shape else {
                continue;
            };
            let Some(placed) = view.label(label) else {
                continue;
            };
            if !placed.place.intersects(&screen) {
                continue;
            }
            // Le fond, puis une ligne après l'autre, sans rien entre eux.
            let place = &placed.place;
            let back = shapes.iter().position(|shape| {
                matches!(shape, Shape::Rect(back) if close(back.rect.left(), place.min.x)
                    && close(back.rect.top(), place.min.y)
                    && close(back.rect.right(), place.max.x)
                    && close(back.rect.bottom(), place.max.y))
            });
            let back = back.unwrap_or_else(|| panic!("{} à {zoom} n'a pas de fond", item.object));
            for (rank, (line, written)) in placed.lines(label).enumerate() {
                let Shape::Text(text) = shapes[back + 1 + rank] else {
                    panic!("{} à {zoom} : il manque une ligne", item.object);
                };
                let font = &text.galley.job.sections[0].format.font_id;
                assert_eq!(text.galley.text(), line.text());
                assert_eq!(font.family, theme::written(line.face(), 1.0).family);
                assert!((f64::from(font.size) - written.size).abs() < 1e-4);
                let row = &text.galley.rows[0];
                assert!(close(text.pos.y + row.pos.y + row.glyphs[0].pos.y, written.at.y));
                let width = text.galley.size().x;
                let start = match written.align {
                    Align::Start => text.pos.x,
                    Align::Middle => text.pos.x + width / 2.0,
                    Align::End => text.pos.x + width,
                };
                assert!(
                    close(start, written.at.x),
                    "{} : {start} pour {}",
                    line.text(),
                    written.at.x
                );
                // Le texte ne sort pas de son fond.
                let slack = 1.01 / f64::from(density);
                assert!(f64::from(text.pos.x) >= place.min.x - slack);
                assert!(f64::from(text.pos.x + width) <= place.max.x + slack);
                mono += usize::from(line.face() == Face::Mono);
            }
            count += 1;
        }
        assert!(count > 3, "échelle {density}, zoom {zoom}");
        assert_eq!(mono > 0, zoom >= 0.55, "échelle {density}, zoom {zoom}");
    }
}

/// Une étiquette lue dans l'image ou à l'écran : son fond, puis ses lignes (texte, hauteur d'écriture, taille).
type Block = (egui::Rect, Vec<(String, f32, f32)>);

/// Les étiquettes d'un fichier SVG : des rectangles, et les textes qui les suivent.
fn blocks_of_svg(svg: &str) -> Vec<Block> {
    let value = |line: &str, name: &str| -> Option<f32> {
        let start = line.find(&format!(" {name}=\""))? + name.len() + 3;
        line[start..].split('"').next()?.parse().ok()
    };
    let mut found: Vec<Block> = Vec::new();
    let mut last: Option<egui::Rect> = None;
    for line in svg.lines() {
        if line.starts_with("<rect") {
            let read = |name| value(line, name).unwrap_or(0.0);
            let corner = pos2(read("x"), read("y"));
            let place = egui::Rect::from_min_size(corner, vec2(read("width"), read("height")));
            // Le trait du bord est à cheval sur le sien.
            last = Some(place.expand(value(line, "stroke-width").unwrap_or(0.0) / 2.0));
        } else if line.starts_with("<text") {
            if let Some(place) = last.take() {
                found.push((place, Vec::new()));
            }
            let text = line
                .split_once('>')
                .map_or("", |(_, text)| text.trim_end_matches("</text>"));
            let read = |name| value(line, name).unwrap_or(f32::NAN);
            let one = (text.to_owned(), read("y"), read("font-size"));
            if let Some(block) = found.last_mut() {
                block.1.push(one);
            }
        }
    }
    found
}

/// Les étiquettes peintes : un rectangle, et les textes qui le suivent.
fn blocks_on_screen(window: &Window, count: usize) -> Vec<Block> {
    let mut found: Vec<Block> = Vec::new();
    let mut last = None;
    for clipped in &window.output().shapes {
        match &clipped.shape {
            Shape::Rect(back) => last = Some(back.rect),
            Shape::Text(text) => {
                if let Some(place) = last.take() {
                    found.push((place, Vec::new()));
                }
                let Some(block) = found.last_mut() else { continue };
                let row = &text.galley.rows[0];
                let size = text.galley.job.sections[0].format.font_id.size;
                let Some(glyph) = row.glyphs.first() else { continue };
                let line = text.pos.y + row.pos.y + glyph.pos.y;
                block.1.push((text.galley.text().to_owned(), line, size));
            }
            _ => {}
        }
        if found.len() > count {
            break;
        }
    }
    found.truncate(count);
    found
}

#[test]
fn l_ecran_et_le_fichier_svg_ont_les_memes_textes_aux_memes_places() {
    for (sample, center) in [(Sample::Siege, "SW-Core"), (Sample::Generated(50), "DIST-1")] {
        for zoom in [0.37, 0.6, 0.9, 1.0, 2.0, 3.3] {
            let mut window = build(builder(Theme::Light, [900.0, 700.0], 1.0), sample);
            look_at(&mut window, center, zoom);
            window.state_mut().session_mut().select(None);
            window.event(Event::PointerGone);
            settle(&mut window);
            let session = window.state().session();
            let theme = kyf_scene::theme::Theme::Light;
            let svg = kyf_app::export::to_svg(session.scene(), &session.view(), (900, 700), theme);
            // La fenêtre peint aussi ce qui touche presque son bord.
            let inside = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(900.0, 700.0)).shrink(2.0);
            let kept = |blocks: Vec<Block>| -> Vec<Block> {
                blocks
                    .into_iter()
                    .filter(|(place, _)| place.intersects(inside))
                    .collect()
            };
            let file = kept(blocks_of_svg(&svg));
            let screen = kept(blocks_on_screen(&window, usize::MAX));
            assert!(file.len() > 3 && screen.len() >= file.len(), "{zoom}");
            for ((place, lines), (seen, written)) in file.iter().zip(&screen) {
                // Un pixel au plus : l'écran cale tout sur les siens.
                let close = |a: f32, b: f32| (a - b).abs() <= 1.02;
                assert!(
                    close(place.left(), seen.left())
                        && close(place.top(), seen.top())
                        && close(place.right(), seen.right())
                        && close(place.bottom(), seen.bottom()),
                    "{lines:?} à {zoom} : {place:?} et {seen:?}"
                );
                assert_eq!(lines.len(), written.len(), "{lines:?} et {written:?}");
                for ((text, line, size), (other, at, tall)) in lines.iter().zip(written) {
                    assert_eq!(text, other);
                    assert!(close(*line, *at) && (size - tall).abs() < 0.01, "{text} à {zoom}");
                }
            }
        }
    }
}

/// Les cadres peints, et leur texte : bord, fond, encre.
fn frames(window: &Window) -> Vec<(String, egui::Color32, egui::Color32, egui::Color32)> {
    let shapes: Vec<&Shape> = window
        .output()
        .shapes
        .iter()
        .map(|clipped| &clipped.shape)
        .collect();
    let pairs = shapes.windows(2).filter_map(|pair| match pair {
        [Shape::Rect(back), Shape::Text(text)] if back.stroke.width > 0.0 && back.corner_radius.nw == 2 => {
            Some((
                text.galley.text().to_owned(),
                back.stroke.color,
                back.fill,
                text.fallback_color,
            ))
        }
        _ => None,
    });
    pairs.collect()
}

#[test]
fn survoler_un_vlan_garde_son_cable_et_palit_les_autres_etiquettes() {
    let mut window = around_core(true, 1.0);
    rest(&mut window);
    let before = frames(&window);
    assert_eq!(before.len(), 11);
    let plan = theme::background(&window.ctx);
    let (place, text) = {
        let session = window.state().session();
        let view = session.view();
        let found = session.scene().items.iter().find_map(|item| match &item.shape {
            kyf_scene::Shape::Label(label) if label.frame.is_some() => {
                let center = view.label(label)?.place.center();
                Some((
                    pos2(center.x as f32, center.y as f32),
                    label.lines[0].text().to_owned(),
                ))
            }
            _ => None,
        });
        found.unwrap()
    };
    window.hover_at(place);
    settle(&mut window);
    let after = frames(&window);
    assert_eq!(after.len(), before.len());
    let mut whole = 0;
    for (old, new) in before.iter().zip(&after) {
        if old == new {
            whole += 1;
            assert_eq!(new.0, text);
        } else {
            let faded = |color: egui::Color32| color.lerp_to_gamma(plan, 0.2);
            assert_eq!(
                (new.1, new.2, new.3),
                (faded(old.1), faded(old.2), faded(old.3)),
                "{}",
                old.0
            );
        }
    }
    assert_eq!(whole, 1);
    assert_eq!(delay(&window), Duration::MAX);
}

#[test]
fn le_survol_ecrit_ce_qui_attend_puis_l_enleve() {
    let mut window = window(Sample::Generated(500));
    rest(&mut window);
    animate(&mut window);
    // Un équipement dont le survol révèle des étiquettes.
    let mut found = None;
    for rank in 0..500 {
        let session = window.state_mut().session_mut();
        let id = session.document().devices()[rank].id.clone();
        session.zoom_to(0.6, Point::default());
        session.reveal(&id);
        session.select(None);
        session.hover_at(Some(Point::new(450.0, 350.0)));
        let count = session.revealed().count();
        session.hover_at(None);
        if count > 1 {
            found = Some(count);
            break;
        }
    }
    let count = found.unwrap();
    settle(&mut window);
    let rest = blocks_on_screen(&window, usize::MAX);
    window.hover_at(CORE);
    window.step();
    window.step();
    // Elles arrivent en douceur.
    assert!(delay(&window) < Duration::from_millis(50));
    settle(&mut window);
    let shown = blocks_on_screen(&window, usize::MAX);
    assert!(
        shown.len() > rest.len() - count,
        "{} puis {}",
        rest.len(),
        shown.len()
    );
    assert_ne!(shown, rest);
    assert_eq!(window.state().session().revealed().count(), count);
    assert_eq!(delay(&window), Duration::MAX);
    window.hover_at(pos2(450.0, 5.0));
    settle(&mut window);
    window.event(Event::PointerGone);
    settle(&mut window);
    assert_eq!(blocks_on_screen(&window, usize::MAX), rest);
}

#[test]
fn une_bulle_donne_toute_la_liste_et_reste_dans_la_fenetre() {
    for size in [[470.0, 540.0], [900.0, 700.0]] {
        // Au plus bas et au bord, sans passer sous les outils.
        for corner in [vec2(0.5, 0.5), vec2(0.1, 0.8), vec2(0.95, 0.4)] {
            let mut window = build(builder(Theme::Light, size, 1.0), Sample::Siege);
            let document = kyf_app::samples::bundles().unwrap();
            let session = window.state_mut().session_mut();
            *session = Session::new(document);
            let label = session.scene().items.iter().find_map(|item| match &item.shape {
                kyf_scene::Shape::Label(label) if label.full.is_some() && label.shows(1.0) => {
                    Some(label.clone())
                }
                _ => None,
            });
            let label = label.unwrap();
            let at = pos2(size[0] * corner.x, size[1] * corner.y);
            let origin = Point::new(label.anchor.x - f64::from(at.x), label.anchor.y - f64::from(at.y));
            session.set_view(View { zoom: 1.0, origin });
            settle(&mut window);
            let full = label.full.clone().unwrap();
            let bubble = |window: &Window| {
                let shapes = window.output().shapes.iter();
                let mut texts = shapes.filter_map(|clipped| match &clipped.shape {
                    Shape::Text(text) if text.galley.text() == &*full => Some(text.visual_bounding_rect()),
                    _ => None,
                });
                texts.next_back()
            };
            assert_eq!(bubble(&window), None);
            window.hover_at(at);
            settle(&mut window);
            let place = bubble(&window).unwrap();
            let all = egui::Rect::from_min_size(egui::Pos2::ZERO, size.into());
            assert!(all.contains_rect(place), "{place:?} dans {size:?}");
            assert!(!place.contains(at), "la bulle cache son étiquette");
            window.event(Event::PointerGone);
            settle(&mut window);
            assert_eq!(bubble(&window), None);
        }
    }
}

#[test]
fn chercher_une_adresse_trouve_son_equipement() {
    let mut window = window(Sample::Siege);
    let session = window.state().session();
    let device = session
        .document()
        .devices()
        .iter()
        .find(|device| device.shown_address().is_some());
    let device = device.unwrap().clone();
    let address = device.shown_address().unwrap().to_owned();
    seek(&mut window);
    typed(&window, &address);
    window.run();
    window.get_by_role_and_label(Role::ListBoxOption, &format!("{}, {address}", device.name));
    window.get_by_label(&format!("1 équipement, {}, {address}", device.name));
    window.key_press(Key::Enter);
    window.run();
    assert_eq!(window.state().session().selected().unwrap().id, device.id);
}

/// Sans carte graphique : seules les places comptent. Les images à regarder sont dans `images`.
#[test]
fn a_toutes_les_tailles_rien_ne_deborde_ni_ne_se_recouvre() {
    for size in [[470.0, 540.0], [1440.0, 900.0], [3440.0, 1440.0]] {
        let mut window = build(builder(Theme::Light, size, 1.0), Sample::Siege);
        window.key_press(Key::F12);
        window.run();
        window.get_by_label("Lancer l'essai").click();
        window.run_steps(620);
        let screen = egui::Rect::from_min_size(pos2(0.0, 0.0), size.into());
        let islands = ISLANDS.iter().chain(&["Mesures"]);
        let islands: Vec<_> = islands.map(|name| (*name, area(&window, name))).collect();
        for (rank, (name, place)) in islands.iter().enumerate() {
            assert!(
                place.is_positive() && screen.contains_rect(*place),
                "{size:?} {name} {place:?}"
            );
            for (other, taken) in &islands[rank + 1..] {
                assert!(!place.intersects(*taken), "{size:?} : {name} sur {other}");
            }
        }
        // Rien de ce qui se touche ne sort de la fenêtre, la liste de recherche comprise.
        seek(&mut window);
        typed(&window, "s");
        window.run();
        for node in window.root().children_recursive() {
            let node = node.accesskit_node();
            // Certains nœuds ne font que grouper : ils n'ont pas de place.
            let Some(place) = node.bounding_box() else {
                continue;
            };
            let corner = |x: f64, y: f64| pos2(x as f32, y as f32);
            let place = egui::Rect::from_min_max(corner(place.x0, place.y0), corner(place.x1, place.y1));
            let role = node.role();
            assert!(
                screen.expand(0.5).contains_rect(place),
                "{size:?} {role:?} {place:?}"
            );
        }
    }
}

/// Les traits du plan : le nombre de points de chacun.
fn strokes(window: &Window) -> Vec<usize> {
    // Les barres ont aussi des traits, dans leurs boutons.
    let bars = bars(window);
    let shapes = window.output().shapes.iter();
    let lines = shapes.filter_map(|clipped| match &clipped.shape {
        Shape::Path(path) if bars.iter().any(|bar| bar.contains(path.points[0])) => None,
        Shape::Path(path) => Some(path.points.len()),
        Shape::LineSegment { .. } => Some(2),
        _ => None,
    });
    lines.collect()
}

/// Montre l'équipement qui porte ce nom, à ce zoom.
fn look_at(window: &mut Window, name: &str, zoom: f64) {
    let session = window.state_mut().session_mut();
    let named = session
        .document()
        .devices()
        .iter()
        .find(|device| device.name == name);
    let device = named.map(|device| device.id.clone());
    assert!(device.is_some(), "{name} n'est pas dans ce schéma");
    session.reveal(&device.unwrap_or_else(|| ObjectId::new(name)));
    session.zoom_to(zoom, Point::new(450.0, 350.0));
    settle(window);
}

#[test]
fn les_coins_et_les_ponts_se_dessinent_de_pres_seulement() {
    let mut window = window(Sample::Generated(50));
    let mut rounded = |zoom| {
        look_at(&mut window, "COEUR-2", zoom);
        strokes(&window).into_iter().filter(|points| *points > 4).count()
    };
    assert!(rounded(1.0) > 10);
    assert_eq!(rounded(0.1), 0);
}

#[test]
fn seuls_les_tirets_visibles_sont_dessines() {
    // Des tirets de quelques pixels sur des câbles bien plus longs que la fenêtre.
    let mut window = window(Sample::Generated(500));
    look_at(&mut window, "Internet-1", 4.0);
    let count = window.output().shapes.len();
    assert!((20..3_000).contains(&count), "{count}");
}

/// Chaque tiret peint est un morceau que rend `Path::dashes`, comme dans le SVG et le PNG.
#[test]
fn les_tirets_de_l_ecran_sont_ceux_de_la_scene() {
    for (density, zoom) in [(1.0, 1.0), (1.5, 2.0), (1.0, 4.0)] {
        let builder = builder(Theme::Light, [900.0, 700.0], density);
        let mut window = build(builder, Sample::Generated(2000));
        look_at(&mut window, "DIST-20", zoom);
        let session = window.state_mut().session_mut();
        session.pan_by(0.0, -192.0 * zoom);
        // Les images n'ont ni survol ni choix.
        session.select(None);
        settle(&mut window);
        let place = window.output().shapes.iter().map(|clipped| match &clipped.shape {
            Shape::Path(path) if !path.closed => path.points.clone(),
            _ => Vec::new(),
        });
        let painted: Vec<Vec<egui::Pos2>> = place.filter(|points| !points.is_empty()).collect();
        let session = window.state_mut().session_mut();
        let view = session.view();
        let scale = zoom * f64::from(density);
        let zone = Rect::from_points(
            Point::default(),
            Point::new(900.0 * f64::from(density), 700.0 * f64::from(density)),
        );
        let mut bridges = 0;
        let mut count = 0;
        for item in session.visible(0.0) {
            let kyf_scene::Shape::Path { path, stroke } = &item.shape else {
                continue;
            };
            let Some(dash) = view.dash(stroke) else { continue };
            let pen = Pen {
                scale,
                offset: Point::new((view.origin.x * scale).round(), (view.origin.y * scale).round()),
                width: view.stroke_width(stroke.width) * f64::from(density),
                extra: 0.0,
            };
            path.dashes(&pen, &dash.scaled(f64::from(density)), &zone, |start, steps| {
                // Un bout peut être raccourci d'un demi-pixel : egui l'adoucit d'autant.
                let near = |point: &egui::Pos2, wanted: Point| {
                    let gap = Point::new(
                        f64::from(point.x * density) - wanted.x,
                        f64::from(point.y * density) - wanted.y,
                    );
                    gap.x.hypot(gap.y) < 0.6
                };
                let end = steps[steps.len() - 1].end();
                assert!(painted.iter().any(|points| near(&points[0], start)), "{start:?}");
                assert!(
                    painted.iter().any(|points| near(&points[points.len() - 1], end)),
                    "{end:?}"
                );
                count += 1;
                bridges += steps.iter().filter(|step| matches!(step, Step::Arc(_))).count();
            });
        }
        assert!(
            count > 20 && bridges >= 3,
            "{count} morceaux, {bridges} ponts à {zoom}"
        );
    }
}

/// Les grands réseaux des mesures s'ouvrent de leur panneau, au clavier aussi.
#[test]
fn les_mesures_ouvrent_leurs_reseaux() {
    let mut window = build(builder(Theme::Light, [900.0, 700.0], 1.0), Sample::Empty);
    window.key_press(Key::F12);
    window.run();
    for sample in Sample::GENERATED {
        window.get_by_role_and_label(Role::Button, sample.name()).focus();
        window.step();
        window.key_press(Key::Enter);
        window.run();
        assert_eq!(*window.state().session().document(), sample.document());
    }
}

#[test]
fn le_menu_propose_les_modeles_et_les_ouvre_dans_un_onglet() {
    let size = [470.0, 540.0];
    let screen = egui::Rect::from_min_size(pos2(0.0, 0.0), size.into());
    let mut window = build(builder(Theme::Light, size, 1.0), Sample::Empty);
    for (rank, sample) in Sample::MODELS.into_iter().enumerate() {
        // Le plan n'a plus ce menu : il est à l'accueil, à toutes les largeurs.
        assert!(window.query_by_role_and_label(Role::Button, "Modèles").is_none());
        window.get_by_label("Mes schémas").click();
        window.run();
        window.get_by_label("Menu de kyfTopo").click();
        window.run();
        for one in Sample::MODELS {
            let row = window.get_by_role_and_label(Role::MenuItem, one.name()).rect();
            assert!(screen.contains_rect(row), "{} : {row:?}", one.name());
        }
        window
            .get_by_role_and_label(Role::MenuItem, sample.name())
            .click();
        window.run();
        assert_eq!(*window.state().session().document(), sample.document());
        // Le premier prend la place du schéma vide.
        assert_eq!(window.state().tabs().all().len(), rank + 1);
        assert!(!strokes(&window).is_empty(), "{}", sample.name());
    }
}

/// Les images posées sur le plan : leur place et leur teinte.
fn pictures(window: &Window) -> Vec<(egui::Rect, egui::Color32)> {
    let quads = window
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            Shape::Mesh(mesh) if mesh.texture_id != egui::TextureId::default() => Some(mesh),
            _ => None,
        });
    quads
        .flat_map(|mesh| mesh.vertices.chunks(4))
        .map(|quad| (egui::Rect::from_two_pos(quad[0].pos, quad[3].pos), quad[0].color))
        .collect()
}

/// Les câbles peints : leur épaisseur et leur couleur, du fond vers l'avant.
fn cables(window: &Window) -> Vec<(f32, egui::Color32)> {
    let shapes = window.output().shapes.iter();
    // Les barres ont aussi des traits, dans leurs boutons.
    let bars = bars(window);
    let lines = shapes.filter_map(|clipped| match &clipped.shape {
        Shape::Path(path) if bars.iter().any(|bar| bar.contains(path.points[0])) => None,
        Shape::Path(path) if !path.closed => match path.stroke.color {
            egui::epaint::ColorMode::Solid(color) => Some((path.stroke.width, color)),
            egui::epaint::ColorMode::UV(_) => None,
        },
        _ => None,
    });
    lines.collect()
}

/// SW-Core au milieu de la fenêtre, rien de choisi, le pointeur ailleurs.
fn around_core(animated: bool, zoom: f64) -> Window {
    let mut window = window(Sample::Siege);
    if animated {
        animate(&mut window);
    }
    look_at(&mut window, "SW-Core", zoom);
    window.state_mut().session_mut().select(None);
    settle(&mut window);
    window
}

const CORE: egui::Pos2 = pos2(450.0, 350.0);

fn delay(window: &Window) -> Duration {
    window.output().viewport_output[&egui::ViewportId::ROOT].repaint_delay
}

#[test]
fn survoler_souleve_l_icone_et_palit_le_reste() {
    let mut window = around_core(true, 1.0);
    rest(&mut window);
    let (rest, letters) = (pictures(&window), names(&window));
    let place = rest
        .iter()
        .map(|(place, _)| *place)
        .find(|place| place.contains(CORE));
    let place = place.unwrap();
    assert!(rest.iter().all(|(_, tint)| *tint == egui::Color32::WHITE));

    window.hover_at(CORE);
    window.step();
    window.step();
    let going = pictures(&window);
    // Le filet est blanc aussi en thème clair, mais plus grand que l'icône.
    let white = |found: &[(egui::Rect, egui::Color32)]| {
        let places = found
            .iter()
            .filter(|(at, tint)| at.size() == place.size() && *tint == egui::Color32::WHITE);
        places
            .map(|(place, _)| *place)
            .find(|place| place.contains(CORE))
            .unwrap()
    };
    let lift = white(&going).min - place.min;
    assert!(lift.y < 0.0 && lift.y > -2.0, "{lift:?}");

    settle(&mut window);
    let found = pictures(&window);
    assert_eq!(white(&found), place.translate(vec2(-1.0, -2.0)));
    let pale = egui::Color32::WHITE.gamma_multiply(0.35);
    assert!(found.iter().any(|(_, tint)| *tint == pale));
    // Les noms ne bougent pas, le lecteur d'écran ne dit rien de plus, et plus rien n'est redessiné.
    assert_eq!(names(&window), letters);
    assert!(window.query_by_label("Aucun équipement choisi").is_some());
    assert_eq!(delay(&window), Duration::MAX);

    // Bouger sans changer de cible ne relance rien.
    window.hover_at(CORE + vec2(5.0, 4.0));
    window.run();
    assert_eq!(pictures(&window), found);
    assert_eq!(delay(&window), Duration::MAX);

    window.hover_at(pos2(60.0, 300.0));
    settle(&mut window);
    assert_eq!(pictures(&window), rest);
    assert_eq!(delay(&window), Duration::MAX);
}

#[test]
fn sans_animations_la_marque_vient_d_un_coup_et_rien_ne_bouge() {
    let mut window = around_core(false, 1.0);
    let rest = pictures(&window);
    // Une première fois, pour que les silhouettes soient prêtes : sur une machine lente, elles prennent plusieurs images.
    window.hover_at(CORE);
    window.run_steps(30);
    window.hover_at(pos2(60.0, 300.0));
    settle(&mut window);
    assert_eq!(pictures(&window), rest);
    window.hover_at(CORE);
    window.step();
    let first = pictures(&window);
    // Le filet, le liseré et la forme décalée sont là d'un coup, avec ceux des cinq voisins.
    assert_eq!(first.len(), rest.len() + 3 + 5 * 2);
    for (place, _) in &rest {
        assert!(first.contains(&(*place, egui::Color32::WHITE)));
    }
    // Le plan pâlit d'un seul coup : une seule image change.
    let mut seen = vec![cables(&window)];
    for _ in 0..12 {
        window.step();
        let now = cables(&window);
        if seen.last() != Some(&now) {
            seen.push(now);
        }
    }
    assert_eq!(seen.len(), 2);
}

#[test]
fn les_cables_survoles_s_epaississent_et_les_autres_restent_opaques() {
    let mut window = around_core(true, 1.0);
    let plain = cables(&window);
    let plan = theme::background(&window.ctx);
    window.hover_at(CORE);
    for _ in 0..14 {
        window.step();
        assert!(cables(&window).iter().all(|(_, color)| color.a() == 255));
    }
    let found = cables(&window);
    let thickest =
        |cables: &[(f32, egui::Color32)]| cables.iter().map(|(width, _)| *width).fold(0.0, f32::max);
    assert_eq!(thickest(&found), thickest(&plain) + 1.5);
    // Les câbles de l'équipement gardent leur couleur et passent devant ; les autres sont mêlés au plan.
    let own: Vec<_> = plain.iter().map(|(_, color)| *color).collect();
    let first = found.iter().position(|(width, _)| *width == 5.0).unwrap();
    for (rank, (width, color)) in found.iter().enumerate() {
        assert_eq!(rank >= first, *width == 5.0);
        if rank >= first {
            assert!(own.contains(color));
        } else {
            assert!(
                own.iter().any(|own| own.lerp_to_gamma(plan, 0.65) == *color),
                "{color:?}"
            );
        }
    }
}

/// Ici, ce que le survol révèle tombe sous le pointeur : la cible ne doit pas en changer, ni la fenêtre se redessiner.
#[test]
fn un_pointeur_immobile_ne_fait_pas_clignoter_le_plan() {
    // Le zoom, puis le point du plan sous le pointeur.
    for (zoom, x, y) in [
        (0.387_804_436_586_690_2, -288.523_52, 290.181_35),
        (1.0, 0.0, 0.0),
    ] {
        let mut window = window(Sample::Siege);
        animate(&mut window);
        let origin = Point::new(x - f64::from(CORE.x) / zoom, y - f64::from(CORE.y) / zoom);
        window.state_mut().session_mut().set_view(View { zoom, origin });
        settle(&mut window);
        window.hover_at(CORE);
        window.step();
        window.step();
        let target = window.state().session().hovered();
        let mut frames = 0;
        while delay(&window) < Duration::MAX && frames < 200 {
            window.step();
            frames += 1;
            assert_eq!(
                window.state().session().hovered(),
                target,
                "image {frames} à {zoom}"
            );
        }
        assert!(target.is_some() && frames < 60, "{frames} images à {zoom}");
    }
}

#[test]
fn traverser_un_equipement_ne_fait_pas_clignoter_le_plan() {
    let mut window = around_core(true, 1.0);
    let color = |window: &Window| {
        cables(window)
            .into_iter()
            .map(|(_, color)| color)
            .collect::<std::collections::HashSet<_>>()
    };
    let plain = color(&window);
    window.hover_at(CORE);
    window.run_steps(3);
    window.hover_at(pos2(60.0, 300.0));
    for _ in 0..15 {
        window.step();
        assert_eq!(color(&window), plain);
    }
}

#[test]
fn rien_ne_se_survole_pendant_un_geste_ni_sous_une_barre() {
    let mut window = around_core(false, 1.0);
    let hovered = |window: &Window| window.state().session().hovered();
    window.hover_at(CORE);
    window.run();
    assert!(hovered(&window).is_some());

    // Un zoom, jusqu'à la fin de son rendu exact.
    wheel(&window, MouseWheelUnit::Line, 0.0, 1.0);
    window.step();
    window.step();
    assert_eq!(hovered(&window), None);
    window.run_steps(40);
    assert!(hovered(&window).is_some());

    // Un déplacement du plan, même si l'équipement suit le pointeur.
    let press = |pos, pressed| button(PointerButton::Middle, pos, pressed);
    window.event(press(CORE, true));
    window.step();
    for step in 1..6 {
        let pos = CORE + vec2(12.0 * step as f32, 0.0);
        window.event(Event::PointerMoved(pos));
        window.step();
        assert!(step == 1 || hovered(&window).is_none(), "{step}");
    }
    window.event(press(CORE + vec2(60.0, 0.0), false));
    window.run_steps(3);
    assert!(hovered(&window).is_some());

    // Un défilement à deux doigts.
    wheel(&window, MouseWheelUnit::Point, 4.0, 0.0);
    window.step();
    assert_eq!(hovered(&window), None);
    window.run_steps(40);
    assert!(hovered(&window).is_some());

    window.event(Event::PointerGone);
    window.run();
    assert_eq!(hovered(&window), None);

    // Un équipement caché par la barre des outils.
    let at = area(&window, "Outils").center();
    let session = window.state_mut().session_mut();
    let device = session.document().devices()[0].id.clone();
    session.reveal(&device);
    session.pan_by(f64::from(at.x - CORE.x), f64::from(at.y - CORE.y));
    let under = Point::new(f64::from(at.x), f64::from(at.y));
    assert!(session.target_at(under).is_some());
    window.hover_at(at);
    window.run();
    assert_eq!(hovered(&window), None);
}

#[test]
fn le_clavier_et_la_souris_donnent_le_meme_relief() {
    let mut window = around_core(true, 1.0);
    seek(&mut window);
    typed(&window, "sw-core");
    window.run();
    window.key_press(Key::Enter);
    settle(&mut window);
    let by_keyboard = (pictures(&window), cables(&window));
    assert!(window.query_by_label("Équipement choisi : SW-Core").is_some());

    let mut window = around_core(true, 1.0);
    window.hover_at(CORE);
    settle(&mut window);
    window.drag_at(CORE);
    window.drop_at(CORE);
    settle(&mut window);
    assert!(window.query_by_label("Équipement choisi : SW-Core").is_some());
    // Le pointeur est encore dessus : rien ne pâlit pour autant.
    assert_eq!((pictures(&window), cables(&window)), by_keyboard);
}

/// Le relief d'une icône sortie du plan reste tant qu'il s'y voit ; une icône ordinaire, elle, n'est plus peinte.
#[test]
fn au_bord_du_plan_le_relief_ne_s_eteint_pas_d_un_coup() {
    for (selected, away, painted) in [
        (true, 1.0, true),
        (true, 3.0, true),
        (true, 5.0, true),
        (true, 14.0, false),
        (false, 3.0, false),
    ] {
        // Par la gauche, puis par le haut : la forme décalée tombe à droite et en bas.
        for (x, y) in [(1.0, 0.0), (0.0, 1.0)] {
            let mut window = around_core(false, 1.0);
            let icon = |window: &Window, at: egui::Pos2| {
                let own = pictures(window).into_iter();
                own.filter(|(place, _)| (place.center() - at).length() < 8.0)
                    .map(|(place, _)| place.width())
                    .fold(None, |least: Option<f32>, width| {
                        Some(least.map_or(width, |least| least.min(width)))
                    })
            };
            let side = icon(&window, CORE).unwrap();
            if selected {
                look_at(&mut window, "SW-Core", 1.0);
            }
            let gone = vec2(x, y) * -(side / 2.0 + away);
            let at = pos2(CORE.x * (1.0 - x), CORE.y * (1.0 - y)) + gone;
            let session = window.state_mut().session_mut();
            session.pan_by(f64::from(at.x - CORE.x), f64::from(at.y - CORE.y));
            settle(&mut window);
            assert_eq!(
                icon(&window, at).is_some(),
                painted,
                "choisi : {selected}, à {away} px, ({x}, {y})"
            );
        }
    }
}

#[test]
fn de_loin_un_cadre_remplace_le_relief() {
    let mut window = around_core(true, 0.2);
    let frames = |window: &Window| {
        let shapes = window.output().shapes.iter();
        let frames = shapes.filter_map(|clipped| match &clipped.shape {
            Shape::Rect(rect) if rect.fill == egui::Color32::TRANSPARENT && rect.rect.contains(CORE) => {
                Some((rect.rect, rect.stroke))
            }
            _ => None,
        });
        frames.collect::<Vec<_>>()
    };
    assert!(frames(&window).is_empty());
    window.hover_at(CORE);
    settle(&mut window);
    let square = squares(&window)
        .into_iter()
        .find(|square| square.contains(CORE))
        .unwrap();
    let ink = theme::color(kyf_scene::theme::Theme::Light, kyf_scene::Token::Text);
    let line = egui::Stroke::new(1.5, ink);
    assert_eq!(frames(&window), [(square.expand(3.5), line)]);
    assert!(pictures(&window).is_empty());
    // Choisi : le double contour, et le cadre du survol s'en va.
    window.drag_at(CORE);
    window.drop_at(CORE);
    settle(&mut window);
    assert_eq!(frames(&window).len(), 3);
}

/// Windows seulement : il y a toujours un rendu logiciel (WARP), alors que les machines Linux de la CI n'ont rien.
#[cfg(windows)]
mod images {
    use super::*;
    use std::path::PathBuf;
    use std::sync::{Mutex, PoisonError};

    /// Un rendu à la fois : WARP s’arrête net quand deux essais dessinent ensemble.
    pub(super) static TURN: Mutex<()> = Mutex::new(());

    #[test]
    fn la_fenetre_se_dessine() {
        let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        for theme in [Theme::Light, Theme::Dark] {
            let mut window = build(builder(theme, [470.0, 540.0], 1.0).wgpu(), Sample::Siege);
            let image = window.render().unwrap();
            let ground = theme::background(&window.ctx).to_array();
            // Sous la barre de titre.
            assert_eq!(image.get_pixel(2, 40).0, ground);
            assert!(image.pixels().filter(|pixel| pixel.0 != ground).count() > 5_000);
        }
    }

    /// Les croisements de câbles en tirets, sous DIST-20. Écrit dans le dossier que nomme `KYFTOPO_CAPTURES`.
    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_les_croisements() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        for (theme, tone) in [(Theme::Light, "clair"), (Theme::Dark, "fonce")] {
            for zoom in [0.3, 0.5, 1.0, 4.0] {
                let mut window = build(
                    builder(theme, [900.0, 700.0], 1.0).wgpu(),
                    Sample::Generated(2000),
                );
                look_at(&mut window, "DIST-20", zoom);
                let session = window.state_mut().session_mut();
                session.pan_by(0.0, -192.0 * zoom);
                session.select(None);
                settle(&mut window);
                let image = window.render().unwrap();
                let name = format!("fenetre-croisements-{:.0}-{tone}.png", zoom * 100.0);
                image.save(folder.join(name)).unwrap();
            }
        }
    }

    /// Ce que montrent le survol et le choix : la planche 1E. Écrit dans le dossier que nomme `KYFTOPO_CAPTURES`.
    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_le_survol() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        // Un cœur (bleu), un pare-feu (rouge), une borne (claire), à 100 puis à 400 %.
        for (theme, tone) in [(Theme::Light, "clair"), (Theme::Dark, "fonce")] {
            let shot =
                |sample, name: &str, zoom: f64, selected: bool, pointer: Option<egui::Vec2>, file: &str| {
                    let mut window = build(builder(theme, [900.0, 700.0], 1.0).wgpu(), sample);
                    animate(&mut window);
                    look_at(&mut window, name, zoom);
                    if !selected {
                        window.state_mut().session_mut().select(None);
                    }
                    if let Some(pointer) = pointer {
                        window.hover_at(pos2(450.0, 350.0) + pointer);
                    }
                    settle(&mut window);
                    let image = window.render().unwrap();
                    let file = format!("{file}-{:.0}-{tone}.png", zoom * 100.0);
                    image.save(folder.join(file)).unwrap();
                };
            let here = Some(vec2(2.0, 2.0));
            for (kind, name) in [
                ("bleue", "SW-Core"),
                ("rouge", "FW-1"),
                ("claire", "Borne-Etage1"),
            ] {
                for zoom in [1.0, 4.0] {
                    shot(Sample::Siege, name, zoom, false, None, &format!("{kind}-repos"));
                    shot(Sample::Siege, name, zoom, false, here, &format!("{kind}-survole"));
                    shot(Sample::Siege, name, zoom, true, None, &format!("{kind}-choisi"));
                }
            }
            for zoom in [1.0, 4.0] {
                let below = Some(vec2(1.0, 62.0 * zoom as f32));
                shot(Sample::Siege, "SW-Core", zoom, false, below, "cable");
                shot(
                    Sample::Generated(50),
                    "COEUR-1",
                    zoom,
                    false,
                    Some(vec2(70.0, 0.0) * zoom as f32),
                    "agregat",
                );
            }
            shot(Sample::Generated(50), "COEUR-1", 0.35, false, here, "survole");
            shot(Sample::Generated(50), "COEUR-1", 0.2, false, here, "loin-survole");
            shot(
                Sample::Generated(50),
                "COEUR-1",
                0.2,
                true,
                Some(vec2(60.0, -44.0)),
                "loin-choisi",
            );
            shot(
                Sample::Generated(2000),
                "DIST-20",
                1.0,
                false,
                here,
                "dense-survole",
            );
        }
    }

    /// Les noms et les adresses, de loin et de près. Écrit dans le dossier que nomme `KYFTOPO_CAPTURES`.
    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_les_etiquettes() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        for (theme, tone) in [(Theme::Light, "clair"), (Theme::Dark, "fonce")] {
            for (sample, file, center) in [
                (Sample::Siege, "siege", "SW-Core"),
                (Sample::Generated(500), "500", "DIST-3"),
            ] {
                let mut window = build(builder(theme, [1440.0, 900.0], 1.0).wgpu(), sample);
                address(&mut window);
                let mut shot = |zoom: f64, chosen: bool, hovered: bool, name: String| {
                    look_at(&mut window, center, zoom);
                    let session = window.state_mut().session_mut();
                    let place = session.selected().unwrap().position;
                    let origin = Point::new(place.x - 720.0 / zoom, place.y - 380.0 / zoom);
                    session.set_view(View { zoom, origin });
                    if !chosen {
                        session.select(None);
                    }
                    if hovered {
                        window.hover_at(pos2(720.0, 380.0));
                    } else {
                        window.event(Event::PointerGone);
                    }
                    settle(&mut window);
                    let image = window.render().unwrap();
                    image
                        .save(folder.join(format!("{file}-{name}-{tone}.png")))
                        .unwrap();
                };
                for zoom in [0.4, 0.6, 0.9, 2.0] {
                    shot(zoom, false, false, format!("{:.0}", zoom * 100.0));
                }
                for zoom in [0.4, 0.9] {
                    shot(zoom, false, true, format!("{:.0}-survole", zoom * 100.0));
                    shot(zoom, true, false, format!("{:.0}-choisi", zoom * 100.0));
                }
            }
        }
    }

    /// Les faisceaux et leurs étiquettes, tels que la fenêtre les peint, puis ce que montre leur survol. Écrit dans le
    /// dossier que nomme `KYFTOPO_CAPTURES`.
    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_les_faisceaux() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        for (theme, tone) in [(Theme::Light, "clair"), (Theme::Dark, "fonce")] {
            let shot = |name: &str, zoom: f64, center: (f64, f64), over: Option<(f64, f64)>| {
                let mut window = build(builder(theme, [1280.0, 800.0], 1.0).wgpu(), Sample::Siege);
                let session = window.state_mut().session_mut();
                *session = Session::new(kyf_app::samples::bundles().unwrap());
                let origin = Point::new(center.0 - 640.0 / zoom, center.1 - 400.0 / zoom);
                session.set_view(View { zoom, origin });
                window.event(Event::PointerGone);
                if let Some((x, y)) = over {
                    let place = |at: f64, from: f64| ((at - from) * zoom) as f32;
                    window.hover_at(pos2(place(x, origin.x), place(y, origin.y)));
                }
                settle(&mut window);
                let image = window.render().unwrap();
                let file = format!("fenetre-{name}-{:.0}-{tone}.png", zoom * 100.0);
                image.save(folder.join(file)).unwrap();
            };
            shot("faisceaux", 1.0, (530.0, 320.0), None);
            shot("agregat-survole", 1.0, (530.0, 320.0), Some((0.0, 230.0)));
            shot("parallele-survole", 1.0, (530.0, 320.0), Some((720.0, 146.0)));
            shot("trunk-survole", 1.0, (530.0, 320.0), Some((900.0, 640.0)));
            shot("agregat", 2.0, (220.0, 470.0), None);
            shot("paralleles", 2.0, (190.0, 640.0), None);
            // L'équipement dont le survol révèle le plus d'étiquettes, avant puis pendant.
            let mut window = build(
                builder(theme, [1280.0, 800.0], 1.0).wgpu(),
                Sample::Generated(500),
            );
            let session = window.state_mut().session_mut();
            let mut most = (0, 0);
            let aim = |session: &mut Session, rank: usize| {
                let id = session.document().devices()[rank].id.clone();
                session.zoom_to(0.6, Point::default());
                session.reveal(&id);
                session.select(None);
            };
            for rank in 0..500 {
                aim(session, rank);
                session.hover_at(Some(Point::new(640.0, 400.0)));
                most = most.max((session.revealed().count(), rank));
                session.hover_at(None);
            }
            aim(session, most.1);
            settle(&mut window);
            let save = |window: &mut Window, name: &str| {
                let file = format!("fenetre-survol-revele-{name}-60-{tone}.png");
                window.render().unwrap().save(folder.join(file)).unwrap();
            };
            save(&mut window, "avant");
            window.hover_at(pos2(640.0, 400.0));
            settle(&mut window);
            save(&mut window, "pendant");
        }
    }

    /// Écrit des images à regarder dans le dossier que nomme `KYFTOPO_CAPTURES`.
    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_les_captures() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        let save = |window: &mut Window, name: String| {
            let image = window.render().unwrap();
            image.save(folder.join(format!("{name}.png"))).unwrap();
        };
        let sizes = [[470.0, 540.0], [1440.0, 900.0], [3440.0, 1440.0]];
        for (theme, tone) in [(Theme::Light, "clair"), (Theme::Dark, "fonce")] {
            for (sample, file) in [
                (Sample::Siege, "siege"),
                (Sample::Generated(500), "500"),
                (Sample::Generated(2000), "2000"),
            ] {
                for size in sizes {
                    let mut window = build(builder(theme, size, 1.0).wgpu(), sample);
                    save(&mut window, format!("{file}-{tone}-{}x{}", size[0], size[1]));
                }
            }
            for size in sizes {
                let name = |what: &str| format!("{what}-{tone}-{}x{}", size[0], size[1]);
                let mut window = build(builder(theme, size, 1.0).wgpu(), Sample::Siege);
                window.key_press(Key::F12);
                window.run();
                window.get_by_label("Lancer l'essai").click();
                window.run_steps(620);
                save(&mut window, name("mesures"));
                window.key_press(Key::F12);
                seek(&mut window);
                typed(&window, "sw");
                window.run();
                save(&mut window, name("recherche"));
                window.key_press(Key::Enter);
                window.run();
                window.get_by_label("Menu de kyfTopo").click();
                window.run();
                save(&mut window, name("choisi"));
            }
            for sample in Sample::MODELS.into_iter().chain(Sample::GENERATED) {
                if let Sample::Template(_) = sample {
                    let mut window = build(builder(theme, [1280.0, 800.0], 1.0).wgpu(), sample);
                    save(&mut window, format!("modele-{tone}-{}", sample.name()));
                }
            }
            let mut window = build(builder(theme, [470.0, 540.0], 1.0).wgpu(), Sample::Siege);
            window.get_by_label("Mes schémas").click();
            window.run();
            window.get_by_label("Menu de kyfTopo").click();
            window.run();
            save(&mut window, format!("menu-{tone}"));
            for (name, zoom) in [("COEUR-2", 1.0), ("COEUR-2", 4.0), ("FW-2", 1.5), ("FW-1", 4.0)] {
                let builder = builder(theme, [900.0, 700.0], 1.0);
                let mut window = build(builder.wgpu(), Sample::Generated(50));
                look_at(&mut window, name, zoom);
                save(&mut window, format!("cables-{tone}-{name}-{:.0}", zoom * 100.0));
            }
            for zoom in [0.2, 0.37, 1.0, 2.5] {
                for density in [1.0, 1.5] {
                    let sample = Sample::Generated(500);
                    let mut window = build(builder(theme, [900.0, 700.0], density).wgpu(), sample);
                    let session = window.state_mut().session_mut();
                    let device = session.document().devices()[30].id.clone();
                    session.reveal(&device);
                    session.zoom_to(zoom, Point::new(450.0, 350.0));
                    settle(&mut window);
                    let percent = zoom * 100.0;
                    save(&mut window, format!("zoom-{tone}-{percent:.0}-echelle-{density}"));
                }
            }
        }
    }
}
