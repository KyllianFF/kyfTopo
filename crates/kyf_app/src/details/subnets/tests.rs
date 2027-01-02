use super::*;
use crate::addressing::texts::warnings;
use kyf_model::{ObjectId, Vlan, VlanDetails, noted};

fn vlan(number: u16) -> VlanId {
    VlanId::new(number).unwrap()
}

/// Un schéma dont les VLAN ont ces sous-réseaux.
fn document(vlans: &[(u16, &[&str])]) -> Document {
    let vlans = vlans.iter().enumerate().map(|(rank, (number, subnets))| Vlan {
        id: ObjectId::new(format!("v{rank}")),
        number: vlan(*number),
        name: String::new(),
        color: None,
        details: noted(VlanDetails {
            subnets: subnets.iter().map(|text| (*text).to_owned()).collect(),
            ..VlanDetails::default()
        }),
    });
    let document = Document::new("Essai", Vec::new(), Vec::new()).unwrap();
    document.with_vlans(vlans.collect()).unwrap()
}

fn notes_of(all: &[&str]) -> Vec<String> {
    subnets(&document(&[(30, all)]), vlan(30)).notes
}

#[test]
fn une_virgule_separe_et_rien_ne_se_corrige() {
    let none: [&str; 0] = [];
    for (text, wanted) in [
        ("10.0.30.0/24", &["10.0.30.0/24"][..]),
        (
            " 10.0.30.0/24,2001:db8:30::/64 , ",
            &["10.0.30.0/24", "2001:db8:30::/64"],
        ),
        ("10.0.30.5/24; DHCP", &["10.0.30.5/24", "DHCP"]),
        ("10.0.30.0 255.255.255.0", &["10.0.30.0 255.255.255.0"]),
        (" , ;", &none),
        // Entre parenthèses, une virgule ne sépare rien ; une parenthèse jamais fermée n'en est pas une.
        (
            "10.0.20.0/24 (bureaux, wifi), 10.0.30.0/24 (a; (b, c))",
            &["10.0.20.0/24 (bureaux, wifi)", "10.0.30.0/24 (a; (b, c))"],
        ),
        (
            "10.0.20.0/24 (bureaux, 10.0.30.0/24 (x, y)",
            &["10.0.20.0/24 (bureaux", "10.0.30.0/24 (x, y)"],
        ),
        ("10.0.20.0/24), 10.0.30.0/24", &["10.0.20.0/24)", "10.0.30.0/24"]),
        // Une ligne par sous-réseau, comme un tableur les copie.
        (
            "10.0.20.0/24\r\n10.0.30.0/24,\n\n10.0.40.0/24\n",
            &["10.0.20.0/24", "10.0.30.0/24", "10.0.40.0/24"],
        ),
        ("10.0.20.0/24 (bureaux\nwifi)", &["10.0.20.0/24 (bureaux wifi)"]),
        ("", &none),
    ] {
        let wanted = wanted.iter().map(|own| (*own).to_owned()).collect();
        assert_eq!(subnets_change(text), VlanChange::Subnets(wanted), "{text}");
    }
    // Ce que le champ montre s'écrit pareil.
    let all = ["10.0.30.5/24", "2001:db8:30::/64", "étage 2"];
    let own = subnets(&document(&[(30, &all)]), vlan(30));
    assert_eq!(own.text, "10.0.30.5/24, 2001:db8:30::/64, étage 2");
    let same = all.map(ToOwned::to_owned).to_vec();
    assert_eq!(subnets_change(&own.text), VlanChange::Subnets(same));
    assert_eq!(subnets(&document(&[]), vlan(30)), SubnetField::default());
}

/// Le champ n'a qu'une ligne : ce qui s'y colle y garde ses séparations.
#[test]
fn des_lignes_collees_se_separent() {
    for (text, wanted) in [
        ("10.0.20.0/24", "10.0.20.0/24"),
        (" wifi , ", " wifi , "),
        ("10.0.20.0/24\r\n10.0.30.0/24", "10.0.20.0/24, 10.0.30.0/24"),
        (
            "10.0.20.0/24,\n\r\n10.0.30.0/24;\r10.0.40.0/24",
            "10.0.20.0/24, 10.0.30.0/24; 10.0.40.0/24",
        ),
        // Il y a peut-être déjà un texte avant, ou après.
        ("\n10.0.20.0/24\n", ", 10.0.20.0/24, "),
    ] {
        assert_eq!(pasted_subnets(text), wanted);
    }
}

#[test]
fn ce_qui_ne_compte_pas_se_dit() {
    for (text, wanted) in [
        ("10.0.30.0/24", None),
        ("2001:DB8:30:0::/64", None),
        ("10.0.30.0 255.255.255.0", None),
        ("10.0.30.5/24", Some("10.0.30.5/24 compte pour 10.0.30.0/24.")),
        (
            "2001:db8:30::1/64",
            Some("2001:db8:30::1/64 compte pour 2001:db8:30::/64."),
        ),
        (
            "10.0.30.0",
            Some("« 10.0.30.0 » n'a pas de masque : il ne compte pas dans l'adressage."),
        ),
        (
            "DHCP",
            Some("« DHCP » n'est pas un sous-réseau : il ne compte pas dans l'adressage."),
        ),
        (
            "10.0.30.0/33",
            Some("« 10.0.30.0/33 » : ce masque n'existe pas. Il ne compte pas dans l'adressage."),
        ),
        (
            "2001:db8::/129",
            Some("« 2001:db8::/129 » : ce masque n'existe pas. Il ne compte pas dans l'adressage."),
        ),
    ] {
        assert_eq!(notes_of(&[text]), Vec::from_iter(wanted), "{text}");
        // La même chose que l'adressage : il ne compte pas, et lui seul.
        let counted = Addressing::new(&Arc::new(document(&[(30, &[text])])));
        let is_out = wanted.is_some_and(|told| told.ends_with("l'adressage."));
        assert_eq!(counted.ranges.is_empty(), is_out, "{text}");
        assert_eq!(counted.uncounted.len(), usize::from(is_out), "{text}");
    }
    assert_eq!(
        notes_of(&["10.0.30.0/24", "10.0.30.0/24", "10.0.30.9/24"]),
        ["10.0.30.0/24 est écrit plusieurs fois."]
    );
    let all = notes_of(&["a", "b", "c", "d"]);
    assert_eq!(all.len(), 4, "quatre se disent : en compter une seule n'aide pas");
    let all = notes_of(&["a", "b", "c", "d", "e"]);
    assert_eq!((all.len(), &*all[3]), (4, "Et 2 autres remarques."));
}

/// Un chevauchement est un avis, le même que celui de l'adressage.
#[test]
fn un_chevauchement_se_dit_comme_dans_l_adressage() {
    let vlans: [(u16, &[&str]); 6] = [
        (10, &["10.0.0.0/16"]),
        (20, &["10.0.20.0/24"]),
        (30, &["10.0.20.0/24", "2001:db8::/32"]),
        (40, &["192.168.0.0/16", "192.168.4.0/24"]),
        (50, &["2001:db9::/32"]),
        (60, &["10.1.0.0/16", "étage"]),
    ];
    let document = document(&vlans);
    let notes = |own| subnets(&document, vlan(own)).notes;
    assert_eq!(
        notes(10),
        ["10.0.0.0/16 chevauche 10.0.20.0/24, du VLAN 20. Une autre aussi la chevauche."]
    );
    assert_eq!(
        notes(20),
        ["10.0.20.0/24 est aussi une plage du VLAN 30. Une autre aussi la chevauche."]
    );
    assert_eq!(
        notes(30),
        ["10.0.20.0/24 est aussi une plage du VLAN 20. Une autre aussi la chevauche."]
    );
    assert_eq!(
        notes(40),
        [
            "192.168.0.0/16 chevauche 192.168.4.0/24, du même VLAN.",
            "192.168.4.0/24 chevauche 192.168.0.0/16, du même VLAN."
        ]
    );
    assert!(notes(50).is_empty());
    let whole = Addressing::new(&Arc::new(document.clone()));
    for (own, _) in vlans {
        let ranges = whole.ranges.iter();
        let ranges = ranges.filter(|range| range.vlan.as_ref().unwrap().number == vlan(own));
        let told = ranges.flat_map(|range| warnings(&whole, range));
        let told = told.filter(|text| text.starts_with("Chevauche")).count();
        let same = notes(own).iter().filter(|text| !text.contains('«')).count();
        assert_eq!(same, told, "VLAN {own}");
    }
}

#[test]
fn l_adressage_vide_ouvre_le_vlan_ou_ecrire() {
    assert_eq!(first_to_note(&document(&[])), None);
    assert_eq!(first_to_note(&document(&[(30, &[]), (10, &[])])), Some(vlan(10)));
    assert_eq!(
        first_to_note(&document(&[(10, &[]), (30, &["DHCP"])])),
        Some(vlan(30))
    );
}
