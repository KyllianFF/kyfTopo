use super::*;

#[test]
fn une_plage_a_ses_prises_ses_trous_et_sa_prochaine_libre() {
    let own = own(
        vec![
            pc("PC-1", "10.0.10.101/24"),
            pc("PC-2", "10.0.10.3"),
            through(pc("PC-3", "10.0.10.5/24"), "10.0.10.1"),
        ],
        vec![vlan(10, "Bureaux", &["10.0.10.0/24"])],
    );
    let range = range(&own, "10.0.10.0/24");
    assert_eq!(range.vlan.as_ref().unwrap().number, number(10));
    let (taken, gaps) = told(range);
    assert_eq!(taken, ["10.0.10.1", "10.0.10.3", "10.0.10.5", "10.0.10.101"]);
    assert_eq!(
        gaps,
        [
            "10.0.10.2",
            "10.0.10.4",
            "10.0.10.6 à 10.0.10.100",
            "10.0.10.102 à 10.0.10.254"
        ]
    );
    assert_eq!(range.content.free, 250);
    assert_eq!(range.content.next(), Some(ip("10.0.10.2")));
    // La passerelle que personne ne porte est prise quand même : la donner couperait tout le monde.
    let gateway: Vec<&Taken> = range.content.gateways().collect();
    assert_eq!((gateway.len(), gateway[0].address), (1, ip("10.0.10.1")));
    assert!(gateway[0].holders.is_empty());
    assert_eq!(own.points(), 0);
}

/// Les plus petites plages, et les plus grandes.
#[test]
fn les_plages_extremes_se_comptent_sans_deborder() {
    let cases: [(&str, &str, u128, Option<&str>); 9] = [
        ("172.16.4.0/31", "172.16.4.0", 1, Some("172.16.4.1")),
        ("172.16.4.8/32", "172.16.4.8", 0, None),
        ("192.168.50.0/30", "192.168.50.1", 1, Some("192.168.50.2")),
        ("10.0.0.0/8", "10.9.9.9", (1 << 24) - 3, Some("10.0.0.1")),
        (
            "0.0.0.0/0",
            "10.9.9.9",
            (1 << 32) - (1 << 24) - 2,
            Some("1.0.0.0"),
        ),
        ("2001:db8::/127", "2001:db8::", 1, Some("2001:db8::1")),
        ("2001:db8::9/128", "2001:db8::9", 0, None),
        (
            "fd12:3456:10::/64",
            "fd12:3456:10::1",
            (1 << 64) - 2,
            Some("fd12:3456:10::2"),
        ),
        ("::/0", "fd12::1", u128::MAX - 2, Some("::2")),
    ];
    for (subnet, address, free, next) in cases {
        let own = own(vec![pc("PC-1", address)], vec![vlan(7, "Essai", &[subnet])]);
        let range = range(&own, subnet);
        assert_eq!(range.content.taken.len(), 1, "{subnet}");
        assert_eq!(range.content.free, free, "{subnet}");
        assert_eq!(range.content.next(), next.map(ip), "{subnet}");
    }
}

#[test]
fn une_adresse_compte_dans_la_plus_petite_plage() {
    let own = own(
        vec![
            pc("PC-1", "10.0.10.9"),
            pc("PC-2", "10.0.11.1"),
            pc("PC-3", "10.0.11.0/23"),
        ],
        vec![
            vlan(12, "Ateliers", &["10.0.10.0/23"]),
            vlan(10, "Bureaux", &["10.0.10.0/24"]),
        ],
    );
    let (small, large) = (range(&own, "10.0.10.0/24"), range(&own, "10.0.10.0/23"));
    assert_eq!(told(small).0, ["10.0.10.9"]);
    // « 10.0.11.0 » est au milieu d'un /23 : c'est une adresse comme une autre.
    assert_eq!(told(large).0, ["10.0.11.0", "10.0.11.1"]);
    // Ses libres aussi : celles de la petite plage ne se donnent pas deux fois.
    assert_eq!(told(large).1, ["10.0.11.2 à 10.0.11.254"]);
    assert_eq!(large.content.free, 253);
    assert_eq!(large.content.nested, [small.subnet]);
    // Chacune dit l'autre, et c'est un seul point.
    let other = |range: &Range| own.ranges[range.overlap.unwrap().with].subnet;
    assert_eq!((other(small), other(large)), (large.subnet, small.subnet));
    assert_eq!(own.points(), 1);
}

#[test]
fn deux_vlan_qui_declarent_la_meme_plage_ont_le_meme_contenu() {
    let own = own(
        vec![pc("PC-1", "10.0.10.9")],
        vec![
            vlan(20, "Deux", &["10.0.10.1/24"]),
            vlan(10, "Un", &["10.0.10.0/24", "10.0.10.0/24"]),
        ],
    );
    let numbers = own
        .ranges
        .iter()
        .map(|one| one.vlan.as_ref().unwrap().number.number());
    assert_eq!(numbers.collect::<Vec<_>>(), [10, 20]);
    assert_eq!(own.ranges[0].content, own.ranges[1].content);
    // « 10.0.10.1/24 » dit une plage, et aussi une adresse : elle ne se propose pas.
    assert_eq!(own.ranges[0].content.free, 252);
    assert_eq!(own.ranges[0].content.next(), Some(ip("10.0.10.2")));
    assert_eq!(own.ranges[0].overlap, Some(Overlap { with: 1, others: 0 }));
    assert_eq!(own.points(), 1);
}

#[test]
fn une_plage_que_personne_ne_declare_vient_des_adresses() {
    let own = own(
        vec![
            pc("A", "192.168.50.1/30"),
            pc("B", "192.168.50.2/30"),
            // Sans masque, mais dans une plage que d'autres disent.
            pc("C", "192.168.60.7"),
            pc("D", "192.168.60.8/24"),
            // Son masque trop large ne crée rien : l'adresse est dans une plage plus petite.
            pc("E", "192.168.60.9/16"),
        ],
        vec![vlan(10, "Bureaux", &["10.0.10.0/24"])],
    );
    let all: Vec<String> = own.ranges.iter().map(|one| one.subnet.to_string()).collect();
    assert_eq!(all, ["10.0.10.0/24", "192.168.50.0/30", "192.168.60.0/24"]);
    let pair = range(&own, "192.168.50.0/30");
    assert!(pair.vlan.is_none());
    assert_eq!((pair.content.free, pair.content.next()), (0, None));
    assert_eq!(range(&own, "192.168.60.0/24").content.taken.len(), 3);
    assert!(own.uncounted.is_empty());
}

#[test]
fn ce_qui_ne_se_compte_pas_dit_pourquoi() {
    let own = own(
        vec![
            pc("A", "DHCP"),
            pc("B", "10.0.60.5"),
            pc("C", "10.0.60.5/33"),
            pc("D", "10.0.20.0/24"),
            pc("E", "10.0.10.255"),
            pc("F", "169.254.1.1/16"),
            pc("G", "10.255.0.1/32"),
            pc("H", "10.9.9.9/0"),
            pc("I", "  "),
            pc("J", "10.0.40.0"),
        ],
        vec![vlan(10, "Bureaux", &["10.0.10.0/24", "à voir", "10.0.30.0"])],
    );
    let all: Vec<(&str, Reason)> = own
        .uncounted
        .iter()
        .map(|one| (one.text.as_str(), one.reason))
        .collect();
    assert_eq!(
        all,
        [
            ("DHCP", Reason::Words),
            ("10.0.60.5", Reason::NoMask),
            ("10.0.60.5/33", Reason::WrongMask),
            ("10.0.20.0/24", Reason::Network),
            ("10.0.10.255", Reason::Broadcast),
            ("169.254.1.1/16", Reason::Local),
            ("10.255.0.1/32", Reason::Alone),
            ("10.9.9.9/0", Reason::NoMask),
            ("10.0.40.0", Reason::Network),
            ("à voir", Reason::Words),
            ("10.0.30.0", Reason::NoMask),
        ]
    );
    assert_eq!(own.uncounted[9].source, Source::Vlan(0));
    assert_eq!(own.ranges.len(), 1);
}

/// Les mêmes doublons que la Revue, ni plus ni moins.
#[test]
fn un_doublon_est_celui_de_la_revue() {
    let document = document(
        vec![
            pc("PC-1", "10.0.10.9/24"),
            with_port(pc("PC-2", ""), "eth0", PortNature::Physical, "10.0.10.9/24"),
            // Une adresse partagée exprès : deux qui l'ont, et rien à redire.
            pc("VIP-1", "10.0.10.20/24"),
            pc("PC-3", "10.0.10.20/24"),
            // Hors de toute plage.
            pc("PC-4", "10.0.99.9"),
            pc("PC-5", "10.0.99.9"),
        ],
        Vec::new(),
        vec![vlan(10, "Bureaux", &["10.0.10.0/24"])],
    );
    let own = Addressing::new(&document);
    let range = range(&own, "10.0.10.0/24");
    assert_eq!((range.content.doubles, range.content.taken.len()), (1, 2));
    assert_eq!(range.content.taken[0].clashes, [vec![0, 1]]);
    assert_eq!(range.content.taken[1].holders.len(), 2);
    assert!(range.content.taken[1].clashes.is_empty());
    // Une seule fois, après la dernière ligne qui a cette adresse.
    assert!(own.uncounted[0].clashes.is_empty());
    assert_eq!(own.uncounted[1].clashes, [vec![4, 5]]);
    assert_eq!(own.points(), AddressBook::new(&document).clashes().len());
}

#[test]
fn un_equipement_ne_compte_qu_une_fois() {
    let mut switch = with_port(
        device("switch-coeur", "SW", "10.0.10.1/24"),
        "Vlan10",
        PortNature::Vlan,
        "10.0.10.1/24",
    );
    switch.elsewhere.push(kyf_model::Presence {
        page: id("p2"),
        position: Position::default(),
    });
    switch.interfaces[0].details = Some(Arc::new(PortDetails {
        more_addresses: vec!["10.0.10.2/24".to_owned(), "fe80::1/64".to_owned()],
        ..PortDetails::default()
    }));
    let pages = ["p1", "p2"].map(|page| kyf_model::Page {
        id: id(page),
        name: page.to_owned(),
    });
    let document = Document::paged("Essai", pages.to_vec(), vec![switch], Vec::new()).unwrap();
    let own = Addressing::new(&Arc::new(document));
    let taken = &own.ranges[0].content.taken;
    let port = Some(0);
    // Le port en dit plus que l'adresse de gestion : c'est lui que l'on montre.
    assert_eq!(taken[0].holders, [Holder { device: 0, port }]);
    assert_eq!(taken[1].address, ip("10.0.10.2"));
    assert_eq!(own.uncounted[0].reason, Reason::Local);
}

#[test]
fn la_passerelle_est_celle_que_l_on_note_sinon_la_seule_du_vlan() {
    let gateways = |devices: Vec<Device>| {
        let own = own(devices, vec![vlan(99, "Gestion", &["10.0.99.0/24"])]);
        let all = own.ranges[0].content.gateways();
        let all: Vec<String> = all.map(|one| one.address.to_string()).collect();
        (all, own.points())
    };
    let switch = |name: &str, address: &str| {
        let own = device("switch", name, "");
        within(with_port(own, "Vlan99", PortNature::Vlan, address), 99)
    };
    // Celui-ci mène aussi au VLAN 10.
    let core = |name: &str, rank: u8| {
        let own = switch(name, &format!("10.0.99.{rank}/24"));
        with_port(own, "Vlan10", PortNature::Vlan, &format!("10.0.10.{rank}/24"))
    };
    let one = || core("SW-1", 1);
    // Une seule adresse de gestion ne fait pas une passerelle.
    assert!(gateways(vec![switch("SW-9", "10.0.99.9/24")]).0.is_empty());
    assert_eq!(gateways(vec![one()]).0, ["10.0.99.1"]);
    assert_eq!(
        gateways(vec![one(), switch("SW-9", "10.0.99.9/24")]).0,
        ["10.0.99.1"]
    );
    // Deux cœurs : rien ne dit lequel mène dehors, et ce n'est pas une faute.
    let both = vec![one(), core("SW-2", 2)];
    assert_eq!(gateways(both.clone()), (vec![], 0));
    let noted = |gateway: &str, name: &str, address: &str| through(pc(name, address), gateway);
    let mut all = both;
    all.push(noted("10.0.99.254", "PC-1", "10.0.99.50/24"));
    assert_eq!(gateways(all.clone()), (vec!["10.0.99.254".to_owned()], 0));
    all.push(noted("10.0.99.1", "PC-2", "10.0.99.51/24"));
    assert_eq!(
        gateways(all),
        (vec!["10.0.99.1".to_owned(), "10.0.99.254".to_owned()], 1)
    );
    // Un serveur qui a une carte dans ce VLAN n'est la passerelle de personne.
    let server = with_port(
        device("serveur", "SRV", ""),
        "eth0.99",
        PortNature::SubInterface,
        "10.0.99.7/24",
    );
    assert_eq!(gateways(vec![server]).0, Vec::<String>::new());
}

/// PC-1 est dans le VLAN 10 par son câble, et a l'adresse du VLAN 20.
pub(super) fn crossed(address: &str, switch: impl Fn(Device) -> Device) -> Addressing {
    let port = with_port(device("switch", "SW", ""), "Gi1", PortNature::Physical, "");
    Addressing::new(&document(
        vec![pc("PC-1", address), switch(port)],
        vec![cable("PC-1", "SW:Gi1")],
        vec![
            vlan(10, "Bureaux", &["10.0.10.0/24", "10.0.11.0/24"]),
            vlan(20, "Serveurs", &["10.0.20.0/24"]),
            vlan(50, "Sans plage", &[]),
        ],
    ))
}

#[test]
fn une_adresse_hors_de_la_plage_de_son_vlan_se_dit() {
    let found = crossed("10.0.20.77", |port| within(port, 10));
    let holder = Holder {
        device: 0,
        port: None,
    };
    let expected = Stray {
        address: ip("10.0.20.77"),
        holder,
        vlan: number(10),
        is_inside: false,
        range: Some(2),
    };
    assert_eq!(found.strays, [expected]);
    assert_eq!(found.points(), 1);
    // Elle est prise là où elle est : la donner à un autre ferait un doublon.
    assert_eq!(
        range(&found, "10.0.20.0/24").content.next(),
        Some(ip("10.0.20.1"))
    );
    assert_eq!(range(&found, "10.0.20.0/24").content.taken.len(), 1);

    let silent = |address, switch: &dyn Fn(Device) -> Device| {
        let found = crossed(address, switch);
        assert!(found.strays.is_empty(), "{address}");
    };
    // Dans l'une ou l'autre de ses plages ; dans une autre famille ; dans un VLAN sans plage ; derrière un trunk.
    silent("10.0.11.4", &|port| within(port, 10));
    silent("2001:db8::4/64", &|port| within(port, 10));
    silent("10.0.20.77", &|port| within(port, 50));
    silent("10.0.20.77", &|port| port);
    silent("10.0.20.77", &|port| {
        let mut port = within(port, 10);
        port.interfaces[0].vlans.as_mut().unwrap().mode = PortMode::Trunk;
        port
    });
    // Un téléphone : son VLAN est celui de la voix.
    silent("10.0.20.77", &|port| {
        let mut port = within(port, 10);
        port.interfaces[0].vlans.as_mut().unwrap().voice = Some(number(20));
        port
    });
}

#[test]
fn une_sous_interface_dit_elle_meme_son_vlan() {
    let list = VlanList::parse("20").unwrap();
    let mut router = with_port(
        device("routeur", "RT", ""),
        "Gi0.20",
        PortNature::SubInterface,
        "10.0.10.1/24",
    );
    router.interfaces[0].vlans = Some(PortVlans {
        mode: PortMode::Trunk,
        tagged: Some(list),
        ..PortVlans::default()
    });
    let own = own(
        vec![router],
        vec![
            vlan(10, "Bureaux", &["10.0.10.0/24"]),
            vlan(20, "Serveurs", &["10.0.20.0/24"]),
        ],
    );
    assert_eq!((own.strays[0].vlan, own.strays[0].is_inside), (number(20), true));
}

#[test]
fn la_prochaine_libre_se_propose_la_ou_elle_sert() {
    let spare = |own: &Addressing, name: &str| {
        let spare = own.spare(&id(name), None)?;
        Some((own.ranges[spare.0].subnet.to_string(), spare.1.to_string()))
    };
    let some = |range: &str, address: &str| Some((range.to_owned(), address.to_owned()));
    let found = |address: &str| crossed(address, |port| within(port, 10));
    // Vide, ou hors de sa plage : celle de son VLAN. Bien placée : rien à proposer.
    assert_eq!(spare(&found(""), "PC-1"), some("10.0.10.0/24", "10.0.10.1"));
    assert_eq!(
        spare(&found("10.0.20.77"), "PC-1"),
        some("10.0.10.0/24", "10.0.10.1")
    );
    assert_eq!(spare(&found("10.0.10.7"), "PC-1"), None);
    assert_eq!(spare(&found("DHCP"), "PC-1"), None);
    // Son adresse est sur un port : celle de gestion n'attend rien.
    let on_port = crossed("", |port| within(port, 10));
    assert!(spare(&on_port, "PC-1").is_some());
    let mut devices = on_port.document.devices().to_vec();
    for own in devices.iter_mut().filter(|own| own.name == "PC-1") {
        *own = with_port(own.clone(), "wlan0", PortNature::Physical, "10.0.10.7/24");
    }
    let links = on_port.document.links().to_vec();
    let document = Document::new("Essai", devices, links).unwrap();
    let document = document.with_vlans(on_port.document.vlans().to_vec()).unwrap();
    assert_eq!(spare(&Addressing::new(&Arc::new(document)), "PC-1"), None);
    // En double : dans la plage où elle est.
    let double = own(
        vec![pc("PC-1", "192.168.5.1/24"), pc("PC-2", "192.168.5.1/24")],
        Vec::new(),
    );
    assert_eq!(spare(&double, "PC-2"), some("192.168.5.0/24", "192.168.5.2"));
    assert_eq!(spare(&double, "inconnu"), None);
}

#[test]
fn un_schema_vide_n_a_rien_a_montrer() {
    assert!(own(vec![pc("PC-1", "")], vec![vlan(10, "Bureaux", &[])]).is_empty());
    assert!(!own(vec![pc("PC-1", "DHCP")], Vec::new()).is_empty());
    assert!(!own(Vec::new(), vec![vlan(10, "Bureaux", &["10.0.10.0/24"])]).is_empty());
}

/// Une proposition ne tient que si elle se referait à l'identique.
#[test]
fn une_proposition_se_refait_avant_de_se_donner() {
    let at = |address: &str, vlan_of: u16, others: &[&str]| {
        let port = with_port(pc("PC-1", ""), "eth0", PortNature::Physical, address);
        let switch = with_port(device("switch", "SW", ""), "Gi1", PortNature::Physical, "");
        let mut devices = vec![port, within(switch, vlan_of)];
        devices.extend(others.iter().map(|address| pc(&format!("PC-{address}"), address)));
        Addressing::new(&document(
            devices,
            vec![cable("PC-1:eth0", "SW:Gi1")],
            vec![
                vlan(10, "Bureaux", &["10.0.10.0/24"]),
                vlan(20, "Serveurs", &["10.0.20.0/24"]),
            ],
        ))
    };
    let (device, port) = (id("PC-1"), id("eth0"));
    let first = at("10.0.20.77/24", 10, &["10.0.10.1"]);
    let (rank, address) = first.spare(&device, Some(&port)).unwrap();
    assert_eq!(address, ip("10.0.10.2"));
    let offer = Offer::new(&first.ranges[rank], address);
    let standing = |own: &Addressing| own.standing(&offer, &device, Some(&port));
    assert_eq!(standing(&first), Standing::Holds);
    // Passé au VLAN 20, ou corrigé : il n'en a plus besoin.
    assert_eq!(standing(&at("10.0.20.77/24", 20, &["10.0.10.1"])), Standing::Gone);
    assert_eq!(standing(&at("10.0.10.9/24", 10, &["10.0.10.1"])), Standing::Gone);
    // Une autre se propose, ou celle-là est prise.
    assert_eq!(standing(&at("10.0.20.77/24", 10, &[])), Standing::Gone);
    let taken = at("10.0.20.77/24", 10, &["10.0.10.1", "10.0.10.2"]);
    assert_eq!(standing(&taken), Standing::Taken);
    let here = at("10.0.10.2/24", 10, &["10.0.10.1"]);
    assert_eq!(standing(&here), Standing::Here);
    // Ni l'équipement ni le port d'un autre.
    assert_eq!(first.standing(&offer, &id("PC-9"), None), Standing::Taken);
    assert_ne!(
        first.standing(&offer, &device, Some(&id("eth9"))),
        Standing::Holds
    );
}
