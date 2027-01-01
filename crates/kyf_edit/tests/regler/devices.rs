//! La taille, le verrou et les adresses.

use crate::{done, id, idle, ids, office, port, refused};
use kyf_edit::{Command, DeviceSetting, Refusal};
use kyf_model::{DeviceSize, MAX_SHORT_TEXT};

fn set(objects: &str, setting: DeviceSetting) -> Command {
    Command::SetDevice {
        objects: ids(objects),
        setting,
    }
}

fn address(device: &str, port: &str, text: &str) -> Command {
    Command::SetAddress {
        device: id(device),
        port: (!port.is_empty()).then(|| id(port)),
        address: text.to_owned(),
    }
}

fn moved(from: &str, to: &str) -> Command {
    let port = |name: &str| (!name.is_empty()).then(|| id(name));
    Command::MoveAddress {
        device: id("a"),
        from: port(from),
        to: port(to),
    }
}

#[test]
fn la_taille_et_le_verrou_se_reglent_meme_sous_verrou() {
    let start = office();
    let large = done(&start, &set("b", DeviceSetting::Size(DeviceSize::Large)));
    assert_eq!(large.devices()[1].size, DeviceSize::Large);
    assert!(large.devices()[1].locked);
    assert!(!done(&start, &set("b", DeviceSetting::Locked(false))).devices()[1].locked);
    // Un câble choisi avec eux ne gêne pas, et un seul pas les règle tous.
    let all = done(&start, &set("a l1 c b", DeviceSetting::Locked(true)));
    assert!(all.devices().iter().all(|device| device.locked));
    assert_eq!(all.links(), start.links());
    idle(&start, &set("a l1", DeviceSetting::Size(DeviceSize::Normal)));
    assert_eq!(
        refused(&start, &set("a z", DeviceSetting::Locked(true))),
        Refusal::UnknownObject(id("z"))
    );
}

#[test]
fn une_adresse_s_ajoute_se_change_et_se_retire() {
    let start = office();
    for holder in ["", "p2"] {
        let read = |document: &kyf_model::Document| {
            let own = document.devices()[1].address.clone();
            if holder.is_empty() {
                own
            } else {
                port(document, "b", holder).address.clone()
            }
        };
        // Ce qui n'est pas une adresse se garde aussi.
        let mut now = start.clone();
        for (typed, kept) in [
            ("10.0.0.1/24", "10.0.0.1/24"),
            (" \u{202e}10.0.0.2\u{200b}\r\n", "10.0.0.2"),
            ("DHCP", "DHCP"),
            ("vers\tla cave", "vers la cave"),
            (&"é".repeat(MAX_SHORT_TEXT), &"é".repeat(MAX_SHORT_TEXT)),
        ] {
            now = done(&now, &address("b", holder, typed));
            assert_eq!(read(&now).as_deref(), Some(kept));
        }
        idle(
            &now,
            &address("b", holder, &format!("  {}", "é".repeat(MAX_SHORT_TEXT))),
        );
        assert_eq!(
            refused(&now, &address("b", holder, &"é".repeat(MAX_SHORT_TEXT + 1))),
            Refusal::AddressTooLong
        );
        // Vide, elle s'en va : une adresse vide cacherait celle d'un port.
        for blank in ["", " \t", "\u{200b}\u{202e}"] {
            assert_eq!(done(&now, &address("b", holder, blank)), start);
            idle(&start, &address("b", holder, blank));
        }
    }
    assert_eq!(
        refused(&start, &address("a", "p9", "10.0.0.1")),
        Refusal::UnknownPort {
            device: id("a"),
            port: id("p9")
        }
    );
    assert_eq!(
        refused(&start, &address("l1", "", "10.0.0.1")),
        Refusal::UnknownObject(id("l1"))
    );
}

/// Une adresse vide ou blanche, telle qu'un fichier peut l'écrire.
#[test]
fn une_adresse_blanche_ne_compte_pas() {
    for blank in ["", "  ", "\u{200b}"] {
        let mut devices = office().devices().to_vec();
        devices[0].address = Some(blank.to_owned());
        devices[0].interfaces[0].address = Some(blank.to_owned());
        devices[0].interfaces[1].address = Some("10.0.0.1".to_owned());
        let start = kyf_model::Document::new("Vieux", devices, vec![]).unwrap();
        // La vider l'enlève pour de bon.
        let next = done(&start, &address("a", "", ""));
        assert_eq!(next.devices()[0].shown_address(), Some(blank));
        let next = done(&next, &address("a", "p1", " "));
        assert_eq!(next.devices()[0].shown_address(), Some("10.0.0.1"));
        // Elle ne se donne pas, et ne tient pas la place d'une autre.
        idle(&start, &moved("p1", "p3"));
        idle(&start, &moved("p1", "p2"));
        for holder in ["", "p1"] {
            done(&start, &moved("p2", holder));
        }
    }
}

#[test]
fn une_adresse_change_de_port_sans_en_ecraser_une_autre() {
    let start = done(&office(), &address("a", "p1", "10.0.0.1"));
    let next = done(&start, &moved("p1", "p2"));
    assert_eq!(port(&next, "a", "p1").address, None);
    assert_eq!(port(&next, "a", "p2").address.as_deref(), Some("10.0.0.1"));
    let own = done(&next, &moved("p2", ""));
    assert_eq!(own.devices()[0].address.as_deref(), Some("10.0.0.1"));
    assert_eq!(done(&own, &moved("", "p1")), start);
    // Sur place, ou sans adresse à donner.
    idle(&start, &moved("p1", "p1"));
    idle(&start, &moved("p3", "p1"));
    let both = done(&start, &address("a", "", "10.0.0.9"));
    assert_eq!(
        refused(&both, &moved("p1", "")),
        Refusal::AddressTaken { port: None }
    );
    let taken = Refusal::AddressTaken {
        port: Some("p1".to_owned()),
    };
    assert_eq!(refused(&both, &moved("", "p1")), taken);
    assert_eq!(taken.to_string(), "EDT-021 : port p1, déjà une adresse");
}
