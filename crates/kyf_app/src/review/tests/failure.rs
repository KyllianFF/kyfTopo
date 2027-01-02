use super::*;

/// `Internet`, puis les câbles : « A-B ». Le type vient de la première lettre du nom.
fn network(cables: &str) -> (Vec<Device>, Vec<Link>) {
    let mut names: Vec<&str> = Vec::new();
    let mut links = Vec::new();
    for (rank, cable) in cables.split(' ').enumerate() {
        let (a, b) = cable.split_once('-').unwrap();
        for name in [a, b] {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        links.push(Link::new(id(&format!("l{rank}")), id(a), id(b), Medium::Copper));
    }
    let kind = |name: &str| match name.as_bytes()[0] {
        b'I' => "internet",
        b'F' => "pare-feu",
        b'C' => "switch-coeur",
        b'S' => "switch",
        b'B' => "point-acces",
        b'P' => "panneau-brassage",
        b'O' => "reseau-operateur",
        b'T' => "telephone-ip",
        b'N' => "nas",
        b'H' => "proxmox",
        b'G' => "generique",
        b'R' => "repartiteur",
        b'W' => "controleur-wifi",
        b'V' => "passerelle-vpn",
        b'X' => "serveur",
        _ => "pc",
    };
    (names.iter().map(|name| device(kind(name), name)).collect(), links)
}

fn points_of((devices, links): (Vec<Device>, Vec<Link>)) -> Vec<String> {
    let found = reviewed(devices, links);
    let ids = found
        .iter()
        .map(|finding| finding.id.trim_start_matches("panne:"));
    ids.map(str::to_owned).collect()
}

fn points(cables: &str) -> Vec<String> {
    points_of(network(cables))
}

const STAR: &str = "I-F1 F1-C C-S1 C-S2 S1-a S2-b";

#[test]
fn un_coeur_sans_double_est_un_point_unique_de_panne() {
    // Le pare-feu coupe plus que le cœur : il vient d'abord.
    assert_eq!(points(STAR), ["F1", "C"]);
    assert_eq!(points("I-F1 I-F2 F1-C F2-C C-S1 C-S2 S1-a S2-b"), ["C"]);
    let (devices, links) = network(STAR);
    let found = reviewed(devices, links);
    assert_eq!(
        [&*found[0].reason, &*found[1].reason],
        [
            "Sur ce schéma, sa panne coupe 5 équipements d'Internet. Pour l'éviter : un second pare-feu relié aux mêmes voisins, et la bascule réglée entre les deux.",
            "Sur ce schéma, sa panne coupe 4 équipements d'Internet. Pour l'éviter : un second cœur relié aux mêmes voisins, et la bascule réglée entre les deux.",
        ]
    );
    for (kind, second) in [
        ("routeur", "un second routeur relié"),
        ("switch", "un second switch relié"),
        ("switch-distribution", "un second switch relié"),
        ("modem", "un second équipement relié"),
    ] {
        let (mut devices, links) = network("I-C C-S1 C-S2 S1-a S2-b");
        devices[1].kind = device(kind, "C").kind;
        let found = reviewed(devices, links);
        assert!(found[0].reason.contains(second), "{kind} : {found:?}");
    }
}

/// L'écran dit « pas vérifiées » sans rien deviner.
#[test]
fn la_revue_dit_si_les_pannes_sont_verifiees() {
    let outages = |(devices, links): (Vec<Device>, Vec<Link>)| {
        whole(Document::new("Essai", devices, links).unwrap()).outages
    };
    let of = |cables: &str| outages(network(cables));
    assert_eq!(of(STAR), Outages::Checked);
    // Rien à redire, mais tout est vu. Un panneau, ou un opérateur, mène au pare-feu.
    for cables in ["I-F1 F1-a", "I-P1 P1-F1", "I-O1 O1-F1", "I-a I2-F1"] {
        assert_eq!(of(cables), Outages::Checked, "{cables}");
    }
    for cables in ["F1-S1 S1-a", "O1-F1 F1-S1"] {
        assert_eq!(of(cables), Outages::NoInternet, "{cables}");
    }
    // Seul, relié à un poste, ou à côté du réseau.
    let alone = (vec![device("internet", "I"), device("switch", "S")], Vec::new());
    assert_eq!(outages(alone), Outages::Unlinked);
    for cables in ["I-a", "I-O1", "I-a F1-S1 S1-b"] {
        assert_eq!(of(cables), Outages::Unlinked, "{cables}");
    }
    // Un répartiteur, une passerelle ou un contrôleur ne fait pas passer le réseau : rien derrière n'est examiné.
    for own in ["R1", "V1", "W1"] {
        let cables = format!("I-{own} {own}-C1 C1-S1 C1-S2");
        assert_eq!(of(&cables), Outages::Unlinked, "{cables}");
    }
    // Une console ne porte pas le réseau.
    let (devices, mut links) = network(STAR);
    links[0].medium = Medium::Console;
    assert_eq!(outages((devices, links)), Outages::Unlinked);
}

#[test]
fn un_autre_chemin_suffit() {
    // Deux cœurs, puis deux arrivées, puis un lien de secours entre les étages.
    assert!(points("I-F1 I-F2 F1-C1 F2-C2 C1-C2 C1-S1 C2-S1 C1-S2 C2-S2 S1-a S2-b").is_empty());
    assert!(points("I-F1 I2-F2 F1-S1 F2-S2 S1-S2 S1-a S2-b").is_empty());
    // S2 garde un chemin par S1, mais tout passe encore par F1.
    assert_eq!(points(&format!("{STAR} F1-S1 S1-S2")), ["F1"]);
    // Plusieurs câbles vers le même équipement ne le doublent pas.
    assert_eq!(points(&format!("{STAR} F1-C C-S1")), ["F1", "C"]);
}

/// Le compte de la phrase de chaque point.
fn counts(cables: &str) -> Vec<(String, usize)> {
    let (devices, links) = network(cables);
    let found = reviewed(devices, links);
    let count = |finding: &Finding| {
        let words: Vec<&str> = finding.reason.split(' ').collect();
        (finding.devices[0].to_string(), words[6].parse().unwrap())
    };
    found.iter().map(count).collect()
}

/// Deux arrivées, deux cœurs reliés, trois switchs sur le premier et un sur le second.
const TWO: &str = "I-F1 F1-C1 I-F2 F2-C2 C1-C2 C1-S1 C1-S2 C1-S3 C2-S4 S1-a S2-b S3-c S4-d";

/// Un serveur à deux cartes n'est pas un chemin : il garde le réseau, il ne le rend pas aux autres.
#[test]
fn un_serveur_a_deux_cartes_ne_fait_pas_passer_le_reseau() {
    let c1 = |count| vec![("C1".to_owned(), count)];
    assert_eq!(counts(TWO), c1(6));
    assert_eq!(counts(&format!("{TWO} N1-S1 N1-S4")), c1(6));
    assert_eq!(counts(&format!("{TWO} H1-S2 H1-S4")), c1(6));
    assert_eq!(counts(&format!("{TWO} N1-S1 N1-S4 H1-S2 H1-S4 N1-H1")), c1(6));
    // Relié à deux switchs que C1 coupe tous les deux, il est coupé avec eux. Une borne aussi.
    assert_eq!(counts(&format!("{TWO} N1-S1 N1-S2")), c1(7));
    assert_eq!(counts(&format!("{TWO} B1-S1 B1-S4")), c1(6));
    // Relié à C1 et à C2, il ne l'est pas.
    assert_eq!(counts(&format!("{TWO} N1-C1 N1-C2")), c1(6));
}

/// Ceux que la règle des VLAN tient pour des bouts le sont aussi ici. Un proxy ou un bastion est un serveur.
#[test]
fn un_repartiteur_a_deux_attaches_ne_fait_pas_passer_le_reseau() {
    let c1 = |count| vec![("C1".to_owned(), count)];
    for own in ["R1", "W1", "V1", "X1"] {
        assert_eq!(counts(&format!("{TWO} {own}-S1 {own}-S4")), c1(6), "{own}");
        // Sur un seul switch, ou sur deux que C1 coupe, il est coupé avec eux. Ce qui est derrière lui aussi.
        assert_eq!(counts(&format!("{TWO} {own}-S1")), c1(7), "{own}");
        assert_eq!(
            counts(&format!("{TWO} {own}-S1 {own}-S2 {own}-e")),
            c1(8),
            "{own}"
        );
    }
    // Un répartiteur virtuel ne fait pas un chemin de son hôte ; un pare-feu virtuel, si.
    let hosted = |own: &str| {
        let (devices, mut links) = network(&format!("{TWO} H1-{own} H1-S1 H1-S4 S2-S1"));
        links[13].medium = Medium::Virtual;
        points_of((devices, links))
    };
    assert_eq!(hosted("R1"), ["C1"]);
    assert_eq!(hosted("X1"), ["C1"]);
    assert!(hosted("F3").is_empty());
}

/// Un PC derrière son téléphone, une machine virtuelle sur son hôte.
#[test]
fn un_bout_passe_par_un_autre_s_il_n_a_que_lui() {
    let c1 = |count| vec![("C1".to_owned(), count)];
    assert_eq!(counts(&format!("{TWO} S1-T1 T1-e e-f")), c1(9));
    // Le PC a aussi son câble ailleurs : le téléphone ne lui sert à rien.
    assert_eq!(counts(&format!("{TWO} S1-T1 T1-e e-S4")), c1(7));
    // Son hôte tient aux deux côtés : rien ne coupe la machine.
    assert_eq!(counts(&format!("{TWO} H1-S1 H1-S4 H1-v v-w")), c1(6));
    // Deux bouts entre deux hôtes, un de chaque côté.
    assert_eq!(counts(&format!("{TWO} H1-S1 H2-S4 H1-v v-w w-H2")), c1(7));
}

/// Deux bornes qui se parlent, une borne qui répète le Wi-Fi d'une box, un hyperviseur qui héberge un pare-feu, et un équipement dont
/// on ne sait rien : le réseau passe.
#[test]
fn ce_qui_fait_passer_le_reseau_reste_un_chemin() {
    assert_eq!(points(TWO), ["C1"]);
    let with = |cables: &str, medium: Medium| {
        let (devices, mut links) = network(&format!("{TWO} {cables}"));
        links[13].medium = medium;
        points_of((devices, links))
    };
    for (cables, medium) in [
        ("B1-B2 S1-B1 B2-S4 S2-S1", Medium::Radio),
        ("B1-S1 B1-S4 S2-S1", Medium::Radio),
        ("H1-S1 H1-S4 S2-S1", Medium::Virtual),
        ("G1-S1 G1-S4 S2-S1", Medium::Copper),
    ] {
        assert!(with(cables, medium).is_empty(), "{cables}");
    }
    // La même borne, branchée par deux câbles, n'est pas un pont.
    assert_eq!(with("B1-S1 B1-S4 S2-S1", Medium::Copper), ["C1"]);
    // Le réseau qui suit un pont se compte.
    let (devices, mut links) = network("I-C C-B1 B1-B2 B2-S1 S1-a C-S2 S2-b");
    links[2].medium = Medium::Radio;
    let found = reviewed(devices, links);
    assert!(
        found[0]
            .reason
            .starts_with("Sur ce schéma, sa panne coupe 6 équipements"),
        "{found:?}"
    );
}

/// Un secours chez un opérateur ou dans un nuage mène peut-être à Internet.
#[test]
fn un_secours_par_un_operateur_est_un_autre_chemin() {
    assert_eq!(points("I-F1 F1-S1 F1-S2 S1-a S2-b"), ["F1"]);
    assert!(points("I-F1 F1-S1 F1-S2 S1-a S2-b S1-O1").is_empty());
    let (mut devices, links) = network("I-F1 F1-S1 F1-S2 S1-a S2-b S1-O1");
    devices.last_mut().unwrap().kind = "cloud".into();
    assert!(points_of((devices, links)).is_empty());
    // Sur le seul chemin d'Internet, il ne change rien.
    assert_eq!(points("I-O1 O1-F1 F1-S1 F1-S2 S1-a S2-b"), ["F1"]);
}

/// Le pare-feu passif n'a souvent que son lien vers l'actif : le second est déjà là.
#[test]
fn un_equipement_deja_double_se_tait() {
    let with = |medium: Medium, ports: [&str; 2], cables: &str| {
        let (mut devices, mut links) = network(cables);
        links[0].medium = medium;
        for (name, port) in ["F1", "F2"].into_iter().zip(ports) {
            let own = devices.iter_mut().find(|device| device.name == name).unwrap();
            own.interfaces.push(Interface::new(id("ha"), port));
        }
        links[0].a.interface = Some(id("ha"));
        links[0].b.interface = Some(id("ha"));
        points_of((devices, links))
    };
    let passive = &format!("F1-F2 {STAR}");
    assert_eq!(with(Medium::HighAvailability, ["1", "1"], passive), ["C"]);
    assert_eq!(with(Medium::Copper, ["HA", "ha1"], passive), ["C"]);
    assert_eq!(with(Medium::Copper, ["port1", "port2"], passive), ["F1", "C"]);
    // Uni à un serveur, il n'est pas doublé.
    let (mut devices, mut links) = network(&format!("F1-N1 {STAR}"));
    devices.swap(0, 1);
    links[0].medium = Medium::HighAvailability;
    assert_eq!(points_of((devices, links)), ["F1", "C"]);
}

/// Un double qui a ses propres câbles ne répond que de ce qu'ils relient.
#[test]
fn un_double_branche_ailleurs_ne_suffit_pas() {
    let with = |medium: Medium, port: &str, cables: &str| {
        let (mut devices, mut links) = network(cables);
        links[0].medium = medium;
        for device in &mut devices[..2] {
            device.interfaces.push(Interface::new(id("p"), port));
        }
        (links[0].a.interface, links[0].b.interface) = (Some(id("p")), Some(id("p")));
        points_of((devices, links))
    };
    let alone = "C1-C2 I-F1 I-F2 F1-C1 F2-C2 C1-S1 C1-S2 S1-a S2-b";
    for (medium, port) in [
        (Medium::HighAvailability, "1"),
        (Medium::Copper, "HA"),
        (Medium::Copper, "Stack1"),
    ] {
        assert_eq!(with(medium, port, alone), ["C1"], "{port}");
        // Chaque étage tient aux deux : rien à dire.
        assert!(with(medium, port, &format!("{alone} C2-S1 C2-S2")).is_empty());
        // Le double n'est relié qu'à l'autre : il le remplace sans doute.
        let passive = "C1-C2 I-C1 C1-S1 C1-S2 S1-a S2-b";
        assert!(with(medium, port, passive).is_empty(), "{port}");
        // Un second câble entre eux, ou un poste d'administration, n'y change rien.
        assert!(with(medium, port, &format!("{passive} C1-C2 C2-c")).is_empty());
    }
    // Un équipement d'un autre type n'est pas son double, et une boucle sur lui-même non plus.
    let (medium, port) = (Medium::HighAvailability, "1");
    assert_eq!(with(medium, port, "C1-S9 I-C1 C1-S1 C1-S2 S1-a S2-b"), ["C1"]);
    assert_eq!(with(medium, port, "C1-C1 I-C1 C1-S1 C1-S2 S1-a S2-b"), ["C1"]);
}

/// Sur un petit réseau, tout tient à une box et à un switch : ce n'est pas une nouvelle.
#[test]
fn un_petit_reseau_ne_dit_rien() {
    for cables in [
        "I-F1 F1-S1 S1-a S1-b S1-c",
        "I-F1 F1-S1 S1-S2 S2-a S2-b",
        // Des bornes, des téléphones et des postes derrière eux ne sont pas des parties du réseau.
        "I-F1 F1-S1 S1-B1 S1-B2 B1-a B2-b S1-T1 S1-T2 T1-c T2-d",
        // Un switch qui ne dessert personne non plus.
        "I-F1 F1-C C-S1 C-S2",
        "I-F1 F1-C C-S1 C-S2 S1-a",
    ] {
        assert!(points(cables).is_empty(), "{cables}");
    }
}

#[test]
fn sans_internet_rien_n_est_coupe() {
    assert!(points(&STAR.replace("I-", "x-")).is_empty());
    // Un opérateur n'est pas Internet.
    assert!(points(&STAR.replace("I-", "O-")).is_empty());
    // Internet est là, mais relié à rien, ou à une autre partie du plan.
    assert!(points(&format!("I-F9 {}", STAR.replace("I-", "x-"))).is_empty());
}

#[test]
fn ce_qui_n_est_pas_un_equipement_reseau_ne_tombe_pas_en_panne() {
    // Un panneau de brassage n'a pas d'électronique, un opérateur n'est pas à nous.
    assert_eq!(
        points("I-O1 O1-P1 P1-F1 F1-C C-P2 P2-S1 P2-S2 S1-a S2-b"),
        ["F1", "C"]
    );
    // Et ni l'un ni l'autre ne se compte parmi les équipements coupés.
    let (devices, links) = network("I-C C-P1 P1-S1 C-S2 S1-a S2-b C-O1");
    let found = reviewed(devices, links);
    assert!(
        found[0]
            .reason
            .starts_with("Sur ce schéma, sa panne coupe 4 équipements"),
        "{found:?}"
    );
}

/// Un lien de secours coupé, ou d'un support sans réseau, reste une raison de se taire.
#[test]
fn un_chemin_de_secours_se_respecte() {
    let with = |medium: Medium, disabled: bool| {
        let (mut devices, mut links) = network("I-C C-S1 C-S2 S1-a S2-b I-S9 S9-S1 S9-S2");
        for rank in [6, 7] {
            links[rank].medium = medium;
            links[rank].a.interface = Some(id("p"));
        }
        let spare = devices.iter_mut().find(|device| device.name == "S9");
        spare.unwrap().interfaces.push(Interface {
            disabled,
            ..Interface::new(id("p"), "1")
        });
        points_of((devices, links))
    };
    assert!(with(Medium::Copper, false).is_empty());
    assert!(with(Medium::Copper, true).is_empty());
    assert!(with(Medium::HighAvailability, false).is_empty());
    // Ce qui ne tient à Internet que par une console, ou par un port coupé, n'est pas coupé davantage.
    let hanging = |medium: Medium, disabled: bool| {
        let (mut devices, mut links) = network(&format!("{STAR} S2-c S2-d"));
        let last = links.len() - 1;
        links[last].medium = medium;
        links[last].b.interface = Some(id("p"));
        let own = devices.last_mut().unwrap();
        own.interfaces.push(Interface {
            disabled,
            ..Interface::new(id("p"), "1")
        });
        reviewed(devices, links)[1].reason.clone()
    };
    let count = |count| {
        format!(
            "Sur ce schéma, sa panne coupe {count} équipements d'Internet. Pour l'éviter : un second cœur relié aux mêmes voisins, et la bascule réglée entre les deux."
        )
    };
    assert_eq!(hanging(Medium::Copper, false), count(6));
    assert_eq!(hanging(Medium::Console, false), count(5));
    assert_eq!(hanging(Medium::Copper, true), count(5));
}

/// Un câble vers une autre page peut y trouver un second chemin.
#[test]
fn ce_qui_part_vers_une_autre_page_n_accuse_pas() {
    let with = |name: &str| {
        let (mut devices, links) = network(STAR);
        let own = devices.iter_mut().find(|device| device.name == name).unwrap();
        own.interfaces.push(Interface {
            wired_elsewhere: true,
            ..Interface::new(id("p"), "1")
        });
        points_of((devices, links))
    };
    // S1 a peut-être un autre chemin : seul S2 est coupé à coup sûr.
    assert!(with("S1").is_empty());
    // Le second chemin de C passe par C : sa panne coupe quand même tout ce qui le suit.
    assert_eq!(with("C"), ["C"]);
    assert_eq!(with("F1"), ["F1", "C"]);
}

#[test]
fn une_pile_est_deja_double() {
    let with = |name: &str, ports: &[&str]| {
        let (mut devices, links) = network("I-C C-S1 C-S2 S1-a S2-b");
        name.clone_into(&mut devices[1].name);
        let ports = ports.iter().map(|port| Interface::new(id(port), *port));
        devices[1].interfaces = ports.collect();
        points_of((devices, links)).len()
    };
    for (name, ports) in [
        ("SW-Core", &["1/1", "1/2"][..]),
        ("SW-Core", &["Gi1/0/1", "Te1/1/1", "MGMT"]),
        ("SW-Core", &["LAN1", "LAN2"]),
        // Le port de gestion d'un switch seul.
        ("SW-Core", &["Gi0/0", "Gi1/0/1", "Gi1/0/2"]),
        ("SW-Harfang", &[]),
        ("SW-Empile", &[]),
    ] {
        assert_eq!(with(name, ports), 1, "{name} {ports:?}");
    }
    for (name, ports) in [
        ("SW-Core", &["1/1", "2/1"][..]),
        ("SW-Core", &["Gi1/0/1", "Gi2/0/1"]),
        ("SW-Core", &["1/1", "MGMT", "Te12/1"]),
        ("SW-Core", &["ge-0/0/1", "ge-1/0/1"]),
        ("SW-Core", &["Gi0/0", "Gi1/0/1", "Gi2/0/1"]),
        ("Pile cœur", &[]),
        ("core-stack2", &[]),
        ("SW-Core (châssis)", &[]),
    ] {
        assert_eq!(with(name, ports), 0, "{name} {ports:?}");
    }
}

/// Au hasard : le parcours unique dit la même chose que retirer chaque équipement et recommencer. Un bout ne donne le réseau qu'à un
/// bout qui n'a que d'autres bouts autour de lui.
#[test]
fn retirer_un_equipement_donne_le_meme_compte() {
    let mut seed = 11_u64;
    let mut roll = |most: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) as usize % most
    };
    let kinds = [
        "switch",
        "switch",
        "switch",
        "switch",
        "switch",
        "switch",
        "switch",
        "switch",
        "pare-feu",
        "pc",
        "nas",
        "point-acces",
        "repartiteur",
        "prise-reseau",
        "reseau-operateur",
    ];
    let mut seen = [0; 2];
    for _ in 0..6_000 {
        let count = 6 + roll(16);
        let mut devices: Vec<Device> = (0..count)
            .map(|rank| device(kinds[roll(kinds.len())], &rank.to_string()))
            .collect();
        devices[0].kind = "internet".into();
        if roll(4) == 0 {
            devices[roll(count)].kind = "internet".into();
        }
        if roll(4) == 0 {
            let own = roll(count);
            devices[own].interfaces.push(Interface {
                wired_elsewhere: true,
                ..Interface::new(id("p"), "p")
            });
        }
        // Un arbre, et quelques câbles en plus.
        let mut links: Vec<[usize; 2]> = (1..count).map(|rank| [roll(rank), rank]).collect();
        links.extend((0..roll(3)).map(|_| [roll(count), roll(count)]));
        if roll(4) == 0 {
            links.swap_remove(roll(count - 1));
        }
        let kind = |rank: usize| &*devices[rank].kind;
        let near = |own: usize| {
            let links = links
                .iter()
                .filter(move |[a, b]| a != b && (*a == own || *b == own));
            links.map(move |[a, b]| if *a == own { *b } else { *a })
        };
        // Deux bornes reliées font un pont.
        let is_end: Vec<bool> = (0..count)
            .map(|own| match kind(own) {
                "pc" | "nas" | "repartiteur" => true,
                "point-acces" => !near(own).any(|other| kind(other) == "point-acces"),
                _ => false,
            })
            .collect();
        let gives =
            |from: usize, to: usize| !is_end[from] || is_end[to] && near(to).all(|other| is_end[other]);
        let reach = |starts: &[usize], without: Option<usize>| -> Vec<bool> {
            let mut reached = vec![false; count];
            for start in starts {
                reached[*start] = Some(*start) != without;
            }
            for _ in 0..count {
                for (a, b) in links.iter().flat_map(|[a, b]| [(*a, *b), (*b, *a)]) {
                    if Some(a) != without && Some(b) != without && reached[a] && gives(a, b) {
                        reached[b] = true;
                    }
                }
            }
            reached
        };
        let is = |rank: usize, kind: &str| &*devices[rank].kind == kind;
        let sources: Vec<usize> = (0..count).filter(|rank| is(*rank, "internet")).collect();
        let elsewhere =
            (0..count).filter(|rank| !devices[*rank].interfaces.is_empty() || is(*rank, "reseau-operateur"));
        let starts: Vec<usize> = sources.iter().copied().chain(elsewhere).collect();
        let served = reach(&sources, None);
        // Ceux que chacun coupe.
        let cut: Vec<Vec<usize>> = (0..count)
            .map(|own| {
                let left = reach(&starts, Some(own));
                (0..count)
                    .filter(|rank| *rank != own && served[*rank] && !left[*rank])
                    .filter(|rank| !is(*rank, "prise-reseau") && !is(*rank, "reseau-operateur"))
                    .filter(|rank| !is(*rank, "internet"))
                    .collect()
            })
            .collect();
        let is_network = |rank: usize| is(rank, "switch") || is(rank, "pare-feu");
        let relays = |own: usize| -> Vec<usize> {
            let all = cut[own].iter().copied();
            all.filter(|rank| is_network(*rank) && !cut[*rank].is_empty())
                .collect()
        };
        let mut expected: Vec<(usize, usize)> = (0..count)
            .filter(|own| is_network(*own) && served[*own])
            .filter(|own| {
                let last = relays(*own).into_iter().filter(|rank| relays(*rank).is_empty());
                last.count() >= 2
            })
            .map(|own| (cut[own].len(), own))
            .collect();
        expected.sort_by_key(|(lost, own)| (std::cmp::Reverse(*lost), *own));
        seen[usize::from(!expected.is_empty())] += 1;
        let cables = links.iter().enumerate().map(|(rank, [a, b])| {
            let (a, b) = (id(&a.to_string()), id(&b.to_string()));
            Link::new(id(&format!("l{rank}")), a, b, Medium::Copper)
        });
        let found = whole(Document::new("Essai", devices.clone(), cables.collect()).unwrap());
        let serves = (0..count).any(|rank| served[rank] && is_network(rank));
        let outages = match serves {
            true => Outages::Checked,
            false if sources.is_empty() => Outages::NoInternet,
            false
                if sources.iter().any(|rank| !devices[*rank].interfaces.is_empty())
                    && sources
                        .iter()
                        .all(|rank| links.iter().all(|link| !link.contains(rank))) =>
            {
                Outages::Elsewhere
            }
            false => Outages::Unlinked,
        };
        assert_eq!(found.outages, outages);
        let found = found.findings;
        let found: Vec<(String, bool)> = found
            .iter()
            .zip(&expected)
            .map(|(finding, (lost, _))| {
                let start = format!("Sur ce schéma, sa panne coupe {lost} équipements");
                (finding.id.clone(), finding.reason.starts_with(&start))
            })
            .chain(
                found
                    .iter()
                    .skip(expected.len())
                    .map(|finding| (finding.id.clone(), false)),
            )
            .collect();
        let expected: Vec<(String, bool)> = expected
            .iter()
            .map(|(_, own)| (format!("panne:{own}"), true))
            .collect();
        assert_eq!(found, expected);
    }
    eprintln!("sans point, avec : {seen:?}");
    assert!(seen[0] > 300 && seen[1] > 300, "{seen:?}");
}

/// Une relation n'est pas un câble : elle ne sauve rien d'une panne, n'en cause aucune, et ne relie pas « Internet ».
#[test]
fn une_relation_ne_compte_jamais_comme_un_cable() {
    for cables in [
        STAR,
        "F1-S1 S1-a",
        "I-a F1-S1 S1-b",
        "I-F1 I-F2 F1-C F2-C C-S1 C-S2 S1-a S2-b",
    ] {
        let (devices, links) = network(cables);
        let names: Vec<String> = devices.iter().map(|own| own.name.clone()).collect();
        let bare = Document::new("Essai", devices, links).unwrap();
        // De chacun vers tous les autres : un seul de ces chemins pris pour un câble changerait la revue.
        let mut all = Vec::new();
        for kind in [
            RelationKind::Dependency,
            RelationKind::Vpn,
            RelationKind::HighAvailability,
            RelationKind::Carrier,
        ] {
            for (a, from) in names.iter().enumerate() {
                for to in &names[a + 1..] {
                    all.push(Relation::new(
                        id(&format!("r{}", all.len())),
                        kind,
                        id(from),
                        id(to),
                    ));
                }
            }
        }
        let related = bare.clone().with_relations(all).unwrap();
        assert_eq!(whole(related), whole(bare), "{cables}");
    }
}
