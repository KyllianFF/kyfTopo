use super::*;
use kyf_model::{Aggregate, End};

/// `A 10`, `T 10,20`, `U 99 T 10,20`, `H 10 T 30` ; vide : rien de noté.
fn vlans(text: &str) -> Option<PortVlans> {
    let words: Vec<&str> = text.split(' ').collect();
    let vlan = |text: &str| VlanId::new(text.parse().unwrap());
    let (mode, untagged, tagged) = match words[..] {
        [""] => return None,
        ["trunk"] => (PortMode::Trunk, None, None),
        ["A", own] => (PortMode::Access, vlan(own), None),
        ["A", own, "T", list] => (PortMode::Access, vlan(own), VlanList::parse(list)),
        ["U", own] => (PortMode::Trunk, vlan(own), None),
        ["T", list] => (PortMode::Trunk, None, VlanList::parse(list)),
        ["U", own, "T", list] => (PortMode::Trunk, vlan(own), VlanList::parse(list)),
        ["H", own, "T", list] => (PortMode::Hybrid, vlan(own), VlanList::parse(list)),
        _ => panic!("{text}"),
    };
    Some(PortVlans {
        mode,
        untagged,
        tagged,
        voice: None,
    })
}

fn with_port(kind: &str, name: &str, port: &str, own: &str) -> Device {
    let mut device = device(kind, name);
    device.interfaces.push(Interface {
        vlans: vlans(own),
        ..Interface::new(id(port), port)
    });
    device
}

fn end(device: &str, port: &str) -> End {
    End {
        device: id(device),
        interface: Some(id(port)),
    }
}

/// Deux équipements et un câble, puis ce qu'on y change.
fn pair_with([a, b]: [(&str, &str); 2], medium: Medium, change: impl Fn(&mut Interface)) -> Option<String> {
    let mut devices = vec![with_port(a.0, "A", "1", a.1), with_port(b.0, "B", "2", b.1)];
    change(&mut devices[0].interfaces[0]);
    let link = Link::new(id("l"), end("A", "1"), end("B", "2"), medium);
    let mut found = reviewed(devices, vec![link]);
    assert!(found.len() <= 1);
    found.pop().map(|finding| {
        assert_eq!(
            (finding.id.as_str(), finding.links.as_slice()),
            ("vlan:l", &[id("l")][..])
        );
        finding.reason
    })
}

fn pair(a: (&str, &str), b: (&str, &str)) -> Option<String> {
    pair_with([a, b], Medium::Copper, |_| ())
}

/// Entre deux switchs, dans les deux sens.
fn switches(a: &str, b: &str) -> Option<String> {
    let found = pair(("switch", a), ("switch-coeur", b));
    let back = pair(("switch", b), ("switch-coeur", a));
    assert_eq!(found.is_some(), back.is_some(), "{a} | {b}");
    found
}

#[test]
fn deux_switchs_n_ont_pas_les_memes_vlan() {
    let lost = |a: &str, b: &str, end: &str| {
        let (of_a, of_b) = (a.trim_start_matches("T "), b.trim_start_matches("T "));
        let word = if of_a.contains([',', '-']) {
            "Tagués"
        } else {
            "Tagué"
        };
        let said = format!("{word} {of_a} d'un côté, {of_b} de l'autre : {end}.");
        assert_eq!(switches(a, b), Some(said));
    };
    lost("T 10,30,99", "T 10,99", "le VLAN 30 ne passe pas");
    lost("T 10,99", "T 10,30,99", "le VLAN 30 ne passe pas");
    lost("T 10,20", "T 10,30", "les VLAN 20,30 ne passent pas");
    lost("T 10-20", "T 10-15", "les VLAN 16-20 ne passent pas");
    lost("T 2-1000", "T 2-999", "le VLAN 1000 ne passe pas");
    lost("T 4094", "T 1", "les VLAN 1,4094 ne passent pas");
    assert_eq!(
        switches("U 1 T 10", "U 99 T 10").as_deref(),
        Some("Non tagué 1 d'un côté, 99 de l'autre : les deux VLAN peuvent se mélanger, ou être bloqués.")
    );
    assert_eq!(
        switches("A 10", "A 20").as_deref(),
        Some("Non tagué 10 d'un côté, 20 de l'autre : les deux VLAN peuvent se mélanger, ou être bloqués.")
    );
    // Les deux à la fois.
    assert_eq!(
        switches("U 1 T 10,20", "U 99 T 10").as_deref(),
        Some(
            "Tagués 10,20 d'un côté, 10 de l'autre : le VLAN 20 ne passe pas. Non tagué 1 d'un côté, 99 de l'autre : les deux VLAN peuvent se mélanger, ou être bloqués."
        )
    );
    assert!(switches("A 10", "U 99 T 10,20").is_some());
}

#[test]
fn deux_switchs_disent_la_meme_chose_autrement() {
    for (a, b) in [
        ("T 10,20", "T 10,20"),
        ("T 10,20,30", "T 30,10-20,20"),
        ("A 10", "A 10"),
        // Rien n'est noté, ou « tous ».
        ("", ""),
        ("", "T 10"),
        ("trunk", "T 10"),
        ("trunk", "A 10"),
        ("U 99", "T 10"),
        ("T 1-4094", "T 10"),
        ("T 2-4094", "U 1 T 10"),
        ("T 2-1001", "T 10,2000"),
        ("T 1-3967,4048-4093", "T 10"),
        // Le VLAN non tagué, noté aussi dans la liste ou d'un seul côté.
        ("U 99 T 10,99", "U 99 T 10"),
        ("U 99 T 10", "T 10"),
        ("U 99 T 10", "T 10,99"),
        ("A 10", "T 10,20"),
        // Des tagués oubliés dans un accès ne comptent pas.
        ("A 10 T 20", "A 10 T 30"),
        ("A 10", "H 10 T 30"),
    ] {
        if a == "T 10,20,30" {
            // « 10-20 » en a plus que « 10,20 » : ce n'est pas la même chose.
            assert!(switches(a, b).is_some());
        } else {
            assert_eq!(switches(a, b), None, "{a} | {b}");
        }
    }
    assert_eq!(switches("T 10,11,12", "T 12,10-11"), None);
}

/// Un poste, un serveur ou une borne ne prend que ce qui le regarde. Ce qu'il attend et ne reçoit pas compte encore.
#[test]
fn un_poste_peut_recevoir_plus_qu_il_n_en_emploie() {
    let host = |kind: &str, own: &str, switch: &str| pair((kind, own), ("switch", switch));
    for kind in ["esxi", "serveur", "point-acces", "inconnu"] {
        assert_eq!(host(kind, "T 20", "T 10,20,30"), None, "{kind}");
        assert_eq!(
            host(kind, "T 20,50", "T 20").as_deref(),
            Some("Tagués 20,50 d'un côté, 20 de l'autre : le VLAN 50 ne passe pas."),
            "{kind}"
        );
    }
    assert_eq!(host("telephone-ip", "A 30", "H 10 T 30"), None);
    assert!(host("telephone-ip", "A 40", "H 10 T 30").is_some());
    assert!(host("pc", "A 10", "A 20").is_some());
    // Un pare-feu passe tout : un VLAN qu'il n'attend pas compte.
    assert!(host("pare-feu", "T 20", "T 10,20").is_some());
    // Deux serveurs reliés directement.
    assert_eq!(pair(("serveur", "T 10"), ("serveur", "T 20")), None);
}

#[test]
fn ce_qui_ne_porte_pas_de_vlan_se_tait() {
    let ends = [("switch", "T 10"), ("switch", "T 20")];
    let found = |medium| pair_with(ends, medium, |_| ()).is_some();
    for medium in [
        Medium::Copper,
        Medium::SingleModeFiber,
        Medium::MultiModeFiber,
        Medium::Dac,
        Medium::Aoc,
    ] {
        assert!(found(medium), "{medium:?}");
    }
    for medium in [
        Medium::Radio,
        Medium::Cellular,
        Medium::FibreChannel,
        Medium::Usb,
        Medium::Console,
        Medium::Virtual,
        Medium::Wan,
        Medium::HighAvailability,
        Medium::Custom,
    ] {
        assert!(!found(medium), "{medium:?}");
    }
    let changed = |change: fn(&mut Interface)| pair_with(ends, Medium::Copper, change).is_some();
    assert!(changed(|_| ()));
    assert!(!changed(|port| port.disabled = true));
    assert!(!changed(|port| port.shared = true));
    for nature in [
        PortNature::SubInterface,
        PortNature::Vlan,
        PortNature::Virtual,
        PortNature::Loopback,
    ] {
        let port = |port: &mut Interface| port.nature = nature;
        assert_eq!(pair_with(ends, Medium::Copper, port), None, "{nature:?}");
    }
    for kind in [
        "prise-reseau",
        "panneau-brassage",
        "internet",
        "reseau-operateur",
        "cloud",
    ] {
        assert_eq!(pair((kind, "A 10"), ("switch", "A 20")), None, "{kind}");
    }
    // Un bout sans interface connue, puis avec une interface que l'équipement n'a pas.
    for other in [End::from(id("B")), end("B", "absente")] {
        let devices = vec![
            with_port("switch", "A", "1", "T 10"),
            with_port("switch", "B", "2", "T 20"),
        ];
        let link = Link::new(id("l"), end("A", "1"), other, Medium::Copper);
        assert!(reviewed(devices, vec![link]).is_empty());
    }
}

/// Un serveur sur le mauvais port n'est pas une fuite entre deux réseaux.
#[test]
fn un_bout_dans_le_mauvais_vlan_y_est_seul() {
    let strays = Some("Non tagué 10 sur A, 20 en face : il se retrouve dans le VLAN 20.".to_owned());
    let ends = [
        "serveur",
        "pc",
        "repartiteur",
        "controleur-wifi",
        "passerelle-vpn",
    ];
    for kind in ends {
        assert_eq!(pair((kind, "A 10"), ("switch", "A 20")), strays, "{kind}");
        // Un bout reçoit plus de VLAN qu'il n'en emploie, et rien ne sépare deux bouts.
        assert_eq!(pair((kind, "T 20"), ("switch", "T 10,20")), None, "{kind}");
        assert_eq!(pair((kind, "A 10"), ("serveur", "A 20")), None, "{kind}");
    }
    let back = pair(("switch", "A 20"), ("serveur", "A 10"));
    let said = "Non tagué 10 sur B, 20 en face : il se retrouve dans le VLAN 20.";
    assert_eq!(back.as_deref(), Some(said));
}

/// Un agrégat en face de ports seuls, qui n'ont pas tous les mêmes VLAN : deux points, deux identifiants.
#[test]
fn un_agregat_garde_son_identifiant_quand_un_cable_s_en_va() {
    let found = |links: std::ops::Range<usize>| {
        let port = |rank: usize, own: &str| Interface {
            vlans: vlans(own),
            ..Interface::new(id(&format!("p{rank}")), format!("1/{rank}"))
        };
        let (mut a, mut b) = (device("switch", "A"), device("switch", "B"));
        a.interfaces = (0..4).map(|rank| port(rank, "")).collect();
        b.interfaces = (0..4)
            .map(|rank| port(rank, if rank < 2 { "T 20" } else { "T 30" }))
            .collect();
        let links = links.map(|rank| {
            let port = format!("p{rank}");
            Link::new(
                id(&format!("l{rank}")),
                end("A", &port),
                end("B", &port),
                Medium::Copper,
            )
        });
        let document = Document::new("Essai", vec![a, b], links.collect()).unwrap();
        let group = Aggregate {
            vlans: vlans("T 10"),
            ..Aggregate::new(
                id("po1"),
                id("A"),
                "Po1",
                (0..4).map(|rank| id(&format!("p{rank}"))).collect(),
            )
        };
        let found = checked(document.with_aggregates(vec![group]).unwrap());
        found.into_iter().map(|finding| finding.id).collect::<Vec<_>>()
    };
    let all = found(0..4);
    assert_eq!(all.len(), 2);
    assert!(all.iter().all(|own| own.starts_with("vlan:A/po1+B+")), "{all:?}");
    assert_eq!(found(1..2), all[..1]);
    // Le premier corrigé, le second garde le sien.
    assert_eq!(found(2..4), all[1..]);
}

/// Quatre câbles, le troisième tiré dans l'autre sens. `own` : les VLAN de chaque agrégat ; ceux des ports sont `ports`.
fn grouped(own: [&str; 2], ports: [&str; 2], both: bool) -> Vec<Finding> {
    let device = |name: &str, own: &str| {
        let mut device = device("switch", name);
        device.interfaces = (0..4)
            .map(|rank| Interface {
                vlans: vlans(own),
                ..Interface::new(id(&format!("p{rank}")), format!("1/{rank}"))
            })
            .collect();
        device
    };
    let devices = vec![device("A", ports[0]), device("B", ports[1])];
    let links = (0..4).map(|rank| {
        let port = format!("p{rank}");
        let (a, b) = if rank == 2 { ("B", "A") } else { ("A", "B") };
        Link::new(
            id(&format!("l{rank}")),
            end(a, &port),
            end(b, &port),
            Medium::Copper,
        )
    });
    let document = Document::new("Essai", devices, links.collect()).unwrap();
    let members = || (0..4).map(|rank| id(&format!("p{rank}"))).collect();
    let mut aggregates = vec![Aggregate {
        vlans: vlans(own[0]),
        ..Aggregate::new(id("po1"), id("A"), "Po1", members())
    }];
    if both {
        aggregates.push(Aggregate {
            vlans: vlans(own[1]),
            ..Aggregate::new(id("po2"), id("B"), "Po12", members())
        });
    }
    checked(document.with_aggregates(aggregates).unwrap())
}

#[test]
fn un_agregat_ne_fait_qu_un_point() {
    let found = grouped(["T 10,30", "T 10"], ["", ""], true);
    assert_eq!(
        titles(&found),
        ["Agrégat « Po1 — Po12 » : VLAN différents aux extrémités"]
    );
    assert_eq!(found[0].between, "Entre A et B.");
    assert_eq!(found[0].links, ["l0", "l1", "l2", "l3"].map(id));
    assert_eq!(found[0].id, "vlan:A/po1+B/po2");
    // Un seul bout en agrégat.
    let found = grouped(["T 10,30", ""], ["", "T 10"], false);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].links.len(), 4);
    assert_eq!(
        titles(&found),
        ["Câble « Po1 — 1/0 » : VLAN différents aux extrémités"]
    );
    assert!(found[0].id.starts_with("vlan:A/po1+B+"), "{found:?}");
    // Les VLAN de l'agrégat remplacent ceux de ses ports, même s'il n'en a pas.
    assert!(grouped(["T 10", "T 10"], ["T 10", "T 20"], true).is_empty());
    assert!(grouped(["", ""], ["T 10", "T 20"], true).is_empty());
    // Sans agrégat, chaque câble a son point.
    let devices = vec![
        with_port("switch", "A", "1", "T 10"),
        with_port("switch", "B", "2", "T 20"),
    ];
    let links = ["l1", "l2"].map(|own| Link::new(id(own), end("A", "1"), end("B", "2"), Medium::Copper));
    assert_eq!(reviewed(devices, links.into()).len(), 2);
}

#[test]
fn une_longue_liste_se_coupe() {
    let long: Vec<String> = (1..=30).map(|rank| (rank * 10).to_string()).collect();
    let said = switches(&format!("T {}", long.join(",")), "T 5").unwrap();
    assert_eq!(
        said,
        "Tagués 10,20,30,40,50,60,70,80,… d'un côté, 5 de l'autre : les VLAN 5,10,20,30,40,50,60,70,… ne passent pas."
    );
    // Une interface sans nom : ce sont les équipements qui se disent.
    let mut devices = vec![
        with_port("switch", "A", "1", "T 10"),
        with_port("switch", "B", "2", "T 20"),
    ];
    devices[0].interfaces[0].name = " ".to_owned();
    let link = Link::new(id("l"), end("A", "1"), end("B", "2"), Medium::Copper);
    let found = reviewed(devices, vec![link]);
    assert_eq!(
        titles(&found),
        ["Câble « A — B » : VLAN différents aux extrémités"]
    );
    assert_eq!(found[0].between, "");
}

/// Le premier nom est celui du premier port, dans quelque sens que le câble soit tiré. Les équipements gardent l'ordre du document.
#[test]
fn les_deux_noms_suivent_les_deux_ports() {
    let said = |a: End, b: End| {
        let devices = vec![
            with_port("switch", "A", "1", "T 10"),
            with_port("switch", "B", "2", "T 20"),
        ];
        let found = reviewed(devices, vec![Link::new(id("l"), a, b, Medium::Copper)]);
        assert_eq!(found[0].devices, ["A", "B"].map(id));
        (found[0].title.clone(), found[0].between.clone())
    };
    let title = |ends: &str| format!("Câble « {ends} » : VLAN différents aux extrémités");
    assert_eq!(
        said(end("A", "1"), end("B", "2")),
        (title("1 — 2"), "Entre A et B.".to_owned())
    );
    assert_eq!(
        said(end("B", "2"), end("A", "1")),
        (title("2 — 1"), "Entre B et A.".to_owned())
    );
    // Un câble qui revient sur le même équipement.
    let mut own = with_port("switch", "A", "1", "T 10");
    let other = with_port("switch", "A", "2", "T 20").interfaces;
    own.interfaces.extend(other);
    let link = Link::new(id("l"), end("A", "2"), end("A", "1"), Medium::Copper);
    let found = reviewed(vec![own], vec![link]);
    assert_eq!(
        (&*found[0].title, &*found[0].between),
        (&*title("2 — 1"), "Sur A.")
    );
}
