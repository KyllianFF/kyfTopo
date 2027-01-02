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
    made_of(document(), hidden)
}

fn made_of(document: Document, hidden: Hidden) -> Made {
    let subject = Subject {
        saving: Session::new(document).saving(),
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

/// Les zones, les notes et les relations n'y sont pas, comme dans le tableau des équipements : il le dit aussi.
#[test]
fn ce_que_le_plan_a_de_plus_se_dit_perdu() {
    use kyf_model::{Area, Extent, Note, NoteKind, Relation, RelationKind};
    let size = Extent {
        width: 200.0,
        height: 100.0,
    };
    let (area, note) = (
        Area::new(ObjectId::new("z"), Position::default(), size),
        Note::new(ObjectId::new("n"), NoteKind::Info, "Réservé", Position::default()),
    );
    let ends = ["PC-Lyrane", "PC-Autre"].map(ObjectId::new);
    let [a, b] = ends;
    let relation = Relation::new(ObjectId::new("r"), RelationKind::Dependency, a, b);
    let full = document().with_areas(vec![area]).unwrap();
    let noted = full.with_notes(vec![note]).unwrap();
    let all = noted.clone().with_relations(vec![relation]).unwrap();
    for (document, said) in [
        (noted, "sans zones ni notes du plan"),
        (all, "sans zones, notes du plan ni relations entre équipements"),
    ] {
        let lacks = made_of(document, SHOWN).lacks.map(|own| own.whole);
        assert_eq!(lacks.as_deref(), Some(said));
    }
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

/// Un VLAN qui a la plage d'un autre, ou une plage vide, garde sa ligne : sans elle, rien ne dirait qu'il existe.
#[test]
fn une_plage_sans_ligne_a_elle_en_garde_une() {
    let vlan = |number: u16, name: &str, subnet: &str| Vlan {
        details: kyf_model::noted(VlanDetails {
            subnets: vec![subnet.to_owned()],
            ..VlanDetails::default()
        }),
        ..Vlan::new(
            ObjectId::new(format!("v{number}")),
            VlanId::new(number).unwrap(),
            name,
        )
    };
    let devices = vec![device("PC-1", "10.0.10.9/24"), device("PC-2", "10.0.10.10 (VIP)")];
    let vlans = vec![
        vlan(10, "Bureaux", "10.0.10.0/24"),
        vlan(11, "Jumeau", "10.0.10.0/24"),
        vlan(12, "Vide", "10.0.12.0/24"),
    ];
    let document = Document::new("Siège", devices, Vec::new()).unwrap();
    let made = made_of(document.with_vlans(vlans).unwrap(), SHOWN);
    assert_eq!(
        lines(&made)[1..],
        [
            "10;Bureaux;10.0.10.0/24;;10.0.10.9;PC-1;;Page 1",
            "10;Bureaux;10.0.10.0/24;;10.0.10.10;PC-2;;Page 1",
            "11;Jumeau;10.0.10.0/24;;;;;",
            "12;Vide;10.0.12.0/24;;;;;",
        ]
    );
    assert_eq!((made.names, made.addresses), (2, 2));
    let told = "2 plages n'ont qu'une ligne, sans adresse\u{a0}: vides, ou déjà listées pour un autre VLAN";
    assert!(made.changes.iter().any(|text| text == told), "{:?}", made.changes);
    // « 10.0.10.10 (VIP) » est mal écrite, mais elle est dans le tableau.
    assert!(!made.changes.iter().any(|text| text.contains("n'y est pas")));
}
