//! Relier, dans l'application entière.

use super::add::{letters, message};
use super::modify::{at, click, drag, focused, release};
use super::*;
use kyf_app::model::{CableShape, Document, Interface, Medium, ObjectId};
use kyf_app::samples::{self, Template};

/// Clique ce qui porte ce nom.
fn press(window: &mut Window, name: &str) {
    window.get_by_label(name).click();
    window.run();
}

/// Tape une touche, et attend le repos.
fn key(window: &mut Window, key: Key) {
    window.key_press(key);
    window.run();
}

/// Tab, jusqu'à ce qui commence par ce nom ; puis Maj+Tab, s'il est avant.
fn tab_to(window: &mut Window, name: &str) {
    for modifiers in [Modifiers::NONE, Modifiers::SHIFT] {
        for _ in 0..50 {
            if focused(window).is_some_and(|focused| focused.starts_with(name)) {
                return;
            }
            window.key_press_modifiers(modifiers, Key::Tab);
            window.run();
        }
    }
    assert_eq!(focused(window).as_deref(), Some(name), "Tab n'y arrive pas");
}

/// L'équipement dont les ports se montrent.
fn asked(window: &Window) -> Option<String> {
    let mut nodes = window.root().children_recursive();
    let panel = nodes.find(|node| node.accesskit_node().role() == Role::Dialog)?;
    let name = panel.accesskit_node().label()?;
    Some(name.trim_start_matches("Brancher sur ").to_owned())
}

/// Les câbles : leurs deux bouts, leur type et leur débit.
fn cables(document: &Document) -> Vec<(String, String, Medium, Option<u64>)> {
    let end = |end: &kyf_app::model::End| {
        let device = document.device(&end.device);
        let mut ports = device.iter().flat_map(|device| &device.interfaces);
        let port = ports.find(|port| Some(&port.id) == end.interface.as_ref());
        let device = device.map_or("-", |device| &device.name);
        format!("{device} [{}]", port.map_or("-", |port| &port.name))
    };
    let links = document.links().iter();
    let links = links.map(|link| {
        let speed = link.speed.map(|speed| u64::from(speed.mbits()));
        (end(&link.a), end(&link.b), link.medium, speed)
    });
    links.collect()
}

/// Le nom entier de ce qui commence ainsi.
fn named(window: &Window, start: &str) -> String {
    let nodes = window.root().children_recursive();
    let mut names = nodes.filter_map(|node| node.accesskit_node().label());
    names.find(|name| name.starts_with(start)).unwrap_or_default()
}

fn focused_place(window: &Window) -> egui::Rect {
    let mut nodes = window.root().children_recursive();
    nodes
        .find(|node| node.accesskit_node().is_focused())
        .map_or(egui::Rect::NOTHING, |node| node.rect())
}

fn count(window: &Window) -> usize {
    window.state().session().document().links().len()
}

/// Critère 9.
#[test]
fn relier_au_clavier_seul() {
    let mut window = window(Sample::Siege);
    let before = count(&window);
    letters(&mut window, "c");
    window.run();
    assert!(message(&window).contains("Câble automatique en main : cliquez le premier équipement."));
    tab_to(&mut window, "SW-Core");
    key(&mut window, Key::Enter);
    assert_eq!(asked(&window).as_deref(), Some("SW-Core"));
    // Le port proposé a le clavier : le premier libre.
    assert!(focused(&window).unwrap().starts_with("Port 1/6, libre"));
    key(&mut window, Key::Enter);
    assert!(
        message(&window).contains("Câble automatique branché sur SW-Core : cliquez le second équipement.")
    );
    assert!(focused(&window).unwrap().starts_with("SW-Core"));
    tab_to(&mut window, "SW-Etage2");
    key(&mut window, Key::Enter);
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert_eq!(count(&window), before + 1);
    assert!(message(&window).contains("Câble branché."));
    // Le câble est choisi, et le clavier à son arrivée : C puis Entrée enchaînent.
    assert!(message(&window).contains("Câble entre SW-Core (1/6) et SW-Etage2"));
    assert!(focused(&window).unwrap().starts_with("SW-Etage2"));
    assert!(window.query_by_label("Retirer le câble").is_some());
    assert!(window.state().tools().cable().is_none());
}

#[test]
fn le_menu_des_cables_en_prend_un_et_la_souris_le_branche() {
    let mut window = window(Sample::Siege);
    let before = count(&window);
    press(&mut window, "Connecter");
    let rows: Vec<_> = window
        .root()
        .children_recursive()
        .filter(|node| node.accesskit_node().role() == Role::MenuItem)
        .filter_map(|node| node.accesskit_node().label())
        .collect();
    assert_eq!(rows.len(), 14);
    assert_eq!(rows[0], "Automatique (d'après les ports)");
    press(&mut window, "Fibre multimode");
    assert!(message(&window).contains("Câble fibre multimode en main : cliquez le premier équipement."));
    let (core, floor) = (at(&window, "SW-Core"), at(&window, "SW-Etage2"));
    click(&mut window, core, Modifiers::NONE);
    window.run();
    assert_eq!(asked(&window).as_deref(), Some("SW-Core"));
    // Un port pris dit vers qui il va, et se refuse.
    let taken = named(&window, "Port 1/1, occupé, va vers ");
    press(&mut window, &taken);
    assert!(message(&window).contains("1/1 est pris par le câble vers FW-1. Déplacez d'abord ce câble."));
    assert_eq!(asked(&window).as_deref(), Some("SW-Core"));
    press(&mut window, "Port 1/6, libre, fibre");
    assert!(
        focused(&window).is_none(),
        "à la souris, le clavier ne va nulle part"
    );
    // Le même équipement se refuse, et le câble reste en main.
    let core = at(&window, "SW-Core");
    click(&mut window, core, Modifiers::NONE);
    window.run();
    assert!(message(&window).contains("Un câble relie deux équipements différents."));
    assert!(asked(&window).is_none() && window.state().tools().cable().is_some());
    click(&mut window, floor, Modifiers::NONE);
    window.run();
    assert_eq!(focused(&window).as_deref(), Some("Port 1/26, libre, fibre"));
    press(&mut window, "Port 1/26, libre, fibre");
    settle(&mut window);
    assert_eq!(count(&window), before + 1);
    let last = cables(window.state().session().document()).pop().unwrap();
    assert_eq!(last.0, "SW-Core [1/6]");
    assert_eq!(
        (last.1.as_str(), last.2),
        ("SW-Etage2 [1/26]", Medium::MultiModeFiber)
    );
}

#[test]
fn le_menu_des_ports_se_filtre_se_parcourt_et_se_ferme() {
    let mut window = window(Sample::Siege);
    letters(&mut window, "c");
    let floor = at(&window, "SW-Etage2");
    click(&mut window, floor, Modifiers::NONE);
    window.run();
    window.get_by_label("25 ports libres sur 28");
    assert!(focused(&window).unwrap().starts_with("Port 1/3, "));
    key(&mut window, Key::ArrowRight);
    assert!(focused(&window).unwrap().starts_with("Port 1/4, "));
    key(&mut window, Key::ArrowDown);
    assert!(focused(&window).unwrap().starts_with("Port 1/7, "));
    key(&mut window, Key::End);
    assert!(focused(&window).unwrap().starts_with("Port 1/28, "));
    key(&mut window, Key::Home);
    // Un port pris se lit au clavier, et dit pourquoi il se refuse.
    assert!(
        focused(&window)
            .unwrap()
            .starts_with("Port 1/1, occupé, va vers ")
    );
    key(&mut window, Key::Enter);
    assert!(message(&window).contains("1/1 est pris par le câble vers "));
    // Une lettre filtre.
    letters(&mut window, "1/2");
    window.run();
    assert_eq!(focused(&window).as_deref(), Some("Filtrer les ports"));
    let ports = |window: &Window| {
        let nodes = window.root().children_recursive();
        let names = nodes.filter_map(|node| node.accesskit_node().label());
        names.filter(|name| name.starts_with("Port ")).count()
    };
    assert_eq!(ports(&window), 10);
    press(&mut window, "Libres seulement");
    assert_eq!(ports(&window), 8);
    // La croix ferme le menu et garde le câble ; Échap le repose.
    press(&mut window, "Fermer le menu des ports");
    assert!(asked(&window).is_none() && window.state().tools().cable().is_some());
    click(&mut window, floor, Modifiers::NONE);
    window.run();
    assert!(focused(&window).unwrap().starts_with("Port 1/3, "));
    key(&mut window, Key::Escape);
    assert!(window.state().tools().cable().is_none() && asked(&window).is_none());
    assert!(focused(&window).unwrap().starts_with("SW-Etage2"));
    assert!(!window.state().session().can_undo());
}

/// Un menu ouvert par-dessus prend Échap ; le câble reste en main.
#[test]
fn echap_ferme_d_abord_la_liste_ouverte() {
    let mut window = window(Sample::Siege);
    letters(&mut window, "c");
    press(&mut window, "Connecter");
    assert!(window.query_by_label("Console").is_some());
    key(&mut window, Key::Escape);
    assert!(window.query_by_label("Console").is_none());
    assert!(window.state().tools().cable().is_some());
    key(&mut window, Key::Escape);
    assert!(window.state().tools().cable().is_none());
}

/// Échap : le champ ou la liste, puis le câble en main. Le menu des ports, lui, part avec le câble.
#[test]
fn echap_quitte_le_champ_avant_de_reposer_le_cable() {
    let held = || {
        let mut window = window(Sample::Siege);
        let core = at(&window, "SW-Core");
        click(&mut window, core, Modifiers::NONE);
        letters(&mut window, "c");
        window.run();
        window
    };
    let holds = |window: &Window| window.state().tools().cable().is_some();
    // La recherche du haut.
    let mut window = held();
    seek(&mut window);
    letters(&mut window, "pc");
    key(&mut window, Key::Escape);
    assert!(holds(&window) && window.state().searched().is_empty());
    key(&mut window, Key::Escape);
    assert!(!holds(&window));
    // La même chose, menu des ports ouvert : il garde le câble, et reprend le clavier.
    let mut window = held();
    let place = window.get_by_label(SEARCH).rect().center();
    click(&mut window, place, Modifiers::NONE);
    window.run();
    letters(&mut window, "nas");
    window.run();
    assert_eq!(window.state().searched(), "nas");
    key(&mut window, Key::Escape);
    assert!(holds(&window) && window.state().searched().is_empty());
    assert_eq!(asked(&window).as_deref(), Some("SW-Core"));
    assert!(is_inside(&window));
    // Le filtre des ports : tout part d'un coup.
    let mut window = held();
    let title = window.get_by_role_and_label(Role::Label, "Brancher sur SW-Core");
    let title = title.rect().center();
    // Un clic à côté des boutons ne prend pas le clavier.
    click(&mut window, title, Modifiers::NONE);
    window.run();
    letters(&mut window, "1/2");
    window.run();
    assert_eq!(focused(&window).as_deref(), Some("Filtrer les ports"));
    key(&mut window, Key::Escape);
    assert!(!holds(&window) && asked(&window).is_none());
    assert!(focused(&window).unwrap().starts_with("SW-Core"));
}

/// Le catalogue ouvert garde les lettres pour sa recherche : C n'y prend pas de câble.
#[test]
fn c_dans_le_catalogue_est_une_lettre() {
    let mut window = window(Sample::Siege);
    letters(&mut window, "a");
    window.run();
    press(&mut window, "Famille : Tous");
    key(&mut window, Key::Escape);
    letters(&mut window, "c");
    window.run();
    assert!(window.state().tools().cable().is_none());
    assert_eq!(focused(&window).as_deref(), Some(CATALOG_SEARCH));
    assert!(window.query_by_label("Famille : Tous").is_some());
}

#[test]
fn connecter_part_de_l_equipement_choisi() {
    let mut window = window(Sample::Siege);
    let core = at(&window, "SW-Core");
    // De la petite barre : le bouton du même nom est aussi dans la barre du bas.
    click(&mut window, core, Modifiers::NONE);
    settle(&mut window);
    let small = area(&window, "Équipement choisi");
    let buttons = window.get_all_by_role_and_label(Role::Button, "Connecter");
    let places: Vec<_> = buttons.map(|node| node.rect().center()).collect();
    let own = *places.iter().find(|place| small.contains(**place)).unwrap();
    click(&mut window, own, Modifiers::NONE);
    window.run();
    assert_eq!(asked(&window).as_deref(), Some("SW-Core"));
    key(&mut window, Key::Escape);
    // Du clic droit.
    window.hover_at(core);
    for pressed in [true, false] {
        window.event(button(PointerButton::Secondary, core, pressed));
        window.step();
    }
    window.run();
    let line = window.get_by_role_and_label(Role::MenuItem, "Connecter");
    line.click();
    window.run();
    assert_eq!(asked(&window).as_deref(), Some("SW-Core"));
    assert!(focused(&window).unwrap().starts_with("Port 1/6, "));
    assert!(window.query_by_label("Équipement choisi").is_none());
}

#[test]
fn la_poignee_se_tire_d_un_equipement_a_l_autre() {
    let mut window = window(Sample::Siege);
    let before = count(&window);
    let (one, two) = (at(&window, "PC-201"), at(&window, "SW-Etage2"));
    window.hover_at(one);
    window.run();
    let grip = window.state().tools().grips()[0].1;
    let grip = pos2(grip.x as f32, grip.y as f32);
    drag(&mut window, grip, two);
    release(&mut window, two);
    window.run();
    assert_eq!(asked(&window).as_deref(), Some("PC-201"));
    let own = "Aucun port libre : ajouter un port et y brancher";
    if window.query_by_label(own).is_some() {
        assert_eq!(focused(&window).as_deref(), Some(own));
    }
    key(&mut window, Key::Enter);
    assert_eq!(asked(&window).as_deref(), Some("SW-Etage2"));
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert_eq!(count(&window), before + 1);
    window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    settle(&mut window);
    assert_eq!(count(&window), before);
    assert!(!window.state().session().can_undo());
}

/// Le siège, un de ses câbles choisi.
fn chosen(size: [f32; 2]) -> Window {
    let mut window = build(builder(Theme::Light, size, 1.0), Sample::Siege);
    let session = window.state_mut().session_mut();
    let id = siege_cable(session.document());
    session.select_only([id]);
    settle(&mut window);
    window
}

/// Le câble du cœur au deuxième étage.
fn siege_cable(document: &Document) -> ObjectId {
    let is = |id: &ObjectId, name: &str| document.device(id).is_some_and(|one| one.name == name);
    let mut links = document.links().iter();
    let link = links.find(|link| {
        let ends = [&link.a.device, &link.b.device];
        let has = |name: &str| ends.iter().any(|id| is(id, name));
        has("SW-Core") && has("SW-Etage2")
    });
    assert!(link.is_some());
    link.map_or(ObjectId::new(""), |link| link.id.clone())
}

#[test]
fn la_barre_du_cable_change_son_type_son_coude_et_le_retire() {
    let mut window = chosen([900.0, 700.0]);
    let id = window.state().session().selection()[0].clone();
    let link = |window: &Window| window.state().session().link(&id).cloned();
    let before = link(&window).unwrap();
    press(&mut window, "Type de câble : Fibre multimode");
    press(&mut window, "Fibre monomode");
    settle(&mut window);
    assert_eq!(link(&window).unwrap().medium, Medium::SingleModeFiber);
    // Le siège a des câbles coudés : le premier clic redresse celui-ci.
    for shape in [CableShape::Straight, CableShape::Angled] {
        press(&mut window, "Câble coudé à angle droit");
        settle(&mut window);
        assert_eq!(link(&window).unwrap().shape, Some(shape));
    }
    for _ in 0..3 {
        window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        settle(&mut window);
    }
    assert_eq!(link(&window).unwrap(), before);
    assert!(!window.state().session().can_undo());
    press(&mut window, "Retirer le câble");
    settle(&mut window);
    assert!(link(&window).is_none());
    assert!(window.query_by_label("Retirer le câble").is_none());
}

/// Un bout se détache d'un clic : Échap le remet, un port le rebranche. Le câble garde son identifiant.
#[test]
fn un_bout_se_rebranche_a_la_souris() {
    let mut window = chosen([900.0, 700.0]);
    let start = window.state().session().document().clone();
    let id = window.state().session().selection()[0].clone();
    let floor = start
        .devices()
        .iter()
        .find(|one| one.name == "SW-Etage2")
        .unwrap();
    let is_floor = start.links().iter().find(|link| link.id == id).unwrap().a.device == floor.id;
    let end = |window: &Window| {
        let (_, place) = window.state().tools().grips()[usize::from(!is_floor)];
        pos2(place.x as f32, place.y as f32)
    };
    for is_kept in [false, true] {
        let grip = end(&window);
        click(&mut window, grip, Modifiers::NONE);
        window.run();
        assert!(message(&window).contains(
            "Bout de câble en main (l'autre reste sur SW-Core) : cliquez l'équipement où le brancher."
        ));
        if !is_kept {
            key(&mut window, Key::Escape);
            settle(&mut window);
            assert_eq!(*window.state().session().document(), start);
            window.state_mut().session_mut().select_only([id.clone()]);
            settle(&mut window);
            continue;
        }
        let other = at(&window, "SW-Etage1");
        click(&mut window, other, Modifiers::NONE);
        window.run();
        key(&mut window, Key::Enter);
        settle(&mut window);
    }
    assert!(message(&window).contains("Câble rebranché."));
    let session = window.state().session();
    let link = session.link(&id).unwrap();
    let ends = [&link.a, &link.b].map(|end| &*session.document().device(&end.device).unwrap().name);
    assert!(ends.contains(&"SW-Core") && ends.contains(&"SW-Etage1"));
    assert_eq!(session.selection(), [id]);
}

#[test]
fn changer_de_schema_repose_le_cable() {
    let mut window = window(Sample::Siege);
    letters(&mut window, "c");
    let core = at(&window, "SW-Core");
    click(&mut window, core, Modifiers::NONE);
    window.run();
    assert!(asked(&window).is_some());
    start_model(&mut window, Sample::Template(Template::Lab));
    settle(&mut window);
    assert!(window.state().tools().cable().is_none() && asked(&window).is_none());
}

/// L'icône d'un équipement, et ce qui s'écrit à côté.
fn surrounds(window: &Window, name: &str) -> Vec<egui::Rect> {
    let session = window.state().session();
    let mut devices = session.document().devices().iter();
    let device = devices.find(|device| device.name == name);
    let id = device.map(|device| &device.id);
    let places = id.map(|id| [session.place(id), session.text_place(id)]);
    let places = places.into_iter().flatten().flatten();
    let point = |point: Point| pos2(point.x as f32, point.y as f32);
    places
        .map(|place| egui::Rect::from_min_max(point(place.min), point(place.max)))
        .collect()
}

/// Du plus petit au plus grand, chaque menu tient entre les barres, où que soit l'équipement, et rien n'y sort de son cadre.
#[test]
fn les_menus_tiennent_a_toutes_les_tailles() {
    for size in [
        [470.0, 540.0],
        [620.0, 540.0],
        [980.0, 700.0],
        [1280.0, 800.0],
        [3440.0, 1440.0],
    ] {
        let screen = egui::Rect::from_min_size(pos2(0.0, 0.0), size.into());
        let mut window = build(builder(Theme::Dark, size, 1.0), Sample::Siege);
        letters(&mut window, "c");
        window.run();
        for name in ["SW-Core", "SW-Etage2", "PC-101", "Internet", "Borne-Etage1"] {
            let place = at(&window, name);
            click(&mut window, place, Modifiers::NONE);
            window.run();
            assert_eq!(asked(&window).as_deref(), Some(name));
            let panel = area(&window, "Ports");
            // Dans une fenêtre étroite, il se pose en bas, par-dessus les outils et à la place de la consigne.
            let is_low = size[0] < 620.0;
            let below = if is_low { &[][..] } else { &["Outils", "Message"] };
            for other in [TITLE_BAR, FOOT].iter().chain(below) {
                let other = area(&window, other);
                assert!(!panel.intersects(other), "{size:?} {name} {panel:?} {other:?}");
            }
            if is_low {
                assert_eq!((panel.left(), panel.right()), (12.0, size[0] - 12.0), "{name}");
                let foot = area(&window, FOOT);
                assert_eq!(panel.bottom(), foot.top() - 12.0, "{name}");
            }
            // Ni l'équipement, ni son nom ne sont cachés.
            for place in surrounds(&window, name) {
                assert!(!panel.intersects(place), "{size:?} {name} {panel:?} {place:?}");
                assert!(screen.contains_rect(place), "{size:?} {name} {place:?}");
            }
            assert!(screen.contains_rect(panel), "{size:?} {name} {panel:?}");
            // Le port proposé se voit en entier.
            assert!(panel.contains_rect(focused_place(&window)));
            press(&mut window, "Fermer le menu des ports");
        }
        press(&mut window, "Connecter");
        let title = window.get_by_role_and_label(Role::Label, "Tirer un câble").rect();
        assert!(screen.contains_rect(title), "{size:?} {title:?}");
        // Toutes les lignes se voient d'un coup, la dernière comprise.
        for name in [
            "Automatique (d'après les ports)",
            "Lien de haute disponibilité (HA)",
        ] {
            let place = window.get_by_label(name).rect();
            assert!(screen.contains_rect(place), "{size:?} {name} {place:?}");
        }
        // Au clavier, chaque ligne se montre à son tour.
        for _ in 0..14 {
            key(&mut window, Key::ArrowDown);
            let line = focused_place(&window);
            assert!(screen.contains_rect(line), "{size:?} {line:?}");
        }
        key(&mut window, Key::Escape);
        key(&mut window, Key::Escape);
        let mut window = chosen(size);
        assert!(screen.contains_rect(area(&window, "Câble choisi")), "{size:?}");
        press(&mut window, "Type de câble : Fibre multimode");
        for name in ["Cuivre (Ethernet)", "Lien de haute disponibilité (HA)"] {
            assert!(window.query_by_label(name).is_some(), "{size:?} {name}");
        }
    }
}

/// « Petit bureau », tel que kyfRev le donne : le type, le nom et la place de chaque équipement.
const OFFICE: [(&str, &str, f32, f32); 9] = [
    ("internet", "Internet", 0.0, -330.0),
    ("modem", "Box", 0.0, -190.0),
    ("switch-non-administrable", "Switch", 0.0, -40.0),
    ("pc", "Poste 1", -425.0, 130.0),
    ("pc", "Poste 2", -255.0, 130.0),
    ("pc", "Poste 3", -85.0, 130.0),
    ("pc", "Poste 4", 85.0, 130.0),
    ("imprimante", "Imprimante", 255.0, 130.0),
    ("point-acces", "Wi-Fi", 425.0, 130.0),
];

/// Ses câbles, dans l'ordre : un équipement et son port, l'autre et le sien.
const CABLES: [(&str, &str, &str, &str); 8] = [
    ("Internet", "Internet", "Box", "PON"),
    ("Switch", "8", "Box", "LAN1"),
    ("Switch", "1", "Poste 1", "Ethernet"),
    ("Switch", "2", "Poste 2", "Ethernet"),
    ("Switch", "3", "Poste 3", "Ethernet"),
    ("Switch", "4", "Poste 4", "Ethernet"),
    ("Switch", "5", "Imprimante", "Ethernet"),
    ("Switch", "6", "Wi-Fi", "eth0"),
];

fn kind(key: &str) -> &'static kyf_app::catalog::DeviceKind {
    kyf_app::catalog::find_or_generic(key)
}

/// Un schéma sans ce que ce lot ne sait pas encore poser : ni adresses, ni zones, ni identifiants.
fn plain(document: &Document) -> impl PartialEq + std::fmt::Debug + use<> {
    let port = |port: &Interface| {
        assert!(port.vlans.is_none() && !port.wired_elsewhere);
        let speed = port.speed.map(|speed| speed.mbits());
        format!(
            "{} {:?} {speed:?} {} {:?} {:?} {}",
            port.name, port.kind, port.shared, port.role, port.nature, port.disabled
        )
    };
    let devices = document.devices().iter().map(|device| {
        let place = (device.position.x, device.position.y);
        let ports: Vec<_> = device.interfaces.iter().map(port).collect();
        (
            device.kind.clone(),
            device.name.clone(),
            place,
            device.size,
            ports,
        )
    });
    (devices.collect::<Vec<_>>(), cables(document))
}

/// Compare au modèle, annule tout jusqu'au schéma vide, puis rétablit tout.
fn finish(window: &mut Window) {
    settle(window);
    let done = window.state().session().document().clone();
    let model = samples::template(Template::SmallOffice);
    assert_eq!(Some(plain(&done)), model.ok().as_ref().map(plain));
    let empty = Sample::Empty.document();
    let undo = |window: &Window, name: &str| {
        let button = window.get_by_role_and_label(Role::Button, name);
        button.accesskit_node().is_disabled()
    };
    let mut steps = 0;
    while window.state().session().can_undo() {
        window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        window.run();
        steps += 1;
    }
    settle(window);
    assert_eq!(*window.state().session().document(), empty);
    assert!(undo(window, "Annuler") && !undo(window, "Rétablir"));
    for _ in 0..steps {
        window.key_press_modifiers(Modifiers::COMMAND, Key::Y);
        window.run();
    }
    settle(window);
    assert_eq!(*window.state().session().document(), done);
    assert!(!undo(window, "Annuler") && undo(window, "Rétablir"));
}

/// Un schéma vide où tout « Petit bureau » tiendra à l'écran.
fn blank() -> Window {
    build(builder(Theme::Light, [1440.0, 900.0], 1.0), Sample::Empty)
}

/// Critère 10 : la fin du lot.
#[test]
fn petit_bureau_se_refait_a_la_souris() {
    let mut window = blank();
    with_mouse(&mut window);
    finish(&mut window);
}

fn with_mouse(window: &mut Window) {
    // Le plan glisse sous le bouton du milieu : le haut du schéma passe sous les barres.
    let place = |window: &Window, x: f32, y: f32| {
        let at = window
            .state()
            .session()
            .view()
            .to_screen(Point::new(x.into(), y.into()));
        pos2(at.x as f32, at.y as f32)
    };
    let zero = place(window, 0.0, 0.0);
    // À côté des modèles que propose le schéma vide.
    let from = pos2(100.0, 450.0);
    let to = from + (pos2(720.0, 500.0) - zero);
    window.event(Event::PointerMoved(from));
    window.event(button(PointerButton::Middle, from, true));
    window.step();
    window.event(Event::PointerMoved(to));
    window.step();
    window.event(button(PointerButton::Middle, to, false));
    window.run();
    assert!((place(window, 0.0, 0.0) - pos2(720.0, 500.0)).length() < 0.01);

    for (key_of, name, x, y) in OFFICE {
        let kind = kind(key_of);
        press(window, "Ajouter");
        assert_eq!(focused(window).as_deref(), Some(CATALOG_SEARCH), "{name}");
        letters(window, kind.name);
        window.run();
        press(window, &format!("Ajouter : {}", kind.name));
        // Alt : là où est le pointeur, sans grille.
        let there = place(window, x, y);
        click(window, there, Modifiers::ALT);
        settle(window);
        // Deux clics de suite ouvrent son nom, passé le temps où celui de la pose compterait avec eux.
        window.run_steps(60);
        for _ in 0..2 {
            for pressed in [true, false] {
                window.event(button(PointerButton::Primary, there, pressed));
                window.step();
            }
        }
        window.run();
        assert_eq!(focused(window).as_deref(), Some("Nom de l'équipement"), "{name}");
        letters(window, name);
        let away = place(window, 0.0, 230.0);
        click(window, away, Modifiers::NONE);
        settle(window);
    }
    for (from, port, to, other) in CABLES {
        let medium = if from == "Internet" {
            "Interconnexion opérateur / WAN"
        } else {
            "Cuivre (Ethernet)"
        };
        press(window, "Connecter");
        press(window, medium);
        for (name, port) in [(from, port), (to, other)] {
            let there = at(window, name);
            click(window, there, Modifiers::NONE);
            window.run();
            assert_eq!(asked(window).as_deref(), Some(name));
            let found = named(window, &format!("Port {port}, libre"));
            press(window, &found);
        }
        settle(window);
    }
}

/// Tient une flèche le temps qu'elle avance de `times` pas : tout ne fait qu'un pas à annuler.
fn hold(window: &mut Window, arrow: Key, modifiers: Modifiers, times: u32) {
    let press = |pressed, repeat| Event::Key {
        key: arrow,
        physical_key: Some(arrow),
        pressed,
        repeat,
        modifiers,
    };
    for rank in 0..times {
        window.event_modifiers(press(true, rank > 0), modifiers);
        window.step();
    }
    if times > 0 {
        window.event_modifiers(press(false, false), modifiers);
        window.step();
    }
}

/// Critère 11 : le même, sans la souris.
#[test]
fn petit_bureau_se_refait_au_clavier() {
    let mut window = blank();
    with_keyboard(&mut window);
    finish(&mut window);
}

fn with_keyboard(window: &mut Window) {
    for (key_of, name, x, y) in OFFICE {
        let kind = kind(key_of);
        letters(window, "a");
        letters(window, kind.name);
        window.run();
        key(window, Key::Tab);
        assert_eq!(focused(window), Some(format!("Ajouter : {}", kind.name)));
        key(window, Key::Enter);
        settle(window);
        key(window, Key::F2);
        letters(window, name);
        key(window, Key::Enter);
        settle(window);
        // Les flèches vont de 20 en 20, et de 1 en 1 avec Maj.
        let session = window.state().session();
        let now = session.selected().map(|device| device.position);
        let now = now.map_or((0.0, 0.0), |now| (now.x, now.y));
        let ways = [
            (f64::from(x) - now.0, Key::ArrowRight, Key::ArrowLeft),
            (f64::from(y) - now.1, Key::ArrowDown, Key::ArrowUp),
        ];
        for (away, more, less) in ways {
            let arrow = if away > 0.0 { more } else { less };
            let away = away.abs().round() as u32;
            for (times, modifiers) in [(away / 20, Modifiers::NONE), (away % 20, Modifiers::SHIFT)] {
                hold(window, arrow, modifiers, times);
            }
        }
        settle(window);
    }
    for (from, port, to, other) in CABLES {
        if from == "Internet" {
            // Le lien de l'opérateur n'est pas celui que donneraient ses ports : il se prend dans le menu.
            tab_to(window, "Connecter");
            key(window, Key::Enter);
            for _ in 0..14 {
                if focused(window).as_deref() == Some("Interconnexion opérateur / WAN") {
                    break;
                }
                key(window, Key::ArrowDown);
            }
            key(window, Key::Enter);
        } else {
            letters(window, "c");
            window.run();
        }
        for (name, port) in [(from, port), (to, other)] {
            tab_to(window, &format!("{name}, "));
            key(window, Key::Enter);
            assert_eq!(asked(window).as_deref(), Some(name));
            // Taper filtre, Entrée descend au port, Entrée le branche.
            letters(window, port);
            key(window, Key::Enter);
            assert!(focused(window).is_some_and(|name| name.starts_with(&format!("Port {port}, libre"))));
            key(window, Key::Enter);
        }
        settle(window);
    }
}

/// Les images à regarder.
#[cfg(windows)]
mod images {
    use super::*;
    use std::path::PathBuf;
    use std::sync::PoisonError;

    fn click_on(window: &mut Window, name: &str) {
        let place = at(window, name);
        click(window, place, Modifiers::NONE);
        window.run();
    }

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_relier() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        type Act = fn(&mut Window);
        let scenes: [(&str, Sample, Act); 13] = [
            ("01-menu-des-cables", Sample::Siege, |window| {
                press(window, "Connecter")
            }),
            ("02-ports-du-premier", Sample::Siege, |window| {
                letters(window, "c");
                click_on(window, "SW-Core");
            }),
            ("03-ports-du-second", Sample::Siege, |window| {
                letters(window, "c");
                click_on(window, "SW-Core");
                window.key_press(Key::Enter);
                window.run();
                click_on(window, "SW-Etage2");
            }),
            ("04-ports-filtres-au-clavier", Sample::Siege, |window| {
                letters(window, "c");
                click_on(window, "SW-Etage2");
                letters(window, "1/2");
                window.run();
                window.key_press(Key::Enter);
            }),
            ("05-ports-rien", Sample::Siege, |window| {
                letters(window, "c");
                click_on(window, "SW-Etage2");
                letters(window, "zz");
            }),
            ("06-ports-refus", Sample::Siege, |window| {
                letters(window, "c");
                click_on(window, "SW-Core");
                let taken = named(window, "Port 1/1, occupé, va vers ");
                press(window, &taken);
            }),
            ("07-cable-en-main", Sample::Siege, |window| {
                press(window, "Connecter");
                press(window, "Fibre multimode");
                click_on(window, "SW-Core");
                window.key_press(Key::Enter);
                window.run();
                let place = at(window, "SW-Core") + vec2(120.0, 90.0);
                window.hover_at(place);
            }),
            ("08-cable-sur-le-second", Sample::Siege, |window| {
                letters(window, "c");
                click_on(window, "SW-Core");
                window.key_press(Key::Enter);
                window.run();
                let place = at(window, "SW-Etage2");
                window.hover_at(place);
            }),
            ("09-cable-refus", Sample::Siege, |window| {
                letters(window, "c");
                click_on(window, "SW-Core");
                window.key_press(Key::Enter);
                window.run();
                click_on(window, "SW-Core");
            }),
            ("10-poignee", Sample::Siege, |window| {
                window.state_mut().session_mut().zoom_reset();
                settle(window);
                let place = at(window, "SW-Etage2");
                window.hover_at(place);
            }),
            ("11-barre-du-cable", Sample::Siege, choose_cable),
            ("12-types-du-cable", Sample::Siege, |window| {
                choose_cable(window);
                press(window, "Type de câble : Fibre multimode");
            }),
            ("13-bout-detache", Sample::Siege, |window| {
                // En dessous de 40 %, un câble n'a pas de poignées.
                window.state_mut().session_mut().zoom_reset();
                choose_cable(window);
                // Le bout le plus loin de SW-Core, s'il est dans la fenêtre.
                let screen = window.ctx.content_rect().shrink(20.0);
                let grips = window.state().tools().grips().iter().rev();
                let mut grips = grips.map(|(_, at)| pos2(at.x as f32, at.y as f32));
                let grip = grips.find(|at| screen.contains(*at)).unwrap();
                click(window, grip, Modifiers::NONE);
                window.run();
                window.hover_at(grip + vec2(60.0, 40.0));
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
                    let is_chosen = ["01", "03", "07", "11"].contains(&&name[..2]);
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
        // Les traits du DAC, de l'AOC et des fibres, aux trois zooms et dans chaque thème.
        for (theme, contrast, tone) in [
            (Theme::Light, false, "clair"),
            (Theme::Dark, false, "fonce"),
            (Theme::Light, true, "contraste-clair"),
            (Theme::Dark, true, "contraste-fonce"),
        ] {
            for zoom in [0.3, 1.0, 2.0] {
                let name = format!("15-traits-{tone}-{:.0}.png", zoom * 100.0);
                if !name.contains(&*only) {
                    continue;
                }
                let mut window = build(builder(theme, [900.0, 700.0], 1.0).wgpu(), Sample::Siege);
                if contrast {
                    theme::set_contrast(&window.ctx, true);
                }
                let links = window.state().session().document().links();
                let links: Vec<_> = links.iter().map(|link| link.id.clone()).collect();
                let media = [
                    Medium::Dac,
                    Medium::Aoc,
                    Medium::MultiModeFiber,
                    Medium::SingleModeFiber,
                ];
                for (id, medium) in links.into_iter().zip(media.into_iter().cycle()) {
                    let session = window.state_mut().session_mut();
                    session.select_only([id]);
                    settle(&mut window);
                    let own = window.state().session().chosen_cables().unwrap()[0].medium;
                    if own != medium {
                        press(
                            &mut window,
                            &format!("Type de câble : {}", kyf_app::texts::medium_name(own)),
                        );
                        press(&mut window, kyf_app::texts::medium_name(medium));
                        settle(&mut window);
                    }
                }
                let session = window.state_mut().session_mut();
                session.select_only([]);
                session.zoom_to(zoom, Point::new(450.0, 350.0));
                window.event(Event::PointerGone);
                settle(&mut window);
                window.render().unwrap().save(folder.join(name)).unwrap();
            }
        }
        type Way = fn(&mut Window);
        let ways: [(&str, Way); 2] = [("souris", with_mouse), ("clavier", with_keyboard)];
        for (way, act) in ways {
            for (theme, tone) in [(Theme::Light, "clair"), (Theme::Dark, "fonce")] {
                let name = format!("14-petit-bureau-{way}-{tone}.png");
                if !name.contains(&*only) {
                    continue;
                }
                let mut window = build(builder(theme, [1440.0, 900.0], 1.0).wgpu(), Sample::Empty);
                act(&mut window);
                window.state_mut().session_mut().select_only([]);
                window.event(Event::PointerGone);
                window.run();
                press(&mut window, "Tout voir");
                settle(&mut window);
                window.render().unwrap().save(folder.join(name)).unwrap();
            }
        }
    }

    /// Choisit le câble du cœur au deuxième étage.
    fn choose_cable(window: &mut Window) {
        let session = window.state_mut().session_mut();
        let id = siege_cable(session.document());
        session.select_only([id]);
        settle(window);
    }
}

/// Ce que la barre du câble choisi cache : ses bouts, puis l'aire des équipements et des noms.
struct Hidden {
    ends: Vec<egui::Pos2>,
    solids: Vec<egui::Rect>,
}

impl Hidden {
    fn new(window: &Window) -> Self {
        use kyf_app::focus::Target;
        use kyf_scene::Shape;
        let session = window.state().session();
        let pos = |at: Point| pos2(at.x as f32, at.y as f32);
        let chosen = session.selection().iter();
        // Les bouts d'abord, puis leurs poignées, juste hors des icônes.
        let ends = chosen
            .flat_map(|id| [session.ends(id), session.holds(id)])
            .flatten();
        let view = session.view();
        let shown = session.shown(0.0, 0.0, |_| false).filter(|shown| !shown.covered);
        let shown = shown.map(|shown| (shown.item, shown.target));
        let all = shown.chain(session.revealed().map(|(item, target)| (item, Some(target))));
        let solids = all.filter(|(item, target)| match item.shape {
            Shape::Icon { .. } => true,
            Shape::Label(_) => matches!(target, Some(Target::Device(_))),
            _ => false,
        });
        let solids = solids.filter_map(|(item, _)| item.on_screen(&view));
        Self {
            ends: ends.flatten().map(pos).collect(),
            solids: solids
                .map(|place| egui::Rect::from_min_max(pos(place.min), pos(place.max)))
                .collect(),
        }
    }

    /// Les bouts à moins de `around` pixels de la barre.
    fn ends(&self, bar: egui::Rect, around: f32) -> usize {
        self.ends
            .iter()
            .filter(|end| bar.expand(around).contains(**end))
            .count()
    }

    fn area(&self, bar: egui::Rect) -> f32 {
        let shared = self.solids.iter().map(|place| place.intersect(bar));
        shared
            .filter(|shared| shared.is_positive())
            .map(|shared| shared.area())
            .sum()
    }
}

/// Ce que les barres laissent du plan.
fn free(window: &Window) -> egui::Rect {
    let screen = window.ctx.content_rect();
    egui::Rect::from_min_max(
        pos2(12.0, area(window, TITLE_BAR).bottom() + 12.0),
        pos2(screen.right() - 12.0, area(window, "Outils").top() - 12.0),
    )
}

/// Glisser un peu la vue n'envoie pas la barre ailleurs : elle glisse avec le plan.
#[test]
fn la_barre_du_cable_suit_la_vue() {
    let cases = [
        (Sample::Siege, [470.0, 540.0]),
        (Sample::Siege, [1280.0, 800.0]),
        (Sample::Template(Template::DataCenter), [470.0, 540.0]),
        (Sample::Template(Template::DataCenter), [1280.0, 800.0]),
        (Sample::Generated(500), [1280.0, 800.0]),
    ];
    // De plusieurs départs : d'un seul, tout dépend de ce qui passe sous elle.
    let cases = cases
        .into_iter()
        .flat_map(|own| [0.9, 1.0, 1.1].map(|start| (own, start)));
    let (mut slides, mut strays) = (0, Vec::new());
    for ((sample, size), start) in cases {
        let mut window = build(builder(Theme::Light, size, 1.0), sample);
        let session = window.state_mut().session_mut();
        let middle = Point::new(f64::from(size[0]) / 2.0, f64::from(size[1]) / 2.0);
        session.zoom_to(session.view().zoom * start, middle);
        let links = window.state().session().document().links();
        let links: Vec<_> = links.iter().take(4).map(|link| link.id.clone()).collect();
        for id in links {
            for way in [vec2(3.0, 0.0), vec2(-3.0, 0.0), vec2(0.0, 3.0), vec2(0.0, -3.0)] {
                window.state_mut().session_mut().select_only([id.clone()]);
                settle(&mut window);
                if window.query_by_label("Câble choisi").is_none() {
                    continue;
                }
                let start = area(&window, "Câble choisi");
                let mut before = start;
                let mut jumps = Vec::new();
                for _ in 0..16 {
                    let by = (f64::from(way.x), f64::from(way.y));
                    window.state_mut().session_mut().pan_by(by.0, by.1);
                    window.run();
                    let bar = area(&window, "Câble choisi");
                    // Au bord de la place libre, elle s'arrête : c'est le plan qui passe dessous.
                    let moved = bar.min - before.min;
                    if (moved - way).length() > 1.5 && moved.length() > 1.5 {
                        jumps.push((before.min, bar.min));
                    }
                    before = bar;
                }
                // Une fois au plus, et seulement au bord : ce qui passe sous elle l'oblige à partir.
                let is_forced = |from: &egui::Pos2| {
                    let free = free(&window).shrink(6.0);
                    !free.contains_rect(egui::Rect::from_min_size(*from, start.size()))
                };
                slides += 1;
                if jumps.len() > 1 || !jumps.iter().all(|(from, _)| is_forced(from)) {
                    strays.push(format!("{sample:?} {size:?} {way:?} {start:?} {jumps:?}"));
                }
                assert!(jumps.len() <= 2, "{strays:?}");
                for _ in 0..16 {
                    window
                        .state_mut()
                        .session_mut()
                        .pan_by(-f64::from(way.x), -f64::from(way.y));
                    window.run();
                }
            }
        }
    }
    // Presque jamais deux fois : une place bien meilleure arrive sous elle.
    assert!(
        slides > 200 && strays.len() * 40 <= slides,
        "{strays:#?} sur {slides}"
    );
}

/// La barre d'un câble ne cache aucun de ses bouts s'il reste une place libre, ni un équipement ou un nom s'il en reste une près de lui.
#[test]
fn la_barre_du_cable_ne_cache_pas_ses_bouts() {
    let samples = [
        Sample::Siege,
        Sample::Template(Template::SmallOffice),
        Sample::Template(Template::Floor),
        Sample::Template(Template::RemoteSite),
        Sample::Template(Template::Lab),
        Sample::Template(Template::DataCenter),
    ];
    for sample in samples {
        for size in [[470.0, 540.0], [1280.0, 800.0], [3440.0, 1440.0]] {
            let mut window = build(builder(Theme::Light, size, 1.0), sample);
            let links = window.state().session().document().links();
            let links: Vec<_> = links.iter().map(|link| link.id.clone()).collect();
            for id in links {
                window.state_mut().session_mut().select_only([id.clone()]);
                settle(&mut window);
                let bar = area(&window, "Câble choisi");
                let hidden = Hidden::new(&window);
                // À peu près : le milieu du câble est entre ses bouts.
                let middle = hidden.ends[0] + (hidden.ends[1] - hidden.ends[0]) / 2.0;
                let own = (hidden.ends(bar, 6.0), hidden.area(bar));
                if own.0 > 0 || own.1 > 0.0 {
                    // Rien de mieux ailleurs, à quatre pixels près.
                    let free = free(&window);
                    let mut least = (usize::MAX, f32::MAX);
                    let (wide, high) = (free.width() - bar.width(), free.height() - bar.height());
                    for down in 0..=(high / 4.0) as u32 {
                        for right in 0..=(wide / 4.0) as u32 {
                            let from = free.min + vec2(right as f32, down as f32) * 4.0;
                            let there = egui::Rect::from_min_size(from, bar.size());
                            least.0 = least.0.min(hidden.ends(there, 6.0));
                            let gap = there.distance_to_pos(middle);
                            // Une place neuve laisse douze pixels à une poignée.
                            if gap <= 160.0 && hidden.ends(there, 12.0) == 0 {
                                least.1 = least.1.min(hidden.area(there));
                            }
                        }
                    }
                    assert!(own.0 <= least.0, "{sample:?} {size:?} {id:?}");
                    assert!(
                        own.1 <= least.1.max(0.0) + 40.0,
                        "{sample:?} {size:?} {id:?} {own:?} {least:?}"
                    );
                }
            }
        }
    }
}

/// Dans une petite fenêtre, la barre passe sur deux rangées ou s'éloigne plutôt que de cacher un nom ou un équipement. Jamais une poignée.
#[test]
fn etroite_la_barre_du_cable_cache_le_moins_possible() {
    // Pour chaque taille : combien de barres cachent encore quelque chose, faute de place, et combien de pixels carrés au plus.
    let sizes = [[470.0, 540.0], [560.0, 540.0], [620.0, 540.0], [760.0, 600.0]];
    for (sample, most) in [
        (Sample::Siege, [(14, 400), (9, 1200), (3, 940), (0, 0)]),
        (
            Sample::Template(Template::DataCenter),
            [(11, 1160), (3, 1180), (2, 900), (0, 0)],
        ),
        (
            Sample::Template(Template::RemoteSite),
            [(7, 1540), (4, 1350), (2, 80), (0, 0)],
        ),
    ] {
        for (size, (count, widest)) in sizes.into_iter().zip(most) {
            let mut window = build(builder(Theme::Light, size, 1.0), sample);
            let links = window.state().session().document().links();
            let links: Vec<_> = links.iter().map(|link| link.id.clone()).collect();
            let (mut hidden, mut grips) = (Vec::new(), 0);
            for id in links {
                window.state_mut().session_mut().select_only([id]);
                settle(&mut window);
                let bar = area(&window, "Câble choisi");
                let around = Hidden::new(&window);
                hidden.push(around.area(bar) as u32);
                grips += around.ends(bar, 6.0);
            }
            assert_eq!(grips, 0, "{sample:?} {size:?}");
            let bad = hidden.iter().filter(|hidden| **hidden > 0).count();
            let is_less = bad <= count && hidden.iter().all(|hidden| *hidden <= widest);
            assert!(is_less, "{sample:?} {size:?} {hidden:?}");
        }
    }
}

/// Ce que coûte de chercher la place de la barre pendant que la vue glisse, au plus serré.
#[test]
#[ignore = "ne contrôle rien : une mesure, à lancer seule et en release"]
fn mesurer_la_barre_du_cable() {
    let mut window = window(Sample::Generated(2000));
    for zoom in [0.05, 0.2, 0.5, 1.0] {
        for is_chosen in [false, true] {
            let session = window.state_mut().session_mut();
            session.zoom_to(zoom, Point::new(450.0, 350.0));
            session.select(None);
            settle(&mut window);
            let session = window.state_mut().session_mut();
            let is_seen = |id: &ObjectId| {
                let ends = session.ends(id).unwrap_or_default();
                ends.iter()
                    .all(|end| (300.0..600.0).contains(&end.x) && (250.0..450.0).contains(&end.y))
            };
            let links = session.document().links().iter().map(|link| link.id.clone());
            let link = { links }.find(is_seen);
            session.select_only(link.into_iter().filter(|_| is_chosen));
            settle(&mut window);
            let is_shown = window.query_by_label("Câble choisi").is_some();
            let mut times = Vec::new();
            for rank in 0..100 {
                let way = if rank % 40 < 20 { 2.0 } else { -2.0 };
                window.state_mut().session_mut().pan_by(way, 0.0);
                let start = Instant::now();
                window.step();
                times.push(start.elapsed().as_secs_f64() * 1e3);
            }
            times.sort_by(f64::total_cmp);
            println!(
                "{zoom} barre {is_shown} : médiane {:.2} ms, 95 % {:.2} ms",
                times[50], times[95]
            );
        }
    }
}

/// Le menu des ports de cet équipement, ouvert à la souris.
fn opened(name: &str) -> Window {
    let mut window = window(Sample::Siege);
    letters(&mut window, "c");
    let place = at(&window, name);
    click(&mut window, place, Modifiers::NONE);
    window.run();
    window
}

/// Ce qui est tapé dans le filtre des ports.
fn filtered(window: &Window) -> String {
    let field = window.get_by_role_and_label(Role::TextInput, "Filtrer les ports");
    field.accesskit_node().value().unwrap_or_default()
}

/// Vrai si le clavier est à quelque chose du menu des ports.
fn is_inside(window: &Window) -> bool {
    let place = focused_place(window);
    place.is_positive() && area(window, "Ports").contains_rect(place)
}

/// Quoi que l'on ait cliqué, le menu ouvert garde le clavier : rien de ce qui se tape ne va au plan.
#[test]
fn le_menu_des_ports_garde_le_clavier() {
    type Way = fn(&Window) -> egui::Pos2;
    let ways: [(&str, Way); 5] = [
        ("libres", |window| {
            window.get_by_label("Libres seulement").rect().center()
        }),
        ("occupé", |window| {
            let name = named(window, "Port 1/1, occupé, va vers ");
            window.get_by_label(&name).rect().center()
        }),
        ("compte", |window| {
            window.get_by_label("25 ports libres sur 28").rect().center()
        }),
        ("fond", |window| {
            area(window, "Ports").left_bottom() + vec2(4.0, -4.0)
        }),
        ("équipement", |window| at(window, "SW-Etage2")),
    ];
    let same = |window: &Window, name: &str| {
        assert_eq!(asked(window).as_deref(), Some("SW-Etage2"), "{name}");
        assert_eq!(all_devices(window), 13, "{name}");
        assert!(is_inside(window), "{name} : {:?}", focused(window));
        assert!(window.query_by_label("Famille : Tous").is_none(), "{name}");
    };
    for (way, place) in ways {
        for waits in [true, false] {
            for letter in ["s", "a", "v", "c", "/", "1"] {
                let name = format!("{way} {letter} {waits}");
                let mut window = opened("SW-Etage2");
                let place = place(&window);
                click(&mut window, place, Modifiers::NONE);
                if waits {
                    window.run();
                }
                letters(&mut window, letter);
                window.run();
                same(&window, &name);
                assert_eq!(filtered(&window), letter, "{name}");
            }
        }
        for key_of in [Key::Delete, Key::ArrowDown, Key::ArrowLeft, Key::F2, Key::Space] {
            let mut window = opened("SW-Etage2");
            let place = place(&window);
            click(&mut window, place, Modifiers::NONE);
            window.run();
            key(&mut window, key_of);
            assert!(
                asked(&window).is_some() || key_of == Key::Space,
                "{way} {key_of:?}"
            );
            assert_eq!(all_devices(&window), 13);
        }
    }
    // Un filtre sans résultat garde le clavier.
    for key_of in [Key::Enter, Key::ArrowDown] {
        let mut window = opened("SW-Etage2");
        letters(&mut window, "zz");
        window.run();
        key(&mut window, key_of);
        same(&window, "sans résultat");
        letters(&mut window, "s");
        window.run();
        assert_eq!(filtered(&window), "zzs");
    }
    // Une autre fenêtre devant, puis la nôtre.
    let mut window = opened("SW-Etage2");
    for has_focus in [false, true] {
        window.event(Event::WindowFocused(has_focus));
        window.run();
    }
    letters(&mut window, "s");
    window.run();
    same(&window, "fenêtre");
    assert_eq!(filtered(&window), "s");
    // Le clavier ailleurs : il revient avec la lettre.
    let mut window = opened("SW-Etage2");
    window.get_by_label("Tout voir").focus();
    window.run();
    letters(&mut window, "s");
    window.run();
    same(&window, "ailleurs");
    assert_eq!(filtered(&window), "s");
}

/// Tab fait le tour du menu des ports, dans les deux sens, sans en sortir.
#[test]
fn tab_fait_le_tour_du_menu_des_ports() {
    let mut window = opened("SW-Etage2");
    for modifiers in [Modifiers::NONE, Modifiers::SHIFT] {
        let first = focused(&window);
        let mut seen = Vec::new();
        for _ in 0..5 {
            window.key_press_modifiers(modifiers, Key::Tab);
            window.run();
            assert!(is_inside(&window), "{:?}", focused(&window));
            seen.push(focused(&window));
        }
        assert_eq!(seen.last(), Some(&first));
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), 5, "{seen:?}");
    }
}

/// Ctrl+Z repose le câble puis annule, menu ouvert ou non. Dans le filtre, il défait d'abord ce qui est tapé.
#[test]
fn ctrl_z_repose_le_cable_puis_annule() {
    let undo = |window: &mut Window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        settle(window);
    };
    for (name, text, start) in [
        ("sans menu", None, None),
        ("menu", Some(""), None),
        ("filtre", Some("1/2"), None),
        // Quitté puis repris, le filtre n'a plus rien à défaire lui-même.
        ("filtre repris", Some("1/2"), Some(Key::Enter)),
    ] {
        let mut window = window(Sample::Siege);
        let before = window.state().session().document().clone();
        letters(&mut window, "s");
        settle(&mut window);
        assert_eq!(all_devices(&window), 14);
        letters(&mut window, "c");
        window.run();
        if text.is_none() {
            press(&mut window, "Fermer le menu des ports");
        }
        if let Some(text) = text.filter(|text| !text.is_empty()) {
            letters(&mut window, text);
            window.run();
            if let Some(leave) = start {
                key(&mut window, leave);
                key(&mut window, Key::ArrowUp);
                assert_eq!(focused(&window).as_deref(), Some("Filtrer les ports"));
            }
            for _ in 0..4 {
                if filtered(&window).is_empty() {
                    break;
                }
                undo(&mut window);
                assert_eq!(all_devices(&window), 14, "{name}");
                assert!(window.state().tools().cable().is_some(), "{name}");
            }
            assert_eq!(filtered(&window), "", "{name}");
        }
        undo(&mut window);
        assert!(window.state().tools().cable().is_none(), "{name}");
        assert!(asked(&window).is_none(), "{name}");
        assert_eq!(*window.state().session().document(), before, "{name}");
    }
}

/// Ctrl+Y fait de même dans le filtre : il y remet d'abord ce que Ctrl+Z vient d'y défaire, puis il repose le câble et rétablit.
#[test]
fn ctrl_y_repose_le_cable_puis_retablit() {
    let press = |window: &mut Window, key| {
        window.key_press_modifiers(Modifiers::COMMAND, key);
        settle(window);
    };
    let mut window = window(Sample::Siege);
    letters(&mut window, "s");
    settle(&mut window);
    let after = window.state().session().document().clone();
    press(&mut window, Key::Z);
    assert_eq!(all_devices(&window), 13);
    let core = at(&window, "SW-Core");
    window.state_mut().session_mut().select(None);
    letters(&mut window, "c");
    click(&mut window, core, Modifiers::NONE);
    letters(&mut window, "1/2");
    window.run();
    while !filtered(&window).is_empty() {
        press(&mut window, Key::Z);
    }
    press(&mut window, Key::Y);
    assert!(!filtered(&window).is_empty());
    assert_eq!(all_devices(&window), 13);
    while !filtered(&window).is_empty() {
        press(&mut window, Key::Z);
    }
    assert_eq!(all_devices(&window), 13);
    assert!(window.state().tools().cable().is_some());
    // Une lettre tapée puis effacée : il n'y a plus rien à remettre dans le filtre.
    letters(&mut window, "1");
    key(&mut window, Key::Backspace);
    settle(&mut window);
    assert_eq!(focused(&window).as_deref(), Some("Filtrer les ports"));
    press(&mut window, Key::Y);
    assert!(window.state().tools().cable().is_none() && asked(&window).is_none());
    assert_eq!(*window.state().session().document(), after);
}

/// Le filtre d'un autre équipement ne sait rien de ce qui a été tapé et défait dans le premier.
#[test]
fn le_filtre_oublie_ce_que_le_menu_precedent_a_defait() {
    let press = |window: &mut Window, key| {
        window.key_press_modifiers(Modifiers::COMMAND, key);
        settle(window);
    };
    let mut window = window(Sample::Siege);
    letters(&mut window, "c");
    for (name, text) in [("SW-Core", "1/2"), ("SW-Etage1", "")] {
        let place = at(&window, name);
        click(&mut window, place, Modifiers::NONE);
        settle(&mut window);
        window.get_by_label("Filtrer les ports").focus();
        window.run();
        letters(&mut window, text);
        window.run();
        assert_eq!(filtered(&window), text, "{name}");
        while !filtered(&window).is_empty() {
            press(&mut window, Key::Z);
        }
    }
    assert!(window.state().tools().cable().is_some());
    // Rien à remettre ici : la touche va au schéma, et le câble est reposé.
    press(&mut window, Key::Y);
    assert!(window.state().tools().cable().is_none());
}

/// Un câble après l'autre, au clavier seul ; et le message du premier ne cache pas la consigne du second.
#[test]
fn les_cables_s_enchainent_au_clavier() {
    let mut window = window(Sample::Siege);
    let before = count(&window);
    letters(&mut window, "c");
    tab_to(&mut window, "SW-Core");
    for _ in 0..2 {
        key(&mut window, Key::Enter);
    }
    tab_to(&mut window, "SW-Etage1");
    for _ in 0..2 {
        key(&mut window, Key::Enter);
    }
    settle(&mut window);
    assert_eq!(count(&window), before + 1);
    assert!(message(&window).contains("Câble branché."));
    letters(&mut window, "c");
    window.run();
    let said = message(&window);
    assert!(
        said.contains("Câble automatique en main : cliquez le premier équipement."),
        "{said}"
    );
    key(&mut window, Key::Enter);
    assert_eq!(asked(&window).as_deref(), Some("SW-Etage1"));
    assert!(message(&window).contains("choisissez le port de SW-Etage1."));
}

/// « Connecter », actionné par un lecteur d'écran, garde le nom en train de s'écrire.
#[test]
fn connecter_garde_le_nom_qui_s_ecrit() {
    for is_small in [true, false] {
        let mut window = window(Sample::Siege);
        let core = at(&window, "SW-Core");
        click(&mut window, core, Modifiers::NONE);
        settle(&mut window);
        let small = area(&window, "Équipement choisi");
        let field = window.get_by_role_and_label(Role::TextInput, "Nom de l'équipement");
        let field = field.rect().center();
        click(&mut window, field, Modifiers::NONE);
        window.run();
        window.key_press_modifiers(Modifiers::COMMAND, Key::A);
        letters(&mut window, "Coeur");
        window.run();
        for button in window.get_all_by_role_and_label(Role::Button, "Connecter") {
            if small.contains(button.rect().center()) == is_small {
                button.click_accesskit();
            }
        }
        window.run();
        if !is_small {
            let line = window.get_by_label("Fibre multimode");
            line.click_accesskit();
            window.run();
        }
        settle(&mut window);
        let devices = window.state().session().document().devices();
        assert!(devices.iter().any(|device| device.name == "Coeur"), "{is_small}");
        assert!(window.state().tools().cable().is_some(), "{is_small}");
        assert_eq!(asked(&window).as_deref(), is_small.then_some("Coeur"));
    }
}

/// Une question ou une liste ouverte par-dessus garde le clavier ; le menu des ports le reprend ensuite.
#[test]
fn le_menu_des_ports_laisse_le_clavier_a_la_question() {
    let mut window = window(Sample::Siege);
    letters(&mut window, "s");
    settle(&mut window);
    letters(&mut window, "c");
    window.run();
    assert!(asked(&window).is_some());
    super::modify::ask_to_close(&mut window);
    window.run();
    assert_eq!(focused(&window).as_deref(), Some("Rester"));
    key(&mut window, Key::Enter);
    assert!(
        asked(&window).is_some() && is_inside(&window),
        "{:?}",
        focused(&window)
    );
}

fn all_devices(window: &Window) -> usize {
    window.state().session().document().devices().len()
}

/// Des ports en nombre, aucun port, un port d'agrégat : le menu tient, se parcourt et refuse ce qu'il faut, à toutes les tailles.
#[test]
fn le_menu_montre_les_equipements_extremes() {
    use kyf_app::model::{Aggregate, Device, Link, Position};
    let id = |name: &str| ObjectId::new(name);
    let port = |rank: usize| Interface::new(id(&format!("p{rank}")), format!("1/{rank}"));
    let device = |name: &str, kind: &str, x: f64, ports: usize| {
        let mut device = Device::new(id(name), kind, name, Position { x, y: 0.0 });
        device.interfaces = (1..=ports).map(port).collect();
        device
    };
    let devices = vec![
        device("Dense", "switch", 0.0, 52),
        device("Châssis", "switch", 180.0, 384),
        device("Baie", "switch", 360.0, 0),
        device("PC", "pc", 540.0, 1),
    ];
    // Deux ports de « Dense » en agrégat, dont un est câblé.
    let mut link = Link::new(id("l"), id("Dense"), id("PC"), Medium::Copper);
    link.a.interface = Some(id("p1"));
    link.b.interface = Some(id("p1"));
    let group = Aggregate::new(id("g"), id("Dense"), "Po1", vec![id("p1"), id("p2")]);
    let start = Document::new("Extrêmes", devices, vec![link]).unwrap();
    let start = start.with_aggregates(vec![group]).unwrap();
    // Le menu ouvert peut couvrir le voisin : la croix d'abord.
    let reach = |window: &mut Window, name: &str| {
        if asked(window).is_some() {
            press(window, "Fermer le menu des ports");
        }
        let there = at(window, name);
        click(window, there, Modifiers::NONE);
        window.run();
        assert_eq!(asked(window).as_deref(), Some(name));
    };
    for size in [[470.0, 540.0], [1280.0, 800.0], [3440.0, 1440.0]] {
        let screen = egui::Rect::from_min_size(pos2(0.0, 0.0), size.into());
        let app = App::open(start.clone(), "Carte d'essai".to_owned());
        let mut window = open(builder(Theme::Light, size, 1.0), app);
        letters(&mut window, "c");
        for (name, ports) in [("Dense", 52), ("Châssis", 384)] {
            reach(&mut window, name);
            assert!(screen.contains_rect(area(&window, "Ports")), "{size:?} {name}");
            assert!(is_inside(&window), "{size:?} {name}");
            for (key_of, rank) in [(Key::End, ports), (Key::Home, 1)] {
                key(&mut window, key_of);
                window.run_steps(30);
                let start = format!("Port 1/{rank}, ");
                assert!(focused(&window).unwrap().starts_with(&start), "{size:?} {name}");
                assert!(is_inside(&window), "{size:?} {name} {rank}");
            }
        }
        // Un membre de l'agrégat dit pourquoi il se refuse ; le câble reste en main.
        reach(&mut window, "Dense");
        for (rank, why) in [
            (1, "1/1 est pris par le câble vers PC. Déplacez d'abord ce câble."),
            (
                2,
                "Port source « 1/2 » : membre de l'agrégat « Po1 », déjà câblé.",
            ),
        ] {
            let name = named(&window, &format!("Port 1/{rank}, "));
            press(&mut window, &name);
            assert!(message(&window).contains(why), "{}", message(&window));
            assert!(window.state().tools().cable().is_some() && is_inside(&window));
        }
        // Sans aucun port : rien à filtrer, et Entrée en ajoute un.
        reach(&mut window, "Baie");
        window.get_by_label("Cet équipement n'a pas encore de port.");
        assert!(window.query_by_label("Filtrer les ports").is_none());
        letters(&mut window, "s1");
        window.key_press(Key::Tab);
        window.run();
        assert_eq!(all_devices(&window), 4);
        assert!(is_inside(&window));
        let add = "Aucun port libre : ajouter un port et y brancher";
        tab_to(&mut window, add);
        key(&mut window, Key::Enter);
        // Du port ajouté au 52e de l'autre, en un pas.
        reach(&mut window, "Dense");
        letters(&mut window, "1/52");
        window.run();
        for _ in 0..2 {
            key(&mut window, Key::Enter);
        }
        settle(&mut window);
        let last = cables(window.state().session().document()).pop().unwrap();
        assert_eq!(last.1, "Dense [1/52]", "{size:?}");
        assert!(
            last.0.starts_with("Baie [") && last.0 != "Baie [-]",
            "{size:?} {}",
            last.0
        );
        window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        settle(&mut window);
        assert_eq!(*window.state().session().document(), start);
    }
}
