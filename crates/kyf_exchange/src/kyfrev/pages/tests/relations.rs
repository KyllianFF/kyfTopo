//! Les relations d'un schéma de kyfRev.

use super::*;
use kyf_model::{MAX_ALL_WAYPOINTS, MAX_RELATION_NAME, MAX_WAYPOINTS, RelationKind, Status};

const TWO: &str = r#""format": 4, "pages": [{ "id": "p1" }, { "id": "p2" }, { "id": "p3" }], "equipements": [
    { "id": "a", "page": "p1", "ailleurs": [{ "page": "p2" }] },
    { "id": "b", "page": "p2", "ailleurs": [{ "page": "p1" }] },
    { "id": "c", "page": "p3" }]"#;

fn with(relations: &str) -> drawio::Import {
    read_all(&format!(r#"{{ {TWO}, "relations": [{relations}] }}"#)).unwrap()
}

fn all(import: &drawio::Import) -> usize {
    import.count(Reason::Relation)
}

/// Une relation est reprise avec sa sorte, son sens, son nom, son état et ses points, sur la page qu'elle dit.
#[test]
fn une_relation_est_reprise() {
    let import = with(
        r#"{ "id": "r1", "genre": "flux", "de": "b", "vers": "a", "nom": " Sauvegarde ", "statut": "prevu", "proprietes": {}, "points": [{ "x": 5, "y": 6 }] },
           { "id": "r2", "genre": "haute-disponibilite", "de": "a", "vers": "b", "statut": "actif", "pageDuTrace": "p2" },
           { "id": "r3", "genre": "tunnel", "de": "a", "vers": "c" }"#,
    );
    let document = &import.document;
    let [flow, pair, tunnel] = document.relations() else {
        panic!("{:?}", document.relations());
    };
    assert_eq!((flow.id.as_str(), flow.kind), ("r1", RelationKind::DataFlow));
    assert_eq!((flow.a.as_str(), flow.b.as_str()), ("b", "a"));
    assert_eq!((flow.name.as_str(), flow.status), ("Sauvegarde", Status::Planned));
    assert_eq!((flow.waypoints[0].x, flow.waypoints[0].y), (5.0, 6.0));
    assert_eq!(flow.page, Some(ObjectId::new("p1")));
    assert_eq!(pair.kind, RelationKind::HighAvailability);
    assert_eq!(
        (pair.page.clone(), pair.status),
        (Some(ObjectId::new("p2")), Status::Active)
    );
    // Ses deux équipements ne sont jamais ensemble : elle est reprise, et se voit en renvoi.
    assert_eq!(
        (tunnel.kind, tunnel.page.clone()),
        (RelationKind::Vpn, Some(ObjectId::new("p1")))
    );
    assert_eq!(all(&import), 0);
    assert!(import.apart.notes().is_empty(), "{:?}", import.apart);
    let counts = import.pages.iter().map(|page| page.report.taken.relations);
    assert_eq!(counts.collect::<Vec<_>>(), [2, 2, 0]);
    assert_eq!(import.taken().relations, 3);
    // Elle n'est jamais un câble.
    assert!(document.links().is_empty());
    comes_back(document);
}

/// Un genre inconnu ne se devine pas, et une relation sans ses deux équipements ne mène nulle part : elles se comptent.
#[test]
fn ce_qui_ne_se_reprend_pas_se_compte() {
    let import = with(
        r#"{ "id": "r1", "genre": "orbite", "de": "a", "vers": "b" }, { "id": "r2", "de": "a", "vers": "b" },
           { "id": "r3", "genre": "flux", "de": "a", "vers": "perdu" }, { "id": "r4", "genre": "flux", "de": "a" },
           { "id": "r5", "genre": "flux", "de": "c", "vers": "c" }, 12, null"#,
    );
    assert!(import.document.relations().is_empty());
    assert_eq!(all(&import), 7);
    assert_eq!(import.pages[2].report.count(Reason::Relation), 1);
    assert_eq!(import.apart.count(Reason::Relation), 4);
    for odd in [r#""relations": "non""#, r#""relations": { "id": "r" }"#] {
        let import = read_all(&format!("{{ {TWO}, {odd} }}")).unwrap();
        assert_eq!(all(&import), 1, "{odd}");
    }
}

/// Un identifiant déjà pris, un nom trop long ou un état inconnu n'empêchent pas de la reprendre.
#[test]
fn une_relation_abimee_se_reprend_et_se_dit() {
    let long = "é".repeat(MAX_RELATION_NAME + 5);
    let import = with(&format!(
        r#"{{ "id": "a", "genre": "flux", "de": "a", "vers": "c", "nom": "{long}", "statut": "perdu", "points": [{{ "x": "non", "y": 1 }}] }},
           {{ "genre": "tunnel", "de": "a", "vers": "c", "pageDuTrace": "ailleurs", "proprietes": {{ "cle": "secret-42" }} }}"#
    ));
    let [one, two] = import.document.relations() else {
        panic!("{:?}", import.document.relations());
    };
    assert_eq!((one.id.as_str(), two.id.as_str()), ("relation-1", "relation-2"));
    assert_eq!(one.name.chars().count(), MAX_RELATION_NAME);
    assert!(one.waypoints.is_empty());
    let report = &import.pages[0].report;
    for (reason, count) in [
        (Reason::ShortenedText, 1),
        (Reason::UnreadValue, 1),
        (Reason::ShortenedRoute, 1),
        (Reason::StrayObject, 1),
        (Reason::Details(Detailed::Relations), 1),
    ] {
        assert_eq!(report.count(reason), count, "{reason:?}");
    }
    assert!(!format!("{report:?}").contains("secret-42"));
    comes_back(&import.document);
}

/// Les points de passage se partagent avec ceux des câbles : au-delà, la relation reste, sans tracé.
#[test]
fn trop_de_points_laissent_la_relation() {
    let points = vec![r#"{"x":1,"y":2}"#; MAX_WAYPOINTS].join(",");
    let one = format!(r#"{{ "genre": "flux", "de": "a", "vers": "b", "points": [{points}] }}"#);
    let number = MAX_ALL_WAYPOINTS / MAX_WAYPOINTS + 1;
    let import = with(&vec![one; number].join(","));
    assert_eq!(import.document.relations().len(), number);
    assert!(import.document.waypoint_count() <= MAX_ALL_WAYPOINTS);
    assert!(import.count(Reason::ShortenedRoute) >= 1);
}

/// Au format 1, un tunnel et une liaison à une borne sont écrits comme des câbles, et deviennent des relations.
#[test]
fn le_format_1_a_ses_relations() {
    let import = read_all(
        r#"{ "version": 1, "equipements": [{ "id": "1", "type": "routeur", "x": 0, "y": 0 }, { "id": "2", "type": "point-acces", "x": 200, "y": 0 }],
            "liens": [{ "de": "1", "vers": "2", "style": "vpn", "libelle": "Agence" }, { "de": "2", "vers": "1", "style": "sans-fil" },
                      { "de": "1", "vers": "2", "style": "filaire" }] }"#,
    )
    .unwrap();
    let document = &import.document;
    let own = document.relations().iter();
    let own: Vec<_> = own
        .map(|own| (own.kind, own.a.as_str(), own.name.as_str()))
        .collect();
    assert_eq!(
        own,
        [(RelationKind::Vpn, "1", "Agence"), (RelationKind::Wifi, "2", "")]
    );
    assert_eq!((document.links().len(), all(&import)), (1, 0));
    assert_eq!(import.pages[0].report.taken.relations, 2);
}

/// Un équipement peut porter le nom que l'on donnerait à un câble ou à une relation : le fichier s'ouvre quand même.
#[test]
fn un_equipement_peut_porter_l_identifiant_d_une_liaison() {
    let import = read_all(
        r#"{ "version": 1,
            "equipements": [
                { "id": "relation-0", "type": "routeur" }, { "id": "lien-1", "type": "routeur" }
            ],
            "liens": [
                { "de": "relation-0", "vers": "lien-1", "style": "vpn" },
                { "de": "relation-0", "vers": "lien-1" }
            ] }"#,
    )
    .unwrap();
    let document = &import.document;
    assert_eq!((document.relations().len(), document.links().len()), (1, 1));
    assert_eq!(document.relations()[0].a, ObjectId::new("relation-0"));
}
