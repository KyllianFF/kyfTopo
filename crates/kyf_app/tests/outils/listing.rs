//! Les relations d'un équipement et celles du schéma : ce que lisent le tiroir, le panneau et la petite barre.

use crate::{Bench, device, id, trio};
use kyf_app::details::Field;
use kyf_app::relations::listing::{Entry, Listing, Side, among, explained, listing, of_device, refused};
use kyf_app::relations::{OTHERS, WORDS};
use kyf_app::session::{Beside, Insets, Session};
use kyf_app::shortcuts::Action;
use kyf_app::{Command, RelationSetting, model};
use kyf_model::{Device, Document, Page, Relation, RelationKind};
use kyf_scene::{Point, Rect};
use model::ObjectId;

fn relation(own: &str, [a, b]: [&str; 2], kind: RelationKind, name: &str) -> Relation {
    Relation {
        name: name.to_owned(),
        ..Relation::new(id(own), kind, id(a), id(b))
    }
}

fn network() -> Document {
    let all = vec![
        relation("r1", ["b", "a"], RelationKind::DataFlow, "HTTPS"),
        relation("r2", ["a", "c"], RelationKind::Vpn, ""),
        relation("r3", ["a", "b"], RelationKind::Dependency, "SQL"),
        relation("r4", ["b", "c"], RelationKind::DataFlow, "Sauvegarde"),
    ];
    trio().with_relations(all).unwrap()
}

fn lines(listing: &Listing, text: &str, kind: Option<&str>) -> Vec<String> {
    let found = listing.find(text, kind);
    let found = found.iter().map(|entry| match entry {
        Entry::Head(title, count) => format!("{title} {count}"),
        Entry::Row(row) => format!("- {} {} {}", row.ends[0], row.ends[1], row.note),
    });
    found.collect()
}

/// D'abord ce dont il a besoin, puis ce qui n'a pas de sens, puis ce qui vient à lui.
#[test]
fn un_equipement_liste_ses_relations_par_sens() {
    let session = Session::new(network());
    let own = of_device(&session, &id("a"));
    let own: Vec<_> = own
        .iter()
        .map(|own| (own.side, &*own.other, &*own.what))
        .collect();
    let wanted = [
        (Side::Out, "B", "utilise · SQL"),
        (Side::Both, "C", "Tunnel VPN"),
        (Side::In, "B", "flux vers · HTTPS"),
    ];
    assert_eq!(own, wanted);
}

#[test]
fn un_equipement_d_une_autre_page_dit_laquelle() {
    let page = |own: &str, name: &str| Page {
        id: id(own),
        name: name.to_owned(),
    };
    let pages = vec![page("p1", "Siège"), page("p2", "Annexe")];
    let far = Device {
        page: Some(id("p2")),
        ..device("z", 0.0, 0.0)
    };
    let mut devices = trio().devices().to_vec();
    devices.iter_mut().for_each(|own| own.page = Some(id("p1")));
    devices.push(far);
    let document = Document::paged("Deux", pages, devices, Vec::new()).unwrap();
    let all = vec![relation("r", ["a", "z"], RelationKind::Authentication, "")];
    let mut session = Session::new(document.with_relations(all).unwrap());
    let own = of_device(&session, &id("a"));
    assert_eq!(own[0].page.as_deref(), Some("Annexe"));
    assert!(
        own[0].spoken.ends_with("Sur une autre page, Annexe."),
        "{}",
        own[0].spoken
    );
    // Une relation entre deux pages se voit d'abord sur celle que l'on regarde, sinon sur celle de son premier équipement.
    assert_eq!(session.page_with(&id("r")), Some(0));
    session.go_to_page(1);
    assert_eq!(of_device(&session, &id("z"))[0].page.as_deref(), Some("Siège"));
    assert_eq!(listing(&session).summary(), "1 relation · 2 pages");
}

#[test]
fn celles_du_schema_se_rangent_par_sorte_et_se_cherchent() {
    let listing = listing(&Session::new(network()));
    assert_eq!(listing.summary(), "4 relations");
    let wanted = [
        "Utilise 1",
        "- A B SQL",
        "Flux vers 2",
        "- B A HTTPS",
        "- B C Sauvegarde",
        "Tunnel VPN avec 1",
        "- A C ",
    ];
    assert_eq!(lines(&listing, "", None), wanted);
    assert_eq!(
        lines(&listing, " sauveg ", None),
        ["Flux vers 1", "- B C Sauvegarde"]
    );
    assert_eq!(lines(&listing, "", Some("Utilise")), ["Utilise 1", "- A B SQL"]);
    assert!(lines(&listing, "rien", None).is_empty());
    let kinds: Vec<_> = listing.kinds().collect();
    assert_eq!(kinds, [("Utilise", 1), ("Flux vers", 2), ("Tunnel VPN avec", 1)]);
}

/// Toutes les sortes ont leur phrase, qui nomme les équipements dans le bon sens.
#[test]
fn chaque_sorte_s_explique() {
    let document = network();
    for word in WORDS.iter().chain(OTHERS) {
        let own = relation("x", ["a", "b"], word.kind, "");
        let text = explained(&document, &own, false).unwrap();
        assert!(text.ends_with('.') && text.len() > 20, "{} : {text}", word.text);
        assert_eq!(explained(&document, &own, true), None);
    }
    let own = relation("x", ["a", "b"], RelationKind::Dependency, "");
    let text = explained(&document, &own, false).unwrap();
    assert_eq!(text, "Si B s'arrête, A ne marche plus, ou moins bien.");
}

/// Le nom et la sorte sont deux choses : chaque changement de l'un laisse l'autre. Un seul pas.
#[test]
fn changer_de_sorte_garde_le_nom() {
    let mut bench = Bench::new(network(), 1.0);
    for (rank, word) in WORDS.iter().chain(OTHERS).skip(1).enumerate() {
        let setting = RelationSetting::Kind(word.kind);
        let relation = id("r3");
        bench
            .session
            .play(&Command::SetRelation { relation, setting })
            .unwrap();
        let now = bench.session.relation(&id("r3")).unwrap();
        assert_eq!((now.kind, &*now.name), (word.kind, "SQL"));
        assert_eq!(bench.steps(), rank + 1);
    }
}

/// Un vieux schéma le dit par un flux nommé « Sauvegarde » et une administration nommée « Surveillance » : ils restent ce qu'ils sont.
#[test]
fn un_nom_ne_fait_pas_une_sorte() {
    let document = network();
    let old = [
        (RelationKind::DataFlow, "Sauvegarde", "B a un flux vers C"),
        (RelationKind::Management, "Surveillance", "B administre C"),
    ];
    for (kind, name, said) in old {
        let own = relation("x", ["b", "c"], kind, name);
        assert_eq!(kyf_app::relations::line(&document, &own, false), said);
    }
}

#[test]
fn le_formulaire_dit_d_avance_ce_qui_sera_refuse() {
    let document = network();
    let (a, b) = (id("a"), id("b"));
    let uses = &WORDS[0];
    assert_eq!(refused(&document, [&a, &b], uses, ""), None);
    let taken = refused(&document, [&a, &b], uses, "SQL").unwrap();
    assert_eq!(
        taken,
        "A utilise déjà B. Donnez un autre nom pour les distinguer."
    );
    let own = refused(&document, [&a, &a], uses, "").unwrap();
    assert_eq!(own, "Une relation va d'un équipement à un autre.");
    // Dans les deux sens, un tunnel est le même.
    assert!(refused(&document, [&id("c"), &a], &OTHERS[2], "").is_some());
}

#[test]
fn le_champ_du_nom_ecrit_la_relation() {
    let mut session = Session::new(network());
    let command = Field::RelationName.command(&id("r2"), " Site  B ").unwrap();
    session.play(&command).unwrap();
    assert_eq!(session.relation(&id("r2")).unwrap().name, "Site B");
    assert_eq!(Field::RelationName.most(), 120);
    assert!(!Field::RelationName.keeps("SQL", ""), "un nom se vide");
}

/// La petite barre se pose près de l'arc, sans cacher ses équipements ni son mot.
#[test]
fn la_petite_barre_se_pose_pres_de_l_arc() {
    let mut bench = Bench::new(network(), 1.0);
    let own = id("r4");
    bench.session.select(Some(own.clone()));
    let free = Rect::from_points(Point::new(12.0, 60.0), Point::new(1188.0, 930.0));
    let size = Point::new(380.0, 42.0);
    let found = Beside::default().find(&bench.session, &[&own], &[size], &free);
    let (corner, _) = found.expect("elle a sa place");
    let bar = Rect::from_points(corner, Point::new(corner.x + size.x, corner.y + size.y));
    for end in ["b", "c"] {
        assert!(!bar.intersects(&bench.session.place(&id(end)).unwrap()), "{end}");
    }
    let arc = bench.session.place(&own).unwrap();
    assert!(bar.expand(200.0).intersects(&arc), "{bar:?} {arc:?}");
}

/// Changer de page garde la relation en main ; prendre autre chose y renonce.
#[test]
fn la_relation_en_main_se_pose_et_se_reprend() {
    let mut bench = Bench::new(trio(), 1.0);
    bench.act(Action::Relate);
    bench.click(0.0, 0.0);
    let own = bench.tools.lay_relation();
    assert!(own.is_some() && bench.tools.relating().is_none());
    bench.tools.lift_relation(own);
    let start: Option<ObjectId> = bench
        .tools
        .relating()
        .and_then(|own| own.start(&bench.session).cloned());
    assert_eq!(start, Some(id("a")));
    let own = bench.tools.lay_relation();
    bench.act(Action::Connect);
    bench.tools.lift_relation(own);
    assert!(bench.tools.relating().is_none());
}

#[test]
fn une_relation_choisie_amene_la_vue_a_elle() {
    let mut bench = Bench::new(network(), 1.0);
    bench.session.pan_by(5000.0, 0.0);
    bench.session.arrive_at_relation(&id("r4"), Insets::default());
    assert_eq!(bench.chosen(), ["r4"]);
    for end in ["b", "c"] {
        let place = bench.session.place(&id(end)).unwrap();
        assert!(place.min.x >= 0.0 && place.max.x <= 1200.0, "{end} {place:?}");
    }
}

/// Cinq mille relations entre les deux mêmes : leur liste se lit d'une traite, et l'on sait tout de suite qu'un seul arc les réunit.
#[test]
fn cinq_mille_relations_d_un_arc_se_lisent_vite() {
    let all = (0..5_000).map(|rank| {
        let (own, name) = (format!("r{rank}"), format!("n{rank}"));
        relation(&own, ["a", "b"], RelationKind::DataFlow, &name)
    });
    let mut session = Session::new(trio().with_relations(all.collect()).unwrap());
    let ids: Vec<ObjectId> = session
        .document()
        .relations()
        .iter()
        .map(|own| own.id.clone())
        .collect();
    session.select_only(ids.clone());
    let start = std::time::Instant::now();
    assert!(session.share_an_arc(&session.only_relations()));
    assert_eq!(of_device(&session, &id("a")).len(), 5_000);
    assert_eq!(among(&session, &ids).0.len(), 5_000);
    let took = start.elapsed();
    println!("5 000 relations d'un arc : {took:?}");
    assert!(took < std::time::Duration::from_millis(400), "{took:?}");
}
