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

/// Une suite prend tout ce qu'elle contient, quel que soit le signe entre ses deux bouts.
#[test]
fn une_suite_d_adresses_n_est_pas_libre() {
    let joints = [
        "-",
        "–",
        "—",
        " - ",
        " – ",
        "\u{a0}–\u{a0}",
        "à",
        " à ",
        " À ",
        " a\u{300} ",
        " a ",
        " au ",
        "to",
        " to ",
        " TO ",
        "..",
        " .. ",
        "...",
        "…",
    ];
    let mut all = vec![
        "10.0.10.1/24-10.0.10.20/24".to_owned(),
        "10.0.10.1 255.255.255.0 - 10.0.10.20 255.255.255.0".to_owned(),
        "10.0.10.20 - 10.0.10.1".to_owned(),
        "10.0.10.[1-20]".to_owned(),
        "10.0.10.{1..20}".to_owned(),
        "10.0.10.1, .[2-20]".to_owned(),
        "10.0.10.1, .2 à .20".to_owned(),
        "10.0.10.1-20 réservées".to_owned(),
        "10.0.10.1 à .20 réservées".to_owned(),
        "10.0.10.1 - 20, réservées".to_owned(),
        "10.0.10.1 à 20 réservées".to_owned(),
        "10.0.10.1 à 20 DHCP".to_owned(),
        "10.0.10.1 à 20: DHCP".to_owned(),
        "10.0.10.1 - 20 postes".to_owned(),
        "10.0.10.1 - 20 to be confirmed".to_owned(),
        "10.0.10.1 - 20 A réserver".to_owned(),
        "10.0.10.1 - 20 à vérifier".to_owned(),
        "10.0.10.1 à 20 M. Dupont".to_owned(),
        "10.0.10.1 à 20 Modems".to_owned(),
        "10.0.10.1-20réservées".to_owned(),
        "10.0.10.1 - 10.0.10.9, .9-.20".to_owned(),
    ];
    for joint in joints {
        for last in ["10.0.10.20", "20", ".20", "20/24"] {
            // « 10.0.10.1...20 » : rien ne dit où les points finissent, mais c'est bien la suite.
            all.push(format!("10.0.10.1{joint}{last}"));
        }
    }
    let middle = ["10.0.10.1", "10.0.10.2", "10.0.10.19", "10.0.10.20"];
    for text in &all {
        // Dans le champ d'adresse, puis dans un nom, dans une note de VLAN, et dans une note du schéma.
        let noted = format!("DHCP {text}");
        let mut office = vlan(10, "Bureaux", &["10.0.10.0/24"]);
        let named = own(vec![pc(&noted, "")], vec![office.clone()]);
        office.details = Some(Arc::new(kyf_model::VlanDetails {
            description: noted.clone(),
            ..office.details.as_deref().cloned().unwrap_or_default()
        }));
        let note = Note::new(id("n"), NoteKind::default(), noted, Position::default());
        let written = Document::new("Essai", Vec::new(), Vec::new())
            .unwrap()
            .with_vlans(self::office())
            .unwrap()
            .with_notes(vec![note])
            .unwrap();
        let field = own(vec![pc("PC-1", text)], self::office());
        let all = [
            &field,
            &named,
            &own(Vec::new(), vec![office]),
            &Addressing::new(&Arc::new(written)),
        ];
        for own in all {
            middle.iter().for_each(|address| is_never_free(own, address));
            assert!(is_free(own, "10.0.10.21"), "{text}");
            assert_eq!(range(own, "10.0.10.0/24").content.free, 234, "{text}");
        }
        assert!(field.uncounted[0].is_held);
    }
    let own = own(vec![pc("PC-1", "10.0.10.1 à 20")], office());
    let all = own.lines(Opened::Range(0));
    let told: Vec<String> = all
        .iter()
        .map(|line| own.tell(*line, "").unwrap().spoken())
        .collect();
    assert_eq!(told[1], "10.0.10.2 à 10.0.10.19, À vérifier, écrite sur PC-1");
    // Un bout de la suite, cherché par sa plage, n'en a aucun des deux bouts.
    let said = found(&own, "10.0.10.8/29").join(" ");
    assert!(said.contains("10.0.10.2 à 10.0.10.19, À vérifier"), "{said}");
}

/// Un schéma avec ce texte pour nom, dans un sens puis dans l'autre, et dans un champ d'adresse.
fn both_ways([one, other]: [&str; 2], vlans: &[Vlan]) -> Vec<Addressing> {
    let texts = [format!("VPN {one} - {other}"), format!("VPN {other} à {one}")];
    let all = texts
        .iter()
        .flat_map(|text| [pc(text, ""), pc("PC-1", text)].map(|device| own(vec![device], vlans.to_vec())));
    all.collect()
}

/// Jusqu'à 1 024 adresses d'un même réseau privé, ou toutes publiques, c'est une suite, même sur plusieurs plages : elle se borne à chacune.
#[test]
fn une_suite_sur_plusieurs_plages_les_prend_toutes() {
    let vlans = [
        vlan(10, "Bureaux", &["10.0.10.0/24", "2001:db8:10::/120"]),
        vlan(11, "Ateliers", &["10.0.11.0/24", "2001:db8:10::100/120"]),
    ];
    for own in both_ways(["10.0.10.200", "10.0.11.50"], &vlans) {
        let free = |subnet: &str| range(&own, subnet).content.free;
        assert_eq!((free("10.0.10.0/24"), free("10.0.11.0/24")), (199, 204));
        is_never_free(&own, "10.0.10.254");
        is_never_free(&own, "10.0.11.1");
        assert!(is_free(&own, "10.0.10.199") && is_free(&own, "10.0.11.51"));
    }
    for own in both_ways(["2001:db8:10::f0", "2001:db8:10::10f"], &vlans) {
        is_never_free(&own, "2001:db8:10::ff");
        is_never_free(&own, "2001:db8:10::101");
        assert!(is_free(&own, "2001:db8:10::ef") && is_free(&own, "2001:db8:10::110"));
    }
    // 1 024 adresses tout juste, puis une de trop.
    let wide = [
        vlan(1, "Un", &["10.0.8.0/22", "2001:db8::/118", "198.51.8.0/22"]),
        vlan(
            2,
            "Deux",
            &["10.0.12.0/22", "2001:db8::400/118", "198.51.12.0/22"],
        ),
    ];
    for [first, last, after, middle] in [
        ["10.0.8.10", "10.0.12.9", "10.0.12.10", "10.0.9.9"],
        ["198.51.8.10", "198.51.12.9", "198.51.12.10", "198.51.9.9"],
        ["2001:db8::10", "2001:db8::40f", "2001:db8::410", "2001:db8::200"],
    ] {
        for own in both_ways([first, last], &wide) {
            [first, middle, last]
                .iter()
                .for_each(|one| is_never_free(&own, one));
            assert!(is_free(&own, after));
        }
        for own in both_ways([first, after], &wide) {
            [first, after].iter().for_each(|one| is_never_free(&own, one));
            assert!(is_free(&own, middle) && is_free(&own, last), "{first} - {after}");
        }
    }
}

/// Dans une même plage du schéma, déclarée ou non, une suite compte quelle que soit sa longueur.
#[test]
fn une_longue_suite_dans_une_plage_la_prend() {
    let site = [vlan(20, "Site", &["10.20.0.0/20", "2001:db8:20::/64"])];
    for own in both_ways(["10.20.0.50", "10.20.15.250"], &site) {
        assert_eq!(range(&own, "10.20.0.0/20").content.free, 53);
        is_never_free(&own, "10.20.7.7");
        assert!(is_free(&own, "10.20.0.49") && is_free(&own, "10.20.15.251"));
    }
    for own in both_ways(["2001:db8:20::1", "2001:db8:20::ffff:0"], &site) {
        is_never_free(&own, "2001:db8:20::abcd");
        assert!(is_free(&own, "2001:db8:20::ffff:1"));
    }
    // Personne ne déclare celle-ci : c'est le masque d'une adresse qui la dit.
    let guessed = own(
        vec![
            pc("PC-1", "10.20.0.1/20"),
            pc("DHCP 10.20.0.50 à 10.20.15.250", ""),
        ],
        Vec::new(),
    );
    assert_eq!(range(&guessed, "10.20.0.0/20").content.free, 52);
    // Une plage plus petite, entre les deux, garde les siennes.
    let nested = [site[0].clone(), vlan(21, "Bureaux", &["10.20.7.0/24"])];
    for own in both_ways(["10.20.0.50", "10.20.15.250"], &nested) {
        is_never_free(&own, "10.20.0.51");
        is_never_free(&own, "10.20.8.1");
        assert_eq!(range(&own, "10.20.7.0/24").content.free, 254);
        assert!(is_free(&own, "10.20.7.7"));
    }
}

/// Le nom d'un lien entre deux réseaux ne prend pas ceux d'entre les deux, même si un équipement a un masque très large.
#[test]
fn un_lien_entre_deux_plages_reste_un_lien_sous_une_grande() {
    let vlans = [
        vlan(10, "Un", &["10.0.10.0/24"]),
        vlan(15, "Entre", &["10.0.15.0/24"]),
        vlan(20, "Deux", &["10.0.20.0/24"]),
        vlan(1, "Tout", &["10.0.0.0/8"]),
    ];
    for own in both_ways(["10.0.10.1", "10.0.20.1"], &vlans) {
        is_never_free(&own, "10.0.10.1");
        is_never_free(&own, "10.0.20.1");
        assert_eq!(range(&own, "10.0.15.0/24").content.free, 254);
        assert!(is_free(&own, "10.0.10.2") && is_free(&own, "10.0.20.2"));
    }
    // Un seul bout est dans une petite plage ; l'autre n'est que dans la grande.
    for own in both_ways(["10.0.10.1", "10.200.0.1"], &vlans) {
        is_never_free(&own, "10.200.0.1");
        for (subnet, free) in [
            ("10.0.10.0/24", 253),
            ("10.0.15.0/24", 254),
            ("10.0.20.0/24", 254),
        ] {
            assert_eq!(range(&own, subnet).content.free, free, "{subnet}");
        }
        assert!(is_free(&own, "10.50.0.1"));
    }
    let six = [
        vlan(10, "Un", &["2001:db8:10::/64"]),
        vlan(1, "Tout", &["2001:db8::/32"]),
    ];
    for own in both_ways(["2001:db8:10::1", "2001:db8:200::1"], &six) {
        assert!(is_free(&own, "2001:db8:10::2") && is_free(&own, "2001:db8:50::1"));
    }
}

/// Plus longue, ou d'un réseau à l'autre, c'est un lien : ses deux bouts, et rien entre.
#[test]
fn un_lien_entre_deux_reseaux_ne_prend_que_ses_bouts() {
    let vlans = [
        vlan(10, "Bureaux", &["10.0.10.0/24", "2001:db8:10::/64"]),
        vlan(20, "Serveurs", &["10.0.20.0/24", "2001:db8:20::/64"]),
        vlan(30, "Site", &["172.16.0.0/16", "192.168.1.0/24"]),
        vlan(
            40,
            "Bord",
            &[
                "10.0.0.0/30",
                "9.255.255.0/24",
                "192.167.255.0/24",
                "192.168.0.0/24",
            ],
        ),
    ];
    for ends in [
        ["10.0.10.1", "192.168.1.1"],
        ["10.0.10.1", "10.0.20.1"],
        ["172.16.0.1", "192.168.1.1"],
        ["2001:db8:10::1", "2001:db8:20::1"],
        // Voisines, mais l'une est publique.
        ["9.255.255.250", "10.0.0.2"],
        ["192.167.255.250", "192.168.0.2"],
        ["2001:db8:10:0:ffff:ffff:ffff:fff0", "2001:db8:10:1::1"],
    ] {
        let empty = own(Vec::new(), vlans.to_vec());
        for own in both_ways(ends, &vlans) {
            for (range, before) in own.ranges.iter().zip(&empty.ranges) {
                let inside = ends.iter().filter(|one| range.subnet.has(ip(one))).count();
                let left = before.content.free - inside as u128;
                assert_eq!(range.content.free, left, "{ends:?}, {}", range.subnet);
            }
            ends.iter().for_each(|one| is_never_free(&own, one));
        }
    }
}

#[test]
fn une_suite_en_ipv6_n_est_pas_libre() {
    let six = || vec![vlan(10, "Six", &["2001:db8::/64"])];
    for text in [
        "2001:db8::1-2001:db8::20",
        "2001:db8::1 – 2001:DB8::20",
        "2001:db8::1/64 à 2001:db8::20/64",
        "2001:db8::1à2001:db8::20",
        "2001:db8::1to2001:db8::20",
        "2001:db8::1..2001:db8::20",
        "2001:db8::1 to 20",
        "2001:db8::1-20",
        "2001:db8::1 - ::20",
        "2001:db8::[1-20]",
    ] {
        for own in [own(vec![pc("PC-1", text)], six()), own(vec![pc(text, "")], six())] {
            for address in ["2001:db8::1", "2001:db8::2", "2001:db8::1f", "2001:db8::20"] {
                is_never_free(&own, address);
            }
            assert!(is_free(&own, "2001:db8::21"), "{text}");
        }
    }
    for text in ["2001:db8::1 - 20: DHCP", "2001:db8::1-20réservées"] {
        let own = own(vec![pc(text, "")], six());
        is_never_free(&own, "2001:db8::1f");
        assert!(is_free(&own, "2001:db8::21"), "{text}");
    }
    let own = self::own(vec![pc("2001:db8::1 - 5cm", "")], six());
    assert!(is_free(&own, "2001:db8::2"));
    // « de » est aussi un nombre, mais ici c'est un mot.
    let own = self::own(vec![pc("2001:db8::1 - de secours", "")], six());
    assert!(is_free(&own, "2001:db8::2"));
}

/// Plusieurs adresses, dont une seule est entière.
#[test]
fn une_liste_d_adresses_est_toute_prise() {
    let lists: [(&str, &[u8]); 16] = [
        ("10.0.10.1/10.0.10.2", &[1, 2]),
        ("10.0.10.1 / 10.0.10.2", &[1, 2]),
        ("10.0.10.1/24/10.0.10.2/24", &[1, 2]),
        ("10.0.10.1, .2", &[1, 2]),
        ("10.0.10.1,.2,.5", &[1, 2, 5]),
        ("10.0.10.1/.2", &[1, 2]),
        ("10.0.10.1 .2", &[1, 2]),
        ("10.0.10.1,2", &[1, 2]),
        ("10.0.10.1, 2 et 5", &[1, 2, 5]),
        ("10.0.10.1 et .2", &[1, 2]),
        ("10.0.10.1 & .2 ; .5", &[1, 2, 5]),
        ("10.0.10.[1,2,5]", &[1, 2, 5]),
        ("10.0.10.9 .[1-3]", &[1, 2, 3, 9]),
        ("10.0.10.9.[1-3]", &[1, 2, 3, 9]),
        ("10.0.10.1-3,8,10-12", &[1, 2, 3, 8, 10, 11, 12]),
        ("10.0.10.1, 10.0.10.5-10.0.10.7", &[1, 5, 6, 7]),
    ];
    for (text, wanted) in lists {
        for own in [
            own(vec![pc("PC-1", text)], office()),
            own(vec![pc(text, "")], office()),
        ] {
            for last in 1..=254 {
                let address = format!("10.0.10.{last}");
                assert_eq!(
                    is_free(&own, &address),
                    !wanted.contains(&last),
                    "{text}, {address}"
                );
            }
        }
        let own = own(vec![through(pc("PC-1", ""), text)], office());
        wanted
            .iter()
            .for_each(|last| is_never_free(&own, &format!("10.0.10.{last}")));
    }
}

/// « DHCP 10.0.10.128/25 » : rien de ce bloc ne se propose, et rien n'y est pris. Le nom de toute une plage, lui, ne la vide pas.
#[test]
fn un_bloc_ecrit_quelque_part_ne_se_propose_pas() {
    for text in [
        "DHCP 10.0.10.128/25",
        "DHCP 10.0.10.128 /25",
        "10.0.10.128/255.255.255.128",
        "10.0.10.128 255.255.255.128",
        "10.0.10.128/25 - 20 postes",
        "10.0.10.0/24 et 10.0.10.128/25",
    ] {
        let own = own(vec![pc(text, "")], office());
        let content = &range(&own, "10.0.10.0/24").content;
        assert_eq!((content.taken.len(), content.free), (0, 127), "{text}");
        assert_eq!(content.doubts.len(), 1, "{text}");
        for address in ["10.0.10.128", "10.0.10.129", "10.0.10.254"] {
            is_never_free(&own, address);
        }
        assert!(is_free(&own, "10.0.10.127"));
    }
    for text in [
        "LAN 10.0.10.0/24",
        "Site 10.0.0.0/16",
        "0.0.0.0/0 via 10.0.10.254",
        "10.0.10.0/24 - 10.0.10.254",
        "10.0.10.254 - 10.0.10.0/24",
        "10.0.10.0/24 – 10.0.20.0/24, 10.0.10.254",
        "10.0.10.0/24 - 20 postes, 10.0.10.254",
    ] {
        let own = own(vec![pc(text, "")], office());
        let free = if text.contains("254") { 253 } else { 254 };
        assert_eq!(range(&own, "10.0.10.0/24").content.free, free, "{text}");
        assert!(found(&own, "10.0.10.7").join(" ").contains("Libre"), "{text}");
    }
    // Un plus petit bloc, dans une plage qui est elle-même dans un plus grand.
    let own = own(
        vec![pc("10.0.10.0/23", ""), pc("10.0.10.64/26", "")],
        vec![
            vlan(1, "Tout", &["10.0.0.0/16"]),
            vlan(10, "Bureaux", &["10.0.10.0/24"]),
        ],
    );
    assert!(is_free(&own, "10.0.10.1") && !is_free(&own, "10.0.10.65"));
    assert!(!is_free(&own, "10.0.11.7") && is_free(&own, "10.0.12.0"));
}

/// Un mot ou un signe que l'on ne connaît pas ne fait pas deviner une suite : on ne retient que ce qui est écrit.
#[test]
fn ce_qui_ne_se_comprend_pas_ne_fait_pas_une_suite() {
    for text in [
        "10.0.10.1 -> 10.0.10.20",
        "10.0.10.1 vers 10.0.10.20",
        "10.0.10.1 puis 10.0.10.20",
        "10.0.10.1 | 10.0.10.20",
        "10.0.10.1. 10.0.10.20",
    ] {
        let own = own(vec![pc(text, "")], office());
        is_never_free(&own, "10.0.10.1");
        is_never_free(&own, "10.0.10.20");
        assert_eq!(range(&own, "10.0.10.0/24").content.free, 252, "{text}");
    }
    for text in [
        "10.0.10.1 - 2026",
        "10.0.10.1 - 250 Go",
        "10.0.10.1 à 20 %",
        "10.0.10.1, 20 m",
        "10.0.10.1 - 250Go",
        "10.0.10.1 - 250 GHz",
        "10.0.10.1 - 20 ms",
        "10.0.10.1 - 2 To SSD",
        "10.0.10.1 - 2 To",
        "10.0.10.1 à 100 Mbit/s",
        "10.0.10.1 - 10 Gb/s",
        "10.0.10.1 – 16 A",
        "10.0.10.1 – 230V, 16A",
        "10.0.10.1 – 20 °C",
        "10.0.10.1 – 90 € HT",
        "10.0.10.1 - 5 kW.",
        "10.0.10.1-19 cm",
        "10.0.10.1 à vérifier",
        "10.0.10.1-eth0",
        "10.0.10.1, 2.5 GHz",
        "10.0.10.1:80,443",
    ] {
        let own = own(vec![pc(text, "")], office());
        assert_eq!(range(&own, "10.0.10.0/24").content.free, 253, "{text}");
    }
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
