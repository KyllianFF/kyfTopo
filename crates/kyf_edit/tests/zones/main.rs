//! Les zones : les poser, les régler, et ce qu'elles emportent.
#![cfg(test)]

use kyf_edit::{
    AreaCommand, AreaSetting, Arrange, Clip, Command, Counted, Ids, PageCommand, Refusal, SMALLEST_AREA,
    Transaction, inside, plan, plan_on,
};
use kyf_model::{
    Area, AreaKind, AreaShape, Color, Device, Document, End, Extent, Interface, Link, MAX_AREA_NAME,
    MAX_COORDINATE, MAX_OBJECTS, MAX_SIDE, Medium, Note, NoteKind, ObjectId, Page, Position,
};
use std::sync::Arc;

fn id(text: &str) -> ObjectId {
    ObjectId::new(text)
}

fn ids(texts: &str) -> Vec<ObjectId> {
    texts.split_whitespace().map(id).collect()
}

fn at(x: f64, y: f64) -> Position {
    Position { x, y }
}

fn size(width: f64, height: f64) -> Extent {
    Extent { width, height }
}

fn area(name: &str, place: Position, size: Extent) -> Area {
    Area {
        name: name.to_uppercase(),
        ..Area::new(id(name), place, size)
    }
}

/// Un site qui contient une salle, elle-même autour de `a` et `b`, reliés par un câble coudé à la main. `c` est dehors, `v` est
/// verrouillé dans la salle. Une note est dans la salle.
fn document() -> Document {
    let places = [
        ("a", -50.0, 0.0),
        ("b", 50.0, 0.0),
        ("c", 900.0, 0.0),
        ("v", 0.0, 60.0),
    ];
    let devices = places.map(|(name, x, y)| Device {
        locked: name == "v",
        interfaces: vec![Interface::new(id("1"), "1")],
        ..Device::new(id(name), "switch", name.to_uppercase(), at(x, y))
    });
    let end = |device: &str| End {
        device: id(device),
        interface: Some(id("1")),
    };
    let mut link = Link::new(id("ab"), end("a"), end("b"), Medium::Copper);
    link.waypoints = vec![at(0.0, 30.0)];
    let site = area("site", at(0.0, 0.0), size(600.0, 400.0));
    let room = Area {
        kind: AreaKind::Room,
        ..area("salle", at(0.0, 20.0), size(200.0, 160.0))
    };
    let note = Note {
        size: Some(size(60.0, 30.0)),
        ..Note::new(id("n"), NoteKind::Info, "Badge", at(20.0, -20.0))
    };
    Document::new("Essai", devices.to_vec(), vec![link])
        .unwrap()
        .with_areas(vec![site, room])
        .unwrap()
        .with_notes(vec![note])
        .unwrap()
}

fn planned(document: &Document, command: &Command) -> Transaction {
    plan(document, command, &mut Ids::seeded(1)).unwrap()
}

fn done(document: &Document, command: &Command) -> Document {
    document.apply(&planned(document, command).patch).unwrap()
}

fn find<'a>(document: &'a Document, name: &str) -> &'a Area {
    document.areas().iter().find(|area| area.id == id(name)).unwrap()
}

fn add(kind: AreaKind, place: Position, size: Extent) -> Command {
    Command::Areas(AreaCommand::Add {
        kind,
        shape: AreaShape::Rounded,
        name: "Salle".to_owned(),
        at: place,
        size,
    })
}

#[test]
fn une_zone_arrive_au_dessus_des_autres_avec_sa_sorte_et_son_nom() {
    let start = document();
    let done = planned(&start, &add(AreaKind::Room, at(30.0, 40.0), size(288.0, 192.0)));
    let next = start.apply(&done.patch).unwrap();
    let new = next.areas().last().unwrap();
    assert_eq!(done.report.drawn, std::slice::from_ref(&new.id));
    assert!(new.id.as_str().starts_with("z_"));
    assert_eq!(
        (new.kind, new.shape, &*new.name, new.position, new.size, new.color),
        (
            AreaKind::Room,
            AreaShape::Rounded,
            "Salle",
            at(30.0, 40.0),
            size(288.0, 192.0),
            None
        )
    );
    assert_eq!(next.areas().len(), 3);
    assert_eq!(next.devices(), start.devices());
    assert_eq!(next.apply(&done.patch.reversed()).unwrap(), start);
}

#[test]
fn une_zone_ne_descend_pas_sous_quarante_et_reste_dans_le_plan() {
    let start = document();
    let next = done(&start, &add(AreaKind::Zone, at(1e9, 0.0), size(3.0, 1e9)));
    let new = next.areas().last().unwrap();
    assert_eq!(new.size, size(SMALLEST_AREA, MAX_SIDE));
    assert_eq!(new.position.x, MAX_COORDINATE);
    let lost = add(AreaKind::Zone, at(f64::NAN, 0.0), size(50.0, 50.0));
    let refused = plan(&start, &lost, &mut Ids::seeded(1)).unwrap_err();
    assert_eq!(refused, Refusal::InvalidShift);
}

#[test]
fn un_schema_plein_refuse_une_zone_de_plus() {
    let many =
        (0..MAX_OBJECTS).map(|rank| Area::new(id(&format!("z{rank}")), at(0.0, 0.0), size(50.0, 50.0)));
    let full = Document::default().with_areas(many.collect()).unwrap();
    let refused = plan(
        &full,
        &add(AreaKind::Zone, at(0.0, 0.0), size(50.0, 50.0)),
        &mut Ids::seeded(1),
    );
    assert_eq!(
        refused.unwrap_err(),
        Refusal::TooMany {
            what: Counted::Areas,
            most: MAX_OBJECTS
        }
    );
}

#[test]
fn une_zone_contient_ce_dont_le_centre_est_dedans() {
    let document = document();
    assert_eq!(inside(&document, &ids("salle")), ids("a b v n"));
    assert_eq!(inside(&document, &ids("site")), ids("a b v salle n"));
    // Une zone ne se contient pas elle-même, et rien n'y est deux fois.
    assert_eq!(inside(&document, &ids("site salle")), ids("a b v n"));
}

#[test]
fn deplacer_une_zone_et_son_contenu_ne_fait_qu_un_pas() {
    let start = document();
    let mut objects = ids("site");
    objects.extend(inside(&start, &objects));
    let command = Command::Move {
        objects,
        by: at(20.0, 40.0),
    };
    let moved = planned(&start, &command);
    let next = start.apply(&moved.patch).unwrap();
    assert_eq!(find(&next, "site").position, at(20.0, 40.0));
    assert_eq!(find(&next, "salle").position, at(20.0, 60.0));
    assert_eq!(next.devices()[0].position, at(-30.0, 40.0));
    assert_eq!(next.links()[0].waypoints, [at(20.0, 70.0)]);
    assert_eq!(next.notes()[0].position, at(40.0, 20.0));
    // Ce qui est dehors, et ce qui est verrouillé, n'ont pas bougé.
    assert_eq!(next.devices()[2..], start.devices()[2..]);
    assert_eq!(next.apply(&moved.patch.reversed()).unwrap(), start);
}

#[test]
fn une_zone_seule_bouge_sans_son_contenu() {
    let start = document();
    let next = done(
        &start,
        &Command::Move {
            objects: ids("salle"),
            by: at(20.0, 0.0),
        },
    );
    assert_eq!(find(&next, "salle").position, at(20.0, 20.0));
    assert_eq!(next.devices(), start.devices());
    assert_eq!(next.notes(), start.notes());
}

#[test]
fn au_bord_du_plan_la_zone_et_son_contenu_s_arretent_d_un_bloc() {
    let start = document();
    let next = done(
        &start,
        &Command::Move {
            objects: ids("salle a b"),
            by: at(1e9, 0.0),
        },
    );
    assert_eq!(next.devices()[1].position.x, MAX_COORDINATE);
    assert_eq!(find(&next, "salle").position.x, MAX_COORDINATE - 50.0);
}

#[test]
fn une_zone_verrouillee_garde_sa_place_et_ne_se_retire_pas() {
    let lock = |is_locked| {
        Command::Areas(AreaCommand::Set {
            objects: ids("salle"),
            setting: AreaSetting::Locked(is_locked),
        })
    };
    let start = done(&document(), &lock(true));
    let moved = Command::Move {
        objects: ids("salle"),
        by: at(20.0, 0.0),
    };
    assert!(planned(&start, &moved).patch.is_empty());
    let resized = Command::Areas(AreaCommand::Place {
        area: id("salle"),
        at: at(0.0, 0.0),
        size: size(80.0, 80.0),
    });
    assert!(planned(&start, &resized).patch.is_empty());
    let gone = planned(
        &start,
        &Command::Delete {
            objects: ids("salle"),
        },
    );
    assert!(gone.patch.is_empty());
    assert_eq!(gone.report.locked, ["SALLE"]);
    assert!(!find(&done(&start, &lock(false)), "salle").locked);
}

/// Ranger calcule lui-même le cadre de ses zones : il s'applique tel quel, sauf à une verrouillée, et Annuler le remet.
#[test]
fn une_zone_prend_le_cadre_calcule_avec_ses_equipements() {
    let start = document();
    let place = |areas: Vec<(ObjectId, Position, Extent)>| Command::Place {
        page: None,
        places: vec![(id("a"), at(-70.0, 0.0))],
        areas,
        notes: Vec::new(),
        shape: None,
    };
    let framed = (id("salle"), at(-10.0, 15.0), size(320.0, 210.0));
    let command = place(vec![framed.clone()]);
    let after = done(&start, &command);
    let room = find(&after, "salle");
    assert_eq!((room.position, room.size), (framed.1, framed.2));
    // Le site n'a pas de cadre calculé : il suit ce qu'il contient, comme avant.
    assert!(find(&after, "site").size.width > 600.0);
    let undo = planned(&start, &command).patch.reversed();
    assert_eq!(after.apply(&undo).unwrap(), start);
    // Sans que personne ne bouge, le cadre change aussi.
    let mut alone = command.clone();
    if let Command::Place { places, .. } = &mut alone {
        places.clear();
    }
    assert_eq!(find(&done(&start, &alone), "salle").size, framed.2);
    // Hors du plan, il est ramené au bord ; une zone inconnue se refuse.
    let huge = place(vec![(id("salle"), at(1e12, 0.0), size(1e12, 1.0))]);
    let room = find(&done(&start, &huge), "salle").clone();
    assert_eq!((room.position.x, room.size.width), (MAX_COORDINATE, MAX_SIDE));
    let unknown = place(vec![(id("nulle"), at(0.0, 0.0), size(80.0, 80.0))]);
    assert_eq!(
        plan(&start, &unknown, &mut Ids::seeded(1)).unwrap_err(),
        Refusal::UnknownObject(id("nulle"))
    );
    let lock = Command::Areas(AreaCommand::Set {
        objects: ids("salle"),
        setting: AreaSetting::Locked(true),
    });
    let locked = done(&start, &lock);
    assert_eq!(find(&done(&locked, &command), "salle"), find(&locked, "salle"));
}

#[test]
fn retirer_une_zone_ne_retire_rien_d_autre() {
    let start = document();
    let gone = planned(
        &start,
        &Command::Delete {
            objects: ids("salle"),
        },
    );
    assert_eq!(gone.report.areas, ["SALLE"]);
    let next = start.apply(&gone.patch).unwrap();
    assert_eq!(next.areas(), &start.areas()[..1]);
    assert_eq!(next.devices(), start.devices());
    assert_eq!(next.links(), start.links());
    assert_eq!(next.notes(), start.notes());
    assert_eq!(next.apply(&gone.patch.reversed()).unwrap(), start);
}

#[test]
fn changer_de_sorte_ne_change_ni_le_nom_ni_la_couleur_reglee() {
    let set = |setting| {
        Command::Areas(AreaCommand::Set {
            objects: ids("salle a"),
            setting,
        })
    };
    let red = Color([192, 57, 43]);
    let next = done(&document(), &set(AreaSetting::Color(Some(red))));
    let next = done(&next, &set(AreaSetting::Kind(AreaKind::Site)));
    let next = done(&next, &set(AreaSetting::Shape(AreaShape::Rounded)));
    let own = find(&next, "salle");
    assert_eq!(
        (own.kind, own.shape, &*own.name, own.color),
        (AreaKind::Site, AreaShape::Rounded, "SALLE", Some(red))
    );
    // Seule la zone choisie a changé, et redire la même chose ne fait rien.
    assert_eq!(next.devices(), document().devices());
    assert!(
        planned(&next, &set(AreaSetting::Kind(AreaKind::Site)))
            .patch
            .is_empty()
    );
}

#[test]
fn le_nom_d_une_zone_peut_etre_vide_mais_pas_trop_long() {
    let rename = |name: &str| {
        Command::Areas(AreaCommand::Rename {
            area: id("salle"),
            name: name.to_owned(),
        })
    };
    let start = document();
    assert_eq!(
        find(&done(&start, &rename("  Étage\n1 ")), "salle").name,
        "Étage 1"
    );
    assert_eq!(find(&done(&start, &rename(" ")), "salle").name, "");
    assert!(planned(&start, &rename("SALLE")).patch.is_empty());
    let longest = "é".repeat(MAX_AREA_NAME);
    assert_eq!(find(&done(&start, &rename(&longest)), "salle").name, longest);
    let refused = plan(&start, &rename(&format!("{longest}é")), &mut Ids::seeded(1)).unwrap_err();
    assert_eq!((&refused, refused.code()), (&Refusal::AreaNameTooLong, "EDT-045"));
    let lost = Command::Areas(AreaCommand::Rename {
        area: id("a"),
        name: "x".to_owned(),
    });
    let refused = plan(&start, &lost, &mut Ids::seeded(1)).unwrap_err();
    assert_eq!(refused, Refusal::UnknownObject(id("a")));
}

#[test]
fn une_zone_se_copie_seule_et_se_double_a_cote() {
    let start = document();
    let clip = Clip::copy(&start, &ids("salle")).unwrap().unwrap();
    assert_eq!((clip.count(), clip.devices().len()), (1, 0));
    assert_eq!(clip.text(), "SALLE");
    let paste = Command::Paste {
        clip: Arc::new(clip),
        by: at(500.0, 0.0),
    };
    let pasted = planned(&start, &paste);
    let next = start.apply(&pasted.patch).unwrap();
    let new = next.areas().last().unwrap();
    assert_eq!(pasted.report.drawn, std::slice::from_ref(&new.id));
    assert_eq!(
        (new.position, &*new.name, new.kind),
        (at(500.0, 20.0), "SALLE", AreaKind::Room)
    );
    assert_eq!(next.devices().len(), start.devices().len());

    let double = Command::Duplicate {
        objects: ids("salle"),
    };
    let next = done(&start, &double);
    let new = next.areas().last().unwrap();
    let apart = |one: &Area, other: &Area| {
        (one.position.x - other.position.x).abs() >= (one.size.width + other.size.width) / 2.0
            || (one.position.y - other.position.y).abs() >= (one.size.height + other.size.height) / 2.0
    };
    assert!(apart(new, find(&start, "salle")), "{:?}", new.position);
}

#[test]
fn une_zone_et_son_contenu_se_copient_ensemble() {
    let start = document();
    let clip = Clip::copy(&start, &ids("salle a b n v")).unwrap().unwrap();
    assert_eq!(clip.count(), 5);
    let paste = Command::Paste {
        clip: Arc::new(clip),
        by: at(0.0, 600.0),
    };
    let next = done(&start, &paste);
    let (new, note) = (next.areas().last().unwrap(), next.notes().last().unwrap());
    assert_eq!(new.position, at(0.0, 620.0));
    assert_eq!(note.position, at(20.0, 580.0));
    let around: Vec<&str> = next
        .devices()
        .iter()
        .filter(|device| new.holds(device.position))
        .map(|device| &*device.name)
        .collect();
    assert_eq!(around, ["A copie", "B copie", "V copie"]);
}

/// Deux pages : tout est sur la première, sauf `d` et la zone `dmz`.
fn two() -> Document {
    let pages = ["p1", "p2"].map(|page| Page {
        id: id(page),
        name: page.to_owned(),
    });
    let device = |name: &str, page: &str| Device {
        page: Some(id(page)),
        ..Device::new(id(name), "switch", name.to_uppercase(), at(0.0, 0.0))
    };
    let on = |name: &str, page: &str| Area {
        page: Some(id(page)),
        ..area(name, at(0.0, 0.0), size(200.0, 200.0))
    };
    Document::paged(
        "Essai",
        pages.to_vec(),
        vec![device("a", "p1"), device("d", "p2")],
        vec![],
    )
    .unwrap()
    .with_areas(vec![on("lan", "p1"), on("dmz", "p2")])
    .unwrap()
}

#[test]
fn sur_une_page_une_zone_n_emporte_que_ce_qui_y_est() {
    let start = Arc::new(two());
    let on = |document: &Arc<Document>, page: usize, command: &Command| {
        let sheet = document.on_page(page);
        let done = plan_on(document, &sheet, page, command, &mut Ids::seeded(3)).unwrap();
        document.apply(&done.patch).unwrap()
    };
    let sheet = start.on_page(1);
    assert_eq!(inside(&sheet, &ids("dmz")), ids("d"));
    let moved = Command::Move {
        objects: ids("dmz d"),
        by: at(40.0, 0.0),
    };
    let next = on(&start, 1, &moved);
    assert_eq!(find(&next, "dmz").position, at(40.0, 0.0));
    assert_eq!(next.devices()[1].position, at(40.0, 0.0));
    assert_eq!(find(&next, "lan"), find(&start, "lan"));
    assert_eq!(next.devices()[0], start.devices()[0]);

    let next = on(&start, 1, &add(AreaKind::Zone, at(0.0, 0.0), size(90.0, 90.0)));
    assert_eq!(next.areas().last().unwrap().page, Some(id("p2")));
    let next = on(&start, 1, &Command::Duplicate { objects: ids("dmz") });
    assert_eq!(next.areas().last().unwrap().page, Some(id("p2")));
    let next = on(&start, 1, &Command::Delete { objects: ids("dmz") });
    assert_eq!(next.areas(), &start.areas()[..1]);
    assert_eq!(next.devices(), start.devices());
    // Retirer une page retire ses zones, et elles seules.
    let gone = Command::Pages(PageCommand::Remove { page: 1 });
    assert_eq!(done(&start, &gone).areas().len(), 1);
}

#[test]
fn des_zones_s_alignent_avec_leur_contenu() {
    let device = |name: &str, x: f64, y: f64| Device::new(id(name), "switch", name.to_uppercase(), at(x, y));
    let areas = vec![
        area("un", at(0.0, 0.0), size(200.0, 100.0)),
        area("deux", at(300.0, 40.0), size(200.0, 100.0)),
        area("trois", at(900.0, 90.0), size(100.0, 100.0)),
    ];
    let start = Document::new(
        "",
        vec![device("a", 0.0, 10.0), device("b", 900.0, 100.0)],
        vec![],
    )
    .unwrap()
    .with_areas(areas)
    .unwrap();
    let arrange = |how| Command::Arrange {
        objects: ids("un deux trois"),
        how,
    };
    let next = done(&start, &arrange(Arrange::Row));
    let places = |document: &Document| {
        document
            .areas()
            .iter()
            .map(|area| area.position)
            .collect::<Vec<_>>()
    };
    assert_eq!(places(&next), [at(0.0, 40.0), at(300.0, 40.0), at(900.0, 40.0)]);
    assert_eq!(next.devices()[0].position, at(0.0, 50.0));
    assert_eq!(next.devices()[1].position, at(900.0, 50.0));
    // À vides égaux : 750 entre les deux bords du bout, dont 200 pour celle du milieu.
    let next = done(&start, &arrange(Arrange::Spread));
    assert_eq!(places(&next)[1], at(475.0, 40.0));
    let refused = plan(&start, &arrange(Arrange::Column), &mut Ids::seeded(1)).unwrap_err();
    assert_eq!(
        refused,
        Refusal::Touching {
            devices: ["UN".to_owned(), "DEUX".to_owned()]
        }
    );
}

/// Un fichier peut avoir une zone plus étroite que celles que l'on trace : un côté que l'on ne tire pas ne change pas.
#[test]
fn un_cote_etroit_reste_tel_quel_quand_l_autre_change() {
    let narrow = area("fin", at(0.0, 0.0), size(12.345_678_9, 200.0));
    let start = Document::new("Étroit", Vec::new(), Vec::new()).unwrap();
    let start = start.with_areas(vec![narrow]).unwrap();
    let place = |place: Position, size: Extent| {
        let area = id("fin");
        done(
            &start,
            &Command::Areas(AreaCommand::Place {
                area,
                at: place,
                size,
            }),
        )
    };
    let taller = place(at(0.0, 50.0), size(12.345_678_9, 300.0));
    assert_eq!(find(&taller, "fin").size, size(12.345_678_9, 300.0));
    // Le côté qui change ne descend toujours pas sous quarante, et l'étroit ne descend pas plus bas qu'il n'est.
    let least = place(at(0.0, 0.0), size(3.0, 3.0));
    assert_eq!(find(&least, "fin").size, size(12.345_678_9, SMALLEST_AREA));
}
