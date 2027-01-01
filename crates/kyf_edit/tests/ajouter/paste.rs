//! Copier, coller, dupliquer : les critères 7 à 9 et 11 de la spécification.

use crate::{at, copy, done, empty, id, ids, line, named, names, refused};
use kyf_edit::{Clip, Command, Counted, Ids, MAX_STEPS, Refusal};
use kyf_model::{
    Aggregate, Criticality, Device, DeviceDetails, Document, End, Interface, Landing, Link,
    MAX_ALL_WAYPOINTS, MAX_COORDINATE, MAX_NAME, MAX_OBJECTS, MAX_WAYPOINTS, Medium, Member, ObjectId,
    PortDetails, Status, noted,
};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn duplicate(objects: &str) -> Command {
    Command::Duplicate {
        objects: ids(objects),
    }
}

fn paste(clip: &Arc<Clip>, x: f64, y: f64) -> Command {
    Command::Paste {
        clip: Arc::clone(clip),
        by: at(x, y),
    }
}

/// Tous les identifiants, ceux des interfaces compris.
fn all_ids(document: &Document) -> HashSet<ObjectId> {
    let ports = document.devices().iter().flat_map(|device| &device.interfaces);
    let mut all = Ids::taken(document);
    all.extend(ports.map(|port| port.id.clone()));
    all
}

/// Critères 7 et 9.
#[test]
fn une_copie_a_ses_cables_et_ses_agregats_mais_pas_ses_adresses() {
    let start = line();
    let (next, report) = done(&start, &duplicate("c a cd b"), &mut Ids::seeded(1));
    // L'original n'a pas changé.
    assert_eq!(next.devices()[..4], *start.devices());
    assert_eq!(next.links()[..2], *start.links());
    let copies = &next.devices()[4..];
    assert_eq!(names(&next)[4..], ["SW 1 copie", "SW 2 copie", "SW 3 copie"]);
    let added: Vec<_> = report
        .added
        .iter()
        .map(|added| (&added.id, &added.name))
        .collect();
    assert_eq!(
        added,
        copies
            .iter()
            .map(|copy| (&copy.id, &copy.name))
            .collect::<Vec<_>>()
    );
    for (copy, source) in copies.iter().zip(start.devices()) {
        assert_eq!(copy.position, at(source.position.x, 120.0));
        assert!(copy.address.is_none() && copy.shown_address().is_none() && !copy.locked);
        assert_eq!(copy.interfaces[1].vlans, source.interfaces[1].vlans);
        assert_eq!(copy.interfaces[1].name, "i2");
    }
    // Un câble sur deux : `d` n'est pas copié, le port de `c` est libre.
    let [cable] = &next.links()[2..] else {
        panic!("{:?}", next.links());
    };
    assert_eq!((&cable.a.device, &cable.b.device), (&copies[0].id, &copies[1].id));
    assert_eq!(cable.a.interface.as_ref(), Some(&copies[0].interfaces[0].id));
    assert_eq!(cable.waypoints, [at(50.0, 167.3)]);
    assert_eq!(
        (cable.landing, cable.medium),
        (Some(Landing::Vertical(60.0)), Medium::MultiModeFiber)
    );
    // L'agrégat vient en entier, même sans son câble.
    let [first, second] = next.aggregates() else {
        panic!("{:?}", next.aggregates());
    };
    assert_eq!((second.name.as_str(), &second.vlans), ("Po1", &first.vlans));
    let ports: Vec<_> = copies[2].interfaces.iter().map(|port| port.id.clone()).collect();
    assert_eq!((&second.device, &second.members), (&copies[2].id, &ports));
    assert!(next.dangling().is_empty());
    // Aucun identifiant ne vient de l'original.
    let new: HashSet<ObjectId> = {
        let ports = copies
            .iter()
            .flat_map(|copy| &copy.interfaces)
            .map(|port| port.id.clone());
        let own = copies.iter().map(|copy| copy.id.clone());
        own.chain(ports)
            .chain([cable.id.clone(), second.id.clone()])
            .collect()
    };
    assert_eq!(new.len(), 3 + 6 + 2);
    assert!(new.is_disjoint(&all_ids(&start)));
}

/// Sinon, choisir l'original choisirait aussi sa copie.
#[test]
fn une_copie_n_est_pas_dans_le_groupe_de_l_original() {
    let mut device = Device::new(id("a"), "switch", "SW 1", at(0.0, 0.0));
    device.group = Some(id("g"));
    let start = Document::new("", vec![device], Vec::new()).unwrap();
    let (next, _) = done(&start, &duplicate("a"), &mut Ids::seeded(1));
    let groups = next.devices().iter().map(|device| device.group.clone());
    assert_eq!(groups.collect::<Vec<_>>(), [Some(id("g")), None]);
}

/// Critère 8.
#[test]
fn la_copie_se_colle_au_centre_puis_de_28_en_28() {
    let start = line();
    let clip = copy(&start, "a c");
    assert_eq!(clip.count(), 2);
    assert_eq!(clip.text(), "SW 1\r\nSW 3");
    let mut ids = Ids::seeded(1);
    let mut document = empty();
    for pasted in 0..50 {
        let by = clip.shift(at(500.0, -300.0), pasted);
        document = done(&document, &paste(&clip, by.x, by.y), &mut ids).0;
        let more = 28.0 * pasted as f64;
        let [.., a, c] = document.devices() else { return };
        assert_eq!(
            (a.position, c.position),
            (at(400.0 + more, -300.0 + more), at(600.0 + more, -300.0 + more))
        );
    }
    assert_eq!(document.devices().len(), 100);
    assert_eq!(
        names(&document)[..4],
        ["SW 1 copie", "SW 3 copie", "SW 1 copie 2", "SW 3 copie 2"]
    );
    assert_eq!(names(&document)[98], "SW 1 copie 50");
    let all: HashSet<&str> = names(&document).into_iter().collect();
    assert_eq!((all.len(), document.aggregates().len()), (100, 50));
    assert_eq!(all_ids(&document).len(), 100 + 200 + 50);
    const { assert!(MAX_STEPS > 50) };
    // Un milieu qui n'est pas entier : le décalage l'est quand même.
    let by = clip.shift(at(0.3, 0.7), 0);
    assert_eq!(by, at(-100.0, 1.0));
}

#[test]
fn une_copie_survit_a_son_original_et_a_son_schema() {
    let start = line();
    let clip = copy(&start, "a b c d");
    let delete = Command::Delete {
        objects: ids("a c d"),
    };
    let left = done(&start, &delete, &mut Ids::seeded(1)).0;
    for target in [left, empty(), named(&["SW 1 copie", "SW 1 copie 3"])] {
        let next = done(&target, &paste(&clip, 0.0, 0.0), &mut Ids::seeded(1)).0;
        assert_eq!(next.devices().len(), target.devices().len() + 4);
        assert!(next.dangling().is_empty());
        let added = |count: fn(&Document) -> usize| count(&next) - count(&target);
        assert_eq!(added(|document| document.links().len()), 2);
        assert_eq!(added(|document| document.aggregates().len()), 1);
        let expected = if names(&target).contains(&"SW 1 copie") {
            "SW 1 copie 2"
        } else {
            "SW 1 copie"
        };
        assert_eq!(names(&next)[target.devices().len()], expected);
    }
}

/// Un vieux fichier peut citer des interfaces absentes : sa copie ne le fait plus, et garde ses câbles.
#[test]
fn une_copie_ne_cite_rien_d_absent() {
    let end = |port: &str| End {
        device: id("n0"),
        interface: Some(id(port)),
    };
    let mut devices = named(&["A", "B"]).devices().to_vec();
    devices[0].interfaces = vec![Interface::new(id("i1"), "1")];
    let cables = vec![
        Link::new(id("l1"), end("perdue"), id("n1"), Medium::Copper),
        Link::new(id("l2"), end("i1"), id("n1"), Medium::Copper),
    ];
    let group = |name: &str, members: &str| Aggregate::new(id(name), id("n0"), name, ids(members));
    let start = Document::new("Vieux", devices, cables)
        .unwrap()
        .with_aggregates(vec![group("p1", "perdue i1"), group("p2", "perdue")])
        .unwrap();
    let next = done(&start, &duplicate("n0 n1"), &mut Ids::seeded(1)).0;
    assert_eq!(next.dangling(), start.dangling());
    assert_eq!(next.links().len(), 4);
    assert!(next.links()[2].a.interface.is_none() && next.links()[3].a.interface.is_some());
    // Un agrégat sans interface n'existe pas.
    assert_eq!(next.aggregates().len(), 3);
    assert_eq!(next.aggregates()[2].members.len(), 1);
}

/// Une sous-interface copiée est une part du port copié ; ses adresses restent à l'original.
#[test]
fn une_copie_cite_ses_propres_ports_et_n_a_aucune_adresse() {
    let port = |name: &str, parent: &str, description: &str| Interface {
        details: noted(PortDetails {
            description: description.to_owned(),
            macs: vec!["02:00:00:00:00:01".to_owned()],
            more_addresses: vec!["192.0.2.9/24".to_owned()],
            parent: Some(id(parent)),
            ..PortDetails::default()
        }),
        ..Interface::new(id(name), name)
    };
    let mut devices = named(&["A"]).devices().to_vec();
    // Le premier cite un port qui vient après lui, le dernier un port absent.
    devices[0].interfaces = vec![
        port("i1", "i2", "x"),
        port("i2", "perdue", "y"),
        port("i3", "perdue", ""),
    ];
    let start = Document::new("Essai", devices, vec![]).unwrap();
    let next = done(&start, &duplicate("n0"), &mut Ids::seeded(1)).0;
    let ports = &next.devices()[1].interfaces;
    let details = |rank: usize| ports[rank].details.as_deref().cloned();
    let only = |description: &str, parent: Option<&ObjectId>| PortDetails {
        description: description.to_owned(),
        parent: parent.cloned(),
        ..PortDetails::default()
    };
    assert_eq!(details(0), Some(only("x", Some(&ports[1].id))));
    assert_eq!(details(1), Some(only("y", None)));
    assert_eq!(details(2), None);
}

/// Une copie est une autre machine : elle n'a pas les numéros de l'original. Déplacé, l'original garde tout.
#[test]
fn une_copie_n_a_ni_numero_ni_nom_d_hote_mais_garde_le_reste() {
    let member = |serial: &str| Member {
        name: "Membre 1".to_owned(),
        model: "C9300".to_owned(),
        serial: serial.to_owned(),
    };
    let own = |serial: &str, asset_tag: &str, hostname: &str| DeviceDetails {
        hostname: hostname.to_owned(),
        serial: serial.to_owned(),
        asset_tag: asset_tag.to_owned(),
        role: "Accès".to_owned(),
        status: Status::Planned,
        criticality: Some(Criticality::Important),
        vendor: "Cisco".to_owned(),
        model: "C9200L".to_owned(),
        system: "IOS XE".to_owned(),
        site: "Nantes".to_owned(),
        room: "Local".to_owned(),
        rack: "B2".to_owned(),
        rack_unit: "U18".to_owned(),
        members: vec![member(serial)],
        ..DeviceDetails::default()
    };
    let mut devices = named(&["A", "B"]).devices().to_vec();
    devices[0].details = noted(own("FCW0000X0AA", "RES-1", "sw-a"));
    // Le second n'a que des numéros : sa copie n'a plus rien à dire.
    devices[1].details = noted(DeviceDetails {
        serial: "FCW0000X0BB".to_owned(),
        ..DeviceDetails::default()
    });
    let start = Document::new("Essai", devices, vec![]).unwrap();
    let clip = Arc::new(copy(&start, "n0 n1"));
    for command in [duplicate("n0 n1"), paste(&clip, 0.0, 400.0)] {
        let next = done(&start, &command, &mut Ids::seeded(1)).0;
        assert_eq!(next.devices()[..2], *start.devices());
        assert_eq!(next.devices()[2].details.as_deref(), Some(&own("", "", "")));
        assert_eq!(next.devices()[3].details, None);
    }
    let moved = Command::Move {
        objects: ids("n0 n1"),
        by: at(0.0, 50.0),
    };
    let next = done(&start, &moved, &mut Ids::seeded(1)).0;
    let details = |document: &Document| [0, 1].map(|rank| document.devices()[rank].details.clone());
    assert_eq!(details(&next), details(&start));
}

/// Un point ignoré qui cite un objet parti ne se met pas à parler d'un nouveau.
#[test]
fn un_identifiant_cite_par_un_point_ignore_est_pris() {
    let cited = kyf_model::Cited {
        object: id("parti"),
        port: Some(id("port")),
    };
    let ignored = kyf_model::Ignored {
        rule: "regle".to_owned(),
        objects: vec![cited],
    };
    let taken = Ids::taken(&empty().with_ignored(vec![ignored]).unwrap());
    assert!(taken.contains(&id("parti")) && taken.contains(&id("port")));
}

#[test]
fn sans_equipement_il_n_y_a_rien_a_copier() {
    let start = line();
    for objects in ["", "ab cd"] {
        assert_eq!(Clip::copy(&start, &ids(objects)), Ok(None));
        assert_eq!(done(&start, &duplicate(objects), &mut Ids::seeded(1)).0, start);
    }
    assert_eq!(
        refused(&start, &duplicate("a z")),
        Refusal::UnknownObject(id("z"))
    );
    assert_eq!(
        refused(&start, &paste(&copy(&start, "a"), f64::NAN, 0.0)),
        Refusal::InvalidShift
    );
}

#[test]
fn les_noms_des_copies_restent_courts_et_libres() {
    let long = "é".repeat(MAX_NAME);
    let cut = |end: &str| format!("{}{end}", "é".repeat(MAX_NAME - 12));
    for (taken, source, expected) in [
        (vec![], "Pare-feu", "Pare-feu copie".to_owned()),
        // La copie d'une copie prend le numéro suivant.
        (vec![], "SW 1 copie", "SW 1 copie 2".to_owned()),
        (vec!["SW 1 copie"], "SW 1 copie 2", "SW 1 copie 3".to_owned()),
        // Un trou se comble.
        (
            vec!["SW 1 copie", "SW 1 copie 3"],
            "SW 1",
            "SW 1 copie 2".to_owned(),
        ),
        // Ceux-là ne sont pas des copies.
        (vec![], "Photocopie", "Photocopie copie".to_owned()),
        (vec![], "copie", "copie copie".to_owned()),
        (vec![], "", "copie".to_owned()),
        (vec![], &long, cut(" copie")),
        (vec![&cut(" copie")], &long, cut(" copie 2")),
    ] {
        let start = named(&[&[source], &*taken].concat());
        let next = done(&start, &duplicate("n0"), &mut Ids::seeded(1)).0;
        assert_eq!(names(&next).last(), Some(&&*expected));
    }
}

/// Le groupe garde sa forme, tracés compris.
#[test]
fn au_bord_du_plan_la_copie_s_arrete_d_un_bloc() {
    let clip = copy(&line(), "a b c d");
    let next = done(&empty(), &paste(&clip, 1e9, -1e9), &mut Ids::seeded(1)).0;
    let places: Vec<f64> = next
        .devices()
        .iter()
        .map(|device| MAX_COORDINATE - device.position.x)
        .collect();
    assert_eq!(places, [300.0, 200.0, 100.0, 0.0]);
    assert_eq!(
        next.links()[0].waypoints,
        [at(MAX_COORDINATE - 250.0, 47.3 - MAX_COORDINATE)]
    );
}

/// Au bord, la copie double prend le premier côté où elle tient.
#[test]
fn dans_un_coin_la_copie_ne_tombe_pas_sur_l_original() {
    let most = MAX_COORDINATE;
    for (x, y, expected) in [
        (most, most, (most - 120.0, most)),
        (most, 0.0, (most, 120.0)),
        (0.0, most - 10.0, (120.0, most - 10.0)),
        (-most, most, (120.0 - most, most)),
        (most - 40.0, most - 41.0, (most - 160.0, most - 41.0)),
    ] {
        let device = Device::new(id("a"), "switch", "A", at(x, y));
        let start = Document::new("Coin", vec![device], vec![]).unwrap();
        let next = done(&start, &duplicate("a"), &mut Ids::seeded(1)).0;
        assert_eq!(next.devices()[1].position, at(expected.0, expected.1));
    }
    // Un point de passage au bord compte aussi, et le groupe garde sa forme.
    let mut cable = Link::new(id("l"), id("n0"), id("n1"), Medium::Copper);
    cable.waypoints = vec![at(most, 50.0)];
    let start = Document::new("Bord", named(&["A", "B"]).devices().to_vec(), vec![cable]).unwrap();
    let next = done(&start, &duplicate("n0 n1"), &mut Ids::seeded(1)).0;
    assert_eq!(next.devices()[2].position, at(0.0, 120.0));
    assert_eq!(next.links()[1].waypoints, [at(most, 170.0)]);
    // Un groupe large comme le plan va dessous.
    let devices = [-most, most].map(|x| Device::new(id(&format!("d{x}")), "pc", "", at(x, 0.0)));
    let start = Document::new("Large", devices.to_vec(), vec![]).unwrap();
    let objects = start.devices().iter().map(|device| device.id.clone()).collect();
    let next = done(&start, &Command::Duplicate { objects }, &mut Ids::seeded(1)).0;
    assert_eq!(next.devices()[2].position, at(-most, 120.0));
}

/// Ctrl+D plusieurs fois, sur la dernière copie.
#[test]
fn les_copies_doubles_ne_se_recouvrent_jamais() {
    let most = MAX_COORDINATE;
    for (x, y) in [
        (most, most),
        (most, -most),
        (-most, 0.0),
        (most - 10.0, most - 40.0),
        (0.0, 0.0),
    ] {
        let device = Device::new(id("a"), "switch", "A", at(x, y));
        let mut document = Document::new("Coin", vec![device], vec![]).unwrap();
        let mut ids = Ids::seeded(1);
        for _ in 0..30 {
            let objects = vec![document.devices().last().unwrap().id.clone()];
            document = done(&document, &Command::Duplicate { objects }, &mut ids).0;
        }
        let places = document.devices().iter().map(|device| device.position);
        let places: HashSet<_> = places
            .map(|place| (place.x.to_bits(), place.y.to_bits()))
            .collect();
        assert_eq!(places.len(), 31, "{x} {y}");
    }
}

/// Même chose pour les collages qui se suivent.
#[test]
fn dans_un_coin_les_collages_ne_se_recouvrent_pas() {
    let clip = copy(&line(), "a c");
    let corner = at(MAX_COORDINATE, 0.0);
    let mut seen = HashSet::new();
    let mut document = empty();
    for pasted in 0..5 {
        let by = clip.shift(corner, pasted);
        document = done(
            &document,
            &paste(&clip, by.x, by.y),
            &mut Ids::seeded(pasted as u64),
        )
        .0;
        let [.., a, c] = document.devices() else { return };
        assert_eq!(c.position.x - a.position.x, 200.0);
        assert!(seen.insert(c.position.x.to_bits()), "{pasted}");
    }
}

/// Un collage trop gros est refusé avant tout tirage.
#[test]
fn un_refus_ne_tire_aucun_identifiant() {
    let full = named(&vec!["x"; MAX_OBJECTS]);
    let pair = copy(&named(&["A", "B"]), "n0 n1");
    let mut ids = Ids::seeded(1);
    let before = format!("{ids:?}");
    for command in [
        paste(&pair, 0.0, 0.0),
        duplicate("n0"),
        crate::add("baie", 0.0, 0.0),
    ] {
        assert!(kyf_edit::plan(&full, &command, &mut ids).is_err());
        assert_eq!(format!("{ids:?}"), before);
    }
}

/// Un nom venu avec ses accents à part est le même nom.
#[test]
fn un_accent_a_part_ne_donne_pas_un_double() {
    let start = named(&["Re\u{301}seau 1"]);
    let mut ids = Ids::seeded(1);
    let next = done(&start, &crate::add("equipement-reseau", 0.0, 0.0), &mut ids).0;
    assert_eq!(names(&next)[1], "Réseau 2");
    let start = named(&["Réseau", "Re\u{301}seau copie"]);
    assert_eq!(
        names(&done(&start, &duplicate("n0"), &mut ids).0)[2],
        "Réseau copie 2"
    );
}

#[test]
fn un_schema_plein_refuse_la_copie_entiere() {
    let too_many = |what, most| Refusal::TooMany { what, most };
    let pair = named(&["A", "B"]);
    let full = named(&vec!["x"; MAX_OBJECTS - 1]);
    let refusal = refused(&full, &paste(&copy(&pair, "n0 n1"), 0.0, 0.0));
    assert_eq!(refusal, too_many(Counted::Devices, MAX_OBJECTS));
    done(&full, &paste(&copy(&pair, "n0"), 0.0, 0.0), &mut Ids::seeded(1));

    let with = |cables: usize, points: usize| {
        let cables = (0..cables).map(|rank| {
            let mut cable = Link::new(id(&format!("l{rank}")), id("n0"), id("n1"), Medium::Copper);
            cable.waypoints = vec![at(0.0, 0.0); points];
            cable
        });
        Document::new("Essai", pair.devices().to_vec(), cables.collect()).unwrap()
    };
    let refusal = refused(&with(MAX_OBJECTS / 2 + 1, 0), &duplicate("n0 n1"));
    assert_eq!(refusal, too_many(Counted::Links, MAX_OBJECTS));
    let refusal = refused(
        &with(MAX_ALL_WAYPOINTS / MAX_WAYPOINTS, MAX_WAYPOINTS),
        &duplicate("n0 n1"),
    );
    assert_eq!(refusal, too_many(Counted::Waypoints, MAX_ALL_WAYPOINTS));
    let groups =
        (0..=MAX_OBJECTS / 2).map(|rank| Aggregate::new(id(&format!("p{rank}")), id("n0"), "", ids("i")));
    let mut devices = pair.devices().to_vec();
    devices[0].interfaces = vec![Interface::new(id("i"), "1")];
    let grouped = Document::new("Essai", devices, vec![]).unwrap();
    let grouped = grouped.with_aggregates(groups.collect()).unwrap();
    let refusal = refused(&grouped, &duplicate("n0"));
    assert_eq!(refusal, too_many(Counted::Aggregates, MAX_OBJECTS));
}

/// Dix mille équipements du même nom, ou de noms qui ne diffèrent qu'à la fin : la recherche d'un nom libre reste courte.
#[test]
fn dix_mille_copies_se_collent_vite() {
    let long = "x".repeat(MAX_NAME - 6);
    for name in [
        |_: &str, _| "SW".to_owned(),
        |long: &str, rank: usize| format!("{long}{rank:05}"),
    ] {
        let devices = (0..MAX_OBJECTS / 2).map(|rank| {
            Device::new(
                id(&format!("d{rank}")),
                "switch",
                name(&long, rank),
                at(rank as f64, 0.0),
            )
        });
        let start = Document::new("Grand", devices.collect(), vec![]).unwrap();
        let objects: Vec<ObjectId> = start.devices().iter().map(|device| device.id.clone()).collect();
        let clock = Instant::now();
        let next = done(&start, &Command::Duplicate { objects }, &mut Ids::seeded(1)).0;
        assert!(clock.elapsed() < Duration::from_secs(10), "{:?}", clock.elapsed());
        let new: HashSet<&str> = names(&next)[MAX_OBJECTS / 2..].iter().copied().collect();
        assert_eq!(new.len(), MAX_OBJECTS / 2);
    }
}

/// Vrai si aucun de ces équipements n'est à moins de 100 sur 90 d'un autre.
fn are_apart(document: &Document) -> bool {
    let places: Vec<_> = document.devices().iter().map(|device| device.position).collect();
    let is_near = |a: usize, b: usize| {
        let (a, b) = (places[a], places[b]);
        (a.x - b.x).abs() < 100.0 && (a.y - b.y).abs() < 90.0
    };
    (0..places.len()).all(|a| (0..a).all(|b| !is_near(a, b)))
}

/// Une copie se pose à une place libre : à droite, sinon dessous, sinon à gauche, sinon au-dessus, puis plus loin.
#[test]
fn une_copie_double_trouve_une_place_libre() {
    let placed = |places: &[(f64, f64)]| {
        let devices = places.iter().enumerate();
        let devices = devices.map(|(rank, (x, y))| {
            let name = rank.to_string();
            Device::new(id(&format!("n{rank}")), "switch", name, at(*x, *y))
        });
        Document::new("Essai", devices.collect(), vec![]).unwrap()
    };
    let row: Vec<_> = (-3..=3).map(|x| (120.0 * f64::from(x), 40.0)).collect();
    let block = [
        (0.0, 0.0),
        (120.0, 0.0),
        (240.0, 0.0),
        (0.0, 120.0),
        (240.0, 120.0),
    ];
    for (places, chosen) in [
        // Seul, au milieu d'une rangée, puis un bloc de cinq à côté d'un voisin.
        (vec![(20.0, 20.0)], "n0"),
        (row, "n3"),
        ([&block[..], &[(400.0, 60.0)]].concat(), "n0 n1 n2 n3 n4"),
    ] {
        let mut document = placed(&places);
        let mut ids = Ids::seeded(1);
        let mut chosen = crate::ids(chosen);
        // Ctrl+D trois fois de suite : chaque copie est choisie, et copiée à son tour.
        for _ in 0..3 {
            let old = document.devices().len();
            let sources: Vec<_> = chosen
                .iter()
                .map(|id| document.device(id).unwrap().position)
                .collect();
            document = done(&document, &Command::Duplicate { objects: chosen }, &mut ids).0;
            let copies = &document.devices()[old..];
            assert!(are_apart(&document), "{places:?}");
            // Le bloc garde sa forme.
            let by = |copy: &Device, source: &kyf_model::Position| {
                (copy.position.x - source.x, copy.position.y - source.y)
            };
            let first = by(&copies[0], &sources[0]);
            assert!(
                copies
                    .iter()
                    .zip(&sources)
                    .all(|(copy, source)| by(copy, source) == first)
            );
            // Toujours sur la grille, de 20 en 20.
            assert_eq!((first.0 % 20.0, first.1 % 20.0), (0.0, 0.0));
            chosen = copies.iter().map(|copy| copy.id.clone()).collect();
        }
    }
    // L'ordre des côtés, avec l'original copié sans fin.
    let mut document = placed(&[(0.0, 0.0)]);
    for expected in [
        (120.0, 0.0),
        (0.0, 120.0),
        (-120.0, 0.0),
        (0.0, -120.0),
        (240.0, 0.0),
        (0.0, 240.0),
    ] {
        let mut ids = Ids::seeded(document.devices().len() as u64);
        document = done(&document, &duplicate("n0"), &mut ids).0;
        let place = document.devices().last().unwrap().position;
        assert_eq!(place, at(expected.0, expected.1));
    }
}

/// Au milieu d'un plan serré de dix mille équipements, la copie en sort, et vite.
#[test]
fn un_plan_serre_laisse_sortir_la_copie() {
    let devices = (0..MAX_OBJECTS - 1).map(|rank| {
        let (x, y) = ((rank % 100) as f64, (rank / 100) as f64);
        let name = id(&format!("n{rank}"));
        Device::new(name, "switch", "SW", at(120.0 * x, 120.0 * y))
    });
    let start = Document::new("Serré", devices.collect(), vec![]).unwrap();
    let clock = Instant::now();
    let next = done(&start, &duplicate("n5050"), &mut Ids::seeded(1)).0;
    assert!(clock.elapsed() < Duration::from_secs(5), "{:?}", clock.elapsed());
    let place = next.devices().last().unwrap().position;
    assert_eq!(place, at(120.0 * 100.0, 120.0 * 50.0));
}
