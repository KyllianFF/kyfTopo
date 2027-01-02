//! L'en-tête du tiroir : le cadre du statut, le nom qui s'écrit sur place, l'adresse qui se copie ; puis les onglets et les marges.

use super::add::message;
use super::modify::{at, click, focused};
use super::page_list::{open_list, row};
use super::ports::{click_on, id, key, view};
use super::properties::{
    DRAWER, alt_enter, device, is_open, retype, said, show, sized, tab, title, undo, wide,
};
use super::*;
use kyf_app::details;
use kyf_app::{Command, PageCommand};
use kyf_desktop::theme::Palette;

const TITLE: &str = "Nouveau nom";
const RENAME: &str = "Changer le nom";
const COPY: &str = "Copier 10.0.99.1";
const MORE: &str = "Actions sur l'équipement";

/// Les textes peints à cette image, et où ils commencent.
fn painted(window: &Window) -> Vec<(String, egui::Pos2)> {
    fn add(shape: &Shape, all: &mut Vec<(String, egui::Pos2)>) {
        match shape {
            Shape::Vec(own) => own.iter().for_each(|shape| add(shape, all)),
            Shape::Text(own) => all.push((own.galley.text().to_owned(), own.pos)),
            _ => {}
        }
    }
    let mut all = Vec::new();
    for shape in &window.output().shapes {
        add(&shape.shape, &mut all);
    }
    all
}

/// Où ce texte est peint dans le tiroir.
#[track_caller]
fn spot(window: &Window, text: &str) -> egui::Pos2 {
    let drawer = area(window, DRAWER);
    let all = painted(window);
    let own = all.iter().find(|(own, at)| own == text && drawer.contains(*at));
    assert!(own.is_some(), "{text} : {all:?}");
    own.unwrap().1
}

/// Les rectangles de ce tiroir dont le fond ou le bord a cette couleur.
fn tinted(window: &Window, color: egui::Color32) -> Vec<egui::Rect> {
    let shapes = window.output().shapes.iter();
    let own = shapes.filter_map(|shape| match &shape.shape {
        Shape::Rect(own) if own.fill == color || own.stroke.color == color => Some(own.rect),
        _ => None,
    });
    own.collect()
}

fn palette(window: &Window) -> Palette {
    Palette::now(&window.ctx)
}

fn put_status(window: &mut Window, name: &str, status: &str) {
    let rank = details::STATUSES
        .iter()
        .position(|(_, own)| *own == status)
        .unwrap();
    let command = Command::SetDetail {
        objects: vec![id(window, name)],
        detail: details::Detail::Status(details::STATUSES[rank].0),
    };
    window.state_mut().session_mut().play(&command).unwrap();
    settle(window);
}

/// Au clavier, sur le nom de l'en-tête.
fn on_name(window: &mut Window) {
    window.get_by_label(RENAME).focus();
    window.run();
    assert_eq!(focused(window).as_deref(), Some(RENAME));
}

fn copied(window: &Window) -> Option<String> {
    let commands = &window.output().platform_output.commands;
    commands.iter().find_map(|command| match command {
        egui::OutputCommand::CopyText(text) => Some(text.clone()),
        _ => None,
    })
}

/// Les onglets du tiroir, sans ceux de la barre de titre.
fn tabs(window: &Window) -> Vec<egui::Rect> {
    let drawer = area(window, DRAWER);
    let all = window.query_all_by_role(Role::Tab).map(|tab| tab.rect());
    all.filter(|tab| drawer.contains_rect(*tab)).collect()
}

/// Le cadre et un mot disent le statut. Le vert reste dans le tiroir, dans les trois thèmes.
#[test]
fn le_cadre_de_l_image_dit_le_statut() {
    for (theme, contrast) in [(Theme::Light, false), (Theme::Dark, false), (Theme::Dark, true)] {
        let app = App::with(Sample::Siege, "Carte d'essai".to_owned());
        let mut window = fresh(builder(theme, [1280.0, 800.0], 1.0), app);
        theme::set_contrast(&window.ctx, contrast);
        settle(&mut window);
        show(&mut window, "SW-Core");
        for (_, word) in details::STATUSES {
            put_status(&mut window, "SW-Core", word);
            let frame = window.get_by_role_and_label(Role::Image, word).rect();
            assert_eq!(frame.size(), vec2(36.0, 36.0), "{word}");
            let green = tinted(&window, palette(&window).running);
            let drawer = area(&window, DRAWER);
            assert!(green.iter().all(|own| drawer.contains_rect(*own)), "{green:?}");
            let has = green.iter().any(|own| own.size() == frame.size());
            assert_eq!(has, word == "En service", "{word}");
        }
    }
}

/// Un clic sur le nom l'ouvre sur place : Entrée le garde d'un seul pas, Échap rend l'ancien et laisse le tiroir.
#[test]
fn le_nom_s_ecrit_dans_l_en_tete() {
    let mut window = wide();
    show(&mut window, "SW-Core");
    let before = (spot(&window, "SW-Core"), spot(&window, "10.0.99.1/24"));
    let name = window.get_by_label(RENAME).rect().center();
    click(&mut window, name, Modifiers::NONE);
    window.run();
    assert_eq!(focused(&window).as_deref(), Some(TITLE));
    // Rien ne bouge en s'ouvrant.
    assert_eq!(spot(&window, "10.0.99.1/24"), before.1);
    assert!((spot(&window, "SW-Core") - before.0).length() <= 1.0);

    retype(&mut window, "SW-Autre");
    key(&mut window, Key::Escape);
    settle(&mut window);
    assert!(is_open(&window) && window.query_by_label(TITLE).is_none());
    assert_eq!(device(&window, "SW-Core").name, "SW-Core");
    assert_eq!(focused(&window).as_deref(), Some(RENAME));

    // Entrée l'ouvre aussi. Échap sans rien taper ne ferme que lui.
    key(&mut window, Key::Enter);
    assert_eq!(focused(&window).as_deref(), Some(TITLE));
    key(&mut window, Key::Escape);
    settle(&mut window);
    assert!(is_open(&window) && window.query_by_label(TITLE).is_none());

    key(&mut window, Key::Enter);
    retype(&mut window, "SW-Autre");
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert!(title(&window).starts_with("SW-Autre, "), "{}", title(&window));
    assert!(window.query_by_label(TITLE).is_none());
    assert_eq!(focused(&window).as_deref(), Some(RENAME));
    undo(&mut window);
    assert!(title(&window).starts_with("SW-Core, "), "{}", title(&window));
}

/// Un nom vide est refusé là où il se tape, comme dans le champ « Nom ».
#[test]
fn un_nom_vide_est_refuse_dans_l_en_tete() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut window = sized(size, Sample::Siege);
        let own = id(&window, "SW-Core");
        window.state_mut().session_mut().select(Some(own));
        alt_enter(&mut window);
        on_name(&mut window);
        key(&mut window, Key::F2);
        retype(&mut window, "");
        key(&mut window, Key::Enter);
        settle(&mut window);
        assert_eq!(focused(&window).as_deref(), Some(TITLE), "{size:?}");
        assert!(!said(&window, TITLE).is_empty(), "{size:?}");
        assert_eq!(device(&window, "SW-Core").name, "SW-Core");
        key(&mut window, Key::Escape);
        settle(&mut window);
        assert!(
            is_open(&window) && window.query_by_label(TITLE).is_none(),
            "{size:?}"
        );
    }
}

/// F2 sur le nom de l'en-tête l'écrit là, et la lettre qui suit est pour lui. Ailleurs, F2 reste au plan.
#[test]
fn f2_n_ecrit_dans_l_en_tete_que_depuis_son_nom() {
    let mut window = wide();
    show(&mut window, "SW-Core");
    on_name(&mut window);
    window.key_press(Key::F2);
    typed(&window, "a");
    window.run();
    assert_eq!(focused(&window).as_deref(), Some(TITLE));
    let node = window.get_by_role_and_label(Role::TextInput, TITLE);
    assert_eq!(node.accesskit_node().value().as_deref(), Some("a"));
    key(&mut window, Key::Escape);

    let mut window = wide();
    show(&mut window, "SW-Core");
    window.get_by_label(MORE).focus();
    window.run();
    key(&mut window, Key::F2);
    assert!(window.query_by_label(TITLE).is_none());
    assert_eq!(focused(&window).as_deref(), Some("Nom de l'équipement"));
}

/// Un nom long passe à la ligne : rien n'est coupé, et l'adresse reste.
#[test]
fn un_nom_long_passe_a_la_ligne() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut window = sized(size, Sample::Siege);
        let own = id(&window, "SW-Core");
        let long = "Commutateur de la salle des serveurs, "
            .repeat(3)
            .trim_end_matches(", ")
            .to_owned();
        let command = Command::Rename {
            device: own.clone(),
            name: long.clone(),
        };
        window.state_mut().session_mut().play(&command).unwrap();
        window.state_mut().session_mut().select(Some(own));
        alt_enter(&mut window);
        let name = spot(&window, &long);
        let button = window.get_by_label(RENAME).rect();
        assert!(button.height() > 2.0 * 19.0, "{size:?} {button:?}");
        assert!(
            button.right() <= window.get_by_label(MORE).rect().left(),
            "{size:?}"
        );
        let address = spot(&window, "10.0.99.1/24");
        assert!(address.y >= name.y + 2.0 * 19.0, "{size:?}");
        assert!(tabs(&window)[0].top() > address.y + 15.0, "{size:?}");
    }
}

/// « Copier » donne l'adresse sans son masque, et « Copié » se lit une seconde et demie sans rien déplacer.
#[test]
fn l_adresse_se_copie_sans_son_masque() {
    for freeze in [false, true] {
        let mut window = wide();
        show(&mut window, "SW-Core");
        window.state_mut().session_mut().freeze(freeze);
        settle(&mut window);
        let before = (spot(&window, "10.0.99.1/24"), window.get_by_label(MORE).rect());
        window.get_by_label(COPY).focus();
        window.run();
        // La touche s'enfonce, sans se relâcher : chacune a son image.
        window.event(Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        window.step();
        assert_eq!(copied(&window).as_deref(), Some("10.0.99.1"), "{freeze}");
        window.step();
        spot(&window, "Copié");
        assert_eq!(
            message(&window).matches("Copié").count(),
            1,
            "{}",
            message(&window)
        );
        let after = (spot(&window, "10.0.99.1/24"), window.get_by_label(MORE).rect());
        assert_eq!(before, after);
        window.run_steps(70);
        spot(&window, "Copié");
        window.run_steps(30);
        assert!(!painted(&window).iter().any(|(text, _)| text == "Copié"));
        assert!(!message(&window).contains("Copié"));
    }
}

/// « DHCP » n'est pas une adresse : il se lit, mais ne se copie pas.
#[test]
fn ce_qui_n_est_pas_une_adresse_ne_se_copie_pas() {
    let mut window = wide();
    show(&mut window, "SW-Core");
    let command = Command::SetAddress {
        device: id(&window, "SW-Core"),
        port: None,
        address: "DHCP".to_owned(),
    };
    window.state_mut().session_mut().play(&command).unwrap();
    settle(&mut window);
    spot(&window, "DHCP");
    let all = window.query_all_by_role(Role::Button);
    let names = all.filter_map(|node| node.accesskit_node().label());
    assert!(!names.into_iter().any(|name| name.starts_with("Copier ")));
}

/// « Centrer sur la vue » met l'équipement au milieu de ce que le tiroir et les barres laissent, sans changer le zoom ni le schéma.
#[test]
fn centrer_met_l_equipement_au_milieu() {
    for size in [[470.0, 700.0], [1280.0, 800.0], [3440.0, 1440.0]] {
        for freeze in [false, true] {
            let mut window = sized(size, Sample::Siege);
            let own = id(&window, "PC-101");
            window.state_mut().session_mut().select(Some(own));
            alt_enter(&mut window);
            window.state_mut().session_mut().freeze(freeze);
            settle(&mut window);
            let (zoom, document) = (view(&window).zoom, window.state().session().document().clone());
            window.get_by_label(MORE).click();
            window.run();
            window.get_by_label("Centrer sur la vue").click();
            window.run();
            settle(&mut window);
            let (drawer, all) = (area(&window, DRAWER), window.ctx.content_rect());
            let icon = at(&window, "PC-101");
            if size[0] < 620.0 {
                assert!((icon.x - all.center().x).abs() < 2.0, "{size:?} {icon:?}");
                assert!(icon.y < drawer.top() - 20.0, "{size:?} {icon:?}");
            } else {
                // Entre le bord gauche et le tiroir.
                let middle = drawer.left() / 2.0;
                assert!((icon.x - middle).abs() < 10.0, "{size:?} {icon:?} {middle}");
            }
            assert_eq!(view(&window).zoom, zoom);
            assert_eq!(window.state().session().document(), &document);
        }
    }
}

/// En lecture seule, le nom se lit et ne s'ouvre pas.
#[test]
fn en_lecture_seule_le_nom_ne_s_ouvre_pas() {
    let mut window = wide();
    show(&mut window, "SW-Core");
    window.state_mut().session_mut().freeze(true);
    settle(&mut window);
    assert!(window.query_by_label(RENAME).is_none());
    let name = spot(&window, "SW-Core") + vec2(10.0, 8.0);
    click(&mut window, name, Modifiers::NONE);
    window.run();
    assert!(window.query_by_label(TITLE).is_none());
}

/// F2 à l'image où le schéma passe en lecture seule : le nom ne s'ouvre pas de lui-même au retour.
#[test]
fn f2_ne_survit_pas_a_la_lecture_seule() {
    let mut window = wide();
    show(&mut window, "SW-Core");
    on_name(&mut window);
    window.state_mut().session_mut().freeze(true);
    window.event(Event::Key {
        key: Key::F2,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    window.step();
    settle(&mut window);
    window.state_mut().session_mut().freeze(false);
    settle(&mut window);
    assert!(window.query_by_label(RENAME).is_some());
    assert!(window.query_by_label(TITLE).is_none());
}

/// Partir en pleine frappe garde le nom, d'un seul pas.
#[test]
fn partir_en_pleine_frappe_garde_le_nom() {
    type Act = fn(&mut Window);
    let nothing: Act = |_| {};
    let leaves: [(&str, Act, Act); 5] = [
        ("Tab", |window| key(window, Key::Tab), nothing),
        ("onglet", |window| tab(window, "Ports"), nothing),
        ("équipement", |window| click_on(window, "FW-1"), nothing),
        (
            "schéma",
            |window| window.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Tab),
            |window| window.key_press_modifiers(Modifiers::COMMAND, Key::Tab),
        ),
        (
            "page",
            |window| {
                // Dans un champ, Ctrl+Page suivante ne fait rien : on passe par la liste.
                open_list(window);
                let place = row(window, "Page 2").center();
                click(window, place, Modifiers::NONE);
                window.run();
                assert_eq!(window.state().session().page(), 1);
            },
            nothing,
        ),
    ];
    for (name, leave, back) in leaves {
        let mut window = sized([1280.0, 800.0], Sample::Empty);
        start_model(&mut window, Sample::Siege);
        start_model(&mut window, Sample::Siege);
        settle(&mut window);
        let other = Command::Pages(PageCommand::Show {
            objects: vec![id(&window, "PC-101")],
            from: 0,
            on: None,
        });
        let session = window.state_mut().session_mut();
        session.play(&other).unwrap();
        session.go_to_page(0);
        settle(&mut window);
        let before = window.state().session().document().clone();
        show(&mut window, "SW-Core");
        on_name(&mut window);
        key(&mut window, Key::F2);
        retype(&mut window, "SW-Autre");
        leave(&mut window);
        window.run();
        settle(&mut window);
        if name == "schéma" {
            let all = window.state().session().document().devices();
            assert!(all.iter().all(|device| device.name != "SW-Autre"), "{name}");
        }
        back(&mut window);
        window.run();
        settle(&mut window);
        assert!(window.query_by_label(TITLE).is_none(), "{name}");
        let session = window.state_mut().session_mut();
        let names = session.document().devices().iter().map(|device| &*device.name);
        assert_eq!(names.filter(|own| *own == "SW-Autre").count(), 1, "{name}");
        session.undo().unwrap();
        assert_eq!(*session.document(), before, "{name}");
    }
}

/// 360 de large, des marges de 16 et des onglets qui se partagent la largeur ; en bas de la fenêtre, 12 et des onglets serrés à gauche.
#[test]
fn les_marges_et_les_onglets_suivent_la_place() {
    for (size, margin) in [([470.0, 540.0], 12.0), ([1280.0, 800.0], 16.0)] {
        let mut window = sized(size, Sample::Siege);
        let own = id(&window, "SW-Core");
        window.state_mut().session_mut().select(Some(own));
        alt_enter(&mut window);
        let drawer = area(&window, DRAWER);
        let fields = tinted(&window, palette(&window).field);
        let whole = fields.iter().filter(|field| {
            // En bas, la barre de défilement a sa place à droite.
            let end = drawer.right() - margin - if size[0] < 620.0 { 12.0 } else { 0.0 };
            (field.left(), field.right()) == (drawer.left() + margin, end)
        });
        assert!(whole.count() > 0, "{size:?} {fields:?}");
        let tabs = tabs(&window);
        assert_eq!(tabs.len(), 4);
        let gaps: Vec<f32> = tabs
            .windows(2)
            .map(|two| two[1].left() - two[0].right())
            .collect();
        let (least, most) = gaps.iter().fold((f32::MAX, 0.0), |(a, b): (f32, f32), gap| {
            (a.min(*gap), b.max(*gap))
        });
        assert!(most - least < 1.0 && least >= 0.0, "{size:?} {gaps:?}");
        let end = drawer.right() - tabs[3].right();
        assert_eq!(end < 12.0, size[0] > 620.0, "{size:?} {end}");
        if size[0] > 620.0 {
            assert_eq!(drawer.width(), 360.0);
        }
    }
}

/// L'en-tête et les onglets restent en haut quand le corps défile.
#[test]
fn l_en_tete_et_les_onglets_ne_defilent_pas() {
    let mut window = sized([1280.0, 540.0], Sample::Siege);
    show(&mut window, "SW-Core");
    tab(&mut window, "Inventaire");
    let places = |window: &Window| {
        let tab = window.query_all_by_role(Role::Tab).last().unwrap().rect();
        (spot(window, "SW-Core"), tab)
    };
    let before = places(&window);
    let field = window.get_by_label("Site").rect().top();
    window.event(Event::PointerMoved(area(&window, DRAWER).center()));
    window.event(Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        delta: vec2(0.0, -30.0),
        phase: TouchPhase::Move,
        modifiers: Modifiers::NONE,
        source: egui::MouseWheelSource::Unknown,
    });
    window.run();
    assert!(window.get_by_label("Site").rect().top() < field);
    assert_eq!(places(&window), before);
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::path::PathBuf;
    use std::sync::PoisonError;

    fn open_on(window: &mut Window, name: &str) {
        let own = id(window, name);
        window.state_mut().session_mut().select(Some(own));
        alt_enter(window);
        alt_enter(window);
        settle(window);
    }

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_l_en_tete() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        type Act = fn(&mut Window);
        let scenes: [(&str, Act); 7] = [
            ("h1-maintenance", |window| {
                put_status(window, "SW-Core", "En maintenance")
            }),
            ("h2-hors-service", |window| {
                put_status(window, "SW-Core", "Hors service")
            }),
            ("h3-prevu", |window| put_status(window, "SW-Core", "Prévu")),
            ("h4-nom-ouvert", |window| {
                on_name(window);
                key(window, Key::F2);
            }),
            ("h5-nom-refuse", |window| {
                on_name(window);
                key(window, Key::F2);
                retype(window, "");
                key(window, Key::Enter);
            }),
            ("h6-copier", |window| {
                let place = window.get_by_label(COPY).rect().center();
                window.event(Event::PointerMoved(place));
            }),
            ("h7-copie", |window| {
                window.get_by_label(COPY).focus();
                window.run();
                window.key_press(Key::Enter);
                window.step();
            }),
        ];
        let only = std::env::var("KYFTOPO_SCENE").unwrap_or_default();
        for (theme, tone) in [
            (Theme::Light, "clair"),
            (Theme::Dark, "fonce"),
            (Theme::Dark, "contraste"),
        ] {
            for size in [[470.0, 540.0], [1280.0, 800.0]] {
                for (name, act) in scenes {
                    let file = format!("{name}-{tone}-{}x{}.png", size[0], size[1]);
                    if !only.split(',').all(|part| file.contains(part)) {
                        continue;
                    }
                    let app = App::with(Sample::Siege, "Carte d'essai".to_owned());
                    let mut window = fresh(builder(theme, size, 1.0).wgpu(), app);
                    window.state_mut().draw_window(true);
                    if tone == "contraste" {
                        theme::set_contrast(&window.ctx, true);
                    }
                    settle(&mut window);
                    open_on(&mut window, "SW-Core");
                    act(&mut window);
                    window.run_steps(20);
                    window.render().unwrap().save(folder.join(file)).unwrap();
                }
            }
        }
    }
}
