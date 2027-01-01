use super::*;
use crate::drawio::Detailed;
use kyf_model::{Lacp, MAX_ALL_INTERFACES, VlanId};

const SAMPLES: [&[u8]; 6] = [
    include_bytes!("../../../../../assets/samples/siege.json"),
    include_bytes!("../../../../../assets/samples/datacenter.json"),
    include_bytes!("../../../../../assets/samples/etage-type.json"),
    include_bytes!("../../../../../assets/samples/lab-tp.json"),
    include_bytes!("../../../../../assets/samples/petit-bureau.json"),
    include_bytes!("../../../../../assets/samples/site-distant.json"),
];

/// Trois pages, la dernière sans équipement : le pare-feu est sur les deux premières.
const PAGES: &str = r#"{ "format": 4, "titre": "Agence nord",
    "pages": [{ "id": "p1", "nom": "Rez" }, { "id": "p2" }, { "id": "p3", "nom": " Légende " }],
    "equipements": [
        { "id": "a", "type": "switch", "nom": "SW-1", "page": "p1", "position": { "x": 1, "y": 2 },
          "interfaces": [{ "id": "1", "nom": "Gi1" }, { "id": "2", "nom": "Gi2" }] },
        { "id": "b", "type": "pare-feu", "nom": "FW-1", "page": "p2", "position": { "x": 5, "y": 6 },
          "gestion": { "adresse": "192.0.2.1" }, "serie": "ZZ-77", "site": "Lyrane",
          "interfaces": [{ "id": "1", "nom": "wan" }, { "id": "2", "nom": "lan", "vlan": { "mode": "acces", "acces": 10 } }],
          "ailleurs": [{ "page": "p1", "position": { "x": 300, "y": 2 } }] },
        { "id": "c", "type": "switch", "nom": "SW-2", "page": "p2", "position": { "x": 9, "y": 9 }, "interfaces": [{ "id": "1" }] },
        { "id": "d", "type": "serveur", "nom": "SRV", "page": "inconnue", "position": { "x": 600, "y": 2 } }
    ],
    "liens": [
        { "id": "l1", "a": { "equipement": "a", "interface": "1" }, "b": { "equipement": "b", "interface": "1" }, "support": "cuivre" },
        { "id": "l2", "a": { "equipement": "a", "interface": "2" }, "b": { "equipement": "c", "interface": "1" }, "support": "cuivre" },
        { "id": "l3", "a": { "equipement": "b", "interface": "2" }, "b": { "equipement": "c" }, "support": "cuivre" }
    ],
    "agregats": [
        { "id": "g", "equipement": "b", "nom": "Po1", "membres": ["1", "2"], "mode": "lacp", "lacp": "actif" },
        { "id": "h", "equipement": "perdu", "membres": ["1"] }
    ],
    "groupes": [{ "id": "z1", "nom": "Salle Lyrane", "page": "p1" }, { "id": "z2", "nom": "DMZ", "page": "p2" }],
    "annotations": [
        { "id": "n1", "page": "p2", "texte": "secret-42" }, { "id": "n2", "forme": "nuage", "page": "p3" },
        { "id": "n3", "forme": "image", "page": "p1" }, { "id": "n4", "forme": "ellipse", "page": "p3" }
    ],
    "relations": [{ "id": "r" }],
    "vlans": [{ "id": "v", "numero": 10, "nom": "Bureau", "usage": "secret-42" }] }"#;

fn read_all(json: &str) -> Result<drawio::Import, ImportError> {
    read_with(json.as_bytes(), |_| true)
}

fn names(document: &Document) -> Vec<&str> {
    let devices = document.devices().iter();
    devices.map(|device| device.name.as_str()).collect()
}

fn links(document: &Document) -> Vec<&str> {
    document.links().iter().map(|link| link.id.as_str()).collect()
}

#[test]
fn chaque_page_devient_un_schema() {
    let import = read_all(PAGES).unwrap();
    let [first, second, third] = &import.pages[..] else {
        panic!("{} pages", import.pages.len());
    };
    let own: Vec<_> = import.pages.iter().map(|page| &*page.name).collect();
    assert_eq!(own, ["Rez", "Page 2", "Légende"]);
    assert_eq!(names(&first.document), ["SW-1", "FW-1", "SRV"]);
    assert_eq!(names(&second.document), ["FW-1", "SW-2"]);
    assert!(third.document.devices().is_empty());
    assert_eq!(links(&first.document), ["l1"]);
    assert_eq!(links(&second.document), ["l3"]);
    // Le même pare-feu, avec sa place et ses ports, des deux côtés.
    let [one, two] =
        [&first.document, &second.document].map(|page| page.device(&ObjectId::new("b")).unwrap());
    assert_eq!((one.position.x, two.position.x), (300.0, 5.0));
    assert_eq!(one.address.as_deref(), Some("192.0.2.1"));
    assert_eq!((&one.name, &one.address), (&two.name, &two.address));
    let ports = |device: &kyf_model::Device| {
        let ports = device.interfaces.iter();
        ports
            .map(|port| (port.name.clone(), port.vlans.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(ports(one), ports(two));
    assert_eq!(ports(one)[1].1.as_ref().unwrap().untagged, VlanId::new(10));
    for page in [first, second] {
        assert_eq!(page.document.title(), "Agence nord");
        assert_eq!(page.document.vlans().len(), 1);
        let [aggregate] = page.document.aggregates() else {
            panic!("agrégat perdu");
        };
        assert_eq!((aggregate.name.as_str(), aggregate.members.len()), ("Po1", 2));
        // Le même sur les deux pages de son équipement.
        assert_eq!(aggregate.lacp, Some(Lacp::Active));
    }
    // Le port d'un câble dessiné sur une autre page reste pris.
    let port = |document: &Document, device: &str, rank: usize| {
        document.device(&ObjectId::new(device)).unwrap().interfaces[rank].wired_elsewhere
    };
    assert!(port(&first.document, "a", 1) && port(&first.document, "b", 1));
    assert!(port(&second.document, "b", 0) && port(&second.document, "c", 0));
    assert!(!port(&first.document, "a", 0) && !port(&second.document, "b", 1));
}

#[test]
fn chaque_page_dit_ce_qui_y_manque() {
    let import = read_all(PAGES).unwrap();
    let counts = |rank: usize| {
        let notes = import.pages[rank].report.notes().iter();
        notes.map(|note| (note.reason, note.count)).collect::<Vec<_>>()
    };
    // Le pare-feu est aussi sur la première page : ce qu'il perd s'y dit aussi.
    let details = Reason::Details(Detailed::Devices);
    assert_eq!(counts(0), [(Reason::Zone, 1), (Reason::Picture, 1), (details, 1)]);
    assert_eq!(
        counts(1),
        [
            (Reason::Zone, 1),
            (Reason::FreeText, 1),
            (Reason::Details(Detailed::Devices), 1)
        ]
    );
    assert_eq!(counts(2), [(Reason::Drawing, 2)]);
    let zone = import.pages[0].report.note(Reason::Zone).unwrap();
    assert_eq!(zone.items[0].text, "Salle Lyrane");
    let details = import.pages[1].report.note(Reason::Details(Detailed::Devices));
    assert_eq!(details.unwrap().items[0].text, "numéro de série, site");
    let apart = import.apart.notes().iter();
    assert_eq!(
        apart.map(|note| (note.reason, note.count)).collect::<Vec<_>>(),
        [
            (Reason::Relation, 1),
            // Le serveur, d'une page « inconnue ».
            (Reason::StrayObject, 1),
            (Reason::CableToOtherPage, 1),
            (Reason::EmptyAggregate, 1),
            (Reason::Details(Detailed::Vlans), 1),
        ]
    );
    // Les VLAN se comptent une fois, et les valeurs ne se disent pas.
    assert_eq!(import.apart.taken.vlans, 1);
    assert!(import.pages.iter().all(|page| page.report.taken.vlans == 0));
    let taken = import.pages[1].report.taken;
    assert_eq!((taken.devices, taken.links, taken.ports), (2, 1, 2));
    assert_eq!((taken.addresses, taken.port_vlans), (1, 1));
    let said = format!(
        "{:?}{:?}",
        import.apart,
        import.pages.iter().map(|page| &page.report).collect::<Vec<_>>()
    );
    assert!(!said.contains("secret-42") && !said.contains("ZZ-77"), "{said}");
}

/// L'équipement `a` porte ces champs, et une seule page existe.
fn details(fields: &str) -> Vec<(Reason, usize, String)> {
    let import = read_all(&format!(
        r#"{{ "format": 4, "equipements": [{{ "id": "a", "nom": "A", {fields} }}, {{ "id": "b" }}] }}"#
    ))
    .unwrap();
    let notes = import.pages[0].report.notes().iter();
    notes
        .map(|note| {
            let text = note.items.first().map(|item| item.text.clone());
            (note.reason, note.count, text.unwrap_or_default())
        })
        .collect()
}

#[test]
fn une_information_non_reprise_est_nommee() {
    let device = Reason::Details(Detailed::Devices);
    let port = Reason::Details(Detailed::Ports);
    for (fields, reason, said) in [
        (r#""fabricant": "Lyrane", "vrf": "x""#, device, "fabricant, VRF"),
        (r#""statut": "maintenance""#, device, "statut"),
        (r#""tags": ["", "bleu"]"#, device, "étiquettes"),
        (
            r#""gestion": { "adresse": "192.0.2.1", "vlan": 7 }"#,
            device,
            "accès de gestion",
        ),
        (
            r#""membres": [{ "numero": 1 }, { "numero": 2 }]"#,
            device,
            "membres de la pile",
        ),
        (
            r#""membres": [{ "numero": 1, "serie": "S" }]"#,
            device,
            "membres de la pile",
        ),
        (
            r#""proprietes": { "code": "secret" }"#,
            device,
            "propriétés ajoutées",
        ),
        (r#""nouveaute": 3"#, device, "autre information"),
        (
            r#""interfaces": [{ "id": "1", "macs": ["m"] }]"#,
            port,
            "adresses MAC",
        ),
        (
            r#""interfaces": [{ "id": "1", "adresses": [{}, {}] }]"#,
            port,
            "autres adresses",
        ),
        (
            r#""interfaces": [{ "id": "1", "vlan": { "voix": 5 } }]"#,
            port,
            "VLAN de voix ou PVID",
        ),
        (r#""interfaces": [{ "id": "1", "oper": "up" }]"#, port, "état"),
        (r#""criticite": "normale""#, device, "criticité"),
        (r#""replie": true"#, device, "hôte replié"),
        (r#""interfaces": [{ "id": "1", "module": "2" }]"#, port, "module"),
        // Ce que ce programme ne connaît pas, même au fond d'une information qu'il connaît.
        (
            r#""gestion": { "adresse": "192.0.2.1", "url": "x" }"#,
            device,
            "autre information",
        ),
        (
            r#""gestion": { "vlan": 7, "url": "x" }"#,
            device,
            "accès de gestion, autre information",
        ),
        (r#""position": { "x": 1, "z": 4 }"#, device, "autre information"),
        (
            r#""pose": { "place": { "x": 0, "ancre": "haut" } }"#,
            device,
            "autre information",
        ),
        (
            r#""membres": [{ "numero": 1, "priorite": 5 }]"#,
            device,
            "autre information",
        ),
        (
            r#""interfaces": [{ "id": "1", "adresses": [{ "adresse": "192.0.2.1", "passerelle": "x" }] }]"#,
            port,
            "autre information",
        ),
        (
            r#""interfaces": [{ "id": "1", "vlan": { "mode": "acces", "prive": 8 } }]"#,
            port,
            "autre information",
        ),
    ] {
        assert_eq!(details(fields), [(reason, 1, said.to_owned())], "{fields}");
    }
}

/// Ce que kyfRev écrit d'office sur chaque objet n'est pas une perte.
#[test]
fn ce_qui_est_vide_ne_se_compte_pas() {
    let fields = r#""statut": "actif", "criticite": "", "replie": false, "description": " ", "tags": [], "proprietes": {}, "dns": [""],
        "membres": [{ "numero": 1, "groupes": [{ "nom": "LAN" }] }], "gestion": { "adresse": "", "vlan": null }, "garantie": null,
        "interfaces": [{ "id": "1", "membre": 1, "numero": 4, "origine": "1:0:4", "nomAuto": true, "macs": [], "oper": "inconnu", "poe": false, "adresses": [{ "adresse": "192.0.2.1" }],
            "vlan": { "mode": "trunk", "pvid": null } }]"#;
    assert_eq!(details(fields), []);
}

/// Ce qui n'est à aucune page.
fn apart(json: &str) -> Vec<(Reason, usize, String)> {
    let import = read_all(json).unwrap();
    let notes = import.apart.notes().iter();
    notes
        .map(|note| {
            let texts: Vec<&str> = note.items.iter().map(|item| item.text.as_str()).collect();
            (note.reason, note.count, texts.join(" / "))
        })
        .collect()
}

#[test]
fn une_information_inconnue_se_dit_partout() {
    for (fields, detailed) in [
        (
            r#""pages": [{ "id": "p1", "consigne": "x" }, { "id": "p2", "consigne": "" }]"#,
            Detailed::Pages,
        ),
        (
            r#""liens": [{ "id": "l", "a": { "equipement": "a", "transceiver": "x" }, "b": { "equipement": "b" } }]"#,
            Detailed::Links,
        ),
        (
            r#""liens": [{ "id": "l", "a": { "equipement": "a" }, "b": { "equipement": "b" }, "points": [{ "x": 1, "z": 2 }] }]"#,
            Detailed::Links,
        ),
        (
            r#""agregats": [{ "id": "g", "equipement": "a", "membres": ["1"], "vlan": { "mode": "trunk", "prive": 4 } }]"#,
            Detailed::Aggregates,
        ),
        (
            r#""affichage": { "ports": true, "grille": true }"#,
            Detailed::Schema,
        ),
    ] {
        let json = format!(
            r#"{{ "format": 4, "equipements": [{{ "id": "a", "interfaces": [{{ "id": "1" }}] }}, {{ "id": "b" }}], {fields} }}"#
        );
        let said = (Reason::Details(detailed), 1, "autre information".to_owned());
        assert_eq!(apart(&json), [said], "{fields}");
    }
}

/// Deux pages de même identifiant : comme dans kyfRev, une seule reste. Le nom de l'autre se dit.
#[test]
fn une_page_en_double_se_dit() {
    let json = r#"{ "format": 4, "pages": [{ "id": "p1", "nom": "Rez" }, { "id": "p1", "nom": "Étage" }, { "id": "p1" }],
        "equipements": [{ "id": "a", "page": "p1" }] }"#;
    assert_eq!(read_all(json).unwrap().pages.len(), 1);
    assert_eq!(
        apart(json),
        [(Reason::MergedPage, 2, "Étage / Page 3".to_owned())]
    );
}

#[test]
fn une_page_inconnue_se_dit() {
    let with = |devices: &str, link: &str| {
        let json = format!(
            r#"{{ "format": 4, "pages": [{{ "id": "p1" }}, {{ "id": "p2" }}], "equipements": [{devices}],
                "liens": [{{ "id": "l", "a": {{ "equipement": "a" }}, "b": {{ "equipement": "b" }}{link} }}] }}"#
        );
        let said = apart(&json).into_iter();
        said.map(|(reason, count, _)| (reason, count)).collect::<Vec<_>>()
    };
    let usual = r#"{ "id": "a", "page": "p1", "ailleurs": [{ "page": "p2" }] }, { "id": "b", "page": "p1", "ailleurs": [{ "page": "p2" }] }"#;
    assert_eq!(with(usual, ""), []);
    assert_eq!(with(r#"{ "id": "a" }, { "id": "b", "page": "" }"#, ""), []);
    // Un équipement : sa page, puis une autre des siennes.
    assert_eq!(
        with(r#"{ "id": "a", "page": "p9" }, { "id": "b" }"#, ""),
        [(Reason::StrayObject, 1)]
    );
    assert_eq!(
        with(
            r#"{ "id": "a", "ailleurs": [{ "page": "p9" }, { "page": "p1" }, { "page": "p2" }] }, { "id": "b" }"#,
            ""
        ),
        [(Reason::StrayPlace, 2)]
    );
    // Un câble : la page de son tracé, puis ses autres tracés.
    assert_eq!(
        with(usual, r#", "pageDuTrace": "p1", "ailleurs": [{ "page": "p2" }]"#),
        []
    );
    assert_eq!(
        with(usual, r#", "pageDuTrace": "p9""#),
        [(Reason::StrayObject, 1)]
    );
    assert_eq!(
        with(
            usual,
            r#", "ailleurs": [{ "page": "p9" }, {}, { "page": "p2" }, { "page": "p2" }]"#
        ),
        [(Reason::StrayPlace, 3)]
    );
    // La page existe, mais un seul des deux équipements y est.
    assert_eq!(
        with(
            r#"{ "id": "a", "page": "p1", "ailleurs": [{ "page": "p2" }] }, { "id": "b", "page": "p1" }"#,
            r#", "ailleurs": [{ "page": "p2" }, { "page": "p9" }]"#
        ),
        [(Reason::StrayRoute, 1), (Reason::StrayPlace, 1)]
    );
}

/// Un agrégat est sur chaque page de son équipement. Vide, il ne se compte qu'une fois, et ses ports perdus ne se taisent pas.
#[test]
fn un_agregat_dit_ce_qu_il_perd() {
    let with = |members: &str| {
        read_all(&format!(
            r#"{{ "format": 4, "pages": [{{ "id": "p1" }}, {{ "id": "p2" }}],
                "equipements": [{{ "id": "a", "page": "p1", "ailleurs": [{{ "page": "p2" }}], "interfaces": [{{ "id": "1" }}, {{ "id": "2" }}] }}],
                "agregats": [{{ "id": "g", "equipement": "a", "membres": {members} }}] }}"#
        ))
        .unwrap()
    };
    for empty in ["[]", r#"["8", "9"]"#] {
        let import = with(empty);
        assert_eq!(import.apart.count(Reason::EmptyAggregate), 1, "{empty}");
        for page in &import.pages {
            assert_eq!(page.report.notes(), [], "{empty}");
        }
    }
    let import = with(r#"["1", "2"]"#);
    assert!(import.pages.iter().all(|page| page.report.notes().is_empty()));
    for page in &with(r#"["1", "9", "1", 4]"#).pages {
        assert_eq!(page.document.aggregates()[0].members.len(), 1);
        assert_eq!(page.report.count(Reason::LostMember), 3);
    }
}

/// Vingt mille agrégats de ports inconnus, sur deux cents pages : chacun ne s'examine qu'une fois. Tous les examiner à chaque page prenait
/// plus d'une minute.
#[test]
fn des_agregats_vides_ne_se_relisent_pas_a_chaque_page() {
    let list =
        |count: usize, write: &dyn Fn(usize) -> String| (0..count).map(write).collect::<Vec<_>>().join(",");
    let pages = list(MAX_PAGES, &|rank| format!(r#"{{ "id": "p{rank}" }}"#));
    let spots = list(MAX_PAGES, &|rank| format!(r#"{{ "page": "p{rank}" }}"#));
    let members = list(64, &|rank| format!(r#""x{rank}""#));
    let aggregates = list(MAX_OBJECTS, &|rank| {
        format!(r#"{{ "id": "g{rank}", "equipement": "a", "membres": [{members}] }}"#)
    });
    let json = format!(
        r#"{{ "format": 4, "pages": [{pages}], "agregats": [{aggregates}],
            "equipements": [{{ "id": "a", "ailleurs": [{spots}], "interfaces": [{{ "id": "1" }}] }}] }}"#
    );
    // Le temps entre la deuxième page et la dernière, face à celui de tout ce qui précède : le même poste sert de mesure aux deux.
    let start = std::time::Instant::now();
    let mut second = None;
    let mut last = start.elapsed();
    let import = read_with(json.as_bytes(), |now| {
        last = start.elapsed();
        if now.page == 2 {
            second = Some(last);
        }
        true
    })
    .unwrap();
    assert_eq!(import.apart.count(Reason::EmptyAggregate), MAX_OBJECTS);
    let second = second.unwrap();
    assert!(
        last - second < second * 10,
        "{second:?}, puis {:?}",
        last - second
    );
}

/// Un câble laissé ne prend pas le port où il était, et les autres se lisent.
#[test]
fn un_cable_vers_un_absent_se_compte_une_fois() {
    let import = read_all(
        r#"{ "format": 4, "pages": [{ "id": "p1" }, { "id": "p2" }],
            "equipements": [{ "id": "a", "page": "p1", "ailleurs": [{ "page": "p2" }], "interfaces": [{ "id": "1" }] }],
            "liens": [{ "id": "l", "a": { "equipement": "a", "interface": "1" }, "b": { "equipement": "z" } }] }"#,
    )
    .unwrap();
    assert_eq!(import.apart.count(Reason::LooseCable), 1);
    for page in &import.pages {
        assert_eq!(page.report.notes(), []);
        assert!(!page.document.devices()[0].interfaces[0].wired_elsewhere);
    }
}

/// Cent équipements de cent ports sur chaque page : ceux de trop ne prennent aucune place. Une copie coupée la garderait, et 11 Mo de
/// fichier en prendraient 8 000.
#[test]
fn ce_qui_est_de_trop_ne_prend_pas_de_place() {
    let list =
        |count: usize, write: &dyn Fn(usize) -> String| (0..count).map(write).collect::<Vec<_>>().join(",");
    let pages = list(MAX_PAGES, &|rank| format!(r#"{{ "id": "p{rank}" }}"#));
    let spots = list(MAX_PAGES, &|rank| format!(r#"{{ "page": "p{rank}" }}"#));
    let ports = list(100, &|rank| format!(r#"{{ "id": "{rank}" }}"#));
    let devices = list(100, &|rank| {
        format!(r#"{{ "id": "e{rank}", "page": "p0", "ailleurs": [{spots}], "interfaces": [{ports}] }}"#)
    });
    let json = format!(r#"{{ "format": 4, "pages": [{pages}], "equipements": [{devices}] }}"#);
    let import = read_all(&json).unwrap();
    let devices = import.pages.iter().flat_map(|page| page.document.devices());
    let (kept, held) = devices.fold((0, 0), |(kept, held), device| {
        let ports = &device.interfaces;
        (kept + ports.len(), held + ports.capacity())
    });
    assert_eq!(kept, MAX_ALL_INTERFACES);
    assert_eq!(held, kept);

    // Un agrégat de soixante-quatre ports, dont un seul existe.
    let members = list(64, &|_| r#""1""#.to_owned());
    let import = read_all(&format!(
        r#"{{ "format": 4, "equipements": [{{ "id": "a", "interfaces": [{ports}] }}],
            "agregats": [{{ "id": "g", "equipement": "a", "membres": [{members}] }}] }}"#
    ))
    .unwrap();
    let members = &import.pages[0].document.aggregates()[0].members;
    assert_eq!((members.len(), members.capacity()), (1, 1));
}

/// Un modèle n'a rien d'autre qu'une page : c'est le même schéma que celui de [`super::super::read`].
#[test]
fn les_modeles_se_lisent_pareil() {
    for bytes in SAMPLES {
        let import = read_with(bytes, |_| true).unwrap();
        let first = super::super::read(bytes).unwrap();
        assert_eq!(import.pages[0].document, first.document);
        // kyfRev les a écrits : rien d'illisible, d'inconnu ni de mal rangé.
        for page in [&import.pages[0].report, &import.apart] {
            let mut notes = page.notes().iter();
            let odd = notes.find(|note| {
                let is_odd = |item: &drawio::Item| item.text.contains("autre information");
                note.items.iter().any(is_odd)
                    || matches!(
                        note.reason,
                        Reason::UnreadValue
                            | Reason::UnknownMedium
                            | Reason::StrayObject
                            | Reason::StrayPlace
                            | Reason::StrayRoute
                            | Reason::Nameless
                            | Reason::HalfReadVlan
                            | Reason::LostMember
                            | Reason::LooseCable
                    )
            });
            assert_eq!(odd, None);
        }
        let taken = import.pages[0].report.taken;
        assert_eq!(
            (taken.devices, taken.links),
            (first.document.devices().len(), first.document.links().len())
        );
    }
}

/// Chaque manque compté par la lecture se retrouve dans le compte rendu, avec le même nombre.
#[test]
fn rien_ne_se_perd_en_silence() {
    let long = "x".repeat(300);
    let json = format!(
        r#"{{ "format": 2, "equipements": [
            {{ "id": "a", "nom": "{long}", "position": {{ "x": 1e9 }}, "pose": {{ "dx": 3, "dy": 40 }},
               "interfaces": [{{ "id": "1" }}, {{ "id": "1" }}, {{ "id": "2", "vitesse": "vite" }}] }}, {{ "id": "b" }}],
          "liens": [
            {{ "id": "l", "a": {{ "equipement": "a", "interface": "1" }}, "b": {{ "equipement": "b" }}, "nom": "Lien 7", "couleur": "red",
               "points": [{{ "x": "non" }}], "poses": {{ "a": {{ "t": 0.2 }} }} }},
            {{ "id": "m", "a": {{ "equipement": "a" }}, "b": {{ "equipement": "a" }} }}],
          "agregats": [{{ "id": "g", "equipement": "a", "membres": ["9"] }}],
          "vlans": [{{ "numero": 9999 }}], "modeles": [{{}}], "ensembles": [{{}}, {{}}], "relations": [{{}}] }}"#
    );
    let first = super::super::read(json.as_bytes()).unwrap();
    let import = read_all(&json).unwrap();
    let count = |reason| import.apart.count(reason) + import.pages[0].report.count(reason);
    assert!(first.report.entries().len() >= 12, "{:?}", first.report);
    for (omission, number) in first.report.entries() {
        let told = reason(*omission).unwrap();
        assert_eq!(count(told), *number, "{omission:?}");
    }
}

#[test]
fn un_type_inconnu_est_a_choisir() {
    let import = read_all(r#"{ "format": 4, "equipements": [{ "id": "a", "type": "sonde-lunaire" }, { "id": "b", "type": "switch" }] }"#).unwrap();
    let [unsure] = import.pages[0].report.unsure() else {
        panic!("{:?}", import.pages[0].report);
    };
    assert_eq!((&*unsure.name, unsure.kind), ("sonde-lunaire", GENERIC));
}

#[test]
fn le_trace_de_chaque_page_est_le_sien() {
    let trace_on = |own: &str| {
        let import = read_all(&format!(
            r#"{{ "format": 4, "pages": [{{ "id": "p1" }}, {{ "id": "p2" }}],
                "equipements": [
                    {{ "id": "a", "page": "p1", "ailleurs": [{{ "page": "p2" }}] }},
                    {{ "id": "b", "page": "p2", "ailleurs": [{{ "page": "p1" }}] }} ],
                "liens": [{{ "id": "l", "a": {{ "equipement": "a" }}, "b": {{ "equipement": "b" }},
                    "points": [{{ "x": 1 }}], {own}
                    "ailleurs": [{{ "page": "p1", "points": [{{ "x": 7 }}] }}, {{ "page": "p2", "points": [{{ "x": 8 }}] }}] }}] }}"#
        ))
        .unwrap();
        let x = |rank: usize| import.pages[rank].document.links()[0].waypoints[0].x;
        [x(0), x(1)]
    };
    assert_eq!(trace_on(r#""pageDuTrace": "p1","#), [1.0, 8.0]);
    assert_eq!(trace_on(r#""pageDuTrace": "p2","#), [7.0, 1.0]);
    assert_eq!(trace_on(""), [1.0, 8.0]);
    assert_eq!(trace_on(r#""pageDuTrace": "p9","#), [1.0, 8.0]);
}

#[test]
fn le_format_1_n_a_qu_une_page() {
    let import = read_all(
        r#"{ "version": 1, "equipements": [{ "id": "a", "x": 1, "y": 2, "detail": "au fond" }, { "id": "b", "x": 5, "y": 2 }],
            "liens": [{ "de": "a", "vers": "b" }, { "de": "a", "vers": "z" }], "zones": [{ "nom": "Baie" }] }"#,
    )
    .unwrap();
    let [page] = &import.pages[..] else {
        panic!("une seule page");
    };
    assert_eq!(
        (&*page.name, page.report.taken.devices, page.report.taken.links),
        ("Page 1", 2, 1)
    );
    assert_eq!(page.report.count(Reason::LooseCable), 1);
    assert_eq!(page.report.count(Reason::Zone), 1);
    assert_eq!(page.report.count(Reason::Details(Detailed::Devices)), 1);
}

fn code(json: &str) -> &'static str {
    match read_all(json) {
        Err(error) => error.code(),
        // Sans écrire le schéma lu : il peut être énorme.
        Ok(_) => panic!("le fichier devait être refusé"),
    }
}

#[test]
fn les_refus_ont_leur_code() {
    assert_eq!(code(r#"{ "format": 9, "equipements": [] }"#), "XCH-004");
    assert_eq!(code(r#"{ "nom": "un réglage" }"#), "XCH-003");
    assert_eq!(code(r#"{ "format": 2, "#), "XCH-002");
    let two = r#"{ "format": 2, "equipements": [{ "id": "a" }, { "id": "a" }] }"#;
    assert_eq!(code(two), "MDL-001");
}

#[test]
fn une_page_de_trop_est_refusee() {
    let with = |count: usize| {
        let pages: Vec<_> = (0..count)
            .map(|rank| format!(r#"{{ "id": "p{rank}" }}"#))
            .collect();
        read_all(&format!(r#"{{ "format": 4, "pages": [{}] }}"#, pages.join(",")))
    };
    assert_eq!(with(MAX_PAGES).unwrap().pages.len(), MAX_PAGES);
    assert_eq!(
        with(MAX_PAGES + 1).unwrap_err(),
        ImportError::TooManyPages(MAX_PAGES + 1)
    );
}

/// Un petit fichier peut poser chaque équipement sur chaque page : les objets se comptent toutes pages réunies.
#[test]
fn trop_de_presences_sont_refusees() {
    let pages: Vec<_> = (0..MAX_PAGES)
        .map(|rank| format!(r#"{{ "id": "p{rank}" }}"#))
        .collect();
    let spots: Vec<_> = (0..MAX_PAGES)
        .map(|rank| format!(r#"{{ "page": "p{rank}" }}"#))
        .collect();
    let (pages, spots) = (pages.join(","), spots.join(","));
    let devices: Vec<_> = (0..101)
        .map(|rank| format!(r#"{{ "id": "e{rank}", "ailleurs": [{spots}] }}"#))
        .collect();
    let json = format!(
        r#"{{ "format": 4, "pages": [{pages}], "equipements": [{}] }}"#,
        devices.join(",")
    );
    assert_eq!(code(&json), "XCH-005");
    // Et les câbles, eux aussi.
    let links: Vec<_> = (0..101)
        .map(|rank| {
            format!(r#"{{ "id": "l{rank}", "a": {{ "equipement": "e0" }}, "b": {{ "equipement": "e1" }} }}"#)
        })
        .collect();
    let json = format!(
        r#"{{ "format": 4, "pages": [{pages}], "equipements": [{}], "liens": [{}] }}"#,
        devices[..2].join(","),
        links.join(",")
    );
    assert_eq!(code(&json), "XCH-005");
}

/// Un équipement plein d'agrégats, sur chaque page, prendrait des centaines de Mo : les schémas se pèsent tous ensemble.
#[test]
fn des_pages_trop_lourdes_ensemble_sont_refusees() {
    let list =
        |count: usize, write: &dyn Fn(usize) -> String| (0..count).map(write).collect::<Vec<_>>().join(",");
    let long = |rank: usize| format!("{rank:0>60}");
    let pages = list(MAX_PAGES, &|rank| format!(r#"{{ "id": "p{rank}" }}"#));
    let spots = list(MAX_PAGES, &|rank| format!(r#"{{ "page": "p{rank}" }}"#));
    let ports = list(20, &|rank| format!(r#"{{ "id": "{}" }}"#, long(rank)));
    let members = list(20, &|rank| format!(r#""{}""#, long(rank)));
    let aggregates = list(2_000, &|rank| {
        format!(r#"{{ "id": "g{rank}", "equipement": "a", "membres": [{members}] }}"#)
    });
    let json = format!(
        r#"{{ "format": 4, "pages": [{pages}], "agregats": [{aggregates}],
            "equipements": [{{ "id": "a", "ailleurs": [{spots}], "interfaces": [{ports}] }}] }}"#
    );
    assert_eq!(code(&json), "MDL-014");
}

#[test]
fn une_imbrication_sans_fin_est_refusee() {
    let deep = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
    for key in ["proprietes", "nouveaute", "membres"] {
        let json = format!(r#"{{ "format": 4, "equipements": [{{ "id": "a", "{key}": {deep} }}] }}"#);
        assert_eq!(code(&json), "XCH-002", "{key}");
    }
}

/// Un fichier coupé n'importe où, ou dont un octet a changé, se refuse ou se lit : il ne fait rien échouer.
#[test]
fn un_fichier_abime_ne_fait_rien_echouer() {
    let bytes = PAGES.as_bytes();
    for end in 0..bytes.len() {
        assert!(read_with(&bytes[..end], |_| true).is_err(), "{end}");
    }
    for at in (0..bytes.len()).step_by(3) {
        for other in [b'"', b'{', b']', b'9', 0xff] {
            let mut bytes = bytes.to_vec();
            bytes[at] = other;
            let _ = read_with(&bytes, |_| true);
        }
    }
}

#[test]
fn la_lecture_s_arrete() {
    let mut seen = Vec::new();
    let stopped = read_with(PAGES.as_bytes(), |now| {
        seen.push((now.page, now.pages, now.name.clone(), now.shapes));
        now.page < 2
    });
    assert_eq!(stopped.unwrap_err(), ImportError::Stopped);
    assert_eq!(
        seen,
        [(1, 3, "Rez".to_owned(), 0), (2, 3, "Page 2".to_owned(), 4)]
    );
}
