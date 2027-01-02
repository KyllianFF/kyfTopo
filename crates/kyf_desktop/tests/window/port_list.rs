//! L'onglet Ports du tiroir : la façade, la liste, un port déplié, les ports choisis, et un VLAN que l'on déclare.

use super::add::{letters, message};
use super::modify::{ask_to_close, click, focused, names_chosen};
use super::ports::{click_on, id, key};
use super::properties::{
    DRAWER, alt_enter, device, enter, is_open, retype, said, sized, tab, undo, value, wide,
};
use super::*;
use egui::accesskit::Toggled;
use kyf_app::Command;
use kyf_app::model::{
    Aggregate, Document, End, Interface, Link, MAX_INTERFACES, Medium, PortMode, PortVlans, Speed, VlanId,
    VlanList,
};
use kyf_app::session::Session;
use std::time::Instant;

type Act = fn(&mut Window);

const FILTER: &str = "Filtrer les ports";
const UNTAGGED: &str = "VLAN non tagué";
const TAGGED: &str = "VLAN tagués";
const ADD: &str = "Ajouter un port";
const REMOVE: &str = "Retirer le port";

/// Le tiroir de cet équipement, à l'onglet Ports.
pub(crate) fn ports(window: &mut Window, name: &str) {
    let own = id(window, name);
    window.state_mut().session_mut().select(Some(own));
    alt_enter(window);
    tab(window, "Ports");
    settle(window);
}

/// Le port de ce nom.
fn port(window: &Window, name: &str) -> Interface {
    let own = device(window, "SW-Core").interfaces;
    own.into_iter().find(|port| port.name == name).unwrap()
}

pub(crate) fn vlans(window: &Window, name: &str) -> (Option<PortMode>, String, String) {
    let Some(own) = port(window, name).vlans else {
        return (None, String::new(), String::new());
    };
    let text = |list: Option<VlanList>| list.map(|list| list.to_string()).unwrap_or_default();
    let untagged = own.untagged.map(|number| number.to_string());
    (Some(own.mode), untagged.unwrap_or_default(), text(own.tagged))
}

/// Les cases de la façade, puis les lignes : chacune commence par « Port 1/6, ».
fn options(window: &Window, name: &str) -> Vec<egui::Rect> {
    let start = format!("Port {name},");
    let all = window.query_all_by_role(Role::ListBoxOption);
    let own = all.filter(|node| {
        let label = node.accesskit_node().label().unwrap_or_default();
        // Une ligne qui a le clavier reste là sans place, même hors de la liste.
        label.starts_with(&start) && node.accesskit_node().raw_bounds().is_some()
    });
    own.map(|node| node.rect()).collect()
}

/// La ligne de ce port : la dernière des deux, la façade est au-dessus.
#[track_caller]
pub(crate) fn row(window: &Window, name: &str) -> egui::Rect {
    let all = options(window, name);
    all.into_iter()
        .max_by(|a, b| a.top().total_cmp(&b.top()))
        .unwrap()
}

pub(crate) fn cell(window: &Window, name: &str) -> egui::Rect {
    let all = options(window, name);
    all.into_iter()
        .min_by(|a, b| a.top().total_cmp(&b.top()))
        .unwrap()
}

pub(crate) fn press_at(window: &mut Window, place: egui::Pos2) {
    click(window, place, Modifiers::NONE);
    window.run();
    settle(window);
}

/// Choisit un port sur la façade : Ctrl+clic.
fn pick_at(window: &mut Window, place: egui::Pos2) {
    click(window, place, Modifiers::COMMAND);
    window.run();
    settle(window);
}

/// Déplie ce port, d'un clic sur son nom.
pub(crate) fn unfold(window: &mut Window, name: &str) {
    bring(window, name);
    press_row(window, name);
    // Ses réglages sont peut-être sous le bord.
    let group = format!("Port {name}");
    for turn in 0..3 {
        let group =
            window.query_by(|own| own.role() == Role::Group && own.label().as_deref() == Some(&*group));
        let Some(group) = group else { return };
        // Plus hauts que le tiroir, c'est leur début qui compte.
        let fields: Vec<_> = group.query_all_by_role(Role::TextInput).collect();
        let button = group.query_all_by_role(Role::Button).last();
        if let Some(own) = [button, fields.last().copied(), fields.first().copied()][turn] {
            own.scroll_to_me();
        }
        window.run();
        settle(window);
    }
}

/// Un clic sur le nom de ce port, dans la liste, là où il est.
pub(crate) fn press_row(window: &mut Window, name: &str) {
    let row = row(window, name);
    press_at(window, row.left_top() + vec2(30.0, 14.0));
}

pub(crate) fn press(window: &mut Window, name: &str) {
    let own = |window: &Window| {
        let all = window.query_all_by_role(Role::Button);
        let mut own = all.filter(|node| node.accesskit_node().label().as_deref() == Some(name));
        let node = own.next_back().unwrap();
        let bounds = node.accesskit_node().raw_bounds();
        if bounds.is_none() {
            node.scroll_to_me();
        }
        bounds.map(|_| node.rect().center())
    };
    let place = own(window);
    window.run();
    let place = place.or_else(|| own(window)).unwrap();
    press_at(window, place);
}

/// Amène ce champ sous les yeux, et y va.
#[cfg(windows)]
fn go(window: &mut Window, name: &str) {
    window.get_by_role_and_label(Role::TextInput, name).scroll_to_me();
    window.run();
    enter(window, name);
}

fn has_button(window: &Window, name: &str) -> bool {
    window
        .query_all_by_role(Role::Button)
        .any(|node| node.accesskit_node().label().as_deref() == Some(name))
}

/// Un équipement seul, avec ce nombre de ports.
pub(crate) fn large(window: &mut Window, count: usize) {
    let core = device(window, "SW-Core");
    let mut own = core.clone();
    own.interfaces = (0..count)
        .map(|rank| {
            let mut port = Interface::new(ObjectId::new(format!("p{rank}")), format!("1/{rank}"));
            port.speed = Speed::from_mbits(1_000);
            port
        })
        .collect();
    let document = Document::new("Beaucoup de ports", vec![own], Vec::new()).unwrap();
    *window.state_mut().session_mut() = Session::new(document);
    settle(window);
    ports(window, "SW-Core");
}

/// Fait défiler la liste jusqu'à ce que cette ligne soit entière sous les yeux. Seules celles que l'on voit se dessinent.
#[track_caller]
pub(crate) fn bring(window: &mut Window, name: &str) {
    for turn in 0..400 {
        let drawer = area(window, DRAWER);
        let seen = drawer.with_min_y(drawer.top() + 95.0);
        let is_seen = |window: &Window| {
            let rows = options(window, name);
            // Un cadre se coupe au bord du tiroir : trop bas, la ligne ne se voit qu'en partie.
            rows.iter()
                .any(|row| row.width() > 200.0 && row.height() >= 29.0 && seen.contains_rect(*row))
        };
        if is_seen(window) {
            // Le défilement finit sa course.
            settle(window);
            if is_seen(window) {
                return;
            }
        }
        if turn == 0 {
            // Elle est peut-être plus haut.
            to_top(window);
            continue;
        }
        window.event(Event::PointerMoved(pos2(
            drawer.left() + 60.0,
            drawer.bottom() - 30.0,
        )));
        window.event(Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -40.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: Modifiers::NONE,
        });
        window.run();
    }
    unreachable!("{name} ne se voit pas");
}

/// Remonte en haut du tiroir, où est la façade.
pub(crate) fn to_top(window: &mut Window) {
    let drawer = area(window, DRAWER);
    window.event(Event::PointerMoved(drawer.center()));
    window.event(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, 4000.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    });
    settle(window);
}

/// Coche ce port dans la liste.
pub(crate) fn check(window: &mut Window, name: &str) {
    bring(window, name);
    let place = row(window, name).left_center() + vec2(8.0, 0.0);
    press_at(window, place);
}

fn back(window: &Window) -> Document {
    window.state().session().document().clone()
}

/// Le schéma, avec cet agrégat de SW-Core.
pub(crate) fn bundle(window: &mut Window, name: &str, members: &[&str], vlans: Option<PortVlans>) {
    let own = device(window, "SW-Core");
    let ports = members.iter().map(|name| port(window, name).id).collect();
    let mut one = Aggregate::new(ObjectId::new("po"), own.id, name, ports);
    one.vlans = vlans;
    let document = back(window).with_aggregates(vec![one]).unwrap();
    *window.state_mut().session_mut() = Session::new(document);
    settle(window);
}

fn owner(window: &Window) -> Option<PortVlans> {
    back(window).aggregates()[0].vlans.clone()
}

fn declared(window: &Window, number: u16) -> Option<(String, bool)> {
    let document = back(window);
    let mut all = document.vlans().iter();
    let own = all.find(|vlan| vlan.number.number() == number)?;
    Some((own.name.clone(), own.color.is_some()))
}

fn shown(window: &Window, text: &str) -> bool {
    window.query_all_by_label_contains(text).next().is_some()
}

/// La façade, la liste et son compte ; un port libre et un port relié s'y distinguent.
#[test]
fn l_onglet_montre_les_ports_leur_lien_leur_etat_et_leurs_vlan() {
    let mut window = wide();
    ports(&mut window, "SW-Core");
    assert!(shown(&window, "23 libres · 5 trunks"));
    assert_eq!(options(&window, "1/2").len(), 2, "une case et une ligne");
    let (cell, line) = (cell(&window, "1/2"), row(&window, "1/2"));
    assert_eq!((cell.height(), line.height()), (22.0, 47.0), "relié : deux rangs");
    assert_eq!(row(&window, "1/6").height(), 29.0, "libre : un seul");
    let said: Vec<String> = window
        .query_all_by_role(Role::ListBoxOption)
        .filter_map(|node| node.accesskit_node().label())
        .collect();
    let of = |name: &str| said.iter().find(|text| text.starts_with(name)).unwrap();
    for part in ["FW-2", "trunk", "10,20,30,40,99"] {
        assert!(
            of("Port 1/2,").to_lowercase().contains(&part.to_lowercase()),
            "{}",
            of("Port 1/2,")
        );
    }
    assert!(of("Port 1/6,").contains("libre"));
    let drawn = super::port_addresses::drawn(&window);
    for text in ["10,20,30,40,99", "FW-1", "x1", "Trunk", "Libre"] {
        assert!(drawn.iter().any(|own| own == text), "{text}");
    }
    // La même largeur que les autres onglets.
    assert_eq!(area(&window, DRAWER).width(), 360.0);
    tab(&mut window, "Général");
    settle(&mut window);
    assert_eq!(area(&window, DRAWER).width(), 360.0);
}

/// Un clic sur l'autre bout y va, et le tiroir suit.
#[test]
fn le_lien_mene_a_l_autre_equipement() {
    let mut window = wide();
    ports(&mut window, "SW-Core");
    let link = window.query_all_by_role(Role::Link).next().unwrap().rect();
    press_at(&mut window, link.center());
    assert_eq!(names_chosen(&window), ["FW-1"]);
    assert!(window.query_by_label("Propriétés de FW-1").is_some());
}

/// Tout ce qui se change d'un port, et un seul pas chaque fois.
#[test]
fn un_port_se_regle_et_chaque_geste_s_annule_d_un_coup() {
    let mut window = wide();
    ports(&mut window, "SW-Core");
    unfold(&mut window, "1/6");
    type Read = fn(&Window) -> String;
    let steps: [(&str, &str, Read); 5] = [
        ("Description", "Vers la baie B, prise 12", |window| {
            let own = device(window, "SW-Core").interfaces[5].details.clone();
            own.map(|own| own.description.clone()).unwrap_or_default()
        }),
        ("Nom du port", "1/99", |window| {
            let own = device(window, "SW-Core");
            own.interfaces[5].name.clone()
        }),
        ("Débit (Mbit/s)", "2500", |window| {
            let own = device(window, "SW-Core").interfaces[5].speed;
            own.map(|speed| speed.mbits().to_string()).unwrap_or_default()
        }),
        (UNTAGGED, "10", |window| vlans(window, "1/6").1),
        (TAGGED, "20,30-31", |window| vlans(window, "1/6").2),
    ];
    for (name, text, read) in steps {
        let start = back(&window);
        enter(&mut window, name);
        retype(&mut window, text);
        key(&mut window, Key::Enter);
        settle(&mut window);
        assert_eq!(read(&window), text, "{name}");
        assert_eq!(value(&window, name), text);
        undo(&mut window);
        assert_eq!(back(&window), start, "{name}");
        assert!(!window.state().session().can_undo(), "{name}");
    }
    for (name, mode) in [
        ("Accès", Some(PortMode::Access)),
        ("Trunk", Some(PortMode::Trunk)),
        ("Hybride", Some(PortMode::Hybrid)),
        ("Aucun", None),
    ] {
        let place = window.get_by_role_and_label(Role::RadioButton, name).rect();
        press_at(&mut window, place.center());
        assert_eq!(vlans(&window, "1/6").0, mode, "{name}");
    }
    press(&mut window, "Désactiver");
    assert!(port(&window, "1/6").disabled && shown(&window, "désactivé"));
    press(&mut window, "Activer");
    assert!(!port(&window, "1/6").disabled);
}

/// Écrire un VLAN sur un port sans réglage le passe en accès, et des VLAN tagués en trunk : c'est dit.
#[test]
fn des_vlan_tagues_passent_le_port_en_trunk_et_c_est_dit() {
    let mut window = wide();
    ports(&mut window, "SW-Core");
    unfold(&mut window, "1/6");
    enter(&mut window, UNTAGGED);
    retype(&mut window, "10");
    key(&mut window, Key::Tab);
    settle(&mut window);
    assert_eq!(
        vlans(&window, "1/6"),
        (Some(PortMode::Access), "10".into(), String::new())
    );
    assert!(message(&window).contains("passe en accès"));
    // Le port n'a plus qu'un VLAN : à côté vient celui du téléphone.
    assert_eq!(focused(&window).as_deref(), Some("VLAN voix"));
    assert!(!has_field(&window, TAGGED));
    undo(&mut window);
    enter(&mut window, TAGGED);
    retype(&mut window, "20");
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert_eq!(
        vlans(&window, "1/6"),
        (Some(PortMode::Trunk), String::new(), "20".into())
    );
    assert!(
        message(&window).contains("passe en trunk"),
        "{}",
        message(&window)
    );
}

/// Ce qui ne peut pas s'écrire est refusé dans son champ, et dit pourquoi ; ce qui est douteux passe.
#[test]
fn un_numero_impossible_reste_dans_son_champ_un_doute_passe() {
    let mut window = wide();
    ports(&mut window, "SW-Core");
    unfold(&mut window, "1/6");
    let start = back(&window);
    for (name, text) in [(UNTAGGED, "5000"), (TAGGED, "10,abc"), ("Débit (Mbit/s)", "vite")] {
        enter(&mut window, name);
        retype(&mut window, text);
        key(&mut window, Key::Enter);
        settle(&mut window);
        assert_eq!(
            (value(&window, name).as_str(), back(&window) == start),
            (text, true),
            "{name}"
        );
        assert!(!said(&window, name).is_empty(), "{name}");
        key(&mut window, Key::Escape);
        settle(&mut window);
        assert!(is_open(&window), "Échap rend d'abord l'ancienne valeur");
        assert_ne!(value(&window, name), text);
    }
    // Le nom d'un autre port : signalé, écrit quand même.
    enter(&mut window, "Nom du port");
    retype(&mut window, "1/7");
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert_eq!(device(&window, "SW-Core").interfaces[5].name, "1/7");
    assert!(shown(&window, "Un autre port a déjà ce nom."));
    // Vide, Entrée le refuse ; en partant, l'ancien nom revient, sans rien dire.
    enter(&mut window, "Nom du port");
    retype(&mut window, " ");
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert!(!said(&window, "Nom du port").is_empty());
    key(&mut window, Key::Tab);
    settle(&mut window);
    assert_eq!(value(&window, "Nom du port"), "1/7");
}

/// Un port ajouté est libre, déplié, et l'on tape aussitôt son nom. Retiré, il s'en va d'un coup, et revient de même.
#[test]
fn un_port_s_ajoute_et_se_retire_s_il_est_libre() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut window = sized(size, Sample::Siege);
        let start = back(&window);
        ports(&mut window, "SW-Core");
        press(&mut window, ADD);
        assert_eq!(device(&window, "SW-Core").interfaces.len(), 29);
        assert_eq!(focused(&window).as_deref(), Some("Nom du port"), "{size:?}");
        assert_eq!(value(&window, "Nom du port"), "1/29");
        assert!(message(&window).contains("Port 1/29 ajouté."));
        let field = window
            .get_by_role_and_label(Role::TextInput, "Nom du port")
            .rect();
        assert!(area(&window, DRAWER).contains_rect(field), "{size:?} {field:?}");
        letters(&mut window, "uplink");
        key(&mut window, Key::Enter);
        settle(&mut window);
        assert_eq!(port(&window, "uplink").name, "uplink");
        window.get_by_role_and_label(Role::Button, REMOVE).scroll_to_me();
        window.run();
        press(&mut window, REMOVE);
        assert_eq!(back(&window), start, "{size:?}");
        assert!(message(&window).contains("Port uplink retiré."));
        assert!(
            !focused(&window).unwrap_or_default().is_empty(),
            "le clavier va à la liste"
        );
        undo(&mut window);
        assert_eq!(port(&window, "uplink").name, "uplink");
        undo(&mut window);
        undo(&mut window);
        assert_eq!(back(&window), start);
    }
}

/// Un port relié, ou dans un agrégat, ne se retire pas : la raison se lit, et se dit avec le bouton.
#[test]
fn un_port_relie_ne_se_retire_pas_et_dit_pourquoi() {
    let mut window = wide();
    bundle(&mut window, "Po1", &["1/6", "1/7"], None);
    ports(&mut window, "SW-Core");
    for (name, why) in [
        ("1/2", "Relié à FW-2 : retirez d'abord le câble."),
        ("1/6", "Il est dans l'agrégat Po1 : il ne se retire pas."),
    ] {
        unfold(&mut window, name);
        let start = back(&window);
        // Sous une façade qui reste, les réglages d'un port relié dépassent parfois.
        window.get_by_role_and_label(Role::Button, REMOVE).scroll_to_me();
        window.run();
        settle(&mut window);
        let button = window.get_by_role_and_label(Role::Button, REMOVE);
        let node = button.accesskit_node();
        assert!(node.is_disabled(), "{name}");
        assert_eq!(node.data().description(), Some(why));
        assert!(shown(&window, why));
        let place = button.rect().center();
        press_at(&mut window, place);
        assert_eq!(back(&window), start);
        unfold(&mut window, name);
        assert!(!has_button(&window, REMOVE), "replié");
    }
}

/// Les VLAN d'un port d'agrégat s'écrivent sur l'agrégat, et la phrase le dit avant.
#[test]
fn les_vlan_d_un_port_d_agregat_vont_a_l_agregat() {
    let mut window = wide();
    bundle(&mut window, "Po1", &["1/6", "1/7"], None);
    ports(&mut window, "SW-Core");
    unfold(&mut window, "1/6");
    assert!(shown(&window, "Vaut pour tout l'agrégat Po1."));
    assert!(said(&window, TAGGED).contains("Vaut pour tout l'agrégat Po1."));
    enter(&mut window, TAGGED);
    retype(&mut window, "10,20");
    key(&mut window, Key::Enter);
    settle(&mut window);
    let own = owner(&window).unwrap();
    assert_eq!(
        (own.mode, own.tagged.unwrap().to_string()),
        (PortMode::Trunk, "10,20".into())
    );
    assert_eq!(port(&window, "1/6").vlans, None);
    undo(&mut window);
    assert_eq!(owner(&window), None);
    assert!(!window.state().session().can_undo());
    // Ensemble aussi.
    for name in ["1/6", "1/8"] {
        check(&mut window, name);
    }
    press(&mut window, "Accès VLAN…");
    let note = said(&window, "En accès, dans le VLAN");
    assert!(note.contains("Vaut pour tout l'agrégat Po1."), "{note}");
}

/// Un VLAN inconnu : une phrase, puis son nom et sa couleur, dans le même pas que le port.
#[test]
fn un_vlan_inconnu_se_declare_dans_le_pas_du_port() {
    let mut window = wide();
    let start = back(&window);
    ports(&mut window, "SW-Core");
    unfold(&mut window, "1/2");
    enter(&mut window, TAGGED);
    retype(&mut window, "10,42");
    key(&mut window, Key::Enter);
    settle(&mut window);
    // Écrit tel quel : l'avis n'empêche rien.
    assert_eq!(vlans(&window, "1/2").2, "10,42");
    assert!(shown(&window, "VLAN 42 : pas déclaré dans ce schéma."));
    press(&mut window, "Déclarer le VLAN 42…");
    assert_eq!(focused(&window).as_deref(), Some("Nom du VLAN 42"));
    letters(&mut window, "Invités");
    key(&mut window, Key::Tab);
    key(&mut window, Key::ArrowRight);
    let chosen = |window: &Window| {
        let all = window.query_all_by_role(Role::RadioButton);
        let own = all.filter(|node| node.accesskit_node().is_focused());
        own.filter_map(|node| node.accesskit_node().label())
            .collect::<Vec<_>>()
    };
    assert_eq!(chosen(&window).len(), 1, "une couleur a le clavier");
    press(&mut window, "Déclarer");
    assert_eq!(declared(&window, 42), Some(("Invités".to_owned(), true)));
    assert!(!shown(&window, "pas déclaré") && !shown(&window, "Nom du VLAN 42"));
    assert!(message(&window).contains("VLAN 42 déclaré."));
    undo(&mut window);
    assert_eq!(back(&window), start, "le port et le VLAN, d'un seul coup");
    assert!(!window.state().session().can_undo());
}

/// Plus tard, la déclaration est un pas à elle : elle n'emporte pas ce qui s'est fait entre-temps.
#[test]
fn une_declaration_plus_tard_a_son_propre_pas() {
    let mut window = wide();
    ports(&mut window, "SW-Core");
    unfold(&mut window, "1/2");
    enter(&mut window, TAGGED);
    retype(&mut window, "10,42");
    key(&mut window, Key::Enter);
    settle(&mut window);
    press(&mut window, "Désactiver");
    let between = back(&window);
    press(&mut window, "Déclarer le VLAN 42…");
    letters(&mut window, "Invités");
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert!(declared(&window, 42).is_some());
    undo(&mut window);
    assert_eq!(back(&window), between);
}

/// Le nom d'un VLAN en cours de frappe se garde comme le reste ; Échap et « Annuler » l'abandonnent d'abord.
#[test]
fn le_nom_d_un_vlan_se_garde_ou_s_abandonne() {
    let start = || {
        let mut window = wide();
        ports(&mut window, "SW-Core");
        unfold(&mut window, "1/2");
        enter(&mut window, TAGGED);
        retype(&mut window, "10,42");
        key(&mut window, Key::Enter);
        settle(&mut window);
        press(&mut window, "Déclarer le VLAN 42…");
        letters(&mut window, "Invités");
        window
    };
    let leaves: [(&str, Act); 5] = [
        ("onglet", |window| tab(window, "Général")),
        ("équipement", |window| click_on(window, "FW-1")),
        ("tiroir", |window| press(window, "Fermer les propriétés")),
        ("fermeture", ask_to_close),
        ("nouveau schéma", |window| {
            window.key_press_modifiers(Modifiers::COMMAND, Key::N);
            window.run();
            window.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Tab);
            window.run();
        }),
    ];
    for (name, leave) in leaves {
        let mut window = start();
        leave(&mut window);
        window.run();
        settle(&mut window);
        let own = declared(&window, 42).map(|(name, _)| name);
        assert_eq!(own.as_deref(), Some("Invités"), "{name}");
    }
    let mut window = start();
    key(&mut window, Key::Escape);
    settle(&mut window);
    assert!(is_open(&window) && !shown(&window, "Nom du VLAN 42"));
    assert_eq!(
        (declared(&window, 42), vlans(&window, "1/2").2),
        (None, "10,42".into())
    );
    let mut window = start();
    // « Annuler » de la barre : d'abord la saisie, puis le port.
    for left in ["10,42", "10,20,30,40,99"] {
        press(&mut window, "Annuler");
        assert_eq!(
            (declared(&window, 42), vlans(&window, "1/2").2),
            (None, left.into())
        );
    }
    // Vide, aller ailleurs n'écrit rien.
    let mut window = start();
    retype(&mut window, "");
    tab(&mut window, "Général");
    settle(&mut window);
    assert_eq!(declared(&window, 42), None);
}

/// Un champ en cours se garde quand on enregistre, change d'onglet, d'équipement ou ferme ; jamais sur un autre port.
#[test]
fn une_saisie_se_garde_la_ou_elle_a_commence() {
    let leaves: [(&str, Act); 6] = [
        ("onglet", |window| tab(window, "Réseau")),
        ("équipement", |window| click_on(window, "FW-1")),
        ("tiroir", |window| press(window, "Fermer les propriétés")),
        ("fermeture", ask_to_close),
        ("port", |window| unfold(window, "1/2")),
        ("mode", |window| {
            let place = window.get_by_role_and_label(Role::RadioButton, "Hybride").rect();
            press_at(window, place.center());
        }),
    ];
    for (name, leave) in leaves {
        let mut window = wide();
        ports(&mut window, "SW-Core");
        unfold(&mut window, "1/6");
        enter(&mut window, UNTAGGED);
        letters(&mut window, "20");
        leave(&mut window);
        window.run();
        settle(&mut window);
        assert_eq!(vlans(&window, "1/6").1, "20", "{name}");
        assert_eq!(vlans(&window, "1/2").1, "", "{name}");
    }
    // « Annuler » d'abord pour la saisie.
    let mut window = wide();
    ports(&mut window, "SW-Core");
    unfold(&mut window, "1/6");
    press(&mut window, "Désactiver");
    enter(&mut window, UNTAGGED);
    letters(&mut window, "20");
    press(&mut window, "Annuler");
    assert_eq!(
        (port(&window, "1/6").disabled, vlans(&window, "1/6").0),
        (true, None)
    );
    press(&mut window, "Annuler");
    assert!(!port(&window, "1/6").disabled);
}

/// Plusieurs ports d'un coup : un seul pas, et un VLAN inconnu se déclare là.
#[test]
fn les_ports_choisis_se_reglent_ensemble() {
    let mut window = wide();
    let start = back(&window);
    ports(&mut window, "SW-Core");
    check(&mut window, "1/6");
    // Ctrl+clic sur la façade choisit aussi.
    to_top(&mut window);
    let place = cell(&window, "1/7").center();
    pick_at(&mut window, place);
    assert!(shown(&window, "2 ports choisis"));
    press(&mut window, "Accès VLAN…");
    assert_eq!(focused(&window).as_deref(), Some("En accès, dans le VLAN"));
    letters(&mut window, "42");
    key(&mut window, Key::Enter);
    settle(&mut window);
    for name in ["1/6", "1/7"] {
        assert_eq!(
            vlans(&window, name),
            (Some(PortMode::Access), "42".into(), String::new())
        );
    }
    assert!(
        window
            .query_by_role_and_label(Role::TextInput, "En accès, dans le VLAN")
            .is_none()
    );
    press(&mut window, "Déclarer le VLAN 42…");
    letters(&mut window, "Invités");
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert!(declared(&window, 42).is_some() && !has_button(&window, "Déclarer le VLAN 42…"));
    undo(&mut window);
    assert_eq!(back(&window), start, "les deux ports et le VLAN");
    press(&mut window, "Trunk…");
    letters(&mut window, "10,20");
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert_eq!(
        vlans(&window, "1/7"),
        (Some(PortMode::Trunk), String::new(), "10,20".into())
    );
    press(&mut window, "Désactiver");
    assert!(port(&window, "1/6").disabled && port(&window, "1/7").disabled);
    press(&mut window, "Activer");
    assert!(!port(&window, "1/6").disabled);
    press(&mut window, "Ne plus choisir ces ports");
    assert!(!shown(&window, "ports choisis"));
}

const ACCESS: &str = "En accès, dans le VLAN";
const TRUNK: &str = "En trunk, avec les VLAN";
const CROSS: &str = "Ne plus choisir ces ports";

/// 1/6 et 1/7 cochés, et ce texte tapé dans le champ qu'ouvre ce bouton.
fn typed_for_two(button: &str, text: &str) -> Window {
    let mut window = wide();
    ports(&mut window, "SW-Core");
    for name in ["1/6", "1/7"] {
        check(&mut window, name);
    }
    press(&mut window, button);
    letters(&mut window, text);
    settle(&mut window);
    window
}

pub(crate) fn has_field(window: &Window, name: &str) -> bool {
    window.query_by_role_and_label(Role::TextInput, name).is_some()
}

/// Les VLAN non tagués de ces trois ports.
fn untagged(window: &Window) -> [String; 3] {
    ["1/6", "1/7", "1/8"].map(|name| vlans(window, name).1)
}

/// Corriger le choix garde la saisie sans rien écrire : elle vaut pour les ports cochés quand on valide.
#[test]
fn changer_le_choix_garde_la_saisie_sans_rien_ecrire() {
    let changes: [(&str, [&str; 3]); 2] = [("1/7", ["10", "", ""]), ("1/8", ["10", "10", "10"])];
    for (name, written) in changes {
        for by_key in [true, false] {
            let mut window = typed_for_two("Accès VLAN…", "10");
            let start = back(&window);
            check(&mut window, name);
            assert_eq!(back(&window), start, "{name}");
            assert_eq!(value(&window, ACCESS), "10", "{name}");
            if by_key {
                enter(&mut window, ACCESS);
                key(&mut window, Key::Enter);
                settle(&mut window);
            } else {
                press(&mut window, "Régler");
            }
            assert_eq!(untagged(&window), written, "{name}");
            assert!(!has_field(&window, ACCESS), "{name}");
            undo(&mut window);
            assert_eq!(back(&window), start, "{name}");
            assert!(!window.state().session().can_undo(), "un seul pas");
        }
    }
    // Un texte refusé reste aussi, et vaut encore une fois corrigé.
    let mut window = typed_for_two("Accès VLAN…", "abc");
    press(&mut window, "Régler");
    assert!(shown(&window, "« abc » n'est pas un numéro de VLAN."));
    assert_eq!(focused(&window).as_deref(), Some(ACCESS));
    check(&mut window, "1/7");
    assert_eq!(value(&window, ACCESS), "abc");
    enter(&mut window, ACCESS);
    retype(&mut window, "20");
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert_eq!(untagged(&window), ["20", "", ""]);
}

/// La croix, « Trunk… », « Annuler » et Échap abandonnent la saisie des ports choisis.
#[test]
fn renoncer_au_reglage_de_plusieurs_ports_n_ecrit_rien() {
    let mut window = typed_for_two("Accès VLAN…", "10");
    let start = back(&window);
    press(&mut window, CROSS);
    assert_eq!(back(&window), start, "la croix");
    check(&mut window, "1/8");
    press(&mut window, "Accès VLAN…");
    assert_eq!(value(&window, ACCESS), "", "abandonnée pour de bon");

    let mut window = typed_for_two("Accès VLAN…", "10");
    press(&mut window, "Trunk…");
    assert_eq!(back(&window), start, "« Trunk… »");
    assert!(has_field(&window, TRUNK) && !has_field(&window, ACCESS));
    assert_eq!(focused(&window).as_deref(), Some(TRUNK));
    assert_eq!(value(&window, TRUNK), "");

    let mut window = typed_for_two("Accès VLAN…", "10");
    press(&mut window, "Annuler");
    assert_eq!(back(&window), start, "« Annuler »");
    assert_eq!(value(&window, ACCESS), "");

    let mut window = typed_for_two("Accès VLAN…", "10");
    for left in [true, false] {
        key(&mut window, Key::Escape);
        settle(&mut window);
        assert_eq!(has_field(&window, ACCESS), left);
    }
    assert!(is_open(&window) && back(&window) == start);
}

/// Aller ailleurs n'écrit pas non plus : rien ne dit que le choix des ports est fini.
#[test]
fn le_champ_de_plusieurs_ports_n_ecrit_pas_en_partant() {
    let leaves: [(&str, Act); 7] = [
        ("tabulation", |window| key(window, Key::Tab)),
        ("onglet", |window| tab(window, "Général")),
        ("équipement", |window| click_on(window, "FW-1")),
        ("tiroir", |window| press(window, "Fermer les propriétés")),
        ("fermeture", ask_to_close),
        ("autre port", |window| unfold(window, "1/8")),
        ("tout décocher", |window| {
            for name in ["1/6", "1/7"] {
                check(window, name);
            }
        }),
    ];
    for (name, leave) in leaves {
        let mut window = typed_for_two("Accès VLAN…", "10");
        let start = back(&window);
        leave(&mut window);
        window.run();
        settle(&mut window);
        assert_eq!(back(&window), start, "{name}");
    }
    // Un autre réglage des mêmes ports ne l'emporte pas.
    let mut window = typed_for_two("Accès VLAN…", "10");
    press(&mut window, "Désactiver");
    assert!(port(&window, "1/6").disabled && port(&window, "1/7").disabled);
    assert_eq!(untagged(&window), ["", "", ""]);
    assert_eq!(value(&window, ACCESS), "10");
}

/// Abandonné sans l'avoir voulu, le réglage de plusieurs ports se dit. Jamais quand on y renonce soi-même, ni à la fermeture.
#[test]
fn un_reglage_perdu_sans_le_vouloir_se_dit() {
    let lost = "Le réglage de 2 ports n'a pas été appliqué";
    let other_tab: Act = |window| {
        window.key_press_modifiers(Modifiers::COMMAND, Key::N);
        window.run();
    };
    let freeze: Act = |window| window.state_mut().session_mut().freeze(true);
    let twice: Act = |window| {
        for _ in 0..2 {
            key(window, Key::Escape);
            settle(window);
        }
    };
    let cases: [(&str, Act, bool); 9] = [
        ("équipement", |window| click_on(window, "FW-1"), true),
        ("schéma", other_tab, true),
        ("lecture seule", freeze, true),
        ("croix", |window| press(window, CROSS), false),
        ("Échap", twice, false),
        ("Trunk", |window| press(window, "Trunk…"), false),
        ("Annuler", |window| press(window, "Annuler"), false),
        ("fermeture", ask_to_close, false),
        ("valider", |window| press(window, "Régler"), false),
    ];
    for (name, act, is_said) in cases {
        // Le clavier dans le champ, puis ailleurs : la saisie attend alors sous les ports.
        for is_waiting in [false, true] {
            let mut window = typed_for_two("Accès VLAN…", "10");
            if is_waiting {
                if name == "Échap" {
                    continue;
                }
                for _ in 0..2 {
                    check(&mut window, "1/8");
                }
            }
            act(&mut window);
            window.run();
            settle(&mut window);
            let said = message(&window);
            assert_eq!(said.contains(lost), is_said, "{name} {is_waiting} : {said}");
            assert_eq!(has_button(&window, "Copier"), is_said, "{name} {is_waiting}");
            let why = said.contains("appliqué : lecture seule.");
            assert_eq!(why, name == "lecture seule", "{said}");
        }
    }
    // Rien de tapé : rien de perdu.
    let mut window = typed_for_two("Accès VLAN…", " ");
    click_on(&mut window, "FW-1");
    settle(&mut window);
    assert!(!message(&window).contains("appliqué"));
}

/// Un champ blanc n'efface pas les VLAN de tous les ports choisis.
#[test]
fn un_champ_blanc_ne_change_aucun_port() {
    for (button, name, apply) in [("Accès VLAN…", ACCESS, "Régler"), ("Trunk…", TRUNK, "Appliquer")] {
        for text in ["", " ", "   "] {
            let mut window = wide();
            ports(&mut window, "SW-Core");
            check(&mut window, "1/2");
            let start = back(&window);
            press(&mut window, button);
            if !text.is_empty() {
                letters(&mut window, text);
            }
            key(&mut window, Key::Enter);
            settle(&mut window);
            assert_eq!(back(&window), start, "{name} {text:?}");
            assert!(has_field(&window, name), "{name} {text:?}");
            press(&mut window, apply);
            assert_eq!(back(&window), start, "{name} {text:?}");
        }
    }
}

/// Un trunk garde le VLAN non tagué qu'avait le port : le message le dit.
#[test]
fn un_trunk_garde_le_vlan_non_tague_et_le_dit() {
    let mut window = typed_for_two("Accès VLAN…", "10");
    key(&mut window, Key::Enter);
    settle(&mut window);
    press(&mut window, "Trunk…");
    letters(&mut window, "10,20");
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert_eq!(
        vlans(&window, "1/6"),
        (Some(PortMode::Trunk), "10".into(), "10,20".into())
    );
    assert!(
        message(&window).contains("Le VLAN 10 reste non tagué."),
        "{}",
        message(&window)
    );
    let drawn = super::port_addresses::drawn(&window);
    assert!(drawn.iter().any(|text| text == "Le VLAN 10 reste non tagué."));
}

/// Un port déplié dit toujours ce qui n'est pas déclaré, même quand d'autres ports viennent d'être réglés ensemble.
#[test]
fn l_avis_du_port_deplie_survit_a_un_reglage_a_plusieurs() {
    let mut window = wide();
    ports(&mut window, "SW-Core");
    unfold(&mut window, "1/6");
    enter(&mut window, UNTAGGED);
    letters(&mut window, "42");
    key(&mut window, Key::Enter);
    settle(&mut window);
    check(&mut window, "1/8");
    for text in ["10", "43", "42"] {
        press(&mut window, "Accès VLAN…");
        letters(&mut window, text);
        key(&mut window, Key::Enter);
        settle(&mut window);
        assert!(shown(&window, "VLAN 42 : pas déclaré"), "{text}");
        assert_eq!(shown(&window, "VLAN 43 : pas déclaré"), text == "43");
    }
    // Chacun déclare le sien, sans fermer la déclaration de l'autre.
    press(&mut window, "Accès VLAN…");
    letters(&mut window, "43");
    key(&mut window, Key::Enter);
    settle(&mut window);
    for (number, name) in [(43, "Bureaux"), (42, "Invités")] {
        press(&mut window, &format!("Déclarer le VLAN {number}…"));
        letters(&mut window, name);
        key(&mut window, Key::Enter);
        settle(&mut window);
        assert_eq!(
            declared(&window, number).map(|(name, _)| name).as_deref(),
            Some(name)
        );
    }
}

/// La croix rend le clavier à la liste, même si le filtre cache la ligne où il était.
#[test]
fn la_croix_garde_le_clavier_dans_la_liste_filtree() {
    let mut window = wide();
    ports(&mut window, "SW-Core");
    check(&mut window, "1/6");
    // La liste a défilé pour la bande, et le filtre avec elle.
    to_top(&mut window);
    enter(&mut window, FILTER);
    letters(&mut window, "fw");
    settle(&mut window);
    press(&mut window, CROSS);
    let own = focused(&window).unwrap_or_default();
    assert!(own.starts_with("Port 1/1,"), "{own}");
}

/// La bande arrive au-dessus de la liste : la case suivante reste pourtant sous le pointeur, même si rien ne défilait.
#[test]
fn choisir_un_port_ne_deplace_pas_la_liste() {
    for (size, name, port) in [
        ([1280.0, 800.0], "SW-Core", "1/6"),
        ([470.0, 540.0], "SW-Core", "1/2"),
        ([620.0, 540.0], "SW-Core", "1/12"),
        ([1280.0, 800.0], "FW-1", "port5"),
        ([3440.0, 1440.0], "SW-Core", "1/6"),
        ([3440.0, 1440.0], "PC-101", "Ethernet"),
    ] {
        let mut window = sized(size, Sample::Siege);
        ports(&mut window, name);
        bring(&mut window, port);
        // La barre de défilement peut venir, à droite.
        let before = row(&window, port).min;
        for text in ["1 port choisi", "", "1 port choisi"] {
            check(&mut window, port);
            assert_eq!(
                shown(&window, "1 port choisi"),
                !text.is_empty(),
                "{size:?} {name}"
            );
            let mut wanted = before;
            if name == "PC-101" && !text.is_empty() {
                // La première ligne, sous une façade qui reste : elle descend juste ce qu'il faut pour ne pas être sous la bande.
                let band = window.get_by_role_and_label(Role::Button, "Trunk…").rect();
                wanted.y = row(&window, port).top();
                assert!(
                    (0.0..16.0).contains(&(wanted.y - band.bottom())),
                    "{band:?} {wanted}"
                );
            }
            assert_eq!(row(&window, port).min, wanted, "{size:?} {name}");
        }
    }
}

/// Loin dans la liste, la bande reste sous les yeux, et son champ aussi.
#[test]
fn la_bande_des_ports_choisis_reste_sous_les_yeux() {
    for size in [[470.0, 540.0], [620.0, 540.0], [1280.0, 800.0]] {
        let mut window = sized(size, Sample::Siege);
        ports(&mut window, "SW-Core");
        check(&mut window, "1/28");
        let drawer = area(&window, DRAWER);
        let button = |window: &Window, name: &str| {
            let all = window.query_all_by_role(Role::Button);
            let mut own = all.filter(|node| node.accesskit_node().label().as_deref() == Some(name));
            own.next().unwrap().rect()
        };
        assert!(drawer.contains_rect(button(&window, "Trunk…")), "{size:?}");
        press(&mut window, "Trunk…");
        let name = "En trunk, avec les VLAN";
        let field = window.get_by_role_and_label(Role::TextInput, name).rect();
        assert!(
            drawer.contains_rect(field) && field.height() > 27.0,
            "{size:?} {field:?}"
        );
        letters(&mut window, "42");
        key(&mut window, Key::Enter);
        settle(&mut window);
        press(&mut window, "Déclarer le VLAN 42…");
        let name = "Nom du VLAN 42";
        let field = window.get_by_role_and_label(Role::TextInput, name).rect();
        assert!(
            drawer.contains_rect(field) && field.height() > 27.0,
            "{size:?} {field:?}"
        );
        key(&mut window, Key::Escape);
        // Les flèches ne mènent jamais à une ligne cachée dessous.
        window
            .get_by_role_and_label(Role::TextInput, FILTER)
            .scroll_to_me();
        window.run();
        enter(&mut window, FILTER);
        key(&mut window, Key::ArrowDown);
        settle(&mut window);
        key(&mut window, Key::End);
        settle(&mut window);
        for _ in 0..12 {
            key(&mut window, Key::ArrowUp);
            settle(&mut window);
        }
        let under = button(&window, "Trunk…").bottom();
        let row = row(&window, "1/16");
        assert!(
            row.top() >= under && drawer.contains_rect(row),
            "{size:?} {row:?} {under}"
        );
    }
}

/// Un port choisi sous un filtre reste choisi, et la bande le dit.
#[test]
fn le_filtre_garde_les_ports_choisis_et_le_dit() {
    let mut window = wide();
    ports(&mut window, "SW-Core");
    check(&mut window, "1/6");
    // La liste a défilé pour la bande, et le filtre avec elle.
    to_top(&mut window);
    enter(&mut window, FILTER);
    letters(&mut window, "fw");
    settle(&mut window);
    assert!(shown(&window, "1 port choisi, 1 hors du filtre"));
    to_top(&mut window);
    let rows = || ["1/1", "1/2", "1/3", "1/6"].map(|name| options(&window, name).len());
    assert_eq!(rows(), [2, 2, 1, 1], "la façade, elle, montre tout");
    let all = window
        .get_by_role_and_label(Role::CheckBox, "Tous les ports")
        .rect();
    press_at(&mut window, all.center());
    assert!(shown(&window, "3 ports choisis, dont 2 reliés, 1 hors du filtre"));
    enter(&mut window, FILTER);
    letters(&mut window, "zzz");
    assert!(shown(&window, "Aucun port ne correspond."));
    // Échap vide le filtre, puis ferme le tiroir.
    key(&mut window, Key::Escape);
    settle(&mut window);
    assert_eq!((value(&window, FILTER), is_open(&window)), (String::new(), true));
    key(&mut window, Key::Escape);
    settle(&mut window);
    assert!(!is_open(&window));
}

/// Combien de fois plus de temps prend une image dans l'onglet Ports que dans « Général », puis une lettre dans le filtre. Des rapports, et
/// non des durées : le plan, lui, est le même des deux côtés, et une machine chargée ralentit les deux pareil.
fn slower(window: &mut Window) -> (f64, f64) {
    let taken = |window: &mut Window, count: u32, act: &dyn Fn(&mut Window)| {
        let start = Instant::now();
        act(window);
        start.elapsed().as_secs_f64() / f64::from(count)
    };
    let images = |window: &mut Window| (0..10).for_each(|_| window.step());
    let [mut general, mut image, mut letter] = [f64::INFINITY; 3];
    // La plus courte de plusieurs, à tour de rôle : un arrêt de la machine ne compte pas.
    for _ in 0..6 {
        tab(window, "Général");
        settle(window);
        general = general.min(taken(window, 10, &images));
        tab(window, "Ports");
        enter(window, FILTER);
        settle(window);
        image = image.min(taken(window, 10, &images));
        letter = letter.min(taken(window, 4, &|window| letters(window, "1/40")));
        key(window, Key::Escape);
        settle(window);
    }
    eprintln!("général {general:.6} s, ports {image:.6} s, lettre {letter:.6} s");
    (image / general, letter / general)
}

/// 4 096 ports, le plus que le modèle accepte : seules les lignes que l'on voit se dessinent, et une image reste courte.
#[test]
fn une_liste_de_4096_ports_reste_fluide() {
    let mut window = wide();
    large(&mut window, MAX_INTERFACES);
    let drawn = window.query_all_by_role(Role::ListBoxOption).count();
    assert!(drawn < 40, "{drawn}");
    let add = window.get_by_role_and_label(Role::Button, ADD);
    assert!(add.accesskit_node().is_disabled());
    let (image, letter) = slower(&mut window);
    assert!(image < 4.0 && letter < 10.0, "{image} {letter}");
    key(&mut window, Key::ArrowDown);
    settle(&mut window);
    key(&mut window, Key::End);
    settle(&mut window);
    assert!(
        focused(&window).unwrap().starts_with("Port 1/4095,"),
        "{:?}",
        focused(&window)
    );
    let last = row(&window, "1/4095");
    assert!(area(&window, DRAWER).contains_rect(last), "{last:?}");
}

/// 4 096 ports reliés à des équipements aux longs noms : les hauteurs se savent sans tout composer, et la dernière ligne se trouve.
#[test]
fn une_liste_de_4096_ports_relies_reste_fluide() {
    let mut window = wide();
    wired(&mut window, MAX_INTERFACES, |rank| match rank % 4 {
        0 => format!("IMPRIMANTE-COULEUR-COMPTABILITE-ETAGE-2-AILE-NORD-{rank}"),
        _ => format!("PC-{rank}"),
    });
    let (image, letter) = slower(&mut window);
    assert!(image < 2.0 && letter < 3.0, "{image} {letter}");
    key(&mut window, Key::ArrowDown);
    settle(&mut window);
    key(&mut window, Key::End);
    settle(&mut window);
    assert!(focused(&window).unwrap().starts_with("Port 1/4095,"));
    let last = row(&window, "1/4095");
    assert!(area(&window, DRAWER).contains_rect(last), "{last:?}");
}

/// SW-Core seul avec ses voisins : un câble par port, et le nom de chaque voisin.
fn wired(window: &mut Window, count: usize, names: impl Fn(usize) -> String) {
    let mut core = device(window, "SW-Core");
    let id = |start: &str, rank: usize| ObjectId::new(format!("{start}{rank}"));
    let port = |rank| {
        let mut port = Interface::new(id("p", rank), format!("1/{rank}"));
        let list = [
            "10",
            "10,20,30,40,50-58,99,120",
            "",
            "1,3,5,7,9,11,13,15,17,19,21,23,25,27,29",
        ];
        port.vlans = Some(PortVlans {
            mode: if rank % 4 == 2 {
                PortMode::Access
            } else {
                PortMode::Trunk
            },
            untagged: VlanId::new(10),
            tagged: VlanList::parse(list[rank % 4]),
            voice: VlanId::new(30).filter(|_| rank % 8 == 2),
        });
        port
    };
    core.interfaces = (0..count).map(port).collect();
    let end = |device: ObjectId, port: ObjectId| End {
        device,
        interface: Some(port),
    };
    let links = (0..count).map(|rank| {
        let ends = (
            end(core.id.clone(), id("p", rank)),
            end(id("o", rank), id("e", rank)),
        );
        Link::new(id("l", rank), ends.0, ends.1, Medium::default())
    });
    let links = links.collect();
    let others = (0..count).map(|rank| {
        let mut other = core.clone();
        (other.id, other.name) = (id("o", rank), names(rank));
        other.interfaces = vec![Interface::new(id("e", rank), "TenGigabitEthernet1/0/12")];
        other
    });
    let devices = std::iter::once(core.clone()).chain(others).collect();
    let document = Document::new("Reliés", devices, links).unwrap();
    let document = document.with_vlans(back(window).vlans().to_vec()).unwrap();
    *window.state_mut().session_mut() = Session::new(document);
    settle(window);
    ports(window, "SW-Core");
}

/// Ce qui est écrit dans cette ligne, et où.
fn written_in(window: &Window, row: egui::Rect) -> Vec<(String, egui::Rect, bool)> {
    let shapes = window.output().shapes.iter();
    let texts = shapes.filter_map(|shape| match &shape.shape {
        egui::Shape::Text(text) => {
            let place = text.galley.rect.translate(text.pos.to_vec2());
            Some((text.galley.text().to_owned(), place, text.galley.elided))
        }
        _ => None,
    });
    texts
        .filter(|(_, place, _)| row.contains(place.center()))
        .collect()
}

/// Un nom d'en face s'écrit en entier, sur autant de rangs qu'il faut. La hauteur sue d'avance est celle que la ligne prend, aux longueurs où
/// un texte commence à se plier aussi.
#[test]
fn un_nom_d_en_face_ne_se_coupe_jamais() {
    for size in [[470.0, 1600.0], [1280.0, 1600.0]] {
        for start in [1, 10, 20, 30, 40, 60] {
            let mut window = sized(size, Sample::Siege);
            let name = |rank: usize| {
                let word = "Baie-Nord ".repeat(8);
                word.chars()
                    .take(start + rank)
                    .collect::<String>()
                    .trim_end()
                    .to_owned()
                    + "W"
            };
            wired(&mut window, 20, name);
            let drawer = area(&window, DRAWER);
            let mut seen = 0;
            for rank in 0..20 {
                let port = format!("1/{rank}");
                let Some(row) = options(&window, &port)
                    .into_iter()
                    .find(|row| row.width() > 200.0)
                else {
                    continue;
                };
                if row.bottom() > drawer.bottom() - 40.0 {
                    continue;
                }
                seen += 1;
                let texts = written_in(&window, row);
                let far = texts.iter().find(|(text, ..)| *text == name(rank));
                assert!(far.is_some_and(|(_, _, is_cut)| !is_cut), "{size:?} {texts:?}");
                let mode = if rank % 4 == 2 { "Accès" } else { "Trunk" };
                for word in ["TenGigabitEthernet1/0/12", mode] {
                    assert!(
                        texts.iter().any(|(text, ..)| text == word),
                        "{size:?} {port} {texts:?}"
                    );
                }
                let bottom = texts
                    .iter()
                    .map(|(_, place, _)| place.bottom())
                    .fold(0.0, f32::max);
                let under = row.bottom() - bottom;
                assert!((3.0..9.0).contains(&under), "{size:?} {port} {under} {texts:?}");
                let right = texts
                    .iter()
                    .map(|(_, place, _)| place.right())
                    .fold(0.0, f32::max);
                assert!(right <= row.right() - 15.0, "{size:?} {port} {texts:?}");
            }
            assert!(seen > 1, "{size:?} {seen}");
        }
    }
}

/// Tous, Reliés, Libres, avec le texte. Rien à montrer : une phrase, et de quoi relier.
#[test]
fn les_ports_montres_se_filtrent() {
    let mut window = sized([1280.0, 1600.0], Sample::Siege);
    ports(&mut window, "SW-Core");
    let show = |window: &mut Window, name: &str| {
        let place = window.get_by_role_and_label(Role::RadioButton, name).rect();
        press_at(window, place.center());
    };
    let rows = |window: &Window| {
        let list = window.get_by_role_and_label(Role::ListBox, "Ports");
        list.query_all_by_role(Role::ListBoxOption).count()
    };
    show(&mut window, "Reliés");
    assert_eq!(rows(&window), 5);
    enter(&mut window, FILTER);
    letters(&mut window, "fw");
    settle(&mut window);
    assert_eq!(rows(&window), 2);
    show(&mut window, "Libres");
    assert!(shown(&window, "Aucun port ne correspond."));
    enter(&mut window, FILTER);
    key(&mut window, Key::Escape);
    settle(&mut window);
    assert!(rows(&window) > 13 && options(&window, "1/6").len() == 2);
    assert_eq!(
        options(&window, "1/1").len(),
        1,
        "relié : sur la façade seulement"
    );

    give_ports(&mut window, &series("1/", 1..=13));
    show(&mut window, "Reliés");
    assert!(shown(&window, "Aucun port relié."));
    window.state_mut().session_mut().freeze(true);
    settle(&mut window);
    assert!(!has_button(&window, "Ajouter un câble"), "lecture seule");
    window.state_mut().session_mut().freeze(false);
    settle(&mut window);
    // À douze ports, le filtre s'en va, et ne cache plus rien.
    let last = Command::RemovePort {
        device: device(&window, "SW-Core").id,
        port: port(&window, "1/13").id,
    };
    window.state_mut().session_mut().play(&last).unwrap();
    settle(&mut window);
    assert!(shown(&window, "Port 1/12, libre") && options(&window, "1/12").len() == 2);
    undo(&mut window);
    show(&mut window, "Reliés");
    press(&mut window, "Ajouter un câble");
    let tool = window.get_by_role_and_label(Role::Button, "Connecter");
    assert_eq!(tool.accesskit_node().toggled(), Some(Toggled::True));
}

/// Sur la façade, un clic ouvre la ligne du port et l'amène sous les yeux ; Ctrl, Maj et Espace choisissent ; Entrée ouvre.
#[test]
fn la_facade_ouvre_d_un_clic_et_choisit_avec_une_touche() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut window = sized(size, Sample::Siege);
        ports(&mut window, "SW-Core");
        let at = |window: &mut Window, name: &str, keys: Modifiers| {
            to_top(window);
            let place = cell(window, name).center();
            click(window, place, keys);
            window.run();
            settle(window);
        };
        at(&mut window, "1/24", Modifiers::NONE);
        assert_eq!(value(&window, "Nom du port"), "1/24", "{size:?}");
        assert!(!shown(&window, "1 port choisi"), "{size:?}");
        let node = window.get_by(|node| node.is_focused()).rect();
        let (drawer, row) = (area(&window, DRAWER), row(&window, "1/24"));
        assert!(node == row && row.width() > 200.0, "{size:?} {node:?}");
        assert!(
            drawer.contains_rect(row) && row.height() == 29.0,
            "{size:?} {row:?}"
        );

        at(&mut window, "1/6", Modifiers::COMMAND);
        assert!(shown(&window, "1 port choisi"));
        at(&mut window, "1/10", Modifiers::SHIFT);
        assert!(shown(&window, "5 ports choisis"), "de 6 à 10");
        at(&mut window, "1/6", Modifiers::COMMAND);
        assert!(shown(&window, "4 ports choisis"));
        key(&mut window, Key::Space);
        assert!(shown(&window, "5 ports choisis"));
        assert_eq!(value(&window, "Nom du port"), "1/24", "{size:?}");
        key(&mut window, Key::Enter);
        settle(&mut window);
        assert_eq!(value(&window, "Nom du port"), "1/6", "{size:?}");
        assert!(shown(&window, "5 ports choisis"));
    }
}

/// Montre « Tous », « Reliés » ou « Libres ».
pub(crate) fn show(window: &mut Window, name: &str) {
    to_top(window);
    let place = window.get_by_role_and_label(Role::RadioButton, name).rect();
    press_at(window, place.center());
}

/// La case de ce port sur la façade, avec cette touche.
pub(crate) fn cell_with(window: &mut Window, name: &str, keys: Modifiers) {
    to_top(window);
    let place = cell(window, name).center();
    click(window, place, keys);
    window.run();
    settle(window);
}

/// Une liste de VLAN dont le début ne tient plus derrière « Désactivé » va à la ligne : elle ne couvre pas la flèche et ne sort pas du tiroir.
#[test]
fn une_liste_de_vlan_ne_sort_jamais_de_sa_ligne() {
    for size in [[470.0, 1600.0], [1280.0, 1600.0]] {
        for (untagged, tagged) in [(99, "1010,1020,1030"), (4094, "1000-2000,3000-4000")] {
            let names: Vec<String> = (0..24)
                .map(|rank| "GigabitEthernet1/0/3xyz"[..=rank % 23].into())
                .collect();
            let mut window = with_ports(size, &names[..23]);
            let mut own = device(&window, "SW-Core");
            for (rank, port) in own.interfaces.iter_mut().enumerate() {
                port.disabled = rank % 2 == 0;
                port.vlans = Some(PortVlans {
                    mode: [PortMode::Trunk, PortMode::Hybrid][rank / 2 % 2],
                    untagged: VlanId::new(untagged),
                    tagged: VlanList::parse(tagged),
                    voice: None,
                });
            }
            let document = Document::new("Trunks", vec![own], Vec::new()).unwrap();
            *window.state_mut().session_mut() = Session::new(document);
            settle(&mut window);
            ports(&mut window, "SW-Core");
            let mut seen = 0;
            for goal in [4, 11, 22] {
                bring(&mut window, &names[goal]);
                for name in &names[..23] {
                    let mut all = options(&window, name).into_iter();
                    let Some(row) = all.rfind(|row| row.width() > 200.0) else {
                        continue;
                    };
                    let texts = written_in(&window, row);
                    let list = texts.iter().find(|(text, ..)| text.starts_with("U "));
                    // Une ligne coupée au bord du tiroir ne se voit qu'en partie.
                    let Some((_, place, _)) =
                        list.filter(|_| row.bottom() < area(&window, DRAWER).bottom() - 2.0)
                    else {
                        continue;
                    };
                    seen += 1;
                    assert!(place.right() <= row.right() - 14.0, "{size:?} {row:?} {texts:?}");
                    let under = row.bottom() - place.bottom();
                    assert!((3.0..9.0).contains(&under), "{size:?} {under} {texts:?}");
                }
            }
            assert!(seen > 10, "{size:?} {seen}");
        }
    }
}

/// Un port que le filtre cache se montre tant qu'il est déplié. Replié, il s'en va : le clavier passe à la ligne voisine, sinon au filtre.
#[test]
fn replier_un_port_cache_rend_le_clavier_a_son_voisin() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        for (shows, text, port, next) in [
            ("Libres", "", "1/1", "Port 1/6,"),
            ("Libres", "", "1/3", "Port 1/6,"),
            ("Reliés", "", "1/28", "Port 1/5,"),
            ("Tous", "zzz", "1/4", FILTER),
        ] {
            let mut window = sized(size, Sample::Siege);
            ports(&mut window, "SW-Core");
            show(&mut window, shows);
            enter(&mut window, FILTER);
            letters(&mut window, text);
            settle(&mut window);
            cell_with(&mut window, port, Modifiers::NONE);
            let at = |window: &Window| focused(window).unwrap_or_default();
            assert!(
                at(&window).starts_with(&format!("Port {port},")),
                "{}",
                at(&window)
            );
            key(&mut window, Key::Enter);
            settle(&mut window);
            assert!(at(&window).starts_with(next), "{size:?} {port} : {}", at(&window));
            let place = window.get_by(|node| node.is_focused()).rect();
            assert!(
                area(&window, DRAWER).contains_rect(place) && place.height() > 20.0,
                "{size:?} {place:?}"
            );
            let mut left = options(&window, port).into_iter();
            assert!(left.all(|place| place.width() < 200.0), "sur la façade seulement");
        }
    }
}

/// « Tous les ports » et Maj ne prennent que ce que le filtre laisse passer, même si un port déplié se montre en plus. Ctrl prend le port
/// touché. La bande dit combien sont reliés.
#[test]
fn un_choix_de_plusieurs_ports_ne_prend_que_ceux_du_filtre() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut window = sized(size, Sample::Siege);
        ports(&mut window, "SW-Core");
        show(&mut window, "Libres");
        cell_with(&mut window, "1/1", Modifiers::NONE);
        let all = |window: &mut Window| {
            to_top(window);
            let place = window
                .get_by_role_and_label(Role::CheckBox, "Tous les ports")
                .rect();
            press_at(window, place.center());
            let node = window.get_by_role_and_label(Role::CheckBox, "Tous les ports");
            node.accesskit_node().toggled()
        };
        assert_eq!(all(&mut window), Some(Toggled::True), "{size:?}");
        assert!(
            shown(&window, "23 ports choisis") && !shown(&window, "dont"),
            "{size:?}"
        );
        press(&mut window, "Désactiver");
        let off = device(&window, "SW-Core").interfaces;
        assert!(!off[0].disabled, "1/1 est relié, et le filtre le cache");
        assert_eq!(off.iter().filter(|port| port.disabled).count(), 23);
        undo(&mut window);
        assert_eq!(all(&mut window), Some(Toggled::False), "{size:?}");
        assert!(!shown(&window, "ports choisis"), "{size:?}");

        cell_with(&mut window, "1/8", Modifiers::SHIFT);
        assert!(
            shown(&window, "3 ports choisis") && !shown(&window, "dont"),
            "de 1/1 à 1/8"
        );
        cell_with(&mut window, "1/2", Modifiers::COMMAND);
        assert!(shown(&window, "4 ports choisis, dont 1 relié, 1 hors du filtre"));
        let drawer = area(&window, DRAWER);
        bring(&mut window, "1/14");
        let band = written_in(&window, drawer);
        let band = band
            .iter()
            .find(|(text, ..)| text.contains("relié") && text.contains('4'));
        assert!(band.is_some_and(|(_, _, is_cut)| !is_cut), "{size:?} {band:?}");
    }
}

/// Un signe que nos polices n'ont pas se dessine en carré : la ligne lui garde sa place.
#[test]
fn un_signe_absent_des_polices_garde_sa_place() {
    for size in [[470.0, 1600.0], [1280.0, 1600.0]] {
        let mut window = sized(size, Sample::Siege);
        // Comme dans la vraie fenêtre : un carré, pas une panne.
        let tofu = egui::epaint::text::MissingGlyphPolicy::Tofu;
        window.ctx.set_missing_glyph_policy(tofu);
        wired(&mut window, 20, |rank| "\u{4ea4}".repeat(4 + 2 * rank));
        for rank in 0..20 {
            let mut all = options(&window, &format!("1/{rank}")).into_iter();
            let Some(row) = all.rfind(|row| row.width() > 200.0) else {
                continue;
            };
            if row.bottom() > area(&window, DRAWER).bottom() - 40.0 {
                continue;
            }
            let texts = written_in(&window, row);
            let mode = if rank % 4 == 2 { "Accès" } else { "Trunk" };
            assert!(
                texts.iter().any(|(text, ..)| text == mode),
                "{size:?} {rank} {texts:?}"
            );
            let bottom = texts
                .iter()
                .map(|(_, place, _)| place.bottom())
                .fold(0.0, f32::max);
            let under = row.bottom() - bottom;
            assert!((3.0..9.0).contains(&under), "{size:?} {rank} {under} {texts:?}");
        }
        let names: Vec<String> = (1..16).map(|count| "\u{4ea4}".repeat(count)).collect();
        give_ports(&mut window, &names);
        for name in &names {
            let mut all = options(&window, name).into_iter();
            let Some(row) = all.rfind(|row| row.width() > 200.0) else {
                continue;
            };
            let texts = written_in(&window, row);
            let place = |text: &str| {
                texts
                    .iter()
                    .find(|(own, ..)| own == text)
                    .map(|(_, place, _)| *place)
            };
            let (Some(own), Some(free)) = (place(name), place("Libre")) else {
                continue;
            };
            assert!(!own.shrink(1.0).intersects(free), "{size:?} {texts:?}");
        }
    }
}

/// Un port déplié ne fausse ni les flèches ni leur but : Bas depuis le filtre mène à la première ligne, Début et Fin amènent la leur sous les yeux.
#[test]
fn le_clavier_traverse_la_liste_par_dessus_un_port_deplie() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut window = sized(size, Sample::Siege);
        ports(&mut window, "SW-Core");
        unfold(&mut window, "1/12");
        to_top(&mut window);
        enter(&mut window, FILTER);
        let drawer = area(&window, DRAWER);
        for (press, name) in [
            (Key::ArrowDown, "1/1"),
            (Key::End, "1/28"),
            (Key::Home, "1/1"),
            (Key::End, "1/28"),
            (Key::PageUp, "1/18"),
            (Key::PageUp, "1/8"),
            (Key::PageDown, "1/18"),
        ] {
            key(&mut window, press);
            settle(&mut window);
            let own = focused(&window).unwrap_or_default();
            assert!(
                own.starts_with(&format!("Port {name},")),
                "{size:?} {press:?} : {own}"
            );
            let place = window.get_by(|node| node.is_focused()).rect();
            let height = if name == "1/1" { 47.0 } else { 29.0 };
            assert!(
                drawer.contains_rect(place) && place.height() == height && place.top() > drawer.top() + 91.0,
                "{size:?} {press:?} {name} {place:?}"
            );
        }
    }
}

/// La légende nomme les quatre états ; un trunk a un trait sous son numéro. Relié sans mode, un port n'est pas « en accès ».
#[test]
fn la_legende_dit_les_etats_de_la_facade() {
    let mut window = wide();
    ports(&mut window, "SW-Core");
    let drawn = super::port_addresses::drawn(&window);
    for word in ["Accès", "Trunk", "Libre", "Désactivé"] {
        assert!(drawn.iter().any(|text| text == word), "{word}");
    }
    let lines = |window: &Window, name: &str| {
        let place = cell(window, name);
        let shapes = window.output().shapes.iter();
        let own = shapes.filter(|shape| {
            matches!(&shape.shape, egui::Shape::LineSegment { points, stroke }
                if stroke.width == 2.0 && points.iter().all(|point| place.contains(*point)))
        });
        own.count()
    };
    assert_eq!((lines(&window, "1/2"), lines(&window, "1/6")), (1, 0));
    let mut own = back(&window).devices().to_vec();
    for port in own.iter_mut().flat_map(|device| &mut device.interfaces) {
        port.vlans = None;
    }
    let links = back(&window).links().to_vec();
    *window.state_mut().session_mut() = Session::new(Document::new("Sans mode", own, links).unwrap());
    settle(&mut window);
    ports(&mut window, "SW-Core");
    let drawn = super::port_addresses::drawn(&window);
    assert!(drawn.iter().any(|text| text == "Relié") && !drawn.iter().any(|text| text == "Accès"));
}

/// Deux rangs : le compte, « Réunir en agrégat… » et la croix, puis les trois réglages. Rien ne se recouvre.
#[test]
fn la_bande_tient_sur_deux_rangs() {
    for size in [[470.0, 700.0], [620.0, 700.0], [1280.0, 800.0]] {
        let mut window = sized(size, Sample::Siege);
        ports(&mut window, "SW-Core");
        check(&mut window, "1/6");
        check(&mut window, "1/7");
        let names = ["Réunir en agrégat…", CROSS, "Accès VLAN…", "Trunk…", "Désactiver"];
        let places = names.map(|name| window.get_by_role_and_label(Role::Button, name).rect());
        let tops = places.map(|place| place.top());
        assert!(
            tops[0] == tops[1] && tops[2] == tops[3] && tops[3] == tops[4],
            "{tops:?}"
        );
        assert_eq!(tops[2] - tops[0], 33.0, "{size:?}");
        for (rank, place) in places.iter().enumerate() {
            assert!(place.height() == 26.0 && area(&window, DRAWER).contains_rect(*place));
            let mut next = places[rank + 1..].iter();
            assert!(next.all(|other| !other.intersects(*place)), "{size:?} {places:?}");
        }
    }
}

/// Tout se fait sans souris, et chaque liste n'est qu'un arrêt.
#[test]
fn tout_se_fait_au_clavier() {
    let mut window = wide();
    ports(&mut window, "SW-Core");
    enter(&mut window, FILTER);
    key(&mut window, Key::ArrowDown);
    settle(&mut window);
    let at = |window: &Window| focused(window).unwrap_or_default();
    assert!(at(&window).starts_with("Port 1/1,"), "{}", at(&window));
    key(&mut window, Key::ArrowDown);
    settle(&mut window);
    assert!(at(&window).starts_with("Port 1/2,"), "{}", at(&window));
    key(&mut window, Key::Space);
    assert!(shown(&window, "1 port choisi"));
    key(&mut window, Key::Space);
    assert!(!shown(&window, "1 port choisi"));
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert!(has_button(&window, REMOVE), "déplié");
    assert!(at(&window).starts_with("Port 1/2,"));
    let node = window.get_by(|node| node.is_focused());
    assert_eq!(node.accesskit_node().data().is_expanded(), Some(true));
    key(&mut window, Key::Tab);
    assert!(at(&window).contains("FW-2"), "{}", at(&window));
    key(&mut window, Key::Tab);
    assert_eq!(at(&window), "Nom du port");
    // En arrière : la ligne, puis les ports montrés, le filtre et « Tous les ports ».
    for name in ["FW-2", "Port 1/2,", "Tous", FILTER, "Tous les ports"] {
        window.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
        window.run();
        assert!(at(&window).contains(name), "{name} : {}", at(&window));
    }
    // La façade : les flèches vont d'une case à l'autre, et d'une rangée à l'autre.
    window.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
    window.run();
    assert!(at(&window).starts_with("Port 1/1,"), "{}", at(&window));
    key(&mut window, Key::ArrowDown);
    key(&mut window, Key::ArrowRight);
    assert!(at(&window).starts_with("Port 1/4,"), "{}", at(&window));
    key(&mut window, Key::Space);
    assert!(shown(&window, "1 port choisi"));
}

/// SW-Core avec des ports de ces noms, dans une fenêtre de cette taille.
pub(crate) fn with_ports(size: [f32; 2], names: &[String]) -> Window {
    let mut window = sized(size, Sample::Siege);
    give_ports(&mut window, names);
    window
}

fn give_ports(window: &mut Window, names: &[String]) {
    let mut own = device(window, "SW-Core");
    let names = names.iter().enumerate();
    own.interfaces = names
        .map(|(rank, name)| Interface::new(ObjectId::new(format!("p{rank}")), name))
        .collect();
    let document = Document::new("Des ports", vec![own], Vec::new()).unwrap();
    *window.state_mut().session_mut() = Session::new(document);
    settle(window);
    ports(window, "SW-Core");
}

/// « 1/0/1 » à « 1/0/48 ».
pub(crate) fn series(start: &str, numbers: std::ops::RangeInclusive<usize>) -> Vec<String> {
    numbers.map(|number| format!("{start}{number}")).collect()
}

/// Les cases de la façade, dans l'ordre où le lecteur d'écran les lit : le nom du port, et sa place.
fn cells(window: &Window) -> Vec<(String, egui::Rect)> {
    let front = window.get_by_role_and_label(Role::ListBox, "Façade");
    let all = front.query_all_by_role(Role::ListBoxOption);
    all.filter_map(|node| {
        let label = node.accesskit_node().label()?;
        let name = label.strip_prefix("Port ")?.split(',').next()?;
        Some((name.to_owned(), node.rect()))
    })
    .collect()
}

#[track_caller]
fn place_of(cells: &[(String, egui::Rect)], name: &str) -> egui::Rect {
    cells.iter().find(|(own, _)| own == name).unwrap().1
}

/// Une fenêtre assez haute pour que toute la façade se voie.
const TALL: [[f32; 2]; 3] = [[470.0, 1600.0], [620.0, 1600.0], [1280.0, 1600.0]];

/// Comme sur l'appareil : les impairs en haut, les pairs dessous, un petit espace tous les douze ports, et jamais une paire coupée.
#[test]
fn la_facade_met_les_pairs_sous_les_impairs() {
    for count in [24, 28, 48] {
        for size in TALL {
            let window = with_ports(size, &series("1/", 1..=count));
            let cells = cells(&window);
            assert_eq!(cells.len(), count, "{size:?}");
            for (rank, (name, place)) in cells.iter().enumerate() {
                let number = rank + 1;
                assert_eq!(*name, format!("1/{number}"), "lus dans l'ordre des numéros");
                if number % 2 == 0 {
                    let above = cells[rank - 1].1;
                    assert_eq!(place.left(), above.left(), "{name}");
                    assert_eq!(place.top(), above.bottom() + 3.0, "{name}");
                }
            }
            let apart = |a: usize, b: usize| cells[b - 1].1.left() - cells[a - 1].1.right();
            assert_eq!(cells[0].1.top(), cells[22].1.top(), "1 et 23, {size:?}");
            assert!(apart(11, 13) > apart(1, 3), "{size:?}");
            assert_eq!(apart(13, 15), apart(1, 3), "{size:?}");
            if count == 48 {
                let (first, next) = (cells[0].1, cells[24].1);
                assert_eq!(next.left(), first.left(), "25 commence le bloc suivant");
                assert!(next.top() > cells[1].1.bottom() + 3.0, "{size:?}");
            }
        }
    }
}

/// Le numéro donne la place : un port absent laisse la sienne, et 0 passe au-dessus de 1.
#[test]
fn un_port_absent_laisse_sa_place_et_zero_est_en_haut() {
    let mut names = series("1/", 1..=24);
    names.retain(|name| !["1/2", "1/5", "1/9", "1/10"].contains(&name.as_str()));
    let window = with_ports(TALL[2], &names);
    let own = cells(&window);
    let place = |name| place_of(&own, name);
    let step = place("1/3").left() - place("1/1").left();
    for (name, column) in [
        ("1/3", 1.0),
        ("1/4", 1.0),
        ("1/6", 2.0),
        ("1/7", 3.0),
        ("1/11", 5.0),
    ] {
        assert_eq!(place(name).left(), place("1/1").left() + column * step, "{name}");
    }
    assert_eq!(place("1/6").top(), place("1/4").top());
    let window = with_ports(TALL[2], &series("0/0/", 0..=23));
    let own = cells(&window);
    let (zero, one, two) = (
        place_of(&own, "0/0/0"),
        place_of(&own, "0/0/1"),
        place_of(&own, "0/0/2"),
    );
    assert!(one.left() == zero.left() && one.top() > zero.bottom());
    assert!(two.top() == zero.top() && two.left() > zero.right());
}

/// Une pile, ou deux sortes de prises : un bloc chacune, sous son préfixe. Tout y est, et rien ne se marche dessus.
#[test]
fn chaque_serie_a_son_bloc_et_aucun_port_ne_manque() {
    let text = |names: &[&str]| names.iter().map(ToString::to_string).collect::<Vec<_>>();
    let pile = [series("1/0/", 1..=48), series("2/0/", 1..=48)].concat();
    let mixed = [
        series("Gi1/0/", 1..=24),
        series("Te1/0/", 1..=4),
        text(&["mgmt0"]),
    ]
    .concat();
    let wall = [
        series("lan", 1..=8),
        series("x", 1..=2),
        text(&["wan", "dmz", "mgmt", "console"]),
    ]
    .concat();
    let twins = [
        series("", 1..=12),
        text(&["1", "01", "", "Port sans numéro au bout"]),
    ]
    .concat();
    let cases: [(&[String], &[&str]); 7] = [
        (&pile, &["1/0", "2/0"]),
        (&mixed, &["Gi1/0", "Te1/0"]),
        (&wall, &["lan", "x"]),
        (&twins, &["Ports"]),
        (&text(&["wan", "lan1", "lan2", "x1", "mgmt"]), &[]),
        (&series("1/", 1..=8), &[]),
        (&text(&["eno1"]), &[]),
    ];
    for (names, labels) in cases {
        for size in TALL {
            let window = with_ports(size, names);
            let cells = cells(&window);
            assert_eq!(cells.len(), names.len(), "{names:?}");
            let front = window.get_by_role_and_label(Role::ListBox, "Façade").rect();
            for (rank, (name, place)) in cells.iter().enumerate() {
                assert!(front.contains_rect(*place), "{name} {size:?}");
                assert!(place.width() >= 20.0, "{name} {size:?}");
                let others = &cells[rank + 1..];
                assert!(
                    others.iter().all(|(_, other)| !other.intersects(*place)),
                    "{name} {size:?}"
                );
            }
            let drawn = super::port_addresses::drawn(&window);
            for label in labels {
                assert!(drawn.iter().any(|text| text == label), "{label} {size:?}");
            }
        }
    }
    let window = with_ports(TALL[2], &pile);
    let own = cells(&window);
    assert!(place_of(&own, "2/0/1").top() > place_of(&own, "1/0/48").bottom() + 10.0);
    // Huit prises ou moins tiennent sur une rangée, comme sur un petit appareil.
    for names in [series("1/", 1..=8), text(&["wan", "lan1", "lan2", "x1", "mgmt"])] {
        let window = with_ports(TALL[2], &names);
        let own = cells(&window);
        assert!(own.iter().all(|(_, place)| place.top() == own[0].1.top()));
    }
}

/// Jusqu'à huit, une rangée ; au-delà, deux. Chaque série compte pour elle, d'après son plus grand numéro.
#[test]
fn une_serie_de_huit_tient_sur_une_rangee() {
    let tops = |window: &Window, start: &str| {
        let cells = cells(window);
        let own = cells.iter().filter(|(name, _)| name.starts_with(start));
        let mut tops: Vec<i32> = own.map(|(_, place)| place.top() as i32).collect();
        tops.dedup();
        tops.sort_unstable();
        tops.dedup();
        tops.len()
    };
    let switch = [series("Gi1/0/", 1..=24), series("Te1/0/", 1..=4)].concat();
    let left = [series("Gi1/0/", 1..=4), series("Gi1/0/", 23..=24)].concat();
    for size in TALL {
        let window = with_ports(size, &series("Gi1/0/", 1..=8));
        assert_eq!(tops(&window, "Gi"), 1, "{size:?}");
        let window = with_ports(size, &switch);
        assert_eq!((tops(&window, "Gi"), tops(&window, "Te")), (2, 1), "{size:?}");
        let window = with_ports(size, &left);
        assert_eq!(tops(&window, "Gi"), 2, "{size:?}");
    }
    // Trop large, la rangée se coupe, et rien ne se recouvre.
    let wide: Vec<String> = (1..=8).map(|number| format!("1/{number:09}")).collect();
    for size in TALL {
        let window = with_ports(size, &wide);
        let (cells, drawer) = (cells(&window), area(&window, DRAWER));
        assert!(tops(&window, "1/") > 1, "{size:?}");
        for (rank, (name, place)) in cells.iter().enumerate() {
            assert!(drawer.contains_rect(*place), "{name} {size:?}");
            let mut others = cells[rank + 1..].iter();
            assert!(others.all(|(_, other)| !other.intersects(*place)), "{name}");
        }
    }
    // Au clavier, haut et bas vont au bloc voisin.
    let mut window = with_ports(TALL[2], &switch);
    let first = place_of(&cells(&window), "Te1/0/3").center();
    pick_at(&mut window, first);
    for (pressed, name) in [
        (Key::ArrowLeft, "Te1/0/2"),
        (Key::ArrowUp, "Gi1/0/4"),
        (Key::ArrowDown, "Te1/0/2"),
        (Key::ArrowDown, "Te1/0/2"),
        (Key::ArrowRight, "Te1/0/3"),
    ] {
        key(&mut window, pressed);
        let own = focused(&window).unwrap_or_default();
        assert!(own.starts_with(&format!("Port {name},")), "{name} : {own}");
    }
}

/// Le neuvième port fait passer à deux rangées : ni le clavier ni le choix ne changent de port.
#[test]
fn le_neuvieme_port_garde_le_choix_et_le_clavier() {
    let mut window = with_ports(TALL[2], &series("1/", 1..=8));
    let place = place_of(&cells(&window), "1/4");
    pick_at(&mut window, place.center());
    let core = device(&window, "SW-Core").id;
    let add = Command::AddPort { device: core };
    window.state_mut().session_mut().play(&add).unwrap();
    settle(&mut window);
    for count in [9, 8] {
        let own = cells(&window);
        assert_eq!(own.len(), count);
        let is_below = place_of(&own, "1/4").top() > place_of(&own, "1/1").top();
        assert_eq!(is_below, count == 9);
        let at = focused(&window).unwrap_or_default();
        assert!(at.starts_with("Port 1/4,"), "{at}");
        let front = window.get_by_role_and_label(Role::ListBox, "Façade");
        let chosen: Vec<String> = front
            .query_all_by_role(Role::ListBoxOption)
            .filter(|node| node.accesskit_node().is_selected() == Some(true))
            .filter_map(|node| node.accesskit_node().label())
            .collect();
        assert!(
            matches!(&*chosen, [one] if one.starts_with("Port 1/4,")),
            "{chosen:?}"
        );
        undo(&mut window);
        settle(&mut window);
    }
}

/// Des numéros très éloignés se rapprochent : pas de place vide par milliers.
#[test]
fn des_numeros_eloignes_ne_font_pas_une_facade_vide() {
    let far = [series("1/", 1..=12), series("1/", 4_000..=4_001)].concat();
    let thin: Vec<String> = (0..20).map(|rank| format!("1/{}", 1 + 13 * rank)).collect();
    // Vingt colonnes, par six au plus étroit : quatre blocs.
    for (names, most) in [(&far, 130.0), (&thin, 220.0)] {
        for size in TALL {
            let window = with_ports(size, names);
            let front = window.get_by_role_and_label(Role::ListBox, "Façade").rect();
            assert_eq!(cells(&window).len(), names.len());
            assert!(front.height() <= most, "{size:?} {front:?}");
        }
    }
    let window = with_ports(TALL[2], &far);
    let own = cells(&window);
    // 4000 reste en bas, et 4001 en haut, dans la colonne suivante.
    let (even, odd) = (place_of(&own, "1/4000"), place_of(&own, "1/4001"));
    assert!(
        even.top() > odd.top() && even.right() < odd.left(),
        "{even:?} {odd:?}"
    );
}

/// Des numéros espacés ont un espace à chaque colonne : la dernière case reste quand même dans la façade.
#[test]
fn des_numeros_espaces_ne_debordent_pas() {
    let by = |start: &str, step: usize, count: usize, first: usize| -> Vec<String> {
        let all = (0..count).map(|rank| format!("{start}{}", first + step * rank));
        all.collect()
    };
    let cases = [
        by("P", 10, 12, 10),
        by("1/", 13, 12, 1),
        by("1/", 13, 20, 1),
        [by("P", 100, 12, 100), series("Gi1/0/", 1..=24)].concat(),
        series("1/", 0..=24),
    ];
    for names in cases {
        for size in TALL {
            let window = with_ports(size, &names);
            let front = window.get_by_role_and_label(Role::ListBox, "Façade").rect();
            let cells = cells(&window);
            assert_eq!(cells.len(), names.len());
            for (name, place) in cells {
                assert!(front.contains_rect(place), "{name} {size:?} {place:?} {front:?}");
            }
        }
    }
}

/// Les VLAN et les boucles sont dans la liste, pas sur la façade. Sans aucune prise, la liste vient seule.
#[test]
fn la_facade_ne_montre_que_les_prises() {
    let vlans: Vec<String> = (1..=12).map(|rank| format!("Vlan{}", 10 * rank)).collect();
    let vlans = [vlans, vec!["Loopback0".to_owned()]].concat();
    let switch = [series("1/", 1..=24), vlans.clone()].concat();
    for size in TALL {
        let window = with_ports(size, &switch);
        let own = cells(&window);
        assert_eq!(own.len(), 24, "{size:?}");
        assert!(own.iter().all(|(name, _)| name.starts_with("1/")));
        assert!(shown(&window, "24 libres"), "un VLAN n'est pas une prise libre");
        let window = with_ports(size, &vlans);
        assert!(window.query_by_role_and_label(Role::ListBox, "Façade").is_none());
        let list = window.get_by_role_and_label(Role::ListBox, "Ports");
        assert!(list.query_all_by_role(Role::ListBoxOption).count() > 0);
    }
    // Deux switchs de 48 et cent VLAN : seules les prises comptent.
    let many = [
        series("1/0/", 1..=48),
        series("2/0/", 1..=48),
        series("Vlan", 1..=100),
    ]
    .concat();
    let window = with_ports(TALL[2], &many);
    assert_eq!(cells(&window).len(), 96);
    // Un port devenu un VLAN n'emporte pas l'entrée de la façade au clavier.
    let mut window = with_ports(TALL[2], &series("1/", 1..=12));
    let place = place_of(&cells(&window), "1/4");
    press_at(&mut window, place.center());
    let core = device(&window, "SW-Core");
    let rename = kyf_app::Command::RenamePort {
        device: core.id,
        port: core.interfaces[3].id.clone(),
        name: "Vlan4".to_owned(),
    };
    window.state_mut().session_mut().play(&rename).unwrap();
    settle(&mut window);
    assert_eq!(cells(&window).len(), 11);
    window.get_by_role_and_label(Role::Button, ADD).focus();
    window.run();
    key(&mut window, Key::Tab);
    let at = focused(&window).unwrap_or_default();
    assert!(at.starts_with("Port 1/1,"), "{at}");
}

/// Que des pairs, ou que des impairs : l'autre rangée serait vide, elle n'est pas dessinée.
#[test]
fn une_rangee_vide_n_est_pas_dessinee() {
    let even: Vec<String> = (1..=12).map(|rank| format!("P{}", 10 * rank)).collect();
    let odd: Vec<String> = (0..12).map(|rank| format!("1/{}", 1 + 2 * rank)).collect();
    for names in [even, odd] {
        for size in TALL {
            let window = with_ports(size, &names);
            let front = window.get_by_role_and_label(Role::ListBox, "Façade").rect();
            let mut tops: Vec<f32> = cells(&window).iter().map(|(_, place)| place.top()).collect();
            tops.sort_by(f32::total_cmp);
            tops.dedup();
            // Une rangée par bloc, et les blocs se suivent.
            let tall = tops.len() as f32 * (22.0 + 9.0) - 9.0;
            assert_eq!((front.top(), front.height()), (tops[0], tall), "{size:?}");
        }
    }
}

/// Un 0 ajouté devant 1 à 24 : les impairs restent en haut, et le 0 est devant, à part.
#[test]
fn un_port_0_ajoute_passe_devant() {
    for size in TALL {
        let window = with_ports(size, &series("1/", 0..=24));
        let own = cells(&window);
        let place = |name| place_of(&own, name);
        assert_eq!(place("1/0").top(), place("1/1").top(), "{size:?}");
        assert!(place("1/1").left() > place("1/0").right() + 3.0, "{size:?}");
        assert_eq!(place("1/2").left(), place("1/1").left(), "{size:?}");
        assert!(place("1/2").top() > place("1/1").bottom(), "{size:?}");
        assert_eq!(place("1/24").left(), place("1/23").left(), "{size:?}");
    }
}

/// Cent ports aux noms longs rempliraient plusieurs tiroirs avant la liste : elle vient seule. Deux switchs empilés, eux, se voient.
#[test]
fn une_facade_trop_haute_laisse_la_place_a_la_liste() {
    let long: Vec<String> = (0..100)
        .map(|rank| format!("Liaison vers le bâtiment {} côté cour", rank))
        .collect();
    let pile = ["Gi1/0/", "Gi2/0/", "Te1/1/", "Te2/1/"];
    let pile = pile.map(|start| series(start, 1..=if start.starts_with('G') { 48 } else { 4 }));
    for size in TALL {
        let window = with_ports(size, &long);
        let front = window.query_by_role_and_label(Role::ListBox, "Façade");
        assert!(front.is_none(), "{size:?}");
        assert!(shown(&window, "Trop de ports pour une façade."), "{size:?}");
        let list = window.get_by_role_and_label(Role::ListBox, "Ports").rect();
        let down = list.top() - area(&window, DRAWER).top();
        assert!(down < 260.0, "{size:?} {down}");
        let window = with_ports(size, &pile.concat());
        let front = window.get_by_role_and_label(Role::ListBox, "Façade");
        assert_eq!(front.query_all_by_role(Role::ListBoxOption).count(), 104);
    }
}

/// Page suivante et Page précédente font défiler le tiroir ; le clavier reste sur son port, et une flèche y ramène.
#[test]
fn une_page_fait_defiler_le_tiroir_depuis_la_facade() {
    let names = [series("1/0/", 1..=48), series("2/0/", 1..=48)].concat();
    let mut window = with_ports([620.0, 540.0], &names);
    // Sa hauteur à l'écran : zéro hors du tiroir.
    let tall = |window: &Window, name: &str| {
        let front = window.get_by_role_and_label(Role::ListBox, "Façade");
        let mut all = front.query_all_by_role(Role::ListBoxOption);
        let start = format!("Port {name},");
        let own = all.find(|node| {
            node.accesskit_node()
                .label()
                .is_some_and(|own| own.starts_with(&start))
        });
        let place = own.and_then(|node| node.accesskit_node().bounding_box());
        place.map_or(0.0, |place| place.height())
    };
    let has = |window: &Window, name: &str| tall(window, name) > 20.0;
    let first = window.get_by_role_and_label(Role::ListBox, "Façade").rect().min;
    pick_at(&mut window, first + egui::vec2(10.0, 28.0));
    assert!(has(&window, "1/0/1") && !has(&window, "2/0/48"));
    key(&mut window, Key::PageDown);
    settle(&mut window);
    assert!(!has(&window, "1/0/1") && has(&window, "2/0/48"));
    assert!(focused(&window).unwrap_or_default().starts_with("Port 1/0/1,"));
    key(&mut window, Key::PageUp);
    settle(&mut window);
    assert!(has(&window, "1/0/1") && !has(&window, "2/0/48"));
    let front = window.get_by_role_and_label(Role::ListBox, "Façade");
    assert_eq!(front.rect().min, first, "revenu au même endroit");
    key(&mut window, Key::PageDown);
    settle(&mut window);
    key(&mut window, Key::ArrowRight);
    settle(&mut window);
    assert!(has(&window, "1/0/3"));
}

/// Gauche et droite dans la rangée, haut et bas dans la paire puis d'un bloc à l'autre. La liste, elle, reste dans l'ordre.
#[test]
fn les_fleches_suivent_la_facade() {
    let mut names = series("1/0/", 1..=48);
    names.extend(series("2/0/", 1..=48));
    names.retain(|name| name != "1/0/6");
    let mut window = with_ports(TALL[2], &names);
    let first = place_of(&cells(&window), "1/0/1").center();
    pick_at(&mut window, first);
    let steps = [
        (Key::ArrowDown, "1/0/2"),
        (Key::ArrowRight, "1/0/4"),
        // 6 manque : la rangée continue après sa place.
        (Key::ArrowRight, "1/0/8"),
        (Key::ArrowLeft, "1/0/4"),
        (Key::ArrowUp, "1/0/3"),
        (Key::ArrowRight, "1/0/5"),
        (Key::ArrowDown, "1/0/29"),
        (Key::ArrowDown, "1/0/30"),
        (Key::ArrowDown, "2/0/5"),
        (Key::ArrowUp, "1/0/30"),
        (Key::ArrowLeft, "1/0/28"),
        (Key::ArrowLeft, "1/0/26"),
        (Key::ArrowLeft, "1/0/26"),
        (Key::End, "2/0/48"),
        (Key::ArrowDown, "2/0/48"),
        (Key::ArrowRight, "2/0/48"),
        (Key::Home, "1/0/1"),
        (Key::ArrowUp, "1/0/1"),
    ];
    for (pressed, name) in steps {
        key(&mut window, pressed);
        let own = focused(&window).unwrap_or_default();
        assert!(own.starts_with(&format!("Port {name},")), "{name} : {own}");
    }
    let list = window.get_by_role_and_label(Role::ListBox, "Ports");
    let own = list.query_all_by_role(Role::ListBoxOption);
    let own: Vec<String> = own.filter_map(|node| node.accesskit_node().label()).collect();
    for (rank, label) in own.iter().take(5).enumerate() {
        assert!(label.starts_with(&format!("Port 1/0/{},", rank + 1)), "{label}");
    }
}

/// En lecture seule, tout se lit et rien ne se change.
#[test]
fn en_lecture_seule_tout_se_lit_et_rien_ne_change() {
    let mut window = wide();
    window.state_mut().session_mut().freeze(true);
    let start = back(&window);
    ports(&mut window, "SW-Core");
    assert!(!has_button(&window, ADD));
    assert!(window.query_all_by_role(Role::CheckBox).next().is_none());
    unfold(&mut window, "1/2");
    assert_eq!(value(&window, TAGGED), "10,20,30,40,99");
    assert!(!has_button(&window, REMOVE) && !has_button(&window, "Désactiver"));
    for name in ["Nom du port", TAGGED] {
        enter(&mut window, name);
        letters(&mut window, "7");
        key(&mut window, Key::Enter);
    }
    let place = window.get_by_role_and_label(Role::RadioButton, "Accès").rect();
    press_at(&mut window, place.center());
    let place = cell(&window, "1/6").center();
    press_at(&mut window, place);
    key(&mut window, Key::Space);
    assert_eq!(back(&window), start);
    assert!(!shown(&window, "choisi,"));
}

/// À toutes les tailles, tout tient dans la fenêtre et rien ne se marche dessus.
#[test]
fn l_onglet_tient_de_470_a_3440() {
    for size in [
        [470.0, 540.0],
        [620.0, 540.0],
        [813.0, 700.0],
        [900.0, 700.0],
        [1280.0, 800.0],
        [3440.0, 1440.0],
    ] {
        let mut window = sized(size, Sample::Siege);
        ports(&mut window, "SW-Core");
        let (all, own) = (window.ctx.content_rect(), area(&window, DRAWER));
        assert!(all.contains_rect(own), "{size:?} {own:?}");
        let wanted = if size[0] < 620.0 { size[0] } else { 360.0 };
        assert_eq!(own.width(), wanted, "{size:?}");
        if size[0] > 620.0 {
            assert!(!own.intersects(area(&window, "Outils")), "{size:?}");
        }
        bring(&mut window, "1/2");
        unfold(&mut window, "1/2");
        let own = area(&window, DRAWER);
        for name in ["Nom du port", "Débit (Mbit/s)", UNTAGGED, TAGGED] {
            window.get_by_role_and_label(Role::TextInput, name).scroll_to_me();
            window.run();
            let field = window.get_by_role_and_label(Role::TextInput, name).rect();
            assert!(own.x_range().contains(field.left()) && own.x_range().contains(field.right()));
            assert!(field.width() > 120.0, "{size:?} {name} {field:?}");
        }
        for name in ["Désactiver", REMOVE] {
            window.get_by_role_and_label(Role::Button, name).scroll_to_me();
            window.run();
            let button = window.get_by_role_and_label(Role::Button, name).rect();
            assert!(own.right() > button.right(), "{size:?} {name}");
        }
        check(&mut window, "1/8");
        press(&mut window, "Trunk…");
        let field = window
            .get_by_role_and_label(Role::TextInput, "En trunk, avec les VLAN")
            .rect();
        assert!(own.contains_rect(field), "{size:?} {field:?}");
    }
}

/// Des noms comme en ont les grands switchs : même à l'étroit, la fin se lit, et c'est elle qui dit quel port c'est.
#[test]
fn la_fin_d_un_nom_long_se_lit_meme_a_l_etroit() {
    for size in [[470.0, 540.0], [620.0, 700.0], [1280.0, 800.0]] {
        let mut window = sized(size, Sample::Siege);
        long_names(&mut window);
        bring(&mut window, "GigabitEthernet1/0/12");
        let drawn = super::port_addresses::drawn(&window);
        assert!(
            drawn.iter().any(|text| text.ends_with("/12")),
            "{size:?} {drawn:?}"
        );
    }
}

/// Jusqu'à trente signes, le nom d'un port s'écrit en entier, à 360 comme à 470 : dans sa colonne s'il y tient, sinon sur son propre rang. Les
/// noms courts restent où ils étaient, et la hauteur sue d'avance est la bonne.
#[test]
fn un_nom_de_port_ne_se_coupe_pas_jusqu_a_trente_signes() {
    for size in [[470.0, 1600.0], [1280.0, 1600.0]] {
        for length in [0, 12, 13, 14, 15, 21, 28, 29, 30] {
            for is_frozen in [false, true] {
                let mut window = sized(size, Sample::Siege);
                let name = |rank: usize| match length {
                    0 => format!("1/{rank}"),
                    _ if rank % 3 == 1 => format!("1/{rank}"),
                    _ => format!(
                        "{}/{rank:02}",
                        "TenGigabitEthernet1/0/123456789".split_at(length - 3).0
                    ),
                };
                long_names(&mut window);
                let (mut own, before) = (back(&window).devices().to_vec(), back(&window));
                let core = own.iter_mut().find(|device| device.name == "SW-Core").unwrap();
                for (rank, port) in core.interfaces.iter_mut().enumerate() {
                    port.name = name(rank);
                }
                let document = Document::new("Noms", own, before.links().to_vec()).unwrap();
                let document = document.with_aggregates(before.aggregates().to_vec()).unwrap();
                *window.state_mut().session_mut() = Session::new(document);
                window.state_mut().session_mut().freeze(is_frozen);
                settle(&mut window);
                ports(&mut window, "SW-Core");
                let (drawer, mut seen) = (area(&window, DRAWER), 0);
                // Des ports reliés, l'agrégat, puis des ports libres : en bas d'une fenêtre étroite, trois lignes se voient à la fois.
                for (goal, rank) in [3, 6, 12]
                    .into_iter()
                    .flat_map(|goal| (0..28).map(move |rank| (goal, rank)))
                {
                    if rank == 0 {
                        bring(&mut window, &name(goal));
                    }
                    let mut all = options(&window, &name(rank)).into_iter();
                    let Some(row) = all.rfind(|row| row.width() > 200.0) else {
                        continue;
                    };
                    // Un cadre se coupe au bord du tiroir.
                    if row.bottom() > drawer.bottom() - 4.0 || row.top() < drawer.top() + 95.0 {
                        continue;
                    }
                    seen += 1;
                    let texts = written_in(&window, row);
                    let what = format!("{size:?} {length} {} {texts:?}", name(rank));
                    let own = texts.iter().find(|(text, ..)| *text == name(rank));
                    let (_, own, is_cut) = own.expect(&what);
                    assert!(!is_cut && own.right() <= row.right() - 20.0, "{what}");
                    let bottom = texts.iter().map(|(_, place, _)| place.bottom());
                    let under = row.bottom() - bottom.fold(0.0, f32::max);
                    assert!((3.0..9.0).contains(&under), "{under} {what}");
                    for (text, place, _) in &texts {
                        let is_apart = *text == name(rank) || !place.shrink(1.0).intersects(*own);
                        assert!(is_apart, "{text} {what}");
                    }
                    // « Libre » reste derrière son port ; un équipement d'en face passe dessous s'il le faut.
                    let free = texts.iter().find(|(text, ..)| text == "Libre");
                    assert!(
                        length > 21 || free.is_none_or(|(_, place, _)| place.top() == own.top()),
                        "{what}"
                    );
                    assert!(
                        length > 0 || row.height() == if rank < 5 { 47.0 } else { 29.0 },
                        "{what}"
                    );
                }
                assert!(seen > 5, "{size:?} {seen}");
            }
        }
    }
}

/// Des noms comme en ont les grands switchs, un port coupé, un agrégat.
fn long_names(window: &mut Window) {
    let mut document = back(window);
    let mut devices = document.devices().to_vec();
    let core = devices
        .iter_mut()
        .find(|device| device.name == "SW-Core")
        .unwrap();
    for (rank, port) in core.interfaces.iter_mut().enumerate() {
        port.name = format!("GigabitEthernet1/0/{}", rank + 1);
        port.disabled = rank == 4 || rank == 9;
    }
    let own = [5, 6].map(|rank: usize| core.interfaces[rank].id.clone());
    let bundle = Aggregate::new(ObjectId::new("po"), core.id.clone(), "Po1", own.to_vec());
    let links = document.links().to_vec();
    let vlans = document.vlans().to_vec();
    document = Document::new("Noms longs", devices, links).unwrap();
    document = document.with_vlans(vlans).unwrap();
    document = document.with_aggregates(vec![bundle]).unwrap();
    *window.state_mut().session_mut() = Session::new(document);
    settle(window);
    ports(window, "SW-Core");
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::path::PathBuf;
    use std::sync::PoisonError;

    fn unknown(window: &mut Window) {
        ports(window, "SW-Core");
        unfold(window, "1/2");
        go(window, TAGGED);
        retype(window, "10,20,42");
        key(window, Key::Enter);
        settle(window);
    }

    fn two(window: &mut Window) {
        ports(window, "SW-Core");
        for name in ["1/6", "1/7"] {
            check(window, name);
        }
    }

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_les_ports() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        let scenes: [(&str, Act); 23] = [
            ("22-trunks-longs", |window| {
                give_ports(
                    window,
                    &[
                        "1/0",
                        "Gi1/0/1",
                        "GigabitEthernet1/0/2",
                        "TenGigabitEthernet1/0/3",
                    ]
                    .map(String::from),
                );
                let mut own = device(window, "SW-Core");
                for (rank, port) in own.interfaces.iter_mut().enumerate() {
                    port.disabled = rank % 2 == 1;
                    port.vlans = Some(PortVlans {
                        mode: PortMode::Trunk,
                        untagged: VlanId::new(99),
                        tagged: VlanList::parse("1010,1020,1030"),
                        voice: None,
                    });
                }
                let document = Document::new("Trunks", vec![own], Vec::new()).unwrap();
                *window.state_mut().session_mut() = Session::new(document);
                settle(window);
                ports(window, "SW-Core");
            }),
            ("23-choisis-relies", |window| {
                ports(window, "SW-Core");
                show(window, "Libres");
                cell_with(window, "1/1", Modifiers::NONE);
                cell_with(window, "1/8", Modifiers::SHIFT);
                cell_with(window, "1/2", Modifiers::COMMAND);
                bring(window, "1/14");
            }),
            ("20-voisins", |window| {
                wired(window, 16, |rank| match rank % 4 {
                    1 => "IMPRIMANTE-COULEUR-COMPTABILITE-ETAGE-2-AILE-NORD".to_owned(),
                    _ => format!("PC-{rank}"),
                });
            }),
            ("21-aucun-relie", |window| {
                give_ports(window, &series("1/", 1..=24));
                let place = window.get_by_role_and_label(Role::RadioButton, "Reliés").rect();
                press_at(window, place.center());
            }),
            ("01-liste", |window| ports(window, "SW-Core")),
            ("02-relie", |window| {
                ports(window, "SW-Core");
                unfold(window, "1/2");
            }),
            ("03-choisis", two),
            ("04-acces", |window| {
                two(window);
                press(window, "Accès VLAN…");
                letters(window, "10");
            }),
            ("05-inconnu", unknown),
            ("06-declarer", |window| {
                unknown(window);
                press(window, "Déclarer le VLAN 42…");
                letters(window, "Invités");
            }),
            ("07-noms-longs", |window| {
                long_names(window);
                unfold(window, "GigabitEthernet1/0/6");
            }),
            ("08-mille", |window| large(window, 1_000)),
            ("09-lecture-seule", |window| {
                window.state_mut().session_mut().freeze(true);
                ports(window, "SW-Core");
                unfold(window, "1/2");
            }),
            ("10-ajoute", |window| {
                ports(window, "SW-Core");
                press(window, ADD);
            }),
            ("11-filtre", |window| {
                ports(window, "SW-Core");
                enter(window, FILTER);
                letters(window, "trunk");
            }),
            ("12-acces-vide", |window| {
                two(window);
                press(window, "Accès VLAN…");
            }),
            ("19-facade-vlan", |window| {
                let mut all = series("1/", 1..=24);
                all.extend((1..=12).map(|rank| format!("Vlan{}", 10 * rank)));
                all.push("Loopback0".to_owned());
                give_ports(window, &all);
            }),
            ("18-facade-8", |window| give_ports(window, &series("1/", 1..=8))),
            ("13-facade-24", |window| give_ports(window, &series("1/", 1..=24))),
            ("14-facade-48", |window| give_ports(window, &series("1/", 1..=48))),
            ("15-facade-pile", |window| {
                let all = [series("1/0/", 1..=48), series("2/0/", 1..=48)].concat();
                give_ports(window, &all);
            }),
            ("16-facade-pare-feu", |window| {
                let names = ["wan", "dmz", "mgmt", "console"].map(ToOwned::to_owned);
                let all = [series("lan", 1..=8), series("x", 1..=2), names.to_vec()].concat();
                give_ports(window, &all);
            }),
            ("17-facade-montants", |window| {
                let mut all = [series("Gi1/0/", 1..=24), series("Te1/0/", 1..=4)].concat();
                all.retain(|name| name != "Gi1/0/6");
                give_ports(window, &all);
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
                    let app = App::with(Sample::Siege, "Carte d'essai".to_owned());
                    let mut window = fresh(builder(theme, size, 1.0).wgpu(), app);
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
