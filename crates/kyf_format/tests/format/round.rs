//! Écrire puis relire : rien ne change, et les octets sont les mêmes.

use super::*;
use kyf_format::{Access, Route, RouteShape};
use kyf_model::*;

#[test]
fn ce_qui_s_ecrit_se_relit() {
    for seed in 0..3_000 {
        let (document, routes) = random::document(seed);
        let bytes = save(&document, &Kept::default(), &routes);
        let opened = kyf_format::read(&bytes).unwrap_or_else(|error| panic!("graine {seed} : {error}"));
        assert_eq!(opened.document, *document.explicit(), "graine {seed}");
        // Deux zéros sont égaux ; leur signe revient quand même.
        assert_eq!(
            format!("{:?}", opened.document.links()),
            format!("{:?}", document.explicit().links())
        );
        assert_eq!(
            format!("{:?}", opened.document.relations()),
            format!("{:?}", document.explicit().relations())
        );
        assert_eq!(opened.routes, routes, "graine {seed}");
        assert!(opened.kept.is_empty() && opened.recovery.is_none());
        assert_eq!((opened.access.clone(), opened.format), (Access::Write, 1));
        // Deux écritures, puis une relecture : les mêmes octets.
        assert!(
            save(&document, &Kept::default(), &routes) == bytes,
            "graine {seed}"
        );
        assert!(rewrite(&opened) == bytes, "graine {seed}");
    }
}

#[test]
fn la_taille_calculee_n_est_jamais_sous_la_taille_ecrite() {
    for seed in 0..3_000 {
        let (document, routes) = random::document(seed);
        let written = text_of(&save(&document, &Kept::default(), &routes)).len();
        assert!(
            document.size() >= written,
            "graine {seed} : {} < {written}",
            document.size()
        );
    }
}

/// Chaque champ à sa valeur la plus longue, tous à la fois.
#[test]
fn la_taille_calculee_couvre_le_pire_de_chaque_champ() {
    let id = |rank: usize| ObjectId::new(format!("{rank:\"<64}"));
    let hard = |count: usize| "\u{1}".repeat(count);
    let long = -1.234_567_890_123_456_7e-300;
    let vlans = PortVlans {
        mode: PortMode::Hybrid,
        untagged: VlanId::new(4_094),
        tagged: VlanList::parse(&"4093-4094,".repeat(MAX_VLAN_RANGES)),
        voice: VlanId::new(4_094),
    };
    let lines = |count: usize, most: usize| vec![hard(most); count];
    let port_details = noted(PortDetails {
        description: hard(MAX_DETAIL),
        poe: hard(MAX_SHORT_TEXT),
        macs: lines(MAX_PORT_ADDRESSES, MAX_SHORT_TEXT),
        more_addresses: lines(MAX_PORT_ADDRESSES, MAX_SHORT_TEXT),
        parent: Some(id(100)),
    });
    let mut details = DeviceDetails {
        status: Status::Maintenance,
        criticality: Some(Criticality::Important),
        tags: lines(MAX_TAGS, MAX_TAG),
        members: vec![
            Member {
                name: hard(MAX_DETAIL),
                model: hard(MAX_DETAIL),
                serial: hard(MAX_DETAIL),
            };
            MAX_STACK
        ],
        properties: vec![
            Property {
                name: hard(MAX_PROPERTY_NAME),
                value: hard(MAX_DETAIL),
            };
            MAX_PROPERTIES
        ],
        ..DeviceDetails::default()
    };
    for (_, most, text) in details.texts_mut() {
        *text = hard(most);
    }
    let details = noted(details);
    let mut link_details = LinkDetails {
        status: Status::Maintenance,
        length: Some(1.234_567_890_123_456_7e-300),
        ..LinkDetails::default()
    };
    for (_, most, text) in link_details.texts_mut() {
        *text = hard(most);
    }
    let link_details = noted(link_details);
    let vlan_details = noted(VlanDetails {
        usage: hard(MAX_USAGE),
        description: hard(MAX_DETAIL),
        subnets: lines(MAX_SUBNETS, MAX_SHORT_TEXT),
    });
    let ignored = Ignored {
        rule: hard(MAX_RULE),
        objects: vec![
            Cited {
                object: id(0),
                port: Some(id(100)),
            };
            MAX_CITED
        ],
    };
    let port = |rank: usize| Interface {
        kind: PortKind::Console,
        shared: true,
        nature: PortNature::SubInterface,
        role: Some(PortRole::Management),
        disabled: true,
        wired_elsewhere: true,
        speed: Speed::from_mbits(Speed::MAX),
        vlans: Some(vlans.clone()),
        address: Some(hard(MAX_SHORT_TEXT)),
        details: port_details.clone(),
        ..Interface::new(id(rank), hard(MAX_SHORT_TEXT))
    };
    let place = Position { x: long, y: long };
    let presence = |rank: usize| Presence {
        page: id(rank),
        position: place,
    };
    let trace = |rank: usize, points: usize, landing: bool| Trace {
        page: id(rank),
        waypoints: vec![place; points],
        landing: landing.then_some(Landing::Horizontal(long)),
        bend: Some(long),
    };
    let device = |rank: usize| Device {
        size: DeviceSize::Small,
        address: Some(hard(MAX_SHORT_TEXT)),
        page: Some(id(80)),
        elsewhere: (81..90).map(presence).collect(),
        interfaces: (100..120).map(port).collect(),
        locked: true,
        group: Some(id(0)),
        details: details.clone(),
        ..Device::new(id(rank), hard(MAX_KIND), hard(MAX_NAME), place)
    };
    let end = |rank: usize| End {
        device: id(rank),
        interface: Some(id(100)),
    };
    let link = |rank: usize| Link {
        style: Some(LineStyle::Dashed),
        shape: Some(CableShape::Straight),
        bend: Some(long),
        speed: Speed::from_mbits(Speed::MAX),
        shows_ports: Some(false),
        details: link_details.clone(),
        page: Some(id(80)),
        elsewhere: vec![
            trace(81, 0, false),
            trace(82, MAX_WAYPOINTS, true),
            trace(83, 0, true),
        ],
        ..Link::new(id(rank), end(0), end(1), Medium::HighAvailability)
    };
    let mut links: Vec<Link> = (10..40).map(link).collect();
    for link in &mut links[10..20] {
        link.waypoints = vec![place; MAX_WAYPOINTS];
    }
    for link in &mut links[15..30] {
        link.landing = Some(Landing::Horizontal(long));
    }
    let route = Route {
        shape: RouteShape::HorizontalZ,
        start: long,
        end: long,
        middle: long,
        landing: Some(long),
    };
    let mut routes: Routes = links[..10].iter().map(|link| (link.id.clone(), route)).collect();
    for link in &links {
        for page in [1, 4, 5, 6, 7, 8, 9] {
            routes.set(page, link.id.clone(), route);
        }
    }
    let page = |rank: usize| Page {
        id: id(rank),
        name: hard(MAX_PAGE_NAME),
    };
    let pages = (80..90).map(page).collect();
    let aggregate = |rank: usize| Aggregate {
        vlans: Some(vlans.clone()),
        lacp: Some(Lacp::Passive),
        ..Aggregate::new(
            id(rank),
            id(0),
            hard(MAX_SHORT_TEXT),
            (100..164).map(id).collect(),
        )
    };
    let vlan = |rank: usize| Vlan {
        id: id(rank),
        number: VlanId::new(4_094).unwrap(),
        name: hard(MAX_SHORT_TEXT),
        color: Some(Color([255; 3])),
        details: vlan_details.clone(),
    };
    let document = Document::paged(hard(MAX_TITLE), pages, vec![device(0), device(1)], links)
        .unwrap()
        .with_aggregates((50..60).map(aggregate).collect())
        .unwrap()
        .with_vlans((60..70).map(vlan).collect())
        .unwrap()
        .with_cabling(Cabling {
            shape: CableShape::Curved,
            combed: true,
        })
        .with_labels(LabelSettings {
            ports: false,
            vlans: VlanLabels::Hidden,
            addresses: false,
            bundle_speeds: true,
            compact: true,
        });
    let size = Extent {
        width: 1.234_567_890_123_456_7,
        height: 1.234_567_890_123_456_7,
    };
    let color = Some(Color([255; 3]));
    let area = |rank: usize| Area {
        page: Some(id(80)),
        kind: AreaKind::Building,
        shape: AreaShape::Rounded,
        name: hard(MAX_AREA_NAME),
        color,
        locked: true,
        group: Some(id(0)),
        ..Area::new(id(rank), place, size)
    };
    let note = |rank: usize| Note {
        page: Some(id(80)),
        size: Some(size),
        tip: Some(place),
        angle: long,
        color,
        image: Some(ImageName {
            hash: [255; 32],
            kind: ImageKind::Jpeg,
        }),
        group: Some(id(0)),
        ..Note::new(id(rank), NoteKind::Rectangle, hard(200), place)
    };
    let relation = |rank: usize| Relation {
        name: hard(MAX_RELATION_NAME),
        page: Some(id(80)),
        waypoints: vec![place; 20],
        elsewhere: (81..84)
            .map(|page| Course {
                page: id(page),
                waypoints: vec![place; 20],
            })
            .collect(),
        status: Status::Maintenance,
        ..Relation::new(id(rank), RelationKind::HighAvailability, id(0), id(1))
    };
    let document = document
        .with_areas((200..220).map(area).collect())
        .unwrap()
        .with_notes((220..240).map(note).collect())
        .unwrap()
        .with_relations((240..260).map(relation).collect())
        .unwrap()
        .with_description(hard(MAX_LONG_DETAIL))
        .unwrap()
        .with_ignored(vec![ignored; MAX_IGNORED])
        .unwrap()
        .with_view(View::Virtualization);
    let bytes = save(&document, &Kept::default(), &routes);
    let written = text_of(&bytes).len();
    assert!(document.size() >= written, "{} < {written}", document.size());
    // La borne reste proche : le modèle ne refuse pas un document qui tiendrait largement.
    assert!(
        document.size() < written + written / 50,
        "{} pour {written}",
        document.size()
    );
    let opened = kyf_format::read(&bytes).unwrap();
    assert_eq!((opened.document, opened.routes), (document, routes));
}

#[test]
fn une_valeur_par_defaut_ne_s_ecrit_pas() {
    let device = |id: &str| Device::new(ObjectId::new(id), "switch", "SW", Position { x: 10.0, y: -2.5 });
    let link = Link::new(
        ObjectId::new("l"),
        ObjectId::new("a"),
        ObjectId::new("b"),
        Medium::Copper,
    );
    let document = Document::new("Essai", vec![device("a"), device("b")], vec![link]).unwrap();
    let text = text_of(&save(&document, &Kept::default(), &Routes::new()));
    let expected = concat!(
        "{\n\"title\":\"Essai\",\"devices\":[\n",
        "{\"id\":\"a\",\"kind\":\"switch\",\"name\":\"SW\",\"at\":[10,-2.5]},\n",
        "{\"id\":\"b\",\"kind\":\"switch\",\"name\":\"SW\",\"at\":[10,-2.5]}\n",
        "],\"links\":[\n{\"id\":\"l\",\"a\":[\"a\"],\"b\":[\"b\"]}\n]\n}\n"
    );
    assert_eq!(text, expected);
}

#[test]
fn le_fichier_commence_par_son_type_et_ne_dit_ni_date_ni_auteur() {
    let (document, routes) = random::document(1);
    let document = document.with_relations(vec![]).unwrap();
    let bytes = save(&document, &Kept::default(), &routes);
    assert_eq!(&bytes[30..59], b"mimetypeapplication/x-kyftopo");
    let manifest = String::from_utf8(entry(&bytes, "manifest.json")).unwrap();
    let writer = env!("CARGO_PKG_VERSION");
    assert_eq!(
        manifest,
        format!("{{\"format\":1,\"requires\":[],\"writer\":\"{writer}\"}}\n")
    );
    // Chaque entrée porte la première date d'un ZIP.
    let dates = bytes
        .windows(4)
        .enumerate()
        .filter(|(_, four)| four == b"PK\x03\x04");
    for (at, _) in dates {
        assert_eq!(bytes[at + 10..at + 14], [0, 0, 0x21, 0]);
    }
    // Rien de ce poste n'est dans un fichier.
    let text = [manifest, text_of(&bytes)].concat().to_lowercase();
    for name in [
        "USERNAME",
        "COMPUTERNAME",
        "USER",
        "HOSTNAME",
        "USERPROFILE",
        "HOME",
    ] {
        if let Ok(value) = std::env::var(name).map(|value| value.to_lowercase())
            && value.len() > 3
        {
            assert!(!text.contains(&value), "{name}");
        }
    }
}

#[test]
fn une_route_absurde_est_ignoree() {
    let with = |route: &str, more: &str| {
        let text = format!(
            r#"{{"devices":[{{"id":"a","kind":"","at":[0,0]}},{{"id":"b","kind":"","at":[9,9]}}],
                "links":[{{"id":"l","a":["a"],"b":["b"],"route":{route}{more}}}]}}"#
        );
        let opened = open_text(&text).unwrap_or_else(|error| panic!("{route} : {error}"));
        assert_eq!(opened.access, Access::Write);
        assert!(opened.kept.is_empty(), "{route}");
        opened.routes.iter().next().map(|(_, _, route)| *route)
    };
    let good = r#"["verticalZ",0,12,0]"#;
    assert_eq!(with(good, "").unwrap().end, 12.0);
    assert_eq!(
        with(r#"["horizontalL",1,2,3,-40.5]"#, "").unwrap().landing,
        Some(-40.5)
    );
    for wrong in [
        "null",
        "7",
        "{}",
        "[]",
        r#"["spirale",0,12,0]"#,
        r#"["verticalZ",0,12]"#,
        r#"["verticalZ",0,12,0,1,2]"#,
        r#"["verticalZ",0,"12",0]"#,
        r#"["verticalZ",0,1e9,0]"#,
        r#"["verticalZ",0,1e999,0]"#,
        r#"["verticalZ",0,0,0,1e7]"#,
        r#"[["verticalZ"],0,0,0]"#,
    ] {
        assert_eq!(with(wrong, ""), None, "{wrong}");
    }
    // Un câble tracé à la main n'a pas de route à retenir.
    assert_eq!(with(good, r#","points":[[1,2]]"#), None);
    assert_eq!(with(good, r#","landing":{"vertical":4}"#), None);
}
