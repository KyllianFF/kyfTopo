//! Suivre un VLAN (planches 2P et 2U) : le menu des vues, le VLAN dans le pied, et le plan qui pâlit.

use super::display::{bar_button, plain, press, undo};
use super::legend::open_legend;
use super::modify::{at, click, focused, written};
use super::ports::key;
use super::*;
use kyf_app::model::{
    Aggregate, Device, Document, End, Interface, LabelSettings, Link, Medium, ObjectId, Page, PortMode,
    PortVlans, Position, Presence, Vlan, VlanId, VlanLabels, VlanList,
};
use kyf_app::session::Session;
use kyf_desktop::theme::Palette;

const MENU: &str = "Vue du plan";
const PHYSICAL: &str = "Vue\u{a0}: Physique";
const PREVIOUS: &str = "VLAN précédent";
const NEXT: &str = "VLAN suivant";
const LEAVE: &str = "Revenir à la vue physique";
const PHONES: &str = "VLAN 30, Téléphonie, 4 câbles";
const SIZES: [[f32; 2]; 5] = [
    [470.0, 540.0],
    [620.0, 540.0],
    [900.0, 590.0],
    [1280.0, 800.0],
    [3440.0, 1440.0],
];

/// Ouvre le menu, par son bouton.
pub(crate) fn show(window: &mut Window) {
    let name = view_name(window);
    press(window, &name);
    assert!(is_shown(window, MENU));
}

/// Le bouton de la vue, dans le pied : ce qu'il dit.
pub(crate) fn view_name(window: &Window) -> String {
    let foot = area(window, FOOT);
    let all = window.query_all_by_role(Role::Button);
    let mut all = all.filter(|node| {
        let label = node.accesskit_node().label().unwrap_or_default();
        label.starts_with("Vue\u{a0}: ") && foot.contains_rect(node.rect())
    });
    all.find_map(|node| node.accesskit_node().label()).unwrap()
}

/// Vrai si le pied permet de revenir à la vue physique : un VLAN est suivi.
fn can_leave(window: &Window) -> bool {
    bar_button(window, LEAVE).is_some()
}

fn follow(window: &mut Window, line: &str) {
    show(window);
    press(window, line);
    assert!(!is_shown(window, MENU));
}

fn followed(window: &Window) -> Option<u16> {
    window.state().session().followed().map(VlanId::number)
}

/// Ce que le plan écrit des VLAN.
fn signs(window: &Window) -> Vec<String> {
    let texts = written(window).into_iter().map(|(text, _)| text);
    let mut signs: Vec<String> = texts
        .filter(|text| text.starts_with("T ") || text.starts_with("U ") || text.contains(" - "))
        .collect();
    signs.sort();
    signs
}

fn says(window: &Window, text: &str) -> bool {
    window.query_all_by_label(text).next().is_some()
}

/// Un autre schéma, cadré.
fn put(window: &mut Window, document: Document) {
    *window.state_mut().session_mut() = Session::new(document);
    settle(window);
    window.state_mut().session_mut().fit(Default::default());
    settle(window);
}

/// Le siège, où le VLAN 30 s'arrête devant SW-Etage2.
pub(crate) fn one_sided() -> Document {
    changed(|_, floor| floor.vlans = trunk(None, "10,99"))
}

fn trunk(untagged: Option<u16>, tagged: &str) -> Option<PortVlans> {
    Some(PortVlans {
        voice: None,
        mode: PortMode::Trunk,
        untagged: untagged.and_then(VlanId::new),
        tagged: VlanList::parse(tagged),
    })
}
/// Le siège, où l'on a changé les deux ports du câble de SW-Core à SW-Etage2.
fn changed(change: impl FnOnce(&mut Interface, &mut Interface)) -> Document {
    let siege = kyf_app::samples::siege().unwrap();
    let mut devices = siege.devices().to_vec();
    let rank = |name: &str| devices.iter().position(|device| device.name == name).unwrap();
    let ranks = [rank("SW-Core"), rank("SW-Etage2")];
    let ids = ranks.map(|rank| devices[rank].id.clone());
    let ends = siege.links().iter().find_map(|link| {
        let all = [&link.a, &link.b];
        let of = |id: &ObjectId| all.into_iter().find(|end| end.device == *id);
        of(&ids[0]).zip(of(&ids[1]))
    });
    let (core, floor) = ends.unwrap();
    let places = [core, floor].map(|end| {
        let rank = devices.iter().position(|device| device.id == end.device).unwrap();
        let mut ports = devices[rank].interfaces.iter();
        let port = end.interface.as_ref();
        (rank, ports.position(|own| Some(&own.id) == port).unwrap())
    });
    let mut ports = places.map(|(device, port)| devices[device].interfaces[port].clone());
    let [core, floor] = &mut ports;
    change(core, floor);
    for ((device, port), own) in places.into_iter().zip(ports) {
        devices[device].interfaces[port] = own;
    }
    Document::new(siege.title(), devices, siege.links().to_vec())
        .unwrap()
        .with_vlans(siege.vlans().to_vec())
        .unwrap()
        .with_labels(siege.labels())
        .with_cabling(siege.cabling())
}

/// Le siège, où le port de SW-Core vers SW-Etage2 est coupé.
fn shut() -> Document {
    changed(|core, _| core.disabled = true)
}

/// Deux switchs reliés par un agrégat de deux câbles, et un troisième par un câble seul. `cut` : les câbles de l'agrégat dont un port est
/// coupé.
fn grouped(cut: &[usize]) -> Document {
    let id = |text: &str| ObjectId::new(text);
    let mut devices: Vec<Device> = [
        ("SW-Core", 0.0),
        ("SW-Distribution", 300.0),
        ("SW-Atelier", 600.0),
    ]
    .map(|(name, y)| Device::new(id(name), "switch", name, Position { x: 0.0, y }))
    .into();
    let mut links = Vec::new();
    for (rank, (a, b)) in [(0, 1), (0, 1), (1, 2)].into_iter().enumerate() {
        let port = id(&format!("p{rank}"));
        let [a, b] = [a, b].map(|device: usize| {
            devices[device].interfaces.push(Interface {
                vlans: trunk(None, "10,30"),
                disabled: device == 1 && cut.contains(&rank),
                ..Interface::new(port.clone(), format!("1/{rank}"))
            });
            End {
                device: devices[device].id.clone(),
                interface: Some(port.clone()),
            }
        });
        links.push(Link::new(id(&format!("l{rank}")), a, b, Medium::Copper));
    }
    let groups = ["SW-Core", "SW-Distribution"].map(|name| Aggregate {
        vlans: trunk(None, "10,30"),
        ..Aggregate::new(
            id(&format!("po {name}")),
            id(name),
            "Po1",
            vec![id("p0"), id("p1")],
        )
    });
    let vlan = Vlan {
        details: None,
        id: id("v30"),
        number: VlanId::new(30).unwrap(),
        name: "Téléphonie".to_owned(),
        color: None,
    };
    Document::new("Agrégat", devices, links)
        .unwrap()
        .with_aggregates(groups.into())
        .unwrap()
        .with_vlans(vec![vlan])
        .unwrap()
}

/// Combien de triangles d'alerte le plan montre.
pub(crate) fn triangles(window: &Window) -> usize {
    let scene = Palette::now(&window.ctx).scene;
    let [red, green, blue] = scene.color(kyf_scene::Token::Warning);
    let color = egui::Color32::from_rgb(red, green, blue);
    let shapes = window.output().shapes.iter();
    let is_one = |shape: &Shape| {
        matches!(shape, Shape::Path(path) if path.closed && path.points.len() == 3
            && path.stroke.color == egui::epaint::ColorMode::Solid(color))
    };
    shapes.filter(|clipped| is_one(&clipped.shape)).count()
}

/// Deux switchs, et autant de VLAN : un câble pour chaque numéro pair.
fn many(count: u16) -> Document {
    let id = |text: String| ObjectId::new(text);
    let port = |vlan: u16| Interface {
        vlans: Some(PortVlans {
            voice: None,
            mode: PortMode::Access,
            untagged: VlanId::new(100 + vlan),
            tagged: None,
        }),
        ..Interface::new(id(format!("p{vlan}")), vlan.to_string())
    };
    let even = || (1..=count).filter(|vlan| vlan % 2 == 0);
    let device = |name: &str, y: f64| Device {
        interfaces: even().map(port).collect(),
        ..Device::new(id(name.to_owned()), "switch", name, Position { x: 0.0, y })
    };
    let links = even().map(|vlan| {
        let end = |device: &str| End {
            device: id(device.to_owned()),
            interface: Some(id(format!("p{vlan}"))),
        };
        Link::new(id(format!("l{vlan}")), end("A"), end("B"), Medium::Copper)
    });
    let vlans = (1..=count).map(|vlan| Vlan {
        details: None,
        id: id(format!("v{vlan}")),
        number: VlanId::new(100 + vlan).unwrap(),
        name: if vlan == 30 {
            "Téléphonie".to_owned()
        } else {
            format!("Salles de réunion du bâtiment {vlan}")
        },
        color: None,
    });
    let devices = vec![device("A", 0.0), device("B", 400.0)];
    Document::new("Long", devices, links.collect())
        .unwrap()
        .with_vlans(vlans.collect())
        .unwrap()
}

/// Regarder n'est pas modifier : ni pas d'annulation, ni version, ni vue, et un schéma verrouillé se suit aussi.
#[test]
fn suivre_un_vlan_ne_touche_ni_au_schema_ni_a_la_vue() {
    for is_locked in [false, true] {
        let mut window = plain([1280.0, 800.0]);
        window.state_mut().session_mut().freeze(is_locked);
        settle(&mut window);
        let session = window.state().session();
        let (version, view, document) = (session.version(), session.view(), session.document().clone());
        let before = signs(&window);
        follow(&mut window, PHONES);
        assert_eq!(followed(&window), Some(30));
        assert_eq!(view_name(&window), "Vue\u{a0}: VLAN 30, Téléphonie, 4 câbles");
        assert_eq!(signs(&window), ["T 30", "T 30", "T 30", "U 30"]);
        assert!(says(&window, "VLAN 30, Téléphonie, 4 câbles, 5 équipements"));
        // Échap ne sort pas de la vue.
        key(&mut window, Key::Escape);
        assert_eq!(followed(&window), Some(30));
        let session = window.state().session();
        assert_eq!((session.version(), session.view()), (version, view));
        assert!(*session.document() == document && !session.can_undo() && !session.can_redo());
        press(&mut window, LEAVE);
        assert_eq!(followed(&window), None);
        assert!(!can_leave(&window) && bar_button(&window, PHYSICAL).is_some());
        assert_eq!(signs(&window), before);
        assert_eq!(window.state().session().view(), view);
    }
}

#[test]
fn les_fleches_font_le_tour_et_sautent_les_vlan_sans_cable() {
    let mut window = plain([1280.0, 800.0]);
    follow(&mut window, "VLAN 40, Wi-Fi, 4 câbles");
    for (name, number) in [(NEXT, 99), (NEXT, 10), (PREVIOUS, 99), (PREVIOUS, 40)] {
        press(&mut window, name);
        assert_eq!(followed(&window), Some(number), "{name}");
    }
    put(&mut window, many(6));
    follow(&mut window, "VLAN 102, Salles de réunion du bâtiment 2, 1 câble");
    press(&mut window, NEXT);
    assert_eq!(followed(&window), Some(104));
    put(&mut window, many(2));
    follow(&mut window, "VLAN 102, Salles de réunion du bâtiment 2, 1 câble");
    let next = bar_button(&window, NEXT).unwrap();
    assert!(next.accesskit_node().is_disabled());
}

#[test]
fn le_menu_grise_un_vlan_sans_cable_et_cherche_des_treize() {
    let mut window = plain([1280.0, 800.0]);
    put(&mut window, many(12));
    show(&mut window);
    assert!(
        window
            .query_by_role_and_label(Role::TextInput, "Chercher un numéro ou un nom")
            .is_none()
    );
    let line = "VLAN 101, Salles de réunion du bâtiment 1, aucun câble";
    assert!(window.get_by_label(line).accesskit_node().is_disabled());
    press(&mut window, line);
    assert_eq!(followed(&window), None);
    key(&mut window, Key::Escape);
    put(&mut window, many(60));
    show(&mut window);
    assert_eq!(focused(&window).as_deref(), Some("Chercher un numéro ou un nom"));
    window.event(Event::Text("telephonie".to_owned()));
    settle(&mut window);
    assert!(says(&window, "VLAN 130, Téléphonie, 1 câble"));
    assert!(!says(&window, line));
    window.event(Event::Text(" zzz".to_owned()));
    settle(&mut window);
    assert!(says(&window, "Aucun VLAN ne correspond."));
    // Rouvert, il ne cherche plus rien.
    key(&mut window, Key::Escape);
    if is_shown(&window, MENU) {
        key(&mut window, Key::Escape);
    }
    show(&mut window);
    assert!(says(&window, line));
    // Le cadre du clavier, autour du champ, ne touche pas la liste.
    let field = window.get_by_role_and_label(Role::TextInput, "Chercher un numéro ou un nom");
    let first = window.get_by_label(line).rect();
    assert!(
        first.top() >= field.rect().bottom() + 4.0,
        "{first:?} {:?}",
        field.rect()
    );
}

#[test]
fn un_schema_sans_vlan_le_dit() {
    let mut window = plain([1280.0, 800.0]);
    let devices = vec![Device::new(
        ObjectId::new("a"),
        "switch",
        "A",
        Position { x: 0.0, y: 0.0 },
    )];
    put(&mut window, Document::new("Nu", devices, Vec::new()).unwrap());
    show(&mut window);
    assert!(says(&window, "Aucun câble ne porte de VLAN."));
    assert!(says(&window, "VLAN du schéma…"));
}

/// Annuler ce qui portait le VLAN ramène à la vue physique.
#[test]
fn un_vlan_qui_disparait_rend_la_vue_physique() {
    let mut window = plain([1280.0, 800.0]);
    let two = many(2);
    let plain_ports = two.devices().iter().map(|device| {
        let mut device = device.clone();
        device.interfaces.iter_mut().for_each(|port| port.vlans = None);
        device
    });
    let bare = Document::new("Nu", plain_ports.collect(), two.links().to_vec()).unwrap();
    put(&mut window, bare);
    let link = ObjectId::new("l2");
    let setting = kyf_app::VlanSetting::Access(VlanId::new(7));
    let command = kyf_app::Command::SetLinkVlans {
        objects: vec![link],
        setting,
    };
    window.state_mut().session_mut().play(&command).unwrap();
    settle(&mut window);
    window.state_mut().session_mut().follow(VlanId::new(7));
    settle(&mut window);
    assert!(can_leave(&window));
    undo(&mut window);
    assert_eq!(followed(&window), None);
    assert!(!can_leave(&window));
}

/// À toutes les tailles, le VLAN suivi est dans le pied, et rien ne bouge sur le plan : ni la vue, ni la légende, ni les outils. Ses flèches
/// sont à côté de lui, ou dans son menu ; la croix reste.
#[test]
fn le_vlan_suivi_est_dans_le_pied() {
    for theme in [Theme::Light, Theme::Dark] {
        for size in SIZES {
            let mut window = build(builder(theme, size, 1.0), Sample::Siege);
            open_legend(&mut window);
            let places = |window: &Window| ["Légende", "Outils", FOOT].map(|name| area(window, name));
            let (view, before) = (window.state().session().view(), places(&window));
            follow(&mut window, PHONES);
            assert_eq!(window.state().session().view(), view, "{size:?}");
            assert_eq!(places(&window), before, "{size:?}");
            let foot = area(&window, FOOT);
            let name = view_name(&window);
            let own = bar_button(&window, &name).unwrap().rect();
            let leave = bar_button(&window, LEAVE).unwrap().rect();
            assert!(
                foot.contains_rect(own) && foot.contains_rect(leave),
                "{size:?} {leave:?}"
            );
            assert!(leave.left() >= own.right() - 0.5, "{size:?}");
            let is_in_foot = bar_button(&window, NEXT).is_some();
            assert_eq!(bar_button(&window, PREVIOUS).is_some(), is_in_foot, "{size:?}");
            if size[0] >= 900.0 {
                assert!(is_in_foot, "{size:?}");
            }
            for (name, number) in [(NEXT, 40), (PREVIOUS, 30), (PREVIOUS, 20)] {
                if !is_in_foot {
                    show(&mut window);
                }
                press(&mut window, name);
                assert_eq!(followed(&window), Some(number), "{size:?} {name}");
            }
            press(&mut window, LEAVE);
            assert_eq!(followed(&window), None, "{size:?}");
        }
    }
}

/// Un câble d'un seul côté se dit dans le pied, avec son triangle ; le détail est dans la bulle.
#[test]
fn le_pied_dit_ce_que_le_vlan_traverse() {
    for (document, text) in [
        (kyf_app::samples::siege().unwrap(), "4 câbles"),
        (one_sided(), "4 câbles, 1 d'un seul côté"),
    ] {
        let mut window = plain([1440.0, 800.0]);
        put(&mut window, document);
        let foot = area(&window, FOOT);
        assert!(!says(&window, text));
        follow(&mut window, PHONES);
        let label = window.get_by_label(text).rect();
        assert!(foot.contains_rect(label), "{label:?}");
        let name = view_name(&window);
        let own = bar_button(&window, &name).unwrap().rect().center();
        window.hover_at(own);
        window.run_steps(60);
        let mut shapes = window.output().shapes.iter();
        let tip = shapes.any(|own| {
            matches!(&own.shape, Shape::Text(text) if text.galley.text().starts_with("VLAN 30, Téléphonie\n4 câbles, 5 équipements"))
        });
        assert!(tip, "la bulle donne le détail");
    }
}

/// À 470, le menu s'ouvre au-dessus du pied, dans la fenêtre, à la souris comme au clavier.
#[test]
fn dans_une_petite_fenetre_le_menu_tient_au_dessus_du_pied() {
    let mut window = plain([470.0, 540.0]);
    show(&mut window);
    let menu = area(&window, MENU);
    assert!(menu.left() >= 0.0 && menu.right() <= 466.0, "{menu:?}");
    assert_eq!(menu.bottom(), area(&window, FOOT).top() - 3.0);
    press(&mut window, PHONES);
    assert_eq!(followed(&window), Some(30));
    // Au clavier, il va à la vue de maintenant.
    let name = view_name(&window);
    window.get_by_label(&name).focus();
    window.run();
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert!(is_shown(&window, MENU));
    assert_eq!(focused(&window).as_deref(), Some(PHONES));
    key(&mut window, Key::ArrowDown);
    assert_eq!(focused(&window).as_deref(), Some("VLAN 40, Wi-Fi, 4 câbles"));
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert_eq!(followed(&window), Some(40));
}

/// Ce où le VLAN ne passe pas pâlit ; le survoler le rend net. Un plan qui cache ses VLAN dit quand même celui que l'on suit.
#[test]
fn le_plan_palit_la_ou_le_vlan_ne_passe_pas() {
    for theme in [Theme::Light, Theme::Dark] {
        let mut window = build(builder(theme, [1280.0, 800.0], 1.0), Sample::Siege);
        let labels = LabelSettings {
            vlans: VlanLabels::Hidden,
            ..LabelSettings::default()
        };
        super::display::set(&mut window, labels);
        assert!(signs(&window).is_empty());
        follow(&mut window, PHONES);
        window.event(Event::PointerGone);
        settle(&mut window);
        assert_eq!(signs(&window).len(), 4);
        let palette = Palette::now(&window.ctx);
        let scene = palette.scene;
        let ink = |name: &str| {
            let shapes = window.output().shapes.iter();
            let mut texts = shapes.filter_map(|clipped| match &clipped.shape {
                Shape::Text(text) if text.galley.text() == name => Some(text.fallback_color),
                _ => None,
            });
            texts.next().unwrap()
        };
        let [red, green, blue] = scene.color(kyf_scene::Token::Text);
        let sharp = egui::Color32::from_rgb(red, green, blue);
        assert_eq!(ink("SW-Core"), sharp);
        assert_eq!(ink("Tel-201"), sharp);
        let [red, green, blue] = kyf_scene::pale::mix(
            scene,
            scene.color(kyf_scene::Token::Text),
            kyf_scene::pale::name(scene),
        );
        let own = ink("PC-101").to_array();
        for (one, other) in own.iter().zip([red, green, blue]) {
            assert!(one.abs_diff(other) <= 2, "{own:?}");
        }
        let place = at(&window, "PC-101");
        window.event(Event::PointerMoved(place));
        settle(&mut window);
        let shapes = window.output().shapes.iter();
        let mut inks = shapes.filter_map(|clipped| match &clipped.shape {
            Shape::Text(text) if text.galley.text() == "PC-101" => Some(text.fallback_color),
            _ => None,
        });
        assert!(inks.any(|ink| ink == sharp));
    }
}

#[test]
fn un_vlan_porte_d_un_seul_cote_se_dit() {
    let mut window = plain([1280.0, 800.0]);
    put(&mut window, one_sided());
    follow(&mut window, PHONES);
    assert!(says(&window, "VLAN 30, Téléphonie, 4 câbles, 1 d'un seul côté"));
    assert!(signs(&window).contains(&"T 30, côté SW-Core seulement".to_owned()));
}

/// Un port coupé, et deux VLAN natifs différents : ni l'un ni l'autre n'est « d'un seul côté ».
#[test]
fn un_port_coupe_et_deux_natifs_differents_se_disent() {
    let mut window = plain([1280.0, 800.0]);
    put(&mut window, shut());
    follow(&mut window, "VLAN 30, Téléphonie, 3 câbles");
    assert!(says(&window, "VLAN 30, Téléphonie, 3 câbles, 1 à port coupé"));
    assert!(signs(&window).contains(&"T 30, port coupé".to_owned()));
    let mixed = changed(|core, floor| {
        core.vlans = trunk(Some(99), "10,30");
        floor.vlans = trunk(Some(30), "10");
    });
    put(&mut window, mixed);
    follow(&mut window, PHONES);
    assert!(says(&window, "VLAN 30, Téléphonie, 4 câbles, 1 en désaccord"));
    assert!(signs(&window).contains(&"T 30 / U 30".to_owned()));
}

/// Un agrégat dont il reste un câble laisse passer le VLAN : son étiquette dit combien de ports sont coupés, quel que soit le câble.
#[test]
fn un_agregat_dit_combien_de_ses_ports_sont_coupes() {
    let partly = "T 30, 1 port coupé sur 2";
    for (cut, text, line) in [
        (&[0][..], partly, "2 câbles, 1 à port coupé"),
        (&[1], partly, "2 câbles, 1 à port coupé"),
        (&[0, 1], "T 30, port coupé", "1 câble, 2 à port coupé"),
        (&[], "T 30", "3 câbles, 3 équipements"),
    ] {
        for size in SIZES {
            let mut window = plain(size);
            put(&mut window, grouped(cut));
            window.state_mut().session_mut().follow(VlanId::new(30));
            settle(&mut window);
            assert_eq!(
                triangles(&window),
                usize::from(!cut.is_empty()),
                "{cut:?} {size:?}"
            );
            if size[0] >= 1280.0 {
                assert_eq!(signs(&window), ["T 30", text], "{size:?}");
                assert!(says(&window, &format!("VLAN 30, Téléphonie, {line}")), "{cut:?}");
            }
            // Le câble de l'agrégat ne pâlit pas, ni l'équipement au bout.
            let session = window.state().session();
            assert!(session.plan().pale().iter().all(|is| !is) || cut.len() == 2);
        }
    }
}

/// Un fichier à deux pages : le menu a les VLAN de celle que l'on ne voit pas, et le bandeau les suit.
#[test]
fn le_menu_a_les_vlan_des_autres_pages() {
    let one = many(4);
    let pages = ["p1", "p2"].map(|name| Page {
        id: ObjectId::new(name),
        name: name.to_owned(),
    });
    // A et B sur la première page ; B, C et D sur la seconde, C et D par un VLAN que rien ne déclare.
    let mut devices = one.devices().to_vec();
    devices[1].elsewhere = vec![Presence {
        page: pages[1].id.clone(),
        position: Position { x: 0.0, y: 0.0 },
    }];
    let port = Interface {
        vlans: trunk(None, "700"),
        ..Interface::new(ObjectId::new("loin"), "loin")
    };
    for (name, y) in [("C", 400.0), ("D", 800.0)] {
        devices.push(Device {
            interfaces: vec![port.clone()],
            page: Some(pages[1].id.clone()),
            ..Device::new(ObjectId::new(name), "switch", name, Position { x: 0.0, y })
        });
    }
    let end = |device: &str| End {
        device: ObjectId::new(device),
        interface: Some(ObjectId::new("loin")),
    };
    let mut links = one.links().to_vec();
    links.push(Link::new(
        ObjectId::new("loin"),
        end("C"),
        end("D"),
        Medium::Copper,
    ));
    let document = Document::paged("Deux pages", pages.into(), devices, links).unwrap();
    let bytes = Session::new(document).saving().bytes(None).unwrap();
    let mut window = plain([1280.0, 800.0]);
    *window.state_mut().session_mut() = kyf_app::files::open(&bytes).unwrap().session;
    settle(&mut window);
    show(&mut window);
    assert!(says(&window, "VLAN 102, sans nom, 1 câble"));
    let line = window.get_by_label("VLAN 700, sans nom, aucun câble");
    assert!(line.accesskit_node().is_disabled());
    // Sur l'autre page, le menu compte ses câbles à elle.
    key(&mut window, Key::Escape);
    window.key_press_modifiers(Modifiers::COMMAND, Key::PageDown);
    window.run();
    show(&mut window);
    assert!(
        says(&window, "VLAN 102, sans nom, 1 câble"),
        "celui de son renvoi"
    );
    press(&mut window, "VLAN 700, sans nom, 1 câble");
    assert_eq!(followed(&window), Some(700));
}

/// Le siège où un VLAN s'arrête, sur la seconde page ; sur la première, un switch seul.
fn second_page() -> Document {
    let siege = one_sided();
    let pages = ["p1", "p2"].map(|name| Page {
        id: ObjectId::new(name),
        name: name.to_owned(),
    });
    let mut devices: Vec<Device> = siege.devices().to_vec();
    for device in &mut devices {
        device.page = Some(pages[1].id.clone());
    }
    let place = Position { x: 0.0, y: 0.0 };
    devices.push(Device::new(ObjectId::new("seul"), "switch", "SW-Seul", place));
    Document::paged("Deux pages", pages.into(), devices, siege.links().to_vec())
        .unwrap()
        .with_vlans(siege.vlans().to_vec())
        .unwrap()
        .with_labels(siege.labels())
        .with_cabling(siege.cabling())
}

/// Le VLAN suivi le reste d'une page à l'autre. Celle que l'on découvre se cadre sous l'en-tête ; y revenir rend la vue que l'on avait
/// laissée.
#[test]
fn une_page_decouverte_se_cadre_sous_l_en_tete() {
    for size in SIZES {
        let mut window = plain(size);
        put(&mut window, second_page());
        window
            .state_mut()
            .session_mut()
            .follow(Some(VlanId::new(30).unwrap()));
        settle(&mut window);
        assert!(
            says(&window, "VLAN 30, Téléphonie, Rien sur cette page"),
            "{size:?}"
        );
        window.key_press_modifiers(Modifiers::COMMAND, Key::PageDown);
        window.run();
        settle(&mut window);
        assert_eq!(followed(&window), Some(30), "{size:?}");
        assert!(
            says(&window, "VLAN 30, Téléphonie, 4 câbles, 1 d'un seul côté"),
            "{size:?}"
        );
        let session = window.state().session();
        let places = session.sheet().devices().iter();
        let places = places.map(|device| session.place(&device.id).unwrap());
        let (top, bottom) = places.fold((f64::INFINITY, 0.0_f64), |(top, bottom), place| {
            (top.min(place.min.y), bottom.max(place.max.y))
        });
        let (header, tools) = (area(&window, TITLE_BAR), area(&window, "Outils"));
        assert!(top >= f64::from(header.bottom()), "{size:?} {top}");
        assert!(bottom <= f64::from(tools.top()), "{size:?} {bottom}");
        let view = session.view();
        for pressed in [Key::PageUp, Key::PageDown] {
            window.key_press_modifiers(Modifiers::COMMAND, pressed);
            window.run();
            settle(&mut window);
        }
        assert_eq!(window.state().session().view(), view, "{size:?}");
    }
}

/// De trop loin pour écrire l'alerte, son triangle reste seul sur le câble en cause.
#[test]
fn de_loin_une_alerte_garde_son_triangle() {
    for document in [one_sided(), shut()] {
        for size in SIZES {
            let mut window = plain(size);
            put(&mut window, document.clone());
            window.state_mut().session_mut().follow(VlanId::new(30));
            settle(&mut window);
            let is_written = signs(&window).iter().any(|sign| sign.starts_with("T 30"));
            assert!(size[0] > 470.0 || !is_written, "{size:?}");
            assert_eq!(triangles(&window), 1, "{size:?}");
            window.state_mut().session_mut().follow(None);
            settle(&mut window);
            assert_eq!(triangles(&window), 0, "{size:?}");
        }
    }
}

#[test]
fn chaque_onglet_garde_sa_vue_et_tout_reste_modifiable() {
    let mut window = plain([1280.0, 800.0]);
    follow(&mut window, PHONES);
    window.get_by_label("Nouveau schéma").click();
    settle(&mut window);
    assert_eq!(followed(&window), None);
    assert!(!can_leave(&window));
    let first = "Nouveau schéma, onglet 1 sur 2, sans fichier";
    window.get_by_label(first).click_accesskit();
    settle(&mut window);
    assert!(can_leave(&window));
    assert_eq!(signs(&window), ["T 30", "T 30", "T 30", "U 30"]);
    let core = at(&window, "SW-Serveurs");
    click(&mut window, core, Modifiers::NONE);
    key(&mut window, Key::Delete);
    settle(&mut window);
    assert_eq!(followed(&window), Some(30));
    assert!(window.state().session().can_undo());
    undo(&mut window);
    assert_eq!(followed(&window), Some(30));
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::path::PathBuf;
    use std::sync::PoisonError;

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_suivre_un_vlan() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        fn gone(window: &mut Window) {
            press(window, "Tout voir");
            window.event(Event::PointerGone);
        }
        type Act = fn(&mut Window);
        let scenes: [(&str, Act); 10] = [
            ("a1-menu", |window| {
                show(window);
                window.event(Event::PointerGone);
            }),
            ("a2-suivi-30", |window| {
                follow(window, PHONES);
                gone(window);
            }),
            ("a3-suivi-20-legende", |window| {
                open_legend(window);
                follow(window, "VLAN 20, Serveurs, 5 câbles");
                gone(window);
            }),
            ("a4-un-seul-cote", |window| {
                put(window, one_sided());
                follow(window, PHONES);
                gone(window);
            }),
            ("a9-port-coupe", |window| {
                put(window, shut());
                window.state_mut().session_mut().follow(VlanId::new(30));
                settle(window);
                gone(window);
            }),
            ("a10-agregat", |window| {
                put(window, grouped(&[0]));
                window.state_mut().session_mut().follow(VlanId::new(30));
                settle(window);
                gone(window);
            }),
            ("a5-beaucoup", |window| {
                put(window, many(60));
                window.state_mut().session_mut().follow(VlanId::new(130));
                settle(window);
                show(window);
                window.event(Event::PointerGone);
            }),
            ("a6-aucun", |window| {
                let devices = vec![Device::new(
                    ObjectId::new("a"),
                    "switch",
                    "SW-Core",
                    Position { x: 0.0, y: 0.0 },
                )];
                put(window, Document::new("Nu", devices, Vec::new()).unwrap());
                show(window);
                window.event(Event::PointerGone);
            }),
            ("a7-survol", |window| {
                follow(window, PHONES);
                gone(window);
                settle(window);
                let place = at(window, "SW-Serveurs");
                window.event(Event::PointerMoved(place));
            }),
            ("a8-exporter", |window| {
                follow(window, PHONES);
                let name = in_header(window, "Exporter", "Exporter…");
                press(window, name);
                let card = "Image SVG. Nette à toute taille.";
                if says(window, card) {
                    press(window, card);
                } else {
                    press(
                        window,
                        "Format\u{a0}: kyfTopo (.kyftopo). Tout, pour le rouvrir ici.",
                    );
                    press(window, "Image SVG");
                }
                std::thread::sleep(Duration::from_millis(600));
                settle(window);
            }),
        ];
        for (tone, theme, is_high) in [
            ("clair", Theme::Light, false),
            ("fonce", Theme::Dark, false),
            ("contraste", Theme::Dark, true),
        ] {
            for size in SIZES.into_iter().filter(|size| size[0] != 620.0) {
                for (name, act) in scenes {
                    let mut window = build(builder(theme, size, 1.0).wgpu(), Sample::Siege);
                    window.state_mut().draw_window(true);
                    if is_high {
                        theme::set_contrast(&window.ctx, true);
                    }
                    settle(&mut window);
                    act(&mut window);
                    settle(&mut window);
                    let image = window.render().unwrap();
                    let file = format!("{name}-{:.0}-{tone}.png", size[0]);
                    image.save(folder.join(file)).unwrap();
                }
            }
        }
    }
}
