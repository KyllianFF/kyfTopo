//! Ce que montre le tiroir.

use crate::{device, document, id, link, play, port, vlans};
use kyf_app::details::{self, Field, PortSpeed, Shared, address_doubt};
use kyf_app::samples;
use kyf_app::session::Session;
use kyf_model::{Aggregate, Device, Document, Interface, LabelSettings, PortMode, VlanId};

fn with_address(name: &str, address: &str) -> Interface {
    Interface {
        address: Some(address.to_owned()),
        ..port(name, 0, None)
    }
}

fn alone(address: Option<&str>, ports: Vec<Interface>) -> Document {
    let one = Device {
        address: address.map(str::to_owned),
        ..device("PC-101", ports)
    };
    document(vec![one], vec![], vec![])
}

#[test]
fn l_onglet_reseau_compte_les_adresses_differentes() {
    let shared = with_address("eth0", "10.0.10.5/24");
    let count = |address, ports: Vec<Interface>| {
        let document = alone(address, ports);
        let shown = details::device(&document, &id("PC-101")).unwrap();
        (shown.ports, shown.addresses)
    };
    assert_eq!(count(None, vec![port("eth0", 0, None)]), (1, 0));
    // La même en gestion et sur le port.
    assert_eq!(count(Some("10.0.10.5/24"), vec![shared.clone()]), (1, 1));
    assert_eq!(count(Some("10.0.10.6/24"), vec![shared]), (1, 2));
    // Écrites de deux façons.
    let same = vec![with_address("a", "2001:db8:0::1"), with_address("b", "dhcp")];
    assert_eq!(count(Some("2001:DB8::1"), same), (2, 2));
}

#[test]
fn le_tiroir_dit_ce_que_le_plan_montre_a_la_place() {
    let ports = || {
        let addresses = [
            with_address("eth0", "10.0.10.101/24"),
            Interface {
                name: String::new(),
                ..with_address("sans", "10.0.11.1")
            },
        ];
        [vec![port("vide", 0, None)], addresses.to_vec()].concat()
    };
    let read = |document: &Document| {
        let shown = details::device(document, &id("PC-101")).unwrap();
        let rows: Vec<String> = shown
            .port_addresses
            .iter()
            .map(|one| one.address.to_owned())
            .collect();
        assert_eq!(rows, ["10.0.10.101/24", "10.0.11.1"]);
        (shown.address_note, shown.ports_note)
    };
    let none = alone(None, ports());
    let note = "Le plan montre 10.0.10.101/24, du port eth0.";
    assert_eq!(read(&none), (Some(note.to_owned()), None));
    let own = alone(Some("10.0.99.1"), ports());
    let silent = "Gardées dans le fichier, pas écrites sur le plan.";
    assert_eq!(read(&own), (None, Some(silent)));
    // Le plan les cache toutes.
    let hidden = LabelSettings {
        addresses: false,
        ..LabelSettings::default()
    };
    for document in [none, own] {
        let note = "Ce plan ne montre pas les adresses.";
        assert_eq!(read(&document.with_labels(hidden)), (Some(note.to_owned()), None));
    }
    assert_eq!(details::device(&alone(None, vec![]), &id("autre")), None);
}

#[test]
fn une_adresse_etonnante_se_dit_sans_etre_refusee() {
    for fine in [
        "",
        " ",
        "DHCP",
        "dhcp ",
        "10.0.0.1",
        "10.0.0.1/0",
        "10.0.0.1/32",
        "fe80::1/128",
        "::",
    ] {
        assert_eq!(address_doubt(fine), None, "{fine}");
    }
    for strange in ["10.0.0", "10.0.0.256", "10.0.0.1/", "10.0.0.1/+8", "cave"] {
        let doubt = address_doubt(strange);
        assert_eq!(
            doubt.as_deref(),
            Some("Ne ressemble pas à une adresse IP."),
            "{strange}"
        );
    }
    let doubt = |text| address_doubt(text).unwrap();
    assert_eq!(doubt("10.0.0.1/33"), "/33 : le préfixe va de 0 à 32.");
    assert_eq!(doubt("::1/129"), "/129 : le préfixe va de 0 à 128.");
    assert_eq!(
        doubt("::1/99999999999"),
        "/99999999999 : le préfixe va de 0 à 128."
    );
}

#[test]
fn le_debit_d_un_cable_vide_est_celui_du_port_le_plus_lent() {
    let read = |a, b| {
        let devices = vec![
            device("a", vec![port("1", a, None)]),
            device("b", vec![port("1", b, None)]),
        ];
        let document = document(devices, vec![link("l", ("a", "1"), ("b", "1"))], vec![]);
        let shown = details::cable(&document, &id("l")).unwrap();
        assert_eq!((shown.speed, shown.shape), (None, None));
        shown.speed_hint()
    };
    assert_eq!(read(10_000, 10_000), "10\u{202f}000, comme ses ports");
    assert_eq!(read(10_000, 1_000), "1\u{202f}000, le plus lent de ses ports");
    assert_eq!(read(0, 1_000), "1\u{202f}000, comme son port");
    assert_eq!(read(0, 0), "Non précisé");
}

#[test]
fn les_vlan_disent_ce_que_les_deux_bouts_ont_de_different() {
    let access = vlans(PortMode::Access, Some(10), Some("10,20"));
    let trunk = vlans(PortMode::Trunk, None, Some("10,30,99"));
    let a = [
        ("1", access),
        ("2", trunk.clone()),
        ("3", None),
        ("4", trunk.clone()),
    ];
    let a = a.map(|(name, vlans)| port(name, 0, vlans)).to_vec();
    let mut shared = port("2", 0, trunk.clone());
    shared.shared = true;
    let b = vec![port("1", 0, trunk.clone()), shared];
    let mut po = Aggregate::new(id("po"), id("a"), "Po12", vec![id("2")]);
    po.vlans = vlans(PortMode::Trunk, None, Some("10,99"));
    let silent = Aggregate::new(id("po2"), id("a"), "Po2", vec![id("4")]);
    let links = vec![
        link("l1", ("a", "1"), ("b", "1")),
        link("l2", ("a", "2"), ("b", "2")),
        link("l3", ("a", "3"), ("b", "2")),
        link("l4", ("a", "4"), ("b", "2")),
        link("nu", ("a", "3"), ("b", "")),
    ];
    let document = document(vec![device("a", a), device("b", b)], links, vec![po, silent]);
    let read = |name| details::cable(&document, &id(name)).unwrap().vlans.unwrap();

    let one = read("l1");
    assert_eq!(one.untagged, Shared::Different(VlanId::new(10), None));
    assert_eq!(one.untagged.text(), "");
    assert_eq!(one.untagged.difference().unwrap(), "Différents : 10 et aucun.");
    assert_eq!(
        one.tagged.difference().unwrap(),
        "Différents : 10,20 et 10,30,99."
    );
    assert_eq!(
        one.notes,
        [
            "Un bout en trunk, l'autre en accès.",
            "10,20 : ne compte pas en accès."
        ]
    );
    assert_eq!(one.trunk_notice(), Some("Un port passe en trunk."));

    // L'agrégat remplace son port.
    let two = read("l2");
    assert_eq!(
        two.tagged.difference().unwrap(),
        "Différents : 10,99 et 10,30,99."
    );
    assert_eq!(
        two.notes,
        [
            "Vaut pour tout l'agrégat Po12 de a.",
            "Le port 2 garde ses propres VLAN (10,30,99), sans effet tant qu'il est dans l'agrégat.",
            "Vaut aussi pour 2 autres câbles."
        ]
    );
    assert_eq!(two.trunk_notice(), None);

    // L'agrégat n'a rien : la valeur du port ne se montre pas à sa place.
    let four = read("l4");
    assert_eq!(
        four.tagged.difference().unwrap(),
        "Différents : aucun et 10,30,99."
    );
    assert_eq!(four.notes[0], "Vaut pour tout l'agrégat Po2 de a.");

    let bare = details::cable(&document, &id("nu")).unwrap();
    assert_eq!((bare.vlans, bare.ends[1].port), (None, None));
    assert_eq!((&*bare.ends[0].name, bare.ends[0].port), ("a", Some("3")));
}

#[test]
fn deux_ports_sans_mode_passent_en_trunk_et_le_disent_avant() {
    let devices = ["a", "b"].map(|name| device(name, vec![port("1", 1_000, None)]));
    let document = document(devices.to_vec(), vec![link("l", ("a", "1"), ("b", "1"))], vec![]);
    let mut session = Session::new(document);
    let read = |session: &Session| {
        let shown = details::cable(session.document(), &id("l")).unwrap();
        assert_eq!(
            shown.port_speed.map(|speed| matches!(speed, PortSpeed::Both(_))),
            Some(true)
        );
        let vlans = shown.vlans.unwrap();
        (vlans.tagged.text(), vlans.modes, vlans.trunk_notice())
    };
    let both = Some("Les deux ports passent en trunk.");
    assert_eq!(read(&session), (String::new(), Shared::Same(None), both));
    play(
        &mut session,
        &Field::Tagged.command(&id("l"), "10;20 30-40").unwrap(),
    );
    let trunk = Shared::Same(Some(PortMode::Trunk));
    assert_eq!(read(&session), ("10,20,30-40".to_owned(), trunk, None));
    assert!(session.undo().unwrap() && !session.can_undo());
    assert_eq!(read(&session), (String::new(), Shared::Same(None), both));
}

#[test]
fn chaque_objet_des_exemples_a_son_contenu() {
    for document in [samples::siege().unwrap(), samples::bundles().unwrap()] {
        for one in document.devices() {
            let shown = details::device(&document, &one.id).unwrap();
            assert_eq!((&*shown.title, shown.ports), (&*one.name, one.interfaces.len()));
            assert!(!shown.kind.is_empty());
        }
        for one in document.links() {
            let shown = details::cable(&document, &one.id).unwrap();
            assert_eq!(shown.medium, one.medium);
        }
        assert_eq!(details::cable(&document, &document.devices()[0].id), None);
    }
}

/// Deux switchs, un agrégat de deux ports et un câble. `own` : ce que gardent les ports.
fn bundle(names: [&str; 2], own: [Option<&str>; 2]) -> Document {
    let ports = |own: [Option<&str>; 2]| {
        let ports = ["1/11", "1/12"].into_iter().zip(own);
        let ports = ports.map(|(name, tagged)| {
            let vlans = tagged.and_then(|_| vlans(PortMode::Trunk, None, tagged));
            port(name, 0, vlans)
        });
        ports.collect::<Vec<_>>()
    };
    let mut devices = vec![
        device("SW-Core", ports(own)),
        device("SW-Etage2", ports([None, None])),
    ];
    // Assez loin pour que l'étiquette du câble tienne.
    devices[1].position.y = 400.0;
    let ends = ["SW-Core", "SW-Etage2"].into_iter().zip(names);
    let ends = ends.filter(|(_, name)| *name != "-").map(|(device, name)| {
        Aggregate::new(
            id(&format!("po {device}")),
            id(device),
            name,
            vec![id("1/11"), id("1/12")],
        )
    });
    let cable = link("l", ("SW-Core", "1/11"), ("SW-Etage2", "1/11"));
    document(devices, vec![cable], ends.collect())
}

#[test]
fn les_vlan_d_un_agregat_vide_vont_sur_lui_et_le_plan_les_montre() {
    let document = bundle(["Po12", "-"], [None, Some("10,20")]);
    let shown = |document: &Document| {
        let labels = LabelSettings {
            vlans: kyf_model::VlanLabels::All,
            ..LabelSettings::default()
        };
        format!("{:?}", Session::new(document.clone().with_labels(labels)).scene())
    };
    assert!(!shown(&document).contains("T 30"));
    let mut session = Session::new(document.clone());
    play(&mut session, &Field::Tagged.command(&id("l"), "30").unwrap());
    let next = session.document();
    let trunk = vlans(PortMode::Trunk, None, Some("30"));
    assert_eq!(next.aggregates()[0].vlans, trunk);
    assert_eq!(next.devices()[1].interfaces[0].vlans, trunk);
    assert_eq!(next.devices()[0], document.devices()[0]);
    assert!(shown(next).contains("T 30"));
    // Vidé, l'agrégat ne montre pas ceux du port.
    play(&mut session, &Field::Tagged.command(&id("l"), "").unwrap());
    let read = details::cable(session.document(), &id("l"))
        .unwrap()
        .vlans
        .unwrap();
    assert_eq!(read.tagged, Shared::Same(None));
    assert!(session.undo().unwrap() && session.undo().unwrap() && !session.can_undo());
    assert_eq!(session.document(), &document);
}

#[test]
fn un_agregat_dit_avant_la_frappe_pour_qui_il_vaut() {
    let cable = |names, own| {
        let document = bundle(names, own);
        details::cable(&document, &id("l")).unwrap().vlans.unwrap().notes
    };
    let ports = |names, own, ports: &[&str]| {
        let ports: Vec<_> = ports.iter().map(|port| id(port)).collect();
        details::port_notes(&bundle(names, own), &id("SW-Core"), &ports)
    };
    let none = [None, None];
    assert_eq!(
        cable(["Po12", "-"], none),
        ["Vaut pour tout l'agrégat Po12 de SW-Core."]
    );
    assert_eq!(cable(["-", ""], none), ["Vaut pour tout l'agrégat de SW-Etage2."]);
    assert_eq!(
        cable(["Po12", "Po12"], none),
        ["Vaut pour les agrégats Po12 de SW-Core et Po12 de SW-Etage2."]
    );
    assert!(cable(["-", "-"], [Some("10"), None]).is_empty());
    let one = "Le port 1/12 garde ses propres VLAN (10,20), sans effet tant qu'il est dans l'agrégat.";
    let many = "Des ports gardent leurs propres VLAN, sans effet tant qu'ils sont dans l'agrégat.";
    assert_eq!(
        ports(["Po12", "-"], [None, Some("10,20")], &["1/11", "1/12"]),
        ["Vaut pour tout l'agrégat Po12.", one]
    );
    assert_eq!(
        ports(["", "-"], [Some("1"), Some("2")], &["1/11"]),
        ["Vaut pour tout l'agrégat.", many]
    );
    assert!(ports(["-", "Po12"], [Some("1"), None], &["1/11"]).is_empty());
}

#[test]
fn une_adresse_blanche_du_fichier_est_absente() {
    let ports = || vec![with_address("a", " "), with_address("b", "10.0.0.1")];
    for own in [None, Some(""), Some(" \u{200b}")] {
        let document = alone(own, ports());
        let shown = details::device(&document, &id("PC-101")).unwrap();
        assert_eq!(
            (shown.address, shown.addresses, shown.port_addresses.len()),
            (None, 1, 1)
        );
        // Le plan, lui, montre encore ce blanc : ne pas dire le contraire.
        assert_eq!((shown.address_note, shown.ports_note), (None, None));
    }
}

/// La liste qui donne une adresse : les ports sans adresse, où va leur câble, et ce que le filtre y trouve.
#[test]
fn la_liste_des_ports_sans_adresse() {
    let far = format!("SW-{}", "x".repeat(60));
    let own = vec![
        port("1/10", 0, None),
        port("1/2", 0, None),
        port("1/1", 0, None),
        with_address("1/3", "10.0.10.3"),
        Interface {
            name: " ".to_owned(),
            address: Some("  ".to_owned()),
            ..port("vide", 0, None)
        },
    ];
    let other = |name: &str| device(name, vec![port("eth0", 0, None)]);
    let document = document(
        vec![device("SW", own), other("SW-Étage1"), other(&far)],
        vec![
            link("a", ("SW", "1/2"), ("SW-Étage1", "eth0")),
            link("b", ("SW", "1/10"), (&far, "eth0")),
        ],
        vec![],
    );
    let all = details::bare_ports(&document, &id("SW"));
    let lines: Vec<String> = all
        .iter()
        .map(|port| format!("{} {}", port.name, port.state))
        .collect();
    let cut = format!("1/10 vers SW-{}…", "x".repeat(18));
    // Une adresse blanche n'en est pas une.
    assert_eq!(lines, ["1/1 libre", "1/2 vers SW-Étage1", &cut, "sans nom libre"]);
    let found = |text: &str| {
        let found = all.iter().filter(|port| port.matches(text));
        found.map(|port| port.name.as_str()).collect::<Vec<_>>()
    };
    assert_eq!(found(" ETAGE "), ["1/2"]);
    assert_eq!(found("1/1"), ["1/1", "1/10"]);
    assert_eq!(found("libre"), ["1/1", "sans nom"]);
    assert_eq!(found("").len(), 4);
    assert!(found("zzz").is_empty());
    assert_eq!(details::ports_found(0, None), "Aucun port ne correspond.");
    assert_eq!(details::ports_found(1, all.first()), "1 port, 1/1, libre");
    assert_eq!(
        details::ports_found(4, all.get(1)),
        "4 ports, 1/2, vers SW-Étage1"
    );
    assert!(details::bare_ports(&document, &id("autre")).is_empty());
}

#[test]
fn les_phrases_d_un_port_le_nomment() {
    assert_eq!(details::also_on_port("1/2"), "Aussi sur le port 1/2.");
    assert_eq!(details::also_on_port(" "), "Aussi sur le port sans nom.");
    assert_eq!(details::address_of_port("1/2"), "Adresse du port 1/2");
    assert_eq!(details::address_of_port(""), "Adresse du port sans nom");
    // Entier pour le lecteur d'écran, sur une seule ligne.
    let long = "GigabitEthernet1/0/24 de la pile du deuxième étage";
    assert_eq!(
        details::address_of_port(&format!("{long}\n")),
        format!("Adresse du port {long}")
    );
    assert_eq!(
        details::remove_address(long),
        format!("Retirer l'adresse de {long}")
    );
    assert_eq!(details::address_removed("1/2"), "Adresse du port 1/2 retirée.");
}
