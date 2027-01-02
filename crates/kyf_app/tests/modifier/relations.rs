//! Les relations à l'écran : ce que l'on en voit, ce qui ressort, ce qu'un fichier en garde, et ce que l'on en dit.

use crate::session::settle;
use kyf_app::clipboard::Clipboard;
use kyf_app::files::{self, Access};
use kyf_app::relations as said;
use kyf_app::session::relations::{MANY, Relations, Strength};
use kyf_app::session::{Insets, Session};
use kyf_app::shortcuts::Action;
use kyf_app::texts;
use kyf_app::tools::Tools;
use kyf_edit::{Command, PageCommand, RelationSetting};
use kyf_model::{
    Device, Document, Link, Medium, ObjectId, Page, Position, Relation, RelationKind, Status, VlanId,
};
use kyf_scene::{Point, Rect, Shape};
use std::time::{Duration, Instant};

const ZONES: &[u8] = include_bytes!("../../../../testdata/format/format-1-zones.kyftopo");

fn id(text: &str) -> ObjectId {
    ObjectId::new(text)
}

fn device(name: &str, x: f64, y: f64) -> Device {
    Device::new(id(name), "serveur", name, Position { x, y })
}

fn relation(rank: usize, a: &str, b: &str) -> Relation {
    Relation::new(id(&format!("r{rank}")), RelationKind::Dependency, id(a), id(b))
}

/// Trois équipements en triangle, et ces relations.
fn session(relations: Vec<Relation>) -> Session {
    let devices = vec![
        device("SRV-Web", 200.0, 200.0),
        device("SRV-Base", 600.0, 200.0),
        device("NAS", 400.0, 500.0),
    ];
    let document = Document::new("", devices, vec![]).unwrap();
    let mut session = Session::new(document.with_relations(relations).unwrap());
    session.resize(900.0, 700.0);
    session
}

fn three() -> Session {
    session(vec![
        relation(0, "SRV-Web", "SRV-Base"),
        relation(1, "SRV-Base", "NAS"),
        relation(2, "NAS", "SRV-Web"),
    ])
}

/// Les rangs de celles que l'on voit, et comment.
fn seen(session: &Session) -> Vec<(usize, Strength)> {
    let all = session.seen_relations().into_iter();
    all.map(|own| (own.relation.relations[0], own.strength)).collect()
}

use Strength::{Pale, Plain, Strong};

#[test]
fn celles_de_l_equipement_choisi_ressortent() {
    let mut session = three();
    assert_eq!(session.relations(), Relations::All);
    assert_eq!(seen(&session), [(0, Plain), (1, Plain), (2, Plain)]);
    session.select(Some(id("NAS")));
    assert_eq!(seen(&session), [(0, Pale), (1, Strong), (2, Strong)]);
    session.show_relations(Relations::Chosen);
    assert_eq!(seen(&session), [(1, Strong), (2, Strong)]);
    assert_eq!(session.hidden_relations(), 3);
    session.select(None);
    assert_eq!(seen(&session), []);
    session.show_relations(Relations::Hidden);
    session.select(Some(id("NAS")));
    assert_eq!(seen(&session), []);
    session.show_relations(Relations::All);
    assert_eq!((seen(&session).len(), session.hidden_relations()), (3, 0));
}

/// Dès vingt et une, le départ est « Du choisi ». Un choix l'emporte, et passe à « Présenter » et au schéma relu.
#[test]
fn beaucoup_de_relations_attendent_un_choix() {
    let many = |count: usize| {
        let all = (0..count).map(|rank| Relation {
            name: format!("flux {rank}"),
            ..relation(rank, "SRV-Web", if rank % 2 == 0 { "SRV-Base" } else { "NAS" })
        });
        session(all.collect())
    };
    assert_eq!(many(MANY - 1).relations(), Relations::All);
    assert_eq!(said::many(&many(MANY - 1)), None);
    let mut session = many(64);
    assert_eq!(session.relations(), Relations::Chosen);
    assert_eq!(
        said::many(&session).unwrap().to_string(),
        "64 relations sur cette page : celles de l'équipement choisi se montrent."
    );
    session.show_relations(Relations::All);
    assert_eq!(said::many(&session), None);
    let mut again = many(64);
    again.look_like(&session);
    assert_eq!(again.relations(), Relations::All);
    let deck = kyf_app::presenting::Deck::new(&session);
    assert_eq!(deck.session().relations(), Relations::All);
}

/// Suivre un VLAN cache les relations.
#[test]
fn la_vue_vlan_cache_les_relations() {
    let mut session = three();
    let number = VlanId::new(10).unwrap();
    let declare = Command::DeclareVlan {
        number,
        name: "Serveurs".to_owned(),
        color: None,
    };
    session.play(&declare).unwrap();
    settle(&mut session);
    assert_eq!(seen(&session).len(), 3);
    session.follow(Some(number));
    settle(&mut session);
    assert_eq!((seen(&session).len(), session.hidden_relations()), (0, 3));
}

/// Pendant un déplacement, puis jusqu'au plan qui le montre, l'arc suit ses équipements.
#[test]
fn un_arc_suit_l_equipement_que_l_on_tire() {
    let mut session = three();
    let centers = |session: &Session| {
        let all = session.seen_relations();
        let own = all.iter().find(|own| own.relation.relations[0] == 0).unwrap();
        (own.relation.centers, own.relation.word.is_some())
    };
    let start = [Point::new(200.0, 200.0), Point::new(600.0, 200.0)];
    assert_eq!(centers(&session), (start, true));
    session.start_drag(vec![id("SRV-Base")]).unwrap();
    session.drag_to(Point::new(40.0, 80.0)).unwrap();
    let moved = [start[0], Point::new(640.0, 280.0)];
    assert_eq!(centers(&session), (moved, false));
    session.end_drag().unwrap();
    assert_eq!(centers(&session), (moved, false));
    settle(&mut session);
    assert_eq!(centers(&session), (moved, true));
}

/// Une relation retirée ne se voit plus, même avant le plan suivant.
#[test]
fn une_relation_retiree_disparait_tout_de_suite() {
    let mut session = three();
    let objects = vec![id("r1")];
    let report = session.play(&Command::Delete { objects }).unwrap().unwrap();
    assert!(session.draft().is_some());
    assert_eq!(seen(&session), [(0, Plain), (2, Plain)]);
    let notice = texts::removed(&report, session.version()).unwrap();
    assert_eq!(notice.to_string(), "SRV-Base utilise NAS : relation retirée.");
    assert!(notice.removes && notice.undoes.is_some());
    assert!(session.undo().unwrap());
    assert_eq!(seen(&session).len(), 3);
}

#[test]
fn un_equipement_retire_compte_ses_relations() {
    let mut session = three();
    let plug = |device: &str| kyf_edit::Plug {
        device: id(device),
        port: kyf_edit::PlugPort::Unnamed,
    };
    let (a, b) = (plug("SRV-Web"), plug("SRV-Base"));
    session.play(&Command::Connect { a, b, medium: None }).unwrap();
    session.select(Some(id("SRV-Base")));
    let report = session.delete_selection().unwrap();
    let text = texts::removed(&report, session.version()).unwrap().to_string();
    assert_eq!(text, "SRV-Base retiré, avec 1 câble et 2 relations.");
    assert!(session.undo().unwrap());
    let objects = ["r0", "r1"].map(id).to_vec();
    let report = session.play(&Command::Delete { objects }).unwrap().unwrap();
    let text = texts::removed(&report, session.version()).unwrap().to_string();
    assert_eq!(text, "2 relations retirées.");
}

#[test]
fn un_refus_dit_quoi_faire() {
    let mut session = three();
    let mut refused = |a: &str, b: &str, kind, name: &str| {
        let (a, b, name) = (id(a), id(b), name.to_owned());
        let refused = session.play(&Command::Relate { a, b, kind, name });
        texts::refused(&refused.unwrap_err()).to_string()
    };
    use RelationKind::{Dependency, Vpn};
    assert_eq!(
        refused("NAS", "NAS", Dependency, ""),
        "Une relation va d'un équipement à un autre."
    );
    assert_eq!(
        refused("SRV-Web", "SRV-Base", Dependency, ""),
        "SRV-Web utilise déjà SRV-Base. Donnez un nom pour les distinguer."
    );
    assert_eq!(
        refused("NAS", "SRV-Base", Vpn, &"x".repeat(121)),
        "Le nom d'une relation a 120 caractères au plus."
    );
}

/// Un fichier qui a des relations se modifie, et les garde toutes, celle d'une sorte inconnue comprise.
#[test]
fn un_fichier_a_relations_se_modifie_et_les_garde() {
    let mut session = files::open(ZONES).unwrap().session;
    assert_eq!(session.access(), &Access::Write);
    let save = |session: &Session| session.saving().bytes(None).unwrap();
    let first = save(&session);
    let all = session.document().relations().to_vec();
    let newer: Vec<ObjectId> = all
        .iter()
        .map(|own| own.id.clone())
        .filter(|id| session.has_newer_kind(id))
        .collect();
    let [newer] = &*newer else { panic!("{newer:?}") };
    let text = said::spoken(&session, newer).unwrap();
    assert!(text.starts_with("Relation d'une sorte inconnue : "), "{text}");

    let moved = session.document().devices()[0].id.clone();
    let by = Position { x: 20.0, y: 0.0 };
    let objects = vec![moved];
    session.play(&Command::Move { objects, by }).unwrap();
    let again = files::open(&save(&session)).unwrap().session;
    assert!(again.has_newer_kind(newer));
    assert_eq!(again.document().relations(), all);
    assert!(session.undo().unwrap());
    assert!(save(&session) == first);

    // En choisir une la remplace, même celle que le document lisait déjà ; annuler la rend.
    only(&mut session, newer);
    let first = save(&session);
    for kind in [RelationKind::Dependency, RelationKind::Vpn] {
        let setting = RelationSetting::Kind(kind);
        let relation = newer.clone();
        let set = Command::SetRelation { relation, setting };
        assert!(session.play(&set).unwrap().is_some(), "{kind:?}");
        assert!(!session.has_newer_kind(newer));
        let again = files::open(&save(&session)).unwrap().session;
        assert!(!again.has_newer_kind(newer));
        assert!(session.undo().unwrap() && session.has_newer_kind(newer));
        assert!(save(&session) == first, "{kind:?}");
    }
}

/// Ne laisse que cette relation.
fn only(session: &mut Session, kept: &ObjectId) {
    let all = session.document().relations().iter().map(|own| own.id.clone());
    let objects = all.filter(|id| id != kept).collect();
    session.play(&Command::Delete { objects }).unwrap();
}

/// Une relation d'une sorte inconnue le dit sur le plan, et n'a pas de flèche : on ne sait pas dans quel sens elle va.
#[test]
fn une_sorte_inconnue_se_dit_sur_le_plan() {
    let mut session = files::open(ZONES).unwrap().session;
    let all = session.document().relations().iter().map(|own| own.id.clone());
    let newer = all.into_iter().find(|id| session.has_newer_kind(id)).unwrap();
    only(&mut session, &newer);
    for page in 0..session.document().page_count() {
        session.go_to_page(page);
        settle(&mut session);
        let shown = session.sheet().relations();
        for own in &session.scene().relations {
            let [rank] = &*own.relations else { continue };
            if session.has_newer_kind(&shown[*rank].id) {
                assert_eq!(own.arrows, [false; 2]);
                if let Some(word) = own.word.as_ref().filter(|_| shown[*rank].name.is_empty()) {
                    assert!(word.lines[0].text().starts_with("sorte inconnue"), "{word:?}");
                }
                return;
            }
        }
    }
    panic!("aucune");
}

#[test]
fn une_relation_se_lit_a_voix_haute() {
    let mut all = vec![relation(0, "SRV-Web", "SRV-Base"), relation(1, "NAS", "SRV-Web")];
    all[0].name = "SQL".to_owned();
    (all[1].kind, all[1].status) = (RelationKind::Vpn, Status::Planned);
    let session = session(all);
    assert_eq!(
        said::spoken(&session, &id("r0")).unwrap(),
        "Relation : SRV-Web utilise SRV-Base, SQL. En service."
    );
    assert_eq!(
        said::spoken(&session, &id("r1")).unwrap(),
        "Relation : Tunnel VPN : NAS et SRV-Web. Prévu."
    );
    assert_eq!(said::spoken(&session, &id("absent")), None);
}

/// Un schéma de deux pages : SRV-Web sur la première, les autres sur la seconde.
fn two_pages() -> Session {
    let page = |name: &str| Page {
        id: id(name),
        name: name.to_owned(),
    };
    let on = |device: Device, page: &str| Device {
        page: Some(id(page)),
        ..device
    };
    let devices = vec![
        on(device("SRV-Web", 200.0, 200.0), "Siège"),
        on(device("SW-Core", 600.0, 200.0), "Siège"),
        on(device("SRV-Base", 200.0, 200.0), "Secours"),
        on(device("NAS", 500.0, 200.0), "Secours"),
    ];
    let link = Link::new(id("l"), id("SRV-Web"), id("SW-Core"), Medium::Copper);
    let pages = vec![page("Siège"), page("Secours")];
    let document = Document::paged("", pages, devices, vec![link]).and_then(|own| {
        own.with_relations(vec![
            relation(0, "SRV-Web", "SRV-Base"),
            relation(1, "NAS", "SRV-Web"),
            relation(2, "SRV-Base", "NAS"),
            relation(3, "SRV-Web", "SRV-Base"),
        ])
    });
    let mut session = Session::new(document.unwrap());
    session.resize(900.0, 700.0);
    session
}

/// Vers une autre page, rien ne se montre tant que l'équipement n'est pas choisi. Un renvoi alors pour chaque équipement, et aucun ne
/// touche un équipement, un nom ni un autre renvoi.
#[test]
fn un_renvoi_ne_se_montre_que_si_l_equipement_est_choisi() {
    let mut session = two_pages();
    assert!(session.leading_relations().is_empty() && seen(&session).is_empty());
    session.select(Some(id("SW-Core")));
    assert!(session.leading_relations().is_empty());
    session.select(Some(id("SRV-Web")));
    let all: Vec<_> = session.leading_relations().to_vec();
    let others: Vec<_> = all.iter().flat_map(|own| own.others.clone()).collect();
    assert_eq!(others, [(id("SRV-Base"), 1), (id("NAS"), 1)]);
    let name = |rank: usize| (all[rank].exit.name.text(), all[rank].exit.page.text());
    assert_eq!([name(0), name(1)], [("SRV-Base", "Secours"), ("NAS", "Secours")]);
    for zoom in [0.55, 1.0, 1.5, 2.5] {
        session.zoom_to(zoom, Point::new(200.0, 200.0));
        let view = session.view();
        let frames = session
            .leading_relations()
            .iter()
            .map(|own| view.exit(&own.exit, true).frame);
        let frames: Vec<Rect> = frames.map(Option::unwrap).collect();
        assert!(!frames[0].intersects(&frames[1]), "{zoom}");
        for frame in &frames {
            let at = session.leading_at(frame.center()).unwrap();
            assert!(!at.others.is_empty());
            for item in &session.scene().items {
                let place = match &item.shape {
                    Shape::Label(label) => view.label(label).map(|label| label.place),
                    Shape::Icon { .. } => item.on_screen(&view),
                    _ => None,
                };
                assert!(
                    !place.is_some_and(|place| place.intersects(frame)),
                    "{zoom} {item:?}"
                );
            }
        }
    }
    session.show_relations(Relations::Hidden);
    assert!(session.leading_relations().is_empty());
    session.show_relations(Relations::Chosen);
    assert_eq!(session.leading_relations().len(), 2);
    session.go_to_page(1);
    settle(&mut session);
    assert_eq!(seen(&session), []);
}

/// Un mot qui ressort ne couvre pas le nom que le choix révèle, à aucun zoom.
#[test]
fn un_mot_choisi_ne_couvre_aucun_texte() {
    let all = (0..18).map(|rank| {
        let names = ["SRV-Web", "SRV-Base", "NAS"];
        relation(rank, names[rank % 3], names[(rank + 1) % 3])
    });
    let mut session = session(all.collect());
    session.fit(Insets::default());
    for zoom in [0.4, 0.55, 0.7, 1.0, 1.4, 2.0] {
        session.zoom_to(zoom, Point::new(450.0, 350.0));
        for chosen in ["SRV-Web", "SRV-Base", "NAS"] {
            session.select(Some(id(chosen)));
            let view = session.view();
            let words = session.seen_relations().into_iter().filter_map(|own| {
                let word = own.relation.word.as_ref()?;
                Some(view.label(word)?.place)
            });
            let words: Vec<Rect> = words.collect();
            let items = session
                .visible(0.0)
                .chain(session.revealed().map(|(item, _)| item));
            for item in items {
                let place = match &item.shape {
                    Shape::Label(label) => view.label(label).map(|label| label.place),
                    Shape::Icon { .. } => item.on_screen(&view),
                    _ => None,
                };
                let hits = |word: &Rect| place.is_some_and(|place| place.intersects(word));
                assert!(!words.iter().any(hits), "{zoom} {chosen} {item:?}");
            }
        }
    }
}

/// Retirer la page d'un équipement retire ses relations, et le dit.
#[test]
fn une_page_retiree_compte_ses_relations() {
    let mut session = two_pages();
    let remove = Command::Pages(PageCommand::Remove { page: 1 });
    let report = session.play(&remove).unwrap().unwrap();
    let text = kyf_app::page_texts::page_removed(&report, session.version());
    assert_eq!(
        text.unwrap().to_string(),
        "Page Secours retirée. 2 équipements n'étaient que là : ils quittent le schéma, avec 4 relations."
    );
}

/// 2 000 équipements choisis et 20 000 relations : chaque cran de zoom reste court, sans calcul au carré.
#[test]
fn tout_choisir_ne_ralentit_pas_le_zoom() {
    let devices = (0..2_000_u32).map(|rank| {
        let (x, y) = (f64::from(rank % 50) * 180.0, f64::from(rank / 50) * 170.0);
        device(&format!("SRV-{rank}"), x, y)
    });
    let all = (0..20_000_usize).map(|rank| {
        let (a, b) = (rank * 7 % 2_000, (rank * 7 + 1 + rank % 53) % 2_000);
        relation(rank, &format!("SRV-{a}"), &format!("SRV-{b}"))
    });
    let document = Document::new("", devices.collect(), Vec::new()).unwrap();
    let mut session = Session::new(document.with_relations(all.collect()).unwrap());
    session.show_relations(Relations::All);
    session.select_all();
    let start = Instant::now();
    for zoom in [0.6, 0.8, 1.0, 1.2, 1.4] {
        session.zoom_to(zoom, Point::default());
    }
    let took = start.elapsed() / 5;
    println!("un cran de zoom : {took:?}");
    assert!(took < Duration::from_secs(1), "{took:?}");
}

/// Le mot que le fichier écrit pour la sorte de chaque relation, trié.
fn written(session: &Session) -> Vec<String> {
    let bytes = session.saving().bytes(None).unwrap();
    let again = files::open(&bytes).unwrap().session;
    let all = again.document().relations().iter();
    let mut all: Vec<String> = all.map(|own| own.id.as_str().to_owned()).collect();
    all.retain(|own| again.has_newer_kind(&id(own)));
    all.sort();
    all
}

/// Le schéma d'essai, avec sa seule relation d'une sorte inconnue, ses deux équipements choisis.
fn lone_newer() -> (Session, ObjectId) {
    let mut session = files::open(ZONES).unwrap().session;
    let all = session.document().relations().iter().map(|own| own.id.clone());
    let newer = all.into_iter().find(|id| session.has_newer_kind(id)).unwrap();
    only(&mut session, &newer);
    let [own] = session.document().relations() else {
        panic!("une seule")
    };
    let ends = [own.a.clone(), own.b.clone()];
    let page = session.page_with(&newer).unwrap();
    session.go_to_page(page);
    settle(&mut session);
    session.select_only(ends);
    assert_eq!(session.selection().len(), 2);
    (session, newer)
}

/// Dupliquer, ou coller dans un autre schéma, garde la sorte que cette version ne connaît pas : elle ne devient pas « utilise ».
#[test]
fn une_copie_garde_une_sorte_inconnue() {
    let (mut session, newer) = lone_newer();
    let first = session.saving().bytes(None).unwrap();
    let (mut tools, mut clipboard) = (Tools::default(), Clipboard::default());
    tools.act(Action::Duplicate, &mut session, &mut clipboard);
    let copy = session.document().relations().last().unwrap().id.clone();
    assert_ne!(copy, newer);
    assert!(session.has_newer_kind(&copy), "elle est devenue « utilise »");
    assert_eq!(written(&session).len(), 2);
    assert!(session.undo().unwrap());
    assert!(!session.has_newer_kind(&copy));
    assert!(session.saving().bytes(None).unwrap() == first);
    assert!(session.redo().unwrap());
    assert!(session.has_newer_kind(&copy) && written(&session).len() == 2);

    // D'un schéma à l'autre.
    let (mut session, _) = lone_newer();
    tools.act(Action::Copy, &mut session, &mut clipboard);
    let mut other = three();
    tools.act(Action::Paste, &mut other, &mut clipboard);
    let copy = other.document().relations().last().unwrap().id.clone();
    assert_eq!(other.document().relations().len(), 4);
    assert!(
        other.has_newer_kind(&copy),
        "collée, elle est devenue « utilise »"
    );
    assert_eq!(written(&other), [copy.as_str()]);
}

/// Chaque sorte, avec et sans nom, s'enregistre et se relit telle quelle. Lui donner un nom, puis le retirer, ne change pas sa sorte.
#[test]
fn chaque_sorte_se_relit_avec_et_sans_nom() {
    let words = said::WORDS.iter().chain(said::OTHERS);
    for word in words {
        let mut session = session(vec![Relation::new(
            id("r"),
            word.kind,
            id("SRV-Web"),
            id("SRV-Base"),
        )]);
        for name in ["ICMP", "Sauvegarde", "Surveillance", ""] {
            let command = Command::SetRelation {
                relation: id("r"),
                setting: RelationSetting::Name(name.to_owned()),
            };
            session.play(&command).unwrap();
            let bytes = session.saving().bytes(None).unwrap();
            let again = files::open(&bytes).unwrap().session;
            for own in [&session, &again] {
                let [own] = own.document().relations() else {
                    panic!("une seule")
                };
                assert_eq!((own.kind, &*own.name), (word.kind, name), "{}", word.text);
            }
            assert!(!again.has_newer_kind(&id("r")));
            assert_eq!(again.access(), &Access::Write);
            let line = said::line(again.document(), &again.document().relations()[0], false);
            assert_eq!(
                line,
                said::line(session.document(), &session.document().relations()[0], false)
            );
        }
    }
}
