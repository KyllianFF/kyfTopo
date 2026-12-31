use super::*;
use kyf_model::Position;

const BOTH: Hidden = Hidden {
    names: true,
    addresses: true,
};
const NAMES: Hidden = Hidden {
    names: true,
    addresses: false,
};
const ADDRESSES: Hidden = Hidden {
    names: false,
    addresses: true,
};

/// Un schéma de ces équipements : nom, adresse.
fn plan(title: &str, devices: &[(&str, &str)]) -> Document {
    let devices = devices.iter().enumerate().map(|(rank, (name, address))| {
        let id = ObjectId::new(format!("o{rank}"));
        let mut device = Device::new(id, "switch", *name, Position::default());
        device.address = (!address.is_empty()).then(|| (*address).to_owned());
        device
    });
    Document::new(title, devices.collect(), Vec::new()).unwrap()
}

#[test]
fn un_nom_se_remplace_entier_et_sans_tenir_compte_de_la_casse() {
    let document = plan("", &[("SW-Cœur", ""), ("PC-1", ""), ("Pare-feu Été", "")]);
    let mut mask = Mask::new(&document, NAMES);
    for (text, wanted) in [
        ("vers sw-cœur", "vers Équipement 1"),
        ("SW-CŒUR/Gi0/1", "Équipement 1/Gi0/1"),
        ("PC-1, PC-10", "Équipement 2, PC-10"),
        ("uplink_pc-1_a", "uplink_Équipement 2_a"),
        ("PARE-FEU  ETE", "Équipement 3"),
        ("rien à cacher", "rien à cacher"),
    ] {
        assert_eq!(mask.text(text), wanted, "{text}");
    }
}

#[test]
fn le_plus_long_nom_passe_en_premier() {
    let document = plan("", &[("SW-1", ""), ("SW-1-A", "")]);
    let mut mask = Mask::new(&document, NAMES);
    assert_eq!(mask.text("SW-1-A puis SW-1"), "Équipement 2 puis Équipement 1");
}

/// « SW » n'abîme pas « SWITCH », et ce qui reste lisible est dit.
#[test]
fn un_nom_court_ou_courant_ne_se_remplace_pas_ailleurs_et_se_dit() {
    let document = plan(
        "SWITCH, SW et port 1",
        &[("SW", ""), ("Port", ""), ("1", ""), ("Core", "")],
    );
    let mut mask = Mask::new(&document, NAMES);
    let masked = mask.document(&document).unwrap();
    assert_eq!(masked.title(), "SWITCH, SW et port 1");
    let names: Vec<&str> = masked.devices().iter().map(|device| &*device.name).collect();
    assert_eq!(
        names,
        ["Équipement 1", "Équipement 2", "Équipement 3", "Équipement 4"]
    );
    let left: Vec<_> = mask.left().into_iter().map(|one| (one.name, one.count)).collect();
    assert_eq!(
        left,
        [("1".to_owned(), 1), ("Port".to_owned(), 1), ("SW".to_owned(), 1)]
    );
}

#[test]
fn un_nom_pris_dans_un_mot_plus_long_se_dit() {
    let document = plan("", &[("SW-Core", "")]);
    let mut mask = Mask::new(&document, NAMES);
    assert_eq!(mask.text("SW-Core2 et SW-Core"), "SW-Core2 et Équipement 1");
    let left = mask.left();
    assert_eq!(left.len(), 1);
    assert_eq!(
        (&*left[0].name, &*left[0].example),
        ("SW-Core", "SW-Core2 et Équipement 1")
    );
    // Rien de cela dans un journal.
    assert!(!format!("{left:?}").contains("Core"));
}

#[test]
fn la_meme_valeur_a_le_meme_remplacant() {
    let document = plan(
        "",
        &[("SW", "10.0.0.1/24"), ("sw", "10.0.0.2"), ("PC", "010.0.0.1")],
    );
    let mut mask = Mask::new(&document, BOTH);
    let masked = mask.document(&document).unwrap();
    let all: Vec<_> = masked
        .devices()
        .iter()
        .map(|device| (&*device.name, device.address.as_deref().unwrap()))
        .collect();
    assert_eq!(
        all,
        [
            ("Équipement 1", "Adresse 1"),
            ("Équipement 1", "Adresse 2"),
            ("Équipement 2", "Adresse 1")
        ]
    );
}

#[test]
fn une_adresse_se_reconnait_dans_toutes_ses_ecritures() {
    let document = plan(
        "",
        &[("A", "10.0.99.1/24"), ("B", "2001:db8::a:1"), ("C", "dhcp")],
    );
    let mut mask = Mask::new(&document, ADDRESSES);
    for (text, wanted) in [
        ("10.0.99.1", "Adresse 1"),
        ("via 10.0.99.1/24.", "via Adresse 1."),
        ("10.0.99.1/255.255.255.0", "Adresse 1"),
        ("010.000.099.001", "Adresse 1"),
        ("ip-10-0-99-1", "ip-Adresse 1"),
        ("Gi1_10_0_99_1", "Gi1_Adresse 1"),
        ("[2001:0DB8:0000:0000:0000:0000:000A:0001]", "[Adresse 2]"),
        ("2001:db8:0:0::A:1/64", "Adresse 2"),
        ("::ffff:10.0.99.1", "Adresse 1"),
        // « dhcp » n'est l'adresse de personne : il se remplace dans son champ seulement.
        ("dhcp", "dhcp"),
        // Une adresse que personne n'a n'en dit pas moins le réseau.
        ("LAN 10.0.99.0/24", "LAN Adresse 4"),
        ("LAN 10.0.99.x", "LAN Adresse 4"),
        ("version 2.10.5", "version 2.10.5"),
        ("00:1a:2b:3c:4d:5e", "00:1a:2b:3c:4d:5e"),
        ("14:30", "14:30"),
    ] {
        assert_eq!(mask.text(text), wanted, "{text}");
    }
}

#[test]
fn sans_rien_masquer_le_schema_ne_change_pas() {
    let document = plan("SW  10.0.0.1", &[("SW", "10.0.0.1")]);
    let mut mask = Mask::new(&document, Hidden::default());
    assert_eq!(mask.document(&document).unwrap(), document);
}
