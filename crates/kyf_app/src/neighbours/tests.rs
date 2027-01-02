use super::*;
use kyf_model::{
    Aggregate, Area, End, Extent, Interface, Medium, Note, NoteKind, Page, Position, Presence, Relation,
    RelationKind,
};
use std::sync::Arc;

fn id(name: &str) -> ObjectId {
    ObjectId::new(name)
}

fn device(name: &str, x: f64, y: f64) -> Device {
    Device::new(id(name), "switch", name, Position { x, y })
}

fn cable(name: &str, a: &str, b: &str) -> Link {
    Link::new(id(name), id(a), id(b), Medium::Copper)
}

/// CORE au milieu, FW et SRV derrière lui ; SW relie CORE et PC, qui se touchent aussi.
fn network() -> Document {
    let devices = vec![
        device("SW", 0.0, 0.0),
        device("CORE", 200.0, 0.0),
        device("PC", 0.0, 200.0),
        device("FW", 400.0, 0.0),
        device("SRV", 400.0, 200.0),
        device("SEUL", 800.0, 800.0),
    ];
    let links = vec![
        cable("1", "SW", "CORE"),
        cable("2", "SW", "PC"),
        cable("3", "CORE", "PC"),
        cable("4", "CORE", "FW"),
        cable("5", "SRV", "CORE"),
        cable("6", "FW", "SRV"),
    ];
    Document::new("Essai", devices, links).unwrap()
}

fn near(document: &Document, centre: &str) -> Neighbours {
    Neighbours::of(document, document, &id(centre), &HashSet::new()).unwrap()
}

fn names(ids: &[ObjectId]) -> Vec<&str> {
    ids.iter().map(ObjectId::as_str).collect()
}

#[test]
fn les_voisins_sont_ceux_d_un_cable_direct() {
    let own = near(&network(), "SW");
    assert_eq!(names(&own.devices), ["SW", "CORE", "PC"]);
    assert_eq!((own.count, own.total), (2, 6));
    // Les câbles entre tous ceux-là, même entre deux voisins.
    let hidden: Vec<bool> = ["1", "2", "3", "4", "5", "6"].map(|id| own.hides(id)).into();
    assert_eq!(hidden, [false, false, false, true, true, true]);
    assert!(own.hides("FW") && own.hides("SRV") && own.hides("SEUL"));
    // Le câble d'un équipement à lui-même n'en fait pas un voisin, ni ne lui donne de quoi en montrer.
    let own = vec![cable("1", "SW", "SW")];
    let lone = Document::new("", vec![device("SW", 0.0, 0.0)], own).unwrap();
    assert_eq!(centre(&lone, &[id("SW")]), Err(Why::NoCable("SW".to_owned())));
}

#[test]
fn chaque_voisin_dit_combien_de_ses_cables_sont_caches() {
    let own = near(&network(), "SW");
    assert_eq!(own.more, [(id("CORE"), 2)]);
    let own = near(&network(), "CORE");
    assert!(own.more.is_empty(), "tout se voit : {:?}", own.more);
}

#[test]
fn un_agregat_ne_fait_qu_un_voisin() {
    let ports = |mut own: Device| {
        own.interfaces = ["p1", "p2"].map(|port| Interface::new(id(port), port)).into();
        own
    };
    let end = |device: &str, port: &str| End {
        device: id(device),
        interface: Some(id(port)),
    };
    let devices = vec![ports(device("A", 0.0, 0.0)), ports(device("B", 200.0, 0.0))];
    let strand = |name: &str, port: &str| Link::new(id(name), end("A", port), end("B", port), Medium::Copper);
    let members = || vec![id("p1"), id("p2")];
    let document = Document::new("", devices, vec![strand("1", "p1"), strand("2", "p2")]).unwrap();
    let document = document
        .with_aggregates(vec![
            Aggregate::new(id("ga"), id("A"), "Po1", members()),
            Aggregate::new(id("gb"), id("B"), "Po1", members()),
        ])
        .unwrap();
    let own = near(&document, "A");
    assert_eq!(own.count, 1);
    assert_eq!(own.line(), "A et 1 voisin, sur 2");
}

#[test]
fn une_relation_ne_fait_pas_un_voisin() {
    let relation =
        |name: &str, a: &str, b: &str| Relation::new(id(name), RelationKind::Dependency, id(a), id(b));
    let all = vec![relation("r1", "SW", "SEUL"), relation("r2", "CORE", "PC")];
    let document = network().with_relations(all).unwrap();
    let own = near(&document, "SW");
    assert!(own.hides("SEUL") && own.hides("r1"));
    assert!(!own.hides("r2"), "ses deux équipements se voient");
    assert_eq!(
        centre(&document, &[id("SEUL")]),
        Err(Why::NoCable("SEUL".to_owned()))
    );
}

#[test]
fn une_zone_se_voit_mais_ne_se_choisit_pas_et_une_note_se_cache() {
    let side = Extent {
        width: 120.0,
        height: 120.0,
    };
    let at = |x: f64, y: f64| Position { x, y };
    let areas = vec![
        Area::new(id("avec"), at(0.0, 0.0), side),
        Area::new(id("sans"), at(400.0, 0.0), side),
        Area::new(id("neuve"), at(800.0, 0.0), side),
        Area::new(id("large"), at(400.0, 200.0), side),
    ];
    let notes = ["n", "m"].map(|name| Note::new(id(name), NoteKind::Note, name, at(0.0, 400.0)));
    let document = network().with_areas(areas).unwrap();
    let document = document.with_notes(notes.into()).unwrap();
    let kept = HashSet::from([id("neuve"), id("large"), id("m")]);
    let own = Neighbours::of(&document, &document, &id("SW"), &kept).unwrap();
    assert!(!own.hides("avec") && own.refuses("avec"));
    assert!(own.hides("sans") && own.refuses("sans"));
    // Ce que l'on vient d'ajouter se voit, et se choisit s'il n'emporte rien de caché.
    assert!(!own.refuses("neuve") && !own.refuses("m") && own.hides("n"));
    assert!(!own.hides("large") && own.refuses("large"), "SRV est dedans");
}

#[test]
fn les_renvois_sont_ceux_du_centre() {
    let pages = ["p1", "p2"].map(|page| Page {
        id: id(page),
        name: page.to_owned(),
    });
    let on = |mut own: Device, page: &str| {
        own.page = Some(id(page));
        own
    };
    let mut both = on(device("B", 200.0, 0.0), "p1");
    both.elsewhere.push(Presence {
        page: id("p2"),
        position: Position::default(),
    });
    let devices = vec![
        on(device("A", 0.0, 0.0), "p1"),
        both,
        on(device("C", 0.0, 0.0), "p2"),
    ];
    let links = vec![
        cable("ab", "A", "B"),
        cable("ac", "A", "C"),
        cable("bc", "B", "C"),
    ];
    let document = Document::paged("", pages.into(), devices, links).unwrap();
    let document = Arc::new(document);
    let sheet = document.on_page(0);
    let own = Neighbours::of(&document, &sheet, &id("A"), &HashSet::new()).unwrap();
    assert!(!own.hides("ac") && own.hides("bc"));
    assert_eq!(own.more, [(id("B"), 1)], "celui qui mène ailleurs compte");
    let own = Neighbours::of(&document, &sheet, &id("B"), &HashSet::new()).unwrap();
    assert!(own.hides("ac") && !own.hides("bc"));
    // C n'est pas sur cette page : il ne fait pas un voisin.
    assert_eq!((own.count, own.total), (1, 2));
}

#[test]
fn le_bouton_grise_dit_pourquoi() {
    let document = network();
    let why = |chosen: &[&str]| {
        let chosen: Vec<ObjectId> = chosen.iter().map(|name| id(name)).collect();
        centre(&document, &chosen)
            .map(|own| own.name.clone())
            .map_err(|why| why.text())
    };
    assert_eq!(why(&["SW"]).unwrap(), "SW");
    let first = "Choisissez d'abord un équipement.";
    assert_eq!(why(&[]).unwrap_err(), first);
    assert_eq!(why(&["1"]).unwrap_err(), first);
    assert_eq!(why(&["SW", "PC"]).unwrap_err(), "Choisissez un seul équipement.");
    assert_eq!(
        why(&["SEUL"]).unwrap_err(),
        "SEUL n'a aucun câble sur cette page."
    );
    assert_eq!(Why::Several.notice().text, "Choisissez un seul équipement.");
}

#[test]
fn les_phrases() {
    let own = near(&network(), "SW");
    assert_eq!(own.line(), "SW et 2 voisins, sur 6");
    assert_eq!(own.spoken(), "Voisinage de SW\u{a0}: 3 équipements sur 6.");
    assert_eq!(texts::more(4), "+\u{a0}4");
    assert_eq!(texts::others(1), "1 autre câble");
    assert_eq!(texts::others(4), "4 autres câbles");
    assert_eq!(
        texts::spoken_more("CORE", 4),
        "CORE, 4 autres câbles\u{a0}: passer à son voisinage"
    );
    // Un nom sans fin ne pousse pas le reste hors du pied.
    let long = Neighbours {
        name: "N".repeat(200),
        ..own
    };
    assert!(long.line().chars().count() < 70 && long.line().ends_with("et 2 voisins, sur 6"));
}

#[test]
fn un_changement_cache_se_reconnait() {
    let before = network();
    let own = near(&before, "SW");
    let touches = |after: &Document| touches_hidden((&before, &own), (after, &near(after, "SW")));
    let moved = |name: &str| {
        let devices = before.devices().iter().cloned().map(|mut own| {
            own.position.x += if own.id == id(name) { 20.0 } else { 0.0 };
            own
        });
        Document::new("Essai", devices.collect(), before.links().to_vec()).unwrap()
    };
    assert!(!touches(&before));
    assert!(!touches(&moved("SW")) && !touches(&moved("CORE")));
    assert!(touches(&moved("FW")));
    let without = |name: &str| {
        let devices = before.devices().iter().filter(|own| own.id != id(name));
        let links = before.links().iter();
        let links = links.filter(|own| own.a.device != id(name) && own.b.device != id(name));
        Document::new("Essai", devices.cloned().collect(), links.cloned().collect()).unwrap()
    };
    // Les câbles cachés d'un voisin partent avec lui : son « + 2 » le disait.
    assert!(!touches(&without("CORE")));
    assert!(touches(&without("SRV")));
    let links = before.links().iter().filter(|own| own.id != id("6"));
    let cut = Document::new("Essai", before.devices().to_vec(), links.cloned().collect()).unwrap();
    assert!(touches(&cut));
}
