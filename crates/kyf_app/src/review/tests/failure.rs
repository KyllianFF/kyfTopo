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
            "Sa panne coupe 5 équipements d'Internet. Un second pare-feu, relié aux mêmes voisins, l'évite.",
            "Sa panne coupe 4 équipements d'Internet. Un second cœur, relié aux mêmes voisins, l'évite.",
        ]
    );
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
        found[0].reason.starts_with("Sa panne coupe 4 équipements"),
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
            "Sa panne coupe {count} équipements d'Internet. Un second cœur, relié aux mêmes voisins, l'évite."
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
        ("SW-Harfang", &[]),
        ("SW-Empile", &[]),
    ] {
        assert_eq!(with(name, ports), 1, "{name} {ports:?}");
    }
    for (name, ports) in [
        ("SW-Core", &["1/1", "2/1"][..]),
        ("SW-Core", &["Gi1/0/1", "Gi2/0/1"]),
        ("SW-Core", &["1/1", "MGMT", "Te12/1"]),
        ("Pile cœur", &[]),
        ("core-stack2", &[]),
        ("SW-Core (châssis)", &[]),
    ] {
        assert_eq!(with(name, ports), 0, "{name} {ports:?}");
    }
}

/// Au hasard : le parcours unique dit la même chose que retirer chaque équipement et recommencer.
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
        "pare-feu",
        "pc",
        "prise-reseau",
        "reseau-operateur",
    ];
    let mut seen = [0; 2];
    for _ in 0..3_000 {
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
        let reach = |starts: &[usize], without: Option<usize>| -> Vec<bool> {
            let mut reached = vec![false; count];
            for start in starts {
                reached[*start] = Some(*start) != without;
            }
            for _ in 0..count {
                for [a, b] in &links {
                    if Some(*a) != without && Some(*b) != without && (reached[*a] || reached[*b]) {
                        (reached[*a], reached[*b]) = (true, true);
                    }
                }
            }
            reached
        };
        let is = |rank: usize, kind: &str| &*devices[rank].kind == kind;
        let sources: Vec<usize> = (0..count).filter(|rank| is(*rank, "internet")).collect();
        let elsewhere = (0..count).filter(|rank| !devices[*rank].interfaces.is_empty());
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
        let links = links.iter().enumerate().map(|(rank, [a, b])| {
            let (a, b) = (id(&a.to_string()), id(&b.to_string()));
            Link::new(id(&format!("l{rank}")), a, b, Medium::Copper)
        });
        let found = reviewed(devices.clone(), links.collect());
        let found: Vec<(String, bool)> = found
            .iter()
            .zip(&expected)
            .map(|(finding, (lost, _))| {
                let start = format!("Sa panne coupe {lost} équipements");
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
