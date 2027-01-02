//! « Présenter » (planche 2P), dans l'application entière, sur le vrai disque.

use super::*;
use crate::display::{bar_button, plain, press as push, undo};
use crate::modify::{names_chosen, written};
use crate::ports::key;
use kyf_app::model::{
    Device, End, Interface, Link, Medium, Note, NoteKind, Page, PortMode, PortVlans, Position, Presence,
    Vlan, VlanId, VlanList,
};
use kyf_app::presenting::texts;

const ADDRESS: &str = "198.51.100.7";
const CARD: &str = "02:00:5e:10:00:01";
const OPEN: &str = "Présenter";
const SIZES: [[f32; 2]; 4] = [[470.0, 540.0], [900.0, 700.0], [1280.0, 800.0], [3440.0, 1440.0]];

fn id(text: &str) -> ObjectId {
    ObjectId::new(text)
}

/// Un petit réseau inventé sur deux pages, avec des adresses réservées aux exemples.
pub(crate) fn two_pages() -> Document {
    with_router("RT-Siege")
}

/// Le même, où le routeur porte ce nom.
fn with_router(router: &str) -> Document {
    let port = |name: &str| Interface {
        vlans: Some(PortVlans {
            voice: None,
            mode: PortMode::Trunk,
            untagged: None,
            tagged: VlanList::parse("30"),
        }),
        address: Some(ADDRESS.into()),
        ..Interface::new(id(name), name)
    };
    let device = |name: &str, kind: &str, x: f64, y: f64, ports: &[&str], page: &str| Device {
        address: Some(ADDRESS.into()),
        interfaces: ports.iter().map(|name| port(name)).collect(),
        page: Some(id(page)),
        ..Device::new(id(name), kind, name, Position { x, y })
    };
    let mut core = device("SW-Core", "switch", 300.0, 160.0, &["c1", "c2", "c3"], "p1");
    core.elsewhere = vec![Presence {
        page: id("p2"),
        position: Position { x: 200.0, y: 0.0 },
    }];
    let devices = vec![
        core,
        Device {
            name: router.to_owned(),
            ..device("RT-Siege", "router", 300.0, 0.0, &["r1"], "p1")
        },
        device("SRV-Fichiers", "server", 560.0, 160.0, &["s1"], "p1"),
        device("SW-Etage1", "switch", 200.0, 170.0, &["e1", "e2"], "p2"),
        device("PC-101", "workstation", 200.0, 330.0, &["d1"], "p2"),
    ];
    let end = |device: &str, port: &str| End {
        device: id(device),
        interface: Some(id(port)),
    };
    let link = |name: &str, one: (&str, &str), two: (&str, &str), page: &str| Link {
        page: Some(id(page)),
        ..Link::new(id(name), end(one.0, one.1), end(two.0, two.1), Medium::Copper)
    };
    let links = vec![
        link("l1", ("SW-Core", "c1"), ("RT-Siege", "r1"), "p1"),
        link("l2", ("SW-Core", "c2"), ("SRV-Fichiers", "s1"), "p1"),
        link("l3", ("SW-Core", "c3"), ("SW-Etage1", "e1"), "p2"),
        link("l4", ("SW-Etage1", "e2"), ("PC-101", "d1"), "p2"),
    ];
    let pages = [("p1", "Vue d'ensemble"), ("p2", "Étage 1")].map(|(own, name)| Page {
        id: id(own),
        name: name.to_owned(),
    });
    let vlan = Vlan {
        details: None,
        id: id("v30"),
        number: VlanId::new(30).unwrap(),
        name: "Téléphonie".to_owned(),
        color: None,
    };
    let text = format!("Passerelle {ADDRESS}\nCarte {CARD}");
    let note = Note::new(id("n1"), NoteKind::Text, text, Position { x: 20.0, y: 150.0 });
    Document::paged("Siège", pages.into(), devices, links)
        .unwrap()
        .with_vlans(vec![vlan])
        .unwrap()
        .with_notes(vec![note])
        .unwrap()
}

/// Le même sur une page.
fn one_page() -> Document {
    let first = Arc::new(two_pages()).on_page(0);
    let devices = first.devices().iter().cloned().map(|own| Device {
        page: None,
        elsewhere: Vec::new(),
        ..own
    });
    let links = first
        .links()
        .iter()
        .cloned()
        .map(|own| Link { page: None, ..own });
    Document::new("Siège", devices.collect(), links.collect()).unwrap()
}

/// L'ouvre comme un fichier, dans la fenêtre.
fn show_pages(window: &mut Window, document: Document) {
    let bytes = Session::new(document).saving().bytes(None).unwrap();
    *window.state_mut().session_mut() = kyf_app::files::open(&bytes).unwrap().session;
    settle(window);
    window.state_mut().session_mut().fit(Default::default());
    settle(window);
}

pub(crate) fn paged(size: [f32; 2]) -> Window {
    let mut window = plain(size);
    show_pages(&mut window, two_pages());
    window
}

fn single() -> Window {
    let mut window = plain([1280.0, 800.0]);
    show_pages(&mut window, one_page());
    window
}

/// Entre par la touche, comme au clavier.
fn enter(window: &mut Window) {
    window.event(press(Key::P, true));
    typed(window, "p");
    window.step();
    assert!(is_on(window));
    settle(window);
}

fn presented(size: [f32; 2]) -> Window {
    let mut window = paged(size);
    enter(&mut window);
    window
}

fn press(key: Key, pressed: bool) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

fn is_on(window: &Window) -> bool {
    window.state().presenting().is_some()
}

fn page(window: &Window) -> usize {
    window.state().presenting().unwrap().deck().page()
}

fn view(window: &Window) -> View {
    window.state().presenting().unwrap().deck().session().view()
}

fn has(window: &Window, label: &str) -> bool {
    window.query_all_by_label(label).next().is_some()
}

/// Tout ce qui se lit à l'écran, et tout ce que dit un lecteur d'écran.
fn everything(window: &Window) -> String {
    let mut all: Vec<String> = Vec::new();
    for clipped in &window.output().shapes {
        if let Shape::Text(text) = &clipped.shape {
            all.push(text.galley.text().to_owned());
        }
    }
    for node in window.root().children_recursive() {
        let node = node.accesskit_node();
        all.extend(
            [node.label(), node.value(), node.description()]
                .into_iter()
                .flatten(),
        );
    }
    all.join("\n")
}

/// Le milieu de cet équipement dans la présentation.
fn spot(window: &Window, name: &str) -> egui::Pos2 {
    let session = window.state().presenting().unwrap().deck().session();
    let place = session.place(&id(name)).unwrap().center();
    pos2(place.x as f32, place.y as f32)
}

/// Le milieu du cadre du premier renvoi dans la présentation.
fn exit(window: &Window) -> egui::Pos2 {
    let session = window.state().presenting().unwrap().deck().session();
    let exit = session.plan().exit(0).unwrap();
    let place = session.view().exit(exit, true).frame.unwrap().center();
    pos2(place.x as f32, place.y as f32)
}

/// Les commandes de la fenêtre, à la dernière image.
fn commands(window: &Window) -> Vec<egui::ViewportCommand> {
    window.output().viewport_output[&egui::ViewportId::ROOT]
        .commands
        .clone()
}

#[test]
fn p_montre_le_plan_seul_en_plein_ecran_et_echap_rend_tout() {
    let mut window = paged([1280.0, 800.0]);
    let core = at(&window, "SW-Core");
    click(&mut window, core, Modifiers::NONE);
    window.state_mut().session_mut().zoom_step(true);
    settle(&mut window);
    let before = (window.state().session().view(), names_chosen(&window));
    assert_eq!(before.1, ["SW-Core"]);

    typed(&window, "p");
    window.step();
    assert_eq!(commands(&window), [egui::ViewportCommand::Fullscreen(true)]);
    settle(&mut window);
    for name in ISLANDS.into_iter().chain(["Commandes", "Recherche"]) {
        assert!(!is_shown(&window, name), "{name}");
    }
    assert!(is_shown(&window, texts::BAR));
    assert!(has(&window, "Plan, 3 équipements"));
    assert!(!has(&window, "Aucun équipement choisi"));
    // Ni quadrillage ni choix.
    let grid = theme::color(kyf_scene::theme::Theme::Light, kyf_scene::Token::Grid);
    let lines = window.output().shapes.iter();
    let lines = lines.filter(|own| match &own.shape {
        Shape::Mesh(mesh) => mesh.vertices.iter().any(|point| point.color == grid),
        Shape::LineSegment { stroke, .. } => stroke.color == grid,
        _ => false,
    });
    assert_eq!(lines.count(), 0);
    let deck = window.state().presenting().unwrap().deck();
    assert!(deck.session().selection().is_empty());

    window.event(press(Key::Escape, true));
    window.step();
    assert!(!is_on(&window));
    assert!(sent(&window, &egui::ViewportCommand::Fullscreen(false)));
    settle(&mut window);
    assert_eq!((window.state().session().view(), names_chosen(&window)), before);
    assert!(is_shown(&window, TITLE_BAR));
}

#[test]
fn une_fenetre_agrandie_le_redevient_et_le_plein_ecran_reste() {
    use egui::ViewportCommand::{Fullscreen, Maximized};
    for (is_full, is_maximized, entry, exit) in [
        (
            false,
            true,
            vec![Maximized(false), Fullscreen(true)],
            vec![Fullscreen(false), Maximized(true)],
        ),
        (true, false, vec![], vec![]),
    ] {
        let mut window = paged([1280.0, 800.0]);
        let set = |window: &mut Window| {
            let info = window.input_mut().viewports.entry(egui::ViewportId::ROOT);
            let info = info.or_default();
            (info.fullscreen, info.maximized) = (Some(is_full), Some(is_maximized));
        };
        set(&mut window);
        typed(&window, "p");
        window.step();
        assert_eq!(commands(&window), entry);
        set(&mut window);
        window.event(press(Key::Escape, true));
        window.step();
        assert!(!is_on(&window));
        assert_eq!(commands(&window), exit);
    }
}

/// Aucune touche ni aucun geste ne modifie : ni ce que l'on montre, ni ce qui est ouvert derrière.
#[test]
fn rien_ne_se_modifie_en_presentant() {
    let mut window = single();
    let core = at(&window, "SW-Core");
    click(&mut window, core, Modifiers::NONE);
    change(&mut window);
    settle(&mut window);
    let before = window.state().session().document().clone();
    enter(&mut window);
    let shown = |window: &Window| {
        let deck = window.state().presenting().unwrap().deck();
        deck.session().document().clone()
    };
    let first = shown(&window);
    for own in [
        Key::Delete,
        Key::Backspace,
        Key::F2,
        Key::Enter,
        Key::C,
        Key::V,
        Key::P,
    ] {
        window.event(press(own, true));
        window.event(press(own, false));
        window.step();
    }
    for letter in ["c", "/", "v", "p", "t"] {
        typed(&window, letter);
        window.step();
    }
    for own in [
        Key::Z,
        Key::Y,
        Key::D,
        Key::A,
        Key::G,
        Key::S,
        Key::N,
        Key::W,
        Key::O,
        Key::F,
    ] {
        window.key_press_modifiers(Modifiers::COMMAND, own);
        window.step();
    }
    window.event(Event::Copy);
    window.event(Event::Cut);
    window.event(Event::Paste("PC-900".to_owned()));
    window.step();
    let from = spot(&window, "SW-Core");
    drag(&mut window, from, from + vec2(90.0, 60.0));
    release(&mut window, from + vec2(90.0, 60.0));
    for _ in 0..2 {
        let place = spot(&window, "RT-Siege");
        click(&mut window, place, Modifiers::NONE);
    }
    let place = spot(&window, "RT-Siege");
    for pressed in [true, false] {
        window.event(button(PointerButton::Secondary, place, pressed));
        window.step();
    }
    settle(&mut window);
    assert!(is_on(&window));
    assert!(!egui::Popup::is_any_open(&window.ctx));
    assert_eq!(shown(&window), first);
    assert_eq!(window.state().tabs().all().len(), 1);
    assert_eq!(*window.state().session().document(), before);
    key(&mut window, Key::Escape);
    settle(&mut window);
    assert_eq!(*window.state().session().document(), before);
    // Ce qui était à annuler l'est toujours.
    undo(&mut window);
    assert_ne!(*window.state().session().document(), before);
}

/// Un glisser déplace la vue, comme la molette la grossit.
#[test]
fn glisser_et_la_molette_ne_changent_que_la_vue() {
    let mut window = presented([1280.0, 800.0]);
    let (from, before) = (pos2(80.0, 90.0), view(&window));
    drag(&mut window, from, from + vec2(60.0, 20.0));
    release(&mut window, from + vec2(60.0, 20.0));
    settle(&mut window);
    assert_eq!(view(&window).zoom, before.zoom);
    assert!((before.origin.x - view(&window).origin.x - 60.0 / before.zoom).abs() < 0.01);
    push(&mut window, "Zoom avant");
    assert!(view(&window).zoom > before.zoom);
    push(&mut window, "Tout voir");
    // Au dernier chiffre près : la place d'avant entre dans le calcul.
    let after = view(&window);
    assert_eq!(after.zoom, before.zoom);
    let by = (after.origin.x - before.origin.x, after.origin.y - before.origin.y);
    assert!(by.0.abs() < 1e-6 && by.1.abs() < 1e-6, "{by:?}");
}

/// Un nom en cours d'écriture est gardé, puis le plan se montre avec lui.
#[test]
fn une_saisie_est_gardee_avant_d_entrer() {
    let mut window = single();
    let core = at(&window, "SW-Core");
    for _ in 0..2 {
        click(&mut window, core, Modifiers::NONE);
    }
    window.step();
    letters(&mut window, "SW-Coeur");
    // Sans la souris, dont le clic suffirait à finir la saisie.
    bar_button(&window, OPEN).unwrap().click_accesskit();
    window.step();
    settle(&mut window);
    assert!(is_on(&window));
    let named = |session: &Session| session.document().devices()[0].name.clone();
    assert_eq!(named(window.state().session()), "SW-Coeur");
    let deck = window.state().presenting().unwrap().deck();
    assert_eq!(named(deck.session()), "SW-Coeur");
}

/// Une note en cours de frappe aussi ; et la présentation montre les notes, sans rien qui les change.
#[test]
fn une_note_s_ecrit_jusqu_a_la_presentation_et_s_y_montre() {
    let mut window = single();
    for (role, name) in [(Role::Button, "Texte"), (Role::MenuItem, "Info")] {
        window.get_by_role_and_label(role, name).click_accesskit();
        settle(&mut window);
    }
    letters(&mut window, "Prévenir l'accueil");
    bar_button(&window, OPEN).unwrap().click_accesskit();
    window.step();
    settle(&mut window);
    assert!(is_on(&window));
    assert_eq!(
        window.state().session().document().notes()[0].text,
        "Prévenir l'accueil"
    );
    let shows = |window: &Window, text: &str| {
        let mut shapes = window.output().shapes.iter();
        shapes.any(|own| matches!(&own.shape, Shape::Text(own) if own.galley.text() == text))
    };
    assert!(shows(&window, "Prévenir l'accueil"));
    window.key_press(Key::F2);
    window.run();
    assert!(window.query_by_role(Role::MultilineTextInput).is_none());
}

/// Dans un champ, « p » est une lettre.
#[test]
fn p_dans_un_champ_s_ecrit() {
    let mut window = paged([1280.0, 800.0]);
    seek(&mut window);
    window.event(press(Key::P, true));
    typed(&window, "p");
    window.step();
    assert!(!is_on(&window));
}

/// On part de la page que l'on regarde, et on la retrouve en sortant, même si l'on en a présenté une autre.
#[test]
fn on_presente_la_page_que_l_on_regarde() {
    let mut window = paged([1280.0, 800.0]);
    assert!(window.state_mut().session_mut().go_to_page(1));
    settle(&mut window);
    enter(&mut window);
    assert_eq!(page(&window), 1);
    assert!(has(&window, "Étage 1, 2/2") && has(&window, "Plan, 3 équipements"));
    key(&mut window, Key::ArrowLeft);
    settle(&mut window);
    assert_eq!(page(&window), 0);
    key(&mut window, Key::Escape);
    assert_eq!(window.state().session().page(), 1);
}

/// Un clic sur un renvoi mène à sa page, cadrée en entier. Le glisser ne fait que bouger le plan, et un clic ailleurs ne fait rien.
#[test]
fn un_renvoi_mene_a_sa_page() {
    let mut window = presented([1280.0, 800.0]);
    let at = exit(&window);
    window.event(Event::PointerMoved(at));
    window.run_steps(60);
    let cursor = window.output().platform_output.cursor_icon;
    assert_eq!(cursor, egui::CursorIcon::PointingHand);
    let hint = window.state().presenting().unwrap().deck().session().exit_hint(0);
    let hint = hint.unwrap();
    assert!(hint.contains("SW-Etage1") && hint.contains("Étage 1"), "{hint}");
    assert!(everything(&window).contains(&hint), "{hint}");

    let before = view(&window);
    for (to, pressed) in [(at, true), (at + vec2(80.0, 30.0), false)] {
        window.event(Event::PointerMoved(to));
        window.step();
        window.event(Event::PointerButton {
            pos: to,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        window.step();
    }
    settle(&mut window);
    assert_eq!(page(&window), 0);
    assert!(view(&window) != before, "le plan a glissé");
    let place = spot(&window, "RT-Siege");
    click(&mut window, place, Modifiers::NONE);
    settle(&mut window);
    assert_eq!(page(&window), 0);

    let place = exit(&window);
    click(&mut window, place, Modifiers::NONE);
    settle(&mut window);
    assert_eq!(page(&window), 1);
    assert!(has(&window, "Étage 1, 2/2"));
    let shown = view(&window);
    push(&mut window, "Tout voir");
    assert_eq!(view(&window).zoom, shown.zoom);
    // Le schéma ouvert, lui, n'a pas bougé.
    assert_eq!(window.state().session().page(), 0);
}

#[test]
fn les_pages_se_suivent_sans_faire_le_tour() {
    let mut window = presented([1280.0, 800.0]);
    assert!(has(&window, "Vue d'ensemble, 1/2"));
    assert!(
        bar_button(&window, texts::PREVIOUS)
            .unwrap()
            .accesskit_node()
            .is_disabled()
    );
    for (own, wanted) in [
        (Key::ArrowLeft, 0),
        (Key::ArrowRight, 1),
        (Key::ArrowRight, 1),
        (Key::PageUp, 0),
        (Key::PageDown, 1),
        (Key::Home, 0),
        (Key::End, 1),
    ] {
        key(&mut window, own);
        settle(&mut window);
        assert_eq!(page(&window), wanted, "{own:?}");
    }
    assert!(has(&window, "Étage 1, 2/2"));
    assert!(has(&window, "Étage 1, 2 sur 2. Échap pour quitter."));
    assert!(has(&window, "Plan, 3 équipements"));
    assert!(
        bar_button(&window, texts::NEXT)
            .unwrap()
            .accesskit_node()
            .is_disabled()
    );
    push(&mut window, texts::PREVIOUS);
    assert_eq!(page(&window), 0);
}

#[test]
fn le_nom_d_une_page_passe_une_seconde() {
    let mut window = presented([1280.0, 800.0]);
    let toast = |window: &Window| everything(window).lines().any(|line| line == "Étage 12 sur 2");
    assert!(!toast(&window));
    key(&mut window, Key::ArrowRight);
    while page(&window) == 0 {
        std::thread::sleep(Duration::from_millis(1));
        window.step();
    }
    assert!(toast(&window));
    window.run_steps(50);
    assert!(toast(&window));
    window.run_steps(15);
    assert!(!toast(&window));
}

#[test]
fn une_seule_page_n_a_ni_nom_ni_fleches() {
    let mut window = plain([1280.0, 800.0]);
    enter(&mut window);
    assert!(bar_button(&window, texts::NEXT).is_none());
    assert!(bar_button(&window, "Zoom arrière").is_some());
    key(&mut window, Key::ArrowRight);
    assert_eq!(page(&window), 0);
    key(&mut window, Key::Escape);
    // Sans équipement aussi.
    window.get_by_label("Nouveau schéma").click();
    settle(&mut window);
    enter(&mut window);
    assert!(has(&window, "Plan, aucun équipement"));
    key(&mut window, Key::Escape);
    assert!(!is_on(&window));
}

/// La légende a le clavier : Échap la ferme d'abord, et son bouton le prend.
#[test]
fn echap_ferme_d_abord_la_legende_qui_a_le_clavier() {
    let mut window = presented([1280.0, 800.0]);
    let wide = view(&window);
    let inside = |window: &Window| {
        let legend = area(window, "Légende");
        let focus = window.ctx.memory(|memory| memory.focused());
        let place = focus
            .and_then(|id| window.ctx.read_response(id))
            .map(|own| own.rect);
        place.is_some_and(|place| legend.contains(place.center()))
    };
    key(&mut window, Key::L);
    settle(&mut window);
    assert!(is_shown(&window, "Légende"));
    // Le plan se cadre à côté d'elle.
    assert_ne!(view(&window), wide);
    let own = window.state().presenting().unwrap().deck().session();
    for device in own.sheet().devices() {
        assert!(own.place(&device.id).unwrap().min.x > 256.0);
    }
    let mut tabs = 0;
    while !inside(&window) {
        key(&mut window, Key::Tab);
        tabs += 1;
        assert!(tabs < 20, "le clavier n'atteint pas la légende");
    }
    key(&mut window, Key::Escape);
    settle(&mut window);
    assert!(is_on(&window) && !is_shown(&window, "Légende"));
    assert_eq!(view(&window), wide);
    assert_eq!(focused(&window).as_deref(), Some(texts::LEGEND));
    // Ouverte, mais sans le clavier : Échap quitte.
    key(&mut window, Key::L);
    assert!(is_shown(&window, "Légende"));
    key(&mut window, Key::Escape);
    assert!(!is_on(&window));
}

/// Tab parcourt la barre, et les flèches changent quand même de page.
#[test]
fn la_barre_se_parcourt_au_clavier() {
    for (size, wanted) in [
        (
            [1280.0, 800.0],
            vec![
                texts::PREVIOUS,
                texts::NEXT,
                "Zoom arrière",
                "Zoom avant",
                "Tout voir",
                texts::LEGEND,
                texts::MASK,
                texts::QUIT,
            ],
        ),
        (
            [470.0, 540.0],
            vec![
                texts::PREVIOUS,
                texts::NEXT,
                "Tout voir",
                texts::LEGEND,
                texts::MASK,
                texts::QUIT,
            ],
        ),
    ] {
        let mut window = presented(size);
        for name in wanted {
            key(&mut window, Key::Tab);
            assert_eq!(focused(&window).as_deref(), Some(name), "{size:?}");
        }
        key(&mut window, Key::ArrowRight);
        settle(&mut window);
        assert_eq!(page(&window), 1);
        assert_eq!(focused(&window).as_deref(), Some(texts::QUIT));
        key(&mut window, Key::Enter);
        assert!(!is_on(&window), "{size:?}");
    }
}

/// Masquées, les adresses ne sont plus nulle part, bulles comprises, sur aucune page. Le schéma, lui, les garde.
#[test]
fn masquer_les_adresses_les_retire_de_tout_l_ecran() {
    // Le plan ne dessine pas encore les notes : un nom cite cette adresse de carte.
    let mut window = plain([1280.0, 800.0]);
    show_pages(&mut window, with_router(&format!("RT {CARD}")));
    enter(&mut window);
    let all = everything(&window);
    assert!(all.contains(ADDRESS) && all.contains(CARD), "{all}");
    let kept = view(&window);
    push(&mut window, texts::MASK);
    assert!(window.state().presenting().unwrap().deck().is_masked());
    assert_eq!(view(&window), kept);
    let check = |window: &Window, what: &str| {
        let all = everything(window);
        assert!(
            !all.contains("198.51") && !all.contains("02:00"),
            "{what} : {all}"
        );
    };
    check(&window, "page 1");
    assert!(everything(&window).contains("adresse masquée"));
    for own in [Key::ArrowLeft, Key::ArrowRight] {
        key(&mut window, own);
        settle(&mut window);
        check(&window, "page");
        let session = window.state().presenting().unwrap().deck().session();
        let names: Vec<String> = session
            .sheet()
            .devices()
            .iter()
            .map(|own| own.id.to_string())
            .collect();
        let leads = exit(&window);
        window.event(Event::PointerMoved(leads));
        window.run_steps(60);
        check(&window, "renvoi");
        for name in names {
            let place = spot(&window, &name);
            window.event(Event::PointerMoved(place));
            window.run_steps(60);
            check(&window, &name);
        }
    }
    key(&mut window, Key::Escape);
    settle(&mut window);
    assert_eq!(
        *window.state().session().document().devices()[0]
            .address
            .as_ref()
            .unwrap(),
        *ADDRESS
    );
    // Oublié à la sortie.
    enter(&mut window);
    assert!(!window.state().presenting().unwrap().deck().is_masked());
}

/// Les zones de la page se présentent, celles des autres non, et leur nom se masque comme le reste.
#[test]
fn les_zones_se_presentent_et_se_masquent() {
    use kyf_app::model::{Area, Extent};
    let zone = |name: &str, page: &str| {
        let size = Extent {
            width: 420.0,
            height: 300.0,
        };
        let mut area = Area::new(id(name), Position { x: 420.0, y: 80.0 }, size);
        area.name = format!("{name} {ADDRESS}");
        area.page = Some(id(page));
        area
    };
    let areas = vec![zone("Baie", "p1"), zone("Étage", "p2")];
    let mut window = plain([1280.0, 800.0]);
    show_pages(&mut window, two_pages().with_areas(areas).unwrap());
    enter(&mut window);
    let frame = |window: &Window| {
        let session = window.state().presenting().unwrap().deck().session();
        let place = session.place_of_area(&session.sheet().areas()[0]);
        let drawn = |own: &&egui::epaint::ClippedShape| {
            let Shape::Rect(own) = &own.shape else {
                return false;
            };
            let size = own.rect.size();
            (f64::from(size.x) - place.width()).abs() < 2.0
                && (f64::from(size.y) - place.height()).abs() < 2.0
        };
        window.output().shapes.iter().filter(drawn).count()
    };
    assert!(frame(&window) > 0);
    let all = everything(&window);
    assert!(
        all.contains(&format!("Baie {ADDRESS}")) && !all.contains("Étage 198"),
        "{all}"
    );
    push(&mut window, texts::MASK);
    let all = everything(&window);
    assert!(all.contains("Baie") && !all.contains("198.51"), "{all}");
    assert!(frame(&window) > 0);
    key(&mut window, Key::ArrowRight);
    settle(&mut window);
    assert_eq!(page(&window), 1);
    let all = everything(&window);
    assert!(!all.contains("Baie") && !all.contains("198.51"), "{all}");
    assert!(frame(&window) > 0);
}

/// Le nom de la page passe encore quand on masque : il ne garde pas l'adresse.
#[test]
fn le_nom_qui_passe_se_masque_aussi() {
    let whole = two_pages();
    let pages = [("p1", "Vue d'ensemble"), ("p2", "Étage 198.51.100.9")].map(|(own, name)| Page {
        id: id(own),
        name: name.to_owned(),
    });
    let (devices, links) = (whole.devices().to_vec(), whole.links().to_vec());
    let mut window = plain([1280.0, 800.0]);
    show_pages(
        &mut window,
        Document::paged("Siège", pages.into(), devices, links).unwrap(),
    );
    enter(&mut window);
    // Les deux pages se calculent d'abord des deux façons : la suite ne dépend pas de la vitesse de ce poste.
    push(&mut window, texts::MASK);
    push(&mut window, texts::MASK);
    key(&mut window, Key::ArrowRight);
    let toast = |window: &Window, name: &str| {
        let wanted = format!("{name}2 sur 2");
        everything(window).lines().any(|line| line == wanted)
    };
    assert!(toast(&window, "Étage 198.51.100.9"));
    let place = bar_button(&window, texts::MASK).unwrap().rect().center();
    click(&mut window, place, Modifiers::NONE);
    window.step();
    assert!(window.state().presenting().unwrap().deck().is_masked());
    assert!(toast(&window, "Étage adresse masquée"));
    assert!(!everything(&window).contains("198.51"));
}

/// La vue VLAN suit. Il en reste la pastille et le nom, à côté de la légende si elle est ouverte.
#[test]
fn le_vlan_suivi_reste_avec_sa_pastille_et_son_nom() {
    let mut window = paged([1280.0, 800.0]);
    window.state_mut().session_mut().follow(VlanId::new(30));
    settle(&mut window);
    enter(&mut window);
    let left = |window: &Window| {
        let texts = written(window);
        texts.iter().find(|(text, _)| text == "Téléphonie").unwrap().1.x
    };
    assert!(!is_shown(&window, "VLAN suivi"));
    let alone = left(&window);
    assert!(alone > 12.0 && alone < 100.0, "{alone}");
    key(&mut window, Key::ArrowRight);
    settle(&mut window);
    let deck = window.state().presenting().unwrap().deck();
    assert_eq!(deck.session().followed(), VlanId::new(30));
    key(&mut window, Key::L);
    settle(&mut window);
    assert_eq!(left(&window), alone + 244.0);
}

/// L'application sans lecteur d'écran : le harnais en a toujours un, et la barre resterait.
struct Silent {
    ctx: egui::Context,
    app: App,
    time: f64,
    size: [f32; 2],
    output: egui::FullOutput,
}

impl Silent {
    fn new(app: App, animation: f32) -> Self {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let size = [1280.0, 800.0];
        let mut silent = Self {
            ctx,
            app,
            time: 0.0,
            size,
            output: egui::FullOutput::default(),
        };
        let start = Instant::now();
        silent.live(0.5);
        // Après la première image : elle suit d'abord le réglage de ce Windows.
        let styles = silent.ctx.clone();
        styles.all_styles_mut(|style| style.animation_time = animation);
        while !silent.app.is_settled() {
            assert!(start.elapsed() < PATIENCE);
            std::thread::sleep(Duration::from_millis(1));
            silent.step(Vec::new());
        }
        silent.step(vec![Event::Text("p".to_owned())]);
        assert!(silent.app.presenting().is_some());
        silent
    }

    fn step(&mut self, events: Vec<Event>) {
        self.time += 1.0 / 60.0;
        let [width, height] = self.size;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(width, height))),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        self.output.textures_delta.clear();
        let app = &mut self.app;
        self.output = self.ctx.run_ui(input, |ui| {
            app.turn(ui.ctx());
            app.show(ui, None);
        });
    }

    fn live(&mut self, seconds: f32) {
        for _ in 0..(seconds * 60.0) as usize {
            self.step(Vec::new());
        }
    }

    /// Rien ne se peint : les images de la police ne servent à personne.
    fn forget(mut self) {
        self.output.textures_delta.clear();
    }

    /// L'encre de « Quitter », si la barre se voit.
    fn bar(&self) -> Option<f32> {
        let mut shapes = self.output.shapes.iter();
        shapes.find_map(|clipped| match &clipped.shape {
            Shape::Text(text) if text.galley.text() == texts::QUIT => {
                // egui rend la couleur même plus légère.
                Some(f32::from(text.fallback_color.a()) / 255.0)
            }
            _ => None,
        })
    }

    fn cursor(&self) -> egui::CursorIcon {
        self.output.platform_output.cursor_icon
    }
}

fn silent(animation: f32) -> Silent {
    Silent::new(App::with(Sample::Siege, "Carte d'essai".to_owned()), animation)
}

#[test]
fn la_barre_et_le_pointeur_s_effacent_apres_trois_secondes() {
    for animation in [0.0, 0.1] {
        let mut own = silent(animation);
        let place = pos2(300.0, 200.0);
        own.step(vec![Event::PointerMoved(place)]);
        own.live(2.8);
        assert_eq!(own.bar(), Some(1.0));
        assert_ne!(own.cursor(), egui::CursorIcon::None);
        // Windows redit la même place : ce n'est pas un mouvement.
        own.step(vec![Event::PointerMoved(place)]);
        let mut faded = 0;
        for _ in 0..40 {
            own.step(Vec::new());
            faded += usize::from(own.bar().is_some_and(|ink| ink < 1.0));
        }
        assert_eq!(
            (own.bar(), own.cursor()),
            (None, egui::CursorIcon::None),
            "{animation}"
        );
        // Sans animations, elle part d'un coup.
        assert_eq!(faded > 0, animation > 0.0);
        own.step(vec![Event::PointerMoved(place + vec2(3.0, 0.0))]);
        own.live(0.5);
        assert_eq!(own.bar(), Some(1.0));
        assert_ne!(own.cursor(), egui::CursorIcon::None);
        own.live(4.0);
        assert_eq!(own.bar(), None);
        own.step(vec![press(Key::Home, true)]);
        own.live(0.5);
        assert_eq!(own.bar(), Some(1.0));
        own.forget();
    }
}

#[test]
fn la_barre_reste_sous_le_pointeur_et_sous_le_clavier() {
    let mut own = silent(0.0);
    own.step(vec![Event::PointerMoved(pos2(640.0, 766.0))]);
    own.live(5.0);
    assert_eq!(own.bar(), Some(1.0));
    own.step(vec![Event::PointerMoved(pos2(300.0, 200.0))]);
    own.step(vec![press(Key::Tab, true)]);
    own.live(5.0);
    assert_eq!(own.bar(), Some(1.0));
    own.forget();
}

/// Un lecteur d'écran lit la barre : elle ne s'en va pas.
#[test]
fn avec_un_lecteur_d_ecran_la_barre_reste() {
    let mut window = presented([1280.0, 800.0]);
    window.event(Event::PointerMoved(pos2(300.0, 200.0)));
    window.run_steps(400);
    window.get_by_role_and_label(Role::Button, texts::QUIT);
}

/// Tout tient dans la fenêtre, à toutes les tailles, et le plan entier au-dessus de la barre.
#[test]
fn la_barre_et_le_plan_tiennent_a_toutes_les_tailles() {
    for size in SIZES {
        let mut window = presented(size);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size.into());
        for _ in 0..2 {
            let bar = area(&window, texts::BAR);
            assert!(screen.contains_rect(bar), "{size:?} {bar:?}");
            assert_eq!((bar.height(), screen.bottom() - bar.bottom()), (44.0, 12.0));
            assert!((bar.center().x - screen.center().x).abs() <= 1.0);
            let quit = window.get_by_role_and_label(Role::Button, texts::QUIT).rect();
            assert!(bar.contains_rect(quit), "{size:?}");
            let session = window.state().presenting().unwrap().deck().session();
            assert!(session.view().zoom <= 2.0);
            for device in session.sheet().devices() {
                let place = session.place(&device.id).unwrap();
                assert!(place.max.y as f32 <= bar.top() && place.min.y >= 0.0, "{size:?}");
            }
            assert_eq!(bar_button(&window, "Zoom avant").is_some(), size[0] >= 860.0);
            key(&mut window, Key::ArrowRight);
            settle(&mut window);
        }
    }
}

/// Changé ailleurs pendant ce temps : une phrase cinq secondes, puis la question à la sortie. Rien n'est décidé entre les deux.
#[test]
fn un_fichier_change_ailleurs_attend_la_sortie() {
    let mut bench = Bench::with(builder(Theme::Light, [1280.0, 800.0], 1.0), Sample::Empty);
    let path = bench.file("Siege.kyftopo", template(0));
    bench.open(&[&path]);
    enter(&mut bench.window);
    let other = bench.file("autre.kyftopo", template(1));
    once_free(|| std::fs::copy(&other, &path));
    bench.change();
    let phrase = format!("{} {}", texts::CONFLICT.0, texts::CONFLICT.1);
    bench.until("la phrase", |window| has(window, &phrase));
    let is_asked = |window: &Window| {
        let mut nodes = window.root().children_recursive();
        nodes.any(|node| node.accesskit_node().role() == Role::AlertDialog)
    };
    wait(&mut bench.window, 4.5);
    assert!(has(&bench.window, &phrase));
    wait(&mut bench.window, 1.0);
    assert!(!has(&bench.window, &phrase));
    wait(&mut bench.window, 15.0);
    assert!(is_on(&bench.window) && !is_asked(&bench.window));
    // Ni le nom du fichier ni son dossier ne se montrent.
    assert!(!everything(&bench.window).contains("Siege.kyftopo"));
    assert!(!everything(&bench.window).contains(PREFIX));
    assert_eq!(read(&path), template(1));
    bench.window.event(press(Key::Escape, true));
    bench.window.step();
    bench.window.step();
    bench.window.step();
    assert!(!is_on(&bench.window) && is_asked(&bench.window));
    assert_eq!(read(&path), template(1));
}

/// Un autre programme change le fichier pendant que l'on montre un détail : tant qu'un équipement se voit, le plan ne bouge pas. Même si
/// les pages changent d'ordre.
#[test]
fn un_schema_relu_garde_la_vue_choisie() {
    let mut bench = Bench::with(builder(Theme::Light, [1280.0, 800.0], 1.0), Sample::Empty);
    let whole = two_pages();
    let path = bench.file("Siege.kyftopo", whole.clone());
    bench.open(&[&path]);
    enter(&mut bench.window);
    for _ in 0..3 {
        push(&mut bench.window, "Zoom avant");
    }
    let own = view(&bench.window);
    for (turn, swaps) in [false, true].into_iter().enumerate() {
        let (mut devices, mut pages) = (whole.devices().to_vec(), whole.pages().to_vec());
        let name = format!("SRV-{turn}");
        devices[2].name.clone_from(&name);
        if swaps {
            pages.swap(0, 1);
        }
        let changed = Document::paged("Siège", pages, devices, whole.links().to_vec()).unwrap();
        let other = bench.file(&format!("autre-{turn}.kyftopo"), changed);
        once_free(|| std::fs::copy(&other, &path));
        bench.until("le schéma relu", |window| {
            let deck = window.state().presenting().unwrap().deck();
            let devices = deck.session().document().devices();
            deck.page() == usize::from(swaps) && devices.iter().any(|device| device.name == name)
        });
        settle(&mut bench.window);
        assert_eq!(view(&bench.window), own, "{turn}");
    }
}

/// Tant que l'on voit tout le plan, un schéma relu se cadre : ce qu'il a de neuf se voit aussi.
#[test]
fn un_schema_relu_se_voit_en_entier_si_l_on_voyait_tout() {
    let mut bench = Bench::with(builder(Theme::Light, [1280.0, 800.0], 1.0), Sample::Empty);
    let whole = one_page();
    let path = bench.file("Siege.kyftopo", whole.clone());
    bench.open(&[&path]);
    enter(&mut bench.window);
    let mut devices = whole.devices().to_vec();
    let far = Position {
        x: 2_500.0,
        y: 1_200.0,
    };
    devices.push(Device::new(id("loin"), "switch", "SW-Loin", far));
    let changed = Document::new("Siège", devices, whole.links().to_vec()).unwrap();
    let other = bench.file("autre.kyftopo", changed);
    once_free(|| std::fs::copy(&other, &path));
    bench.until("le schéma relu", |window| {
        let deck = window.state().presenting().unwrap().deck();
        deck.session().document().devices().len() == whole.devices().len() + 1
    });
    settle(&mut bench.window);
    let bar = area(&bench.window, texts::BAR);
    let screen = egui::Rect::from_min_max(egui::Pos2::ZERO, pos2(1280.0, bar.top()));
    for name in ["SW-Core", "loin"] {
        assert!(screen.contains(spot(&bench.window, name)), "{name}");
    }
}

/// Plus aucun équipement ne se voit dans la vue choisie : le schéma relu se cadre de nouveau. Le même schéma, masqué, garde la vue.
#[test]
fn un_schema_relu_se_cadre_de_nouveau() {
    let mut bench = Bench::with(builder(Theme::Light, [1280.0, 800.0], 1.0), Sample::Empty);
    let path = bench.file("Siege.kyftopo", one_page());
    bench.open(&[&path]);
    enter(&mut bench.window);
    push(&mut bench.window, "Zoom avant");
    let own = view(&bench.window);
    push(&mut bench.window, texts::MASK);
    assert!(bench.window.state().presenting().unwrap().deck().is_masked());
    assert_eq!(view(&bench.window), own);
    let far = (0..12).map(|rank| {
        let place = Position {
            x: 9_000.0 + 300.0 * f64::from(rank),
            y: 7_000.0,
        };
        Device::new(id(&format!("n{rank}")), "switch", format!("SW-{rank}"), place)
    });
    let far = Document::new("Siège", far.collect(), Vec::new()).unwrap();
    let other = bench.file("autre.kyftopo", far);
    once_free(|| std::fs::copy(&other, &path));
    bench.until("le schéma relu", |window| {
        let deck = window.state().presenting().unwrap().deck();
        deck.session().document().devices().len() == 12
    });
    let bar = area(&bench.window, texts::BAR);
    let screen = egui::Rect::from_min_max(egui::Pos2::ZERO, pos2(1280.0, bar.top()));
    for rank in 0..12 {
        let place = spot(&bench.window, &format!("n{rank}"));
        assert!(screen.contains(place), "{rank} {place:?}");
    }
    let shown = view(&bench.window);
    push(&mut bench.window, "Tout voir");
    let whole = view(&bench.window);
    assert_eq!(shown.zoom, whole.zoom);
    // Au dernier chiffre près : la place d'avant entre dans le calcul.
    assert!((shown.origin.x - whole.origin.x).abs() < 1e-6 && (shown.origin.y - whole.origin.y).abs() < 1e-6);
}

/// Le disque refuse : l'écran n'en dit rien, et la sortie le dit.
#[test]
fn un_disque_qui_refuse_se_dit_a_la_sortie() {
    let mut bench = Bench::with(builder(Theme::Light, [1280.0, 800.0], 1.0), Sample::Empty);
    let path = bench.file("Siege.kyftopo", template(0));
    bench.open(&[&path]);
    enter(&mut bench.window);
    let calm = everything(&bench.window);
    bench.cut.store(true, Ordering::Relaxed);
    bench.change();
    wait(&mut bench.window, 1.0);
    bench.until("le refus", |window| {
        matches!(state(window), State::Trouble(..) | State::Unkept)
    });
    wait(&mut bench.window, 2.0);
    assert_eq!(everything(&bench.window), calm);
    bench.window.event(press(Key::Escape, true));
    bench.window.step();
    settle(&mut bench.window);
    assert!(matches!(state(&bench.window), State::Trouble(..) | State::Unkept));
    assert_ne!(tabs(&bench.window), ["Siege, onglet 1 sur 1, enregistré"]);
}

/// Un fichier ouvert depuis Windows attend la sortie : le public ne voit que ce que l'on présente.
#[test]
fn un_fichier_ouvert_depuis_windows_attend_la_sortie() {
    let mut bench = listening();
    let one = bench.file("A.kyftopo", template(0));
    let two = bench.file("B.kyftopo", template(1));
    bench.open(&[&one]);
    enter(&mut bench.window);
    hand(&bench.folder.folders(), &[&two]);
    called(&mut bench);
    wait(&mut bench.window, 2.0);
    assert!(is_on(&bench.window));
    assert_eq!(bench.names(), ["A"]);
    key(&mut bench.window, Key::Escape);
    bench.until("ouvrir", |window| shown(window) == "B");
}

/// Un fichier déposé pendant que l'on présente s'ouvre à la sortie, comme celui d'un second lancement.
#[test]
fn un_fichier_depose_attend_la_sortie() {
    let mut bench = Bench::with(builder(Theme::Light, [1280.0, 800.0], 1.0), Sample::Empty);
    let one = bench.file("A.kyftopo", template(0));
    let two = bench.file("B.kyftopo", template(1));
    bench.open(&[&one]);
    enter(&mut bench.window);
    let calm = everything(&bench.window);
    let dropped = Arc::new(importing::Dropped(two));
    bench.window.input_mut().dropped_files.push(dropped);
    bench.window.step();
    wait(&mut bench.window, 2.0);
    assert!(is_on(&bench.window));
    assert_eq!(bench.names(), ["A"]);
    assert_eq!(everything(&bench.window), calm);
    key(&mut bench.window, Key::Escape);
    bench.until("ouvrir", |window| shown(window) == "B");
    assert_eq!(bench.names(), ["A", "B"]);
}

/// L'enregistrement automatique et les copies de reprise ne s'arrêtent pas.
#[test]
fn l_enregistrement_continue_en_presentant() {
    let mut bench = Bench::with(builder(Theme::Light, [1280.0, 800.0], 1.0), Sample::Empty);
    let path = bench.file("Siege.kyftopo", template(0));
    bench.open(&[&path]);
    bench.change();
    let work = bench.window.state().session().document().clone();
    enter(&mut bench.window);
    bench.until("l'enregistrement", |window| state(window) == State::Saved);
    assert!(is_on(&bench.window));
    assert_eq!(read(&path), work);
}

/// La croix de Windows ou Alt+F4 : la présentation s'arrête, et la fermeture suit son cours.
#[test]
fn fermer_la_fenetre_rend_d_abord_la_fenetre() {
    let mut window = single();
    enter(&mut window);
    change(&mut window);
    crate::modify::ask_to_close(&mut window);
    window.step();
    window.step();
    assert!(!is_on(&window));
}

#[cfg(windows)]
mod images {
    use super::*;
    use kyf_desktop::theme::Palette;
    use std::sync::PoisonError;

    type Act = fn(&mut Window);

    /// La barre se peint vraiment, dans chaque thème. Avec `KYFTOPO_CAPTURES`, chaque écran se peint à toutes les tailles, et les images se
    /// gardent pour être regardées : c'est long.
    #[test]
    fn la_presentation_se_peint_dans_les_trois_themes() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from);
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        let scenes: [(&str, Act); 5] = [
            ("1-plan", |_| {}),
            ("2-page", |window| {
                key(window, Key::ArrowRight);
                while page(window) == 0 {
                    std::thread::sleep(Duration::from_millis(1));
                    window.step();
                }
                window.step();
            }),
            ("3-legende-vlan-masque", |window| {
                key(window, Key::Escape);
                window.state_mut().session_mut().follow(VlanId::new(30));
                settle(window);
                enter(window);
                push(window, texts::MASK);
                key(window, Key::L);
                window.event(Event::PointerGone);
                settle(window);
            }),
            ("6-renvoi", |window| {
                let at = exit(window);
                window.event(Event::PointerMoved(at));
                window.run_steps(60);
            }),
            ("4-clavier", |window| {
                for _ in 0..3 {
                    key(window, Key::Tab);
                }
            }),
        ];
        for (tone, theme, is_high) in [
            ("clair", Theme::Light, false),
            ("fonce", Theme::Dark, false),
            ("contraste", Theme::Dark, true),
        ] {
            let sizes = if folder.is_some() { &SIZES[..] } else { &SIZES[..1] };
            for &size in sizes {
                let keep = |window: &mut Window, name: &str| {
                    let image = window.render().unwrap();
                    let surface = Palette::now(&window.ctx).surface;
                    let bar = area(window, texts::BAR);
                    let inside = image.get_pixel(bar.left() as u32 + 3, bar.center().y as u32);
                    assert_eq!(inside.0[..3], surface.to_array()[..3], "{name} {size:?} {tone}");
                    if let Some(folder) = &folder {
                        std::fs::create_dir_all(folder).unwrap();
                        let file = format!("{name}-{:.0}-{tone}.png", size[0]);
                        image.save(folder.join(file)).unwrap();
                    }
                };
                let dress = |window: &mut Window| {
                    window.state_mut().draw_window(true);
                    theme::set_contrast(&window.ctx, is_high);
                };
                for (name, act) in scenes {
                    let mut window = build(builder(theme, size, 1.0).wgpu(), Sample::Siege);
                    dress(&mut window);
                    show_pages(&mut window, two_pages());
                    enter(&mut window);
                    act(&mut window);
                    keep(&mut window, name);
                }
                if folder.is_none() {
                    continue;
                }
                let mut bench = Bench::with(builder(theme, size, 1.0).wgpu(), Sample::Empty);
                dress(&mut bench.window);
                let path = bench.file("Siege.kyftopo", one_page());
                bench.open(&[&path]);
                enter(&mut bench.window);
                let other = bench.file("autre.kyftopo", template(1));
                once_free(|| std::fs::copy(&other, &path));
                bench.change();
                bench.until("la phrase", |window| {
                    everything(window).contains(texts::CONFLICT.0)
                });
                keep(&mut bench.window, "5-change-ailleurs");
            }
        }
    }
}
