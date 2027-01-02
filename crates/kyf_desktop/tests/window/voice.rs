//! Le VLAN voix (planche 2S) : un port, plusieurs ports, un câble, et la liste qui le propose.

use super::add::letters;
use super::cable::{cable, shown};
use super::modify::focused;
use super::port_list::{check, has_field, ports, press, unfold, vlans};
use super::ports::key;
use super::properties::{device, enter, retype, said, undo, value, wide};
use super::*;
use kyf_app::model::{PortMode, VlanId};
use kyf_app::{Command, PortSetting, VlanSetting};

const VOICE: &str = "VLAN voix";
const LIST: &str = "Valeurs déjà écrites";

/// Le VLAN voix de ce port du cœur.
fn voice(window: &Window, name: &str) -> Option<u16> {
    let ports = device(window, "SW-Core").interfaces;
    let port = ports.into_iter().find(|port| port.name == name).unwrap();
    port.vlans.and_then(|own| own.voice).map(VlanId::number)
}

/// Ces ports du cœur passent en accès dans le VLAN 10, et chacun de ces VLAN est déclaré.
pub(crate) fn access(window: &mut Window, names: &[&str]) {
    let owner = device(window, "SW-Core");
    let ports = owner
        .interfaces
        .iter()
        .filter(|port| names.contains(&&*port.name));
    let command = Command::SetPorts {
        device: owner.id.clone(),
        ports: ports.map(|port| port.id.clone()).collect(),
        setting: PortSetting::Vlans(VlanSetting::Access(VlanId::new(10))),
    };
    window.state_mut().session_mut().play(&command).unwrap();
    for (number, name) in [(10, "Bureaux"), (30, "Téléphonie")] {
        let command = Command::DeclareVlan {
            number: VlanId::new(number).unwrap(),
            name: name.to_owned(),
            color: None,
        };
        window.state_mut().session_mut().play(&command).unwrap();
    }
    settle(window);
}

fn deployed(name: &str) -> Window {
    let mut window = wide();
    access(&mut window, &["1/6", "1/7"]);
    ports(&mut window, "SW-Core");
    unfold(&mut window, name);
    window
}

/// Les choix de la liste sous le champ.
fn offered(window: &Window) -> Vec<String> {
    let list = window.query_by_role_and_label(Role::ListBox, LIST);
    let lines = list
        .into_iter()
        .flat_map(|list| list.query_all_by_role(Role::ListBoxOption).collect::<Vec<_>>());
    lines.filter_map(|line| line.accesskit_node().label()).collect()
}

/// Le champ n'est là qu'en accès. Il s'écrit, se dit, et s'annule d'un seul pas.
#[test]
fn un_port_d_acces_prend_un_vlan_voix() {
    let mut window = deployed("1/6");
    assert!(shown(&window, "10 Bureaux"));
    enter(&mut window, VOICE);
    assert!(said(&window, VOICE).contains("Pour un téléphone branché avant le poste"));
    retype(&mut window, "30");
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert_eq!(voice(&window, "1/6"), Some(30));
    assert_eq!(vlans(&window, "1/6").1, "10");
    assert!(shown(&window, "30 Téléphonie, voix"));
    undo(&mut window);
    assert_eq!(voice(&window, "1/6"), None);

    // En trunk, il n'y a plus de champ ; ce qui était noté reste, et c'est dit.
    enter(&mut window, VOICE);
    retype(&mut window, "30");
    key(&mut window, Key::Tab);
    settle(&mut window);
    let trunk = window.get_by_role_and_label(Role::RadioButton, "Trunk").rect();
    super::modify::click(&mut window, trunk.center(), Modifiers::NONE);
    settle(&mut window);
    assert!(!has_field(&window, VOICE));
    assert_eq!(
        (vlans(&window, "1/6").0, voice(&window, "1/6")),
        (Some(PortMode::Trunk), Some(30))
    );
    assert!(shown(&window, "VLAN voix 30 gardé, sans effet en trunk."));
}

/// Un texte refusé reste dans son champ, et rien ne change ; le même VLAN que le port passe, avec un avis.
#[test]
fn le_champ_refuse_une_liste_et_doute_du_meme_vlan() {
    let mut window = deployed("1/6");
    for (text, why) in [
        ("30,40", "Un seul numéro ici."),
        ("4095", "4095 : un VLAN va de 1 à 4094."),
    ] {
        enter(&mut window, VOICE);
        retype(&mut window, text);
        key(&mut window, Key::Enter);
        settle(&mut window);
        assert_eq!(value(&window, VOICE), text);
        let note = said(&window, VOICE);
        assert!(note.contains(why), "{note}");
        assert!(
            note.contains("Rien n'est changé tant que le champ est refusé."),
            "{note}"
        );
        assert_eq!(voice(&window, "1/6"), None);
    }
    retype(&mut window, "10");
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert_eq!(voice(&window, "1/6"), Some(10));
    assert!(said(&window, VOICE).contains("le téléphone et le poste ne seraient plus séparés."));
}

/// Bas ouvre la liste : les VLAN déjà employés en voix d'abord, « Aucun » au bout. Échap la referme et garde le clavier.
#[test]
fn la_liste_se_parcourt_au_clavier() {
    let mut window = deployed("1/6");
    enter(&mut window, VOICE);
    retype(&mut window, "30");
    key(&mut window, Key::Enter);
    settle(&mut window);
    unfold(&mut window, "1/6");
    unfold(&mut window, "1/7");
    enter(&mut window, VOICE);
    key(&mut window, Key::ArrowDown);
    window.run();
    let all = offered(&window);
    assert!(
        all[0].contains("30 Téléphonie") && all[0].contains("déjà sur 1 port"),
        "{all:?}"
    );
    assert!(all.last().unwrap().contains("Aucun"), "{all:?}");
    assert_eq!(value(&window, VOICE), "30");
    key(&mut window, Key::Escape);
    window.run();
    assert!(offered(&window).is_empty());
    assert_eq!(focused(&window).as_deref(), Some(VOICE));
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert_eq!(voice(&window, "1/7"), Some(30));
    // « Aucun » le retire.
    key(&mut window, Key::ArrowUp);
    assert_eq!(value(&window, VOICE), "Aucun");
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert_eq!((voice(&window, "1/7"), &*value(&window, VOICE)), (None, ""));
}

/// Plusieurs ports : les deux champs partent ensemble, d'un seul pas. Ce qui est vide reste.
#[test]
fn plusieurs_ports_prennent_les_deux_d_un_seul_pas() {
    const ACCESS: &str = "En accès, dans le VLAN";
    let mut window = wide();
    access(&mut window, &["1/6", "1/7"]);
    let start = window.state().session().document().clone();
    ports(&mut window, "SW-Core");
    for name in ["1/6", "1/7", "1/8"] {
        check(&mut window, name);
    }
    press(&mut window, "Accès VLAN…");
    assert_eq!(focused(&window).as_deref(), Some(ACCESS));
    letters(&mut window, "20");
    key(&mut window, Key::Tab);
    assert_eq!(focused(&window).as_deref(), Some(VOICE));
    assert!(shown(&window, "Un champ laissé vide ne change rien."));
    letters(&mut window, "30");
    assert_eq!(window.state().session().document(), &start);
    press(&mut window, "Régler");
    let now =
        |window: &Window| ["1/6", "1/7", "1/8"].map(|name| (vlans(window, name).1, voice(window, name)));
    assert_eq!(
        now(&window),
        ["20", "20", "20"].map(|own| (own.to_owned(), Some(30)))
    );
    undo(&mut window);
    assert_eq!(window.state().session().document(), &start);

    // Le VLAN voix seul, avec Entrée : le VLAN de chacun reste.
    press(&mut window, "Accès VLAN…");
    enter(&mut window, VOICE);
    letters(&mut window, "30");
    key(&mut window, Key::Enter);
    settle(&mut window);
    let expected = [("10", Some(30)), ("10", Some(30)), ("", Some(30))];
    assert_eq!(now(&window), expected.map(|(own, voice)| (own.to_owned(), voice)));
    undo(&mut window);

    // Refusé, chacun garde son texte ; le clavier est à celui qui ne va pas.
    press(&mut window, "Accès VLAN…");
    letters(&mut window, "20");
    enter(&mut window, VOICE);
    letters(&mut window, "30,40");
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert_eq!(window.state().session().document(), &start);
    assert_eq!(
        (&*value(&window, ACCESS), &*value(&window, VOICE)),
        ("20", "30,40")
    );
    assert_eq!(focused(&window).as_deref(), Some(VOICE));
    assert!(said(&window, VOICE).contains("Un seul numéro ici."));
}

/// Un câble en accès : la voix s'écrit côté switch. Entre deux switchs, des deux côtés.
#[test]
fn un_cable_regle_la_voix_cote_switch() {
    let mut window = wide();
    cable(&mut window, "SW-Etage2");
    assert!(!has_field(&window, VOICE), "un trunk n'a pas ce champ");
    let own = super::swap::link(&window);
    let command = Command::SetLinkVlans {
        objects: vec![own.id.clone()],
        setting: VlanSetting::Access(VlanId::new(10)),
    };
    window.state_mut().session_mut().play(&command).unwrap();
    settle(&mut window);
    enter(&mut window, VOICE);
    letters(&mut window, "30");
    key(&mut window, Key::Enter);
    settle(&mut window);
    for end in [&own.a, &own.b] {
        let document = window.state().session().document();
        let ports = &document.device(&end.device).unwrap().interfaces;
        let port = ports.iter().find(|port| Some(&port.id) == end.interface.as_ref());
        let vlans = port.unwrap().vlans.clone().unwrap();
        assert_eq!(vlans.voice, VlanId::new(30));
    }
    assert_eq!(value(&window, VOICE), "30");
}

/// En lecture seule, le champ se lit et rien ne s'y propose.
#[test]
fn en_lecture_seule_la_voix_se_lit() {
    let mut window = deployed("1/6");
    enter(&mut window, VOICE);
    retype(&mut window, "30");
    key(&mut window, Key::Enter);
    settle(&mut window);
    window.state_mut().session_mut().freeze(true);
    settle(&mut window);
    window.get_by_role_and_label(Role::TextInput, VOICE).focus();
    window.run();
    assert_eq!(value(&window, VOICE), "30");
    key(&mut window, Key::ArrowDown);
    assert!(offered(&window).is_empty());
}

// Ce que montrent les images : voir `ignoring.rs`.

#[cfg(windows)]
pub(crate) fn port(window: &mut Window) {
    access(window, &["1/6", "1/7"]);
    ports(window, "SW-Core");
    unfold(window, "1/6");
    window
        .get_by_role_and_label(Role::TextInput, VOICE)
        .scroll_to_me();
    window.run();
    enter(window, VOICE);
    retype(window, "30");
    key(window, Key::Enter);
}

#[cfg(windows)]
pub(crate) fn refused(window: &mut Window) {
    port(window);
    settle(window);
    retype(window, "4095");
    key(window, Key::Enter);
}

#[cfg(windows)]
pub(crate) fn list(window: &mut Window) {
    port(window);
    settle(window);
    key(window, Key::ArrowDown);
}

#[cfg(windows)]
pub(crate) fn several(window: &mut Window) {
    access(window, &["1/6", "1/7"]);
    ports(window, "SW-Core");
    for name in ["1/6", "1/7", "1/8"] {
        check(window, name);
    }
    press(window, "Accès VLAN…");
    letters(window, "20");
    key(window, Key::Tab);
    letters(window, "30");
}

/// Le câble d'un poste à son switch, avec sa voix.
#[cfg(windows)]
pub(crate) fn wire(window: &mut Window) {
    access(window, &["1/6", "1/7"]);
    let document = window.state().session().document().clone();
    let is_host = |id: &kyf_app::model::ObjectId| {
        document
            .device(id)
            .is_some_and(|own| own.name.starts_with("PC-101"))
    };
    let link = document
        .links()
        .iter()
        .find(|link| is_host(&link.a.device) || is_host(&link.b.device))
        .unwrap();
    window.state_mut().session_mut().select(Some(link.id.clone()));
    settle(window);
    super::properties::alt_enter(window);
    settle(window);
    if has_field(window, VOICE) {
        enter(window, VOICE);
        retype(window, "30");
        key(window, Key::Enter);
    }
}

#[cfg(windows)]
pub(crate) fn listed(window: &mut Window) {
    port(window);
    settle(window);
    super::cable::press(window, Role::Link, "VLAN du schéma…");
    settle(window);
    let line = window.get_by_label_contains("VLAN 30,").rect();
    super::modify::click(window, line.center(), Modifiers::NONE);
}
