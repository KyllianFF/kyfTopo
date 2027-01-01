//! Ce que vaut une saisie, et les phrases.

use crate::{device, document, id, link, play, port};
use kyf_app::details::{self, Field};
use kyf_app::session::{Refused, Session};
use kyf_app::texts;
use kyf_edit::{Command, Refusal, VlanSetting};
use kyf_model::{MAX_SHORT_TEXT, MAX_VLAN_RANGES};

fn office() -> Session {
    let devices = ["a", "b"].map(|name| device(name, vec![port("1", 0, None), port("2", 0, None)]));
    let links = vec![
        link("l", ("a", "1"), ("b", "1")),
        link("nu", ("a", "2"), ("b", "")),
    ];
    Session::new(document(devices.to_vec(), links, vec![]))
}

fn error(field: &Field, text: &str) -> String {
    field.command(&id("l"), text).unwrap_err().to_string()
}

#[test]
fn une_saisie_illisible_nomme_ce_qui_ne_va_pas() {
    for (text, phrase) in [
        ("10,20,abc", "« abc » n'est pas un numéro de VLAN."),
        ("10,4095", "4095 : un VLAN va de 1 à 4094."),
        ("0", "0 : un VLAN va de 1 à 4094."),
        ("99999999", "99999999 : un VLAN va de 1 à 4094."),
        ("5,30-10", "30-10 : la plage est à l'envers."),
        ("10-", "« 10- » n'est pas un numéro de VLAN."),
        ("+10", "« +10 » n'est pas un numéro de VLAN."),
        ("1-2-3", "« 1-2-3 » n'est pas un numéro de VLAN."),
    ] {
        assert_eq!(error(&Field::Tagged, text), phrase);
    }
    assert_eq!(error(&Field::Untagged, "4095"), "4095 : un VLAN va de 1 à 4094.");
    assert_eq!(
        error(&Field::Untagged, "10,20"),
        "« 10,20 » n'est pas un numéro de VLAN."
    );
    for text in ["0", "10000001", "-1", "1.5", "1 Gb/s", "99999999999999999999"] {
        assert_eq!(
            error(&Field::Speed, text),
            "Un nombre de 1 à 10\u{202f}000\u{202f}000.",
            "{text}"
        );
    }
}

#[test]
fn une_valeur_citee_est_propre_et_courte_et_ne_va_pas_au_journal() {
    let text = format!("10,\u{202e}{}", "secret".repeat(200_000));
    let phrase = error(&Field::Untagged, &text);
    assert!(phrase.chars().count() < 80 && phrase.contains("…") && !phrase.contains('\u{202e}'));
    let error = Field::Untagged.command(&id("l"), &text).unwrap_err();
    assert_eq!(format!("{error:?}"), "NotVlan");
    let text = "👨\u{200d}👩\u{200d}👧".repeat(30);
    let quoted = details::not_kept(&text);
    assert!(quoted.chars().count() <= 40 + "«  » n'a pas été gardé.".chars().count());
    assert!(!quoted.contains("\u{200d}…"));
    assert_eq!(details::not_kept("10,20,abc"), "« 10,20,abc » n'a pas été gardé.");
    assert_eq!(
        details::not_kept_read_only(" 10.0.0.5\n"),
        "« 10.0.0.5 » n'a pas été gardé : lecture seule."
    );
}

#[test]
fn une_liste_trop_longue_se_refuse() {
    let most = "1000-4094, ".repeat(MAX_VLAN_RANGES);
    assert!(Field::Tagged.command(&id("l"), &most).is_ok());
    assert_eq!(
        error(&Field::Tagged, &"1,".repeat(MAX_VLAN_RANGES + 1)),
        "500 numéros ou plages au plus."
    );
    assert_eq!(
        error(&Field::Tagged, &"1".repeat(1_000_000)),
        "5\u{202f}500 caractères au plus."
    );
}

#[test]
fn chaque_champ_ecrit_une_fois_puis_plus_rien() {
    for (field, object, text) in [
        (Field::Name, "a", " SW-Core "),
        (Field::Address, "a", "10.0.0.1/24"),
        (Field::PortAddress(id("2")), "a", "DHCP"),
        (Field::Speed, "l", "10 000"),
        (Field::Untagged, "l", " 10 "),
        (Field::Tagged, "l", "10,20,30-40"),
    ] {
        let mut session = office();
        let before = session.document().clone();
        let command = field.command(&id(object), text).unwrap();
        play(&mut session, &command);
        assert_eq!(session.play(&command), Ok(None), "{field:?}");
        assert!(session.undo().unwrap() && !session.can_undo());
        assert_eq!(session.document(), &before);
        // Vider un champ vide ne fait rien ; seul un nom se refuse.
        let empty = session.play(&field.command(&id(object), " ").unwrap());
        if field == Field::Name {
            assert_eq!(empty, Err(Refused::Command(Refusal::EmptyName)));
        } else {
            assert_eq!(empty, Ok(None), "{field:?}");
        }
        assert!(!field.label().is_empty() && text.len() < field.most());
    }
}

/// Le même numéro deux fois, ou une plage dans une autre : la liste s'écrit rangée. Une liste sans répétition reste telle quelle.
#[test]
fn une_liste_qui_se_repete_se_range() {
    for (text, written) in [
        ("10,10,9-11", "9-11"),
        ("20;10 10", "10,20"),
        ("1-5,3-8,8-9,30", "1-9,30"),
        ("10,11,12", "10,11,12"),
        ("30,10-20", "30,10-20"),
    ] {
        let Command::SetLinkVlans {
            setting: VlanSetting::Tagged(Some(list)),
            ..
        } = Field::Tagged.command(&id("l"), text).unwrap()
        else {
            unreachable!("{text}");
        };
        assert_eq!(list.to_string(), written, "{text}");
    }
}

#[test]
fn chaque_refus_a_sa_phrase() {
    let mut session = office();
    let mut refused = |command: &Command| {
        let before = session.document().clone();
        let refused = session.play(command).unwrap_err();
        assert_eq!(session.document(), &before);
        texts::refused(&refused).to_string()
    };
    let rename = |name: &str| Command::RenamePort {
        device: id("a"),
        port: id("1"),
        name: name.to_owned(),
    };
    let long = "n".repeat(MAX_SHORT_TEXT + 1);
    let address = Field::Address.command(&id("a"), &long).unwrap();
    let vlans = Field::Untagged.command(&id("nu"), "10").unwrap();
    assert_eq!(refused(&address), "80 caractères au plus.");
    assert_eq!(refused(&rename("")), "Un port doit avoir un nom.");
    assert_eq!(refused(&rename(&long)), "Un nom de port a 80 caractères au plus.");
    assert_eq!(refused(&vlans), details::NO_PORT);
    let remove = Command::RemovePort {
        device: id("a"),
        port: id("1"),
    };
    assert_eq!(refused(&remove), "Relié à b : retirez d'abord le câble.");
    let named = Field::NewVlan(kyf_model::VlanId::MIN, None).command(&id("a"), &long);
    assert_eq!(
        refused(&named.unwrap()),
        "Un nom de VLAN a 80 caractères au plus."
    );
    let taken = |port: Option<&str>| {
        let port = port.map(str::to_owned);
        details::refusal(&Refusal::AddressTaken { port }).unwrap()
    };
    assert_eq!(taken(Some("1/2")), "Le port 1/2 a déjà une adresse.");
    assert_eq!(taken(Some("")), "Le port sans nom a déjà une adresse.");
    assert_eq!(taken(None), "Il y a déjà une adresse de gestion.");
    assert_eq!(details::refusal(&Refusal::SamePort), None);
}

#[test]
fn plusieurs_objets_choisis_se_comptent() {
    for ((devices, cables), title) in [
        ((3, 0), "3 équipements"),
        ((0, 2), "2 câbles"),
        ((3, 2), "5 éléments"),
        ((1, 1), "2 éléments"),
    ] {
        assert_eq!(details::several(devices, cables), title);
    }
    assert_eq!(details::remove_address("1/24"), "Retirer l'adresse de 1/24");
}
