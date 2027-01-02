use super::*;
use crate::kyfrev;
use crate::to_drawio::tests::random::Random;
use kyf_model::{
    Cabling, Cited, Color, Extent, Ignored, LabelSettings, LinkDetails, Medium, Page, PortDetails, Presence,
    Property, Relation, RelationKind, Speed, VlanDetails, VlanId, VlanList,
};
use serde_json::Value;
use std::sync::Arc;

fn id(text: &str) -> ObjectId {
    ObjectId::new(text)
}

fn at(x: f64, y: f64) -> Position {
    Position { x, y }
}

fn port(own: &str, name: &str) -> Interface {
    Interface::new(id(own), name)
}

fn end(device: &str, port: &str) -> End {
    End {
        device: id(device),
        interface: Some(id(port)),
    }
}

/// Un schéma inventé, sur trois pages, où chaque champ du modèle est rempli au moins une fois. Le cœur est sur les deux premières.
pub(crate) fn agency() -> Document {
    let pages = [("p1", "Rez"), ("p2", "Étage 1"), ("p3", "Légende")];
    let pages = pages.map(|(own, name)| Page {
        id: id(own),
        name: name.to_owned(),
    });
    let trunk = PortVlans {
        mode: PortMode::Trunk,
        untagged: VlanId::new(1),
        tagged: VlanList::parse("10,20-30"),
        voice: None,
    };
    let core = Device {
        page: Some(id("p1")),
        elsewhere: vec![Presence {
            page: id("p2"),
            position: at(260.5, 0.25),
        }],
        size: DeviceSize::Large,
        address: Some("192.0.2.1/24".to_owned()),
        interfaces: vec![
            Interface {
                kind: PortKind::Fiber,
                role: Some(PortRole::Uplink),
                speed: Speed::from_mbits(10_000),
                vlans: Some(trunk.clone()),
                address: Some("198.51.100.1/30".to_owned()),
                details: Some(Arc::new(PortDetails {
                    description: "Vers « RT-1 »".to_owned(),
                    poe: "802.3at".to_owned(),
                    macs: vec!["02:00:00:00:00:01".to_owned()],
                    more_addresses: vec!["2001:db8::1/64".to_owned(), "DHCP / réservé".to_owned()],
                    parent: None,
                })),
                ..port("c1", "Te1/1")
            },
            Interface {
                shared: true,
                disabled: true,
                vlans: Some(PortVlans {
                    mode: PortMode::Access,
                    untagged: VlanId::new(10),
                    tagged: None,
                    voice: VlanId::new(20),
                }),
                ..port("c2", "Gi1/2")
            },
            Interface {
                nature: PortNature::SubInterface,
                kind: PortKind::Virtual,
                details: Some(Arc::new(PortDetails {
                    parent: Some(id("c1")),
                    ..PortDetails::default()
                })),
                ..port("c3", "Te1/1.10")
            },
        ],
        locked: true,
        details: Some(Arc::new(DeviceDetails {
            hostname: "core.exemple".to_owned(),
            role: "Cœur".to_owned(),
            status: Status::Maintenance,
            criticality: Some(Criticality::Critical),
            vendor: "Lyrane".to_owned(),
            model: "R-100".to_owned(),
            serial: "S-0001".to_owned(),
            asset_tag: "I-7".to_owned(),
            site: "Agence".to_owned(),
            room: "Local 2".to_owned(),
            rack: "B1".to_owned(),
            rack_unit: "U12".to_owned(),
            system: "OS 4".to_owned(),
            contact: "Astreinte".to_owned(),
            documentation: "https://docs.example".to_owned(),
            warranty: "2030".to_owned(),
            gateway: "192.0.2.254".to_owned(),
            dns: "192.0.2.53".to_owned(),
            vrf: "VRF-A".to_owned(),
            description: "Une ligne.\nUne autre.".to_owned(),
            notes: "À remplacer.".to_owned(),
            tags: vec!["cœur".to_owned(), "pile".to_owned()],
            members: vec![
                Member {
                    name: "SW-A".to_owned(),
                    model: "R-100".to_owned(),
                    serial: "S-0001".to_owned(),
                },
                Member {
                    name: "SW-B".to_owned(),
                    ..Member::default()
                },
            ],
            properties: vec![Property {
                name: "Étage \"1\"".to_owned(),
                value: "Nord\\Est".to_owned(),
            }],
        })),
        ..Device::new(id("coeur"), "switch-coeur", "SW-Core", at(320.0, 200.0))
    };
    let on = |own: &str, kind: &str, name: &str, page: &str, position: Position| Device {
        page: Some(id(page)),
        interfaces: vec![port("1", "Gi0/1"), port("2", "Gi0/2")],
        ..Device::new(id(own), kind, name, position)
    };
    let devices = vec![
        core,
        on("rt", "routeur", "RT-1", "p1", at(-320.0, 0.5)),
        on("sw", "switch", "SW-Étage", "p2", at(260.0, 200.0)),
        on("ap", "point-acces", "AP-1", "p2", at(0.0, 400.0)),
    ];
    let links = vec![
        Link {
            page: Some(id("p1")),
            style: Some(LineStyle::Dashed),
            shape: Some(CableShape::Angled),
            waypoints: vec![at(10.0, 20.5), at(-30.0, 40.0)],
            landing: Some(Landing::Horizontal(100.5)),
            speed: Speed::from_mbits(1_000),
            shows_ports: Some(false),
            details: Some(Arc::new(LinkDetails {
                name: "L-12".to_owned(),
                category: "Cat 6A".to_owned(),
                technology: "10GBASE-T".to_owned(),
                medium: "Spécial".to_owned(),
                description: "Passe au plafond".to_owned(),
                notes: "Étiqueté\ndes deux bouts".to_owned(),
                status: Status::Planned,
                length: Some(12.5),
            })),
            ..Link::new(id("l1"), end("coeur", "c1"), end("rt", "1"), Medium::Custom)
        },
        Link {
            page: Some(id("p2")),
            shape: Some(CableShape::Curved),
            bend: Some(-12.5),
            shows_ports: Some(true),
            ..Link::new(
                id("l2"),
                end("sw", "1"),
                end("coeur", "c2"),
                Medium::MultiModeFiber,
            )
        },
        // De la première page à la deuxième : un renvoi.
        Link {
            page: Some(id("p1")),
            ..Link::new(id("l3"), end("rt", "2"), end("sw", "2"), Medium::Copper)
        },
        Link {
            page: Some(id("p2")),
            style: Some(LineStyle::Dotted),
            landing: Some(Landing::Vertical(-5.0)),
            ..Link::new(id("l4"), End::from(id("sw")), end("ap", "1"), Medium::Copper)
        },
    ];
    let aggregates = vec![Aggregate {
        vlans: Some(trunk),
        lacp: Some(Lacp::Passive),
        ..Aggregate::new(id("po"), id("coeur"), "Po1", vec![id("c1"), id("c2")])
    }];
    let vlans = vec![
        Vlan {
            color: Some(Color([0xa3, 0x1d, 0x5b])),
            details: Some(Arc::new(VlanDetails {
                usage: "users".to_owned(),
                description: "Les postes".to_owned(),
                subnets: vec!["192.0.2.0/24".to_owned()],
            })),
            ..Vlan::new(id("v10"), VlanId::new(10).unwrap(), "Postes")
        },
        Vlan {
            details: Some(Arc::new(VlanDetails {
                usage: "caméras".to_owned(),
                ..VlanDetails::default()
            })),
            ..Vlan::new(id("v20"), VlanId::new(20).unwrap(), "Voix")
        },
    ];
    let size = Extent {
        width: 301.0,
        height: 120.0,
    };
    let areas = vec![
        Area {
            page: Some(id("p1")),
            kind: AreaKind::Room,
            shape: AreaShape::Rounded,
            name: "Local technique".to_owned(),
            color: Some(Color([1, 2, 3])),
            locked: true,
            ..Area::new(id("z1"), at(10.0, -20.0), size)
        },
        Area {
            page: Some(id("p2")),
            ..Area::new(id("z2"), at(0.0, 0.0), size)
        },
    ];
    let notes = vec![
        Note {
            page: Some(id("p3")),
            size: Some(size),
            angle: 15.25,
            color: Some(Color([4, 5, 6])),
            ..Note::new(
                id("n1"),
                NoteKind::Warning,
                "Ne pas couper.\nMerci.",
                at(1.0, 2.0),
            )
        },
        Note {
            page: Some(id("p1")),
            ..Note::new(id("n2"), NoteKind::Text, "Rue", at(-1.0, 2.0))
        },
    ];
    Document::paged("Agence nord", pages.to_vec(), devices, links)
        .and_then(|document| document.with_aggregates(aggregates))
        .and_then(|document| document.with_vlans(vlans))
        .and_then(|document| document.with_areas(areas))
        .and_then(|document| document.with_notes(notes))
        .and_then(|document| document.with_description("Réseau inventé.\nDeux étages."))
        .unwrap()
        .with_cabling(Cabling {
            shape: CableShape::Angled,
            combed: true,
        })
        .with_labels(LabelSettings {
            ports: false,
            vlans: VlanLabels::All,
            addresses: true,
            bundle_speeds: true,
            compact: false,
        })
}

fn value(document: &Document) -> Value {
    let export = write(document).unwrap();
    assert_eq!(export.left, [], "tout y est");
    serde_json::from_str(&export.text).unwrap()
}

/// Ce que montre une page, sans ce que la relecture page par page laisse : les détails, la voix, les zones et les notes.
fn plain(page: &Document) -> Document {
    let devices = page.devices().iter().cloned().map(|mut device| {
        device.details = None;
        for port in &mut device.interfaces {
            port.details = None;
            if let Some(vlans) = &mut port.vlans {
                vlans.voice = None;
            }
        }
        device
    });
    let links = page.links().iter().cloned().map(|link| Link {
        details: None,
        ..link
    });
    let vlans = page.vlans().iter().cloned().map(|vlan| Vlan {
        details: None,
        ..vlan
    });
    Document::new(page.title(), devices.collect(), links.collect())
        .and_then(|made| made.with_aggregates(page.aggregates().to_vec()))
        .and_then(|made| made.with_vlans(vlans.collect()))
        .unwrap()
        .with_cabling(page.cabling())
        .with_labels(page.labels())
}

/// Écrit, relit toutes les pages, et les compare une par une.
fn check_pages(name: &str, document: &Document) {
    let export = write(document).unwrap();
    let import = kyfrev::read_with(export.text.as_bytes(), |_| true)
        .unwrap_or_else(|error| panic!("{name} : {error}"));
    let document = Arc::new(document.clone());
    // Le schéma entier, moins ce que le format ne porte pas.
    let whole = document.explicit();
    let relations = whole.relations().iter().filter(|own| has_relation(own)).cloned();
    let notes = whole.notes().iter().filter(|note| has_note(note)).cloned();
    let carried = (*whole)
        .clone()
        .with_relations(relations.collect())
        .and_then(|own| own.with_ignored(Vec::new()))
        .and_then(|own| own.with_notes(notes.collect()))
        .unwrap();
    let (own, read) = (carried.explicit(), import.document.explicit());
    assert_eq!(own.devices(), read.devices(), "{name}");
    assert_eq!(own.links(), read.links(), "{name}");
    assert_eq!(own.vlans(), read.vlans(), "{name}");
    assert_eq!(own.aggregates(), read.aggregates(), "{name}");
    assert_eq!(own.areas(), read.areas(), "{name}");
    assert_eq!(own.notes(), read.notes(), "{name}");
    assert_eq!(own.relations(), read.relations(), "{name}");
    assert_eq!(own, read, "{name}");
    let pages = import.split();
    assert_eq!(pages.len(), document.page_count(), "{name}");
    for (rank, page) in pages.iter().enumerate() {
        if document.pages().len() > 1 {
            assert_eq!(page.name, document.pages()[rank].name, "{name}");
        }
        let (own, read) = (plain(&document.on_page(rank)), plain(&page.document));
        assert_eq!(own.devices(), read.devices(), "{name}, page {rank}");
        assert_eq!(own.links(), read.links(), "{name}, page {rank}");
        assert_eq!(own, read, "{name}, page {rank}");
    }
}

#[test]
fn trois_pages_se_relisent_a_l_identique() {
    check_pages("agence", &agency());
}

/// Une relation revient avec son mot, son sens, son nom et son état. Une sorte sans mot connu se compte, comme un tracé qui passerait sur une
/// autre page.
#[test]
fn les_relations_se_relisent() {
    let document = agency();
    let [a, b, c] = [0, 1, 2].map(|rank| document.devices()[rank].id.clone());
    let all = crate::kyfrev::RELATIONS.iter().enumerate();
    let all = all.map(|(rank, (_, kind))| Relation {
        name: format!("Lien {rank}"),
        status: Status::Planned,
        ..Relation::new(id(&format!("r{rank}")), *kind, a.clone(), b.clone())
    });
    let all: Vec<_> = all.collect();
    let with = |own: Vec<Relation>| document.clone().with_relations(own).unwrap();
    check_pages("relations", &with(all.clone()));
    let file = value(&with(all));
    assert_eq!(
        file["relations"][0],
        serde_json::json!({ "id": "r0", "genre": "flux", "de": a.as_str(), "vers": b.as_str(), "nom": "Lien 0",
            "statut": "prevu", "proprietes": {}, "points": [] })
    );

    // Une sauvegarde et une surveillance y deviennent des flux, avec leur nom : cela se compte.
    let near = [RelationKind::Backup, RelationKind::Monitoring].map(|kind| Relation {
        name: "ICMP".to_owned(),
        ..Relation::new(id(&format!("{kind:?}")), kind, a.clone(), b.clone())
    });
    let export = write(&with(near.to_vec())).unwrap();
    assert_eq!(export.left, [(Left::NearRelation, 2)]);
    let file: serde_json::Value = serde_json::from_str(&export.text).unwrap();
    for own in file["relations"].as_array().unwrap() {
        assert_eq!((&own["genre"], &own["nom"]), (&"flux".into(), &"ICMP".into()));
    }

    let hosting = Relation::new(id("h"), RelationKind::Hosting, a.clone(), c.clone());
    let own = Relation::new(id("s"), RelationKind::Vpn, a.clone(), a);
    assert_eq!(
        write(&with(vec![hosting, own])).unwrap().left,
        [(Left::Relation, 2)]
    );
}

/// Deux équipements ensemble sur deux pages : les points de la première s'écrivent, ceux de la seconde passeraient sur la première.
#[test]
fn les_points_d_une_relation_restent_sur_leur_page() {
    let pages = ["p1", "p2"].map(|own| Page {
        id: id(own),
        name: own.to_owned(),
    });
    let twice = |own: &str, x: f64| Device {
        page: Some(id("p1")),
        elsewhere: vec![Presence {
            page: id("p2"),
            position: at(x, 9.0),
        }],
        ..Device::new(id(own), "switch", own, at(x, 0.0))
    };
    let document = Document::paged(
        "A",
        pages.to_vec(),
        vec![twice("a", 0.0), twice("b", 300.0)],
        vec![],
    )
    .unwrap();
    for (page, points, left) in [("p1", 1, vec![]), ("p2", 0, vec![(Left::RelationRoute, 1)])] {
        let own = Relation {
            waypoints: vec![at(1.0, 2.0)],
            page: Some(id(page)),
            ..Relation::new(id("r"), RelationKind::Vpn, id("a"), id("b"))
        };
        let export = write(&document.clone().with_relations(vec![own]).unwrap()).unwrap();
        assert_eq!(export.left, left, "{page}");
        let file: Value = serde_json::from_str(&export.text).unwrap();
        assert_eq!(
            file["relations"][0]["points"].as_array().unwrap().len(),
            points,
            "{page}"
        );
    }
}

#[test]
fn les_exemples_se_relisent_a_l_identique() {
    for (name, document) in crate::to_drawio::tests::samples() {
        check_pages(&name, &document);
    }
}

/// Des schémas tirés au hasard. Un équipement sans nom en reçoit un, et un câble invisible s'en va : les deux se comptent.
#[test]
fn des_schemas_au_hasard_se_relisent() {
    for seed in 0..60 {
        let document = Random::new(seed).document();
        let named = document.devices().iter().cloned().map(|device| Device {
            name: if one_line(&device.name).is_empty() {
                "X".to_owned()
            } else {
                one_line(&device.name)
            },
            ..device
        });
        let links = document
            .links()
            .iter()
            .filter(|link| link.a.device != link.b.device);
        let named = Document::new(
            one_line(document.title()),
            named.collect(),
            links.cloned().collect(),
        )
        .unwrap();
        let named = named
            .with_vlans(document.vlans().to_vec())
            .unwrap()
            .with_labels(document.labels());
        let export = write(&named).unwrap();
        let import = kyfrev::read(export.text.as_bytes()).unwrap();
        assert_eq!(import.document.devices().len(), named.devices().len(), "{seed}");
        assert_eq!(import.document.links().len(), named.links().len(), "{seed}");
        for (own, read) in named.links().iter().zip(import.document.links()) {
            assert_eq!(
                (&own.id, &own.a, &own.b, own.medium),
                (&read.id, &read.a, &read.b, read.medium),
                "{seed}"
            );
            assert_eq!(own.waypoints.len(), read.waypoints.len(), "{seed}");
        }
    }
}

/// Le numéro de format est le plus petit qui suffit, comme dans kyfRev.
#[test]
fn le_format_est_le_plus_petit_qui_suffit() {
    let document = agency();
    assert_eq!(value(&document)["format"], 4);
    let alone = document.devices().iter().cloned().map(|device| Device {
        elsewhere: Vec::new(),
        ..device
    });
    let alone = Document::paged(
        "",
        document.pages().to_vec(),
        alone.collect(),
        document.links().to_vec(),
    )
    .unwrap();
    let three = value(&alone);
    assert_eq!(three["format"], 3);
    assert!(three["liens"][0].get("pageDuTrace").is_none());
    let single = Document::new(
        "",
        vec![Device::new(id("a"), "switch", "A", at(0.0, 0.0))],
        Vec::new(),
    )
    .unwrap();
    let two = value(&single);
    assert_eq!(two["format"], 2);
    assert!(two.get("pages").is_none() && two["equipements"][0].get("page").is_none());
}

/// Ce que la relecture page par page ne rend pas encore : chaque valeur, avec le mot de kyfRev.
#[test]
fn chaque_detail_s_ecrit_avec_le_mot_de_kyfrev() {
    let file = value(&agency());
    let is = |path: &str, expected: Value| assert_eq!(file.pointer(path), Some(&expected), "{path}");
    let text = |text: &str| Value::from(text);
    is("/description", text("Réseau inventé.\nDeux étages."));
    for (key, word) in [
        ("nomHote", "core.exemple"),
        ("role", "Cœur"),
        ("statut", "maintenance"),
        ("criticite", "critique"),
        ("fabricant", "Lyrane"),
        ("reference", "R-100"),
        ("serie", "S-0001"),
        ("inventaire", "I-7"),
        ("site", "Agence"),
        ("salle", "Local 2"),
        ("baie", "B1"),
        ("positionRack", "U12"),
        ("systeme", "OS 4"),
        ("contact", "Astreinte"),
        ("documentation", "https://docs.example"),
        ("garantie", "2030"),
        ("passerelle", "192.0.2.254"),
        ("dns", "192.0.2.53"),
        ("vrf", "VRF-A"),
        ("description", "Une ligne.\nUne autre."),
        ("notes", "À remplacer."),
        ("taille", "grand"),
    ] {
        is(&format!("/equipements/0/{key}"), text(word));
    }
    is("/equipements/0/tags/1", text("pile"));
    is("/equipements/0/proprietes/Étage \"1\"", text("Nord\\Est"));
    is("/equipements/0/membres/1/nom", text("SW-B"));
    is("/equipements/0/membres/1/numero", Value::from(2));
    is("/equipements/1/membres/0/numero", Value::from(1));
    is("/equipements/0/verrou", Value::from(true));
    is("/equipements/0/gestion/adresse", text("192.0.2.1/24"));
    is("/equipements/0/interfaces/0/description", text("Vers « RT-1 »"));
    is("/equipements/0/interfaces/0/poe", text("802.3at"));
    is("/equipements/0/interfaces/0/macs/0", text("02:00:00:00:00:01"));
    is(
        "/equipements/0/interfaces/0/adresses/0/adresse",
        text("198.51.100.1"),
    );
    is("/equipements/0/interfaces/0/adresses/0/prefixe", Value::from(30));
    is("/equipements/0/interfaces/0/adresses/1/prefixe", Value::from(64));
    is(
        "/equipements/0/interfaces/0/adresses/2/adresse",
        text("DHCP / réservé"),
    );
    is("/equipements/0/interfaces/1/vlan/voix", Value::from(20));
    is("/equipements/0/interfaces/2/parent", text("c1"));
    for (key, word) in [
        ("nom", "L-12"),
        ("categorie", "Cat 6A"),
        ("technologie", "10GBASE-T"),
        ("supportPerso", "Spécial"),
        ("description", "Passe au plafond"),
        ("notes", "Étiqueté\ndes deux bouts"),
        ("statut", "prevu"),
        ("pageDuTrace", "p1"),
    ] {
        is(&format!("/liens/0/{key}"), text(word));
    }
    is("/liens/0/longueurM", Value::from(12.5));
    is("/vlans/0/usage", text("utilisateurs"));
    is("/vlans/0/description", text("Les postes"));
    is("/vlans/0/sousReseaux/0", text("192.0.2.0/24"));
    is("/vlans/1/usage", text("caméras"));
    let area = serde_json::json!({ "id": "z1", "page": "p1", "genre": "salle", "nom": "Local technique", "forme": "arrondi",
        "position": { "x": -140.5, "y": -80 }, "largeur": 301, "hauteur": 120, "couleur": "#010203", "verrou": true });
    is("/groupes/0", area);
    let note = serde_json::json!({ "id": "n1", "page": "p3", "forme": "attention", "texte": "Ne pas couper.\nMerci.",
        "position": { "x": 1, "y": 2 }, "largeur": 301, "hauteur": 120, "angle": 15.25, "couleur": "#040506" });
    is("/annotations/0", note);
    is("/annotations/1/forme", text("texte"));
}

/// Un objet qui ne dit pas sa page est sur la première : le fichier l'écrit.
#[test]
fn la_page_d_un_objet_s_ecrit_toujours() {
    let agency = agency();
    let mut devices = agency.devices().to_vec();
    devices[1].page = None;
    let document = Document::paged("A", agency.pages().to_vec(), devices, Vec::new()).unwrap();
    assert_eq!(value(&document)["equipements"][1]["page"], "p1");
}

#[test]
fn ce_qui_n_a_pas_de_place_se_compte() {
    let mut a = Device::new(id("a"), "switch", " ", at(0.0, 0.0));
    a.interfaces = vec![port("1", "Gi1")];
    a.group = Some(id("g1"));
    a.details = Some(Arc::new(DeviceDetails {
        properties: [("Rue", "1"), ("Rue", "2"), ("Vide", "")]
            .map(|(name, value)| Property {
                name: name.to_owned(),
                value: value.to_owned(),
            })
            .to_vec(),
        ..DeviceDetails::default()
    }));
    let b = Device {
        group: Some(id("g1")),
        ..Device::new(id("b"), "switch", "B", at(300.0, 0.0))
    };
    let loops = Link::new(id("l"), id("a"), id("a"), Medium::Copper);
    let relation = Relation {
        id: id("r"),
        kind: RelationKind::Hosting,
        a: id("a"),
        b: id("b"),
        name: String::new(),
        page: None,
        waypoints: Vec::new(),
        elsewhere: Vec::new(),
        status: Status::Active,
    };
    let notes = [
        (NoteKind::Cloud, "WAN"),
        (NoteKind::Arrow, ""),
        (NoteKind::Note, " \n "),
    ];
    let notes = notes.iter().enumerate();
    let notes =
        notes.map(|(rank, (kind, text))| Note::new(id(&format!("n{rank}")), *kind, *text, at(0.0, 0.0)));
    let far = Extent {
        width: 400.0,
        height: 400.0,
    };
    let document = Document::new("A", vec![a, b], vec![loops])
        .and_then(|own| {
            own.with_aggregates(vec![Aggregate::new(id("po"), id("a"), "Po1", vec![id("perdu")])])
        })
        .and_then(|own| own.with_relations(vec![relation]))
        .and_then(|own| own.with_notes(notes.collect()))
        .and_then(|own| {
            own.with_areas(vec![
                Area::new(id("z"), at(MAX_COORDINATE, 0.0), far),
                Area::new(id("y"), at(-MAX_COORDINATE, 0.0), far),
            ])
        })
        .and_then(|own| {
            own.with_ignored(vec![Ignored {
                rule: "boucle".to_owned(),
                objects: vec![Cited {
                    object: id("a"),
                    port: None,
                }],
            }])
        })
        .unwrap();
    let export = write(&document).unwrap();
    assert_eq!(
        export.left,
        [
            (Left::Relation, 1),
            (Left::Grouping, 1),
            (Left::Drawing, 2),
            (Left::EmptyNote, 1),
            (Left::FarArea, 1),
            (Left::LoopCable, 1),
            (Left::EmptyAggregate, 1),
            (Left::Property, 2),
            (Left::Nameless, 1),
            (Left::IgnoredPoint, 1),
        ]
    );
    let read = kyfrev::read(export.text.as_bytes()).unwrap().document;
    assert_eq!((read.devices().len(), read.links().len()), (2, 0));
    assert!(
        !format!("{export:?}").contains("Rue"),
        "un journal ne cite rien du schéma"
    );
}

fn with_ports(count: usize, members: usize) -> Document {
    let mut device = Device::new(id("a"), "switch", "SW-1", at(0.0, 0.0));
    device.interfaces = (0..count).map(|rank| port(&format!("i{rank}"), "Gi")).collect();
    device.details = kyf_model::noted(DeviceDetails {
        members: (0..members)
            .map(|rank| Member {
                name: format!("M{rank}"),
                ..Member::default()
            })
            .collect(),
        ..DeviceDetails::default()
    });
    let small = Device::new(id("b"), "switch", "SW-2", at(300.0, 0.0));
    Document::new("A", vec![small, device], Vec::new()).unwrap()
}

/// Le refus donne les nombres, et rien n'est coupé.
#[test]
fn trop_de_ports_est_refuse_avec_les_nombres() {
    assert!(write(&with_ports(256, 0)).is_ok());
    let error = write(&with_ports(257, 0)).unwrap_err();
    let expected = Refusal::Ports {
        name: "SW-1".to_owned(),
        ports: 257,
        most: 256,
        devices: 1,
    };
    assert_eq!((error.code(), &error), ("XCH-022", &expected));
    assert!(!error.to_string().contains("SW-1"));
    // Une pile a un groupe par membre, au moins.
    assert!(write(&with_ports(512, 2)).is_ok());
    assert!(write(&with_ports(513, 2)).is_err());
}

/// Le modèle tient déjà ces longueurs : le contrôle vaut pour le jour où il en permettrait de plus grandes.
#[test]
fn un_texte_trop_long_est_refuse_avec_les_nombres() {
    let mut lengths = Lengths::default();
    assert_eq!(lengths.line(&"é".repeat(300)).chars().count(), 300);
    assert_eq!(lengths.check(), Ok(()));
    assert_eq!(
        lengths.line(&"é".repeat(301)).chars().count(),
        301,
        "rien n'est coupé"
    );
    lengths.long(&"a".repeat(4_200));
    let error = lengths.check().unwrap_err();
    let expected = Refusal::Texts {
        texts: 2,
        longest: 4_200,
        most: 4_000,
    };
    assert_eq!((error.code(), error), ("XCH-023", expected));
}

#[test]
fn un_fichier_trop_gros_est_refuse_avec_sa_taille() {
    let details = Arc::new(DeviceDetails {
        notes: "a".repeat(MAX_LONG_DETAIL),
        ..DeviceDetails::default()
    });
    let devices = (0..2_500).map(|rank| Device {
        details: Some(Arc::clone(&details)),
        ..Device::new(id(&format!("d{rank}")), "switch", "SW", at(0.0, 0.0))
    });
    let document = Document::new("A", devices.collect(), Vec::new()).unwrap();
    let error = write(&document).unwrap_err();
    assert_eq!(error.code(), "XCH-024");
    let Refusal::TooLarge { bytes } = error else {
        panic!("{error}")
    };
    assert!(bytes > 10_000_000, "{bytes}");
}

/// Ce que le plan écrit se relit, quel que soit le réglage.
#[test]
fn chaque_reglage_du_plan_se_relit() {
    let views = [
        View::Physical,
        View::Logical,
        View::Virtualization,
        View::Storage,
        View::Simple,
    ];
    for view in views {
        for vlans in [VlanLabels::Hidden, VlanLabels::Modes, VlanLabels::All] {
            for bits in 0..16 {
                let has = |bit: u8| bits & bit != 0;
                let labels = LabelSettings {
                    ports: has(1),
                    vlans,
                    addresses: has(2),
                    bundle_speeds: has(4),
                    compact: has(8),
                };
                let document = Document::new(
                    "A",
                    vec![Device::new(id("a"), "switch", "A", at(0.0, 0.0))],
                    Vec::new(),
                );
                let document = document.unwrap().with_labels(labels).with_view(view);
                let export = write(&document).unwrap();
                let read = kyfrev::read(export.text.as_bytes()).unwrap().document;
                assert_eq!(read.labels(), labels, "{view:?}");
            }
        }
    }
}

/// Deux espaces, comme les fichiers de kyfRev, et le même texte d'une fois à l'autre.
#[test]
fn le_fichier_est_stable_et_lisible() {
    let text = write(&agency()).unwrap().text;
    assert!(text.starts_with("{\n  \"format\": 4,\n  \"id\": \"\",\n  \"titre\": \"Agence nord\",\n"));
    assert!(text.contains("\"x\": 320,\n"), "sans « .0 »");
    assert_eq!(text, write(&agency()).unwrap().text);
}
