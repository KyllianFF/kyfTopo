use super::*;
use kyf_model::{
    Color, LabelSettings, Lacp, MAX_VLANS, PortKind, PortMode, PortNature, PortRole, Speed, VlanId,
    VlanLabels,
};

const SIEGE: &[u8] = include_bytes!("../../../../assets/samples/siege.json");

fn id(text: &str) -> ObjectId {
    ObjectId::new(text)
}

fn read_text(json: &str) -> Result<Import, ImportError> {
    read(json.as_bytes())
}

fn code(json: &str) -> &'static str {
    read_text(json).expect_err("le fichier devait être refusé").code()
}

#[test]
fn le_siege_se_lit() {
    let import = read(SIEGE).unwrap();
    let document = &import.document;
    assert_eq!(document.title(), "Réseau du siège");
    assert_eq!(document.devices().len(), 13);
    assert_eq!(document.links().len(), 14);

    let core = document
        .devices()
        .iter()
        .find(|device| device.name == "SW-Core")
        .unwrap();
    assert_eq!(&*core.kind, "switch-coeur");
    assert_eq!(core.position, Position { x: 0.0, y: -60.0 });
    let count = |medium| {
        document
            .links()
            .iter()
            .filter(|link| link.medium == medium)
            .count()
    };
    assert_eq!(count(Medium::Wan), 2);
    assert!(count(Medium::MultiModeFiber) >= 2 && count(Medium::Copper) >= 2);

    assert_eq!(import.report.count(Omission::Annotations), 3);
    assert_eq!(import.report.count(Omission::Relations), 1);
    for nothing in [
        Omission::Ports,
        Omission::Vlans,
        Omission::LabelDetails,
        Omission::ShortenedTexts,
    ] {
        assert_eq!(import.report.count(nothing), 0, "{nothing:?}");
    }

    // Le fichier masque les interfaces ; il les a pourtant.
    assert_eq!(
        document.labels(),
        LabelSettings {
            ports: false,
            ..LabelSettings::default()
        }
    );
    assert_eq!(document.vlans().len(), 5);
    assert!(core.interfaces.iter().all(|port| !port.name.is_empty()));
    assert!(core.interfaces.iter().any(|port| port.speed.is_some()));
}

/// Comme dans kyfRev : seul `true` verrouille.
#[test]
fn le_verrou_se_lit() {
    let import = read_text(
        r#"{ "format": 3, "titre": "Verrous", "equipements": [
            { "id": "a", "type": "switch", "nom": "A", "position": { "x": 0, "y": 0 }, "verrou": true },
            { "id": "b", "type": "switch", "nom": "B", "position": { "x": 100, "y": 0 } },
            { "id": "c", "type": "switch", "nom": "C", "position": { "x": 200, "y": 0 }, "verrou": false },
            { "id": "d", "type": "switch", "nom": "D", "position": { "x": 300, "y": 0 }, "verrou": "oui" }
        ], "liens": [] }"#,
    )
    .unwrap();
    let locked = import.document.devices().iter().map(|device| device.locked);
    assert_eq!(locked.collect::<Vec<_>>(), [true, false, false, false]);
}

#[test]
fn le_format_1_se_convertit() {
    let import = read_text(
        r#"{ "version": 1, "titre": "Ancien",
            "equipements": [
                { "id": "1", "type": "ordinateur", "nom": "PC", "x": 10, "y": 20 },
                { "id": "2", "type": "point-acces", "nom": "Borne", "x": 200, "y": 20 },
                { "id": "3", "type": "television", "x": 400, "y": 20 }
            ],
            "liens": [
                { "de": "1", "vers": "3", "style": "fibre", "portDe": "eth0" },
                { "de": "1", "vers": "2", "style": "sans-fil" },
                { "de": "1", "vers": "9" },
                { "de": "1", "vers": "1" }
            ],
            "zones": [{ "x": 0, "y": 0 }], "notes": [{ "texte": "Bonjour" }] }"#,
    )
    .unwrap();
    let kinds: Vec<&str> = import
        .document
        .devices()
        .iter()
        .map(|device| &*device.kind)
        .collect();
    assert_eq!(kinds, ["pc", "point-acces", "generique"]);
    assert_eq!(
        import.document.devices()[0].position,
        Position { x: 10.0, y: 20.0 }
    );
    assert_eq!(import.document.links().len(), 1);
    assert_eq!(import.document.links()[0].medium, Medium::MultiModeFiber);
    assert_eq!(
        import.report.entries(),
        [
            (Omission::Zones, 1),
            (Omission::Annotations, 1),
            // « television », que ce format n'a pas.
            (Omission::LabelDetails, 1),
            (Omission::BrokenLinks, 1),
            (Omission::LoopLinks, 1),
            (Omission::Relations, 1),
        ]
    );
    // Aux ports du type s'ajoute celui que nomme le câble, ou « port 1 » s'il n'en nomme aucun.
    let link = &import.document.links()[0];
    for (rank, end, name) in [(0, &link.a, "eth0"), (2, &link.b, "port 1")] {
        let device = &import.document.devices()[rank];
        let mut ports = kyf_catalog::find_or_generic(&device.kind).interfaces(|| id("x"));
        ports.push(Interface {
            kind: PortKind::Fiber,
            ..Interface::new(id("x"), name)
        });
        let port = device.interfaces.last().unwrap();
        assert_eq!(end.interface.as_ref(), Some(&port.id));
        let same_id = |port: &Interface| Interface {
            id: id("x"),
            ..port.clone()
        };
        assert_eq!(device.interfaces.iter().map(same_id).collect::<Vec<_>>(), ports);
    }
}

#[test]
fn seule_la_premiere_page_est_reprise() {
    let import = read_text(
        r#"{ "format": 4, "titre": "Trois étages", "pages": [{ "id": "p1" }, { "id": "p2" }],
            "equipements": [
                { "id": "a", "type": "switch", "nom": "A", "page": "p1", "position": { "x": 1, "y": 2 } },
                { "id": "b", "type": "switch", "nom": "B", "page": "p2", "position": { "x": 1, "y": 2 },
                  "ailleurs": [{ "page": "p1", "position": { "x": 300, "y": 2 } }] },
                { "id": "c", "type": "switch", "nom": "C", "page": "p2", "position": { "x": 9, "y": 9 } },
                { "id": "d", "type": "switch", "nom": "D", "page": "inconnue", "position": { "x": 600, "y": 2 } }
            ],
            "liens": [
                { "id": "l1", "a": { "equipement": "a", "interface": "1" }, "b": { "equipement": "b", "interface": "1" }, "support": "cuivre" },
                { "id": "l2", "a": { "equipement": "a", "interface": "2" }, "b": { "equipement": "c", "interface": "1" }, "support": "cuivre" }
            ] }"#,
    )
    .unwrap();
    let names: Vec<&str> = import
        .document
        .devices()
        .iter()
        .map(|device| device.name.as_str())
        .collect();
    assert_eq!(names, ["A", "B", "D"]);
    assert_eq!(import.document.devices()[1].position.x, 300.0);
    assert_eq!(import.document.links().len(), 1);
    assert_eq!(import.report.count(Omission::Pages), 1);
    assert_eq!(import.report.count(Omission::DevicesOnOtherPages), 1);
    assert_eq!(import.report.count(Omission::LinksToOtherPages), 1);
}

#[test]
fn un_cable_vers_son_propre_equipement_est_compte() {
    let import = read_text(
        r#"{ "format": 2, "equipements": [{ "id": "a", "type": "switch", "nom": "A" }],
            "liens": [{ "id": "l", "a": { "equipement": "a" }, "b": { "equipement": "a" } }] }"#,
    )
    .unwrap();
    assert!(import.document.links().is_empty());
    assert_eq!(import.report.count(Omission::LoopLinks), 1);
}

/// Deux équipements et un câble, qui porte ces champs.
fn with_link(fields: &str) -> Import {
    read_text(&format!(
        r#"{{ "format": 2, "equipements": [{{ "id": "a" }}, {{ "id": "b" }}],
            "liens": [{{ "id": "l", "a": {{ "equipement": "a" }}, "b": {{ "equipement": "b" }}, {fields} }}] }}"#
    ))
    .unwrap()
}

#[test]
fn le_trace_d_un_cable_est_repris() {
    let import = read_text(
        r#"{ "format": 2, "cablesCoudes": true, "cablesEnPeigne": true,
            "equipements": [
                { "id": "a", "taille": "petit", "interfaces": [{ "id": "i1" }] },
                { "id": "b", "taille": "grand", "position": { "x": 10.12345649, "y": -2.5 } }, { "id": "c" } ],
            "agregats": [
                { "id": "g", "equipement": "a", "membres": ["i1", "i2", "i1", ""] },
                { "id": "h", "equipement": "z", "membres": ["i1"] }, { "id": "i", "equipement": "a" } ],
            "liens": [
                { "id": "l", "a": { "equipement": "a", "interface": "i1" }, "b": { "equipement": "b" },
                  "support": "dac", "forme": "courbe", "trait": "points", "couleur": "rouge",
                  "points": [{ "x": 1, "y": 2 }, { "x": 3.5 }], "courbure": -12.25 },
                { "id": "m", "a": { "equipement": "a" }, "b": { "equipement": "c" }, "support": "télépathie",
                  "forme": "zigzag", "palier": { "axe": "y", "position": 42.5 } },
                { "id": "n", "a": { "equipement": "a" }, "b": { "equipement": "a" }, "points": [{ "x": 9 }] } ] }"#,
    )
    .unwrap();
    let document = &import.document;
    assert_eq!(
        document.cabling(),
        Cabling {
            shape: CableShape::Angled,
            combed: true
        }
    );
    let sizes: Vec<_> = document.devices().iter().map(|device| device.size).collect();
    assert_eq!(sizes, [DeviceSize::Small, DeviceSize::Large, DeviceSize::Normal]);
    // Au millionième, comme kyfRev.
    assert_eq!(
        document.devices()[1].position,
        Position {
            x: 10.123456,
            y: -2.5
        }
    );
    assert_eq!(document.aggregates().len(), 1);
    // « i2 » n'est pas un port de l'équipement : comme dans kyfRev, il ne donne pas un trait de plus.
    assert_eq!(document.aggregates()[0].members, [ObjectId::new("i1")]);
    let [first, second, third] = document.links() else {
        panic!("trois câbles");
    };
    assert_eq!(first.a.interface, Some(ObjectId::new("i1")));
    assert_eq!(first.b.interface, None);
    assert_eq!(
        (first.medium, first.style),
        (Medium::Dac, Some(LineStyle::Dotted))
    );
    assert_eq!((first.shape, first.bend), (Some(CableShape::Curved), Some(-12.2)));
    assert_eq!(
        first.waypoints,
        [Position { x: 1.0, y: 2.0 }, Position { x: 3.5, y: 0.0 }]
    );
    assert_eq!((second.medium, second.shape), (Medium::Copper, None));
    assert_eq!(second.landing, Some(Landing::Horizontal(42.5)));
    assert_eq!(third.waypoints.len(), 1);
    assert_eq!(import.report.count(Omission::Aggregates), 2);
    assert_eq!(import.report.count(Omission::CableColors), 1);
    assert_eq!(import.report.count(Omission::ShortenedRoutes), 0);
}

#[test]
fn chaque_support_de_kyfrev_est_connu() {
    let names = [
        "cuivre",
        "fibre-monomode",
        "fibre-multimode",
        "dac",
        "aoc",
        "radio",
        "cellulaire",
        "fibre-channel",
        "usb",
        "console",
        "virtuel",
        "operateur",
        "haute-disponibilite",
        "personnalise",
    ];
    let media: HashSet<Medium> = names
        .iter()
        .map(|name| with_link(&format!("\"support\": \"{name}\"")).document.links()[0].medium)
        .collect();
    assert_eq!(media.len(), 14);
}

#[test]
fn un_trace_demesure_est_ramene_dans_les_bornes() {
    let points = vec![r#"{ "x": 1, "y": 1 }"#; 50_000].join(",");
    let import = with_link(&format!("\"points\": [{points}]"));
    assert_eq!(import.document.links()[0].waypoints.len(), 64);
    assert_eq!(import.report.count(Omission::ShortenedRoutes), 1);

    let import = with_link(
        r#""points": [{ "x": -1e300, "y": 3 }], "courbure": 1e300, "palier": { "axe": "x", "position": -1e300 }"#,
    );
    let link = &import.document.links()[0];
    assert_eq!(
        link.waypoints,
        [Position {
            x: -MAX_COORDINATE,
            y: 3.0
        }]
    );
    assert_eq!(
        (link.bend, link.landing),
        (Some(MAX_BEND), Some(Landing::Vertical(-MAX_LANDING)))
    );
    assert_eq!(import.report.count(Omission::ShortenedRoutes), 1);

    // Chaque valeur ramenée à sa borne est comptée, même seule, et une fois par câble.
    for fields in [
        r#""courbure": -2000.5"#,
        r#""palier": { "axe": "y", "position": 1000001 }"#,
        r#""points": [{ "x": 1e6 }, { "y": 1e6 }], "courbure": 9999"#,
    ] {
        assert_eq!(
            with_link(fields).report.count(Omission::ShortenedRoutes),
            1,
            "{fields}"
        );
    }
    for fields in [
        r#""courbure": 2000"#,
        r#""palier": { "axe": "y", "position": -1000000 }"#,
        r#""courbure": 1.23456, "points": [{ "x": 1.00000001 }]"#,
    ] {
        assert_eq!(
            with_link(fields).report.count(Omission::ShortenedRoutes),
            0,
            "{fields}"
        );
    }
}

#[test]
fn une_valeur_de_trace_illisible_est_ignoree_et_comptee() {
    let usual = (Vec::new(), None, None, None);
    for fields in [
        r#""points": [null]"#,
        r#""points": 3"#,
        r#""points": [7, "x", true, [1], [[{}]], { "x": "12" }, { "y": { "z": [1] } }]"#,
        r#""courbure": "12""#,
        r#""courbure": { "a": [1, { "b": 2 }] }"#,
        r#""courbure": [1, 2]"#,
        r#""palier": "x""#,
        r#""palier": { "axe": "z", "position": 1 }"#,
        r#""palier": { "axe": "x", "position": "1" }"#,
        r#""forme": 4"#,
        r#""trait": ["tirets"]"#,
    ] {
        // Un champ de plus derrière : la lecture reprend au bon endroit.
        let import = with_link(&format!(r#"{fields}, "support": "dac""#));
        let link = &import.document.links()[0];
        assert_eq!(link.medium, Medium::Dac, "{fields}");
        assert_eq!(
            (link.waypoints.clone(), link.bend, link.landing, link.shape),
            usual,
            "{fields}"
        );
        assert_eq!(import.report.count(Omission::ShortenedRoutes), 1, "{fields}");
    }
    // Les autres points restent.
    let import =
        with_link(r#""points": [{ "x": 1, "y": 2 }, null, { "x": 3 }], "courbure": null, "palier": null"#);
    let places: Vec<_> = import.document.links()[0]
        .waypoints
        .iter()
        .map(|point| (point.x, point.y))
        .collect();
    assert_eq!(places, [(1.0, 2.0), (3.0, 0.0)]);
    assert_eq!(import.report.count(Omission::ShortenedRoutes), 1);
    assert_eq!(
        with_link(r#""points": null, "courbure": null"#)
            .report
            .count(Omission::ShortenedRoutes),
        0
    );
}

#[test]
fn un_agregat_ne_garde_que_les_ports_de_son_equipement() {
    let read_members = |ports: usize, members: &str| {
        let ports: Vec<String> = (0..ports)
            .map(|rank| format!(r#"{{ "id": "i{rank}" }}"#))
            .collect();
        let import = read_text(&format!(
            r#"{{ "format": 2, "equipements": [{{ "id": "a", "interfaces": [{{}}, null, {}] }},
                    {{ "id": "b", "interfaces": [{{ "id": "ailleurs" }}] }}],
                "agregats": [{{ "id": "g", "equipement": "a", "membres": [{members}] }}] }}"#,
            ports.join(",")
        ))
        .unwrap();
        let members = import
            .document
            .aggregates()
            .first()
            .map_or(0, |one| one.members.len());
        // Une interface sans identifiant, et une illisible.
        assert_eq!(import.report.count(Omission::Ports), 2);
        let count = |omission| import.report.count(omission);
        (
            members,
            count(Omission::Aggregates),
            count(Omission::ShortenedAggregates),
        )
    };
    assert_eq!(
        read_members(3, r#""i0", "i2", "i0", "i9", "ailleurs", """#),
        (2, 0, 0)
    );
    assert_eq!(read_members(3, r#""i9", "ailleurs""#), (0, 1, 0));
    // Au-delà de 64 ports, les premiers restent, et la coupe est comptée.
    let many = |count: usize| {
        (0..count)
            .map(|rank| format!(r#""i{rank}""#))
            .collect::<Vec<_>>()
            .join(",")
    };
    assert_eq!(read_members(70, &many(64)), (64, 0, 0));
    assert_eq!(read_members(70, &many(65)), (64, 0, 1));
}

#[test]
fn les_interfaces_et_leurs_vlan_sont_repris() {
    let import = read_text(
        r##"{ "format": 4, "vue": "logique", "affichage": { "adresses": false, "densite": "epure" },
            "vlans": [{ "id": "v", "numero": 10, "nom": "Utilisateurs", "couleur": "#1F62b0" }, { "numero": 20 }],
            "equipements": [
                { "id": "a", "gestion": { "adresse": "10.0.99.1/24" }, "interfaces": [
                    { "id": "i1", "nom": "G1/0/1", "vitesse": 10000, "vlan": { "mode": "trunk", "natif": 1, "tagues": "20, 30-40" } },
                    { "id": "i2", "vlan": { "mode": "acces", "acces": 10, "tagues": "20" } },
                    { "id": "i3", "vlan": { "mode": "hybride", "acces": 10, "tagues": "20" } }
                ] },
                { "id": "b", "interfaces": [
                    { "id": "i1", "nom": "eth0", "adresses": [{ "adresse": "10.0.20.11", "prefixe": 24 }, { "adresse": "10.0.30.11" }] }
                ] }
            ],
            "agregats": [{ "id": "g", "equipement": "a", "nom": "Po1", "membres": ["i1"], "vlan": { "mode": "trunk", "tagues": "99" } }],
            "liens": [{ "id": "l", "a": { "equipement": "a", "interface": "i1" }, "b": { "equipement": "b", "interface": "i1" },
                "debit": 2500, "libelles": "ports" }] }"##,
    )
    .unwrap();
    assert_eq!(import.report.entries(), []);
    let document = import.document;
    assert_eq!(
        document.labels(),
        LabelSettings {
            ports: false,
            vlans: VlanLabels::All,
            addresses: false,
            bundle_speeds: false,
            compact: true,
        }
    );
    let vlans = document.vlans();
    assert_eq!(
        (vlans[0].number.number(), vlans[0].name.as_str()),
        (10, "Utilisateurs")
    );
    assert_eq!(vlans[0].color, Some(Color([0x1f, 0x62, 0xb0])));
    assert_eq!(vlans[1].color, None);

    let [a, b] = document.devices() else { panic!() };
    assert_eq!(a.shown_address(), Some("10.0.99.1/24"));
    assert_eq!(b.shown_address(), Some("10.0.20.11/24"));
    let vlans = |rank: usize| {
        let vlans = a.interfaces[rank].vlans.as_ref().unwrap();
        let tagged = vlans.tagged.as_ref().map(ToString::to_string);
        (vlans.mode, vlans.untagged.map(VlanId::number), tagged)
    };
    assert_eq!(vlans(0), (PortMode::Trunk, Some(1), Some("20,30-40".to_owned())));
    assert_eq!(vlans(1), (PortMode::Access, Some(10), None));
    assert_eq!(vlans(2), (PortMode::Hybrid, Some(10), Some("20".to_owned())));
    assert_eq!(a.interfaces[0].speed, Speed::from_mbits(10_000));
    assert_eq!(a.interfaces[1].name, "");

    let link = &document.links()[0];
    assert_eq!(
        (link.speed, link.shows_ports),
        (Speed::from_mbits(2_500), Some(true))
    );
    let aggregate = &document.aggregates()[0];
    assert_eq!(aggregate.name, "Po1");
    assert!(aggregate.vlans.is_some());
}

/// Le genre, la nature, le rôle et l'état. Un mot inconnu vaut un mot absent, comme dans kyfRev, mais il est compté.
#[test]
fn ce_qui_se_branche_sur_une_interface_est_repris() {
    let port = |fields: &str| {
        let import = with_ports(&format!(r#"[{{ "id": "i"{fields} }}]"#));
        let device = &import.document.devices()[0];
        (device.interfaces[0].clone(), import.report.entries().len())
    };
    let plain = Interface::new(ObjectId::new("i"), "");
    for fields in [
        "",
        r#", "genre": "cuivre", "nature": "physique", "admin": "actif", "multiConnexion": false"#,
        r#", "genre": "", "nature": " ", "role": "", "admin": """#,
        r#", "genre": null, "nature": null, "role": null, "admin": null, "multiConnexion": null"#,
    ] {
        assert_eq!(port(fields), (plain.clone(), 0), "{fields}");
    }
    let odd = r#", "genre": 3, "nature": {}, "role": [], "admin": true, "multiConnexion": "true""#;
    assert_eq!(port(odd), (plain.clone(), 1));
    for odd in [
        r#", "genre": "Fibre""#,
        r#", "nature": "?""#,
        r#", "role": "roi""#,
        r#", "admin": "off""#,
    ] {
        assert_eq!(port(odd), (plain.clone(), 1), "{odd}");
    }
    for (word, kind) in [
        ("fibre", PortKind::Fiber),
        ("radio", PortKind::Radio),
        ("virtuel", PortKind::Virtual),
        ("console", PortKind::Console),
        ("stockage", PortKind::Storage),
        ("usb", PortKind::Usb),
        ("autre", PortKind::Other),
    ] {
        assert_eq!(port(&format!(r#", "genre": "{word}""#)).0.kind, kind);
    }
    for (word, nature) in [
        ("sous-interface", PortNature::SubInterface),
        ("vlan", PortNature::Vlan),
        ("virtuelle", PortNature::Virtual),
        ("boucle", PortNature::Loopback),
    ] {
        assert_eq!(port(&format!(r#", "nature": "{word}""#)).0.nature, nature);
    }
    for (word, role) in [
        ("acces", PortRole::Access),
        ("uplink", PortRole::Uplink),
        ("gestion", PortRole::Management),
        ("wan", PortRole::Wan),
        ("lan", PortRole::Lan),
        ("stockage", PortRole::Storage),
        ("console", PortRole::Console),
    ] {
        assert_eq!(port(&format!(r#", "role": "{word}""#)).0.role, Some(role));
    }
    let (off, _) = port(r#", "admin": "desactive", "multiConnexion": true"#);
    assert!(off.disabled && off.shared);
}

/// LACP est repris quand le fichier le dit, avec le bout qu'il dit. « statique » est ce que kyfRev écrit d'office : il ne dit rien.
#[test]
fn la_negociation_d_un_agregat_est_reprise() {
    let read = |fields: &str| {
        let import = read_text(&format!(
            r#"{{ "format": 4, "equipements": [{{ "id": "a", "interfaces": [{{ "id": "1" }}] }}],
                "agregats": [{{ "id": "g", "equipement": "a", "membres": ["1"]{fields} }}] }}"#
        ))
        .unwrap();
        let count = |omission| import.report.count(omission);
        let told = [Omission::GuessedNegotiations, Omission::UnsaidNegotiations].map(count);
        let lacp = import.document.aggregates()[0].lacp;
        (lacp, count(Omission::LabelDetails), told)
    };
    // Ce qui est noté actif sans que le fichier le dise, puis ce que kyfRev écrit d'office, se dit.
    let (known, guessed, unsaid) = ([0, 0], [1, 0], [0, 1]);
    let (active, passive) = (Some(Lacp::Active), Some(Lacp::Passive));
    for (fields, wanted) in [
        ("", (None, 0, known)),
        (r#", "mode": "", "lacp": null"#, (None, 0, known)),
        (r#", "mode": "statique""#, (None, 0, unsaid)),
        // Un reste d'un choix d'avant.
        (r#", "mode": "statique", "lacp": "passif""#, (None, 0, unsaid)),
        (r#", "mode": "lacp""#, (active, 0, guessed)),
        (r#", "mode": "lacp", "lacp": """#, (active, 0, guessed)),
        (r#", "mode": "lacp", "lacp": "actif""#, (active, 0, known)),
        (r#", "mode": "lacp", "lacp": "passif""#, (passive, 0, known)),
        (r#", "lacp": "passif""#, (passive, 0, known)),
        // Un mot inconnu se compte, et ne fait rien inventer.
        (r#", "mode": "pagp""#, (None, 1, known)),
        (r#", "mode": "pagp", "lacp": "actif""#, (None, 1, known)),
        (r#", "mode": "lacp", "lacp": "lent""#, (active, 1, guessed)),
        (r#", "mode": 4, "lacp": {}"#, (None, 1, known)),
    ] {
        assert_eq!(read(fields), wanted, "{fields}");
    }
}

/// Deux équipements ; le premier a ces interfaces.
fn with_ports(ports: &str) -> Import {
    read_text(&format!(
        r#"{{ "format": 2, "equipements": [{{ "id": "a", "interfaces": {ports} }}, {{ "id": "b" }}] }}"#
    ))
    .unwrap()
}

#[test]
fn une_valeur_d_etiquette_illisible_manque_et_se_compte() {
    // Chaque interface reste, sans ce qui ne se lit pas ; elle n'est comptée qu'une fois.
    for fields in [
        r#""vitesse": -1"#,
        r#""vitesse": 0"#,
        r#""vitesse": 1e300"#,
        r#""vitesse": "10G""#,
        r#""vitesse": {}, "nom": []"#,
        r#""vlan": 12"#,
        r#""vlan": { "acces": 0 }"#,
        r#""vlan": { "acces": -5 }"#,
        r#""vlan": { "acces": 4095 }"#,
        r#""vlan": { "acces": 65546 }"#,
        r#""vlan": { "acces": 10.5 }"#,
        r#""vlan": { "acces": 1e300 }"#,
        r#""vlan": { "mode": "trunk", "tagues": "10,tout" }"#,
        r#""vlan": { "mode": "trunk", "tagues": "10-99999" }"#,
        r#""vlan": { "mode": "trunk", "tagues": [10, 20] }"#,
        r#""adresses": "10.0.0.1""#,
        r#""adresses": [5]"#,
        r#""adresses": [{ "adresse": 5 }]"#,
        r#""adresses": [{ "adresse": "10.0.0.1", "prefixe": -3 }]"#,
        r#""adresses": [{ "adresse": "10.0.0.1", "prefixe": 1e9 }]"#,
    ] {
        let import = with_ports(&format!(
            r#"[{{ "id": "i", {fields} }}, {{ "id": "j", "nom": "eth1" }}]"#
        ));
        let ports = &import.document.devices()[0].interfaces;
        assert_eq!(ports.len(), 2, "{fields}");
        assert_eq!(ports[1].name, "eth1", "{fields}");
        assert_eq!(ports[0].speed, None, "{fields}");
        let vlans = ports[0].vlans.as_ref();
        assert!(vlans.is_none_or(|vlans| vlans.untagged.is_none() && vlans.tagged.is_none()));
        assert_eq!(import.report.entries(), [(Omission::LabelDetails, 1)], "{fields}");
    }
    // Un préfixe faux n'ôte pas l'adresse.
    let import = with_ports(r#"[{ "id": "i", "adresses": [{ "adresse": "10.0.0.1", "prefixe": 500 }] }]"#);
    assert_eq!(import.document.devices()[0].shown_address(), Some("10.0.0.1"));

    // Ailleurs dans le fichier.
    for (fields, omission) in [
        (r#""affichage": 3"#, Omission::LabelDetails),
        (r#""affichage": { "ports": "oui" }"#, Omission::LabelDetails),
        (r#""affichage": { "densite": [] }"#, Omission::LabelDetails),
        (r#""vue": {}"#, Omission::LabelDetails),
        (r#""vlans": "10""#, Omission::Vlans),
        (r#""vlans": [5]"#, Omission::Vlans),
        (r#""vlans": [{ "numero": 9999 }]"#, Omission::Vlans),
        (r#""vlans": [{ "nom": "Sans numéro" }]"#, Omission::Vlans),
        // Repris, sans sa couleur ou sans son nom.
        (
            r#""vlans": [{ "numero": 5, "couleur": "bleu" }]"#,
            Omission::HalfReadVlans,
        ),
        (r#""vlans": [{ "numero": 5, "nom": 3 }]"#, Omission::HalfReadVlans),
        (
            r#""vlans": [{ "numero": 9999, "couleur": "bleu" }]"#,
            Omission::Vlans,
        ),
    ] {
        let import = read_text(&format!(
            r#"{{ "format": 2, {fields}, "equipements": [{{ "id": "a" }}] }}"#
        ))
        .unwrap();
        assert_eq!(import.report.entries(), [(omission, 1)], "{fields}");
        let taken = usize::from(omission == Omission::HalfReadVlans);
        assert_eq!(import.document.vlans().len(), taken, "{fields}");
    }
    let import = with_link(r#""debit": -10"#);
    assert_eq!(import.document.links()[0].speed, None);
    assert_eq!(import.report.entries(), [(Omission::LabelDetails, 1)]);
}

#[test]
fn ce_que_la_main_a_place_est_compte() {
    let import = with_link(
        r#""nom": "Rocade", "poses": { "vlan": { "place": { "x": 1, "y": 2, "t": 0.5 } }, "port-a": { "angle": 45 } }"#,
    );
    let count = |import: &Import, omission| import.report.count(omission);
    assert_eq!(count(&import, Omission::CableNames), 1);
    assert_eq!(count(&import, Omission::PlacedLabels), 2);
    // Rien de placé : ni un nom vide, ni un demi-tour, ni une place incomplète.
    let import =
        with_link(r#""nom": " ", "poses": { "vlan": { "angle": 180 }, "nom": { "place": { "x": 1 } } }"#);
    assert_eq!(import.report.entries(), []);
    let import = read_text(
        r#"{ "format": 2, "equipements": [{ "id": "a", "pose": { "place": { "x": 4, "y": 60 } } }, { "id": "b", "pose": {} }] }"#,
    )
    .unwrap();
    assert_eq!(import.report.entries(), [(Omission::PlacedNames, 1)]);
}

#[test]
fn les_interfaces_et_les_vlan_ont_leurs_bornes() {
    // En double : la première reste.
    let import = with_ports(r#"[{ "id": "i", "nom": "un" }, { "id": "i", "nom": "deux" }, { "id": "j" }]"#);
    let ports = &import.document.devices()[0].interfaces;
    assert_eq!((ports.len(), ports[0].name.as_str()), (2, "un"));
    assert_eq!(import.report.entries(), [(Omission::Ports, 1)]);

    let many =
        |count: usize, item: &dyn Fn(usize) -> String| (0..count).map(item).collect::<Vec<_>>().join(",");
    let import = with_ports(&format!(
        "[{}]",
        many(5_000, &|rank| format!(r#"{{ "id": "i{rank}" }}"#))
    ));
    assert_eq!(import.document.devices()[0].interfaces.len(), MAX_INTERFACES);
    assert_eq!(
        import.report.entries(),
        [(Omission::Ports, 5_000 - MAX_INTERFACES)]
    );

    let vlans = many(100_000, &|rank| {
        format!(r#"{{ "numero": {}, "nom": "V{rank}" }}"#, rank % 4_094 + 1)
    });
    let import = read_text(&format!(
        r#"{{ "format": 2, "equipements": [{{ "id": "a" }}], "vlans": [{vlans}] }}"#
    ))
    .unwrap();
    assert_eq!(import.document.vlans().len(), MAX_VLANS);
    assert_eq!(import.report.entries(), [(Omission::Vlans, 100_000 - MAX_VLANS)]);
}

#[test]
fn un_vlan_garde_son_identifiant_ou_en_recoit_un_a_lui() {
    let long = "x".repeat(65);
    let import = read_text(&format!(
        r#"{{ "format": 2, "equipements": [{{ "id": "a" }}, {{ "id": "v_1" }}], "vlans": [
            {{ "id": "v_x", "numero": 1 }}, {{ "id": "v_x", "numero": 2 }}, {{ "numero": 3 }}, {{ "id": "a", "numero": 4 }},
            {{ "id": "{long}", "numero": 5 }}, {{ "id": 7, "numero": 6 }}, {{ "id": "v_9", "numero": 7 }}] }}"#
    ))
    .unwrap();
    let ids: Vec<&str> = import
        .document
        .vlans()
        .iter()
        .map(|vlan| vlan.id.as_str())
        .collect();
    assert_eq!(ids, ["v_x", "v_2", "v_3", "v_4", "v_5", "v_6", "v_9"]);
    assert!(import.report.entries().is_empty());
}

#[test]
fn un_texte_d_etiquette_d_un_mo_est_coupe() {
    let long = "é".repeat(500_000);
    let import = read_text(&format!(
        r#"{{ "format": 2, "vlans": [{{ "numero": 1, "nom": "{long}" }}],
            "equipements": [{{ "id": "a", "gestion": {{ "adresse": "{long}" }}, "interfaces": [
                {{ "id": "i", "nom": "{long}", "adresses": [{{ "adresse": "{long}", "prefixe": 24 }}] }}] }}],
            "agregats": [{{ "id": "g", "equipement": "a", "nom": "{long}", "membres": ["i", "{long}"] }}] }}"#
    ))
    .unwrap();
    let document = &import.document;
    let device = &document.devices()[0];
    for text in [
        document.vlans()[0].name.as_str(),
        device.address.as_deref().unwrap(),
        device.interfaces[0].name.as_str(),
        document.aggregates()[0].name.as_str(),
    ] {
        assert_eq!(text.chars().count(), MAX_SHORT_TEXT);
    }
    assert_eq!(import.report.count(Omission::ShortenedTexts), 5);
    // Une liste de VLAN démesurée ne se lit pas : la couper en ferait une autre.
    let list = "10,".repeat(300_000);
    let import = with_ports(&format!(
        r#"[{{ "id": "i", "vlan": {{ "mode": "trunk", "tagues": "{list}20" }} }}]"#
    ));
    assert_eq!(
        import.document.devices()[0].interfaces[0]
            .vlans
            .as_ref()
            .unwrap()
            .tagged,
        None
    );
    assert_eq!(import.report.entries(), [(Omission::LabelDetails, 1)]);
}

#[test]
fn les_points_de_passage_ont_un_total() {
    let points = vec![r#"{ "x": 1 }"#; 64].join(",");
    let links: Vec<String> = (0..MAX_ALL_WAYPOINTS / 64 + 10)
        .map(|rank| {
            format!(
                r#"{{ "id": "l{rank}", "a": {{ "equipement": "a" }}, "b": {{ "equipement": "b" }}, "points": [{points}] }}"#
            )
        })
        .collect();
    let import = read_text(&format!(
        r#"{{ "format": 2, "equipements": [{{ "id": "a" }}, {{ "id": "b" }}], "liens": [{}] }}"#,
        links.join(",")
    ))
    .unwrap();
    // Tous les câbles restent ; les derniers ont la route que le plan leur trouve, et sont comptés.
    let lengths: Vec<usize> = import
        .document
        .links()
        .iter()
        .map(|link| link.waypoints.len())
        .collect();
    assert_eq!(lengths.len(), links.len());
    assert_eq!(lengths.iter().sum::<usize>(), MAX_ALL_WAYPOINTS / 64 * 64);
    assert_eq!(lengths.iter().filter(|length| **length == 0).count(), 10);
    assert_eq!(import.report.count(Omission::ShortenedRoutes), 10);
}

#[test]
fn trop_d_agregats_sont_refuses() {
    let many = vec!["{}"; MAX_OBJECTS + 1].join(",");
    assert_eq!(
        code(&format!("{{ \"format\": 2, \"agregats\": [{many}] }}")),
        "XCH-005"
    );
}

#[test]
fn le_trace_repris_est_celui_de_la_premiere_page() {
    let trace_on = |page: &str, other: &str| {
        let import = read_text(&format!(
            r#"{{ "format": 4, "pages": [{{ "id": "p1" }}, {{ "id": "p2" }}],
                "equipements": [
                    {{ "id": "a", "page": "p1", "ailleurs": [{{ "page": "p2" }}] }},
                    {{ "id": "b", "page": "{other}", "ailleurs": [{{ "page": "p1" }}] }} ],
                "liens": [{{ "id": "l", "a": {{ "equipement": "a" }}, "b": {{ "equipement": "b" }},
                    "points": [{{ "x": 1 }}], "pageDuTrace": "{page}",
                    "ailleurs": [{{ "page": "p1", "points": [{{ "x": 7 }}], "courbure": 5 }}] }}] }}"#
        ))
        .unwrap();
        let link = &import.document.links()[0];
        (link.waypoints[0].x, link.bend)
    };
    assert_eq!(trace_on("p1", "p2"), (1.0, None));
    assert_eq!(trace_on("p2", "p2"), (7.0, Some(5.0)));
    // Une seule page en commun, ou une page inconnue : le tracé du câble est le bon.
    assert_eq!(trace_on("p2", "p1"), (1.0, None));
    assert_eq!(trace_on("p9", "p2"), (1.0, None));
}

#[test]
fn le_coude_du_format_1_devient_un_point_de_passage() {
    let import = read_text(
        r#"{ "version": 1,
            "equipements": [{ "id": "1", "x": 0.4, "y": 0 }, { "id": "2", "x": 101, "y": -0.5 }],
            "liens": [
                { "de": "1", "vers": "2", "forme": "coude", "coude": { "x": 10.2, "y": 20 } },
                { "de": "1", "vers": "2", "forme": "ligne", "coude": { "x": 10, "y": 20 } } ] }"#,
    )
    .unwrap();
    // Les demis vont vers le haut : 50,5 donne 61, et −0,5 donne 0.
    assert_eq!(
        import.document.devices()[1].position,
        Position { x: 101.0, y: 0.0 }
    );
    assert_eq!(
        import.document.links()[0].waypoints,
        [Position { x: 61.0, y: 20.0 }]
    );
    assert!(import.document.links()[1].waypoints.is_empty());
}

#[test]
fn ce_qui_n_est_pas_un_schema_est_refuse() {
    assert_eq!(code(""), "XCH-002");
    assert_eq!(code("[]"), "XCH-003");
    assert_eq!(code("{ \"format\": 2, "), "XCH-002");
    assert_eq!(code("{ \"format\": 2, \"equipements\": 3 }"), "XCH-002");
    assert_eq!(code("{}"), "XCH-003");
    assert_eq!(code("{ \"format\": 1 }"), "XCH-003");
    assert_eq!(code("{ \"format\": 5 }"), "XCH-004");
    // Du JSON d'ailleurs, même avec un mot d'un schéma.
    for json in [
        r#"{ "name": "x", "version": "1.0.0" }"#,
        r#"{ "name": "x", "version": 1 }"#,
        r#"{ "format": "A4" }"#,
        r#"{ "format": 3, "pages": 3 }"#,
        r#"{ "format": "A4", "equipements": [] }"#,
        r#"{ "version": 2, "equipements": 3 }"#,
        r#"{ "pages": 3 }"#,
        "[1, 2]",
        "42",
    ] {
        assert_eq!(code(json), "XCH-003", "{json}");
    }
    // Un vrai schéma dont une valeur est abîmée, et un format à venir dont la forme a changé.
    assert_eq!(
        code(r#"{ "format": 4, "equipements": [], "pages": 3 }"#),
        "XCH-002"
    );
    assert_eq!(code(r#"{ "version": 1, "equipements": 3 }"#), "XCH-002");
    assert_eq!(code(r#"{ "format": 5, "equipements": {} }"#), "XCH-004");
    assert_eq!(read(&[0xff, 0xfe, 0x00]).unwrap_err().code(), "XCH-002");
    assert!(read_text("\u{feff}{ \"format\": 2 }").is_ok());
}

#[test]
fn une_erreur_ne_cite_jamais_le_fichier() {
    for (text, sort) in [
        (r#"{ "format": 2, "equipements": "Secret42" }"#, "Data"),
        (
            r#"{ "format": 2, "equipements": [{ "id": "a", "position": "Secret42" }] }"#,
            "Data",
        ),
        (r#"{ "format": 2, "format": 2, "Secret42" }"#, "Data"),
        (r#"{ "format": 2, Secret42 }"#, "Syntax"),
        (r#"{ "format": 2, "titre": "Secret42"#, "Eof"),
    ] {
        let error = read(text.as_bytes()).unwrap_err();
        let said = format!("{error} {error:?}");
        assert!(!said.contains("Secret42"), "{said}");
        let ImportError::Unreadable {
            line: 1,
            column,
            detail,
        } = error
        else {
            panic!("{text} : {error:?}");
        };
        assert!(column > 0 && detail == sort, "{text} : {column}, {detail}");
    }
}

/// Le contenu incohérent, lui aussi, se dit sans citer l'identifiant d'un objet.
#[test]
fn un_identifiant_du_fichier_ne_se_dit_pas() {
    let twice = r#"{ "format": 2, "equipements": [{ "id": "Secret42" }, { "id": "Secret42" }] }"#;
    let error = read(twice.as_bytes()).unwrap_err();
    let said = format!("{error} {error:?} {error:#?}");
    assert!(said.contains("MDL-001") && !said.contains("Secret42"), "{said}");
}

#[test]
fn un_schema_incoherent_est_refuse() {
    let twice = r#"{ "format": 2, "equipements": [{ "id": "a" }, { "id": "a" }] }"#;
    assert_eq!(code(twice), "MDL-001");
    assert_eq!(code(r#"{ "format": 2, "equipements": [{}] }"#), "XCH-006");
    let long = format!(
        r#"{{ "format": 2, "equipements": [{{ "id": "{}" }}] }}"#,
        "a".repeat(65)
    );
    assert_eq!(code(&long), "XCH-006");
}

/// Comme au format 1, un câble sans ses deux équipements est laissé, et le reste du schéma se lit.
#[test]
fn un_cable_vers_un_absent_est_laisse() {
    for end in [
        "",
        r#", "b": null"#,
        r#", "b": {}"#,
        r#", "b": { "equipement": "z", "interface": "1" }"#,
        r#", "b": { "equipement": "" }"#,
    ] {
        let import = read_text(&format!(
            r#"{{ "format": 2, "equipements": [{{ "id": "a", "interfaces": [{{ "id": "1" }}] }}, {{ "id": "b" }}],
                "liens": [{{ "id": "l", "a": {{ "equipement": "a", "interface": "1" }}{end} }},
                    {{ "id": "m", "a": {{ "equipement": "a" }}, "b": {{ "equipement": "b" }} }}] }}"#
        ))
        .unwrap();
        assert_eq!(import.document.links().len(), 1, "{end}");
        assert_eq!(import.report.entries(), [(Omission::BrokenLinks, 1)], "{end}");
        assert!(!import.document.devices()[0].interfaces[0].wired_elsewhere);
    }
}

/// Rien ne cite un câble ni un agrégat : sans identifiant, il est laissé, et le reste du schéma se lit.
#[test]
fn un_cable_ou_un_agregat_sans_identifiant_est_laisse() {
    let long = format!(r#""id": "{}","#, "a".repeat(65));
    for id in ["", r#""id": null,"#, r#""id": "","#, &long] {
        let import = read_text(&format!(
            r#"{{ "format": 2, "equipements": [{{ "id": "a", "interfaces": [{{ "id": "1" }}, {{ "id": "2" }}] }}, {{ "id": "b" }}],
                "liens": [{{ {id} "a": {{ "equipement": "a", "interface": "1" }}, "b": {{ "equipement": "b" }} }}, {{ {id} "nom": "sans bout" }},
                    {{ "id": "m", "a": {{ "equipement": "a" }}, "b": {{ "equipement": "b" }} }}],
                "agregats": [{{ {id} "equipement": "a", "membres": ["1"] }}, {{ "id": "g", "equipement": "a", "membres": ["2"] }}] }}"#
        ))
        .unwrap();
        assert_eq!(import.document.links().len(), 1, "{id}");
        assert_eq!(import.document.aggregates().len(), 1, "{id}");
        assert_eq!(import.report.entries(), [(Omission::Nameless, 3)], "{id}");
    }
}

/// Un mot que kyfRev n'écrit pas : le plan prend ce qu'il prend d'habitude, et le dit.
#[test]
fn un_mot_inconnu_se_dit() {
    for (fields, omission) in [
        (r#""support": "laser""#, Omission::UnknownMedia),
        (r#""trait": "ondule""#, Omission::LabelDetails),
        (r#""forme": "spirale""#, Omission::LabelDetails),
        (r#""libelles": "partout""#, Omission::LabelDetails),
    ] {
        let import = with_link(fields);
        let link = &import.document.links()[0];
        assert_eq!(
            (link.medium, link.style, link.shape),
            (Medium::Copper, None, None)
        );
        assert_eq!(import.report.entries(), [(omission, 1)], "{fields}");
    }
    for usual in [
        r#""support": "cuivre", "trait": "plein""#,
        r#""support": "", "trait": "", "forme": "", "libelles": """#,
        r#""couleur": """#,
        r#""couleur": null"#,
    ] {
        assert_eq!(with_link(usual).report.entries(), [], "{usual}");
    }
    for fields in [
        r#""affichage": { "densite": "dense" }, "equipements": []"#,
        r#""vue": "orbitale", "equipements": []"#,
        r#""equipements": [{ "id": "a", "taille": "géant" }]"#,
        r#""equipements": [{ "id": "a", "interfaces": [{ "id": "1", "vlan": { "mode": "access" } }] }]"#,
    ] {
        let import = read_text(&format!(r#"{{ "format": 2, {fields} }}"#)).unwrap();
        assert_eq!(import.report.entries(), [(Omission::LabelDetails, 1)], "{fields}");
    }
    let import = read_text(
        r#"{ "version": 1, "equipements": [{ "id": "a" }, { "id": "b" }], "liens": [{ "de": "a", "vers": "b", "style": "laser" }] }"#,
    );
    assert_eq!(import.unwrap().report.entries(), [(Omission::UnknownMedia, 1)]);
}

#[test]
fn un_fichier_trop_gros_est_refuse_sans_etre_lu() {
    assert_eq!(read(&vec![b' '; MAX_BYTES + 1]).unwrap_err().code(), "XCH-001");
}

#[test]
fn trop_d_objets_sont_refuses() {
    let devices = vec!["{}"; MAX_OBJECTS + 1].join(",");
    assert_eq!(
        code(&format!("{{ \"format\": 2, \"equipements\": [{devices}] }}")),
        "XCH-005"
    );
    // Ce qui n'est que compté n'a pas de limite, et ne prend pas de mémoire.
    let vlans = vec!["{}"; 200_000].join(",");
    let import = read_text(&format!("{{ \"format\": 2, \"vlans\": [{vlans}] }}")).unwrap();
    assert_eq!(import.report.count(Omission::Vlans), 200_000);
}

#[test]
fn une_imbrication_sans_fin_ne_fait_pas_deborder_la_pile() {
    let depth = 5_000_000;
    let nested = format!("{}{}", "[".repeat(depth), "]".repeat(depth));
    // Là où une valeur est attendue, puis dans un champ inconnu, une liste comptée et une fin manquante.
    assert_eq!(code(&nested), "XCH-003");
    for field in ["inconnu", "vlans"] {
        let _ = read_text(&format!("{{ \"format\": 2, \"{field}\": {nested} }}"));
        assert_eq!(
            code(&format!("{{ \"format\": 2, \"{field}\": {}", "[".repeat(depth))),
            "XCH-002"
        );
    }
    let objects = "{\"a\":".repeat(1_000_000);
    assert_eq!(code(&format!("{{ \"equipements\": [{objects}")), "XCH-002");
}

#[test]
fn les_positions_restent_dans_le_plan() {
    let import = read_text(
        r#"{ "format": 2, "equipements": [
            { "id": "a", "position": { "x": 1e300, "y": -5 } },
            { "id": "b", "position": null },
            { "id": "c" } ] }"#,
    );
    // `null` n'est pas une position : le fichier est abîmé.
    assert_eq!(import.unwrap_err().code(), "XCH-002");
    let import = read_text(
        r#"{ "format": 2, "equipements": [
            { "id": "a", "position": { "x": 1e300, "y": -5 } }, { "id": "b" } ] }"#,
    )
    .unwrap();
    let positions: Vec<_> = import
        .document
        .devices()
        .iter()
        .map(|device| device.position)
        .collect();
    assert_eq!(
        positions,
        [
            Position {
                x: MAX_COORDINATE,
                y: -5.0
            },
            Position::default()
        ]
    );
    assert_eq!(import.report.count(Omission::ClampedPositions), 1);
    for number in ["1e999", "-1e999", "NaN", "\"3\""] {
        let json = format!(
            r#"{{ "format": 2, "equipements": [{{ "id": "a", "position": {{ "x": {number} }} }}] }}"#
        );
        assert_eq!(code(&json), "XCH-002", "{number}");
    }
}

#[test]
fn un_texte_trop_long_est_coupe_et_compte() {
    let name = "é".repeat(5_000);
    let import = read_text(&format!(
        "{{ \"format\": 2, \"titre\": \"{name}\", \"equipements\": [\
         {{ \"id\": \"a\", \"nom\": \"{name}\" }}, {{ \"id\": \"b\", \"nom\": \" Deux\\nlignes \", \"type\": \"\" }}] }}"
    ))
    .unwrap();
    let devices = import.document.devices();
    assert_eq!(devices[0].name.chars().count(), MAX_NAME);
    assert_eq!(import.document.title().chars().count(), MAX_TITLE);
    assert_eq!(devices[1].name, "Deux lignes");
    assert_eq!(&*devices[1].kind, "generique");
    assert_eq!(import.report.count(Omission::ShortenedTexts), 2);
}

#[test]
fn le_message_d_erreur_ne_recopie_pas_le_fichier() {
    let error = read_text(&format!(
        "{{ \"format\": 2, \"equipements\": \"{}\" }}",
        "x".repeat(1_000_000)
    ))
    .unwrap_err();
    assert!(error.to_string().len() < 500);
}

/// Des milliers de fichiers abîmés au hasard : tous sont lus ou refusés, aucun ne fait paniquer.
#[test]
fn un_fichier_abime_ne_fait_jamais_paniquer() {
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut random = |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % below as u64) as usize
    };
    let source = br##"{"format":2,"titre":"T","pages":[{"id":"p"},{"id":"q"}],"equipements":[{"id":"a","type":"pc","nom":"A","page":"p","position":{"x":1,"y":2},"interfaces":[{},{"id":"i","nom":"e1","vitesse":1000,"vlan":{"mode":"trunk","natif":1,"tagues":"2,3-4"},"adresses":[{"adresse":"10.0.0.1","prefixe":24}]}],"gestion":{"adresse":"10.0.0.2"},"ailleurs":[{"page":"q","position":{"x":1}}]},{"id":"b"}],"liens":[{"id":"l","a":{"equipement":"a"},"b":{"equipement":"b"},"support":"cuivre","points":[{"x":1,"y":2}],"palier":{"axe":"x","position":3},"courbure":4,"pageDuTrace":"q","ailleurs":[{"page":"p","points":[{"x":1}]}]}],"agregats":[{"id":"g","equipement":"a","membres":["i"]}],"vlans":[{},{"numero":2,"nom":"V","couleur":"#102030"}],"affichage":{"ports":true,"densite":"epure"},"vue":"logique"}"##;
    let pieces: [&[u8]; 10] = [
        b"null", b"[", b"]", b"{", b"}", b"\"", b"-1e308", b",", b"\\u0000", b"\xff",
    ];
    for _ in 0..20_000 {
        let mut bytes = source.to_vec();
        for _ in 0..=random(3) {
            let at = random(bytes.len());
            match random(3) {
                0 => bytes.truncate(at.max(1)),
                1 => bytes[at] = random(256) as u8,
                _ => {
                    let end = (at + random(6)).min(bytes.len());
                    bytes.splice(at..end, pieces[random(pieces.len())].iter().copied());
                }
            }
        }
        let _ = read(&bytes);
    }
}

/// Un signe de sens d'écriture ferait lire un nom à l'envers ; un signe invisible, deux noms pour un seul.
#[test]
fn aucun_texte_ne_garde_de_signe_invisible_ni_d_espace_en_double() {
    let blank = [
        '\u{200b}', '\u{feff}', '\u{61c}', '\u{2028}', '\u{2029}', '\u{a0}', '\t', '\u{7}', ' ',
    ];
    let hidden = ('\u{200c}'..='\u{200f}')
        .chain('\u{202a}'..='\u{202e}')
        .chain('\u{2060}'..='\u{2069}');
    let blank = blank.into_iter().map(|sign| (sign, "Le nom du plan"));
    for (sign, expected) in blank.chain(hidden.map(|sign| (sign, "Lenomdu plan"))) {
        let escaped = format!("\\u{:04x}", u32::from(sign));
        // Seul, doublé, au bord, et mêlé à un espace.
        let text = format!("{escaped}Le{escaped}nom{escaped}{escaped}du {escaped} plan{escaped} ");
        let import = read_text(&format!(
            r#"{{ "format": 2, "titre": "{text}", "vlans": [{{ "numero": 1, "nom": "{text}" }}],
                "equipements": [{{ "id": "a", "nom": "{text}", "gestion": {{ "adresse": "{text}" }},
                    "interfaces": [{{ "id": "i", "nom": "{text}", "adresses": [{{ "adresse": "{text}" }}] }}] }}],
                "agregats": [{{ "id": "g", "equipement": "a", "nom": "{text}", "membres": ["i"] }}] }}"#
        ))
        .unwrap();
        let document = &import.document;
        let device = &document.devices()[0];
        for text in [
            document.title(),
            &document.vlans()[0].name,
            &device.name,
            device.address.as_deref().unwrap(),
            &device.interfaces[0].name,
            device.interfaces[0].address.as_deref().unwrap(),
            &document.aggregates()[0].name,
        ] {
            assert_eq!(text, expected, "{escaped}");
        }
        assert_eq!(import.report.entries(), []);
    }
    let import = read_text(
        r#"{ "version": 1, "equipements": [{ "id": "a", "nom": "A\u202e  1" }, { "id": "b" }],
            "liens": [{ "de": "a", "vers": "b", "portDe": "G1 \u200b 0" }] }"#,
    )
    .unwrap();
    let device = &import.document.devices()[0];
    let port = device.interfaces.last().unwrap();
    assert_eq!((device.name.as_str(), port.name.as_str()), ("A 1", "G1 0"));
}

#[test]
fn une_adresse_qui_a_deja_son_masque_n_en_prend_pas_un_second() {
    for (address, prefix, expected) in [
        ("10.0.0.1/24", "24", "10.0.0.1/24"),
        ("10.0.0.1/24", "16", "10.0.0.1/24"),
        ("10.0.0.1", "24", "10.0.0.1/24"),
        ("2001:db8::1/64", "64", "2001:db8::1/64"),
    ] {
        let import = with_ports(&format!(
            r#"[{{ "id": "i", "adresses": [{{ "adresse": "{address}", "prefixe": {prefix} }}] }}]"#
        ));
        assert_eq!(import.document.devices()[0].shown_address(), Some(expected));
        assert_eq!(import.report.entries(), []);
    }
}

#[test]
fn une_interface_de_cable_perdue_se_compte() {
    let read = |a: &str, b: &str| {
        read_text(&format!(
            r#"{{ "format": 2, "equipements": [{{ "id": "a", "interfaces": [{{ "id": "i" }}] }}, {{ "id": "b" }}],
                "liens": [{{ "id": "l", "a": {{ "equipement": "a"{a} }}, "b": {{ "equipement": "b"{b} }} }}] }}"#
        ))
        .unwrap()
    };
    let long = format!(r#", "interface": "{}""#, "x".repeat(65));
    // Rien à dire, ou une interface qui existe.
    for (a, b) in [("", ""), (r#", "interface": "i""#, r#", "interface": """#)] {
        assert_eq!(read(a, b).report.entries(), [], "{a} {b}");
    }
    // Celle d'un autre, une disparue, un identifiant trop long : le câble reste, compté une fois.
    for (a, b) in [
        ("", r#", "interface": "i""#),
        (r#", "interface": "partie""#, r#", "interface": "partie""#),
        (long.as_str(), ""),
    ] {
        let import = read(a, b);
        assert_eq!(import.document.links().len(), 1);
        assert_eq!(import.report.entries(), [(Omission::LabelDetails, 1)], "{a} {b}");
    }
}

/// Le câble écarté tient toujours son port : le montrer libre en ferait brancher deux.
#[test]
fn un_port_cable_vers_une_autre_page_est_note() {
    let import = read_text(
        r#"{ "format": 4, "pages": [{ "id": "p1" }, { "id": "p2" }],
            "equipements": [
                { "id": "a", "page": "p1", "interfaces": [{ "id": "1" }, { "id": "2" }, { "id": "3" }] },
                { "id": "b", "page": "p1", "interfaces": [{ "id": "1" }, { "id": "2" }] },
                { "id": "c", "page": "p2", "interfaces": [{ "id": "1" }, { "id": "2" }, { "id": "3" }] }
            ],
            "liens": [
                { "id": "l1", "a": { "equipement": "a", "interface": "2" }, "b": { "equipement": "c", "interface": "1" } },
                { "id": "l2", "a": { "equipement": "c", "interface": "2" }, "b": { "equipement": "b", "interface": "1" } },
                { "id": "l3", "a": { "equipement": "a", "interface": "perdue" }, "b": { "equipement": "c", "interface": "3" } },
                { "id": "l4", "a": { "equipement": "a", "interface": "1" }, "b": { "equipement": "b", "interface": "2" } }
            ] }"#,
    )
    .unwrap();
    let wired = |rank: usize| {
        let ports = &import.document.devices()[rank].interfaces;
        ports.iter().map(|port| port.wired_elsewhere).collect::<Vec<_>>()
    };
    assert_eq!(
        (wired(0), wired(1)),
        (vec![false, true, false], vec![true, false])
    );
    assert_eq!(import.report.count(Omission::LinksToOtherPages), 3);
}

/// Comme `boutDeLien` de kyfRev.
#[test]
fn un_cable_du_format_1_prend_un_port_de_son_equipement() {
    let import = read_text(
        r#"{ "version": 1,
            "equipements": [
                { "id": "n", "type": "internet" }, { "id": "a", "type": "routeur" }, { "id": "b", "type": "routeur" }
            ],
            "liens": [
                { "de": "n", "vers": "a", "portDe": "Internet", "portVers": "WAN1" },
                { "de": "n", "vers": "b", "portDe": "Internet", "portVers": " LAN2 " },
                { "de": "a", "vers": "b", "style": "vpn" },
                { "de": "a", "vers": "b", "portDe": "WAN1" },
                { "de": "a", "vers": "b", "style": "fibre" },
                { "de": "n", "vers": "b" }
            ] }"#,
    )
    .unwrap();
    let document = &import.document;
    let names = document.links().iter().map(|link| {
        [&link.a, &link.b].map(|end| {
            let device = document.device(&end.device).unwrap();
            let mut ports = device.interfaces.iter();
            let port = ports.find(|port| Some(&port.id) == end.interface.as_ref());
            port.unwrap().name.as_str()
        })
    });
    assert_eq!(
        names.collect::<Vec<_>>(),
        [
            // Un port partagé sert deux fois.
            ["Internet", "WAN1"],
            ["Internet", "LAN2"],
            // Pris : un second du même nom. Sans nom : le premier libre du bon genre, ou « port » et le rang du câble.
            ["WAN1", "WAN1"],
            ["port 5", "port 5"],
            ["port 6", "LAN1"],
        ]
    );
    let counts = document.devices().iter().map(|device| device.interfaces.len());
    assert_eq!(counts.collect::<Vec<_>>(), [2, 7, 6]);
    // Un port ajouté à Internet y est partagé aussi.
    assert!(document.devices()[0].interfaces.iter().all(|port| port.shared));
    let mut ids: Vec<_> = document.devices()[1]
        .interfaces
        .iter()
        .map(|port| &port.id)
        .collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 7);
}

#[test]
fn les_ports_du_format_1_ont_un_total() {
    let switches: Vec<String> = (0..MAX_OBJECTS)
        .map(|rank| format!(r#"{{ "id": "s{rank}", "type": "switch" }}"#))
        .collect();
    let import = read_text(&format!(
        r#"{{ "version": 1, "equipements": [{}], "liens": [{{ "de": "s0", "vers": "s1", "portDe": "x" }}] }}"#,
        switches.join(",")
    ))
    .unwrap();
    let ports = import
        .document
        .devices()
        .iter()
        .map(|device| device.interfaces.len());
    assert_eq!(ports.sum::<usize>(), MAX_ALL_INTERFACES);
    // La place des ports de trop est rendue.
    let mut empty = import.document.devices().iter().map(|device| &device.interfaces);
    assert!(empty.all(|ports| !ports.is_empty() || ports.capacity() == 0));
    let lost = 28 * MAX_OBJECTS - MAX_ALL_INTERFACES + 1;
    assert_eq!(import.report.entries(), [(Omission::Ports, lost)]);
}

#[test]
fn un_port_du_format_1_a_le_genre_de_son_cable() {
    for (style, kind, nature) in [
        ("filaire", PortKind::Copper, PortNature::Physical),
        ("fibre", PortKind::Fiber, PortNature::Physical),
        ("sans-fil", PortKind::Virtual, PortNature::Virtual),
    ] {
        let import = read_text(&format!(
            r#"{{ "version": 1, "equipements": [{{ "id": "a", "type": "pc" }}, {{ "id": "b", "type": "pc" }}],
                "liens": [{{ "de": "a", "vers": "b", "style": "{style}", "portDe": "G1" }}] }}"#
        ))
        .unwrap();
        let port = import.document.devices()[0].interfaces.last().unwrap();
        assert_eq!((port.kind, port.nature), (kind, nature), "{style}");
    }
}

#[test]
fn les_ports_de_trop_du_format_1_se_comptent() {
    let links: Vec<String> = (0..5_000)
        .map(|rank| format!(r#"{{ "de": "a", "vers": "b", "portDe": "G{rank}" }}"#))
        .collect();
    let import = read_text(&format!(
        r#"{{ "version": 1, "equipements": [{{ "id": "a" }}, {{ "id": "b" }}], "liens": [{}] }}"#,
        links.join(",")
    ))
    .unwrap();
    assert_eq!(import.document.links().len(), 5_000);
    assert_eq!(import.document.devices()[0].interfaces.len(), MAX_INTERFACES);
    // Un équipement sans type a un port en cuivre : seul le bout sans nom s'en sert.
    let ports = kyf_catalog::find_or_generic("generique").port_count();
    let lost = 2 * (5_000 - MAX_INTERFACES) + ports;
    assert_eq!(import.report.entries(), [(Omission::Ports, lost)]);
}
