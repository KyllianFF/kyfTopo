//! Les pages : chaque commande, puis des suites au hasard, sans fenêtre.
#![cfg(test)]

mod drawn;
mod random;
mod relations;

use kyf_edit::{
    Arrange, Clip, Command, Counted, Ids, PageCommand, Paged, Plug, PlugPort, Refusal, Transaction,
    page_name, plan, plan_on,
};
use kyf_model::{
    Aggregate, Change, Device, DeviceDetails, Document, End, Interface, Landing, Link, MAX_PAGE_NAME,
    MAX_PAGES, Medium, ObjectId, Page, Patch, Position, Presence, Trace,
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

/// Un équipement à trois ports : sa page, puis ses autres places.
fn device(name: &str, page: Option<&str>, place: Position, others: &[(&str, Position)]) -> Device {
    let others = others.iter().map(|(page, position)| Presence {
        page: id(page),
        position: *position,
    });
    Device {
        page: page.map(id),
        elsewhere: others.collect(),
        interfaces: ["1", "2", "3"]
            .map(|port| Interface::new(id(port), port))
            .to_vec(),
        ..Device::new(id(name), "switch", name.to_uppercase(), place)
    }
}

fn link(name: &str, (a, b): (&str, &str), port: &str) -> Link {
    let end = |device: &str| End {
        device: id(device),
        interface: Some(id(port)),
    };
    Link::new(id(name), end(a), end(b), Medium::Copper)
}

/// Trois pages. `a` partout, `b` sur les deux premières, `c` sur la troisième seule, `d` sur la deuxième seule, verrouillé.
/// Aucun câble, ni `a`, ne dit sa page : c'est la première, comme dans un fichier écrit avant que chacun ne la dise.
fn three() -> Document {
    let mut locked = device("d", Some("p2"), at(600.0, 0.0), &[]);
    locked.locked = true;
    let devices = vec![
        device(
            "a",
            None,
            at(0.0, 0.0),
            &[("p2", at(10.0, 200.0)), ("p3", at(0.0, 400.0))],
        ),
        device("b", Some("p2"), at(300.0, 260.0), &[("p1", at(300.0, 40.0))]),
        device("c", Some("p3"), at(300.0, 400.0), &[]),
        locked,
    ];
    let mut ab = link("ab", ("a", "b"), "1");
    ab.landing = Some(Landing::Vertical(150.0));
    ab.elsewhere = vec![Trace {
        page: id("p2"),
        waypoints: vec![at(100.0, 250.0), at(200.0, 250.0)],
        landing: None,
        bend: None,
    }];
    let links = vec![ab, link("ac", ("a", "c"), "2"), link("bd", ("b", "d"), "2")];
    let pages = [("p1", "Vue d'ensemble"), ("p2", "Étage 1"), ("p3", "Étage 2")];
    let pages = pages.map(|(page, name)| Page {
        id: id(page),
        name: name.to_owned(),
    });
    Document::paged("Trois pages", pages.to_vec(), devices, links)
        .unwrap()
        .with_aggregates(vec![Aggregate::new(id("po"), id("c"), "Po1", ids("2 3"))])
        .unwrap()
}

/// Un schéma ordinaire, d'une page que rien n'écrit.
fn one() -> Document {
    let devices = vec![
        device("a", None, at(0.0, 0.0), &[]),
        device("b", None, at(300.0, 0.0), &[]),
    ];
    let mut ab = link("ab", ("a", "b"), "1");
    ab.landing = Some(Landing::Vertical(150.0));
    Document::new("Une page", devices, vec![ab]).unwrap()
}

/// Joue la commande sur cette page, et vérifie qu'elle s'annule au bit près.
fn on(document: &Document, page: usize, command: &Command) -> (Document, Transaction) {
    let sheet = Arc::new(document.clone()).on_page(page);
    let done = plan_on(document, &sheet, page, command, &mut Ids::seeded(7)).unwrap();
    let next = document.apply(&done.patch).unwrap();
    assert_eq!(next.apply(&done.patch.reversed()).unwrap(), *document);
    assert_eq!(done.patch.is_empty(), next == *document);
    (next, done)
}

fn pages(document: &Document, command: PageCommand) -> (Document, Paged) {
    let (next, done) = on(document, 0, &Command::Pages(command));
    (next, done.report.paged.unwrap_or_default())
}

fn show(document: &Document, objects: &str, from: usize, on: Option<usize>) -> (Document, Paged) {
    let objects = ids(objects);
    pages(document, PageCommand::Show { objects, from, on })
}

fn renamed(document: &Document, page: usize, name: &str) -> Document {
    let name = name.to_owned();
    pages(document, PageCommand::Rename { page, name }).0
}

fn refused(document: &Document, command: PageCommand) -> Refusal {
    let mut ids = Ids::seeded(1);
    let refusal = plan(document, &Command::Pages(command), &mut ids).unwrap_err();
    // Un refus ne tire rien.
    assert_eq!(format!("{ids:?}"), format!("{:?}", Ids::seeded(1)));
    refusal
}

/// Ce que montre chaque page, dans l'ordre : ses équipements, puis ses câbles.
fn shown(document: &Document) -> Vec<String> {
    let document = Arc::new(document.clone());
    let pages = (0..document.page_count()).map(|page| {
        let sheet = document.on_page(page);
        let devices = sheet.devices().iter().map(|device| device.id.to_string());
        let links = sheet.links().iter().map(|link| link.id.to_string());
        let objects: Vec<String> = devices.chain(links).collect();
        format!("{}: {}", page_name(&document, page), objects.join(" "))
    });
    pages.collect()
}

/// Ce que montre la page qui a cet identifiant.
fn sheet(document: &Document, page: &str) -> Document {
    let rank = document.page_rank(Some(&id(page))).unwrap();
    (*Arc::new(document.clone()).on_page(rank)).clone()
}

/// Ce qui est sur la page, sans ses renvois : ils nomment d'autres pages, et changent donc avec elles.
fn bare(sheet: &Document) -> Document {
    let next = Document::new(sheet.title(), sheet.devices().to_vec(), sheet.links().to_vec()).unwrap();
    next.with_aggregates(sheet.aggregates().to_vec()).unwrap()
}

/// Chaque objet dit sa page.
fn says_pages(document: &Document) -> bool {
    document.devices().iter().all(|device| device.page.is_some())
        && document.links().iter().all(|link| link.page.is_some())
}

#[test]
fn une_page_neuve_vient_apres_celle_que_l_on_regarde() {
    let start = one();
    let (next, told) = pages(&start, PageCommand::Add { after: 0 });
    assert_eq!(shown(&next), ["Page 1: a b ab", "Page 2: "]);
    assert_eq!(told.new.as_ref(), Some(&next.pages()[1].id));
    assert!(says_pages(&next));
    let (next, _) = pages(&next, PageCommand::Add { after: 0 });
    assert_eq!(shown(&next), ["Page 1: a b ab", "Page 3: ", "Page 2: "]);

    // « Page 4 » est pris : le numéro suivant.
    let (next, told) = pages(&renamed(&three(), 2, "Page 4"), PageCommand::Add { after: 2 });
    assert_eq!((told.page.as_str(), next.pages().len()), ("Page 5", 4));
    assert!(says_pages(&next));
    assert_eq!(
        refused(&three(), PageCommand::Add { after: 3 }),
        Refusal::UnknownPage(3)
    );
}

/// Un schéma qui revient à une page redevient celui d'avant : rien n'y parle plus de pages.
#[test]
fn revenir_a_une_page_rend_le_schema_d_avant() {
    let start = one();
    let commands = [
        PageCommand::Add { after: 0 },
        PageCommand::Duplicate { page: 0 },
        PageCommand::Show {
            objects: ids("b"),
            from: 0,
            on: None,
        },
    ];
    for command in commands {
        let (two, _) = pages(&start, command);
        assert!(says_pages(&two) && two != start);
        let (back, _) = pages(&two, PageCommand::Remove { page: 1 });
        assert_eq!(back, start);
        // La page qui reste peut être l'autre, ou avoir un nom : il demeure.
        let (other, _) = pages(&two, PageCommand::Remove { page: 0 });
        assert_eq!(other.pages().len(), 1);
        let (named, _) = pages(&renamed(&two, 0, "Siège"), PageCommand::Remove { page: 1 });
        assert_eq!(named.pages()[0].name, "Siège");
        for document in [other, named] {
            let devices = document.devices().iter();
            assert!(
                devices
                    .clone()
                    .all(|own| own.page.is_none() && own.elsewhere.is_empty())
            );
            let links = document.links().iter();
            assert!(
                links
                    .clone()
                    .all(|own| own.page.is_none() && own.elsewhere.is_empty())
            );
        }
    }
}

#[test]
fn deux_cents_pages_et_pas_une_de_plus() {
    let pages = (0..MAX_PAGES).map(|rank| Page {
        id: id(&format!("p{rank}")),
        name: String::new(),
    });
    let devices = vec![device("a", None, at(0.0, 0.0), &[])];
    let full = Document::paged("", pages.collect(), devices, vec![]).unwrap();
    let most = Refusal::TooMany {
        what: Counted::Pages,
        most: MAX_PAGES,
    };
    for command in [
        PageCommand::Add { after: 0 },
        PageCommand::Duplicate { page: 3 },
        PageCommand::Show {
            objects: ids("a"),
            from: 0,
            on: None,
        },
    ] {
        assert_eq!(refused(&full, command), most);
    }
    // Une page sans nom se nomme par son rang.
    assert_eq!(page_name(&full, 41), "Page 42");
}

#[test]
fn renommer_une_page() {
    let next = renamed(&three(), 1, "  Étage\u{200b} 1\nbis ");
    assert_eq!(next.pages()[1].name, "Étage 1 bis");
    // Vide, ou le même : rien.
    for same in ["", " \u{200b}", "Étage 1"] {
        assert_eq!(renamed(&three(), 1, same), three());
    }
    // La seule page d'un schéma, que rien n'écrivait.
    assert_eq!(shown(&renamed(&one(), 0, "Siège")), ["Siège: a b ab"]);
    assert_eq!(renamed(&one(), 0, "Page 1"), one());
    let long = "é".repeat(MAX_PAGE_NAME);
    assert_eq!(renamed(&one(), 0, &long).pages()[0].name, long);
    let name = "é".repeat(MAX_PAGE_NAME + 1);
    assert_eq!(
        refused(&one(), PageCommand::Rename { page: 0, name }),
        Refusal::PageNameTooLong
    );
}

/// Le piège : un objet sans page est sur la première. Ranger ne doit donc rien faire passer d'une page à l'autre.
#[test]
fn ranger_ne_change_le_contenu_d_aucune_page() {
    let start = three();
    for page in 0..3 {
        for to in 0..4 {
            let (next, _) = pages(&start, PageCommand::Move { page, to });
            let order: Vec<&str> = next.pages().iter().map(|page| page.id.as_str()).collect();
            let mut wanted = vec!["p1", "p2", "p3"];
            let moved = wanted.remove(page);
            wanted.insert(to.min(2), moved);
            assert_eq!(order, wanted);
            for name in wanted {
                let [now, before] = [&next, &start].map(|document| bare(&sheet(document, name)));
                assert_eq!(now, before, "{page} {to} {name}");
            }
        }
    }
}

#[test]
fn dupliquer_une_page_remontre_les_memes_equipements() {
    let start = three();
    let (next, told) = pages(&start, PageCommand::Duplicate { page: 1 });
    assert_eq!(
        shown(&next),
        [
            "Vue d'ensemble: a b ab",
            "Étage 1: a b d ab bd",
            "Étage 1 (copie): a b d ab bd",
            "Étage 2: a c ac"
        ]
    );
    let new = told.new.unwrap();
    // Mêmes places, mêmes tracés ; aucun équipement de plus.
    assert_eq!(sheet(&next, new.as_str()), sheet(&start, "p2"));
    assert_eq!(next.devices().len(), start.devices().len());
    let (next, _) = pages(&next, PageCommand::Duplicate { page: 2 });
    assert_eq!(next.pages()[3].name, "Étage 1 (copie 2)");

    // La seule page d'un schéma.
    let (next, _) = pages(&one(), PageCommand::Duplicate { page: 0 });
    assert_eq!(shown(&next), ["Page 1: a b ab", "Page 1 (copie): a b ab"]);
    // Un nom très long : la suite tient.
    let long = renamed(&one(), 0, &"é".repeat(MAX_PAGE_NAME));
    let (next, _) = pages(&long, PageCommand::Duplicate { page: 0 });
    assert!(
        next.pages()[1].name.ends_with("é (copie)"),
        "{}",
        next.pages()[1].name
    );
}

/// Ce que montre cette page une fois ce port débranché ailleurs.
fn unwired(sheet: &Document, device: &str, port: usize) -> Document {
    let mut devices = sheet.devices().to_vec();
    let own = devices.iter_mut().find(|own| own.id == id(device)).unwrap();
    own.interfaces[port].wired_elsewhere = false;
    let next = Document::new(sheet.title(), devices, sheet.links().to_vec()).unwrap();
    next.with_aggregates(sheet.aggregates().to_vec()).unwrap()
}

#[test]
fn retirer_une_page_garde_ce_qui_est_ailleurs() {
    let start = three();
    for (page, devices, links) in [
        (0, vec![], 0),
        // `d` n'est que là, et part même verrouillé : c'est la page entière qui s'en va.
        (1, vec!["D"], 1),
        (2, vec!["C"], 1),
    ] {
        let (next, done) = on(&start, 0, &Command::Pages(PageCommand::Remove { page }));
        assert_eq!(done.report.devices, devices);
        assert_eq!(done.report.links.len(), links);
        assert!(done.report.locked.is_empty());
        assert_eq!(done.report.paged.unwrap().page, page_name(&start, page));
        assert!(says_pages(&next));
        for name in next.pages().iter().map(|page| page.id.as_str()) {
            let wanted = bare(&sheet(&start, name));
            // Le câble de ce qui part s'en va avec lui : son autre port est libre.
            let wanted = match (page, name) {
                (1, "p1") => unwired(&wanted, "b", 1),
                (2, _) => unwired(&wanted, "a", 1),
                _ => wanted,
            };
            assert_eq!(bare(&sheet(&next, name)), wanted, "{page} {name}");
        }
    }
    // Il n'en reste qu'une : elle ne se retire pas.
    let (next, _) = pages(&start, PageCommand::Remove { page: 0 });
    let (next, _) = pages(&next, PageCommand::Remove { page: 0 });
    assert_eq!(shown(&next), ["Étage 2: a c ac"]);
    for document in [next, one()] {
        assert_eq!(
            refused(&document, PageCommand::Remove { page: 0 }),
            Refusal::LastPage
        );
    }
}

#[test]
fn montrer_sur_une_autre_page() {
    let start = three();
    // À la même place, sans copie.
    let (next, told) = show(&start, "d ab", 1, Some(2));
    assert_eq!(shown(&next)[2], "Étage 2: a c d ac");
    assert_eq!(next.place_on(&next.devices()[3], 2), Some(at(600.0, 0.0)));
    assert_eq!(
        (told.page.as_str(), told.devices),
        ("Étage 2", vec!["D".to_owned()])
    );
    // Le câble se montre dès que ses deux bouts sont là.
    assert_eq!(
        shown(&show(&next, "b", 1, Some(2)).0)[2],
        "Étage 2: a b c d ab ac bd"
    );
    // Déjà là : rien.
    assert_eq!(show(&start, "a b", 0, Some(1)).0, start);

    // La place est prise : la première libre autour, et jamais l'un sur l'autre.
    let mut crowded = start.devices().to_vec();
    for name in ["e", "f"] {
        crowded.push(device(name, Some("p3"), at(310.0, 30.0), &[]));
    }
    let crowded = Document::paged("", start.pages().to_vec(), crowded, vec![]).unwrap();
    let (next, told) = show(&crowded, "f e", 2, Some(0));
    assert_eq!(told.devices.len(), 2);
    let sheet = sheet(&next, "p1");
    for (rank, one) in sheet.devices().iter().enumerate() {
        for other in &sheet.devices()[rank + 1..] {
            let x = (one.position.x - other.position.x).abs();
            let y = (one.position.y - other.position.y).abs();
            assert!(x >= 100.0 || y >= 90.0, "{} sur {}", one.name, other.name);
        }
    }

    // Sur une page neuve, même depuis un schéma qui n'en a qu'une.
    let (next, told) = show(&one(), "b", 0, None);
    assert_eq!(shown(&next), ["Page 1: a b ab", "Page 2: b"]);
    assert_eq!(told.new.as_ref(), Some(&next.pages()[1].id));
    let absent = PageCommand::Show {
        objects: ids("a"),
        from: 0,
        on: Some(3),
    };
    assert_eq!(refused(&start, absent), Refusal::UnknownPage(3));
}

#[test]
fn supprimer_retire_de_cette_page_seulement() {
    let start = three();
    let delete = |page, objects: &str| {
        let objects = ids(objects);
        let (next, done) = on(&start, page, &Command::Delete { objects });
        (next, done.report)
    };
    // Il reste ailleurs : ses câbles aussi.
    let (next, report) = delete(0, "a");
    assert_eq!(
        shown(&next),
        ["Vue d'ensemble: b", "Étage 1: a b d ab bd", "Étage 2: a c ac"]
    );
    let told = report.paged.unwrap();
    assert_eq!((report.devices.len(), report.links.len()), (0, 0));
    assert_eq!(told.devices, ["A"]);
    assert_eq!(told.rest, ["Étage 1", "Étage 2"]);
    // L'y remettre rend le tracé fait à la main.
    let landing = |document: &Document| sheet(document, "p1").links()[0].landing;
    assert!(landing(&start).is_some());
    assert_eq!(landing(&show(&next, "a", 1, Some(0)).0), landing(&start));

    // À sa dernière page, il part du schéma, avec son câble et son agrégat.
    let (next, report) = delete(2, "a c");
    assert_eq!(
        (report.devices, report.links.len(), report.aggregates.len()),
        (vec!["C".to_owned()], 1, 1)
    );
    assert_eq!(report.paged.unwrap().rest, ["Vue d'ensemble", "Étage 1"]);
    assert!(next.device(&id("c")).is_none() && next.device(&id("a")).is_some());

    // Un câble part du schéma, même s'il mène à une autre page. Un verrouillé reste.
    let (next, report) = delete(1, "ab d");
    assert_eq!(report.locked, ["D"]);
    assert_eq!(report.links.len(), 1);
    assert_eq!(next.links().len(), 2);
    // Ce qui n'est pas sur cette page n'en part pas.
    assert_eq!(delete(0, "c").0, start);

    // « Retirer du schéma ».
    let erase = PageCommand::Erase { objects: ids("a") };
    let (next, done) = on(&start, 0, &Command::Pages(erase));
    assert!(next.device(&id("a")).is_none());
    assert_eq!((done.report.links.len(), done.report.paged), (2, None));
}

/// Déplacer et aligner ne touchent que les places et les tracés de la page regardée, comme si elle était seule.
#[test]
fn une_place_change_sur_une_seule_page() {
    let start = three();
    for page in 0..3 {
        let alone = Arc::new(start.clone()).on_page(page);
        for is_moved in [true, false] {
            let command = |objects| match is_moved {
                true => Command::Move {
                    objects,
                    by: at(40.0, -20.0),
                },
                false => Command::Arrange {
                    objects,
                    how: Arrange::Row,
                },
            };
            let (next, _) = on(&start, page, &command(ids("a b c ab")));
            let here = ids("a b c ab").into_iter();
            let here = here.filter(|own| {
                alone.device(own).is_some() || alone.links().iter().any(|link| link.id == *own)
            });
            let wanted = plan(&alone, &command(here.collect()), &mut Ids::seeded(1)).unwrap();
            let wanted = alone.apply(&wanted.patch).unwrap();
            assert!(wanted != *alone || page == 2);
            for (rank, name) in ["p1", "p2", "p3"].into_iter().enumerate() {
                let before = sheet(&start, name);
                let wanted = if rank == page { &wanted } else { &before };
                assert_eq!(bare(&sheet(&next, name)), bare(wanted), "{page} {name}");
            }
        }
    }
}

#[test]
fn ce_qui_arrive_est_sur_la_page_regardee() {
    let start = three();
    let plug = |device: &str, port: &str| Plug {
        device: id(device),
        port: PlugPort::Existing(id(port)),
    };
    let clip = Clip::copy(&sheet(&start, "p2"), &ids("a b")).unwrap().unwrap();
    let commands = [
        Command::Add {
            kind: "switch".to_owned(),
            at: at(900.0, 900.0),
        },
        Command::Attach {
            kind: "switch".to_owned(),
            at: at(900.0, 900.0),
            from: id("a"),
        },
        Command::Paste {
            clip: Arc::new(clip),
            by: at(0.0, 900.0),
        },
        Command::Duplicate {
            objects: ids("a c b"),
        },
        Command::Connect {
            a: plug("a", "3"),
            b: plug("b", "3"),
            medium: None,
        },
    ];
    for page in 0..3 {
        for command in &commands {
            let (next, done) = on(&start, page, command);
            for (rank, name) in ["p1", "p2", "p3"].into_iter().enumerate() {
                let (before, after) = (sheet(&start, name), sheet(&next, name));
                let more = after.devices().len() - before.devices().len();
                assert_eq!(more, if rank == page { done.report.added.len() } else { 0 });
            }
            let new = &next.links()[start.links().len()..];
            let here = &start.pages()[page].id;
            assert!(new.iter().all(|link| link.page.as_ref() == Some(here)));
        }
    }
    // Une copie se pose à côté de l'original, tel qu'il est sur cette page.
    let (next, _) = on(&start, 1, &Command::Duplicate { objects: ids("a") });
    let copy = next.devices().last().unwrap();
    assert!((copy.position.y - 200.0).abs() <= 120.0, "{:?}", copy.position);
}

/// Ce que l'on note d'un équipement et de ses câbles est le même sur toutes ses pages.
/// Une note et une zone posées arrivent aussi sur la page que l'on regarde.
#[test]
fn une_note_ecrite_est_sur_la_page_regardee() {
    let size = kyf_model::Extent {
        width: 250.0,
        height: 40.0,
    };
    let note = Command::Notes(kyf_edit::NoteCommand::Add {
        kind: kyf_model::NoteKind::Info,
        text: "Ici".to_owned(),
        at: at(10.0, 20.0),
        size,
    });
    for page in 0..2 {
        let (after, _) = on(&three(), page, &note);
        let own = after.notes().last().unwrap();
        assert_eq!(after.page_rank(own.page.as_ref()), Some(page));
    }
}

#[test]
fn les_details_suivent_sur_la_page_copiee() {
    let start = three();
    let details = DeviceDetails {
        site: "Siège".to_owned(),
        rack: "B2".to_owned(),
        ..DeviceDetails::default()
    };
    let devices = start.devices().iter().enumerate().map(|(rank, device)| {
        let mut noted = device.clone();
        noted.details = kyf_model::noted(details.clone());
        Change {
            before: Some((rank, device.clone())),
            after: Some((rank, noted)),
        }
    });
    let patch = Patch {
        devices: devices.collect(),
        ..Patch::default()
    };
    let start = start.apply(&patch).unwrap();
    let (next, told) = pages(&start, PageCommand::Duplicate { page: 1 });
    let copy = sheet(&next, told.new.unwrap().as_str());
    assert!(!copy.devices().is_empty());
    for device in copy.devices() {
        assert_eq!(device.details.as_deref(), Some(&details));
    }
    assert_eq!(copy, sheet(&start, "p2"));
}
