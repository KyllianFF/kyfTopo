//! La place du tiroir, à droite du plan. Il n'existe pas encore : les essais l'ouvrent vide, à ses deux largeurs.

use super::add::{letters, message};
use super::modify::{at, click};
use super::ports::{close, id, key, menu, places, put, view};
use super::*;

/// Les fenêtres où le tiroir se pose de côté, de la plus étroite à la plus large.
const SIZES: [[f32; 2]; 5] = [
    [620.0, 540.0],
    [792.0, 600.0],
    [900.0, 700.0],
    [1280.0, 800.0],
    [3440.0, 1440.0],
];
const WIDTHS: [f32; 2] = [340.0, 460.0];
/// Entre deux panneaux, ou entre l'un d'eux et le bord.
const EDGE: f32 = 12.0;

fn cases() -> impl Iterator<Item = ([f32; 2], f32)> {
    SIZES
        .into_iter()
        .flat_map(|size| WIDTHS.map(move |width| (size, width)))
}

fn sized(size: [f32; 2], sample: Sample) -> Window {
    build(builder(Theme::Light, size, 1.0), sample)
}

fn drawer(window: &mut Window, width: f32) {
    window.state_mut().drawer_mut().open(width);
    window.run();
}

/// Où finit ce que le tiroir laisse du plan.
fn end(size: [f32; 2], width: f32) -> f32 {
    size[0] - width - EDGE
}

/// Ouvre le tiroir, et fait glisser le plan pour que cet équipement se voie à côté.
fn beside(window: &mut Window, size: [f32; 2], width: f32, name: &str) {
    let by = end(size, width) - 24.0 - places(window, name).0.right();
    let drawer = window.state_mut().drawer_mut();
    drawer.open(width);
    drawer.slide(vec2(by, 0.0), false);
    window.run();
}

fn close_drawer(window: &mut Window) {
    window.state_mut().drawer_mut().close();
    window.run();
}

/// La barre du bas va au milieu de ce que laisse le tiroir, avec ce qui y tient. Trop étroit, elle ne bouge pas. Le haut ne bouge jamais.
#[test]
fn la_barre_du_bas_va_au_milieu_de_la_place_libre() {
    // Au pixel près : la barre la plus courte en fait 417, et 36 de marges.
    let edges = [
        ([793.0, 600.0], 340.0),
        ([900.0, 700.0], 447.0),
        ([900.0, 700.0], 448.0),
    ];
    for (size, width) in cases().chain(edges) {
        let mut window = sized(size, Sample::Siege);
        let top = [TITLE_BAR, STEPS, "Commandes"].map(|name| area(&window, name));
        let before = area(&window, "Outils");
        assert!((before.center().x - size[0] / 2.0).abs() <= 1.0);
        window.state_mut().drawer_mut().open(width);
        window.step();
        let first = area(&window, "Outils");
        window.run();
        assert_eq!(area(&window, "Outils").left(), first.left(), "une image à côté");
        let (now, end) = (area(&window, "Outils"), end(size, width));
        let what = format!("{size:?} {width} : {before:?} puis {now:?}");
        let has_room = match width {
            340.0 => size[0] >= 793.0,
            447.0 => true,
            448.0 => false,
            _ => size[0] >= 1280.0,
        };
        if has_room {
            assert!((now.center().x - end / 2.0).abs() <= 1.0, "{what}");
            assert!(
                now.left() >= EDGE - 1.0 && now.right() <= end - EDGE + 1.0,
                "{what}"
            );
            // À 1280, un tiroir de 340 la laisse entière ; un de 460 la raccourcit.
            let is_whole = size[0] >= 3440.0 || size == [1280.0, 800.0] && width == 340.0;
            assert_eq!(now.width() == before.width(), is_whole, "{what}");
        } else {
            assert_eq!(now, before, "{what}");
        }
        assert_eq!(
            (now.top(), now.bottom()),
            (before.top(), before.bottom()),
            "{what}"
        );
        assert_eq!(
            [TITLE_BAR, STEPS, "Commandes"].map(|name| area(&window, name)),
            top
        );
        close_drawer(&mut window);
        assert_eq!(area(&window, "Outils"), before, "{what}");
    }
}

/// Ouvrir le tiroir, changer sa largeur puis le fermer ne touche pas à la vue, même celle de « Tout voir ».
#[test]
fn ouvrir_le_tiroir_ne_recadre_pas() {
    for (size, width) in cases() {
        for own in [false, true] {
            let mut window = sized(size, Sample::Siege);
            if own {
                window.state_mut().session_mut().pan_by(15.0, -8.0);
                window.run();
            }
            let before = view(&window);
            drawer(&mut window, width);
            assert_eq!(view(&window), before, "{size:?} {width} {own}");
            drawer(&mut window, 400.0);
            assert_eq!(view(&window), before, "{size:?} {width} {own}");
            close_drawer(&mut window);
            assert_eq!(view(&window), before, "{size:?} {width} {own}");
        }
    }
}

/// « Tout voir » cadre dans ce que le tiroir laisse, et le refait quand la fenêtre change de taille.
#[test]
fn tout_voir_cadre_a_cote_du_tiroir() {
    for (size, width) in cases() {
        let mut window = sized(size, Sample::Siege);
        drawer(&mut window, width);
        window.key_press_modifiers(Modifiers::COMMAND, Key::Num1);
        window.run();
        for size in [size, [size[0] + 200.0, size[1] + 60.0]] {
            window.set_size(egui::Vec2::from(size));
            window.run();
            let session = window.state().session();
            let whole = session.scene().on_screen(&session.view()).unwrap();
            let end = f64::from(end(size, width));
            let middle = (whole.min.x + whole.max.x) / 2.0;
            let what = format!("{size:?} {width} {whole:?}");
            assert!((middle - end / 2.0).abs() < 0.1, "{what}");
            // Dans 148 px, les textes à leur taille minimale peuvent dépasser.
            if end > 200.0 {
                assert!(whole.min.x >= 23.9 && whole.max.x <= end - 23.9, "{what}");
            }
        }
    }
}

/// Le zoom des touches, la recherche et le collage visent le milieu de ce qui se voit, pas celui de la fenêtre.
#[test]
fn le_milieu_est_celui_de_la_place_libre() {
    for (size, width) in cases() {
        let mut window = sized(size, Sample::Siege);
        drawer(&mut window, width);
        let what = format!("{size:?} {width}");
        let middle = Point::new(f64::from(end(size, width)) / 2.0, f64::from(size[1]) / 2.0);
        // La recherche.
        seek(&mut window);
        typed(&window, "SW-Etage2");
        window.run();
        key(&mut window, Key::Enter);
        settle(&mut window);
        let near = |place: egui::Pos2, most: f64| {
            let off = (f64::from(place.x) - middle.x).hypot(f64::from(place.y) - middle.y);
            assert!(off <= most, "{what} : {place:?} au lieu de {middle:?}");
        };
        near(at(&window, "SW-Etage2"), 1.0);
        // Le zoom : ce qui est au milieu y reste.
        let fixed = view(&window).to_plan(middle);
        let zoom = view(&window).zoom;
        window.key_press_modifiers(Modifiers::COMMAND, Key::Plus);
        window.run();
        assert!(view(&window).zoom > zoom, "{what}");
        let now = view(&window).to_screen(fixed);
        assert!(
            (now.x - middle.x).hypot(now.y - middle.y) < 1e-6,
            "{what} {now:?}"
        );
        // Le collage, sans pointeur, là où l'original ne se voit plus.
        window.state_mut().session_mut().zoom_reset();
        window.key_press_modifiers(Modifiers::COMMAND, Key::C);
        window.run();
        window.state_mut().session_mut().pan_by(0.0, 4000.0);
        window.event(Event::PointerGone);
        window.event(Event::Paste("SW-Etage2".to_owned()));
        settle(&mut window);
        let copy = window.state().session().selection().to_vec();
        assert_eq!(copy.len(), 1, "{what} {}", message(&window));
        let place = window.state().session().place(&copy[0]).unwrap().center();
        // La grille l'arrondit.
        near(pos2(place.x as f32, place.y as f32), 24.0);
    }
}

/// Un équipement posé sans pointeur, puis un que Tab choisit, se voient à côté du tiroir.
#[test]
fn ce_qui_vient_sans_pointeur_se_voit_a_cote_du_tiroir() {
    for (size, width) in cases() {
        let mut window = sized(size, Sample::Siege);
        drawer(&mut window, width);
        let end = end(size, width);
        // Tout le plan, sous le tiroir.
        put(&mut window, "Internet", pos2(size[0] - 100.0, 300.0));
        window.event(Event::PointerGone);
        window.key_press(Key::Tab);
        window.run();
        let mut count = 0;
        for _ in 0..13 {
            let session = window.state().session();
            if let Some(place) = session.current().and_then(|id| session.place(id)) {
                count += 1;
                assert!(
                    place.max.x <= f64::from(end) + 0.1 && place.min.x >= -0.1,
                    "{size:?} {width} {place:?}"
                );
            }
            window.key_press(Key::Tab);
            window.run();
        }
        assert!(count > 5, "{size:?} {width} {count}");
    }
}

/// Un message est au milieu de ce que laisse le tiroir, sans passer dessous.
#[test]
fn le_message_est_a_cote_du_tiroir() {
    for (size, width) in cases() {
        let mut window = sized(size, Sample::Siege);
        drawer(&mut window, width);
        key(&mut window, Key::Tab);
        window.state_mut().session_mut().select_only([]);
        window.key_press_modifiers(Modifiers::COMMAND, Key::A);
        window.run();
        key(&mut window, Key::Delete);
        settle(&mut window);
        let (said, end) = (area(&window, "Message"), end(size, width));
        assert!(
            said.is_positive() && !message(&window).is_empty(),
            "{size:?} {width}"
        );
        // Dans 148 px, le bouton et un mot ne tiennent plus : un tiroir de 460 ne s'ouvre pas dans une fenêtre si étroite.
        if end > 200.0 {
            assert!(
                (said.center().x - end / 2.0).abs() <= 1.0,
                "{size:?} {width} {said:?}"
            );
            assert!(
                said.left() >= 0.0 && said.right() <= end,
                "{size:?} {width} {said:?}"
            );
            assert!(
                !said.intersects(area(&window, "Outils")),
                "{size:?} {width} {said:?}"
            );
        }
    }
}

/// Le nom qui s'écrit reste à découvert là où le message se pose maintenant.
#[test]
fn le_message_laisse_voir_le_nom_a_cote_du_tiroir() {
    let mut moved = 0;
    for (size, width) in cases().filter(|(size, width)| end(*size, *width) > 400.0) {
        let mut window = sized(size, Sample::Siege);
        drawer(&mut window, width);
        // Un message : rien ne le chasse pendant que l'on renomme.
        let copied = |window: &mut Window| {
            window.key_press_modifiers(Modifiers::COMMAND, Key::C);
            window.run();
        };
        let place = at(&window, "SW-Core");
        click(&mut window, place, Modifiers::NONE);
        copied(&mut window);
        let said = area(&window, "Message");
        assert!(said.is_positive() && !message(&window).is_empty());
        // À son bord gauche : au milieu de la fenêtre, il n'y toucherait pas.
        put(&mut window, "SW-Core", said.left_center() - vec2(20.0, 24.0));
        key(&mut window, Key::F2);
        window.run();
        let field = window.query_all_by_role(Role::TextInput).next().unwrap().rect();
        let now = area(&window, "Message");
        if message(&window).is_empty() {
            continue;
        }
        moved += 1;
        assert!(
            !now.intersects(field),
            "{size:?} {width} {now:?} {field:?} {said:?}"
        );
    }
    assert!(moved > 3, "{moved}");
}

/// Le plan glisse pour le tiroir, puis revient ; en route aussi, et rouvert pendant qu'il revient.
#[test]
fn le_plan_glisse_pour_le_tiroir_puis_revient() {
    for (size, width) in cases() {
        for animated in [false, true] {
            let mut window = sized(size, Sample::Siege);
            put(&mut window, "SW-Core", pos2(size[0] - 60.0, 300.0));
            if animated {
                animate(&mut window);
            }
            let before = view(&window);
            let undoes = window.state().session().can_undo();
            beside(&mut window, size, width, "SW-Core");
            let icon = places(&window, "SW-Core").0;
            assert!((icon.right() - end(size, width) + 24.0).abs() < 0.1, "{icon:?}");
            let slid = view(&window);
            assert_eq!(slid.zoom, before.zoom);
            assert_eq!(window.state_mut().drawer_mut().slid().1, egui::Vec2::ZERO);
            window.state_mut().drawer_mut().close();
            window.run_steps(3);
            assert_eq!(view(&window) == before, !animated);
            // Rouvert en chemin.
            window.state_mut().drawer_mut().open(width);
            window.run_steps(2);
            close_drawer(&mut window);
            assert_eq!(view(&window), before, "{size:?} {width} {animated}");
            // Rouvert sans rien demander de plus, il finit de revenir.
            beside(&mut window, size, width, "SW-Core");
            window.state_mut().drawer_mut().close();
            window.run_steps(3);
            drawer(&mut window, width);
            assert!((view(&window).origin.x - before.origin.x).abs() < 1e-3);
            close_drawer(&mut window);
            assert_eq!(view(&window), before, "{size:?} {width} {animated}");
            assert_eq!(window.state().session().can_undo(), undoes);
        }
    }
}

/// Bougé par l'utilisateur, tiroir ouvert, le plan est à lui.
#[test]
fn un_plan_deplace_tiroir_ouvert_ne_revient_pas() {
    let size = [900.0, 700.0];
    for ports in [false, true] {
        let mut window = sized(size, Sample::Siege);
        put(&mut window, "SW-Core", pos2(860.0, 400.0));
        beside(&mut window, size, 340.0, "SW-Core");
        if ports {
            letters(&mut window, "c");
            let place = at(&window, "SW-Core");
            click(&mut window, place, Modifiers::NONE);
            window.run();
        }
        window.state_mut().session_mut().pan_by(-30.0, 10.0);
        let own = view(&window);
        window.run();
        if ports {
            close(&mut window);
        }
        close_drawer(&mut window);
        assert_eq!(view(&window), own, "{ports}");
    }
}

/// Un autre onglet, tiroir ouvert : chaque schéma garde sa vue.
#[test]
fn changer_d_onglet_tiroir_ouvert_rend_la_vue() {
    let size = [1280.0, 800.0];
    let mut window = sized(size, Sample::Siege);
    put(&mut window, "SW-Core", pos2(1200.0, 400.0));
    let before = view(&window);
    beside(&mut window, size, 340.0, "SW-Core");
    assert!(view(&window) != before);
    window.key_press_modifiers(Modifiers::COMMAND, Key::N);
    settle(&mut window);
    let other = view(&window);
    // Toujours ouvert, il fait encore sa place dans l'autre.
    assert!((area(&window, "Outils").center().x - end(size, 340.0) / 2.0).abs() <= 1.0);
    window.key_press_modifiers(Modifiers::COMMAND, Key::Tab);
    settle(&mut window);
    assert_eq!(view(&window), before);
    close_drawer(&mut window);
    assert_eq!(view(&window), before);
    window.key_press_modifiers(Modifiers::COMMAND, Key::Tab);
    settle(&mut window);
    assert_eq!(view(&window), other);
}

/// La fenêtre change de taille, tiroir ouvert, avec ou sans le menu des ports : une fois tout fermé, la vue est celle d'une fenêtre où rien
/// ne s'est ouvert.
#[test]
fn la_fenetre_change_de_taille_tiroir_ouvert() {
    let mut slides = 0;
    for (from, to) in [
        ([900.0, 700.0], [1280.0, 800.0]),
        ([1280.0, 800.0], [900.0, 700.0]),
        ([3440.0, 1440.0], [792.0, 600.0]),
        ([620.0, 540.0], [3440.0, 1440.0]),
    ] {
        for own in [false, true] {
            for (ports, animated) in [(false, false), (true, false), (true, true)] {
                let run = |opens: bool| {
                    let mut window = sized(from, Sample::Siege);
                    if own {
                        put(&mut window, "SW-Core", pos2(from[0] - 50.0, 300.0));
                    }
                    if animated {
                        animate(&mut window);
                    }
                    let before = view(&window);
                    if opens {
                        beside(&mut window, from, 340.0, "SW-Core");
                    }
                    if opens && ports {
                        letters(&mut window, "c");
                        let place = at(&window, "SW-Core");
                        click(&mut window, place, Modifiers::NONE);
                        window.run();
                        assert!(menu(&window).is_positive());
                    }
                    slides += usize::from(view(&window) != before);
                    window.set_size(egui::Vec2::from(to));
                    window.run();
                    if opens {
                        // Le tiroir d'abord, le menu ensuite.
                        close_drawer(&mut window);
                        if ports {
                            close(&mut window);
                        }
                    }
                    settle(&mut window);
                    view(&window)
                };
                let mut run = run;
                let (with, alone) = (run(true), run(false));
                assert_eq!(with, alone, "{from:?} {to:?} {own} {ports} {animated}");
            }
        }
    }
    assert!(slides > 12, "{slides}");
}

/// Le menu des ports tient dans ce que laisse le tiroir, et ne cache pas l'équipement.
#[test]
fn le_menu_des_ports_est_a_cote_du_tiroir() {
    for (size, width) in cases().filter(|(size, width)| end(*size, *width) > 400.0) {
        let mut window = sized(size, Sample::Siege);
        put(&mut window, "SW-Core", pos2(size[0] - 60.0, 300.0));
        beside(&mut window, size, width, "SW-Core");
        letters(&mut window, "c");
        let place = at(&window, "SW-Core");
        click(&mut window, place, Modifiers::NONE);
        window.run();
        let (panel, icon) = (menu(&window), places(&window, "SW-Core").0);
        let what = format!("{size:?} {width} {panel:?} {icon:?}");
        assert!(
            panel.is_positive() && panel.right() <= end(size, width) - EDGE + 1.0,
            "{what}"
        );
        assert!(panel.left() >= EDGE - 1.0 && !panel.intersects(icon), "{what}");
        assert_eq!(window.state().tools().asks().unwrap().0, &id(&window, "SW-Core"));
    }
}

/// Le menu des ports est ouvert quand le tiroir arrive : il trouve sa nouvelle place, et l'équipement se voit, que le plan glisse ou non.
#[test]
fn le_menu_des_ports_suit_le_tiroir_qui_arrive() {
    for (size, width) in cases().filter(|(size, width)| end(*size, *width) > 400.0) {
        let run = |animated: bool| {
            let mut window = sized(size, Sample::Siege);
            if animated {
                animate(&mut window);
            }
            put(&mut window, "SW-Core", pos2(size[0] - 60.0, 300.0));
            letters(&mut window, "c");
            let place = at(&window, "SW-Core");
            click(&mut window, place, Modifiers::NONE);
            window.run();
            beside(&mut window, size, width, "SW-Core");
            settle(&mut window);
            let (panel, icon) = (menu(&window), places(&window, "SW-Core").0);
            let what = format!("{size:?} {width} {animated} {panel:?} {icon:?}");
            assert!(icon.left() >= 0.0 && icon.right() <= end(size, width), "{what}");
            assert!(!panel.intersects(icon), "{what}");
            (panel, icon.center())
        };
        let ((still, one), (slid, other)) = (run(false), run(true));
        assert_eq!(still, slid, "{size:?} {width}");
        assert!((one - other).length() < 0.5, "{size:?} {width} {one:?} {other:?}");
    }
}

/// Le menu des ports quitté au clavier, l'équipement qui a le clavier ne reste pas sous le tiroir.
#[test]
fn le_clavier_ne_revient_pas_sous_le_tiroir() {
    for (size, width) in cases().filter(|(size, width)| end(*size, *width) > 400.0) {
        let mut window = sized(size, Sample::Siege);
        drawer(&mut window, width);
        put(&mut window, "SW-Core", pos2(size[0] - 60.0, 300.0));
        letters(&mut window, "c");
        let place = at(&window, "SW-Core");
        click(&mut window, place, Modifiers::NONE);
        window.run();
        key(&mut window, Key::ArrowRight);
        key(&mut window, Key::Escape);
        settle(&mut window);
        let icon = places(&window, "SW-Core").0;
        assert!(icon.right() <= end(size, width), "{size:?} {width} {icon:?}");
    }
}

/// La fenêtre change de taille : la barre du bas, plus courte ou plus longue, est au milieu dès la première image.
#[test]
fn la_barre_du_bas_est_au_milieu_des_la_premiere_image() {
    for width in [0.0, 340.0] {
        let mut window = sized([1400.0, 800.0], Sample::Siege);
        if width > 0.0 {
            drawer(&mut window, width);
        }
        let taken = if width > 0.0 { width + EDGE } else { 0.0 };
        for wide in [900.0, 800.0, 1400.0, 1100.0, 3440.0] {
            window.set_size(vec2(wide, 800.0));
            window.step();
            let left = area(&window, "Outils").left();
            window.run();
            let bar = area(&window, "Outils");
            assert_eq!(bar.left(), left, "{width} {wide}");
            assert!(
                (bar.center().x - (wide - taken) / 2.0).abs() <= 1.0,
                "{width} {wide} {bar:?}"
            );
        }
    }
}
