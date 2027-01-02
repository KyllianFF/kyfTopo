//! La règle : une adresse qui apparaît quelque part, même mal écrite, n'est jamais dite libre.

use super::*;
use kyf_model::{Area, Extent, LinkDetails, Note, NoteKind, Relation, RelationKind};

fn office() -> Vec<Vlan> {
    vec![vlan(10, "Bureaux", &["10.0.10.0/24"])]
}

fn is_free(own: &Addressing, address: &str) -> bool {
    let at = key(ip(address));
    let mut gaps = own.ranges.iter().flat_map(|range| &range.content.gaps);
    gaps.any(|(first, last)| (key(*first)..=key(*last)).contains(&at))
}

/// Ce que répond la recherche.
fn found(own: &Addressing, text: &str) -> Vec<String> {
    let lines = own.search(text);
    let all = lines.iter().map(|line| own.tell(*line, text).unwrap().spoken());
    all.collect()
}

#[track_caller]
fn is_never_free(own: &Addressing, address: &str) {
    assert!(!is_free(own, address), "{address} est dans un trou");
    for range in &own.ranges {
        assert_ne!(range.content.next(), Some(ip(address)));
    }
    let said = found(own, address);
    assert!(!said.iter().any(|line| line.contains("Libre")), "{said:?}");
    assert!(
        !said.iter().any(|line| line.contains("Pas sur ce schéma")),
        "{said:?}"
    );
}

/// Toutes les façons de mal écrire une adresse, sur l'équipement, sur son port ou en plus.
#[test]
fn une_adresse_mal_ecrite_est_prise_et_s_annonce() {
    let texts = [
        "10.0.10.1 (VIP)",
        "10.0.10.1/33",
        "10.0.10.1, 10.0.10.2",
        "10.0.10.1 255.0.255.0",
        "10.0.10.1/24 (gestion)",
        "10.0.10.1/24,",
        "10.0.10.01/24",
        "010.000.010.001",
        "10.0.10.1:443",
        "10.0.10.1%eth0",
        "https://10.0.10.1",
        "10.0.10.1\u{200b}",
        "VIP:10.0.10.1",
        "1.10.0.10.1",
        "10.0.10[.]1",
        "１０.0.10.1",
    ];
    for text in texts {
        let port = with_port(pc("PC-1", ""), "eth0", PortNature::Physical, text);
        let mut more = with_port(pc("PC-1", ""), "eth0", PortNature::Physical, "");
        more.interfaces[0].details = Some(Arc::new(PortDetails {
            more_addresses: vec![text.to_owned()],
            ..PortDetails::default()
        }));
        for device in [pc("PC-1", text), port, more] {
            let own = own(vec![device, pc("PC-2", "10.0.10.9/24")], office());
            is_never_free(&own, "10.0.10.1");
            let content = &range(&own, "10.0.10.0/24").content;
            assert_eq!(content.taken[0].address, ip("10.0.10.1"), "{text}");
            assert_eq!(content.taken[0].holders[0].device, 0, "{text}");
            let told: Vec<&str> = own.uncounted.iter().map(|one| one.text.as_str()).collect();
            assert_eq!(told, [text]);
        }
    }
    let both = own(vec![pc("PC-1", "10.0.10.1, 10.0.10.2")], office());
    is_never_free(&both, "10.0.10.2");
    assert_eq!(range(&both, "10.0.10.0/24").content.next(), Some(ip("10.0.10.3")));
    let six = own(
        vec![pc("PC-1", "[2001:DB8::1]:443"), pc("PC-2", "2001:db8::2/129")],
        vec![vlan(10, "Six", &["2001:db8::/64"])],
    );
    is_never_free(&six, "2001:db8::1");
    is_never_free(&six, "2001:db8::2");
}

/// Une suite prend tout ce qu'elle contient, si elle tient dans un même /24. Sinon, ce sont les deux bouts d'un lien.
#[test]
fn une_suite_d_adresses_n_est_pas_libre() {
    for text in [
        "10.0.10.1-10.0.10.20",
        "10.0.10.1-20",
        "10.0.10.1/24-10.0.10.20/24",
    ] {
        let own = own(vec![pc("PC-1", text)], office());
        for address in ["10.0.10.1", "10.0.10.2", "10.0.10.19", "10.0.10.20"] {
            is_never_free(&own, address);
        }
        assert!(is_free(&own, "10.0.10.21"), "{text}");
        let all = own.lines(Opened::Range(0));
        let told: Vec<String> = all
            .iter()
            .map(|line| own.tell(*line, "").unwrap().spoken())
            .collect();
        assert_eq!(told[1], "10.0.10.2 à 10.0.10.19, À vérifier, écrite sur PC-1");
    }
    let own = own(
        vec![pc("VPN 10.0.10.1-10.0.20.1", "10.0.10.9/24")],
        vec![
            vlan(10, "Bureaux", &["10.0.10.0/24"]),
            vlan(20, "Serveurs", &["10.0.20.0/24"]),
        ],
    );
    is_never_free(&own, "10.0.10.1");
    is_never_free(&own, "10.0.20.1");
    assert!(is_free(&own, "10.0.10.2"));
}

#[test]
fn une_passerelle_mal_ecrite_est_prise_et_s_annonce() {
    for text in ["10.0.10.1 (HSRP)", "10.0.10.1/33", "via 10.0.10.1"] {
        let devices = ["PC-1", "PC-2", "PC-3"].map(|name| through(pc(name, ""), text));
        let own = own(devices.to_vec(), office());
        is_never_free(&own, "10.0.10.1");
        let taken = &range(&own, "10.0.10.0/24").content.taken;
        assert!(taken[0].is_gateway, "{text}");
        // Le même texte ne s'annonce qu'une fois : tout un étage a la même passerelle.
        let told: Vec<&str> = own.uncounted.iter().map(|one| one.text.as_str()).collect();
        assert_eq!(told, [text]);
        let line = own.tell(Line::Left(0), "").unwrap().spoken();
        let why = if text.ends_with("/33") {
            "passerelle, masque impossible"
        } else {
            "passerelle mal écrite"
        };
        assert_eq!(line, format!("{text}, PC-1 et 2 autres, {why}, tenue pour prise"));
    }
    let own = own(
        vec![through(pc("PC-1", "10.0.10.9/24"), "10.0.10.0/24")],
        office(),
    );
    assert_eq!(own.uncounted[0].reason, Reason::Network);
    // Lisible, mais dans aucune plage : elle est quand même sur le schéma.
    let away = super::own(vec![through(pc("PC-1", ""), "10.9.9.1")], office());
    is_never_free(&away, "10.9.9.1");
}

/// Dans un nom, une description, un DNS, une note : elle ne compte pas, mais elle ne se propose pas, et la recherche le dit.
#[test]
fn une_adresse_ecrite_ailleurs_est_a_verifier() {
    let details = |own: DeviceDetails| {
        let mut device = pc("PC-1", "");
        device.details = Some(Arc::new(own));
        device
    };
    let text = || "voir 10.0.10.1.".to_owned();
    let noted = [
        pc("Ancien 10.0.10.1", ""),
        with_port(pc("PC-1", ""), "vers 10.0.10.1", PortNature::Physical, ""),
        details(DeviceDetails {
            description: text(),
            ..DeviceDetails::default()
        }),
        details(DeviceDetails {
            dns: "10.0.10.1, 1.1.1.1".to_owned(),
            ..DeviceDetails::default()
        }),
        details(DeviceDetails {
            tags: vec![text()],
            ..DeviceDetails::default()
        }),
    ];
    for device in noted {
        let own = own(vec![device], office());
        is_never_free(&own, "10.0.10.1");
        let content = &range(&own, "10.0.10.0/24").content;
        assert!(content.taken.is_empty());
        assert_eq!((content.free, content.next()), (253, Some(ip("10.0.10.2"))));
        assert!(own.uncounted.is_empty());
        assert_eq!(own.points(), 0);
        let said = found(&own, "10.0.10.1").join(" ");
        assert!(
            said.contains("À vérifier") && said.contains("Écrite sur"),
            "{said}"
        );
        let all = own.lines(Opened::Range(0));
        let first = own.tell(all[0], "").unwrap();
        assert!(
            first.spoken().starts_with("10.0.10.1, À vérifier"),
            "{}",
            first.spoken()
        );
        // De là, on va à l'équipement.
        assert!(first.holder.is_some());
    }

    let plain = document(vec![pc("A", ""), pc("B", "")], vec![cable("A", "B")], office());
    let mut links = plain.links().to_vec();
    links[0].details = Some(Arc::new(LinkDetails {
        name: text(),
        ..LinkDetails::default()
    }));
    let size = Extent {
        width: 200.0,
        height: 100.0,
    };
    let mut area = Area::new(id("z"), Position::default(), size);
    area.name = text();
    let written = format!("Réservé :\n{}", text());
    let note = Note::new(id("n"), NoteKind::default(), written, Position::default());
    let relation = Relation {
        name: text(),
        ..Relation::new(id("r"), RelationKind::Dependency, id("A"), id("B"))
    };
    let base = || (*plain).clone();
    let wired = Document::new("Essai", plain.devices().to_vec(), links).unwrap();
    let all = [
        wired.with_vlans(office()).unwrap(),
        base().with_areas(vec![area]).unwrap(),
        base().with_notes(vec![note]).unwrap(),
        base().with_relations(vec![relation]).unwrap(),
        base()
            .with_vlans(vec![vlan(10, "LAN 10.0.10.1", &["10.0.10.0/24"])])
            .unwrap(),
        base()
            .with_vlans(vec![vlan(10, "LAN", &["10.0.10.1/24"])])
            .unwrap(),
        base()
            .with_vlans(vec![vlan(10, "LAN", &["10.0.10.0/24", "10.0.10.1"])])
            .unwrap(),
        Document::new("Essai 10.0.10.1", Vec::new(), Vec::new())
            .unwrap()
            .with_vlans(office())
            .unwrap(),
    ];
    for (rank, document) in all.into_iter().enumerate() {
        let own = Addressing::new(&Arc::new(document));
        is_never_free(&own, "10.0.10.1");
        assert_eq!(own.ranges[0].content.next(), Some(ip("10.0.10.2")), "cas {rank}");
    }
    // Ce qui n'en est pas une ne retient rien.
    for text in [
        "Version 10.0.10",
        "10.0.10.300",
        "Gi1/0/1",
        "1000.0.10.1",
        "12:30",
    ] {
        let own = own(vec![pc(text, "")], office());
        assert_eq!(range(&own, "10.0.10.0/24").content.free, 254, "{text}");
    }
}

/// Son masque à elle en fait un réseau ou une diffusion ; dans la plage déclarée, c'est une adresse comme une autre.
#[test]
fn au_milieu_d_un_23_rien_n_est_libre_par_erreur() {
    for text in ["10.0.11.0/24", "10.0.10.255/24", "10.0.11.0", "10.0.10.255"] {
        let own = own(
            vec![pc("PC-1", text)],
            vec![vlan(12, "Ateliers", &["10.0.10.0/23"])],
        );
        let address = text.split('/').next().unwrap();
        is_never_free(&own, address);
        assert_eq!(own.uncounted.len(), usize::from(text.contains('/')), "{text}");
        let taken = &range(&own, "10.0.10.0/23").content.taken;
        assert_eq!(taken[0].holders[0].device, 0, "{text}");
    }
}

/// Une adresse en remplace une autre de la même famille, ou rien.
#[test]
fn une_ipv6_hors_de_sa_plage_ne_recoit_pas_une_ipv4() {
    let spare = |address: &str, subnets: &[&str]| {
        let port = with_port(pc("PC-1", ""), "eth0", PortNature::Physical, address);
        let switch = with_port(device("switch", "SW", ""), "Gi1", PortNature::Physical, "");
        let own = Addressing::new(&document(
            vec![port, within(switch, 10), pc("PC-2", "2001:db8:10::")],
            vec![cable("PC-1:eth0", "SW:Gi1")],
            vec![
                vlan(10, "Bureaux", subnets),
                vlan(20, "Serveurs", &["10.0.20.0/24", "2001:db8:20::/64"]),
            ],
        ));
        assert_eq!(own.strays.len(), 1);
        own.spare(&id("PC-1"), Some(&id("eth0"))).map(|(_, own)| own)
    };
    let both = ["10.0.10.0/24", "2001:db8:10::/64"];
    assert_eq!(spare("2001:db8:20::5/64", &both), Some(ip("2001:db8:10::1")));
    assert_eq!(spare("10.0.20.5/24", &both), Some(ip("10.0.10.1")));
    // La plage IPv6 est pleine : il n'y a rien à donner.
    let full = ["10.0.10.0/24", "2001:db8:10::/128"];
    assert_eq!(spare("2001:db8:20::5/64", &full), None);
}

/// Une adresse en plus compte autant que la première, ici comme dans la Revue.
#[test]
fn une_adresse_secondaire_en_double_s_annonce() {
    let mut first = with_port(pc("PC-1", ""), "eth0", PortNature::Physical, "10.0.10.1/24");
    first.interfaces[0].details = Some(Arc::new(PortDetails {
        more_addresses: vec!["10.0.10.2/24".to_owned()],
        ..PortDetails::default()
    }));
    let document = document(vec![first, pc("PC-2", "10.0.10.2/24")], Vec::new(), office());
    let own = Addressing::new(&document);
    let content = &range(&own, "10.0.10.0/24").content;
    assert_eq!(content.taken[1].clashes, [vec![0, 1]]);
    assert_eq!((content.doubles, own.points()), (1, 1));
    let clashes = AddressBook::new(&document).clashes();
    assert_eq!(clashes.len(), 1);
    assert_eq!(
        clashes[0].places,
        [(id("PC-1"), Some(id("eth0"))), (id("PC-2"), None)]
    );
    let review = crate::review::review(&document);
    let mut rules = review.findings.iter().map(|one| one.rule);
    assert!(rules.any(|rule| rule == crate::review::Rule::SameAddress));
}
