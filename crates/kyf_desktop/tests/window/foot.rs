//! L'en-tête et le pied de page (planche 2U) : chaque action à sa place, à toutes les tailles.

use super::cable::find;
use super::display::press;
use super::follow::view_name;
use super::modify::{at, click, focused};
use super::page_list::{four, open_list, page_tabs};
use super::ports::key;
use super::review::{planche, put};
use super::*;
use kyf_app::model::VlanId;
use kyf_app::tidy::BUSY;

const TOOLS: &str = "Outils";
const BRAND: &str = "Menu de kyfTopo";
const CONTROLS: &str = "Boutons de la fenêtre";
const SIZES: [[f32; 2]; 5] = [
    [470.0, 540.0],
    [620.0, 540.0],
    [900.0, 700.0],
    [1280.0, 800.0],
    [3440.0, 1440.0],
];

/// Le siège en quatre pages, sous une barre de titre à nous.
fn ours(size: [f32; 2]) -> Window {
    let mut window = four(builder(Theme::Light, size, 1.0));
    window.state_mut().draw_window(true);
    settle(&mut window);
    window
}

/// Le VLAN 30, suivi.
fn follow(window: &mut Window) {
    window.state_mut().session_mut().follow(VlanId::new(30));
    window.run();
}

/// Ce qui se presse dans cette barre : son rôle, ce qu'il dit, s'il répond, et sa place.
fn inside(window: &Window, bar: &str) -> Vec<(Role, String, bool, egui::Rect)> {
    let bar = area(window, bar);
    let all = window.root().children_recursive();
    let all = all.filter(|node| {
        let own = node.accesskit_node();
        let is_pressed = matches!(own.role(), Role::Button | Role::Tab | Role::TextInput);
        is_pressed && own.raw_bounds().is_some() && bar.contains(node.rect().center())
    });
    all.map(|node| {
        let own = node.accesskit_node();
        let name = own.label().unwrap_or_default();
        (own.role(), name, !own.is_disabled(), node.rect())
    })
    .collect()
}

/// Ce que dit un bouton dont le nom commence ainsi, dans cette barre.
fn said(window: &Window, bar: &str, name: &str) -> Option<String> {
    let mut all = inside(window, bar).into_iter();
    all.find(|(_, own, ..)| own.starts_with(name))
        .map(|(_, own, ..)| own)
}

/// Les lignes du menu ouvert.
fn lines(window: &Window) -> Vec<String> {
    let all = window.root().children_recursive();
    let all = all.filter(|node| {
        let role = node.accesskit_node().role();
        matches!(
            role,
            Role::MenuItem | Role::MenuItemRadio | Role::MenuItemCheckBox
        )
    });
    all.filter_map(|node| node.accesskit_node().label()).collect()
}

/// Ouvre le menu de ce bouton, lit ses lignes, puis le referme.
fn menu_of(window: &mut Window, bar: &str, name: &str) -> Vec<String> {
    let name = said(window, bar, name).unwrap();
    press(window, &name);
    window.run();
    let found = lines(window);
    key(window, Key::Escape);
    assert_eq!(lines(window), Vec::<String>::new(), "{name}");
    found
}

/// Ce qu'un nœud dit de plus.
fn described(window: &Window, name: &str) -> Option<String> {
    let mut all = window.query_all_by_label(name);
    all.find_map(|node| node.accesskit_node().data().description().map(str::to_owned))
}

/// « Une action, une place » : chacune se trouve à toutes les tailles, sur sa barre ou dans le menu qui la remplace, et jamais aux deux.
#[test]
fn chaque_action_a_une_place_et_une_seule_a_toutes_les_tailles() {
    for size in SIZES {
        for density in [1.0, 1.5] {
            let mut window = four(builder(Theme::Light, size, density));
            window.state_mut().draw_window(true);
            settle(&mut window);
            follow(&mut window);
            let what = format!("{size:?} × {density}");
            let menu = menu_of(&mut window, TITLE_BAR, BRAND);
            let has = |lines: &[String], name: &str| lines.iter().any(|own| own.starts_with(name));
            for name in [
                "Ouvrir",
                "Importer",
                "Enregistrer",
                "Versions précédentes",
                "Paramètres",
                "Passer au thème",
            ] {
                assert!(has(&menu, name), "{what} {name} {menu:?}");
            }
            // Un bouton, ou sa ligne dans le menu de kyfTopo.
            for (button, line) in [
                ("Mes schémas", "Mes schémas"),
                ("Nouveau schéma (", "Nouveau schéma"),
                ("Adresses", "Adresses"),
                ("Revue", "Revue"),
                ("Exporter", "Exporter"),
                ("Présenter", "Présenter"),
            ] {
                let button = if button == "Nouveau schéma (" {
                    "Nouveau schéma"
                } else {
                    button
                };
                let all = inside(&window, TITLE_BAR);
                // L'onglet d'un schéma sans nom dit la même chose que « + ».
                let on_bar = all
                    .iter()
                    .any(|(role, own, ..)| *role == Role::Button && own.starts_with(button));
                assert_ne!(on_bar, has(&menu, line), "{what} {line} {all:?} {menu:?}");
            }
            for name in ["Annuler", "Rétablir", "Chercher un équipement"] {
                assert!(said(&window, TITLE_BAR, name).is_some(), "{what} {name}");
            }
            assert_eq!(inside(&window, CONTROLS).len(), 3, "{what}");
            // Le pied.
            for name in [
                "Réorganiser",
                "Vue\u{a0}:",
                "Revenir à la vue physique",
                "Voisinage",
                "Affichage",
                "Zoom\u{a0}:",
                "Tout voir",
            ] {
                assert!(said(&window, FOOT, name).is_some(), "{what} {name}");
            }
            let view = menu_of(&mut window, FOOT, "Vue\u{a0}:");
            assert!(
                has(&view, "Physique") && has(&view, "VLAN du schéma…"),
                "{what} {view:?}"
            );
            assert!(!has(&view, "Adressage"), "{what} {view:?}");
            let shown = menu_of(&mut window, FOOT, "Affichage");
            assert!(!has(&shown, "Relations du schéma"), "{what} {shown:?}");
            let is_small = said(&window, FOOT, "Zoom avant").is_none();
            let zoom = if is_small {
                menu_of(&mut window, FOOT, "Zoom\u{a0}:")
            } else {
                Vec::new()
            };
            for (name, folded) in [
                ("VLAN précédent", &view),
                ("VLAN suivant", &view),
                ("Légende", &shown),
                ("Zoom avant", &zoom),
                ("Zoom arrière", &zoom),
            ] {
                let on_bar = said(&window, FOOT, name).is_some();
                assert_ne!(on_bar, has(folded, name), "{what} {name} {folded:?}");
            }
            assert!(!is_small || has(&zoom, "Revenir à 100"), "{what} {zoom:?}");
            let arrange = menu_of(&mut window, FOOT, "Réorganiser");
            assert!(has(&arrange, "Ranger par rôle"), "{what} {arrange:?}");
            // Les pages.
            let adds = said(&window, FOOT, "Nouvelle page").is_some();
            open_list(&mut window);
            let in_list = window.query_by_label("Nouvelle page").is_some() && !adds;
            assert_ne!(adds, in_list, "{what}");
            key(&mut window, Key::Escape);
            // Les sept outils, et rien d'autre.
            let tools = inside(&window, TOOLS);
            assert_eq!(tools.len(), 7, "{what} {tools:?}");
            let relation = menu_of(&mut window, TOOLS, "Relation");
            assert!(has(&relation, "Relations du schéma…"), "{what} {relation:?}");
        }
    }
}

/// Deux boutons ne se touchent jamais, et aucun ne sort de sa barre : avec des pages, un VLAN, ou ni l'un ni l'autre.
#[test]
fn aucun_bouton_n_en_couvre_un_autre() {
    for size in SIZES
        .into_iter()
        .chain([[700.0, 600.0], [1024.0, 768.0], [1920.0, 1080.0]])
    {
        for density in [1.0, 1.5] {
            for follows in [false, true] {
                let mut window = four(builder(Theme::Dark, size, density));
                window.state_mut().draw_window(true);
                settle(&mut window);
                if follows {
                    follow(&mut window);
                }
                let screen = window.ctx.content_rect();
                let (top, bottom) = (area(&window, TITLE_BAR), area(&window, FOOT));
                // Les boutons de la fenêtre ont leur propre place, au bout.
                let controls = area(&window, CONTROLS);
                assert_eq!(
                    (top.min, top.height(), controls.height()),
                    (screen.min, 40.0, 40.0)
                );
                assert_eq!((top.right(), controls.max.x), (controls.left(), screen.right()));
                assert_eq!(
                    (bottom.max, bottom.width(), bottom.height()),
                    (screen.max, screen.width(), 32.0)
                );
                let tools = area(&window, TOOLS);
                assert_eq!(tools.bottom(), bottom.top() - 12.0, "{size:?}");
                assert!(
                    (tools.center().x - screen.center().x).abs() <= 1.0,
                    "{size:?} {tools:?}"
                );
                for bar in [TITLE_BAR, FOOT, TOOLS] {
                    let all = inside(&window, bar);
                    let place = area(&window, bar);
                    for (rank, (role, name, _, own)) in all.iter().enumerate() {
                        let what = format!("{size:?} × {density}, {bar}, {name:?} {own:?}");
                        assert!(place.contains_rect(own.shrink(0.1)), "{what}");
                        assert!(own.width() >= 20.0 && own.height() >= 16.0, "{what}");
                        for (other, name, _, place) in &all[rank + 1..] {
                            // La croix d'un schéma est dans son onglet.
                            let is_cross = *role == Role::Tab && *other == Role::Button && bar == TITLE_BAR;
                            let is_over = own.shrink(0.5).intersects(*place);
                            assert!(!is_over || is_cross, "{what} et {name:?} {place:?}");
                        }
                    }
                }
            }
        }
    }
}

/// Une page : un clic y va, un double clic la nomme, un clic droit montre ce que l'on peut en faire. Celle que l'on regarde ouvre la liste.
#[test]
fn les_onglets_des_pages_repondent_a_la_souris() {
    let mut window = ours([1280.0, 800.0]);
    let tabs = page_tabs(&window);
    assert_eq!(tabs.len(), 4, "{tabs:?}");
    assert!(tabs[0].1 && tabs[0].0.contains("page 1 sur 4"), "{tabs:?}");
    click(&mut window, tabs[2].2.center(), Modifiers::NONE);
    window.run();
    assert_eq!(window.state().session().page(), 2);
    assert!(!is_shown(&window, "Pages"));
    let here = page_tabs(&window)[2].clone();
    assert!(here.1);
    click(&mut window, here.2.center(), Modifiers::NONE);
    window.run();
    assert!(is_shown(&window, "Pages"));
    let (list, foot) = (area(&window, "Pages"), area(&window, FOOT));
    assert!(list.bottom() <= foot.top() && list.left() >= 0.0, "{list:?}");
    key(&mut window, Key::Escape);
    assert!(!is_shown(&window, "Pages"));
    // Le menu d'une autre page, sans y aller.
    let other = page_tabs(&window)[1].2.center();
    window.event(Event::PointerMoved(other));
    window.event(button(PointerButton::Secondary, other, true));
    window.step();
    window.event(button(PointerButton::Secondary, other, false));
    window.run();
    assert!(
        lines(&window)
            .iter()
            .any(|own| own.starts_with("Retirer la page"))
    );
    assert_eq!(window.state().session().page(), 2);
    key(&mut window, Key::Escape);
    // Le double clic, assez loin des clics d'avant.
    window.run_steps(40);
    let other = page_tabs(&window)[3].2.center();
    for _ in 0..2 {
        window.event(Event::PointerMoved(other));
        window.event(button(PointerButton::Primary, other, true));
        window.event(button(PointerButton::Primary, other, false));
        window.step();
    }
    window.run();
    assert!(find(&window, Role::TextInput, "Nom de la page").is_some());
}

/// Les pages sont un seul arrêt de Tab ; les flèches vont de l'une à l'autre.
#[test]
fn les_onglets_des_pages_se_suivent_au_clavier() {
    let mut window = ours([1280.0, 800.0]);
    let name = |window: &Window, rank: usize| page_tabs(window)[rank].0.clone();
    let first = name(&window, 0);
    window.get_by_role_and_label(Role::Tab, &first).focus();
    window.run();
    key(&mut window, Key::ArrowRight);
    assert_eq!(focused(&window), Some(name(&window, 1)));
    assert_eq!(
        window.state().session().page(),
        0,
        "la flèche ne change pas de page"
    );
    key(&mut window, Key::Enter);
    assert_eq!(window.state().session().page(), 1);
    key(&mut window, Key::Tab);
    assert_eq!(focused(&window).as_deref(), Some("Nouvelle page"));
    window.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
    window.run();
    assert_eq!(focused(&window), Some(name(&window, 1)), "un seul arrêt");
    for opens in [Key::ArrowDown, Key::Enter] {
        key(&mut window, opens);
        assert!(is_shown(&window, "Pages"), "{opens:?}");
        key(&mut window, Key::Escape);
        assert!(!is_shown(&window, "Pages"));
        assert_eq!(focused(&window), Some(name(&window, 1)), "{opens:?}");
    }
    key(&mut window, Key::F2);
    assert!(find(&window, Role::TextInput, "Nom de la page").is_some());
}

/// Un menu du pied s'ouvre vers le haut, à trois pixels, et tient dans la fenêtre ; Échap rend le clavier à son bouton.
#[test]
fn les_menus_du_pied_s_ouvrent_vers_le_haut() {
    for size in SIZES {
        let mut window = ours(size);
        let view = view_name(&window);
        let zoom = said(&window, FOOT, "Zoom\u{a0}:").unwrap();
        let has_zoom = said(&window, FOOT, "Zoom avant").is_none();
        assert_eq!(has_zoom, size[0] < 620.0);
        let menus = ["Réorganiser".to_owned(), view, "Affichage".to_owned()];
        for button in menus.into_iter().chain(has_zoom.then_some(zoom)) {
            find(&window, Role::Button, &button).unwrap().focus();
            window.run();
            key(&mut window, Key::Enter);
            settle(&mut window);
            let foot = area(&window, FOOT);
            let places = window.ctx.memory(|memory| {
                let layers = memory.areas().visible_layer_ids();
                let layers = layers
                    .into_iter()
                    .filter(|layer| layer.order == egui::Order::Foreground);
                let places = layers.filter_map(|layer| memory.area_rect(layer.id));
                places.collect::<Vec<_>>()
            });
            let screen = window.ctx.content_rect();
            let own = places.iter().find(|place| place.bottom() == foot.top() - 3.0);
            assert!(own.is_some(), "{size:?} {button} {places:?}");
            assert!(screen.contains_rect(*own.unwrap()), "{size:?} {button} {own:?}");
            key(&mut window, Key::Escape);
            assert_eq!(lines(&window), Vec::<String>::new(), "{size:?} {button}");
            assert_eq!(focused(&window), Some(button), "{size:?}");
        }
    }
}

/// À 470 : le pourcentage ouvre ses trois lignes, et chacune zoome.
#[test]
fn sans_moins_ni_plus_le_pourcentage_zoome() {
    let mut window = ours([470.0, 540.0]);
    let zoom = |window: &Window| window.state().session().view().zoom;
    for (line, goes) in [("Zoom avant", 1), ("Zoom arrière", -1), ("Revenir à 100 %", 0)] {
        let before = zoom(&window);
        let button = said(&window, FOOT, "Zoom\u{a0}:").unwrap();
        press(&mut window, &button);
        press(&mut window, line);
        settle(&mut window);
        let after = zoom(&window);
        match goes {
            1 => assert!(after > before),
            -1 => assert!(after < before),
            _ => assert!((after - 1.0).abs() < 1e-9, "{after}"),
        }
    }
}

/// F6 fait le tour : en-tête, plan, tiroir, pied. Maj+F6 le fait à l'envers.
#[test]
fn f6_fait_le_tour_des_parties() {
    let mut window = ours([1280.0, 800.0]);
    let core = at(&window, "SW-Core");
    click(&mut window, core, Modifiers::NONE);
    window.run();
    window.key_press_modifiers(Modifiers::ALT, Key::Enter);
    settle(&mut window);
    let part = |window: &Window| {
        let mut all = window.root().children_recursive();
        let own = all.find(|node| node.accesskit_node().is_focused());
        let Some(own) = own.filter(|own| own.accesskit_node().raw_bounds().is_some()) else {
            return "rien";
        };
        let middle = own.rect().center();
        [TITLE_BAR, FOOT, "Propriétés"]
            .into_iter()
            .find(|name| area(window, name).contains(middle))
            .unwrap_or("plan")
    };
    let mut seen = Vec::new();
    for _ in 0..4 {
        key(&mut window, Key::F6);
        seen.push(part(&window));
    }
    let start = seen.iter().position(|own| *own == TITLE_BAR).unwrap();
    seen.rotate_left(start);
    assert_eq!(seen, [TITLE_BAR, "plan", "Propriétés", FOOT]);
    let mut back = Vec::new();
    for _ in 0..4 {
        window.key_press_modifiers(Modifiers::SHIFT, Key::F6);
        window.run();
        back.push(part(&window));
    }
    let start = back.iter().position(|own| *own == TITLE_BAR).unwrap();
    back.rotate_left(start);
    assert_eq!(back, [TITLE_BAR, FOOT, "Propriétés", "plan"]);
}

/// L ouvre et ferme la légende ; dans un champ, c'est une lettre.
#[test]
fn l_est_la_legende_sauf_dans_un_champ() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut window = ours(size);
        let has = |window: &Window| is_shown(window, "Légende");
        assert!(!has(&window));
        letters(&mut window, "l");
        window.run();
        assert!(has(&window), "{size:?}");
        letters(&mut window, "l");
        window.run();
        assert!(!has(&window), "{size:?}");
        seek(&mut window);
        letters(&mut window, "l");
        window.run();
        assert!(!has(&window), "{size:?}");
    }
}

/// Une touche avec son signe, comme la donne Windows.
fn letters(window: &mut Window, text: &str) {
    super::add::letters(window, text);
}

fn chooses(window: &mut Window, names: &[&str]) {
    let all: Vec<_> = names.iter().map(|name| super::ports::id(window, name)).collect();
    window.state_mut().session_mut().select_only(all);
    window.run();
}

/// Le bouton « Voisinage » : sa place, s'il répond, et s'il est enfoncé.
fn near_button(window: &Window) -> (egui::Rect, bool, bool) {
    let node = find(window, Role::Button, "Voisinage").unwrap();
    let own = node.accesskit_node();
    let is_on = own.toggled() == Some(egui::accesskit::Toggled::True);
    (node.rect(), !own.is_disabled(), is_on)
}

/// Grisé, « Voisinage » dit pourquoi. Il s'allume et s'éteint sans bouger sous la souris, à toutes les tailles, un VLAN suivi ou non.
#[test]
fn voisinage_s_allume_et_s_eteint_au_meme_endroit() {
    for size in SIZES {
        for vlan in [None, Some(30)] {
            let what = format!("{size:?} {vlan:?}");
            let mut window = ours(size);
            let vlan = vlan.and_then(VlanId::new);
            window.state_mut().session_mut().follow(vlan);
            for (names, why) in [
                (&[][..], "Choisissez d'abord un équipement."),
                (&["SW-Core", "FW-1"][..], "Choisissez un seul équipement."),
            ] {
                chooses(&mut window, names);
                let (_, answers, is_on) = near_button(&window);
                assert!(!answers && !is_on, "{what}");
                let said = described(&window, "Voisinage");
                assert!(said.is_some_and(|said| said.contains(why)), "{what}");
            }
            chooses(&mut window, &["SW-Core"]);
            let (place, answers, is_on) = near_button(&window);
            assert!(answers && !is_on, "{what}");
            for turned in [true, false] {
                click(&mut window, place.center(), Modifiers::NONE);
                settle(&mut window);
                assert_eq!(near_button(&window), (place, true, turned), "{what}");
                assert_eq!(window.state().session().neighbours().is_some(), turned, "{what}");
                assert_eq!(
                    window.state().session().following().is_some(),
                    vlan.is_some(),
                    "{what}"
                );
            }
            // Rien de choisi : enfoncé, il répond encore.
            letters(&mut window, "n");
            chooses(&mut window, &[]);
            assert_eq!(near_button(&window), (place, true, true), "{what}");
        }
    }
}

/// La phrase de « Voisinage » passe devant celle du VLAN. Sans sa place, la bulle du bouton la dit.
#[test]
fn la_phrase_du_voisinage_passe_devant_celle_du_vlan() {
    for (size, vlan) in SIZES
        .into_iter()
        .flat_map(|size| [None, VlanId::new(30)].map(|own| (size, own)))
    {
        let mut window = ours(size);
        window.state_mut().session_mut().follow(vlan);
        chooses(&mut window, &["SW-Core"]);
        letters(&mut window, "n");
        window.run();
        settle(&mut window);
        let wanted = window.state().session().neighbours().unwrap().line();
        let foot = area(&window, FOOT);
        let all = window.query_all_by_role(Role::Label);
        let all = all.filter(|node| foot.contains(node.rect().center()));
        let said: Vec<String> = all.filter_map(|node| node.accesskit_node().value()).collect();
        assert!(said.iter().all(|text| *text == wanted), "{size:?} {said:?}");
        // Un VLAN suivi prend déjà, à 1280, la place qu'il lui faudrait.
        let least = if vlan.is_some() { 3440.0 } else { 1280.0 };
        assert!(size[0] < least || said.len() == 1, "{size:?} {said:?}");
        if said.is_empty() {
            let (place, ..) = near_button(&window);
            window.hover_at(place.center());
            window.run_steps(60);
            assert!(window.query_by_label(&wanted).is_some(), "{size:?}");
        }
    }
}

/// Le nombre de « Revue », lu comme à jour. `None` : il n'en dit pas.
fn told(window: &Window) -> Option<String> {
    let all = inside(window, TITLE_BAR);
    let mut all = all.into_iter().map(|(_, name, ..)| name);
    all.find_map(|name| Some(name.strip_prefix("Revue, ")?.to_owned()))
}

/// Le nombre de la Revue : rien tant qu'il n'est pas su. Après un changement, l'ancien n'est plus dit comme à jour, et rien ne bouge.
#[test]
fn un_nombre_perime_ne_se_dit_pas_a_jour() {
    for size in [[620.0, 540.0], [1280.0, 800.0]] {
        let mut window = ours(size);
        put(&mut window, planche());
        assert_eq!(told(&window), None, "{size:?}");
        rest(&mut window);
        let points = window.state().review().points().unwrap();
        assert!(points.count > 0);
        let wanted = kyf_app::review::texts::counted(points.count);
        assert_eq!(told(&window), Some(wanted.clone()), "{size:?}");
        let place = |window: &Window| {
            let mut all = window.query_all_by_role(Role::Button);
            let own = all.find(|node| {
                let name = node.accesskit_node().label().unwrap_or_default();
                name.starts_with("Revue")
            });
            own.unwrap().rect()
        };
        let before = place(&window);
        let device = window.state().session().document().devices()[0].id.clone();
        let moved = kyf_app::Command::Move {
            objects: vec![device],
            by: kyf_app::model::Position { x: 8.0, y: 0.0 },
        };
        window.state_mut().session_mut().play(&moved).unwrap();
        window.run_steps(2);
        assert!(!window.state().review().points().unwrap().is_sure);
        assert_eq!(told(&window), None, "{size:?}");
        assert_eq!(place(&window), before, "{size:?}");
        window.hover_at(before.center());
        window.run_steps(40);
        let old = kyf_app::review::texts::old_tip(points.count);
        assert!(window.query_by_label(&old).is_some(), "{size:?}");
        rest(&mut window);
        assert_eq!(told(&window), Some(wanted), "{size:?}");
    }
}

/// Des postes sans câble, et autant d'adresses en double.
fn doubled(points: usize) -> kyf_app::model::Document {
    use kyf_app::model::{Device, Document, Interface, ObjectId, Position};
    let mut devices = Vec::new();
    for rank in 0..(2 * points).max(1) {
        let (column, row) = ((rank % 24) as f64, (rank / 24) as f64);
        let at = Position {
            x: column * 160.0 - 1200.0,
            y: row * 160.0,
        };
        let mut device = Device::new(ObjectId::new(format!("d{rank}")), "pc", format!("PC-{rank}"), at);
        let mut port = Interface::new(ObjectId::new(format!("p{rank}")), "eth0");
        port.address = Some(format!("10.9.{}.1/24", rank / 2));
        device.interfaces.push(port);
        devices.push(device);
    }
    Document::new("Essai", devices, Vec::new()).unwrap()
}

/// Le nombre de la Revue arrive une seconde après un changement : « Annuler » reste sous la souris, et un second clic annule encore.
#[test]
fn deux_clics_sur_annuler_annulent_deux_fois() {
    for width in [900.0, 1100.0, 1280.0, 1920.0] {
        let mut window = ours([width, 800.0]);
        put(&mut window, doubled(1));
        let session = window.state_mut().session_mut();
        let all = session.document().devices();
        let [first, second] = [0, 1].map(|rank| vec![all[rank].id.clone()]);
        let by = kyf_app::model::Position { x: 8.0, y: 0.0 };
        session
            .play(&kyf_app::Command::Move { objects: first, by })
            .unwrap();
        session
            .play(&kyf_app::Command::Delete { objects: second })
            .unwrap();
        rest(&mut window);
        let counted = |window: &Window| window.state().review().points().unwrap().count;
        let here = window.get_by_label("Annuler").rect();
        assert_eq!(counted(&window), 0, "{width}");
        click(&mut window, here.center(), Modifiers::NONE);
        rest(&mut window);
        assert_eq!(counted(&window), 1, "{width}");
        assert_eq!(window.get_by_label("Annuler").rect(), here, "{width}");
        click(&mut window, here.center(), Modifiers::NONE);
        window.run();
        assert!(!window.state().session().can_undo(), "{width}");
    }
}

/// Aucun point, un, ou plus de 99 : l'en-tête est le même, et le nombre se lit en entier dans son bouton.
#[test]
fn la_revue_garde_la_place_de_son_nombre() {
    for size in SIZES {
        let mut window = ours(size);
        let mut before = None;
        for (points, shown) in [(0, None), (1, Some("1")), (120, Some("99+"))] {
            let what = format!("{size:?}, {points}");
            put(&mut window, doubled(points));
            rest(&mut window);
            let all = inside(&window, TITLE_BAR).into_iter();
            // Les postes du plan passent sous l'en-tête.
            let all = all.filter(|own| !own.1.starts_with("PC-"));
            let all: Vec<egui::Rect> = all.map(|own| own.3).collect();
            assert_eq!(*before.get_or_insert_with(|| all.clone()), all, "{what}");
            let Some(name) = review_name(&window, Role::Button) else {
                assert!(size[0] < 620.0, "{what}");
                continue;
            };
            let place = window.get_by_label(&name).rect();
            let shapes = window.output().shapes.iter();
            let texts = shapes.filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) if place.contains(text.visual_bounding_rect().center()) => Some(text),
                _ => None,
            });
            let texts: Vec<_> = texts.collect();
            assert!(texts.iter().all(|text| !text.galley.elided), "{what}");
            assert!(
                texts
                    .iter()
                    .all(|text| place.contains_rect(text.visual_bounding_rect())),
                "{what}"
            );
            let has = |wanted: &str| texts.iter().any(|text| text.galley.text() == wanted);
            assert!(shown.is_none_or(has), "{what}");
        }
    }
}

/// Ce qui change tout seul dans le pied n'y déplace rien sous la souris : la phrase du VLAN et son nom, le nom d'une page, le zoom. Une
/// fois la souris ailleurs, chacun reprend sa place.
#[test]
fn rien_ne_bouge_dans_le_pied_sous_la_souris() {
    type Act = fn(&mut Window);
    let acts: [(&str, Act); 4] = [
        ("phrase", |window| {
            let session = window.state_mut().session_mut();
            let all = session.document().devices().iter();
            let objects = all.map(|device| device.id.clone()).collect();
            session.play(&kyf_app::Command::Delete { objects }).unwrap();
        }),
        ("VLAN", |window| {
            window.state_mut().session_mut().follow(VlanId::new(99));
        }),
        ("page", |window| {
            let name = "Salle des serveurs du siège".to_owned();
            let command = kyf_app::PageCommand::Rename { page: 1, name };
            let session = window.state_mut().session_mut();
            session.play(&kyf_app::Command::Pages(command)).unwrap();
        }),
        ("zoom", |window| {
            letters(window, "+");
        }),
    ];
    let places = |window: &Window| -> Vec<egui::Rect> {
        let all = inside(window, FOOT);
        all.into_iter().map(|(.., place)| place).collect()
    };
    let mut moves = [0; 4];
    for (rank, (what, act)) in acts.into_iter().enumerate() {
        for width in (620..=1700).step_by(40) {
            let mut window = ours([width as f32, 700.0]);
            follow(&mut window);
            let fit = window.get_by_label("Tout voir").rect().center();
            window.hover_at(fit);
            window.run();
            let before = places(&window);
            act(&mut window);
            window.hover_at(fit);
            settle(&mut window);
            assert_eq!(places(&window), before, "{what}, {width}");
            window.event(Event::PointerGone);
            settle(&mut window);
            moves[rank] += usize::from(places(&window) != before);
        }
    }
    // Les trois premiers changent vraiment une largeur ; le zoom a la sienne.
    assert!(
        moves[..3].iter().all(|count| *count > 0) && moves[3] == 0,
        "{moves:?}"
    );
}

/// F6 depuis un nom que l'on tape : il est gardé, son champ se ferme, et Échap ne le reprend pas.
#[test]
fn f6_garde_le_nom_que_l_on_tape() {
    for modifiers in [Modifiers::NONE, Modifiers::SHIFT] {
        let mut window = ours([1280.0, 800.0]);
        let core = at(&window, "SW-Core");
        click(&mut window, core, Modifiers::NONE);
        window.run();
        key(&mut window, Key::F2);
        window.run();
        let types = |window: &Window| focused(window).as_deref() == Some("Nom de l'équipement");
        assert!(types(&window), "{modifiers:?}");
        letters(&mut window, "Coeur");
        window.run();
        window.key_press_modifiers(modifiers, Key::F6);
        window.run();
        let has = |window: &Window| {
            let mut all = window.state().session().document().devices().iter();
            all.any(|device| device.name == "Coeur")
        };
        assert!(has(&window), "{modifiers:?}");
        assert!(!types(&window), "{modifiers:?}");
        key(&mut window, Key::Escape);
        settle(&mut window);
        assert!(has(&window), "{modifiers:?}");
    }
}

/// Devant un aperçu, l'en-tête et le pied attendent et disent pourquoi. La fenêtre, le zoom et « Tout voir » répondent.
#[test]
fn devant_un_apercu_seuls_le_zoom_et_la_fenetre_repondent() {
    for size in SIZES {
        let mut window = ours(size);
        press(&mut window, "Réorganiser");
        press(&mut window, "Ranger par rôle…");
        window.event(Event::PointerGone);
        settle(&mut window);
        window.run_steps(20);
        assert!(find(&window, Role::Button, "Garder").is_some(), "{size:?}");
        for bar in [TITLE_BAR, CONTROLS, FOOT] {
            for (role, name, answers, _) in inside(&window, bar) {
                let is_free = ["Réduire", "Agrandir", "Fermer"].contains(&&*name)
                    || name.starts_with("Zoom")
                    || name == "Tout voir";
                // Un onglet de schéma n'a pas à attendre : l'aperçu part avec lui.
                if role == Role::Tab && bar == TITLE_BAR || name.starts_with("Fermer «") {
                    continue;
                }
                assert_eq!(answers, is_free, "{size:?} {bar} {name:?}");
                if !is_free {
                    let why = described(&window, &name);
                    assert!(why.is_some_and(|why| why.contains(BUSY)), "{size:?} {name:?}");
                }
            }
        }
        let before = window.state().session().view();
        press(&mut window, "Tout voir");
        window.run_steps(20);
        assert!(find(&window, Role::Button, "Garder").is_some(), "{size:?}");
        assert_eq!(
            window.state().session().view(),
            before,
            "le vrai plan ne bouge pas"
        );
    }
}

/// Les parties de la fenêtre ont leur nom et leur rôle, et le VLAN se dit en entier.
#[test]
fn les_parties_de_la_fenetre_ont_leur_nom() {
    for size in SIZES {
        let mut window = ours(size);
        follow(&mut window);
        for (role, name) in [
            (Role::Banner, TITLE_BAR),
            (Role::TabList, "Schémas ouverts"),
            (Role::Group, TOOLS),
            (Role::ContentInfo, FOOT),
            (Role::TabList, "Pages"),
        ] {
            let all = window.root().children_recursive();
            let mut all = all.filter(|node| node.accesskit_node().label().as_deref() == Some(name));
            let own = all.find(|node| node.accesskit_node().role() == role);
            assert!(own.is_some_and(|own| own.rect().is_positive()), "{size:?} {name}");
        }
        assert_eq!(view_name(&window), "Vue\u{a0}: VLAN 30, Téléphonie, 4 câbles");
        let tab = page_tabs(&window).into_iter().find(|(_, is_here, _)| *is_here);
        assert!(tab.unwrap().0.starts_with("Vue d'ensemble, page 1 sur 4"));
        assert!(said(&window, TITLE_BAR, "Revue").is_none_or(|own| own == "Revue"));
    }
}

/// Lecture seule : ce qui modifie se grise et dit pourquoi, « + » n'est pas là, et le reste sert.
#[test]
fn en_lecture_seule_le_pied_regarde_encore() {
    for size in SIZES {
        let mut window = ours(size);
        window.state_mut().session_mut().freeze(true);
        settle(&mut window);
        assert!(said(&window, FOOT, "Nouvelle page").is_none(), "{size:?}");
        let all = inside(&window, TITLE_BAR)
            .into_iter()
            .chain(inside(&window, FOOT));
        for (_, name, answers, _) in all {
            let waits = ["Annuler", "Rétablir", "Réorganiser", "Voisinage"].contains(&&*name);
            assert_eq!(answers, !waits, "{size:?} {name:?}");
        }
        follow(&mut window);
        open_list(&mut window);
        assert!(window.query_by_label("Nouvelle page").is_none(), "{size:?}");
        key(&mut window, Key::Escape);
        letters(&mut window, "l");
        window.run();
        assert!(is_shown(&window, "Légende"), "{size:?}");
    }
}

/// Le plan gagne ce que les deux îlots du haut prenaient : rien n'y reste que les outils.
#[test]
fn sur_le_plan_il_ne_reste_que_les_outils() {
    for size in SIZES {
        let mut window = ours(size);
        window.run();
        let (top, bottom) = (area(&window, TITLE_BAR), area(&window, FOOT));
        let shown = window.ctx.memory(|memory| {
            let layers = memory.areas().visible_layer_ids();
            let all = layers.into_iter().filter_map(|layer| memory.area_rect(layer.id));
            all.collect::<Vec<_>>()
        });
        let tools = area(&window, TOOLS);
        let screen = window.ctx.content_rect();
        let plan = egui::Rect::from_min_max(top.left_bottom(), bottom.right_top()).shrink(1.0);
        let others: Vec<_> = shown
            .iter()
            .filter(|own| own.intersects(plan) && **own != tools && **own != screen && own.width() > 2.0)
            .collect();
        assert!(others.is_empty(), "{size:?} {others:?}");
    }
}

/// Là où en est le fichier, dans l'en-tête s'il a la place.
fn state_of_file(window: &Window) -> Option<egui::Rect> {
    let bar = area(window, TITLE_BAR);
    let all = window.query_all_by_role(Role::Label);
    let mut all = all.filter(|node| bar.contains(node.rect().center()));
    let own = all.find(|node| {
        let text = node.accesskit_node().value().unwrap_or_default();
        text.starts_with("Pas encore")
    });
    own.map(|own| own.rect())
}

/// « Pas encore de fichier » se lit dans l'en-tête, et la fenêtre se prend par lui. Sans la place, le menu de kyfTopo le dit.
#[test]
fn la_fenetre_se_prend_par_l_etat_du_fichier() {
    for size in SIZES {
        let mut window = ours(size);
        let place = state_of_file(&window);
        assert_eq!(place.is_some(), size[0] >= 1280.0, "{size:?}");
        if let Some(place) = place {
            let zones = window.state_mut().title_bar().zones().clone();
            let center = place.center();
            assert!(zones.drag.iter().any(|zone| zone.contains(center)), "{size:?}");
        }
        press(&mut window, BRAND);
        let said = window.root().children_recursive().any(|node| {
            let text = node.accesskit_node().value().unwrap_or_default();
            text.starts_with("Pas encore") && node.rect().top() > 40.0
        });
        assert!(said, "{size:?}");
    }
}

/// « Tout voir » laisse libres l'en-tête, les outils et le pied, et la légende se pose à douze pixels de l'en-tête.
#[test]
fn tout_voir_tient_entre_l_en_tete_et_les_outils() {
    for size in SIZES {
        let mut window = ours(size);
        press(&mut window, "Tout voir");
        window.run_steps(20);
        let session = window.state().session();
        for device in session.sheet().devices() {
            let place = session.place(&device.id).unwrap();
            let (top, bottom) = (place.min.y as f32, place.max.y as f32);
            assert!(
                top >= 52.0 && bottom <= size[1] - 100.0,
                "{size:?} {}",
                device.name
            );
        }
        letters(&mut window, "l");
        settle(&mut window);
        let legend = area(&window, "Légende");
        assert_eq!(legend.min, pos2(12.0, 52.0), "{size:?}");
    }
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::path::PathBuf;
    use std::sync::PoisonError;

    /// La planche 2U. Écrit dans le dossier que nomme `KYFTOPO_CAPTURES`.
    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_l_en_tete_et_le_pied() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        type Act = fn(&mut Window);
        let scenes: [(&str, Act); 17] = [
            ("1-pages", |_| {}),
            ("2-vlan-tiroir", |window| {
                follow(window, 30);
                open_drawer(window);
            }),
            ("3-menu", |window| {
                window.get_by_label("Menu de kyfTopo").click();
            }),
            ("4-vues", |window| {
                let mut all = window.query_all_by_role(Role::Button);
                let is_view = |label: String| label.starts_with("Vue\u{a0}:");
                let own = all.find(|node| node.accesskit_node().label().is_some_and(is_view));
                own.unwrap().click();
            }),
            ("5-affichage", |window| {
                window.get_by_label("Affichage").click();
            }),
            ("6-liste", |window| {
                let mut all = window.query_all_by_role(Role::Tab);
                let own = all.find(|node| node.accesskit_node().label().unwrap().contains(", page 1 sur"));
                own.unwrap().click();
            }),
            ("7-recherche", |window| {
                seek(window);
                typed(window, "SW");
            }),
            ("8-lecture-seule", |window| {
                follow(window, 30);
                window.state_mut().session_mut().freeze(true);
            }),
            ("9-apercu", |window| {
                window.get_by_label("Réorganiser").click();
                window.run();
                window.get_by_label_contains("Ranger par rôle").click();
                for _ in 0..40 {
                    std::thread::sleep(Duration::from_millis(5));
                    window.step();
                }
            }),
            ("10-voisinage", |window| {
                rest(window);
                near(window, "SW-Core");
            }),
            ("11-voisinage-grise", |window| {
                let place = window.get_by_label("Voisinage").rect().center();
                window.hover_at(place);
                window.run_steps(60);
            }),
            ("12-voisinage-legende", |window| {
                near(window, "SW-Core");
                typed(window, "l");
            }),
            ("13-voisinage-vlan-tiroir", |window| {
                follow(window, 30);
                near(window, "SW-Core");
                window.key_press_modifiers(Modifiers::ALT, Key::Enter);
                window.run();
            }),
            ("14-revue-0", |window| {
                put(window, doubled(0));
                rest(window);
            }),
            ("14-revue-7", |window| {
                put(window, doubled(7));
                rest(window);
            }),
            ("15-revue-120", |window| {
                put(window, doubled(120));
                rest(window);
                let name = review_name(window, Role::Button);
                let place = name.map(|name| window.get_by_label(&name).rect().center());
                place.into_iter().for_each(|place| window.hover_at(place));
                window.run_steps(60);
            }),
            ("16-revue-perime", |window| {
                window.state_mut().review_with(slow);
                put(window, doubled(7));
                rest(window);
                let session = window.state_mut().session_mut();
                let device = session.document().devices()[0].id.clone();
                let by = kyf_app::model::Position { x: 8.0, y: 0.0 };
                let objects = vec![device];
                session.play(&kyf_app::Command::Move { objects, by }).unwrap();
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
                [900.0, 700.0],
                [1280.0, 800.0],
                [3440.0, 1440.0],
            ] {
                for (name, act) in scenes {
                    let file = format!("{name}-{tone}-{}x{}.png", size[0], size[1]);
                    if !only.split(',').all(|part| file.contains(part)) {
                        continue;
                    }
                    let mut window = four(builder(theme, size, 1.0).wgpu());
                    window.state_mut().draw_window(true);
                    if tone == "contraste" {
                        theme::set_contrast(&window.ctx, true);
                    }
                    settle(&mut window);
                    act(&mut window);
                    settle(&mut window);
                    window.render().unwrap().save(folder.join(file)).unwrap();
                }
            }
        }
    }

    fn follow(window: &mut Window, vlan: u16) {
        let vlan = kyf_app::model::VlanId::new(vlan);
        window.state_mut().session_mut().follow(vlan);
        window.run();
    }

    fn near(window: &mut Window, name: &str) {
        chooses(window, &[name]);
        typed(window, "n");
        window.run();
        settle(window);
    }

    /// Le premier se fait ; celui d'après le déplacement n'arrive pas pendant l'image.
    fn slow(document: &std::sync::Arc<kyf_app::model::Document>) -> kyf_app::review::Review {
        if document.devices()[0].position.x != -1200.0 {
            std::thread::sleep(Duration::from_secs(5));
        }
        kyf_app::review::review(document)
    }

    fn open_drawer(window: &mut Window) {
        let core = super::super::ports::id(window, "SW-Core");
        window.state_mut().session_mut().select(Some(core));
        window.run();
        window.key_press_modifiers(Modifiers::ALT, Key::Enter);
        window.run();
    }
}
