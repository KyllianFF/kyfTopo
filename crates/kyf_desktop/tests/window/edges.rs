//! Les cas limites : ce qui arrive quand un message, un menu, une question ou un essai croise autre chose.

use super::*;

/// Le menu s'ouvre au relâchement du bouton droit.
fn right_click(window: &mut Window, pos: egui::Pos2) {
    window.event(Event::PointerMoved(pos));
    for pressed in [true, false] {
        window.event(button(PointerButton::Secondary, pos, pressed));
        window.step();
    }
    window.run_steps(3);
}

/// Laisse la fenêtre dormir, puis dessine une seule image.
fn sleep(window: &mut Window, seconds: f64) {
    let now = window.ctx.input(|input| input.time);
    window.input_mut().time = Some(now + seconds);
    window.step();
    window.input_mut().time = None;
}

/// Vrai si le lecteur d'écran a de quoi lire ceci dans un message.
fn says(window: &Window, text: &str) -> bool {
    let mut nodes = window.root().children_recursive();
    nodes.any(|node| {
        let node = node.accesskit_node();
        node.role() == Role::Status && node.label().is_some_and(|label| label.contains(text))
    })
}

/// Vrai si ce texte est peint.
fn shows(window: &Window, text: &str) -> bool {
    let mut shapes = window.output().shapes.iter();
    shapes.any(|clipped| matches!(&clipped.shape, Shape::Text(own) if own.galley.text().contains(text)))
}

fn has(window: &Window, name: &str) -> bool {
    let mut devices = window.state().session().document().devices().iter();
    devices.any(|device| device.name == name)
}

fn id(window: &Window, name: &str) -> Option<ObjectId> {
    let mut devices = window.state().session().document().devices().iter();
    let device = devices.find(|device| device.name == name);
    device.map(|device| device.id.clone())
}

fn select(window: &mut Window, name: &str) {
    let id = id(window, name);
    assert!(id.is_some(), "{name} n'est pas dans ce schéma");
    window.state_mut().session_mut().select(id);
    window.run();
}

/// Attend que le calcul en route ait échoué.
fn fail(window: &mut Window) {
    for frame in 0..150 {
        // Sous charge, le calcul qui échoue met du temps à le dire ; plus d'images effaceraient le message.
        std::thread::sleep(Duration::from_millis(if frame < 100 { 1 } else { 10 }));
        window.step();
    }
}

/// Vrai si le message a son bouton « Annuler ».
fn offers_undo(window: &Window) -> bool {
    let place = area(window, "Message");
    let mut buttons = window.query_all_by_role_and_label(Role::Button, "Annuler");
    buttons.any(|node| place.contains_rect(node.rect()))
}

const BROKEN: &str = "Le plan ne peut pas se redessiner";

#[test]
fn le_message_garde_le_temps_qui_lui_restait_quand_le_pointeur_s_en_va() {
    let mut window = window(Sample::Siege);
    select(&mut window, "PC-101");
    window.key_press(Key::Delete);
    settle(&mut window);
    window.hover_at(area(&window, "Message").left_center() + vec2(30.0, 0.0));
    window.run_steps(3);
    // Le pointeur dessus, rien ne bouge : la fenêtre dort. L'image suivante est celle de son départ.
    window.event(Event::PointerMoved(pos2(300.0, 300.0)));
    sleep(&mut window, 20.0);
    sleep(&mut window, 0.016);
    assert!(says(&window, "PC-101 retiré"));
    sleep(&mut window, 2.0);
    window.step();
    assert!(says(&window, "PC-101 retiré"));
    // Le temps où la fenêtre dort sans pointeur dessus, lui, compte.
    sleep(&mut window, 5.0);
    window.step();
    assert!(!says(&window, "PC-101 retiré"));
}

#[test]
fn un_appui_ou_la_molette_sur_le_plan_ferment_le_menu() {
    let open = |window: &Window| window.query_by_label("Retirer").is_some();
    let mut window = window(Sample::Siege);
    let (core, pc) = (at(&window, "SW-Core"), at(&window, "PC-101"));
    right_click(&mut window, core);
    assert!(open(&window));
    drag(&mut window, pc, pc + vec2(-60.0, 40.0));
    assert!(!open(&window));
    release(&mut window, pc + vec2(-60.0, 40.0));
    settle(&mut window);
    assert!(!open(&window));

    right_click(&mut window, core);
    assert!(open(&window));
    window.hover_at(pos2(60.0, 400.0));
    window.step();
    assert!(open(&window));
    wheel(&window, MouseWheelUnit::Line, 0.0, 1.0);
    window.run();
    assert!(!open(&window));

    // Un second clic droit : le menu passe à l'autre objet.
    let (core, pc) = (at(&window, "SW-Core"), at(&window, "PC-101"));
    right_click(&mut window, core);
    right_click(&mut window, pc);
    assert!(open(&window));
    assert_eq!(names_chosen(&window), ["PC-101"]);
}

#[test]
fn le_menu_agit_sur_ce_pour_quoi_il_s_est_ouvert() {
    let mut window = window(Sample::Siege);
    let core = at(&window, "SW-Core");
    right_click(&mut window, core);
    let other = id(&window, "PC-101");
    window.state_mut().session_mut().select(other);
    window.run();
    let menu = area(&window, "Menu du plan");
    let named = |name: &str| {
        let shapes = window.output().shapes.iter();
        let mut texts = shapes.filter_map(|clipped| match &clipped.shape {
            Shape::Text(text) if menu.contains(text.pos) => Some(text.galley.text()),
            _ => None,
        });
        texts.any(|text| text == name)
    };
    assert!(named("SW-Core") && !named("PC-101"));
    window.get_by_label("Retirer").click();
    settle(&mut window);
    assert!(!has(&window, "SW-Core") && has(&window, "PC-101"));
}

/// Le contraste de deux couleurs, comme le compte WCAG.
fn contrast(one: egui::Color32, two: egui::Color32) -> f32 {
    let light = |color: egui::Color32| {
        let [red, green, blue, _] = egui::Rgba::from(color).to_array();
        0.2126 * red + 0.7152 * green + 0.0722 * blue + 0.05
    };
    let (one, two) = (light(one), light(two));
    one.max(two) / one.min(two)
}

/// Le plus faible contraste des textes de cette ligne avec le dernier fond peint dessous.
fn weakest(window: &Window, line: egui::Rect) -> f32 {
    let mut fill = egui::Color32::TRANSPARENT;
    let mut weakest = f32::INFINITY;
    for clipped in &window.output().shapes {
        match &clipped.shape {
            Shape::Rect(rect) if rect.fill.is_opaque() && rect.rect.contains_rect(line.shrink(1.0)) => {
                // Ce qui était écrit dessous ne se voit plus.
                (fill, weakest) = (rect.fill, f32::INFINITY);
            }
            Shape::Text(text) if line.contains(text.pos) => {
                assert!(fill.is_opaque());
                let own = text.galley.job.sections[0].format.color;
                let own = if own == egui::Color32::PLACEHOLDER {
                    text.fallback_color
                } else {
                    own
                };
                weakest = weakest.min(contrast(own, fill));
            }
            _ => {}
        }
    }
    assert!(weakest.is_finite(), "rien d'écrit sur cette ligne");
    weakest
}

#[test]
fn chaque_ligne_se_lit_au_survol_et_au_clavier_dans_les_quatre_themes() {
    type Open = fn(&mut Window);
    let menus: [(Role, Open); 4] = [
        (Role::MenuItem, |window| {
            let core = at(window, "SW-Core");
            right_click(window, core);
        }),
        (Role::MenuItem, |window| {
            window.get_by_label("Menu de kyfTopo").click();
        }),
        (Role::MenuItem, |window| {
            window.get_by_label("Mes schémas").click();
            window.run();
            window.get_by_label("Menu de kyfTopo").click();
        }),
        (Role::ListBoxOption, |window| {
            seek(window);
            typed(window, "sw");
        }),
    ];
    let mut low = Vec::new();
    for (theme, high) in [
        (Theme::Light, false),
        (Theme::Dark, false),
        (Theme::Light, true),
        (Theme::Dark, true),
    ] {
        for (role, open) in menus {
            let mut window = build(builder(theme, [900.0, 700.0], 1.0), Sample::Siege);
            theme::set_contrast(&window.ctx, high);
            window.run();
            open(&mut window);
            window.run();
            let lines: Vec<_> = window
                .query_all_by_role(role)
                .map(|node| (node.accesskit_node().label().unwrap_or_default(), node.rect()))
                .collect();
            assert!(lines.len() > 1);
            for (name, place) in &lines {
                window.hover_at(place.center());
                window.run_steps(2);
                low.push((weakest(&window, *place), name.clone(), theme, high, "survol"));
            }
            if role == Role::ListBoxOption {
                continue;
            }
            window.hover_at(pos2(450.0, 500.0));
            for _ in &lines {
                window.key_press(Key::ArrowDown);
                window.run();
                let mut nodes = window.root().children_recursive();
                let node = nodes.find(|node| node.accesskit_node().is_focused()).unwrap();
                let (name, place) = (node.accesskit_node().label().unwrap_or_default(), node.rect());
                drop(nodes);
                low.push((weakest(&window, place), name, theme, high, "clavier"));
            }
        }
    }
    assert!(low.iter().any(|(_, name, ..)| name == "Retirer"));
    low.retain(|(contrast, ..)| *contrast < 4.5);
    assert!(low.is_empty(), "{low:#?}");
}

#[test]
fn un_texte_choisi_se_lit_dans_les_quatre_themes() {
    for (theme, high) in [
        (Theme::Light, false),
        (Theme::Dark, false),
        (Theme::Light, true),
        (Theme::Dark, true),
    ] {
        let mut window = build(builder(theme, [900.0, 700.0], 1.0), Sample::Siege);
        theme::set_contrast(&window.ctx, high);
        window.run();
        let own = window.ctx.global_style().visuals.selection;
        let own = contrast(own.stroke.color, own.bg_fill);
        assert!(own >= 4.5, "{theme:?} {high} {own}");
    }
}

#[test]
fn autres_commandes_s_ouvre_au_clavier() {
    for key in [Key::Enter, Key::Space] {
        for hovers in [false, true] {
            let mut window = window(Sample::Siege);
            let place = window.get_by_label("Menu de kyfTopo").rect().center();
            window.hover_at(if hovers { place } else { pos2(300.0, 300.0) });
            // Par Tab : la bulle se montre.
            for _ in 0..200 {
                window.key_press(Key::Tab);
                window.step();
                if focused(&window).as_deref() == Some("Menu de kyfTopo") {
                    break;
                }
            }
            window.run_steps(60);
            assert_eq!(focused(&window).as_deref(), Some("Menu de kyfTopo"));
            window.key_press(key);
            window.run_steps(5);
            assert!(window.query_by_label_contains("Passer au thème").is_some());
        }
    }
}

/// Un appui sur Échap, un effet.
#[test]
fn echap_rend_d_abord_le_clavier() {
    for name in [SEARCH, "Tout voir"] {
        let mut window = window(Sample::Siege);
        select(&mut window, "PC-101");
        if name == SEARCH {
            seek(&mut window);
        } else {
            window.get_by_label(name).focus();
            window.run();
        }
        assert_eq!(focused(&window).as_deref(), Some(name));
        window.key_press(Key::Escape);
        window.run();
        assert_ne!(focused(&window).as_deref(), Some(name));
        assert_eq!(names_chosen(&window), ["PC-101"], "{name}");
        window.key_press(Key::Escape);
        window.run();
        assert!(names_chosen(&window).is_empty(), "{name}");
    }
    // Sur un bouton, la recherche encore ouverte se ferme d'abord, et le clavier reste sur le bouton.
    let mut window = build(builder(Theme::Light, [620.0, 700.0], 1.0), Sample::Siege);
    seek(&mut window);
    typed(&window, "sw");
    window.run();
    window.get_by_label("Tout voir").focus();
    window.run();
    window.key_press(Key::Escape);
    window.run();
    assert_eq!(window.state().searched(), "");
    assert_eq!(focused(&window).as_deref(), Some("Tout voir"));
    window.key_press(Key::Escape);
    window.run();
    assert_ne!(focused(&window).as_deref(), Some("Tout voir"));
    // Quand le champ est dans l'en-tête, le quitter ferme ses résultats.
    let mut window = self::window(Sample::Siege);
    seek(&mut window);
    typed(&window, "sw");
    window.run();
    assert!(is_shown(&window, "Recherche"));
    window.get_by_label("Tout voir").focus();
    window.run();
    assert_eq!(window.state().searched(), "");
    assert!(!is_shown(&window, "Recherche"));
    assert_eq!(focused(&window).as_deref(), Some("Tout voir"));
}

#[test]
fn echap_apres_un_bouton_disparu_agit_tout_de_suite() {
    let mut window = window(Sample::Siege);
    select(&mut window, "PC-101");
    window.key_press(Key::Delete);
    settle(&mut window);
    select(&mut window, "SW-Core");
    let place = area(&window, "Message");
    let buttons = window.query_all_by_role_and_label(Role::Button, "Annuler");
    let mut buttons = buttons.filter(|node| place.contains_rect(node.rect()));
    buttons.next().unwrap().focus();
    drop(buttons);
    window.run();
    window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    settle(&mut window);
    assert_eq!(names_chosen(&window), ["SW-Core"]);
    window.key_press(Key::Escape);
    window.run();
    assert!(names_chosen(&window).is_empty());
}

#[test]
fn apres_un_echec_annuler_n_est_offert_que_pour_une_action_nouvelle() {
    let mut window = window(Sample::Siege);
    window.state_mut().compute_with(|_| panic!("panne voulue"));
    select(&mut window, "PC-101");
    for _ in 0..2 {
        window.key_press(Key::ArrowLeft);
        fail(&mut window);
    }
    assert!(says(&window, BROKEN) && offers_undo(&window));
    // Le document d'avant échoue aussi : l'annuler encore déferait une action qui n'y est pour rien.
    window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    fail(&mut window);
    assert!(says(&window, BROKEN) && !offers_undo(&window));
}

#[test]
fn rien_ne_passe_par_dessus_la_question_de_fermeture() {
    let mut window = window(Sample::Siege);
    window.state_mut().compute_with(|_| {
        std::thread::sleep(Duration::from_millis(30));
        panic!("panne voulue")
    });
    let from = at(&window, "PC-101");
    drag(&mut window, from, from + vec2(-60.0, 40.0));
    release(&mut window, from + vec2(-60.0, 40.0));
    ask_to_close(&mut window);
    fail(&mut window);
    assert!(window.query_by_label("Rester").is_some());
    assert!(!shows(&window, BROKEN) && !says(&window, BROKEN) && !offers_undo(&window));
    // F12 non plus n'agit pas dessous.
    window.key_press(Key::F12);
    window.run();
    assert!(window.query_by_label("Lancer l'essai").is_none());
    // Il attendait la réponse, avec tout son temps.
    window.key_press(Key::Escape);
    window.run_steps(3);
    assert!(window.query_by_label("Rester").is_none());
    assert!(shows(&window, BROKEN) && says(&window, BROKEN) && offers_undo(&window));
}

#[test]
fn la_question_se_ferme_des_que_le_travail_est_garde() {
    let mut window = window(Sample::Siege);
    select(&mut window, "PC-101");
    window.key_press(Key::Delete);
    settle(&mut window);
    ask_to_close(&mut window);
    window.run();
    assert!(window.query_by_label("Rester").is_some());
    // Le disque répond de nouveau : le travail est gardé.
    let disk = kyf_desktop::store::Nowhere::new(true);
    window.state_mut().set_store(Box::new(disk));
    window.run_steps(200);
    assert!(window.query_by_label("Rester").is_none());
}

#[test]
fn fermer_pendant_un_deplacement_pose_la_question() {
    use egui::ViewportCommand::CancelClose;
    let start = |keyboard: bool| {
        let mut window = window(Sample::Siege);
        select(&mut window, "PC-101");
        let from = at(&window, "PC-101");
        if keyboard {
            window.key_down(Key::ArrowRight);
            window.run_steps(3);
        } else {
            drag(&mut window, from, from + vec2(-40.0, 60.0));
        }
        (window, from)
    };
    for keyboard in [false, true] {
        let (mut window, from) = start(keyboard);
        let to = at(&window, "PC-101");
        assert_ne!(from, to);
        // Sur le plan : un bandeau fait descendre ce qui se voit.
        let place = |window: &Window| {
            let devices = window.state().session().document().devices().to_vec();
            let one = devices.into_iter().find(|device| device.name == "PC-101");
            one.unwrap().position
        };
        let start = place(&window);
        ask_to_close(&mut window);
        assert!(sent(&window, &CancelClose), "clavier : {keyboard}");
        window.run();
        assert!(window.query_by_label("Rester").is_some());
        assert!(shows(&window, "n'est pas enregistré"));
        // On reste : l'équipement est où on l'avait mené, et cela s'annule.
        window.key_press(Key::Escape);
        window.run();
        if keyboard {
            window.key_up(Key::ArrowRight);
        } else {
            release(&mut window, to);
        }
        settle(&mut window);
        assert_ne!(place(&window), start);
        window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        settle(&mut window);
        assert_eq!(place(&window), start);
        assert!(!window.state().session().can_undo());
    }
    // Un cadre de sélection ne change rien : la fenêtre se ferme.
    let mut window = window(Sample::Siege);
    drag(&mut window, pos2(60.0, 380.0), pos2(120.0, 440.0));
    ask_to_close(&mut window);
    assert!(!sent(&window, &CancelClose));
}

#[test]
fn changer_de_schema_pendant_l_essai_rend_d_abord_la_vue() {
    let mut window = window(Sample::Siege);
    let view = window.state().session().view();
    window.key_press(Key::F12);
    window.run();
    window.get_by_label("Lancer l'essai").click();
    window.run_steps(120);
    assert_ne!(window.state().session().view(), view);
    window.get_by_label("Nouveau schéma").click();
    window.run_steps(4);
    window
        .get_by_label("Nouveau schéma, onglet 1 sur 2, sans fichier")
        .click();
    window.run_steps(4);
    assert_eq!(window.state().session().view(), view);
}

/// Le bouton du message vient juste après le dernier objet du plan.
#[test]
fn le_bouton_du_message_s_atteint_par_tab_et_rend_le_clavier_au_plan() {
    let mut window = window(Sample::Siege);
    let before = window.state().session().document().clone();
    let mut count = 0;
    while focused(&window).as_deref() != Some("Sélection") {
        window.key_press(Key::Tab);
        window.run();
        count += 1;
        assert!(count < 200);
    }
    let mut window = self::window(Sample::Siege);
    for _ in 1..count {
        window.key_press(Key::Tab);
        window.run();
    }
    window.key_press(Key::Enter);
    window.key_press(Key::Delete);
    settle(&mut window);
    assert_ne!(*window.state().session().document(), before);
    assert!(says(&window, "retiré. Ctrl+Z annule."));
    window.key_press(Key::Tab);
    window.run();
    let mut nodes = window.root().children_recursive();
    let node = nodes.find(|node| node.accesskit_node().is_focused()).unwrap();
    assert!(area(&window, "Message").contains_rect(node.rect()));
    drop(nodes);
    // Tant que le clavier y est, il reste.
    window.run_steps(60 * 7);
    assert!(offers_undo(&window));
    window.key_press(Key::Enter);
    settle(&mut window);
    assert_eq!(*window.state().session().document(), before);
    assert!(window.state().session().current().is_some());
    let first = focused(&window).unwrap();
    window.key_press(Key::Tab);
    window.run();
    assert!(window.state().session().current().is_some());
    assert_ne!(focused(&window).unwrap(), first);
}

#[test]
fn apres_une_recherche_le_clavier_va_a_l_equipement_trouve() {
    for clicks in [false, true] {
        let mut window = window(Sample::Siege);
        seek(&mut window);
        typed(&window, "PC-101");
        window.run();
        if clicks {
            let line = window.query_all_by_role(Role::ListBoxOption).next();
            line.unwrap().click();
        } else {
            window.key_press(Key::Enter);
        }
        window.run();
        assert_eq!(names_chosen(&window), ["PC-101"]);
        assert!(focused(&window).unwrap().contains("PC-101"));
        assert_eq!(window.state().session().current(), id(&window, "PC-101").as_ref());
        let from = at(&window, "PC-101");
        window.key_press(Key::ArrowRight);
        settle(&mut window);
        assert!(at(&window, "PC-101").x > from.x);
        window.key_press(Key::Delete);
        settle(&mut window);
        assert!(!has(&window, "PC-101"));
    }
}
