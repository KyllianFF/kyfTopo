use super::*;
use crate::drawio::Detailed;
use kyf_model::{
    AreaKind, AreaShape, Criticality, Lacp, MAX_ALL_INTERFACES, MAX_OBJECTS, NoteKind, Status, VlanId,
};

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

/// Le document est celui que rend un fichier : aucune page ne reste sous-entendue. `kyf_app` l'écrit et le relit pour de bon.
fn comes_back(document: &Document) {
    assert!(
        *document.explicit() == *document,
        "le schéma relu serait différent"
    );
}

/// Un équipement de deux pages n'est qu'un objet, et un câble d'une page à l'autre reste.
#[test]
fn les_pages_font_un_seul_schema() {
    let import = read_all(PAGES).unwrap();
    let document = &import.document;
    let own: Vec<_> = import.pages.iter().map(|page| &*page.name).collect();
    assert_eq!(own, ["Rez", "Page 2", "Légende"]);
    let sheets = document.pages().iter();
    let sheets: Vec<_> = sheets
        .map(|page| (page.id.as_str(), page.name.as_str()))
        .collect();
    assert_eq!(sheets, [("p1", "Rez"), ("p2", "Page 2"), ("p3", "Légende")]);
    assert_eq!(document.title(), "Agence nord");
    assert_eq!(names(document), ["SW-1", "FW-1", "SW-2", "SRV"]);
    assert_eq!(links(document), ["l1", "l2", "l3"]);

    let firewall = document.device(&ObjectId::new("b")).unwrap();
    assert_eq!(firewall.page, Some(ObjectId::new("p2")));
    assert_eq!((firewall.position.x, firewall.position.y), (5.0, 6.0));
    let [presence] = &firewall.elsewhere[..] else {
        panic!("{:?}", firewall.elsewhere);
    };
    assert_eq!((presence.page.as_str(), presence.position.x), ("p1", 300.0));
    assert_eq!(firewall.address.as_deref(), Some("192.0.2.1"));
    assert_eq!(
        firewall.interfaces[1].vlans.as_ref().unwrap().untagged,
        VlanId::new(10)
    );
    let details = firewall.details.as_ref().unwrap();
    assert_eq!((&*details.serial, &*details.site), ("ZZ-77", "Lyrane"));
    // Le serveur, d'une page « inconnue », est sur la première.
    assert_eq!(
        document.device(&ObjectId::new("d")).unwrap().page,
        Some(ObjectId::new("p1"))
    );

    let pages: Vec<_> = (0..3).map(|rank| document.on_page(rank)).collect();
    assert_eq!(names(&pages[0]), ["SW-1", "FW-1", "SRV"]);
    assert_eq!(names(&pages[1]), ["FW-1", "SW-2"]);
    assert!(pages[2].devices().is_empty());
    assert_eq!((links(&pages[0]), links(&pages[1])), (vec!["l1"], vec!["l3"]));
    let [aggregate] = document.aggregates() else {
        panic!("agrégat perdu");
    };
    assert_eq!((aggregate.name.as_str(), aggregate.members.len()), ("Po1", 2));
    assert_eq!(aggregate.lacp, Some(Lacp::Active));
    assert_eq!(document.vlans().len(), 1);
    comes_back(document);
}

#[test]
fn chaque_page_dit_ce_qui_y_manque() {
    let import = read_all(PAGES).unwrap();
    let counts = |rank: usize| {
        let notes = import.pages[rank].report.notes().iter();
        notes.map(|note| (note.reason, note.count)).collect::<Vec<_>>()
    };
    // Ces zones et ces notes n'ont pas de place.
    assert_eq!(counts(0), [(Reason::Zone, 1), (Reason::Picture, 1)]);
    assert_eq!(counts(1), [(Reason::Zone, 1), (Reason::FreeText, 1)]);
    assert_eq!(counts(2), [(Reason::Drawing, 2)]);
    let zone = import.pages[0].report.note(Reason::Zone).unwrap();
    assert_eq!(zone.items[0].text, "Salle Lyrane");
    let apart = import.apart.notes().iter();
    assert_eq!(
        apart.map(|note| (note.reason, note.count)).collect::<Vec<_>>(),
        [
            (Reason::Relation, 1),
            (Reason::EmptyAggregate, 1),
            // Le serveur, d'une page « inconnue ».
            (Reason::StrayObject, 1),
        ]
    );
    assert!(import.shared.is_empty());
    // Les VLAN se comptent une fois, et les valeurs ne se disent pas.
    assert_eq!(import.apart.taken.vlans, 1);
    assert!(import.pages.iter().all(|page| page.report.taken.vlans == 0));
    let taken = import.pages[1].report.taken;
    assert_eq!((taken.devices, taken.links, taken.ports), (2, 1, 2));
    assert_eq!((taken.addresses, taken.port_vlans), (1, 1));
    let taken = import.taken();
    assert_eq!((taken.devices, taken.links, taken.ports), (4, 3, 4));
    let said = format!(
        "{:?}{:?}",
        import.apart,
        import.pages.iter().map(|page| &page.report).collect::<Vec<_>>()
    );
    assert!(!said.contains("secret-42") && !said.contains("ZZ-77"), "{said}");
}

/// Une relation ferait rouvrir le schéma en lecture seule : elle se compte, et reste dans le fichier de kyfRev.
#[test]
fn une_relation_se_compte_et_reste_au_fichier() {
    let import = read_all(PAGES).unwrap();
    assert_eq!(import.apart.count(Reason::Relation), 1);
    assert!(import.document.relations().is_empty());
}

/// Ce que perd un objet de deux pages se dit une fois, avec ses pages.
#[test]
fn un_objet_de_deux_pages_se_dit_une_fois() {
    let import = read_all(
        r#"{ "format": 4, "pages": [{ "id": "p1" }, { "id": "p2" }, { "id": "p3" }], "equipements": [
            { "id": "a", "page": "p2", "ailleurs": [{ "page": "p1" }], "type": "sonde", "replie": true },
            { "id": "b", "page": "p1", "ailleurs": [{ "page": "p2" }] }, { "id": "c", "page": "p3", "replie": true }],
            "liens": [{ "id": "l", "a": { "equipement": "a" }, "b": { "equipement": "b" }, "couleur": "red" }] }"#,
    )
    .unwrap();
    let [shared] = &import.shared[..] else {
        panic!("{:?}", import.shared);
    };
    assert_eq!(shared.pages, [0, 1]);
    assert_eq!(shared.report.count(Reason::Details(Detailed::Devices)), 1);
    assert_eq!(shared.report.count(Reason::CableColor), 1);
    assert_eq!(shared.report.unsure().len(), 1);
    assert!(
        import.pages[..2]
            .iter()
            .all(|page| page.report.notes().is_empty())
    );
    assert_eq!(import.count(Reason::Details(Detailed::Devices)), 2);
    comes_back(&import.document);
}

/// Un identifiant de page, de VLAN, de zone ou de note qui est aussi celui d'un équipement : kyfRev l'accepte, et rien ne se perd.
#[test]
fn un_identifiant_deja_pris_est_remplace() {
    let place = r#""position": { "x": 0, "y": 0 }, "largeur": 50, "hauteur": 40"#;
    let import = read_all(&format!(
        r#"{{ "format": 4, "pages": [{{ "id": "a" }}, {{ "id": "" }}, {{ "id": "page-1" }}],
            "equipements": [{{ "id": "a", "page": "a" }}, {{ "id": "b", "page": "", "ailleurs": [{{ "page": "page-1" }}] }}],
            "vlans": [{{ "id": "a", "numero": 4 }}], "groupes": [{{ "id": "b", {place} }}, {{ "id": "b", {place} }}],
            "annotations": [{{ "id": "b", "texte": "x", {place} }}] }}"#
    ))
    .unwrap();
    let document = &import.document;
    let [first, second, third] = document.pages() else {
        panic!("{:?}", document.pages());
    };
    assert_eq!(document.devices()[0].page.as_ref(), Some(&first.id));
    // Comme dans kyfRev, une page vide n'est pas une page nommée par l'objet : il est sur celle qui porte ce nom.
    assert_eq!(document.devices()[1].page.as_ref(), Some(&second.id));
    assert_eq!(document.devices()[1].elsewhere[0].page, third.id);
    assert_eq!(
        (
            document.areas().len(),
            document.notes().len(),
            document.vlans().len()
        ),
        (2, 1, 1)
    );
    comes_back(document);
}

/// Un câble sans page commune garde son tracé et sa page ; dessiné nulle part, il reste un câble du réseau.
#[test]
fn un_cable_entre_deux_pages_garde_tout() {
    let import = read_all(
        r#"{ "format": 4, "pages": [{ "id": "p1" }, { "id": "p2" }], "equipements": [
            { "id": "a", "page": "p2", "interfaces": [{ "id": "1" }] }, { "id": "b", "page": "p1" }],
            "liens": [{ "id": "l", "a": { "equipement": "a", "interface": "1" }, "b": { "equipement": "b" }, "nom": "Dorsale",
                "debit": 1000, "longueurM": 42.5, "points": [{ "x": 3, "y": 4 }] }] }"#,
    )
    .unwrap();
    let [link] = import.document.links() else {
        panic!("câble perdu");
    };
    assert_eq!(link.page, Some(ObjectId::new("p2")));
    assert_eq!(link.waypoints.len(), 1);
    assert_eq!(link.a.interface, Some(ObjectId::new("1")));
    let details = link.details.as_ref().unwrap();
    assert_eq!((&*details.name, details.length), ("Dorsale", Some(42.5)));
    assert!((0..2).all(|rank| import.document.on_page(rank).links().is_empty()));
    assert_eq!(import.count(Reason::CableToOtherPage), 0);
    comes_back(&import.document);
}

/// Une zone et un texte sont repris avec leur place ; une forme, une image et ce qui n'a pas de place se comptent.
#[test]
fn les_zones_et_les_notes_sont_reprises() {
    let import = read_all(
        r##"{ "format": 4, "pages": [{ "id": "p1" }, { "id": "p2" }], "equipements": [{ "id": "a" }],
            "groupes": [
                { "id": "z1", "page": "p2", "genre": "batiment", "nom": "Bâtiment\n A", "position": { "x": -100, "y": 20 },
                  "largeur": 300, "hauteur": 80, "couleur": "#a04020", "forme": "arrondi", "verrou": true },
                { "id": "z2", "page": "p2", "genre": "orbite", "position": { "x": 0, "y": 0 }, "largeur": 50, "hauteur": 50, "ombre": 3 },
                { "id": "z3", "position": { "x": 0 }, "largeur": 50, "hauteur": 50 },
                { "id": "z4", "position": { "x": 0, "y": 0 }, "largeur": -5, "hauteur": 50 }, 7],
            "annotations": [
                { "id": "n1", "page": "p1", "texte": " Accès \n\n de nuit ", "position": { "x": 5, "y": 6 }, "largeur": 200, "hauteur": 60, "angle": 15 },
                { "id": "n2", "page": "p9", "forme": "texte", "texte": "Rue", "position": { "x": 1, "y": 2 } },
                { "id": "n3", "forme": "fleche", "position": { "x": 1, "y": 2 } },
                { "id": "n4", "forme": "image", "position": { "x": 1, "y": 2 } },
                { "id": "n5", "texte": " ", "position": { "x": 1, "y": 2 } },
                { "id": "n6", "forme": "rectangle", "texte": "x", "position": { "x": 1, "y": 2 } }] }"##,
    )
    .unwrap();
    let [first, second] = import.document.areas() else {
        panic!("{:?}", import.document.areas());
    };
    assert_eq!(
        (&*first.name, first.kind, first.shape),
        ("Bâtiment A", AreaKind::Building, AreaShape::Rounded)
    );
    // Leur place est celle de leur centre.
    assert_eq!((first.position.x, first.position.y), (50.0, 60.0));
    assert_eq!(
        (first.size.width, first.size.height, first.locked),
        (300.0, 80.0, true)
    );
    assert!(first.color.is_some() && first.page == Some(ObjectId::new("p2")));
    assert_eq!(second.kind, AreaKind::Zone);
    let [note, text] = import.document.notes() else {
        panic!("{:?}", import.document.notes());
    };
    assert_eq!(
        (&*note.text, note.kind, note.angle),
        (" Accès\n\n de nuit", NoteKind::Note, 15.0)
    );
    assert_eq!((note.position.x, note.size.unwrap().width), (5.0, 200.0));
    assert_eq!((&*text.text, text.kind, text.size), ("Rue", NoteKind::Text, None));
    let told = |rank: usize| {
        let notes = import.pages[rank].report.notes().iter();
        notes.map(|note| (note.reason, note.count)).collect::<Vec<_>>()
    };
    assert_eq!(
        told(0),
        [
            (Reason::StrayObject, 1),
            (Reason::Zone, 3),
            (Reason::Drawing, 2),
            (Reason::Picture, 1),
            (Reason::FreeText, 1),
        ]
    );
    assert_eq!(
        told(1),
        [(Reason::UnreadValue, 1), (Reason::Details(Detailed::Areas), 1)]
    );
    assert_eq!(
        (
            import.pages[0].report.taken.notes,
            import.pages[1].report.taken.areas
        ),
        (2, 2)
    );
    comes_back(&import.document);
}

/// Tout ce que kyfRev note et que le schéma sait garder.
#[test]
fn l_inventaire_est_repris() {
    let long = "é".repeat(400);
    let import = read_all(&format!(
        r#"{{ "format": 4, "description": " Ligne 1\n Ligne 2 ", "equipements": [{{ "id": "a", "nomHote": "sw-1.exemple.test", "role": "Cœur", "statut": "maintenance",
            "criticite": "critique", "fabricant": "Lyrane", "reference": "LX-48", "serie": 12345, "inventaire": "INV-7", "site": "Nord",
            "salle": "S1", "baie": "B2", "positionRack": 12, "systeme": "LyOS 4", "contact": "Astreinte", "documentation": "fiche 12",
            "garantie": "2030", "passerelle": "192.0.2.254", "dns": ["192.0.2.53", "", "198.51.100.53"], "vrf": "PROD",
            "description": "{long}", "notes": "Un\nDeux", "tags": ["cœur", " ", "nord"], "proprietes": {{ "Lot": "A", "Vide": "", "U": 2 }},
            "membres": [{{ "numero": 1, "modele": "LX-48" }}, {{ "numero": 2, "nom": "Bas", "serie": "S2" }}], "referenceSecret": "coffre/42",
            "interfaces": [{{ "id": "1", "description": "Vers FW", "macs": ["00:00:5e:00:53:01"], "poe": "30 W", "vlan": {{ "voix": 20 }},
                "adresses": [{{ "adresse": "192.0.2.1", "prefixe": 24 }}, {{ "adresse": "2001:db8::1", "prefixe": 64 }}] }},
                {{ "id": "1.10", "parent": "1" }}] }}, {{ "id": "b" }}],
            "liens": [{{ "id": "l", "a": {{ "equipement": "a" }}, "b": {{ "equipement": "b" }}, "categorie": "OM4", "technologie": "10GBASE-SR",
                "supportPerso": "Gaine", "description": "Nord", "notes": "x", "statut": "prevu" }}],
            "vlans": [{{ "id": "v", "numero": 20, "usage": "voix", "sousReseaux": ["192.0.2.0/24"], "description": "Postes" }},
                {{ "id": "w", "numero": 21, "usage": "laboratoire" }}] }}"#
    ))
    .unwrap();
    let document = &import.document;
    assert_eq!(document.description(), "Ligne 1\nLigne 2");
    let device = &document.devices()[0];
    let own = device.details.as_ref().unwrap();
    assert_eq!(
        (own.status, own.criticality),
        (Status::Maintenance, Some(Criticality::Critical))
    );
    let texts = [
        &own.hostname,
        &own.role,
        &own.vendor,
        &own.model,
        &own.serial,
        &own.asset_tag,
        &own.site,
        &own.room,
        &own.rack,
        &own.rack_unit,
        &own.system,
        &own.contact,
        &own.documentation,
        &own.warranty,
        &own.gateway,
        &own.dns,
        &own.vrf,
    ];
    assert_eq!(
        texts.map(String::as_str),
        [
            "sw-1.exemple.test",
            "Cœur",
            "Lyrane",
            "LX-48",
            "12345",
            "INV-7",
            "Nord",
            "S1",
            "B2",
            "12",
            "LyOS 4",
            "Astreinte",
            "fiche 12",
            "2030",
            "192.0.2.254",
            "192.0.2.53, 198.51.100.53",
            "PROD",
        ]
    );
    assert_eq!((own.description.chars().count(), &*own.notes), (400, "Un\nDeux"));
    assert_eq!(own.tags, ["cœur", "nord"]);
    let named: Vec<_> = own
        .properties
        .iter()
        .map(|one| (&*one.name, &*one.value))
        .collect();
    assert_eq!(named, [("Lot", "A"), ("U", "2")]);
    let members: Vec<_> = own
        .members
        .iter()
        .map(|one| (&*one.name, &*one.model, &*one.serial))
        .collect();
    assert_eq!(members, [("Membre 1", "LX-48", ""), ("Bas", "", "S2")]);
    let port = &device.interfaces[0];
    assert_eq!(port.address.as_deref(), Some("192.0.2.1/24"));
    assert_eq!(port.vlans.as_ref().unwrap().voice, VlanId::new(20));
    let noted = port.details.as_ref().unwrap();
    assert_eq!((&*noted.description, &*noted.poe), ("Vers FW", "30 W"));
    assert_eq!(
        (&noted.macs[..], &noted.more_addresses[..]),
        (
            &["00:00:5e:00:53:01".to_owned()][..],
            &["2001:db8::1/64".to_owned()][..]
        )
    );
    let child = device.interfaces[1].details.as_ref().unwrap();
    assert_eq!(child.parent, Some(ObjectId::new("1")));
    let link = document.links()[0].details.as_ref().unwrap();
    assert_eq!(
        (&*link.category, &*link.technology, &*link.medium),
        ("OM4", "10GBASE-SR", "Gaine")
    );
    assert_eq!(
        (&*link.description, &*link.notes, link.status),
        ("Nord", "x", Status::Planned)
    );
    let vlans: Vec<_> = document
        .vlans()
        .iter()
        .map(|vlan| vlan.details.as_ref().unwrap())
        .collect();
    assert_eq!((&*vlans[0].usage, &*vlans[1].usage), ("voice", "laboratoire"));
    assert_eq!(
        (&vlans[0].subnets[..], &*vlans[0].description),
        (&["192.0.2.0/24".to_owned()][..], "Postes")
    );
    // Seule la référence d'un secret reste au fichier, et sa valeur ne se dit pas.
    let notes = import.pages[0].report.notes();
    let [note] = notes else { panic!("{notes:?}") };
    assert_eq!(note.reason, Reason::Details(Detailed::Devices));
    assert_eq!(note.items[0].text, "référence d'un secret");
    assert_eq!(import.apart.notes(), []);
    assert!(!format!("{:?}", document.devices()).contains("coffre/42"));
    comes_back(document);
}

/// Un texte trop long, une liste trop longue et un mot inconnu n'arrêtent rien, et se disent.
#[test]
fn un_inventaire_trop_long_se_coupe() {
    let long = "x".repeat(5_000);
    let tags = (0..30)
        .map(|rank| format!(r#""t{rank}""#))
        .collect::<Vec<_>>()
        .join(",");
    let named = (0..150)
        .map(|rank| format!(r#""p{rank}": "v""#))
        .collect::<Vec<_>>()
        .join(",");
    let addresses = vec![r#"{ "adresse": "192.0.2.1" }"#; 30].join(",");
    let import = read_all(&format!(
        r#"{{ "format": 4, "equipements": [{{ "id": "a", "notes": "{long}", "role": "{long}", "tags": [{tags}], "proprietes": {{ {named} }},
            "statut": "rêveur", "interfaces": [{{ "id": "1", "adresses": [{addresses}], "parent": 5 }}] }}] }}"#
    ))
    .unwrap();
    let own = import.document.devices()[0].details.as_ref().unwrap();
    assert_eq!((own.notes.len(), own.role.len()), (MAX_LONG_DETAIL, 300));
    assert_eq!((own.tags.len(), own.properties.len()), (20, 100));
    let report = &import.pages[0].report;
    assert_eq!(report.count(Reason::ShortenedText), 2);
    assert_eq!(report.count(Reason::ShortenedList), 3);
    assert_eq!(report.count(Reason::UnreadValue), 1);
    comes_back(&import.document);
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
        (r#""referenceSecret": "x""#, device, "référence d'un secret"),
        (
            r#""detail": "x", "poeBudgetW": 300"#,
            device,
            "description, budget PoE",
        ),
        (
            r#""gestion": { "adresse": "192.0.2.1", "vlan": 7 }"#,
            device,
            "accès de gestion",
        ),
        (r#""nouveaute": 3"#, device, "autre information"),
        (
            r#""interfaces": [{ "id": "1", "vlan": { "pvid": 5 } }]"#,
            port,
            "PVID",
        ),
        (
            r#""interfaces": [{ "id": "1", "connecteur": "LC" }]"#,
            port,
            "connecteur",
        ),
        (r#""interfaces": [{ "id": "1", "oper": "up" }]"#, port, "état"),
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

/// Un agrégat est sur chaque page de son équipement. Il ne se compte qu'une fois, et ses ports perdus ne se taisent pas.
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
        assert!(import.shared.is_empty(), "{empty}");
    }
    assert!(with(r#"["1", "2"]"#).shared.is_empty());
    let import = with(r#"["1", "9", "1", 4]"#);
    assert_eq!(import.document.aggregates()[0].members.len(), 1);
    assert_eq!(import.shared[0].report.count(Reason::LostMember), 3);
}

/// Vingt mille agrégats de ports inconnus, sur un équipement de deux cents pages et de quatre mille ports : chacun ne s'examine qu'une fois,
/// et sans relire les ports de son équipement. Les relire prenait plus d'une minute.
#[test]
fn des_agregats_vides_se_lisent_vite() {
    let list =
        |count: usize, write: &dyn Fn(usize) -> String| (0..count).map(write).collect::<Vec<_>>().join(",");
    let pages = list(MAX_PAGES, &|rank| format!(r#"{{ "id": "p{rank}" }}"#));
    let spots = list(MAX_PAGES, &|rank| format!(r#"{{ "page": "p{rank}" }}"#));
    let members = list(64, &|rank| format!(r#""x{rank}""#));
    let ports = list(4_000, &|rank| format!(r#"{{ "id": "{rank}" }}"#));
    let aggregates = list(MAX_OBJECTS, &|rank| {
        format!(r#"{{ "id": "g{rank}", "equipement": "a", "membres": [{members}] }}"#)
    });
    let json = format!(
        r#"{{ "format": 4, "pages": [{pages}], "agregats": [{aggregates}],
            "equipements": [{{ "id": "a", "ailleurs": [{spots}], "interfaces": [{ports}] }}] }}"#
    );
    // Le temps après la dernière page, face à celui de tout ce qui précède : le même poste sert de mesure aux deux.
    let start = std::time::Instant::now();
    let mut last = start.elapsed();
    let import = read_with(json.as_bytes(), |_| {
        last = start.elapsed();
        true
    })
    .unwrap();
    let after = start.elapsed() - last;
    assert_eq!(import.apart.count(Reason::EmptyAggregate), MAX_OBJECTS);
    // La fin relit aussi tout le fichier.
    assert!(after < last * 10, "{last:?}, puis {after:?}");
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
    assert!(import.pages.iter().all(|page| page.report.notes().is_empty()));
    assert!(import.shared.is_empty() && import.document.links().is_empty());
}

/// Six cent mille ports : ceux de trop ne sont pas gardés, et ne prennent aucune place.
#[test]
fn ce_qui_est_de_trop_ne_prend_pas_de_place() {
    let list =
        |count: usize, write: &dyn Fn(usize) -> String| (0..count).map(write).collect::<Vec<_>>().join(",");
    let ports = list(4_000, &|rank| format!(r#"{{"id":"{rank}"}}"#));
    let devices = list(150, &|rank| {
        format!(r#"{{ "id": "e{rank}", "interfaces": [{ports}] }}"#)
    });
    let import = read_all(&format!(r#"{{ "format": 4, "equipements": [{devices}] }}"#)).unwrap();
    let devices = import.document.devices().iter();
    let (kept, held) = devices.fold((0, 0), |(kept, held), device| {
        let ports = &device.interfaces;
        (kept + ports.len(), held + ports.capacity())
    });
    assert_eq!(kept, MAX_ALL_INTERFACES);
    assert_eq!(held, kept);
    assert_eq!(import.count(Reason::ExtraPort), 600_000 - MAX_ALL_INTERFACES);

    // Un agrégat de soixante-quatre ports, dont un seul existe.
    let members = list(64, &|_| r#""1""#.to_owned());
    let import = read_all(&format!(
        r#"{{ "format": 4, "equipements": [{{ "id": "a", "interfaces": [{ports}] }}],
            "agregats": [{{ "id": "g", "equipement": "a", "membres": [{members}] }}] }}"#
    ))
    .unwrap();
    let members = &import.document.aggregates()[0].members;
    assert_eq!((members.len(), members.capacity()), (1, 1));
}

/// Un modèle n'a rien d'autre qu'une page : c'est le même dessin que celui de [`super::super::read`], avec l'inventaire en plus.
#[test]
fn les_modeles_se_lisent_pareil() {
    for bytes in SAMPLES {
        let import = read_with(bytes, |_| true).unwrap();
        let first = super::super::read(bytes).unwrap();
        let plain = |document: &Document| {
            let mut devices = document.devices().to_vec();
            for device in &mut devices {
                device.details = None;
                for port in &mut device.interfaces {
                    port.details = None;
                    port.vlans.iter_mut().for_each(|vlans| vlans.voice = None);
                }
            }
            let mut links = document.links().to_vec();
            links.iter_mut().for_each(|link| link.details = None);
            (devices, links, document.labels(), document.cabling())
        };
        assert!(plain(&import.document) == plain(&first.document));
        comes_back(&import.document);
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
    assert_eq!(
        import.document.links()[0].details.as_ref().unwrap().name,
        "Lien 7"
    );
    assert!(first.report.entries().len() >= 12, "{:?}", first.report);
    for (omission, number) in first.report.entries() {
        // Le nom d'un câble est repris.
        if *omission != Omission::CableNames {
            let told = reason(*omission).unwrap();
            assert_eq!(import.count(told), *number, "{omission:?}");
        }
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
        comes_back(&import.document);
        let x = |rank: usize| import.document.on_page(rank).links()[0].waypoints[0].x;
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

/// Un petit fichier peut poser chaque équipement sur chaque page : leurs places se comptent toutes ensemble.
#[test]
fn trop_de_presences_sont_refusees() {
    let pages: Vec<_> = (0..MAX_PAGES)
        .map(|rank| format!(r#"{{ "id": "p{rank}" }}"#))
        .collect();
    let spots: Vec<_> = (0..MAX_PAGES)
        .map(|rank| format!(r#"{{ "page": "p{rank}" }}"#))
        .collect();
    let (pages, spots) = (pages.join(","), spots.join(","));
    let devices: Vec<_> = (0..501)
        .map(|rank| format!(r#"{{ "id": "e{rank}", "ailleurs": [{spots}] }}"#))
        .collect();
    let json = format!(
        r#"{{ "format": 4, "pages": [{pages}], "equipements": [{}] }}"#,
        devices.join(",")
    );
    let refused = ImportError::Model(ModelError::TooMany(Counted::Presences));
    assert!(read_all(&json).is_err_and(|error| error == refused));
    // Vingt mille câbles sans tracé sur deux cents pages, eux, se lisent : ils n'y prennent rien.
    let links: Vec<_> = (0..MAX_OBJECTS)
        .map(|rank| {
            format!(r#"{{ "id": "l{rank}", "a": {{ "equipement": "e0" }}, "b": {{ "equipement": "e1" }} }}"#)
        })
        .collect();
    let json = format!(
        r#"{{ "format": 4, "pages": [{pages}], "equipements": [{}], "liens": [{}] }}"#,
        devices[..2].join(","),
        links.join(",")
    );
    let import = read_all(&json).unwrap();
    assert_eq!(import.document.links().len(), MAX_OBJECTS);
    assert_eq!(import.pages[MAX_PAGES - 1].report.taken.links, MAX_OBJECTS);
}

/// Deux câbles sur toutes les pages, avec un tracé chacun partout : le tracé de trop se dit, et rien n'est refusé.
#[test]
fn les_traces_sont_bornes() {
    let list =
        |count: usize, write: &dyn Fn(usize) -> String| (0..count).map(write).collect::<Vec<_>>().join(",");
    let pages = list(MAX_PAGES, &|rank| format!(r#"{{ "id": "p{rank}" }}"#));
    let spots = list(MAX_PAGES, &|rank| format!(r#"{{ "page": "p{rank}" }}"#));
    let traces = list(MAX_PAGES, &|rank| {
        format!(r#"{{ "page": "p{rank}", "courbure": 9 }}"#)
    });
    let links = list(510, &|rank| {
        format!(
            r#"{{ "id": "l{rank}", "a": {{ "equipement": "a" }}, "b": {{ "equipement": "b" }}, "pageDuTrace": "p0", "ailleurs": [{traces}] }}"#
        )
    });
    let json = format!(
        r#"{{ "format": 4, "pages": [{pages}], "liens": [{links}],
            "equipements": [{{ "id": "a", "ailleurs": [{spots}] }}, {{ "id": "b", "ailleurs": [{spots}] }}] }}"#
    );
    let import = read_all(&json).unwrap();
    let kept: usize = import
        .document
        .links()
        .iter()
        .map(|link| link.elsewhere.len())
        .sum();
    assert_eq!(kept, MAX_TRACES);
    assert_eq!(import.shared[0].report.count(Reason::ShortenedRoute), 8);
    assert!(import.document.size() < 64 * 1024 * 1024);
}

#[test]
fn une_imbrication_sans_fin_est_refusee() {
    let deep = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
    let with = |key: &str| format!(r#"{{ "format": 4, "equipements": [{{ "id": "a", "{key}": {deep} }}] }}"#);
    for key in ["nouveaute", "membres"] {
        assert_eq!(code(&with(key)), "XCH-002", "{key}");
    }
    // Là où une seule valeur est attendue, elle est illisible, ou le fichier est refusé. Rien d'autre.
    for key in ["proprietes", "dns", "tags", "notes"] {
        match read_all(&with(key)) {
            Ok(import) => assert_eq!(import.count(Reason::UnreadValue), 1, "{key}"),
            Err(error) => assert_eq!(error.code(), "XCH-002", "{key}"),
        }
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
        [(1, 3, "Rez".to_owned(), 0), (2, 3, "Page 2".to_owned(), 2)]
    );
}
