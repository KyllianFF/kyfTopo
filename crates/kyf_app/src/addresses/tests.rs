use super::*;
use kyf_model::{Link, Position};
use std::time::Instant;

fn id(text: &str) -> ObjectId {
    ObjectId::new(text)
}

fn device(kind: &str, name: &str, address: &str) -> Device {
    let mut device = Device::new(id(name), kind, name, Position::default());
    device.address = Some(address.to_owned()).filter(|address| !address.is_empty());
    device
}

/// Avec une interface de plus, dont l'identifiant est le nom.
fn with_port(mut device: Device, name: &str, nature: PortNature, address: &str) -> Device {
    device.interfaces.push(Interface {
        nature,
        address: Some(address.to_owned()),
        ..Interface::new(id(name), name)
    });
    device
}

fn cable(a: &str, b: &str) -> Link {
    link(a, b, Medium::Copper)
}

fn link(a: &str, b: &str, medium: Medium) -> Link {
    Link::new(id(&format!("{a}>{b}")), id(a), id(b), medium)
}

fn book(devices: Vec<Device>, links: Vec<Link>) -> AddressBook {
    AddressBook::new(&Arc::new(Document::new("Essai", devices, links).unwrap()))
}

/// Les équipements de chaque doublon.
fn clashes(book: &AddressBook) -> Vec<Vec<String>> {
    let names = |clash: Clash| {
        let mut names: Vec<String> = clash.places.iter().map(|(id, _)| id.to_string()).collect();
        names.dedup();
        names
    };
    let found: Vec<Vec<String>> = book.clashes().into_iter().map(names).collect();
    agree(book, &found);
    found
}

/// Les deux usages répondent la même chose : un équipement est dans un doublon si, et seulement si, il s'y voit des rivaux.
fn agree(book: &AddressBook, found: &[Vec<String>]) {
    let clashes = book.clashes();
    for device in book.document().devices() {
        let ports = device
            .interfaces
            .iter()
            .map(|port| (Some(&port.id), port.address.as_ref()));
        for (port, text) in std::iter::once((None, device.address.as_ref())).chain(ports) {
            let Some(text) = text else { continue };
            let others = book.others(&device.id, port, text);
            let place = (device.id.clone(), port.cloned());
            let clash = clashes.iter().find(|clash| clash.places.contains(&place));
            assert_eq!(clash.is_some(), !others.is_empty(), "{place:?} : {found:?}");
            for other in others {
                let mut places = clash.unwrap().places.iter();
                assert!(places.any(|(id, _)| *id == other), "{place:?} : {other}");
            }
        }
    }
}

#[test]
fn une_adresse_se_lit_avec_ou_sans_masque() {
    let good = [
        ("10.0.0.1", "10.0.0.1", None),
        ("  10.0.0.1/24 ", "10.0.0.1", Some(24)),
        ("10.0.0.1 / 24", "10.0.0.1", Some(24)),
        ("10.0.0.1 255.255.255.0", "10.0.0.1", Some(24)),
        ("10.0.0.1/255.255.255.255", "10.0.0.1", Some(32)),
        ("10.0.0.1/0.0.0.0", "10.0.0.1", Some(0)),
        ("2001:DB8:0:0::1/64", "2001:db8::1", Some(64)),
        ("::ffff:10.0.0.1", "10.0.0.1", None),
    ];
    for (text, address, prefix) in good {
        let address = address.parse().unwrap();
        assert_eq!(read(text), Ok(Written { address, prefix }), "{text}");
    }
    let bad = [
        "",
        "DHCP",
        "10.0.0",
        "10.0.0.256",
        "10.0.0.x",
        "10.0.0.10-20",
        "10.0.0.1, 10.0.0.2",
        "10.0.0.1 (VIP)",
        "10.0.0.1/",
        "10.0.0.1/abc",
        "10.0.0.1/-1",
        "10.0.0.1/+24",
        "fe80::1%eth0",
    ];
    for text in bad {
        assert_eq!(read(text), Err(Unread::NotAnAddress), "{text}");
    }
    for (text, most) in [
        ("10.0.0.1/33", 32),
        ("10.0.0.1/99999999999", 32),
        ("10.0.0.1/255.0.255.0", 32),
        ("2001:db8::1/129", 128),
    ] {
        assert_eq!(read(text), Err(Unread::WrongPrefix { most }), "{text}");
    }
}

/// Le masque ne change pas l'adresse, et deux écritures d'une même adresse sont la même.
#[test]
fn deux_equipements_ont_la_meme_adresse() {
    for (a, b) in [
        ("10.0.10.101/24", "10.0.10.101/24"),
        ("10.0.10.101/24", "10.0.10.101/16"),
        ("10.0.10.101", "10.0.10.101/25"),
        ("2001:db8::1/64", "2001:DB8:0::1"),
        ("10.0.0.0/31", "10.0.0.0/31"),
        ("203.0.113.5", "203.0.113.5"),
    ] {
        let with = |links| book(vec![device("pc", "PC-1", a), device("pc", "PC-2", b)], links);
        // Reliés, ou pas encore.
        for book in [with(vec![cable("PC-1", "PC-2")]), with(Vec::new())] {
            assert_eq!(clashes(&book), [["PC-1", "PC-2"]], "{a} {b}");
        }
    }
}

#[test]
fn ce_qui_n_est_pas_une_machine_ne_se_compare_pas() {
    for text in [
        "DHCP",
        "10.0.0.10-20",
        "0.0.0.0",
        "0.0.0.0/0",
        "127.0.0.1/8",
        "169.254.1.1/16",
        "224.0.0.5",
        "255.255.255.255",
        "10.0.20.0/24",
        "10.0.20.0",
        "10.0.20.255/24",
        "10.0.20.128/25",
        "::",
        "::1/128",
        "fe80::1/64",
        "ff02::1",
        "2001:db8::/64",
        "10.0.0.1/33",
    ] {
        let devices = vec![device("pc", "PC-1", text), device("pc", "PC-2", text)];
        assert!(
            clashes(&book(devices, vec![cable("PC-1", "PC-2")])).is_empty(),
            "{text}"
        );
    }
    // Sans masque, `.128` et `.255` peuvent être des machines d'un réseau plus grand.
    for text in ["10.0.20.128", "10.0.21.255", "10.0.21.0/23"] {
        let devices = vec![device("pc", "PC-1", text), device("pc", "PC-2", text)];
        assert_eq!(
            clashes(&book(devices, vec![cable("PC-1", "PC-2")])).len(),
            1,
            "{text}"
        );
    }
}

/// L'adresse de gestion d'un équipement est souvent celle d'un de ses ports.
#[test]
fn un_equipement_n_est_pas_le_double_de_lui_meme() {
    let ap = with_port(
        device("point-acces", "Borne", "10.0.99.21"),
        "eth0",
        PortNature::Physical,
        "10.0.99.21/24",
    );
    let ap = with_port(ap, "eth1", PortNature::Physical, "10.0.99.21/24");
    assert!(clashes(&book(vec![ap.clone()], Vec::new())).is_empty());
    // Un autre l'a aussi : une seule fois chacun, et tous les endroits sont dits.
    let both = book(vec![ap, device("pc", "PC-1", "10.0.99.21")], Vec::new());
    assert_eq!(clashes(&both), [["Borne", "PC-1"]]);
    assert_eq!(both.clashes()[0].places.len(), 4);
    assert_eq!(both.others(&id("PC-1"), None, "10.0.99.21"), [id("Borne")]);
}

#[test]
fn le_meme_equipement_dessine_deux_fois_ne_compte_pas() {
    let mut twin = device("pare-feu", "fw 1", "10.0.0.1");
    twin.name = " FW 1".to_owned();
    twin.id = id("autre");
    let devices = vec![device("pare-feu", "FW 1", "10.0.0.1"), twin.clone()];
    assert!(clashes(&book(devices.clone(), Vec::new())).is_empty());
    // Un troisième les gêne tous les deux.
    let devices = [devices, vec![device("pc", "PC-1", "10.0.0.1")]].concat();
    assert_eq!(clashes(&book(devices, Vec::new())), [["FW 1", "autre", "PC-1"]]);
    // Le même nom pour deux types : ce sont deux équipements.
    let mut other = device("pc", "a", "10.0.0.1");
    other.name = "Accueil".to_owned();
    let devices = vec![other, device("imprimante", "Accueil", "10.0.0.1")];
    assert_eq!(clashes(&book(devices, Vec::new())).len(), 1);
    // Deux équipements sans nom ne sont pas le même.
    let mut nameless = [device("pc", "a", "10.0.0.1"), device("pc", "b", "10.0.0.1")];
    for device in &mut nameless {
        device.name = " ".to_owned();
    }
    assert_eq!(clashes(&book(nameless.to_vec(), Vec::new())).len(), 1);
}

#[test]
fn une_adresse_partagee_expres_ne_compte_pas() {
    let pair = |medium| {
        let devices = vec![
            device("pare-feu", "FW-1", "10.0.0.1"),
            device("pare-feu", "FW-2", "10.0.0.1"),
        ];
        clashes(&book(devices, vec![link("FW-1", "FW-2", medium)])).len()
    };
    assert_eq!((pair(Medium::HighAvailability), pair(Medium::Copper)), (0, 1));

    // Un câble ordinaire entre deux ports qui le disent.
    let named = |a: &str, b: &str| {
        let devices = [("FW-1", a), ("FW-2", b)].map(|(own, port)| {
            let mut own = device("pare-feu", own, "10.0.0.1");
            own.interfaces.push(Interface::new(id("p"), port));
            own
        });
        let mut cable = cable("FW-1", "FW-2");
        (cable.a.interface, cable.b.interface) = (Some(id("p")), Some(id("p")));
        clashes(&book(devices.into(), vec![cable])).len()
    };
    assert_eq!((named("HA", "HA"), named("ha1", "HA-A")), (0, 0));
    assert_eq!((named("HA", "port2"), named("LAN", "port2")), (1, 1));

    // Une pile dessinée en deux switchs. Ces lettres au milieu d'un mot ne disent rien.
    for (a, b) in [
        ("Stack1", "Stack2"),
        ("Pile 1", "pile 2"),
        ("StackPort1/1", "StackPort2/1"),
        ("IRF-Port1", "IRF-Port2"),
        ("VSL", "vsl 2"),
        ("Sync", "pfsync0"),
    ] {
        assert_eq!(named(a, b), 0, "{a} {b}");
    }
    for name in ["async", "compile", "Haut 1", "empile2", "synchro"] {
        assert_eq!(named(name, name), 1, "{name}");
    }
    assert_eq!(named("Stack1", "1/25"), 1);

    let gateways = |nature, name: &str| {
        let devices = ["SW-1", "SW-2"]
            .map(|own| with_port(device("switch-coeur", own, ""), name, nature, "10.0.10.1/24"));
        clashes(&book(devices.into(), vec![cable("SW-1", "SW-2")])).len()
    };
    assert_eq!(gateways(PortNature::Physical, "1/1"), 1);
    assert_eq!(gateways(PortNature::Vlan, "Vlan10"), 0);
    assert_eq!(gateways(PortNature::Loopback, "Lo0"), 0);
    assert_eq!(gateways(PortNature::Physical, "VRRP 10"), 0);
    assert_eq!(gateways(PortNature::Physical, "vip1"), 0);
    // « Vipère » n'est pas « VIP ».
    assert_eq!(gateways(PortNature::Physical, "Vipère"), 1);

    let with = |kind: &str, name: &str| {
        let devices = vec![device("esxi", "Hôte", "10.0.0.1"), device(kind, name, "10.0.0.1")];
        clashes(&book(devices, vec![cable("Hôte", name)])).len()
    };
    assert_eq!(with("machine-virtuelle", "VM-1"), 1);
    for (kind, name) in [
        ("conteneur", "Web"),
        ("compose", "Pile"),
        ("cluster-virtualisation", "Ensemble"),
        ("cluster-kubernetes", "K8s"),
        ("serveur", "Cluster SQL"),
        ("serveur", "Virtual IP"),
        ("switch", "Pile étage 1"),
        ("switch", "SW-Stack2"),
        ("internet", "Internet"),
        ("reseau-distant", "Siège"),
    ] {
        assert_eq!(with(kind, name), 0, "{kind} {name}");
    }
}

/// La passerelle d'un VLAN n'en gêne pas une autre, mais un poste qui a pris son adresse les gêne toutes.
#[test]
fn un_poste_a_pris_l_adresse_d_une_passerelle() {
    let gateway = |name| {
        with_port(
            device("switch-coeur", name, ""),
            "Vlan10",
            PortNature::Vlan,
            "10.0.10.1/24",
        )
    };
    let devices = vec![
        gateway("SW-1"),
        gateway("SW-2"),
        device("pc", "PC-1", "10.0.10.1/24"),
    ];
    let book = book(devices, vec![cable("SW-1", "SW-2"), cable("SW-2", "PC-1")]);
    assert_eq!(clashes(&book), [["SW-1", "SW-2", "PC-1"]]);
    assert_eq!(
        book.others(&id("SW-1"), Some(&id("Vlan10")), "10.0.10.1/24"),
        [id("PC-1")]
    );
}

/// Un switch se gère par l'adresse de son VLAN, que son voisin porte aussi.
#[test]
fn l_adresse_de_gestion_peut_etre_une_passerelle() {
    let switch = |name, managed: &str| {
        let own = device("switch-coeur", name, managed);
        with_port(own, "Vlan10", PortNature::Vlan, "10.0.10.1/24")
    };
    let with = |first: Device, other: Device| {
        let links = vec![cable(&first.name, &other.name)];
        book(vec![first, other], links)
    };
    assert!(clashes(&with(switch("C1", "10.0.10.1"), switch("C2", ""))).is_empty());
    assert!(clashes(&with(switch("C1", "10.0.10.1"), switch("C2", "10.0.10.1/24"))).is_empty());
    // Avant d'être écrite, elle se juge pareil.
    let typing = with(switch("C1", ""), switch("C2", ""));
    assert!(typing.others(&id("C1"), None, "10.0.10.1").is_empty());
    // Une autre adresse de gestion ne l'est pas, et un poste n'a rien à y faire.
    let plain = with(switch("C1", "10.0.10.2"), switch("C2", "10.0.10.2"));
    assert_eq!(clashes(&plain), [["C1", "C2"]]);
    let taken = with(switch("C1", "10.0.10.1"), device("pc", "PC-1", "10.0.10.1"));
    assert_eq!(clashes(&taken), [["C1", "PC-1"]]);
}

#[test]
fn un_port_coupe_ne_repond_pas() {
    let with = |disabled| {
        let mut old = with_port(
            device("serveur", "Ancien", ""),
            "eth0",
            PortNature::Physical,
            "10.0.0.5",
        );
        old.interfaces[0].disabled = disabled;
        let book = book(vec![old, device("serveur", "Neuf", "10.0.0.5")], Vec::new());
        assert_eq!(
            book.others(&id("Ancien"), Some(&id("eth0")), "10.0.0.5")
                .is_empty(),
            disabled
        );
        clashes(&book).len()
    };
    assert_eq!((with(false), with(true)), (1, 0));
}

/// « Aussi sur le port 1/2. »
#[test]
fn un_autre_port_du_meme_equipement_a_deja_l_adresse() {
    let with = |change: fn(&mut Device), bundled: bool| {
        let mut own = device("routeur", "R-1", "10.0.0.1");
        for (port, address) in [
            ("1/1", "10.0.0.1/24"),
            ("1/2", "10.0.0.1/24"),
            ("1/3", "10.0.1.1/24"),
        ] {
            own = with_port(own, port, PortNature::Physical, address);
        }
        change(&mut own);
        let members = vec![id("1/1"), id("1/2")];
        let group = kyf_model::Aggregate::new(id("po"), id("R-1"), "Po1", members);
        let document = Document::new("Essai", vec![own], Vec::new()).unwrap();
        let groups = if bundled { vec![group] } else { Vec::new() };
        AddressBook::new(&Arc::new(document.with_aggregates(groups).unwrap()))
    };
    let same = with(|_| (), false);
    assert_eq!(
        same.other_port(&id("R-1"), &id("1/1"), "10.0.0.1"),
        Some(id("1/2"))
    );
    assert_eq!(
        same.other_port(&id("R-1"), &id("1/3"), "10.0.0.1/8"),
        Some(id("1/1"))
    );
    for text in ["10.0.1.1", "10.0.9.9", "DHCP", ""] {
        assert_eq!(same.other_port(&id("R-1"), &id("1/3"), text), None, "{text}");
    }
    assert_eq!(same.other_port(&id("R-1"), &id("1/9"), "10.0.0.1"), None);
    // Ce n'est pas un doublon entre deux équipements.
    assert!(same.others(&id("R-1"), Some(&id("1/1")), "10.0.0.1").is_empty());
    let cut = with(|own| own.interfaces[1].disabled = true, false);
    assert_eq!(cut.other_port(&id("R-1"), &id("1/1"), "10.0.0.1"), None);
    let bundled = with(|_| (), true);
    assert_eq!(bundled.other_port(&id("R-1"), &id("1/1"), "10.0.0.1"), None);
}

#[test]
fn deux_sites_peuvent_avoir_la_meme_adresse_privee() {
    let sites = |a: &str, b: &str, links: Vec<Link>| {
        let devices = vec![
            device("internet", "Internet", ""),
            device("switch", "SW-A", ""),
            device("pc", "PC-A", a),
            device("switch", "SW-B", ""),
            device("pc", "PC-B", b),
            device("pc", "PC-C", ""),
        ];
        let links = [vec![cable("SW-A", "PC-A"), cable("SW-B", "PC-B")], links].concat();
        book(devices, links)
    };
    let own = "192.168.1.10/24";
    // Rien ne les relie, puis l'extérieur seulement, puis un câble à nous.
    assert!(clashes(&sites(own, own, Vec::new())).is_empty());
    let outside = vec![cable("Internet", "SW-A"), cable("Internet", "SW-B")];
    let apart = sites(own, own, outside.clone());
    assert!(clashes(&apart).is_empty());
    assert_eq!(
        clashes(&sites(own, own, vec![cable("SW-A", "SW-B")])),
        [["PC-A", "PC-B"]]
    );
    // Une adresse publique est la même partout, une IPv6 aussi, sauf les adresses locales.
    for (text, count) in [
        ("203.0.113.5", 1),
        ("2001:db8::5", 1),
        ("fd00::5", 0),
        ("100.64.0.5", 0),
    ] {
        assert_eq!(
            clashes(&sites(text, text, outside.clone())).len(),
            count,
            "{text}"
        );
    }
    // Un équipement encore sans câble va avec le premier site.
    assert_eq!(apart.others(&id("PC-C"), None, own), [id("PC-A")]);
}

#[test]
fn une_adresse_publique_se_note_aussi_sur_ce_qui_la_traduit() {
    let with = |kind: &str, address: &str| {
        let devices = vec![
            device(kind, "Devant", address),
            device("serveur", "SRV-Web", address),
        ];
        clashes(&book(devices, vec![cable("Devant", "SRV-Web")])).len()
    };
    for kind in ["modem", "routeur", "pare-feu", "repartiteur"] {
        assert_eq!(
            (with(kind, "203.0.113.5"), with(kind, "10.0.0.5")),
            (0, 1),
            "{kind}"
        );
        // En IPv6, rien ne se traduit.
        assert_eq!(with(kind, "2001:db8::5"), 1, "{kind}");
    }
    assert_eq!(with("switch", "203.0.113.5"), 1);
}

/// Avant même que le document change : c'est ce que demande un champ que l'on vient de remplir.
#[test]
fn on_demande_qui_a_deja_une_adresse() {
    let devices = vec![
        device("pc", "PC-101", "10.0.10.101/24"),
        with_port(
            device("pc", "PC-201", "10.0.10.201"),
            "eth0",
            PortNature::Physical,
            "DHCP",
        ),
        with_port(
            device("switch", "SW-1", ""),
            "Lo0",
            PortNature::Loopback,
            "10.0.10.9/32",
        ),
        device("pc", "PC-301", "10.0.10.101"),
    ];
    let book = book(devices, Vec::new());
    let ask = |device: &str, port: Option<&str>, text: &str| {
        let others = book.others(&id(device), port.map(id).as_ref(), text);
        others.iter().map(ToString::to_string).collect::<Vec<_>>()
    };
    assert_eq!(ask("PC-201", None, "10.0.10.101"), ["PC-101", "PC-301"]);
    assert_eq!(ask("PC-201", Some("eth0"), "10.0.10.101/8"), ["PC-101", "PC-301"]);
    assert_eq!(ask("PC-101", None, "10.0.10.101"), ["PC-301"]);
    for text in ["10.0.10.10", "10.0.10.201", "DHCP", "", "10.0.10.101/33"] {
        assert!(ask("PC-201", None, text).is_empty(), "{text}");
    }
    // Une boucle locale est partagée exprès ; un port ou un équipement inconnu n'a rien à dire.
    assert!(ask("SW-1", Some("Lo0"), "10.0.10.101").is_empty());
    assert!(ask("SW-1", Some("Lo9"), "10.0.10.101").is_empty());
    assert!(ask("PC-999", None, "10.0.10.101").is_empty());
}

/// Le lien de haute disponibilité passe souvent par un switch : chacun garde son port pour le dire.
#[test]
fn une_paire_reliee_par_un_switch_partage_son_adresse() {
    let port = |mut device: Device, name: &str, disabled: bool| {
        device.interfaces.push(Interface {
            disabled,
            ..Interface::new(id(name), name)
        });
        device
    };
    let through = |kinds: [&str; 2], ports: [&str; 2], disabled: bool| {
        let [a, b] = [("FW-1", 0), ("FW-2", 1)]
            .map(|(name, rank)| port(device(kinds[rank], name, "10.0.0.1"), ports[rank], disabled));
        let mut links = vec![cable("FW-1", "SW"), cable("FW-2", "SW")];
        for (link, name) in links.iter_mut().zip(ports) {
            link.a.interface = Some(id(name));
        }
        clashes(&book(vec![a, b, device("switch", "SW", "10.0.0.2")], links)).len()
    };
    let firewalls = ["pare-feu", "pare-feu"];
    assert_eq!(through(firewalls, ["HA1", "HA2"], false), 0);
    assert_eq!(through(firewalls, ["heartbeat", "pfsync0"], false), 0);
    assert_eq!(through(firewalls, ["HA1", "port2"], false), 1);
    // Une pile ne passe pas par un switch, et un port coupé ne sert à rien.
    assert_eq!(through(firewalls, ["Stack1", "Stack2"], false), 1);
    assert_eq!(through(firewalls, ["HA1", "HA2"], true), 1);
    assert_eq!(through(["pare-feu", "routeur"], ["HA1", "HA2"], false), 1);

    // Un pare-feu qui a déjà son double n'en a pas un autre ailleurs.
    let names = ["FW-1", "FW-2", "FW-3", "FW-4"];
    let addresses = ["10.0.0.1", "", "10.0.0.1", ""];
    let devices = names.into_iter().zip(addresses);
    let mut devices: Vec<Device> = devices
        .map(|(name, address)| port(device("pare-feu", name, address), "HA1", false))
        .collect();
    devices.push(device("switch", "SW", ""));
    let mut links = vec![cable("FW-1", "FW-2"), cable("FW-3", "FW-4")];
    for link in &mut links {
        (link.a.interface, link.b.interface) = (Some(id("HA1")), Some(id("HA1")));
    }
    links.extend(names.map(|name| cable(name, "SW")));
    assert_eq!(clashes(&book(devices, links)), [["FW-1", "FW-3"]]);
}

/// Au hasard : le compte rapide dit la même chose que la règle, deux à deux.
#[test]
fn le_compte_et_la_regle_disent_la_meme_chose() {
    let mut seed = 7_u64;
    let mut roll = |most: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) % most
    };
    let kinds = ["pc", "pare-feu", "internet", "switch", "conteneur"];
    let texts = ["10.0.0.1", "203.0.113.5", "10.0.0.2/24", "DHCP"];
    let mut seen = 0;
    for _ in 0..2_000 {
        let count = 2 + roll(6);
        let devices: Vec<Device> = (0..count)
            .map(|rank| {
                let mut own = device(
                    kinds[roll(5) as usize],
                    &rank.to_string(),
                    texts[roll(4) as usize],
                );
                own.name = ["A", "B", "C", "D", ""][roll(5) as usize].to_owned();
                let nature = [PortNature::Vlan, PortNature::Physical][roll(2) as usize];
                if roll(2) == 0 {
                    let name = ["p", "HA"][roll(2) as usize];
                    own = with_port(own, name, nature, texts[roll(4) as usize]);
                }
                own
            })
            .collect();
        let links = (0..roll(6)).map(|rank| {
            let medium = [Medium::Copper, Medium::HighAvailability][roll(2) as usize];
            let (a, b) = (roll(count).to_string(), roll(count).to_string());
            Link::new(id(&format!("l{rank}")), id(&a), id(&b), medium)
        });
        let links = links.collect();
        seen += clashes(&book(devices, links)).len();
    }
    assert!(seen > 500, "{seen}");
}

/// Les temps, à 2 000 équipements puis au pire cas permis. Ils sont écrits, et bornés très largement.
#[test]
fn lire_toutes_les_adresses_est_rapide() {
    let real = crate::samples::generated(2_000).unwrap();
    // 500 000 ports, 20 000 équipements. D'abord chacun la sienne, puis tous la même.
    let worst = |same: bool, name: fn(usize) -> String| {
        let devices = (0..20_000_usize).map(|rank| {
            let mut own = device("switch", &rank.to_string(), "");
            own.name = name(rank);
            own.interfaces = (0..25_usize)
                .map(|port| Interface {
                    address: Some(if same {
                        "10.0.0.1/8".to_owned()
                    } else {
                        let number = u32::try_from(rank * 25 + port + 1).unwrap();
                        format!("{}/8", Ipv4Addr::from_bits(0x0a00_0000 + number))
                    }),
                    ..Interface::new(id(&port.to_string()), port.to_string())
                })
                .collect();
            own
        });
        Document::new("Pire cas", devices.collect(), Vec::new()).unwrap()
    };
    let empty = {
        let devices = (0..20_000_usize).map(|rank| {
            let mut own = device("switch", &rank.to_string(), "");
            own.interfaces = (0..25_usize)
                .map(|port| Interface::new(id(&port.to_string()), port.to_string()))
                .collect();
            own
        });
        Document::new("Sans adresse", devices.collect(), Vec::new()).unwrap()
    };
    let cases = [
        ("2 000 équipements", real, 0),
        ("500 000 ports sans adresse", empty, 0),
        ("500 000 adresses", worst(false, |rank| rank.to_string()), 0),
        ("500 000 fois la même", worst(true, |rank| rank.to_string()), 1),
        ("la même, et le même nom", worst(true, |_| "SW".to_owned()), 0),
    ];
    for (name, document, count) in cases {
        let document = Arc::new(document);
        let clock = Instant::now();
        let book = AddressBook::new(&document);
        let built = clock.elapsed();
        let found = book.clashes();
        let listed = clock.elapsed() - built;
        let first = &document.devices()[1];
        let clock = Instant::now();
        let others = book.others(&first.id, None, "10.0.0.1");
        let asked = clock.elapsed();
        eprintln!(
            "{name} : table {built:?}, doublons {listed:?}, une question {asked:?}, {} autres",
            others.len()
        );
        assert_eq!(found.len(), count, "{name}");
        assert!((built + listed + asked).as_secs() < 20, "{name}");
    }
}

/// Une table se calcule sur un autre fil, et se garde.
#[test]
fn une_table_passe_d_un_fil_a_l_autre() {
    fn shared<T: Send + Sync + 'static>() {}
    shared::<AddressBook>();
}
