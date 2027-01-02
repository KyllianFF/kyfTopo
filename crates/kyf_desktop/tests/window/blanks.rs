//! Un champ où les valeurs diffèrent se montre vide : le valider vide n'efface rien, quelle que soit la façon de le valider.

use super::add::letters;
use super::cable::{cable, document, put};
use super::modify::{click, focused};
use super::ports::{id, key};
use super::properties::{DRAWER, alt_enter, tab, undo, wide};
use super::*;
use kyf_app::Command;
use kyf_app::details::{Detail, DeviceText};
use kyf_app::model::{Document, PortMode, PortVlans, VlanId, VlanList};

pub(crate) const UNTAGGED: &str = "VLAN non tagué";
const TAGGED: &str = "VLAN tagués";
const ACCESS: &str = "En accès, dans le VLAN";
const TRUNK: &str = "En trunk, avec les VLAN";

/// Comment on valide, ou comment on s'en va.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    Enter,
    EnterTwiceThenTab,
    Tab,
    ShiftTab,
    AltEnter,
    ClickBeside,
    OtherChoice,
    OtherTab,
    Close,
    OtherPlan,
}

const WAYS: [Way; 10] = [
    Way::Enter,
    Way::EnterTwiceThenTab,
    Way::Tab,
    Way::ShiftTab,
    Way::AltEnter,
    Way::ClickBeside,
    Way::OtherChoice,
    Way::OtherTab,
    Way::Close,
    Way::OtherPlan,
];

const BLANKS: [&str; 3] = ["", " ", ","];

/// Le câble du cœur au deuxième étage : VLAN 10 et tagués 30 d'un côté, 20 et 40 de l'autre. Et deux ports libres qui diffèrent aussi.
pub(crate) fn differing(window: &mut Window) {
    super::swap::choose(window, "SW-Core", "SW-Etage2");
    let own = super::swap::link(window);
    let before = document(window);
    let vlans = |mode, untagged: u16, tagged: &str| {
        Some(PortVlans {
            mode,
            untagged: VlanId::new(untagged),
            tagged: VlanList::parse(tagged),
            ..PortVlans::default()
        })
    };
    let mut devices = before.devices().to_vec();
    for (end, vlans) in [
        (&own.a, vlans(PortMode::Trunk, 10, "30")),
        (&own.b, vlans(PortMode::Trunk, 20, "40")),
    ] {
        let device = devices.iter_mut().find(|one| one.id == end.device).unwrap();
        let mut ports = device.interfaces.iter_mut();
        let port = ports.find(|port| Some(&port.id) == end.interface.as_ref());
        port.unwrap().vlans = vlans;
    }
    let core = devices.iter_mut().find(|one| one.name == "SW-Core").unwrap();
    for (name, vlans) in [
        ("1/6", vlans(PortMode::Access, 10, "30")),
        ("1/7", vlans(PortMode::Access, 20, "40")),
    ] {
        let port = core.interfaces.iter_mut().find(|port| port.name == name);
        port.unwrap().vlans = vlans;
    }
    let next = Document::new("Différents", devices, before.links().to_vec()).unwrap();
    put(window, next.with_vlans(before.vlans().to_vec()).unwrap());
    for (name, text) in [("SW-Core", "Ici"), ("SW-Etage1", "Là")] {
        for own in [
            DeviceText::Vendor,
            DeviceText::Site,
            DeviceText::Room,
            DeviceText::Rack,
        ] {
            let objects = vec![id(window, name)];
            let detail = Detail::Text(own, text.to_owned());
            let command = Command::SetDetail { objects, detail };
            window.state_mut().session_mut().play(&command).unwrap();
        }
    }
    settle(window);
}

/// Ouvre le tiroir de ce champ et y met le clavier.
pub(crate) fn into(window: &mut Window, field: &str) {
    match field {
        UNTAGGED | TAGGED => cable(window, "SW-Etage2"),
        ACCESS | TRUNK => {
            super::port_list::ports(window, "SW-Core");
            // Le choix d'avant a pu rester.
            let cross = "Ne plus choisir ces ports";
            if window.query_by_role_and_label(Role::Button, cross).is_some() {
                super::port_list::press(window, cross);
            }
            for name in ["1/6", "1/7"] {
                super::port_list::check(window, name);
            }
            let button = if field == ACCESS {
                "Accès VLAN…"
            } else {
                "Trunk…"
            };
            super::port_list::press(window, button);
        }
        _ => {
            let all: Vec<ObjectId> = ["SW-Core", "SW-Etage1"].map(|name| id(window, name)).into();
            window.state_mut().session_mut().select_only(all);
            window.run();
            alt_enter(window);
        }
    }
    window.get_by_role_and_label(Role::TextInput, field).focus();
    window.run();
    settle(window);
    assert_eq!(focused(window).as_deref(), Some(field));
}

fn leave(window: &mut Window, way: Way) {
    let close = |window: &mut Window| {
        window.get_by_label("Fermer les propriétés").click();
        window.run();
    };
    match way {
        Way::Enter => key(window, Key::Enter),
        Way::EnterTwiceThenTab => {
            for own in [Key::Enter, Key::Enter, Key::Tab] {
                key(window, own);
            }
        }
        Way::Tab => key(window, Key::Tab),
        Way::ShiftTab => {
            window.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
            window.run();
        }
        Way::AltEnter => {
            window.key_press_modifiers(Modifiers::ALT, Key::Enter);
            window.run();
        }
        Way::ClickBeside => {
            let drawer = area(window, DRAWER);
            click(window, drawer.left_top() + vec2(-60.0, 300.0), Modifiers::NONE);
            window.run();
        }
        Way::OtherChoice => {
            let other = id(window, "PC-101");
            window.state_mut().session_mut().select(Some(other));
            window.run();
        }
        Way::OtherTab => {
            let has_tabs = window.query_all_by_role(Role::Tab).any(|tab| {
                let name = tab.accesskit_node().label().unwrap_or_default();
                name.starts_with("Réseau")
            });
            if has_tabs {
                tab(window, "Réseau");
            } else {
                close(window);
            }
        }
        Way::Close => close(window),
        Way::OtherPlan => {
            window.key_press_modifiers(Modifiers::COMMAND, Key::N);
            window.run();
            settle(window);
            window.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Tab);
            window.run();
        }
    }
    settle(window);
}

/// La table : chaque champ à valeurs différentes, chaque façon de valider, chaque façon de ne rien dire.
fn table(fields: &[&str]) {
    let mut wrong = Vec::new();
    for &field in fields {
        let mut window = wide();
        differing(&mut window);
        let before = document(&window);
        for way in WAYS {
            for blank in BLANKS {
                // Une virgule ne dit rien dans une liste ; ailleurs, c'est un texte comme un autre.
                let is_list = [TAGGED, TRUNK].contains(&field);
                if !is_list && !blank.trim().is_empty() {
                    continue;
                }
                window.state_mut().session_mut().select(None);
                // Tab a pu mener du tiroir au pied, où Entrée presserait un bouton : on repart du plan.
                window.ctx.memory_mut(|memory| {
                    if let Some(own) = memory.focused() {
                        memory.surrender_focus(own);
                    }
                });
                settle(&mut window);
                into(&mut window, field);
                letters(&mut window, blank);
                leave(&mut window, way);
                let now = document(&window);
                assert_eq!(now.title(), before.title(), "{field} {way:?} : le même schéma");
                if now != before {
                    wrong.push(format!("{field} {way:?} {blank:?}"));
                    put(&mut window, before.clone());
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn un_cable_aux_bouts_differents_valide_vide_n_efface_rien() {
    table(&[UNTAGGED, TAGGED]);
}

#[test]
fn des_ports_differents_valides_vides_n_effacent_rien() {
    table(&[ACCESS, TRUNK]);
}

#[test]
fn des_equipements_differents_valides_vides_n_effacent_rien() {
    table(&["Fabricant", "Site", "Salle", "Baie"]);
}

/// Entrée écrit toujours ce qui se dit, aux deux bouts, en un seul pas.
#[test]
fn un_champ_different_s_ecrit_encore_avec_entree() {
    for (field, text) in [
        (UNTAGGED, "20"),
        (TAGGED, "10"),
        (ACCESS, "20"),
        ("Salle", "Local C"),
    ] {
        let mut window = wide();
        differing(&mut window);
        let before = document(&window);
        into(&mut window, field);
        // Une espace d'abord, validée pour rien : le champ attend toujours.
        letters(&mut window, " ");
        key(&mut window, Key::Enter);
        assert_eq!(document(&window), before, "{field}");
        assert_eq!(focused(&window).as_deref(), Some(field));
        letters(&mut window, text);
        key(&mut window, Key::Enter);
        settle(&mut window);
        assert_ne!(document(&window), before, "{field}");
        undo(&mut window);
        assert_eq!(document(&window), before, "{field}");
    }
}

/// Un câble dont les bouts sont pareils se vide encore : ce que l'on efface se voit.
#[test]
fn des_bouts_pareils_se_vident_encore() {
    let mut window = wide();
    differing(&mut window);
    into(&mut window, UNTAGGED);
    letters(&mut window, "20");
    key(&mut window, Key::Enter);
    settle(&mut window);
    let same = document(&window);
    super::properties::retype(&mut window, "x");
    key(&mut window, Key::Backspace);
    key(&mut window, Key::Enter);
    settle(&mut window);
    assert_ne!(document(&window), same);
    undo(&mut window);
    assert_eq!(document(&window), same);
}
