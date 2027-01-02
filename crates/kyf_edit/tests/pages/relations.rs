//! Les relations : en noter une, la changer, la retirer, et ce qu'elles deviennent avec leurs équipements.

use crate::drawn::furnished;
use crate::{at, id, ids, on, one, pages, sheet, three};
use kyf_edit::{Clip, Command, Counted, Ids, PageCommand, Refusal, Related, RelationSetting, plan};
use kyf_model::{
    Document, MAX_OBJECTS, MAX_RELATION_NAME, ObjectId, Position, Relation, RelationKind, Status,
};
use std::sync::Arc;

fn relate(a: &str, b: &str, kind: RelationKind, name: &str) -> Command {
    Command::Relate {
        a: id(a),
        b: id(b),
        kind,
        name: name.to_owned(),
    }
}

fn set(relation: &ObjectId, setting: RelationSetting) -> Command {
    Command::SetRelation {
        relation: relation.clone(),
        setting,
    }
}

fn refusal(document: &Document, command: &Command) -> Refusal {
    let mut ids = Ids::seeded(1);
    let refusal = plan(document, command, &mut ids).unwrap_err();
    assert_eq!(format!("{ids:?}"), format!("{:?}", Ids::seeded(1)));
    refusal
}

/// Ce que disent ses relations : « a b Vpn nom ».
fn told(document: &Document) -> Vec<String> {
    let all = document.relations().iter();
    all.map(|own| {
        format!("{} {} {:?} {}", own.a, own.b, own.kind, own.name)
            .trim_end()
            .to_owned()
    })
    .collect()
}

#[test]
fn une_relation_se_note_et_se_change() {
    let (noted, done) = on(
        &one(),
        0,
        &relate("a", "b", RelationKind::Dependency, "  SQL\u{200b}\n1 "),
    );
    assert_eq!(told(&noted), ["a b Dependency SQL 1"]);
    let own = &noted.relations()[0];
    assert_eq!((own.status, own.page.as_ref()), (Status::Active, None));
    assert_eq!(
        done.report.related,
        Some(Related {
            id: own.id.clone(),
            kind: RelationKind::Dependency,
            devices: ["A".into(), "B".into()],
            name: "SQL 1".into(),
        })
    );
    // Aucun port n'est pris.
    assert_eq!((noted.devices(), noted.links()), (one().devices(), one().links()));
    let steps = [
        (RelationSetting::Turned, "b a Dependency SQL 1"),
        (RelationSetting::Kind(RelationKind::Storage), "b a Storage SQL 1"),
        (
            RelationSetting::Name("Archives".to_owned()),
            "b a Storage Archives",
        ),
        (RelationSetting::Name(" ".to_owned()), "b a Storage"),
    ];
    let mut document = noted.clone();
    for (setting, wanted) in steps {
        document = on(&document, 0, &set(&own.id, setting)).0;
        assert_eq!(told(&document), [wanted]);
    }
    let (planned, done) = on(
        &document,
        0,
        &set(&own.id, RelationSetting::Status(Status::Planned)),
    );
    assert_eq!(planned.relations()[0].status, Status::Planned);
    assert_eq!(
        done.report.related.unwrap().devices,
        ["B".to_owned(), "A".to_owned()]
    );
    // La même chose : rien.
    for same in [
        RelationSetting::Status(Status::Planned),
        RelationSetting::Name(String::new()),
        RelationSetting::Kind(RelationKind::Storage),
    ] {
        assert!(on(&planned, 0, &set(&own.id, same)).1.patch.is_empty());
    }
}

#[test]
fn une_relation_impossible_est_refusee() {
    let (document, _) = on(&one(), 0, &relate("a", "b", RelationKind::Dependency, "SQL"));
    let own = document.relations()[0].id.clone();
    let taken = |document: &Document, command: &Command| match refusal(document, command) {
        Refusal::RelationTaken(own) => own.id,
        other => panic!("{other}"),
    };
    let itself = refusal(&document, &relate("a", "a", RelationKind::Vpn, ""));
    assert_eq!((&itself, itself.code()), (&Refusal::SelfRelation, "EDT-055"));
    assert_eq!(
        taken(&document, &relate("a", "b", RelationKind::Dependency, " SQL ")),
        own
    );
    assert_eq!(
        refusal(&document, &relate("a", "z", RelationKind::Vpn, "")),
        Refusal::UnknownObject(id("z"))
    );
    let long = "é".repeat(MAX_RELATION_NAME + 1);
    for command in [
        relate("a", "b", RelationKind::Dependency, &long),
        set(&own, RelationSetting::Name(long.clone())),
    ] {
        assert_eq!(refusal(&document, &command), Refusal::RelationNameTooLong);
    }
    // Un câble n'est pas une relation, et une relation partie n'en est plus une.
    for absent in ["ab", "z"] {
        let absent = id(absent);
        assert_eq!(
            refusal(&document, &set(&absent, RelationSetting::Turned)),
            Refusal::UnknownObject(absent)
        );
    }
    // Un autre nom, une autre sorte ou l'autre sens : une autre relation.
    let others = [
        relate("a", "b", RelationKind::Dependency, ""),
        relate("a", "b", RelationKind::Storage, "SQL"),
        relate("b", "a", RelationKind::Dependency, "SQL"),
        relate("a", "b", RelationKind::Vpn, ""),
    ];
    let all = others
        .iter()
        .fold(document, |document, command| on(&document, 0, command).0);
    assert_eq!(all.relations().len(), 5);
    // Un tunnel n'a pas de sens : celui-ci y est déjà.
    let tunnel = all.relations()[4].id.clone();
    assert_eq!(taken(&all, &relate("b", "a", RelationKind::Vpn, "")), tunnel);
    // La changer ne la rend pas non plus pareille à une autre.
    assert_eq!(
        taken(&all, &set(&own, RelationSetting::Turned)),
        all.relations()[3].id
    );
    assert_eq!(
        taken(&all, &set(&own, RelationSetting::Name(String::new()))),
        all.relations()[1].id
    );
    assert_eq!(
        taken(&all, &set(&own, RelationSetting::Kind(RelationKind::Storage))),
        all.relations()[2].id
    );
}

/// Un fichier peut avoir deux relations pareilles, ou une vers soi-même : leur état se change quand même, et elles se retirent.
#[test]
fn ce_qu_un_fichier_a_deja_se_regle() {
    let own = |name: &str, b: &str| Relation::new(id(name), RelationKind::Vpn, id("a"), id(b));
    let document = one()
        .with_relations(vec![own("r1", "b"), own("r2", "b"), own("r3", "a")])
        .unwrap();
    for relation in ["r1", "r3"] {
        let (next, _) = on(
            &document,
            0,
            &set(&id(relation), RelationSetting::Status(Status::Down)),
        );
        assert_ne!(next, document);
    }
    let (next, done) = on(
        &document,
        0,
        &Command::Delete {
            objects: ids("r1 r3"),
        },
    );
    assert_eq!(next.relations(), &document.relations()[1..2]);
    assert_eq!((done.report.relations.len(), done.report.devices.len()), (2, 0));
}

#[test]
fn supprimer_un_equipement_compte_ses_relations() {
    let document = furnished(three(), true);
    let erase = PageCommand::Erase { objects: ids("a") };
    let (_, done) = on(&document, 0, &Command::Pages(erase));
    let gone: Vec<&str> = done.report.relations.iter().map(|own| own.id.as_str()).collect();
    assert_eq!(gone, ["r1", "r2"]);
    assert_eq!(done.report.relations[1].devices, ["C".to_owned(), "A".to_owned()]);
    // Une relation choisie part du schéma, seule.
    let (next, done) = on(&document, 1, &Command::Delete { objects: ids("r1") });
    assert_eq!((next.relations().len(), done.report.relations.len()), (2, 1));
    assert_eq!(next.devices(), document.devices());
}

#[test]
fn une_copie_a_les_relations_entre_ses_equipements() {
    let document = furnished(three(), true);
    // « a » et « b » : leur relation. Celle de « a » avec « c » reste à l'original.
    let (next, _) = on(&document, 1, &Command::Duplicate { objects: ids("a b") });
    assert_eq!(next.relations().len(), 4);
    let (old, new) = (&document.relations()[0], &next.relations()[3]);
    let copies: Vec<&ObjectId> = next.devices()[4..].iter().map(|own| &own.id).collect();
    assert_eq!([&new.a, &new.b], copies[..]);
    assert_eq!(
        (new.kind, &new.page, new.elsewhere.len()),
        (old.kind, &Some(id("p2")), 0)
    );
    // Le tracé vient de la page regardée, et suit la copie.
    let by = Position {
        x: next.devices()[4].position.x - 10.0,
        y: next.devices()[4].position.y - 200.0,
    };
    let wanted: Vec<Position> = [2.0, 3.0]
        .map(|at| Position {
            x: at + by.x,
            y: at + by.y,
        })
        .to_vec();
    assert_eq!(new.waypoints, wanted);
    // Collée ailleurs, la même.
    let clip = Clip::copy(&document, &ids("a b")).unwrap().unwrap();
    let paste = Command::Paste {
        clip: Arc::new(clip),
        by: at(0.0, 0.0),
    };
    let (other, _) = on(&one(), 0, &paste);
    assert_eq!(
        (other.relations().len(), other.relations()[0].page.as_ref()),
        (1, None)
    );
}

/// Les points d'une relation suivent ses deux équipements, sur cette page seulement, comme ceux d'un câble.
#[test]
fn deplacer_les_deux_bouts_emporte_le_trace() {
    let document = furnished(three(), true);
    let shift = |objects: &str| Command::Move {
        objects: ids(objects),
        by: at(10.0, 5.0),
    };
    let (next, _) = on(&document, 1, &shift("a b"));
    let own = &next.relations()[0];
    assert_eq!(own.waypoints, document.relations()[0].waypoints);
    assert_eq!(own.elsewhere[0].waypoints, [at(12.0, 7.0), at(13.0, 8.0)]);
    let (next, _) = on(&document, 0, &shift("a b"));
    assert_eq!(next.relations()[0].waypoints, [at(11.0, 6.0)]);
    let (next, _) = on(&document, 0, &shift("a"));
    assert_eq!(next.relations(), document.relations());
}

#[test]
fn une_relation_arrive_sur_la_page_regardee() {
    let (next, _) = on(&three(), 1, &relate("a", "b", RelationKind::Vpn, ""));
    assert_eq!(next.relations()[0].page, Some(id("p2")));
    // Elle se montre partout où sont ses deux bouts.
    let on_page = |page: &str| sheet(&next, page).relations().len();
    assert_eq!([on_page("p1"), on_page("p2"), on_page("p3")], [1, 1, 0]);
    // Entre deux pages, elle se note aussi.
    assert_eq!(
        on(&three(), 1, &relate("c", "d", RelationKind::Vpn, ""))
            .0
            .relations()
            .len(),
        1
    );
}

#[test]
fn un_schema_plein_ne_prend_plus_de_relation() {
    let own = |rank: usize| Relation::new(id(&format!("r{rank}")), RelationKind::Vpn, id("a"), id("a"));
    let full = one().with_relations((0..MAX_OBJECTS).map(own).collect()).unwrap();
    let most = Refusal::TooMany {
        what: Counted::Relations,
        most: MAX_OBJECTS,
    };
    assert_eq!(refusal(&full, &relate("a", "b", RelationKind::Vpn, "")), most);
    assert_eq!(refusal(&full, &Command::Duplicate { objects: ids("a") }), most);
    // Une page de plus montre les mêmes, sans en ajouter.
    let (next, _) = pages(&full, PageCommand::Duplicate { page: 0 });
    assert_eq!(next.relations().len(), MAX_OBJECTS);
}

/// Ranger garde les coudes d'une relation dont les deux bouts bougent d'autant, et compte celles qui les perdent. Une droite ne compte pas.
#[test]
fn ranger_compte_les_relations_qui_perdent_leurs_coudes() {
    let bent = |name: &str, points: &[Position]| Relation {
        waypoints: points.to_vec(),
        ..Relation::new(id(name), RelationKind::Dependency, id("a"), id("b"))
    };
    let all = vec![bent("pliee", &[at(40.0, 50.0)]), bent("droite", &[])];
    let start = one().with_relations(all).unwrap();
    let place = |name: &str| start.device(&id(name)).unwrap().position;
    let (a, b) = (place("a"), place("b"));
    let by = |place: Position, x: f64| at(place.x + x, place.y);
    for (to_b, lost, kept) in [
        (by(b, 20.0), 0, vec![at(60.0, 50.0)]),
        (by(b, 90.0), 1, Vec::new()),
    ] {
        let places = Command::Place {
            page: None,
            places: vec![(id("a"), by(a, 20.0)), (id("b"), to_b)],
            areas: Vec::new(),
            notes: Vec::new(),
            shape: None,
        };
        let (after, done) = on(&start, 0, &places);
        assert_eq!(done.report.retraced_relations, lost);
        assert_eq!(after.relations()[0].waypoints, kept);
    }
}
