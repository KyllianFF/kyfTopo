use super::*;
use crate::details::Field;
use kyf_edit::{Command, Detail};
use kyf_model::{DeviceDetails, Position, noted};

fn id(text: &str) -> ObjectId {
    ObjectId::new(text)
}

fn device(name: &str, details: DeviceDetails) -> Device {
    Device {
        details: noted(details),
        ..Device::new(id(name), "switch", name, Position::default())
    }
}

fn office(devices: Vec<Device>) -> Document {
    Document::new("Atelier", devices, Vec::new()).unwrap()
}

fn by(vendor: &str) -> DeviceDetails {
    DeviceDetails {
        vendor: vendor.to_owned(),
        ..DeviceDetails::default()
    }
}

fn day(text: &str) -> Day {
    Day::read(text).unwrap()
}

#[test]
fn les_valeurs_deja_ecrites_viennent_de_la_plus_frequente() {
    let vendors = [
        "Citrix",
        "Cisco",
        "",
        "Cisco",
        "Hewlett Packard",
        "CISCO",
        " Cisco ",
    ];
    let devices = vendors.iter().enumerate();
    let devices = devices.map(|(rank, vendor)| device(&format!("d{rank}"), by(vendor)));
    let document = office(devices.collect());
    let shown = |known: &[Known]| -> Vec<String> {
        let all = known.iter().map(|one| format!("{} {}", one.value, one.times));
        all.collect()
    };
    let all = known(&document, DeviceText::Vendor, &[]);
    let counts = [
        "Cisco 3 fois",
        "CISCO 1 fois",
        "Citrix 1 fois",
        "Hewlett Packard 1 fois",
    ];
    assert_eq!(shown(&all), counts);
    // Celui que l'on règle ne se propose pas sa propre valeur.
    let others = known(&document, DeviceText::Vendor, &[id("d0"), id("d1")]);
    assert_eq!(
        shown(&others),
        ["Cisco 2 fois", "CISCO 1 fois", "Hewlett Packard 1 fois"]
    );

    let values = |typed: &str| -> Vec<&str> {
        let found = proposed(&all, typed);
        found.iter().map(|one| &*one.value).collect()
    };
    assert_eq!(values("ci"), ["Cisco", "CISCO", "Citrix"]);
    assert_eq!(values("pack"), ["Hewlett Packard"]);
    assert_eq!(values("isco"), [""; 0]);
    assert_eq!(values("Citrix"), [""; 0], "rien de plus à reprendre");
    assert_eq!(values("citrix"), ["Citrix"]);
    assert_eq!(values("").len(), 4);
    assert_eq!(
        proposals_said(3, all.first()),
        "3 valeurs déjà écrites, Cisco, 3 fois"
    );
    assert_eq!(proposals_said(0, None), "");
}

#[test]
fn un_numero_en_double_nomme_l_autre() {
    let numbered = |serial: &str, tag: &str| DeviceDetails {
        serial: serial.to_owned(),
        asset_tag: tag.to_owned(),
        ..DeviceDetails::default()
    };
    let document = office(vec![
        device("SW-1", numbered("FCW-000 1", "RES-1")),
        device("SW-2", numbered(" fcw-000 1", "N/A")),
        device("SW-3", numbered("FCW-000 1", "N/A")),
        device("SW-4", numbered("", "RES-2")),
    ]);
    let said = |name: &str, text| {
        let found = also_numbered(&document, &id(name), text);
        found.map(|(first, parts)| (first.as_str().to_owned(), parts.concat()))
    };
    assert_eq!(
        said("SW-2", DeviceText::Serial),
        Some(("SW-1".to_owned(), "Aussi sur SW-1 et 1 autre.".to_owned()))
    );
    assert_eq!(said("SW-4", DeviceText::Serial), None);
    assert_eq!(
        said("SW-2", DeviceText::AssetTag),
        None,
        "« N/A » n'est pas un numéro"
    );
    assert_eq!(said("SW-1", DeviceText::Vendor), None);
}

#[test]
fn une_garantie_finie_se_dit_sans_rien_bloquer() {
    let today = day("01/01/2027");
    for (end, said) in [
        ("01/01/2027", None),
        ("02/01/2027", None),
        ("3 ans", None),
        ("", None),
        ("31/12/2026", Some("hier")),
        ("30/12/2026", Some("2 jours")),
        ("02/12/2026", Some("30 jours")),
        ("01/12/2026", Some("1 mois")),
        ("30/09/2026", Some("3 mois")),
        ("2026-09-30", Some("3 mois")),
        ("02/01/2026", Some("11 mois")),
        ("01/01/2026", Some("1 an")),
        ("02/01/2025", Some("1 an")),
        ("31/12/2020", Some("6 ans")),
    ] {
        let said = said.map(|since| format!("Terminée depuis {since}."));
        assert_eq!(ended(end, today), said, "{end}");
    }
    // Le 29 février compte une fois tous les quatre ans.
    assert_eq!(day("01/03/2028").rank() - day("28/02/2028").rank(), 2);
    assert_eq!(day("01/03/2027").rank() - day("28/02/2027").rank(), 1);
    assert_eq!(day("01/01/2027").rank() - day("31/12/2026").rank(), 1);
}

#[test]
fn une_date_s_ecrit_de_plusieurs_facons_et_se_garde_d_une_seule() {
    let field = Field::Detail(DeviceText::Warranty);
    let kept = |text: &str| match field.command(&id("a"), text) {
        Ok(Command::SetDetail {
            detail: Detail::Text(DeviceText::Warranty, text),
            ..
        }) => Ok(text),
        Ok(other) => panic!("{other:?}"),
        Err(why) => Err(why.to_string()),
    };
    for text in ["30/09/2028", " 30-9-2028", "30.09.28", "2028-09-30", "30 9 2028"] {
        assert_eq!(kept(text), Ok("30/09/2028".to_owned()), "{text}");
    }
    assert_eq!(kept("  "), Ok("  ".to_owned()), "vidée, elle n'est plus dite");
    for text in [
        "bientôt",
        "30/09",
        "09/2028",
        "30/09/2028/1",
        "3/4/123456",
        "+1/09/2028",
    ] {
        assert_eq!(kept(text), Err("Une date : jj/mm/aaaa.".to_owned()), "{text}");
    }
    for text in ["31/02/2027", "29/02/2027", "0/1/2027", "1/13/2027", "01/01/0000"] {
        assert_eq!(kept(text), Err(format!("Le {text} n'existe pas.")), "{text}");
    }
    assert!(kept("29/02/2028").is_ok());
}

#[test]
fn plusieurs_equipements_disent_ce_qu_ils_ont_en_commun() {
    let own = |room: &str, status| DeviceDetails {
        status,
        site: "Siège".to_owned(),
        room: room.to_owned(),
        ..by("Cisco")
    };
    let rooms = [
        "Local A", "Local B", "Local A", "Local C", "Local D", "Local E", "",
    ];
    let devices = rooms.iter().enumerate();
    let devices = devices.map(|(rank, room)| device(&format!("d{rank}"), own(room, Status::Planned)));
    let document = office(devices.collect());
    let some: Vec<ObjectId> = ["d0", "d2"].map(id).to_vec();
    let all: Vec<ObjectId> = document
        .devices()
        .iter()
        .map(|device| device.id.clone())
        .collect();

    let found = together(&document, &some);
    assert_eq!(
        (found.status, found.criticality),
        (Some(Status::Planned), Some(None))
    );
    let texts = found.texts.map(|(common, note)| {
        assert_eq!(note, None);
        common.unwrap()
    });
    assert_eq!(texts, ["Cisco", "Siège", "Local A", ""]);

    let [_, _, (room, note), _] = together(&document, &all).texts;
    assert_eq!(room, None);
    assert_eq!(
        note.unwrap(),
        "Salle : Local A, Local B, Local C et 2 autres ; vide pour 1."
    );
    let mixed = office(vec![
        device("a", own("", Status::Active)),
        device("b", DeviceDetails::default()),
    ]);
    let found = together(&mixed, &[id("a"), id("b")]);
    assert_eq!(found.status, Some(Status::Active));
    assert_eq!(
        found.texts[0],
        (None, Some("Fabricant : Cisco ; vide pour 1.".to_owned()))
    );
}

#[test]
fn chaque_statut_et_chaque_criticite_a_un_nom() {
    for (status, name) in STATUSES {
        assert_eq!(status_name(status), name);
    }
    for (criticality, name) in CRITICALITIES {
        assert_eq!(criticality_name(criticality), name);
    }
}

/// L'exemple de la passerelle n'est jamais l'adresse de l'équipement.
#[test]
fn l_exemple_de_la_passerelle_n_est_pas_sa_propre_adresse() {
    let hint_of = |address: Option<&str>, changes| {
        let mut own = device("sw", DeviceDetails::default());
        own.address = address.map(str::to_owned);
        gateway_hint(&own, changes)
    };
    for own in ["10.0.99.1/24", " 10.0.99.1 "] {
        assert_eq!(hint_of(Some(own), true), "Exemple : 10.0.99.254", "{own}");
        assert_eq!(hint_of(Some(own), false), "Aucune");
    }
    for other in [None, Some("10.0.99.12/24"), Some("110.0.99.1"), Some("à voir")] {
        assert_eq!(hint_of(other, true), "Exemple : 10.0.99.1", "{other:?}");
    }
}
