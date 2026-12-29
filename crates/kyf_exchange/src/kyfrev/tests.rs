use super::*;

const SIEGE: &[u8] = include_bytes!("../../../../assets/samples/siege.json");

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

    assert_eq!(import.report.count(Omission::Vlans), 5);
    assert_eq!(import.report.count(Omission::Annotations), 3);
    assert_eq!(import.report.count(Omission::Relations), 1);
    assert!(import.report.count(Omission::Ports) > 0);
    assert_eq!(import.report.count(Omission::ShortenedTexts), 0);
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
            (Omission::Ports, 1),
            (Omission::Relations, 1),
            (Omission::BrokenLinks, 2),
        ]
    );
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
    assert_eq!(import.report.count(Omission::BrokenLinks), 1);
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
                { "id": "h", "equipement": "z", "membres": ["i1"] }, { "equipement": "a" } ],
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
        assert_eq!(import.report.count(Omission::Ports), ports.len() + 3);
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
fn les_points_de_passage_ont_un_total() {
    let points = vec![r#"{ "x": 1 }"#; 64].join(",");
    let links: Vec<String> = (0..MAX_ROUTE_POINTS / 64 + 10)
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
    assert_eq!(lengths.iter().sum::<usize>(), MAX_ROUTE_POINTS / 64 * 64);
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
    assert_eq!(code("[]"), "XCH-002");
    assert_eq!(code("{ \"format\": 2, "), "XCH-002");
    assert_eq!(code("{ \"format\": 2, \"equipements\": 3 }"), "XCH-002");
    assert_eq!(code("{}"), "XCH-003");
    assert_eq!(code("{ \"format\": 1 }"), "XCH-003");
    assert_eq!(code("{ \"format\": 5 }"), "XCH-004");
    assert_eq!(read(&[0xff, 0xfe, 0x00]).unwrap_err().code(), "XCH-002");
    assert!(read_text("\u{feff}{ \"format\": 2 }").is_ok());
}

#[test]
fn un_schema_incoherent_est_refuse() {
    let twice = r#"{ "format": 2, "equipements": [{ "id": "a" }, { "id": "a" }] }"#;
    assert_eq!(code(twice), "MDL-001");
    let lost = r#"{ "format": 2, "equipements": [{ "id": "a" }],
        "liens": [{ "id": "l", "a": { "equipement": "a" }, "b": { "equipement": "z" } }] }"#;
    assert_eq!(code(lost), "MDL-002");
    let halved = r#"{ "format": 2, "equipements": [{ "id": "a" }],
        "liens": [{ "id": "l", "a": { "equipement": "a" } }] }"#;
    assert_eq!(code(halved), "XCH-006");
    assert_eq!(code(r#"{ "format": 2, "equipements": [{}] }"#), "XCH-006");
    let long = format!(
        r#"{{ "format": 2, "equipements": [{{ "id": "{}" }}] }}"#,
        "a".repeat(65)
    );
    assert_eq!(code(&long), "XCH-006");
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
    assert_eq!(code(&nested), "XCH-002");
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
    let source = br#"{"format":2,"titre":"T","pages":[{"id":"p"},{"id":"q"}],"equipements":[{"id":"a","type":"pc","nom":"A","page":"p","position":{"x":1,"y":2},"interfaces":[{}],"ailleurs":[{"page":"q","position":{"x":1}}]},{"id":"b"}],"liens":[{"id":"l","a":{"equipement":"a"},"b":{"equipement":"b"},"support":"cuivre","points":[{"x":1,"y":2}],"palier":{"axe":"x","position":3},"courbure":4,"pageDuTrace":"q","ailleurs":[{"page":"p","points":[{"x":1}]}]}],"agregats":[{"id":"g","equipement":"a","membres":["i"]}],"vlans":[{}]}"#;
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
