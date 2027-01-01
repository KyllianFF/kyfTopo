//! La légende du plan (planche 2H), dans l'application entière.

use super::display::{bar_button, plain, press, set, show, undo, with};
use super::modify::{at, click, focused};
use super::ports::{id, key, places, put, view};
use super::properties::{DRAWER, alt_enter};
use super::swap::{choose, open_ports};
use super::*;
use kyf_app::display::Level;
use kyf_app::legend::Legend;
use kyf_app::model::{
    Device, Document, End, Interface, LabelSettings, Link, Medium, ObjectId, PortMode, PortVlans, Position,
    VlanId,
};
use kyf_app::session::Session;
use kyf_desktop::theme::Palette;

const NAME: &str = "Légende";
const SIZES: [[f32; 2]; 5] = [
    [470.0, 540.0],
    [620.0, 540.0],
    [900.0, 590.0],
    [1280.0, 800.0],
    [3440.0, 1440.0],
];

/// La coche dans le menu, puis ferme le menu.
fn open_legend(window: &mut Window) {
    show(window);
    press(window, NAME);
    key(window, Key::Escape);
    settle(window);
}

fn title(window: &mut Window) {
    let place = bar_button(window, NAME).unwrap().rect().center();
    click(window, place, Modifiers::NONE);
    settle(window);
}

/// Un nœud de ce nom dans la légende.
fn has(window: &Window, text: &str) -> bool {
    window.query_all_by_label(text).next().is_some()
}

fn own_vlan(window: &mut Window, count: u16) {
    let id = |text: String| ObjectId::new(text);
    let device = |name: &str, y: f64| {
        let mut device = Device::new(id(name.to_owned()), "switch", name, Position { x: 0.0, y });
        device.interfaces = (1..=count)
            .map(|vlan| {
                let mut port = Interface::new(id(vlan.to_string()), vlan.to_string());
                port.vlans = Some(PortVlans {
                    mode: PortMode::Access,
                    untagged: VlanId::new(vlan),
                    tagged: None,
                });
                port
            })
            .collect();
        device
    };
    let links = (1..=count).map(|vlan| {
        let end = |device: &str| End {
            device: id(device.to_owned()),
            interface: Some(id(vlan.to_string())),
        };
        Link::new(id(format!("l{vlan}")), end("A"), end("B"), Medium::Copper)
    });
    let document = Document::new(
        "Long",
        vec![device("A", 0.0), device("B", 400.0)],
        links.collect(),
    )
    .unwrap();
    *window.state_mut().session_mut() = Session::new(document);
    settle(window);
    window.state_mut().session_mut().fit(Default::default());
    settle(window);
}

/// Fermée au départ. L'ouvrir ne change ni le schéma, ni ses étapes, ni la vue.
#[test]
fn elle_s_ouvre_du_menu_sans_toucher_au_schema() {
    for is_locked in [false, true] {
        let mut window = plain([1280.0, 800.0]);
        window.state_mut().session_mut().freeze(is_locked);
        settle(&mut window);
        assert!(!is_shown(&window, NAME));
        let session = window.state().session();
        let (version, before) = (session.version(), session.view());
        open_legend(&mut window);
        assert!(is_shown(&window, NAME));
        let session = window.state().session();
        assert_eq!((session.version(), session.view()), (version, before));
        assert!(!session.can_undo());
        for text in [
            "Cuivre",
            "Fibre multimode",
            "Liaison d'opérateur",
            "Haute disponibilité",
            "VLAN tagués",
            "VLAN non tagué",
        ] {
            assert!(has(&window, text), "{text}");
        }
        for one in Legend::of(session.document()).vlans {
            assert!(has(&window, &one.line()), "{}", one.line());
        }
        // Le menu dit qu'elle se montre, et la retire.
        show(&mut window);
        let tick = |window: &Window| {
            let mut all = window.query_all_by_label(NAME);
            let own = all.find(|node| node.accesskit_node().role() == Role::MenuItemCheckBox);
            let own = own.unwrap();
            (own.accesskit_node().toggled(), own.rect().center())
        };
        let (is_on, place) = tick(&window);
        assert_eq!(is_on, Some(egui::accesskit::Toggled::True));
        click(&mut window, place, Modifiers::NONE);
        assert_eq!(tick(&window).0, Some(egui::accesskit::Toggled::False));
        assert!(!is_shown(&window, NAME));
    }
}

#[test]
fn elle_suit_le_niveau_et_les_annulations() {
    let mut window = plain([1280.0, 800.0]);
    open_legend(&mut window);
    assert!(has(&window, "VLAN tagués"));
    show(&mut window);
    press(&mut window, "Noms");
    assert!(!has(&window, "VLAN tagués") && has(&window, "Cuivre"));
    undo(&mut window);
    assert!(has(&window, "VLAN tagués"));
    // Un câble retiré emporte sa ligne, et la rend.
    key(&mut window, Key::Escape);
    choose(&mut window, "FW-1", "FW-2");
    key(&mut window, Key::Delete);
    settle(&mut window);
    assert!(!has(&window, "Haute disponibilité"));
    undo(&mut window);
    assert!(has(&window, "Haute disponibilité"));
}

#[test]
fn elle_se_plie_et_arrive_pliee_dans_une_fenetre_etroite() {
    let mut window = plain([1280.0, 800.0]);
    open_legend(&mut window);
    let open = area(&window, NAME);
    assert_eq!(open.left(), 12.0);
    assert!((open.width() - 232.0).abs() <= 1.0, "{open:?}");
    title(&mut window);
    let shut = area(&window, NAME);
    assert!(shut.width() < 110.0 && shut.height() < 40.0, "{shut:?}");
    assert!(!has(&window, "Cuivre"));
    // Au clavier aussi.
    bar_button(&window, NAME).unwrap().focus();
    window.run();
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert_eq!(area(&window, NAME), open);

    let mut window = plain([470.0, 540.0]);
    open_legend(&mut window);
    assert!(area(&window, NAME).width() < 110.0);
    title(&mut window);
    assert!(has(&window, "Cuivre"));
}

/// « Tout voir » se fait à côté d'elle, et les barres ne bougent pas. Pliée, ou sans la place, elle ne prend rien au plan.
#[test]
fn tout_voir_la_laisse_libre() {
    for size in SIZES {
        let mut window = plain(size);
        let bars = [STEPS, "Outils"].map(|name| area(&window, name));
        open_legend(&mut window);
        if size[0] < 620.0 {
            title(&mut window);
        }
        assert_eq!([STEPS, "Outils"].map(|name| area(&window, name)), bars);
        let names: Vec<String> = window
            .state()
            .session()
            .document()
            .devices()
            .iter()
            .map(|one| one.name.clone())
            .collect();
        let covered = |window: &Window| {
            let legend = area(window, NAME);
            names
                .iter()
                .filter(|name| legend.expand(8.0).contains(at(window, name)))
                .count()
        };
        press(&mut window, "Tout voir");
        settle(&mut window);
        let least = names
            .iter()
            .map(|name| at(&window, name).x)
            .fold(f32::MAX, f32::min);
        let right = area(&window, NAME).right();
        if size[0] >= 620.0 {
            assert_eq!(covered(&window), 0, "{size:?}");
            assert!(least > right, "{size:?} {least} {right}");
        } else {
            assert!(least < right, "{size:?}");
        }
        title(&mut window);
        press(&mut window, "Tout voir");
        settle(&mut window);
        let now = names
            .iter()
            .map(|name| at(&window, name).x)
            .fold(f32::MAX, f32::min);
        assert!(now <= least + 1.0, "{size:?}");
    }
}

/// Longue, elle défile à partir de la moitié de la fenêtre, et ne couvre jamais ni la barre du bas ni le catalogue.
#[test]
fn longue_elle_defile_et_ne_couvre_pas_le_bas() {
    for size in SIZES {
        let mut window = with(Theme::Dark, size, LabelSettings::default());
        own_vlan(&mut window, 40);
        open_legend(&mut window);
        if size[0] < 620.0 {
            title(&mut window);
        }
        assert!(has(&window, "et 30 autres"), "{size:?}");
        let check = |window: &Window, what: &str| {
            let (legend, tools) = (area(window, NAME), area(window, "Outils"));
            assert!(legend.bottom() <= tools.top(), "{size:?} {what} {legend:?}");
            assert!(
                legend.height() <= size[1] / 2.0 + 1.0,
                "{size:?} {what} {legend:?}"
            );
            assert!(legend.top() >= area(window, STEPS).bottom(), "{size:?} {what}");
        };
        check(&window, "dix");
        // Au clavier : le bouton s'amène en vue, ouvre la liste entière, et garde le clavier.
        window.query_all_by_label("et 30 autres").next().unwrap().focus();
        window.run();
        key(&mut window, Key::Enter);
        settle(&mut window);
        assert_eq!(focused(&window).as_deref(), Some("Voir moins"), "{size:?}");
        assert!(has(&window, "VLAN 40, sans nom"), "{size:?}");
        check(&window, "quarante");
        let fewer = window.get_by_label("Voir moins").rect();
        assert!(area(&window, NAME).contains_rect(fewer), "{size:?} {fewer:?}");
        // Les flèches, depuis son titre.
        bar_button(&window, NAME).unwrap().focus();
        window.run();
        // Sorti de la partie visible, un nœud n'a plus de place.
        let top = |window: &Window| {
            let node = window.get_by_label("Voir moins");
            node.accesskit_node().bounding_box().map(|place| place.y0)
        };
        let before = top(&window).unwrap();
        key(&mut window, Key::ArrowUp);
        settle(&mut window);
        assert!(top(&window).is_none_or(|now| now > before + 20.0), "{size:?}");
        assert_eq!(focused(&window).as_deref(), Some(NAME));
        press(&mut window, "Ajouter");
        settle(&mut window);
        let (legend, catalog) = (area(&window, NAME), area(&window, "Catalogue"));
        assert!(!legend.intersects(catalog), "{size:?} {legend:?} {catalog:?}");
    }
}

/// Le tiroir, la petite barre d'un câble et le menu des ports restent à côté d'elle.
#[test]
fn elle_laisse_leur_place_aux_autres_panneaux() {
    for (size, drawer) in [
        ([900.0, 700.0], 0.0),
        ([1280.0, 800.0], 0.0),
        ([1280.0, 800.0], 340.0),
        ([3440.0, 1440.0], 460.0),
    ] {
        let mut window = plain(size);
        window.state_mut().drawer_mut().open(drawer);
        window.run();
        open_legend(&mut window);
        press(&mut window, "Tout voir");
        settle(&mut window);
        let what = format!("{size:?} {drawer}");
        let legend = area(&window, NAME);
        assert!(legend.right() + drawer + 24.0 < size[0], "{what}");
        for (a, b) in [
            ("SW-Core", "SW-Serveurs"),
            ("SW-Serveurs", "SRV-Web"),
            ("FW-1", "Internet"),
        ] {
            choose(&mut window, a, b);
            let bar = area(&window, "Câble choisi");
            assert!(!bar.intersects(legend), "{what} {a} {b} : {bar:?} {legend:?}");
        }
        open_ports(&mut window, "FW-1");
        let ports = super::ports::menu(&window);
        assert!(!ports.intersects(legend), "{what} : {ports:?} {legend:?}");
    }
}

/// Choisit cet équipement et ouvre ses propriétés, la légende déjà là.
fn open_both(window: &mut Window, name: &str) {
    if !is_shown(window, NAME) {
        open_legend(window);
        if window.ctx.content_rect().width() < 620.0 {
            title(window);
        }
    }
    let own = id(window, name);
    window.state_mut().session_mut().select(Some(own));
    alt_enter(window);
}

/// Le tiroir des propriétés et la légende ensemble, en bas comme à droite : aucun panneau n'en couvre un autre.
#[test]
fn le_tiroir_et_la_legende_tiennent_ensemble() {
    for size in [
        [470.0, 540.0],
        [620.0, 540.0],
        [900.0, 700.0],
        [1280.0, 800.0],
        [3440.0, 1440.0],
    ] {
        let mut window = plain(size);
        open_legend(&mut window);
        if size[0] < 620.0 {
            title(&mut window);
        }
        for name in ["SW-Core", "SRV-Web", "Tel-201"] {
            let before = view(&window);
            open_both(&mut window, name);
            let (legend, drawer) = (area(&window, NAME), area(&window, DRAWER));
            let what = format!("{size:?} {name} {legend:?} {drawer:?}");
            assert!(is_shown(&window, DRAWER) && is_shown(&window, NAME), "{what}");
            assert!(!legend.intersects(drawer), "{what}");
            assert!(legend.top() >= area(&window, STEPS).bottom(), "{what}");
            if is_shown(&window, "Outils") {
                assert!(!legend.intersects(area(&window, "Outils")), "{what}");
            }
            // Sans la place pour les deux, elle se plie : l'équipement se voit toujours.
            assert_eq!(legend.width() < 110.0, size[0] < 900.0, "{what}");
            let small = area(&window, "Équipement choisi");
            assert!(
                !is_shown(&window, "Équipement choisi") || !small.intersects(legend),
                "{what} {small:?}"
            );
            let (icon, text) = places(&window, name);
            let whole = text.map_or(icon, |text| icon.union(text));
            assert!(
                !whole.intersects(legend) && !whole.intersects(drawer),
                "{what} {whole:?}"
            );
            key(&mut window, Key::Escape);
            settle(&mut window);
            assert!(!is_shown(&window, DRAWER), "{what}");
            let back = view(&window);
            let gap = (back.origin.x - before.origin.x).abs() + (back.origin.y - before.origin.y).abs();
            assert!(gap < 1e-6, "{what} : le plan revient");
            assert!(area(&window, NAME).width() > 200.0, "{what} : elle se rouvre");
        }
    }
}

/// Pliée pour le tiroir, un clic sur son titre la déplie, et un autre la plie pour de bon.
#[test]
fn pliee_pour_le_tiroir_elle_s_ouvre_d_un_clic() {
    let mut window = plain([620.0, 540.0]);
    open_both(&mut window, "SW-Core");
    title(&mut window);
    assert!(is_shown(&window, DRAWER) && area(&window, NAME).width() > 200.0);
    title(&mut window);
    assert!(area(&window, NAME).width() < 110.0);
    window.state_mut().session_mut().select(None);
    settle(&mut window);
    assert!(!is_shown(&window, DRAWER) && area(&window, NAME).width() < 110.0);
}

/// Le plan glisse pour le tiroir, mais ne pousse pas l'équipement sous la légende, même si son texte est trop long pour la place.
#[test]
fn le_plan_ne_glisse_pas_sous_la_legende() {
    let mut window = plain([900.0, 700.0]);
    let device = |name: &str, x: f64| {
        let mut device = Device::new(ObjectId::new(name), "switch", name, Position { x, y: 0.0 });
        device.address = Some("2001:db8:1234:5678:9abc:def0:1234:5678/128".to_owned());
        device
    };
    let document = Document::new("Long", vec![device("A", 0.0), device("B", 900.0)], Vec::new()).unwrap();
    *window.state_mut().session_mut() = Session::new(document);
    settle(&mut window);
    open_legend(&mut window);
    put(&mut window, "B", egui::pos2(600.0, 300.0));
    let before = places(&window, "B").0;
    open_both(&mut window, "B");
    let (icon, text) = places(&window, "B");
    let whole = text.map_or(icon, |text| icon.union(text));
    let legend = area(&window, NAME);
    assert!(icon.left() < before.left() - 50.0, "{before:?} {icon:?}");
    assert!(whole.left() >= legend.right(), "{whole:?} {legend:?}");
}

/// Le tiroir peut prendre sa place à la légende : la vue d'avant lui revient quand même.
#[test]
fn le_tiroir_rend_la_vue_meme_sans_place_pour_la_legende() {
    let mut window = plain([860.0, 700.0]);
    open_legend(&mut window);
    press(&mut window, "Tout voir");
    settle(&mut window);
    let before = view(&window);
    open_both(&mut window, "SW-Core");
    key(&mut window, Key::Escape);
    settle(&mut window);
    let back = view(&window);
    let gap = (back.origin.x - before.origin.x).abs() + (back.origin.y - before.origin.y).abs();
    assert!(
        gap < 1e-6 && (back.zoom - before.zoom).abs() < 1e-9,
        "{before:?} {back:?}"
    );
}

/// Tiroir à droite, « Tout voir » laisse la place aux deux.
#[test]
fn tout_voir_laisse_la_place_a_la_legende_et_au_tiroir() {
    for size in [[900.0, 700.0], [1280.0, 800.0], [3440.0, 1440.0]] {
        let mut window = plain(size);
        open_both(&mut window, "SW-Core");
        press(&mut window, "Tout voir");
        settle(&mut window);
        let (legend, drawer) = (area(&window, NAME), area(&window, DRAWER));
        assert!(is_shown(&window, DRAWER), "{size:?}");
        let names: Vec<String> = window
            .state()
            .session()
            .document()
            .devices()
            .iter()
            .map(|one| one.name.clone())
            .collect();
        for name in names {
            let (icon, text) = places(&window, &name);
            let whole = text.map_or(icon, |text| icon.union(text));
            assert!(
                whole.left() >= legend.right() && whole.right() <= drawer.left(),
                "{size:?} {name} {whole:?} {legend:?} {drawer:?}"
            );
        }
    }
}

/// Le magenta ne dit que le clavier.
#[test]
fn rien_n_y_est_magenta_sans_le_clavier() {
    let mut window = plain([1280.0, 800.0]);
    open_legend(&mut window);
    let (place, focus) = (area(&window, NAME), Palette::now(&window.ctx).focus);
    let count = |window: &Window| {
        let shapes = window.output().shapes.iter();
        let rings = shapes.filter(|clipped| match &clipped.shape {
            Shape::Rect(rect) => rect.stroke.color == focus && place.intersects(rect.rect),
            _ => false,
        });
        rings.count()
    };
    assert_eq!(count(&window), 0);
    bar_button(&window, NAME).unwrap().focus();
    window.run();
    assert_eq!(count(&window), 1);
}

#[test]
fn sans_cable_elle_le_dit() {
    let mut window = plain([1280.0, 800.0]);
    *window.state_mut().session_mut() = Session::new(Document::new("Vide", Vec::new(), Vec::new()).unwrap());
    settle(&mut window);
    open_legend(&mut window);
    assert!(has(&window, "Aucun câble sur ce plan."));
    assert!(!has(&window, "VLAN tagués"));
    set(&mut window, Level::Names.over(LabelSettings::default()));
    assert!(has(&window, "Aucun câble sur ce plan."));
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::path::PathBuf;
    use std::sync::PoisonError;

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_legende() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        /// Ouverte à toutes les tailles, et « Tout voir » à côté d'elle.
        fn whole(window: &mut Window) {
            open_legend(window);
            if window.ctx.content_rect().width() < 620.0 {
                title(window);
            }
            press(window, "Tout voir");
            settle(window);
            window.event(Event::PointerGone);
        }
        type Act = fn(&mut Window);
        let scenes: [(&str, Act); 8] = [
            ("b1-menu", |window| {
                whole(window);
                show(window);
                window.event(Event::PointerGone);
            }),
            ("b2-ouverte", whole),
            ("b3-pliee", |window| {
                whole(window);
                title(window);
                press(window, "Tout voir");
                window.event(Event::PointerGone);
            }),
            ("b4-longue", |window| {
                own_vlan(window, 40);
                whole(window);
            }),
            ("b5-noms", |window| {
                set(window, Level::Names.over(LabelSettings::default()));
                whole(window);
            }),
            ("b7-tiroir", |window| {
                open_both(window, "SW-Core");
                window.event(Event::PointerGone);
            }),
            ("b8-tiroir-tout-voir", |window| {
                open_both(window, "SW-Core");
                if window.query_by_label("Tout voir").is_some() {
                    press(window, "Tout voir");
                }
                window.event(Event::PointerGone);
            }),
            ("b6-lecture-clavier", |window| {
                window.state_mut().session_mut().freeze(true);
                show(window);
                press(window, NAME);
                key(window, Key::ArrowUp);
                window.event(Event::PointerGone);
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
                    let mut window = build(builder(theme, size, 1.0).wgpu(), Sample::Siege);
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
}
