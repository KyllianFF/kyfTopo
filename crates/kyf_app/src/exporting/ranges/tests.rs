use super::*;
use crate::exporting::table::Listing;
use crate::exporting::{Format, Made, Sight, Subject, Wish, make};
use crate::session::Session;
use kyf_model::{Device, Interface, ObjectId, Position, Vlan, VlanDetails, VlanId};

const SHOWN: Hidden = Hidden {
    names: false,
    addresses: false,
};

fn device(name: &str, address: &str) -> Device {
    let mut own = Device::new(ObjectId::new(name), "pc", name, Position::default());
    own.address = Some(address.to_owned()).filter(|own| !own.is_empty());
    own
}

fn document() -> Document {
    let mut port = Interface::new(ObjectId::new("eth0"), "eth0 de PC-Lyrane");
    port.address = Some("10.0.10.9/24".to_owned());
    let mut lyrane = device("PC-Lyrane", "");
    lyrane.interfaces.push(port);
    let devices = vec![
        lyrane,
        device("PC-Autre", "10.0.10.9/24"),
        device("PC-Six", "fd12:3456::7/64"),
        device("PC-Dhcp", "DHCP"),
        device("PC-Muet", ""),
    ];
    let vlan = Vlan {
        details: Some(Arc::new(VlanDetails {
            subnets: vec!["10.0.10.0/24".to_owned()],
            ..VlanDetails::default()
        })),
        ..Vlan::new(ObjectId::new("v"), VlanId::new(10).unwrap(), "=Bureaux")
    };
    Document::new("Siège", devices, Vec::new())
        .unwrap()
        .with_vlans(vec![vlan])
        .unwrap()
}

fn made(hidden: Hidden) -> Made {
    let subject = Subject {
        saving: Session::new(document()).saving(),
        name: "Siège".to_owned(),
    };
    let wish = Wish {
        listing: Listing::Addresses,
        ..Wish::new(Format::Csv, hidden)
    };
    make(&subject, wish, Sight::default(), &|| false).unwrap_or_else(|why| panic!("{why:?}"))
}

fn lines(made: &Made) -> Vec<String> {
    let text = String::from_utf8(made.bytes.to_vec()).unwrap();
    text.trim_start_matches('\u{feff}')
        .lines()
        .map(str::to_owned)
        .collect()
}

#[test]
fn une_ligne_par_adresse_prise() {
    let made = made(SHOWN);
    assert_eq!(
        lines(&made),
        [
            "VLAN;Nom;Plage;Passerelle;Adresse;Équipement;Port;Page",
            "10;'=Bureaux;10.0.10.0/24;;10.0.10.9;PC-Lyrane;eth0 de PC-Lyrane;Page 1",
            "10;'=Bureaux;10.0.10.0/24;;10.0.10.9;PC-Autre;;Page 1",
            ";;fd12:3456::/64;;fd12:3456::7;PC-Six;;Page 1",
        ]
    );
    assert_eq!((made.names, made.addresses, made.numbers), (3, 2, 0));
    assert!(made.changes[1].starts_with("2 équipements n'y sont pas"));
    assert!(made.changes[2].starts_with("1 adresse n'y est pas"));
    assert!(made.lacks.is_none());
    assert_eq!(
        made.stays,
        "Restent lisibles\u{a0}: le nom du fichier, les noms d'équipements, de ports et de VLAN, les numéros de VLAN, les adresses."
    );
}

/// Masqué, rien du vrai ne sort, et deux lignes de la même adresse se reconnaissent encore.
#[test]
fn les_noms_et_les_adresses_se_masquent() {
    let made = made(Hidden {
        names: true,
        addresses: true,
    });
    let lines = lines(&made);
    let text = lines.join("\n").to_lowercase();
    for value in ["lyrane", "pc-", "10.0.10", "fd12", "3456"] {
        assert!(!text.contains(value), "{value} : {text}");
    }
    let cell = |line: usize, column: usize| lines[line].split(';').nth(column).unwrap().to_owned();
    assert_eq!(cell(1, 4), cell(2, 4));
    assert_ne!(cell(1, 5), cell(2, 5));
    assert!(cell(1, 2).starts_with("Adresse "));
    assert!(made.left.is_empty(), "{:?}", made.left);
}
