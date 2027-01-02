//! Choisir un port (planche 2E) : ce qui ressort, où va le menu, et le plan qui glisse, dans l'application entière.

use super::add::{letters, message};
use super::modify::{at, click, drag, focused, release};
use super::*;
use kyf_app::focus::Mark;
use kyf_desktop::theme::Palette;

const SIZES: [[f32; 2]; 6] = [
    [470.0, 540.0],
    [619.0, 900.0],
    [620.0, 540.0],
    [980.0, 700.0],
    [1280.0, 800.0],
    [3440.0, 1440.0],
];

pub(crate) fn key(window: &mut Window, key: Key) {
    window.key_press(key);
    window.run();
}

pub(crate) fn click_on(window: &mut Window, name: &str) {
    let place = at(window, name);
    click(window, place, Modifiers::NONE);
    window.run();
}

pub(crate) fn id(window: &Window, name: &str) -> ObjectId {
    let mut devices = window.state().session().document().devices().iter();
    devices.find(|device| device.name == name).unwrap().id.clone()
}

/// L'icône d'un équipement, et ce qui s'écrit à côté.
pub(crate) fn places(window: &Window, name: &str) -> (egui::Rect, Option<egui::Rect>) {
    let (session, id) = (window.state().session(), id(window, name));
    let point = |point: Point| pos2(point.x as f32, point.y as f32);
    let place = |place: Rect| egui::Rect::from_min_max(point(place.min), point(place.max));
    (
        place(session.place(&id).unwrap()),
        session.text_place(&id).map(place),
    )
}

/// Les équipements qui ressortent pour le câble en main.
pub(crate) fn plugged(window: &Window) -> Vec<String> {
    let session = window.state().session();
    let marks = session.focus().devices();
    let mut names: Vec<_> = marks
        .filter(|(_, mark)| *mark == Mark::Plugged)
        .map(|(rank, _)| session.plan().document().devices()[rank].name.to_string())
        .collect();
    names.sort_unstable();
    names
}

pub(crate) fn view(window: &Window) -> View {
    window.state().session().view()
}

/// Met cet équipement à cet endroit de la fenêtre.
pub(crate) fn put(window: &mut Window, name: &str, place: egui::Pos2) {
    let by = place - at(window, name);
    let session = window.state_mut().session_mut();
    session.pan_by(f64::from(by.x), f64::from(by.y));
    settle(window);
}

/// Montre les ports de cet équipement, câble en main, d'un clic sur ce qui se voit de son icône. Faux si les barres la cachent toute.
fn ask(window: &mut Window, name: &str) -> bool {
    let icon = places(window, name).0.shrink(3.0);
    let screen = window.ctx.content_rect().shrink(1.0);
    let mut covers = bars(window);
    covers.push(area(window, "Message"));
    let steps = || [0.5, 0.25, 0.75, 0.0, 1.0];
    let points = steps()
        .into_iter()
        .flat_map(|x| steps().map(|y| icon.lerp_inside(vec2(x, y))));
    let is_seen =
        |at: &egui::Pos2| screen.contains(*at) && !covers.iter().any(|bar| bar.expand(1.0).contains(*at));
    let Some(place) = points.into_iter().find(is_seen) else {
        return false;
    };
    click(window, place, Modifiers::NONE);
    window.run();
    assert!(menu(window).is_positive(), "{name} {place:?}");
    true
}

pub(crate) fn menu(window: &Window) -> egui::Rect {
    area(window, "Ports")
}

pub(crate) fn close(window: &mut Window) {
    window.get_by_label("Fermer le menu des ports").click();
    window.run();
}

/// Combien de cadres du clavier se dessinent dans le menu.
pub(crate) fn rings(window: &Window) -> usize {
    let (menu, focus) = (menu(window).expand(4.0), Palette::now(&window.ctx).focus);
    let shapes = window.output().shapes.iter();
    let rings = shapes.filter(|clipped| match &clipped.shape {
        Shape::Rect(rect) => rect.stroke.color == focus && menu.contains_rect(rect.rect),
        _ => false,
    });
    rings.count()
}

/// Les cadres du clavier sur le plan.
pub(crate) fn plan_rings(window: &Window) -> Vec<egui::Rect> {
    let scene = Palette::now(&window.ctx).scene;
    let focus = theme::color(scene, kyf_scene::Token::Selection);
    let mut others = bars(window);
    // Fermé, le menu laisse sa place dans la mémoire d'egui.
    let asks = window.state().tools().asks();
    others.extend(asks.map(|_| menu(window)));
    let shapes = window.output().shapes.iter();
    let rings = shapes.filter_map(|clipped| match &clipped.shape {
        Shape::Rect(rect) => (rect.stroke.color == focus && rect.stroke.width == 2.0).then_some(rect.rect),
        _ => None,
    });
    let rings = rings.filter(|ring| !others.iter().any(|other| other.contains_rect(*ring)));
    rings.collect()
}

/// Les ports qui ont un bord épais à l'encre.
pub(crate) fn thick(window: &Window) -> Vec<egui::Rect> {
    let (menu, ink) = (menu(window), Palette::now(&window.ctx).ink);
    let shapes = window.output().shapes.iter();
    let thick = shapes.filter_map(|clipped| match &clipped.shape {
        Shape::Rect(rect) => (rect.stroke.color == ink && rect.stroke.width == 2.0).then_some(rect.rect),
        _ => None,
    });
    thick.filter(|rect| menu.contains_rect(*rect)).collect()
}

#[test]
fn les_bouts_du_cable_ressortent_et_rien_ne_palit() {
    let mut window = window(Sample::Siege);
    letters(&mut window, "c");
    let over = at(&window, "SW-Core");
    window.hover_at(over);
    window.run();
    // Avant le clic, déjà.
    assert_eq!(plugged(&window), ["SW-Core"]);
    click_on(&mut window, "SW-Core");
    let calm = |window: &Window, names: &[&str]| {
        assert_eq!(plugged(window), names);
        let focus = window.state().session().focus();
        assert!(!focus.fades() && focus.cables().next().is_none());
        assert_eq!(focus.devices().count(), names.len());
    };
    calm(&window, &["SW-Core"]);
    // Le pointeur sur le menu, ou nulle part : rien ne change.
    window.event(Event::PointerGone);
    window.run();
    calm(&window, &["SW-Core"]);
    assert!(window.query_by_label_contains("Départ").is_none());
    key(&mut window, Key::Enter);
    let over = at(&window, "SW-Etage2");
    window.hover_at(over);
    window.run();
    calm(&window, &["SW-Core", "SW-Etage2"]);
    window.event(Event::PointerGone);
    window.run();
    assert!(window.query_by_label("Départ 1/6").is_some());
    click_on(&mut window, "SW-Etage2");
    calm(&window, &["SW-Core", "SW-Etage2"]);
    key(&mut window, Key::Enter);
    settle(&mut window);
    // Branché : plus rien en main.
    assert_eq!(plugged(&window), [""; 0]);
    assert!(window.query_by_label_contains("Départ").is_none());
}

/// L'étiquette dit le vrai nom d'un port qui s'ajoutera avec le câble.
#[test]
fn l_etiquette_dit_le_nom_du_port_ajoute() {
    let mut window = window(Sample::Siege);
    letters(&mut window, "c");
    click_on(&mut window, "PC-201");
    window
        .get_by_label("Aucun port libre : ajouter un port et y brancher")
        .click();
    window.run();
    let said = window.get_by_label_contains("Départ").accesskit_node().value();
    click_on(&mut window, "SW-Etage2");
    key(&mut window, Key::Enter);
    settle(&mut window);
    let session = window.state().session();
    let device = session.document().device(&id(&window, "PC-201")).unwrap();
    let added = &device.interfaces.last().unwrap().name;
    assert_eq!(said, Some(format!("Départ {added}")));
}

/// À toutes les tailles, sur chaque bord et dans chaque coin : le menu est entier et ne cache ni l'équipement, ni son nom.
#[test]
fn le_menu_ne_cache_jamais_l_equipement() {
    let mut count = 0;
    for size in SIZES {
        let screen = egui::Rect::from_min_size(pos2(0.0, 0.0), size.into());
        let mut window = build(builder(Theme::Light, size, 1.0), Sample::Siege);
        letters(&mut window, "c");
        window.run();
        for (zoom, name) in [(0.45, "SW-Core"), (1.0, "SW-Core"), (1.0, "PC-201")] {
            let middle = Point::new(f64::from(size[0]) / 2.0, f64::from(size[1]) / 2.0);
            window.state_mut().session_mut().zoom_to(zoom, middle);
            for x in [4.0, 40.0, size[0] / 2.0, size[0] - 60.0, size[0] - 4.0] {
                for y in [96.0, 160.0, size[1] / 2.0, size[1] - 90.0, size[1] - 6.0] {
                    put(&mut window, name, pos2(x, y));
                    let before = view(&window);
                    if !ask(&mut window, name) {
                        continue;
                    }
                    count += 1;
                    let panel = menu(&window);
                    let (icon, text) = places(&window, name);
                    let what = format!("{size:?} {zoom} {name} {x} {y} {panel:?} {icon:?} {text:?}");
                    assert!(screen.contains_rect(panel), "{what}");
                    // Posé en bas, le menu prend la place de la consigne.
                    let said = (size[0] >= 620.0).then(|| area(&window, "Message"));
                    assert!(
                        !said.is_some_and(|said| panel.intersects(said)),
                        "{what} {said:?}"
                    );
                    for place in [Some(icon), text].into_iter().flatten() {
                        assert!(!panel.intersects(place), "{what}");
                        assert!(screen.contains_rect(place), "{what}");
                    }
                    let focused = window.ctx.memory(|memory| memory.focused()).unwrap();
                    let focused = window.ctx.read_response(focused).unwrap().rect;
                    assert!(panel.contains_rect(focused), "{what} {focused:?}");
                    close(&mut window);
                    assert_eq!(view(&window), before, "{what}");
                }
            }
        }
    }
    assert!(count > 350, "{count}");
}

/// Le plan glisse pour le menu, puis revient : ni le schéma, ni ce qui s'annule n'ont changé.
#[test]
fn le_plan_glisse_puis_revient_sans_rien_changer() {
    for animated in [false, true] {
        let mut window = window(Sample::Siege);
        if animated {
            animate(&mut window);
        }
        letters(&mut window, "c");
        put(&mut window, "SW-Core", pos2(860.0, 640.0));
        let before = view(&window);
        let version = window.state().session().version();
        let document = window.state().session().document().clone();
        let place = at(&window, "SW-Core");
        window.hover_at(place);
        window.run();
        for pressed in [true, false] {
            window.event(button(PointerButton::Primary, place, pressed));
            window.step();
        }
        window.step();
        let panel = menu(&window);
        let started = view(&window);
        window.step();
        // Animé, il est en route ; sinon il est arrivé.
        assert_eq!(view(&window) == started, !animated);
        window.run();
        assert_eq!(menu(&window), panel, "le menu ne suit pas le plan : il l'attend");
        let slid = view(&window);
        assert!(slid != before && slid.zoom == before.zoom);
        let session = window.state().session();
        assert_eq!((session.version(), session.can_undo()), (version, false));
        assert!(*session.document() == document);
        close(&mut window);
        assert_eq!(view(&window), before);
        assert!(!window.state().session().can_undo() && window.state().tools().cable().is_some());
    }
}

/// Quitter le schéma, menu ouvert, lui rend sa vue.
#[test]
fn quitter_le_schema_rend_sa_vue() {
    let mut window = window(Sample::Siege);
    letters(&mut window, "c");
    put(&mut window, "SW-Core", pos2(860.0, 640.0));
    let before = view(&window);
    assert!(ask(&mut window, "SW-Core") && view(&window) != before);
    window.key_press_modifiers(Modifiers::COMMAND, Key::N);
    settle(&mut window);
    assert!(view(&window) != before);
    window.key_press_modifiers(Modifiers::COMMAND, Key::Tab);
    settle(&mut window);
    assert_eq!(view(&window), before);
}

/// Un plan déplacé à la main pendant que le menu est ouvert reste où il est.
#[test]
fn un_plan_deplace_a_la_main_ne_revient_pas() {
    let mut window = window(Sample::Siege);
    letters(&mut window, "c");
    put(&mut window, "SW-Core", pos2(860.0, 640.0));
    let before = view(&window);
    assert!(ask(&mut window, "SW-Core"));
    assert!(view(&window) != before);
    window.state_mut().session_mut().pan_by(-30.0, 10.0);
    let own = view(&window);
    window.run();
    assert_eq!(view(&window), own);
    close(&mut window);
    assert_eq!(view(&window), own);
}

/// La fenêtre change de taille, menu ouvert : une fois fermé, la vue est la même que s'il ne s'était jamais ouvert.
#[test]
fn la_fenetre_change_de_taille_menu_ouvert() {
    let mut count = 0;
    for (from, to) in [
        ([900.0, 700.0], [1200.0, 800.0]),
        ([900.0, 700.0], [901.0, 700.0]),
        ([1280.0, 800.0], [900.0, 700.0]),
        ([470.0, 540.0], [900.0, 700.0]),
    ] {
        // Le plan de « Tout voir », puis un plan placé à la main.
        for own in [false, true] {
            for name in ["Internet", "SW-Core", "SW-Etage2", "PC-201", "SRV-Web"] {
                let run = |opens: bool, animated: bool| {
                    let mut window = build(builder(Theme::Light, from, 1.0), Sample::Siege);
                    if animated {
                        animate(&mut window);
                    }
                    letters(&mut window, "c");
                    if own {
                        put(&mut window, name, pos2(from[0] - 50.0, from[1] - 100.0));
                    }
                    let before = view(&window);
                    let opens = opens && ask(&mut window, name);
                    let slides = opens && view(&window) != before;
                    window.set_size(egui::Vec2::from(to));
                    window.run();
                    if opens {
                        // Le menu trouve sa place dans la nouvelle fenêtre.
                        let (panel, icon) = (menu(&window), places(&window, name).0);
                        assert!(
                            window.ctx.content_rect().contains_rect(panel),
                            "{from:?} {to:?} {own} {animated} {name} {panel:?}"
                        );
                        assert!(!panel.intersects(icon), "{to:?} {name} {panel:?} {icon:?}");
                        close(&mut window);
                    }
                    settle(&mut window);
                    (view(&window), slides)
                };
                let (alone, _) = run(false, false);
                for animated in [false, true] {
                    let (with, slides) = run(true, animated);
                    count += usize::from(slides);
                    assert_eq!(with, alone, "{from:?} {to:?} {own} {name} {animated}");
                }
            }
        }
    }
    assert!(count > 20, "{count}");
}

/// Réduite dans la barre des tâches menu ouvert, puis rendue : rien n'a bougé.
#[test]
fn une_fenetre_reduite_menu_ouvert_retrouve_sa_vue() {
    for tiny in [0.0, 1.0] {
        let mut window = window(Sample::Siege);
        letters(&mut window, "c");
        put(&mut window, "SW-Core", pos2(860.0, 640.0));
        let before = view(&window);
        assert!(ask(&mut window, "SW-Core"));
        let (slid, panel) = (view(&window), menu(&window));
        window.set_size(egui::Vec2::splat(tiny));
        window.run();
        window.set_size(vec2(900.0, 700.0));
        window.run();
        assert_eq!((view(&window), menu(&window)), (slid, panel));
        close(&mut window);
        assert_eq!(view(&window), before);
    }
}

/// En contraste élevé, un peu d'air sépare l'étiquette du départ du coin blanc, que le nom soit à droite ou à gauche.
#[test]
fn l_etiquette_du_depart_ne_touche_pas_les_coins() {
    for size in [[470.0, 540.0], [900.0, 700.0], [1280.0, 800.0]] {
        for name in ["SW-Core", "FW-1"] {
            let mut window = build(builder(Theme::Dark, size, 1.0), Sample::Siege);
            theme::set_contrast(&window.ctx, true);
            letters(&mut window, "c");
            assert!(ask(&mut window, name));
            key(&mut window, Key::Enter);
            settle(&mut window);
            let tag = window.get_by_label_contains("Départ").rect();
            let icon = places(&window, name).0.expand(20.0);
            let ink = Palette::now(&window.ctx).ink;
            let shapes = window.output().shapes.iter();
            let corners: Vec<_> = shapes
                .filter_map(|clipped| match &clipped.shape {
                    Shape::Rect(rect) if rect.fill == ink && icon.contains_rect(rect.rect) => Some(rect.rect),
                    _ => None,
                })
                .collect();
            assert_eq!(corners.len(), 8, "{size:?} {name}");
            let gaps = corners.iter().map(|corner| {
                let across = (tag.left() - corner.right()).max(corner.left() - tag.right());
                across.max((tag.top() - corner.bottom()).max(corner.top() - tag.bottom()))
            });
            let gap = gaps.fold(f32::INFINITY, f32::min);
            assert!((3.0..=5.0).contains(&gap), "{size:?} {name} {gap}");
        }
    }
}

/// Deux menus de suite font glisser le plan deux fois : il revient d'où il est parti avant le premier.
#[test]
fn deux_menus_de_suite_un_seul_retour() {
    for animated in [false, true] {
        let mut window = window(Sample::Siege);
        if animated {
            animate(&mut window);
        }
        letters(&mut window, "c");
        put(&mut window, "SW-Core", pos2(860.0, 400.0));
        let before = view(&window);
        assert!(ask(&mut window, "SW-Core"));
        let first = view(&window);
        assert!(first != before);
        // Un clic sur un autre équipement montre ses ports à lui, sans fermer d'abord le premier menu.
        assert!(ask(&mut window, "SRV-Fichiers"));
        assert!(view(&window) != first && view(&window) != before);
        close(&mut window);
        assert_eq!(view(&window), before);
    }
}

/// Le menu se ferme : la vue revient, par n'importe quel chemin. Le plan ne bouge ensuite que pour montrer le cadre du clavier.
#[test]
fn la_vue_revient_par_tous_les_chemins() {
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(900.0, 700.0));
    for (x, y) in [
        (5.0, 300.0),
        (30.0, 300.0),
        (450.0, 125.0),
        (895.0, 300.0),
        (868.0, 300.0),
        (450.0, 640.0),
        (450.0, 400.0),
    ] {
        for way in [
            "croix",
            "échap",
            "entrée",
            "clic",
            "flèche, échap",
            "flèche, entrée",
        ] {
            let mut window = window(Sample::Siege);
            letters(&mut window, "c");
            put(&mut window, "SW-Core", pos2(x, y));
            let before = view(&window);
            let is_whole = {
                let icon = places(&window, "SW-Core").0;
                screen.contains_rect(icon) && !bars(&window).iter().any(|bar| bar.intersects(icon))
            };
            assert!(ask(&mut window, "SW-Core"), "{x} {y}");
            if way.starts_with("flèche") {
                key(&mut window, Key::ArrowRight);
            }
            match way {
                "croix" => close(&mut window),
                "clic" => {
                    let port = window.get_by_label_contains("Port 1/7").rect().center();
                    click(&mut window, port, Modifiers::NONE);
                }
                _ if way.ends_with("échap") => key(&mut window, Key::Escape),
                _ => key(&mut window, Key::Enter),
            }
            settle(&mut window);
            let what = format!("{x} {y} {way}");
            let shows = way.starts_with("flèche");
            assert_eq!(view(&window) == before, is_whole || !shows, "{what}");
            if shows {
                let icon = places(&window, "SW-Core").0;
                assert!(screen.contains_rect(icon), "{what} {icon:?}");
                assert!(
                    !bars(&window).iter().any(|bar| bar.intersects(icon)),
                    "{what} {icon:?}"
                );
                assert!(focused(&window).unwrap().starts_with("SW-Core"), "{what}");
            }
        }
    }
}

/// Dans une fenêtre étroite, le menu est en bas sur toute la largeur ; un refus se lit au-dessus de lui.
#[test]
fn en_fenetre_etroite_le_menu_est_en_bas() {
    let mut window = build(builder(Theme::Light, [470.0, 540.0], 1.0), Sample::Siege);
    letters(&mut window, "c");
    assert!(message(&window).contains("cliquez"));
    click_on(&mut window, "SW-Core");
    let panel = menu(&window);
    assert_eq!(
        (panel.left(), panel.right(), panel.bottom()),
        (12.0, 458.0, area(&window, FOOT).top() - 12.0)
    );
    assert!(!message(&window).contains("choisissez"), "{}", message(&window));
    let taken = window
        .get_by_label_contains("Port 1/1, occupé")
        .accesskit_node()
        .label();
    window.get_by_label(&taken.unwrap()).click();
    window.run();
    let (panel, said) = (menu(&window), area(&window, "Message"));
    let (icon, text) = places(&window, "SW-Core");
    assert!(
        said.bottom() <= panel.top() && said.top() > 0.0,
        "{said:?} {panel:?}"
    );
    for place in [Some(icon), text].into_iter().flatten() {
        assert!(
            !said.intersects(place) && !panel.intersects(place),
            "{said:?} {place:?}"
        );
    }
}

/// Le port proposé a un bord épais. Le cadre du clavier attend une flèche, mais Entrée branche dès l'ouverture.
#[test]
fn le_cadre_du_clavier_attend_une_touche() {
    let mut window = window(Sample::Siege);
    letters(&mut window, "c");
    click_on(&mut window, "SW-Core");
    assert!(focused(&window).unwrap().starts_with("Port 1/6"));
    assert_eq!((rings(&window), thick(&window).len()), (0, 1));
    let proposed = thick(&window)[0];
    key(&mut window, Key::ArrowRight);
    assert!(focused(&window).unwrap().starts_with("Port 1/7"));
    assert_eq!((rings(&window), thick(&window)), (1, vec![proposed]));
    // Écrire dans le filtre range le cadre : le bord épais dit ce que prendrait Entrée.
    letters(&mut window, "1/9");
    window.run();
    assert_eq!(thick(&window).len(), 1);
    close(&mut window);
    click_on(&mut window, "SW-Core");
    assert_eq!(rings(&window), 0);
    key(&mut window, Key::Tab);
    assert_eq!(rings(&window), 1);
    close(&mut window);
    // Sans port libre, le bouton du bas a le clavier, sans cadre lui non plus.
    click_on(&mut window, "PC-201");
    assert_eq!(rings(&window), 0);
    assert!(focused(&window).unwrap().starts_with("Aucun port libre"));
    key(&mut window, Key::Tab);
    assert_eq!(rings(&window), 1);
}

/// Après le menu, le plan ne montre le cadre du clavier que s'il se voyait déjà. Sur le départ, il n'entoure que son étiquette.
#[test]
fn le_cadre_du_clavier_n_entoure_plus_l_equipement_de_depart() {
    for (keys, shows) in [
        (&[Key::Enter][..], false),
        (&[Key::ArrowRight, Key::Enter], true),
        (&[Key::Tab, Key::Tab], true),
    ] {
        let mut window = window(Sample::Siege);
        letters(&mut window, "c");
        click_on(&mut window, "SW-Core");
        for own in keys {
            key(&mut window, *own);
        }
        if keys.last() == Some(&Key::Tab) {
            key(&mut window, Key::Escape);
            // Le câble est reposé : le cadre est celui de tout équipement.
            assert_eq!(plan_rings(&window).len(), 1);
            continue;
        }
        // Le Narrateur dit l'équipement, que le cadre se voie ou non.
        assert!(focused(&window).unwrap().starts_with("SW-Core"));
        assert_eq!(plan_rings(&window).len(), usize::from(shows), "{keys:?}");
        let around_tag = |window: &Window| {
            let tag = window.get_by_label_contains("Départ").rect();
            let ring = plan_rings(window)[0];
            assert_eq!(ring, tag.expand(2.0));
            assert!(!ring.intersects(places(window, "SW-Core").0));
        };
        if shows {
            around_tag(&window);
        } else {
            // La prochaine touche qui promène le clavier le montre, là où il arrive.
            key(&mut window, Key::Tab);
            assert_eq!(plan_rings(&window).len(), 1);
            window.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
            window.run();
            assert!(focused(&window).unwrap().starts_with("SW-Core"));
            around_tag(&window);
        }
        // Le second : la même règle une fois le câble branché.
        click_on(&mut window, "SW-Etage2");
        if shows {
            key(&mut window, Key::ArrowRight);
        }
        key(&mut window, Key::Enter);
        settle(&mut window);
        assert!(window.state().session().can_undo());
        assert!(focused(&window).unwrap().starts_with("SW-Etage2"));
        assert_eq!(plan_rings(&window).len(), usize::from(shows), "{keys:?}");
    }
    // Échap, sans avoir touché aux flèches : pas de cadre non plus. Fermer à la souris non plus.
    let mut window = window(Sample::Siege);
    letters(&mut window, "c");
    click_on(&mut window, "SW-Core");
    key(&mut window, Key::Escape);
    assert!(plan_rings(&window).is_empty());
    letters(&mut window, "c");
    click_on(&mut window, "SW-Etage2");
    close(&mut window);
    assert!(plan_rings(&window).is_empty());
}

/// Le câble en main se lit par-dessus un câble déjà là : à l'encre, sur un liseré de la couleur du plan.
#[test]
fn le_cable_en_main_se_detache_dans_les_trois_themes() {
    use kyf_scene::Token;
    use kyf_scene::theme::contrast;
    for (own, is_contrast) in [(Theme::Light, false), (Theme::Dark, false), (Theme::Dark, true)] {
        let mut window = build(builder(own, [1280.0, 800.0], 1.0), Sample::Siege);
        theme::set_contrast(&window.ctx, is_contrast);
        letters(&mut window, "c");
        click_on(&mut window, "SW-Core");
        key(&mut window, Key::Enter);
        let over = at(&window, "SW-Etage1");
        window.hover_at(over);
        window.run();
        let palette = Palette::now(&window.ctx);
        let plan = theme::color(palette.scene, Token::Plan);
        let shapes = window.output().shapes.iter();
        let lines: Vec<_> = shapes
            .filter_map(|clipped| match &clipped.shape {
                Shape::LineSegment { points, stroke } => Some((*points, *stroke)),
                _ => None,
            })
            .collect();
        let edge = lines
            .iter()
            .position(|(_, stroke)| stroke.color == plan && stroke.width > 4.0);
        let (ends, edge_line) = lines[edge.unwrap()];
        // Les tirets viennent après, tout le long, plus étroits de 2 pixels de chaque côté.
        let dashes: Vec<_> = lines[edge.unwrap() + 1..]
            .iter()
            .take_while(|(_, stroke)| stroke.width == edge_line.width - 4.0)
            .collect();
        assert!(dashes.len() > 5, "{own:?}");
        let along = egui::Rect::from_two_pos(ends[0], ends[1]).expand(0.1);
        assert!(
            dashes
                .iter()
                .all(|(points, _)| points.iter().all(|point| along.contains(*point)))
        );
        let rgb = |color: egui::Color32| [color.r(), color.g(), color.b()];
        for (_, stroke) in dashes {
            let measured = contrast(rgb(stroke.color), rgb(plan));
            assert!(measured >= 12.0, "{own:?} {is_contrast} {measured}");
        }
    }
}

/// À 470 px, un nom à gauche coupé par le bord : l'étiquette du départ est entière dans la fenêtre.
#[test]
fn l_etiquette_du_depart_est_entiere_a_470_px() {
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(470.0, 540.0));
    let mut window = build(builder(Theme::Light, screen.size().into(), 1.0), Sample::Siege);
    window.state_mut().session_mut().zoom_reset();
    letters(&mut window, "c");
    for x in [20.0, 60.0, 235.0, 450.0] {
        put(&mut window, "FW-1", pos2(x, 300.0));
        assert!(ask(&mut window, "FW-1"));
        key(&mut window, Key::Enter);
        put(&mut window, "FW-1", pos2(x, 300.0));
        let tag = window.get_by_label_contains("Départ").rect();
        assert!(
            screen.contains_rect(tag),
            "{x} {tag:?} {:?}",
            places(&window, "FW-1")
        );
        // La place de l'icône est un peu plus large que son dessin.
        assert!(
            !tag.intersects(places(&window, "FW-1").0.shrink(3.0)),
            "{x} {tag:?}"
        );
        key(&mut window, Key::Escape);
        letters(&mut window, "c");
    }
}

/// « Départ » ne couvre aucune étiquette de câble : il passe sous le nom, ou de l'autre côté de l'icône.
#[test]
fn l_etiquette_du_depart_laisse_lire_les_vlan() {
    for size in [[470.0, 540.0], [700.0, 540.0], [900.0, 700.0], [1280.0, 800.0]] {
        for name in ["SW-Core", "SW-Etage1", "SW-Etage2", "SW-Serveurs", "FW-1", "FW-2"] {
            let mut window = build(builder(Theme::Light, size, 1.0), Sample::Siege);
            letters(&mut window, "c");
            assert!(ask(&mut window, name));
            key(&mut window, Key::Enter);
            settle(&mut window);
            let tag = window.get_by_label_contains("Départ").rect();
            let (icon, text) = places(&window, name);
            assert!(!tag.intersects(icon.shrink(3.0)), "{size:?} {name}");
            assert!(!text.is_some_and(|text| tag.intersects(text)), "{size:?} {name}");
            let session = window.state().session();
            let corner = egui::Pos2::ZERO;
            for item in session.visible(0.0) {
                if let kyf_scene::Shape::Label(label) = &item.shape
                    && label.frame.is_some()
                    && let Some(placed) = session.view().label(label)
                {
                    let (min, max) = (placed.place.min, placed.place.max);
                    let min = corner + vec2(min.x as f32, min.y as f32);
                    let max = corner + vec2(max.x as f32, max.y as f32);
                    let label = egui::Rect::from_min_max(min, max);
                    assert!(!tag.intersects(label), "{size:?} {name} {tag:?} {label:?}");
                }
            }
        }
    }
}

/// Un seul bouton plein dans la barre du bas, et rien ne bouge quand il change.
#[test]
fn la_barre_du_bas_n_a_qu_un_bouton_plein() {
    let mut window = window(Sample::Siege);
    let filled = |window: &Window| {
        let place = window.get_by_role_and_label(Role::Button, "Ajouter").rect();
        let ink = Palette::now(&window.ctx).ink;
        let mut shapes = window.output().shapes.iter();
        let is_full = shapes.any(|clipped| match &clipped.shape {
            Shape::Rect(rect) => rect.fill == ink && rect.rect == place,
            _ => false,
        });
        (is_full, place)
    };
    let (is_full, place) = filled(&window);
    assert!(is_full);
    for (letter, expected) in [("c", false), ("v", true), ("h", false), ("v", true), ("a", true)] {
        letters(&mut window, letter);
        window.run();
        assert_eq!(filled(&window), (expected, place), "{letter}");
    }
}

/// Les deux autres chemins vers ce menu : une poignée tirée jusqu'à un autre équipement, et un bout que l'on rebranche.
#[test]
fn tirer_et_rebrancher_ouvrent_le_menu_de_la_meme_facon() {
    let mut window = window(Sample::Siege);
    let (one, two) = (at(&window, "PC-201"), at(&window, "SW-Etage2"));
    window.hover_at(one);
    window.run();
    let grip = window.state().tools().grips()[0].1;
    let grip = pos2(grip.x as f32, grip.y as f32);
    drag(&mut window, grip, two);
    release(&mut window, two);
    window.run();
    let clear = |window: &Window, names: [&str; 2]| {
        assert_eq!(plugged(window), names);
        for name in names {
            let (icon, text) = places(window, name);
            for place in [Some(icon), text].into_iter().flatten() {
                assert!(!menu(window).intersects(place), "{name}");
            }
        }
    };
    clear(&window, ["PC-201", "SW-Etage2"]);
    key(&mut window, Key::Enter);
    clear(&window, ["PC-201", "SW-Etage2"]);
    assert!(window.query_by_label_contains("Départ").is_some());
    key(&mut window, Key::Escape);
    settle(&mut window);

    let session = window.state_mut().session_mut();
    let ranks = ["SW-Core", "SW-Etage2"].map(|name| {
        let mut devices = session.document().devices().iter();
        devices.find(|device| device.name == name).unwrap().id.clone()
    });
    let mut links = session.document().links().iter();
    let link = links.find(|link| ranks.contains(&link.a.device) && ranks.contains(&link.b.device));
    let link = link.unwrap().clone();
    session.select_only([link.id.clone()]);
    settle(&mut window);
    let end = usize::from(link.b.device == ranks[1]);
    let (_, place) = window.state().tools().grips()[end];
    click(&mut window, pos2(place.x as f32, place.y as f32), Modifiers::NONE);
    window.run();
    // Le bout resté branché : son vrai port.
    let kept = [&link.a, &link.b][1 - end].interface.clone();
    let device = window.state().session().document().device(&ranks[0]).unwrap();
    let kept = device
        .interfaces
        .iter()
        .find(|port| Some(&port.id) == kept.as_ref());
    let expected = format!("Départ {}", kept.unwrap().name);
    assert!(window.query_by_label(&expected).is_some(), "{expected}");
    click_on(&mut window, "SW-Etage1");
    clear(&window, ["SW-Core", "SW-Etage1"]);
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::path::PathBuf;
    use std::sync::PoisonError;

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_choisir_un_port() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        type Act = fn(&mut Window);
        let scenes: [(&str, Act); 14] = [
            ("p1-survol", |window| {
                letters(window, "c");
                let over = at(window, "SW-Core");
                window.hover_at(over);
            }),
            ("p2-premier", |window| {
                letters(window, "c");
                click_on(window, "SW-Core");
            }),
            ("p3-en-main", |window| {
                letters(window, "c");
                click_on(window, "SW-Core");
                window.get_by_label_contains("Port 1/6").click();
                window.run();
                let place = at(window, "SW-Core") + vec2(120.0, 90.0);
                window.hover_at(place);
            }),
            ("p4-sur-le-second", |window| {
                letters(window, "c");
                click_on(window, "SW-Core");
                key(window, Key::Enter);
                let place = at(window, "SW-Etage1");
                window.hover_at(place);
            }),
            ("p4c-clavier", |window| {
                letters(window, "c");
                click_on(window, "SW-Core");
                key(window, Key::ArrowRight);
                key(window, Key::Enter);
            }),
            ("p4d-clavier-sur-le-second", |window| {
                letters(window, "c");
                click_on(window, "SW-Core");
                key(window, Key::ArrowRight);
                key(window, Key::Enter);
                window.event(Event::PointerGone);
                window.run();
                for _ in 0..12 {
                    if !focused(window).is_some_and(|name| name.starts_with("SW-Etage1")) {
                        key(window, Key::Tab);
                    }
                }
            }),
            ("p5-second", |window| {
                letters(window, "c");
                click_on(window, "SW-Core");
                key(window, Key::Enter);
                click_on(window, "SW-Etage1");
            }),
            ("p6-au-bord", |window| {
                letters(window, "c");
                let place = window.ctx.content_rect().right_bottom() - vec2(30.0, 90.0);
                put(window, "SW-Etage2", place);
                assert!(ask(window, "SW-Etage2"));
            }),
            ("p7-refus", |window| {
                letters(window, "c");
                click_on(window, "SW-Core");
                let taken = window
                    .get_by_label_contains("Port 1/1, occupé")
                    .accesskit_node()
                    .label();
                window.get_by_label(&taken.unwrap()).click();
                window.run();
            }),
            ("p8-fleche", |window| {
                letters(window, "c");
                click_on(window, "SW-Core");
                key(window, Key::ArrowRight);
                key(window, Key::ArrowRight);
            }),
            ("p9a-bout-en-main", |window| {
                let session = window.state_mut().session_mut();
                session.zoom_reset();
                let id = session.document().links()[3].id.clone();
                session.select_only([id]);
                settle(window);
                let (_, place) = window.state().tools().grips()[1];
                click(window, pos2(place.x as f32, place.y as f32), Modifiers::NONE);
                window.run();
            }),
            ("p9-rebrancher", |window| {
                let session = window.state_mut().session_mut();
                session.zoom_reset();
                let id = session.document().links()[3].id.clone();
                session.select_only([id]);
                settle(window);
                let (_, place) = window.state().tools().grips()[1];
                click(window, pos2(place.x as f32, place.y as f32), Modifiers::NONE);
                window.run();
                // Dans une petite fenêtre, il est hors de la vue : on y va d'abord.
                let screen = window.ctx.content_rect();
                if !screen.shrink(60.0).contains(at(window, "SW-Etage2")) {
                    put(window, "SW-Etage2", screen.lerp_inside(vec2(0.6, 0.6)));
                }
                click_on(window, "SW-Etage2");
            }),
            ("pa-de-loin", |window| {
                let middle = window.ctx.content_rect().center();
                let middle = Point::new(f64::from(middle.x), f64::from(middle.y));
                window.state_mut().session_mut().zoom_to(0.2, middle);
                settle(window);
                letters(window, "c");
                click_on(window, "SW-Core");
                key(window, Key::Enter);
                click_on(window, "SW-Etage2");
            }),
            ("pb-de-pres", |window| {
                letters(window, "c");
                click_on(window, "SW-Core");
                key(window, Key::Enter);
                let at = at(window, "SW-Etage2");
                let at = Point::new(f64::from(at.x), f64::from(at.y));
                window.state_mut().session_mut().zoom_to(1.6, at);
                settle(window);
                assert!(ask(window, "SW-Etage2"));
            }),
        ];
        let only = std::env::var("KYFTOPO_SCENE").unwrap_or_default();
        for (theme, tone) in [
            (Theme::Light, "clair"),
            (Theme::Dark, "fonce"),
            (Theme::Dark, "contraste"),
        ] {
            for size in [
                [470.0, 540.0],
                [620.0, 540.0],
                [700.0, 600.0],
                [900.0, 700.0],
                [1280.0, 800.0],
                [3440.0, 1440.0],
            ] {
                for (name, act) in scenes {
                    let file = format!("{name}-{tone}-{}x{}.png", size[0], size[1]);
                    if !only.split(',').all(|part| file.contains(part)) {
                        continue;
                    }
                    let mut window = build(builder(theme, size, 1.0).wgpu(), Sample::Siege);
                    // Avec les boutons de la fenêtre, comme sous Windows.
                    window.state_mut().draw_window(true);
                    if tone == "contraste" {
                        theme::set_contrast(&window.ctx, true);
                    }
                    act(&mut window);
                    settle(&mut window);
                    window.render().unwrap().save(folder.join(file)).unwrap();
                }
            }
        }
    }
}
