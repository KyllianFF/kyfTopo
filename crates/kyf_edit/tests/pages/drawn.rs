//! Les zones, les notes et les relations suivent leur page.

use crate::{at, id, ids, on, one, pages, sheet, three};
use kyf_edit::{Command, Ids, PageCommand, Refusal, plan_on};
use kyf_model::{
    Area, Counted, Course, Document, Extent, MAX_OBJECTS, Note, NoteKind, ObjectId, Relation, RelationKind,
};

fn area(name: &str, page: Option<&str>) -> Area {
    let size = Extent {
        width: 200.0,
        height: 90.0,
    };
    Area {
        name: name.to_uppercase(),
        page: page.map(id),
        group: Some(id("g")),
        ..Area::new(id(name), at(5.0, 5.0), size)
    }
}

fn note(name: &str, page: Option<&str>) -> Note {
    Note {
        page: page.map(id),
        ..Note::new(id(name), NoteKind::Info, name, at(9.0, 9.0))
    }
}

fn relation(name: &str, [a, b]: [&str; 2], page: Option<&str>) -> Relation {
    Relation {
        page: page.map(id),
        ..Relation::new(id(name), RelationKind::Hosting, id(a), id(b))
    }
}

/// Ce schéma, avec des zones, des notes et des relations. `pages` : vrai s'il en a trois.
pub fn furnished(document: Document, has_pages: bool) -> Document {
    let second = has_pages.then_some("p2");
    let mut hosts = relation("r1", ["a", "b"], None);
    hosts.waypoints = vec![at(1.0, 1.0)];
    let mut relations = vec![hosts];
    if has_pages {
        relations[0].elsewhere = vec![Course {
            page: id("p2"),
            waypoints: vec![at(2.0, 2.0), at(3.0, 3.0)],
        }];
        relations.push(relation("r2", ["c", "a"], Some("p3")));
        relations.push(relation("r3", ["d", "d"], Some("p2")));
    }
    document
        .with_areas(vec![area("z1", None), area("z2", second)])
        .and_then(|document| document.with_notes(vec![note("n1", second), note("n2", None)]))
        .and_then(|document| document.with_relations(relations))
        .unwrap()
}

fn names(document: &Document) -> String {
    let areas = document.areas().iter().map(|own| own.name.to_lowercase());
    let notes = document.notes().iter().map(|own| own.text.clone());
    let relations = document.relations().iter().map(|own| own.id.as_str().to_owned());
    areas.chain(notes).chain(relations).collect::<Vec<_>>().join(" ")
}

#[test]
fn supprimer_un_equipement_retire_ses_relations() {
    let bare = furnished(one(), false);
    let (next, _) = on(&bare, 0, &Command::Delete { objects: ids("b") });
    assert_eq!(names(&next), "z1 z2 n1 n2");
    // Retiré d'une page, il est encore ailleurs : sa relation y reste, et garde ses points.
    let document = furnished(three(), true);
    let (next, _) = on(&document, 1, &Command::Delete { objects: ids("b") });
    assert_eq!(next.relations(), document.relations());
    let erase = PageCommand::Erase { objects: ids("a") };
    assert_eq!(names(&pages(&document, erase).0), "z1 z2 n1 n2 r3");
}

#[test]
fn dupliquer_une_page_double_ses_zones_et_ses_notes() {
    let document = furnished(three(), true);
    let (next, paged) = pages(&document, PageCommand::Duplicate { page: 1 });
    let new = paged.new.unwrap();
    let (old, copy) = (sheet(&next, "p2"), sheet(&next, new.as_str()));
    assert_eq!(
        (names(&old), names(&copy)),
        ("z2 n1 r1 r3".into(), "z2 n1 r1 r3".into())
    );
    // La zone et la note sont d'autres objets ; les relations, les mêmes.
    assert_ne!(old.areas()[0].id, copy.areas()[0].id);
    assert_ne!(old.notes()[0].id, copy.notes()[0].id);
    assert_eq!(old.relations(), copy.relations());
    let same = |own: &Area| (own.position, own.size, own.kind, own.group.clone());
    assert_eq!(same(&old.areas()[0]), same(&copy.areas()[0]));
    // D'un schéma que rien ne découpait en pages.
    let (next, paged) = pages(&furnished(one(), false), PageCommand::Duplicate { page: 0 });
    assert_eq!(
        names(&sheet(&next, paged.new.unwrap().as_str())),
        "z1 z2 n1 n2 r1"
    );
    assert_eq!(next.areas().len() + next.notes().len(), 8);
}

#[test]
fn retirer_une_page_retire_ce_qui_y_est_dessine() {
    let document = furnished(three(), true);
    let (next, _) = pages(&document, PageCommand::Remove { page: 1 });
    // « d » n'était que là, et sa relation avec lui-même aussi.
    assert_eq!(names(&next), "z1 n2 r1 r2");
    assert!(next.relations()[0].elsewhere.is_empty());
    let (next, _) = pages(&document, PageCommand::Remove { page: 0 });
    assert_eq!(names(&next), "z2 n1 r1 r2 r3");
    // Les points de sa page partent, ceux de l'autre restent.
    let own = &next.relations()[0];
    assert_eq!((own.page.clone(), own.waypoints.len()), (Some(id("p2")), 2));
    let (last, _) = pages(&next, PageCommand::Remove { page: 1 });
    assert_eq!(names(&last), "z2 n1 r1 r3");
    assert!(last.areas().iter().all(|own| own.page.is_none()));
    assert!(last.notes().iter().all(|own| own.page.is_none()));
    assert!(
        last.relations()
            .iter()
            .all(|own| own.page.is_none() && own.elsewhere.is_empty())
    );
}

/// Ce qui ne disait pas sa page est sur la première : il doit y rester quand une autre la devient.
#[test]
fn ranger_les_pages_ne_deplace_aucun_dessin() {
    let document = furnished(three(), true);
    let (next, _) = pages(&document, PageCommand::Move { page: 2, to: 0 });
    for (page, drawn) in [("p1", "z1 n2 r1"), ("p2", "z2 n1 r1 r3"), ("p3", "r2")] {
        assert_eq!(names(&sheet(&next, page)), drawn);
        assert_eq!(names(&sheet(&document, page)), drawn);
    }
}

#[test]
fn trop_de_zones_ne_se_doublent_pas() {
    let size = Extent {
        width: 10.0,
        height: 10.0,
    };
    let areas =
        (0..=MAX_OBJECTS / 2).map(|rank| Area::new(ObjectId::new(format!("z{rank}")), at(0.0, 0.0), size));
    let document = one().with_areas(areas.collect()).unwrap();
    let command = Command::Pages(PageCommand::Duplicate { page: 0 });
    let mut draw = Ids::seeded(7);
    let refused = plan_on(&document, &document, 0, &command, &mut draw).unwrap_err();
    assert!(matches!(
        refused,
        Refusal::TooMany {
            what: Counted::Areas,
            ..
        }
    ));
    // Un refus ne tire aucun identifiant.
    let next = plan_on(&one(), &one(), 0, &command, &mut draw).unwrap();
    let wanted = plan_on(&one(), &one(), 0, &command, &mut Ids::seeded(7)).unwrap();
    assert_eq!(next, wanted);
}
