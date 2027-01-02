//! Plusieurs pages dans un schéma ouvert : celle que l'on regarde, et ce que deviennent les autres.

use crate::Dice;
use crate::session::{picture, settle};
use kyf_app::clipboard::Clipboard;
use kyf_app::files;
use kyf_app::samples;
use kyf_app::session::{Insets, Refused, Session};
use kyf_app::shortcuts::Action;
use kyf_app::texts;
use kyf_app::tools::{Effect, Tools, landing};
use kyf_edit::{BundleEnd, Command, PageCommand, Plug, PlugPort, ViewSetting, VlanChange};
use kyf_model::{
    Area, CableShape, Device, Document, End, Extent, Interface, LabelSettings, Link, Medium, Note, NoteKind,
    ObjectId, Page, Position, Presence, Settings, VlanId,
};
use kyf_scene::{Point, Scene, View};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

const PAGES: &[u8] = include_bytes!("../../../../testdata/format/format-1-pages.kyftopo");

fn save(session: &Session) -> Vec<u8> {
    session.saving().bytes(None).unwrap()
}

fn open(document: Document) -> Session {
    let mut session = Session::new(document);
    session.resize(1200.0, 800.0);
    session
}

fn siege() -> Session {
    open(samples::siege().unwrap())
}

fn play(session: &mut Session, command: PageCommand) {
    session.play(&Command::Pages(command)).unwrap().unwrap();
}

/// Les premiers équipements de la page.
fn devices(session: &Session, count: usize) -> Vec<ObjectId> {
    let devices = session.sheet().devices().iter().take(count);
    devices.map(|device| device.id.clone()).collect()
}

fn ids(document: &Document) -> Vec<&ObjectId> {
    document.devices().iter().map(|device| &device.id).collect()
}

fn page_id(session: &Session) -> Option<ObjectId> {
    let page = session.document().pages().get(session.page());
    page.map(|page| page.id.clone())
}

/// Le siège, et deux de ses équipements sur une seconde page, que l'on ne regarde pas.
fn two() -> Session {
    let mut session = siege();
    let objects = devices(&session, 2);
    let show = PageCommand::Show {
        objects,
        from: 0,
        on: None,
    };
    play(&mut session, show);
    session
}

#[test]
fn une_page_neuve_se_regarde_et_annuler_ramene_a_celle_d_avant() {
    let mut session = siege();
    let (before, scene) = (session.document().clone(), picture(&session));
    play(&mut session, PageCommand::Add { after: 0 });
    assert_eq!((session.page(), session.sheet().devices().len()), (1, 0));
    assert_eq!(session.spoken_page(), "Page 2 sur 2 : Page 2.");
    // Ce que l'on pose va sur cette page.
    let add = Command::Add {
        kind: "switch".to_owned(),
        at: Position { x: 0.0, y: 0.0 },
    };
    session.play(&add).unwrap().unwrap();
    assert_eq!(session.sheet().devices().len(), 1);
    assert_eq!(session.document().devices().len(), before.devices().len() + 1);

    session.go_to_page(0);
    assert!(picture(&session) == scene);
    // Le dernier pas s'est fait sur l'autre page : l'annuler y ramène.
    assert!(session.undo().unwrap());
    assert_eq!((session.page(), session.sheet().devices().len()), (1, 0));
    assert!(session.undo().unwrap());
    assert_eq!((session.page(), session.document()), (0, &before));
    settle(&mut session);
    assert!(picture(&session) == scene);
    assert!(session.redo().unwrap() && session.page() == 1);
    session.go_to_page(0);
    assert!(session.redo().unwrap() && session.page() == 1);
    assert_eq!(session.sheet().devices().len(), 1);
}

#[test]
fn changer_de_page_n_est_pas_un_changement() {
    let mut session = two();
    let (version, page) = (session.version(), session.seen());
    session.select_all();
    assert!(session.go_to_page(1));
    assert!(session.selection().is_empty() && session.current().is_none());
    assert_eq!(session.version(), version);
    assert_ne!(session.seen(), page);
    assert_eq!(session.sheet().devices().len(), 2);
    assert!(
        session.draft().is_none(),
        "une petite page se montre tout de suite"
    );
    assert!(!session.go_to_page(1) && !session.go_to_page(2));
    assert_eq!(
        (session.next_page(false), session.next_page(true)),
        (Some(0), None)
    );
}

/// La première fois, toute la page se voit ; ensuite, on la retrouve là où on l'avait laissée, même dans une fenêtre d'une autre taille.
#[test]
fn chaque_page_garde_sa_vue() {
    let mut session = two();
    let view = View {
        zoom: 0.4,
        origin: Point::new(-50.0, 30.0),
    };
    session.set_view(view);
    session.go_to_page(1);
    assert!(session.view() != view && session.view().zoom > 0.9);
    session.zoom_to(1.5, Point::new(600.0, 400.0));
    let other = session.view();
    session.go_to_page(0);
    assert_eq!(session.view(), view);
    session.reframe(900.0, 600.0, Insets::default(), false);
    session.go_to_page(1);
    // Le même point au milieu, au même zoom.
    let middle = |view: View, width: f64, height: f64| view.to_plan(Point::new(width / 2.0, height / 2.0));
    assert_eq!(session.view().zoom, 1.5);
    let (now, before) = (middle(session.view(), 900.0, 600.0), middle(other, 1200.0, 800.0));
    assert!((now.x - before.x).hypot(now.y - before.y) < 1e-9);
}

/// Quittée vide puis remplie d'ailleurs, une page s'ouvre cadrée ; encore vide, elle rend sa vue. Celle que l'on avait placée, même vidée
/// ensuite, n'est jamais recadrée.
#[test]
fn une_page_remplie_d_ailleurs_s_ouvre_cadree() {
    let mut session = siege();
    play(&mut session, PageCommand::Add { after: 0 });
    let away = View {
        zoom: 0.4,
        origin: Point::new(-900.0, 300.0),
    };
    session.set_view(away);
    session.go_to_page(0);
    session.go_to_page(1);
    assert_eq!(session.view(), away, "encore vide");
    session.go_to_page(0);
    assert!(session.has_seen(1));
    let objects = devices(&session, 3);
    let (from, on) = (0, Some(1));
    play(&mut session, PageCommand::Show { objects, from, on });
    session.go_to_page(0);
    let first = session.view();
    session.go_to_page(1);
    assert!(session.shows_whole(), "{:?}", session.view());
    let framed = session.view();
    session.fit(Insets::default());
    assert_eq!(session.view(), framed);
    // Placée, puis vidée, puis remplie d'ailleurs en annulant : la vue reste.
    session.set_view(away);
    let objects = devices(&session, 3);
    session.play(&Command::Delete { objects }).unwrap().unwrap();
    assert!(session.sheet().devices().is_empty());
    session.go_to_page(0);
    assert_eq!(session.view(), first);
    session.undo().unwrap();
    session.go_to_page(1);
    assert_eq!(session.sheet().devices().len(), 3);
    assert_eq!(session.view(), away);
}

#[test]
fn dupliquer_garde_le_dessin_et_la_vue() {
    let mut session = siege();
    let first = devices(&session, 1);
    let by = Position { x: 60.0, y: 40.0 };
    session.play(&Command::Move { objects: first, by }).unwrap();
    settle(&mut session);
    let (scene, view) = (picture(&session), session.view());
    play(&mut session, PageCommand::Duplicate { page: 0 });
    assert_eq!(session.page(), 1);
    assert!(session.draft().is_none());
    assert!(picture(&session) == scene && session.view() == view);
}

#[test]
fn retirer_la_page_regardee_montre_la_suivante() {
    let mut session = siege();
    for after in 0..3 {
        play(&mut session, PageCommand::Add { after });
    }
    let pages: Vec<ObjectId> = session
        .document()
        .pages()
        .iter()
        .map(|page| page.id.clone())
        .collect();
    session.go_to_page(1);
    play(&mut session, PageCommand::Remove { page: 1 });
    assert_eq!((session.page(), page_id(&session)), (1, Some(pages[2].clone())));
    session.go_to_page(2);
    play(&mut session, PageCommand::Remove { page: 2 });
    assert_eq!((session.page(), page_id(&session)), (1, Some(pages[2].clone())));
    // Une autre page part, ou change de rang : on reste sur la sienne.
    play(&mut session, PageCommand::Move { page: 1, to: 0 });
    assert_eq!((session.page(), page_id(&session)), (0, Some(pages[2].clone())));
    play(&mut session, PageCommand::Remove { page: 1 });
    assert_eq!(page_id(&session), Some(pages[2].clone()));
    assert!(session.undo().unwrap() && session.undo().unwrap() && session.undo().unwrap());
    assert_eq!(page_id(&session), Some(pages[3].clone()));
}

/// Le schéma n'écrit ses pages que s'il en a plusieurs. Quand il en perd, on reste sur celle que l'on regardait, dessin compris.
#[test]
fn revenir_a_une_seule_page() {
    let mut session = siege();
    let (before, bytes, scene) = (session.document().clone(), save(&session), picture(&session));
    play(&mut session, PageCommand::Add { after: 0 });
    session.go_to_page(0);
    play(&mut session, PageCommand::Remove { page: 1 });
    assert_eq!(session.document(), &before);
    assert!(save(&session) == bytes, "le fichier est celui d'avant les pages");
    settle(&mut session);
    assert!(picture(&session) == scene);
    // Dans l'autre sens, et en repassant par là.
    for _ in 0..2 {
        assert!(session.undo().unwrap() && session.undo().unwrap());
        assert_eq!((session.document(), session.page()), (&before, 0));
        assert!(session.redo().unwrap() && session.page() == 1);
        assert!(session.redo().unwrap() && session.page() == 0);
        settle(&mut session);
        assert!(picture(&session) == scene);
    }
}

#[test]
fn deplacer_ne_touche_que_cette_page() {
    let mut session = two();
    session.go_to_page(1);
    let scene = picture(&session);
    session.go_to_page(0);
    let objects = devices(&session, 1);
    session.start_drag(objects).unwrap();
    session.drag_to(Point::new(80.0, 40.0)).unwrap();
    assert!(session.end_drag().unwrap());
    settle(&mut session);
    session.go_to_page(1);
    assert!(session.draft().is_none());
    assert!(picture(&session) == scene);
}

/// Un équipement choisi puis supprimé ne quitte que cette page, tant qu'il en a une autre.
#[test]
fn supprimer_et_annuler() {
    let mut session = two();
    let before = session.document().clone();
    session.select_only(devices(&session, 1));
    let name = session.selected().unwrap().name.clone();
    let report = session.delete_selection().unwrap();
    let said = texts::removed(&report, session.version()).unwrap().to_string();
    assert_eq!(said, format!("{name} retiré de cette page. Il reste sur Page 2."));
    assert_eq!(session.document().devices().len(), before.devices().len());
    session.go_to_page(1);
    session.undo().unwrap();
    assert_eq!((session.page(), session.document()), (0, &before));
}

#[test]
fn la_recherche_trouve_sur_toutes_les_pages() {
    let mut session = siege();
    let device = session.sheet().devices()[3].clone();
    play(&mut session, PageCommand::Add { after: 0 });
    let pages = |session: &Session| -> Vec<(ObjectId, Option<usize>)> {
        let found = session.search(&device.name, 9).into_iter();
        found.map(|found| (found.device.id.clone(), found.page)).collect()
    };
    assert!(pages(&session).contains(&(device.id.clone(), Some(0))));
    session.reveal(&device.id);
    assert_eq!(
        (session.page(), session.selected().map(|own| &own.id)),
        (0, Some(&device.id))
    );
    assert!(pages(&session).contains(&(device.id.clone(), None)));
}

/// Un câble dont l'autre bout est sur une autre page se choisit et se supprime, sans se copier.
#[test]
fn un_cable_qui_mene_ailleurs_se_choisit() {
    let mut session = siege();
    let link = session.sheet().links()[0].clone();
    let show = PageCommand::Show {
        objects: vec![link.a.device.clone()],
        from: 0,
        on: None,
    };
    play(&mut session, show);
    session.go_to_page(1);
    session.select_only([link.id.clone()]);
    assert_eq!(session.selection(), std::slice::from_ref(&link.id));
    assert!(session.selected_here().is_empty());
    assert_eq!(session.chosen_cables().map(|all| all.len()), Some(1));
    assert_eq!(session.page_with(&link.id), Some(0));
    session.delete_selection().unwrap();
    assert!(session.link(&link.id).is_none() && session.selection().is_empty());
    // Un autre, loin de cette page, ne s'y choisit pas.
    let far = session.document().links().iter().find(|other| {
        let ends = [&other.a.device, &other.b.device];
        !ends.contains(&&link.a.device)
    });
    let far = far.unwrap().id.clone();
    session.select_only([far.clone()]);
    assert!(session.selection().is_empty());
    assert!(session.turn_to(&[far]) && session.page() == 0);
}

/// Une page trop grande pour l'attendre : son plan arrive après, et elle se montre alors en entier.
#[test]
fn une_grande_page_arrive_un_peu_apres() {
    let mut session = open(samples::generated(1_500).unwrap());
    play(&mut session, PageCommand::Add { after: 0 });
    let bytes = save(&session);
    let mut again = files::open(&bytes).unwrap().session;
    again.resize(1200.0, 800.0);
    play(&mut again, PageCommand::Move { page: 1, to: 0 });
    let mut again = files::open(&save(&again)).unwrap().session;
    again.resize(1200.0, 800.0);
    assert!(again.sheet().devices().is_empty());
    again.go_to_page(1);
    assert_eq!(again.arriving().count(), 1_500);
    // Quitter avant qu'il n'arrive ne perd rien.
    again.go_to_page(0);
    again.go_to_page(1);
    settle(&mut again);
    session.go_to_page(0);
    assert!(again.scene() == session.scene());
    let mut whole = open(samples::generated(1_500).unwrap());
    whole.fit(Insets::default());
    assert_eq!(again.view(), whole.view());
}

/// Le témoin, chaque page dessinée une fois : ses routes inventées ont laissé la place aux nôtres.
pub fn drawn_witness() -> Vec<u8> {
    let mut session = files::open(PAGES).unwrap().session;
    for page in (0..session.document().page_count()).rev() {
        session.go_to_page(page);
    }
    save(&session)
}

/// Un fichier que nous avons écrit ne dépend pas des pages que l'on a regardées.
#[test]
fn regarder_ne_change_pas_le_fichier() {
    let mut pages = two();
    play(&mut pages, PageCommand::Duplicate { page: 0 });
    for bytes in [drawn_witness(), save(&pages)] {
        let mut session = files::open(&bytes).unwrap().session;
        assert!(save(&session) == bytes);
        for page in [1, 2, 0] {
            session.go_to_page(page);
            assert!(save(&session) == bytes, "la page {page}");
        }
    }
}

/// Un pas annulé depuis une autre page, avant qu'aucun plan n'arrive : le fichier est celui d'avant ce pas, routes comprises.
#[test]
fn annuler_rend_les_routes_des_autres_pages() {
    let mut session = siege();
    let objects = devices(&session, 99);
    let show = PageCommand::Show {
        objects: objects.clone(),
        from: 0,
        on: None,
    };
    play(&mut session, show);
    let move_one = |session: &mut Session, page: usize, rank: usize| {
        session.go_to_page(page);
        let objects = vec![objects[rank].clone()];
        let by = Position { x: 140.0, y: 60.0 };
        session.play(&Command::Move { objects, by }).unwrap();
    };
    for rank in 0..4 {
        move_one(&mut session, 1, rank);
        let before = save(&session);
        move_one(&mut session, 0, rank);
        session.go_to_page(1);
        session.undo().unwrap();
        assert_eq!(session.page(), 0);
        assert!(save(&session) == before, "l'équipement {rank}");
    }
}

/// Un fichier de deux pages, écrit à la main. Le câble a son palier sur la seconde, et ce tracé sur la première.
fn by_hand(first: &str, landing: &str) -> Vec<u8> {
    by_hand_with(first, landing, r#""bend":7"#)
}

/// La même chose, avec ce tracé sur la première page.
fn by_hand_with(first: &str, landing: &str, trace: &str) -> Vec<u8> {
    let document = format!(
        r#"{{"title":"T","pages":[{{"id":"g0",{first}}},{{"id":"g1","name":"B"}}],"devices":[
{{"id":"a","kind":"switch","name":"A","at":[0,0],"page":"g0","elsewhere":[{{"page":"g1","at":[0,0]}}]}},
{{"id":"b","kind":"switch","name":"B","at":[300,200],"page":"g0","elsewhere":[{{"page":"g1","at":[300,200]}}]}}
],"links":[
{{"id":"l","a":["a"],"b":["b"],"page":"g1"{landing},"elsewhere":[{{"page":"g0",{trace}}}]}}
]}}"#
    );
    let parts = [
        ("mimetype", "application/x-kyftopo"),
        (
            "manifest.json",
            r#"{"format":1,"requires":["pages"],"writer":"0.1.0"}"#,
        ),
        ("document.json", &*document),
    ];
    let crc = |content: &str| {
        !content.bytes().fold(!0_u32, |crc, byte| {
            (0..8).fold(crc ^ u32::from(byte), |crc, _| {
                (crc >> 1) ^ (0xEDB8_8320 * (crc & 1))
            })
        })
    };
    let (mut file, mut list) = (Vec::new(), Vec::new());
    for (name, content) in parts {
        let start = file.len() as u32;
        let mut head = vec![20, 0, 0, 0, 0, 0, 0, 0, 0x21, 0];
        let size = content.len() as u32;
        for number in [crc(content), size, size, name.len() as u32] {
            head.extend(number.to_le_bytes());
        }
        file.extend([b"PK\x03\x04", &*head, name.as_bytes(), content.as_bytes()].concat());
        list.extend(
            [
                b"PK\x01\x02\x14\x00",
                &*head,
                &[0; 10],
                &start.to_le_bytes(),
                name.as_bytes(),
            ]
            .concat(),
        );
    }
    let start = file.len() as u32;
    let size = list.len() as u32;
    file.extend(list);
    file.extend(b"PK\x05\x06\0\0\0\0\x03\0\x03\0");
    file.extend([&size.to_le_bytes()[..], &start.to_le_bytes(), &[0, 0]].concat());
    file
}

/// Un palier que nous ne connaissons pas vaut pour sa page : elle part, et il n'est pas appliqué à une autre. Annuler le rend.
#[test]
fn un_palier_inconnu_ne_change_pas_de_page() {
    let open = |landing: &str| files::open(&by_hand(r#""name":"A""#, landing)).unwrap().session;
    let (mut known, mut unknown) = (open(""), open(r#","landing":{"diagonal":3}"#));
    let first = save(&unknown);
    assert!(save(&known) != first, "l'inconnu se garde");
    for session in [&mut known, &mut unknown] {
        play(session, PageCommand::Remove { page: 1 });
        assert_eq!(session.document().links()[0].bend, Some(7.0));
    }
    assert!(save(&known) == save(&unknown));
    unknown.undo().unwrap();
    assert!(save(&unknown) == first);
    unknown.redo().unwrap();
    assert!(save(&known) == save(&unknown));
}

/// Le palier inconnu de la page qui reste, seule, suit son câble : rien ne s'en perd, que le schéma écrive encore cette page ou non.
#[test]
fn un_palier_inconnu_reste_avec_la_derniere_page() {
    for (name, count) in [("A", 1), ("Page 1", 0)] {
        let open = |trace: &str| {
            let bytes = by_hand_with(&format!(r#""name":"{name}""#), "", trace);
            files::open(&bytes).unwrap().session
        };
        let has_unknown = |session: &Session| kyf_format::read(&save(session)).unwrap().kept.has_unknown();
        let mut session = open(r#""landing":{"diagonal":3}"#);
        let before = save(&session);
        play(&mut session, PageCommand::Remove { page: 1 });
        assert_eq!(session.document().pages().len(), count);
        assert!(has_unknown(&session), "{name}");
        let after = save(&session);
        session.undo().unwrap();
        assert!(save(&session) == before);
        session.redo().unwrap();
        assert!(save(&session) == after);
        // Un palier connu n'en laisse aucun.
        let mut known = open(r#""bend":7"#);
        play(&mut known, PageCommand::Remove { page: 1 });
        assert!(!has_unknown(&known));
    }
}

/// Le siège, avec des zones et des notes.
fn annotated() -> Session {
    let size = Extent {
        width: 300.0,
        height: 200.0,
    };
    let at = |x: f64| Position { x, y: x };
    let areas = [0.0, 400.0].map(|x| Area::new(ObjectId::new(format!("zone{x}")), at(x), size));
    let notes =
        [50.0, 90.0].map(|x| Note::new(ObjectId::new(format!("note{x}")), NoteKind::Info, "À voir", at(x)));
    let document = samples::siege().unwrap();
    let document = document.with_areas(areas.to_vec()).unwrap();
    open(document.with_notes(notes.to_vec()).unwrap())
}

/// « Page 1 », restée seule, ne s'écrit plus. Sauf si son fichier en dit quelque chose que nous ne connaissons pas : rien ne se perd.
#[test]
fn une_page_qui_garde_de_l_inconnu_reste() {
    for (first, count) in [
        (r#""name":"Page 1""#, 0),
        (r#""name":"Page 1","background":"grille""#, 1),
    ] {
        let mut session = files::open(&by_hand(first, "")).unwrap().session;
        let before = save(&session);
        play(&mut session, PageCommand::Remove { page: 1 });
        assert_eq!(session.document().pages().len(), count, "{first}");
        let after = save(&session);
        // Relu, deux pages de nouveau, puis une : l'inconnu est toujours là.
        let mut again = files::open(&after).unwrap().session;
        assert_eq!(again.document(), session.document());
        play(&mut again, PageCommand::Add { after: 0 });
        play(&mut again, PageCommand::Remove { page: 1 });
        assert!(save(&again) == after);
        session.undo().unwrap();
        assert!(save(&session) == before);
        session.redo().unwrap();
        assert!(save(&session) == after);
    }
}

/// Un schéma que l'on regarde seulement : on va d'une page à l'autre, et rien ne change.
#[test]
fn en_lecture_seule_les_pages_se_regardent() {
    let mut session = two();
    session.freeze(true);
    let before = session.document().clone();
    assert!(session.go_to_page(1) && session.sheet().devices().len() == 2);
    let objects = devices(&session, 1);
    for command in [
        PageCommand::Add { after: 0 },
        PageCommand::Rename {
            page: 0,
            name: "Autre".to_owned(),
        },
        PageCommand::Move { page: 0, to: 1 },
        PageCommand::Duplicate { page: 0 },
        PageCommand::Remove { page: 0 },
        PageCommand::Show {
            objects: objects.clone(),
            from: 1,
            on: None,
        },
        PageCommand::Erase { objects },
    ] {
        assert_eq!(session.play(&Command::Pages(command)), Err(Refused::ReadOnly));
    }
    assert!(!session.allows(Action::Undo) && !session.allows(Action::Redo));
    assert_eq!(session.document(), &before);
}

/// Tant qu'il n'y a qu'une page, rien ne les distingue : le même document, et le même numéro.
#[test]
fn avec_une_seule_page_rien_ne_change() {
    let mut session = siege();
    for _ in 0..3 {
        let objects = devices(&session, 1);
        let by = Position { x: 20.0, y: 0.0 };
        session.play(&Command::Move { objects, by }).unwrap();
        assert!(Arc::ptr_eq(session.sheet(), session.shared()));
        assert_eq!(session.seen(), session.version());
        settle(&mut session);
    }
    session.undo().unwrap();
    assert!(Arc::ptr_eq(session.sheet(), session.shared()));
    assert_eq!(session.seen(), session.version());
}

/// Copier sur une page et coller sur l'autre : ce qui arrive est neuf, et seulement là.
#[test]
fn coller_va_sur_la_page_regardee() {
    let mut session = two();
    session.select_only(devices(&session, 3));
    let mut clipboard = Clipboard::default();
    assert!(clipboard.copy(&session).unwrap().is_some());
    session.go_to_page(1);
    let (all, first) = (session.document().devices().len(), session.shared().on_page(0));
    assert!(clipboard.paste(&mut session).unwrap());
    assert_eq!(session.sheet().devices().len(), 5);
    assert_eq!(session.document().devices().len(), all + 3);
    assert_eq!(session.shared().on_page(0), first);
}

/// Une place prise sur une autre page est libre ici.
#[test]
fn poser_et_dupliquer_ne_regardent_que_cette_page() {
    let mut session = siege();
    let taken = session.sheet().devices()[3].position;
    let at = Point::new(taken.x, taken.y);
    assert!(landing(Some(at), None, &session) != at);
    play(&mut session, PageCommand::Add { after: 0 });
    session.resize(1200.0, 800.0);
    assert_eq!(landing(Some(at), None, &session), at);
    play(&mut session, PageCommand::Remove { page: 1 });
    let objects = devices(&session, 1);
    let show = PageCommand::Show {
        objects: objects.clone(),
        from: 0,
        on: None,
    };
    play(&mut session, show);
    session.go_to_page(1);
    // Un câble qui mène à l'autre page est choisi avec lui : il ne se copie pas.
    let cable = session.document().links()[0].id.clone();
    session.select_only([objects[0].clone(), cable]);
    let (own, count) = (
        session.sheet().devices()[0].position,
        session.document().links().len(),
    );
    let done = Tools::default().act(Action::Duplicate, &mut session, &mut Clipboard::default());
    assert!(matches!(done, Effect::Say(_)));
    let all = session.sheet().devices();
    assert_eq!((all.len(), session.document().links().len()), (2, count));
    assert!((all[1].position.x - own.x).hypot(all[1].position.y - own.y) < 200.0);
}

/// Ce que l'on fait d'une page à l'autre, au hasard : tout s'annule et se refait au bit près, revient à la bonne page avec le même dessin,
/// et s'enregistre à tout moment.
#[test]
fn au_hasard_sur_plusieurs_pages() {
    let mut dice = Dice(0x9a6e);
    let mut counts = [0; 4];
    for round in 0..24 {
        let mut session = match round % 4 {
            0 => files::open(&drawn_witness()).unwrap().session,
            1 => siege(),
            2 => annotated(),
            _ => open(samples::bundles().unwrap()),
        };
        session.resize(1200.0, 800.0);
        let first = save(&session);
        // Chaque état, la page où s'est fait le pas qui y mène, puis celle que l'on regardait après.
        let mut states = vec![(session.document().clone(), None, page_id(&session))];
        let mut now = 0;
        let mut drawn: HashMap<(usize, Option<ObjectId>), Scene> = HashMap::new();
        for _ in 0..120 {
            let before = page_id(&session);
            match dice.roll(8) {
                0 | 1 => {
                    let is_done = session.undo().unwrap();
                    assert_eq!(is_done, now > 0);
                    if is_done {
                        now -= 1;
                        counts[0] += 1;
                        // Une page que rien n'écrit n'a pas d'identifiant.
                        let wanted: &Option<ObjectId> = &states[now + 1].1;
                        let here = page_id(&session);
                        assert!(here.is_none() || wanted.is_none() || here == *wanted);
                    }
                }
                2 => {
                    let is_done = session.redo().unwrap();
                    assert_eq!(is_done, now + 1 < states.len());
                    if is_done {
                        now += 1;
                        assert_eq!(page_id(&session), states[now].2);
                    }
                }
                3 | 4 => {
                    counts[1] += usize::from(session.go_to_page(dice.roll(session.document().page_count())));
                }
                _ => {
                    if change(&mut dice, &mut session) {
                        states.truncate(now + 1);
                        drawn.retain(|(state, _), _| *state <= now);
                        states.push((session.document().clone(), before, page_id(&session)));
                        now += 1;
                        counts[2] += 1;
                    }
                }
            }
            assert_eq!(session.document(), &states[now].0);
            let sheet = session.shared().on_page(session.page());
            assert_eq!(session.sheet(), &sheet);
            check_pages(session.document());
            assert!(
                session
                    .selection()
                    .iter()
                    .all(|id| session.link(id).is_some() || sheet.device(id).is_some())
            );
            if dice.roll(2) == 0 {
                settle(&mut session);
                let key = (now, page_id(&session));
                let scene = session.scene().clone();
                if let Some(known) = drawn.insert(key, scene) {
                    counts[3] += 1;
                    assert!(known == *session.scene(), "le dessin a changé, tour {round}");
                }
            }
            if dice.roll(6) == 0 {
                reopens_the_same(&mut session);
            }
        }
        while session.undo().unwrap() {}
        assert_eq!(session.document(), &states[0].0);
        assert!(
            save(&session) == first,
            "le fichier d'avant, sans attendre aucun plan"
        );
    }
    assert!(counts.iter().all(|count| *count > 100), "{counts:?}");
}

/// Dès deux pages, chaque objet dit la sienne.
fn check_pages(document: &Document) {
    assert!(matches!(document.explicit(), Cow::Borrowed(_)));
}

/// Une action au hasard. Vrai si elle a changé quelque chose.
fn change(dice: &mut Dice, session: &mut Session) -> bool {
    let count = session.document().page_count();
    let (page, here) = (dice.roll(count), session.page());
    let all = ids(session.sheet());
    let mut pick = || all.get(dice.roll(all.len().max(1))).map(|id| (*id).clone());
    let objects: Vec<ObjectId> = [pick(), pick()].into_iter().flatten().collect();
    let command = match dice.roll(12) {
        0..=2 => {
            if !session.start_drag(objects).unwrap() {
                return false;
            }
            let by = Point::new(20.0 * dice.roll(20) as f64, 20.0 * dice.roll(20) as f64 - 200.0);
            session.drag_to(by).unwrap();
            return session.end_drag().unwrap();
        }
        3 => {
            session.select_only(objects);
            let version = session.version();
            session.delete_selection().unwrap();
            return session.version() != version;
        }
        4 => Command::Add {
            kind: "switch".to_owned(),
            at: Position {
                x: 40.0 * dice.roll(30) as f64,
                y: 40.0 * dice.roll(30) as f64,
            },
        },
        5 => match &*objects {
            [a, b] if a != b => {
                let plug = |device: &ObjectId| Plug {
                    device: device.clone(),
                    port: PlugPort::Unnamed,
                };
                Command::Connect {
                    a: plug(a),
                    b: plug(b),
                    medium: None,
                }
            }
            _ => return false,
        },
        6 if count < 6 => Command::Pages(PageCommand::Duplicate { page }),
        7 if count < 6 => Command::Pages(PageCommand::Add { after: page }),
        8 if count > 1 => Command::Pages(PageCommand::Remove { page }),
        9 => Command::Pages(PageCommand::Move {
            page,
            to: dice.roll(count),
        }),
        10 => Command::Pages(PageCommand::Erase { objects }),
        _ => Command::Pages(PageCommand::Show {
            objects,
            from: here,
            on: Some(page),
        }),
    };
    session.play(&command).unwrap().is_some()
}

/// Le fichier redonne le schéma, et le dessin de chaque page : on la retrouve telle qu'on la verrait ici.
fn reopens_the_same(session: &mut Session) {
    let bytes = save(session);
    let mut again = files::open(&bytes).unwrap().session;
    again.resize(1200.0, 800.0);
    assert_eq!(again.document(), session.document());
    assert!(save(&again) == bytes, "le même fichier, relu puis réécrit");
    again.go_to_page(session.page());
    settle(&mut again);
    settle(session);
    assert!(again.scene() == session.scene(), "la page {}", session.page());
}

/// A et B sur deux pages, reliés par deux câbles ; C, sur la seconde seulement, relié deux fois à A.
fn twinned() -> Session {
    let port = |name: &str| Interface::new(ObjectId::new(name), name);
    let device = |name: &str, x: f64, ports: &[&str]| Device {
        interfaces: ports.iter().map(|name| port(name)).collect(),
        ..Device::new(ObjectId::new(name), "switch", name, Position { x, y: 0.0 })
    };
    let mut devices = vec![
        device("A", 0.0, &["a1", "a2", "a3", "a4"]),
        device("B", 400.0, &["b1", "b2"]),
        device("C", 200.0, &["c1", "c2"]),
    ];
    let pages = ["p1", "p2"].map(|name| Page {
        id: ObjectId::new(name),
        name: name.to_owned(),
    });
    devices[1].elsewhere = vec![Presence {
        page: pages[1].id.clone(),
        position: Position { x: 0.0, y: 300.0 },
    }];
    devices[0].elsewhere = vec![Presence {
        page: pages[1].id.clone(),
        position: Position { x: 0.0, y: 0.0 },
    }];
    devices[2].page = Some(pages[1].id.clone());
    let end = |device: &str, port: &str| End {
        device: ObjectId::new(device),
        interface: Some(ObjectId::new(port)),
    };
    let links = [
        ("l1", "a1", "B", "b1"),
        ("l2", "a2", "B", "b2"),
        ("l3", "a3", "C", "c1"),
        ("l4", "a4", "C", "c2"),
    ];
    let links = links.map(|(id, from, to, port)| {
        Link::new(ObjectId::new(id), end("A", from), end(to, port), Medium::Copper)
    });
    open(Document::paged("Jumeaux", pages.to_vec(), devices, links.to_vec()).unwrap())
}

fn unite(ends: [(&str, [&str; 2]); 2]) -> Command {
    let ends = ends.map(|(device, ports)| BundleEnd {
        device: ObjectId::new(device),
        ports: ports.map(ObjectId::new).to_vec(),
        name: "Po1".to_owned(),
    });
    Command::Bundle {
        ends: ends.to_vec(),
        lacp: None,
    }
}

/// « Annuler » ramène à la page où l'on avait réuni, et défait l'agrégat sur toutes.
#[test]
fn annuler_une_reunion_de_ports_depuis_une_autre_page() {
    // Combien de câbles dessine cette page : un agrégat n'en est qu'un.
    let drawn = |session: &Session| {
        let links = session.sheet().links().iter();
        let targets = links.filter_map(|link| session.plan().target(link.id.as_str()));
        targets.collect::<HashSet<_>>().len()
    };
    for ends in [
        [("A", ["a1", "a2"]), ("B", ["b1", "b2"])],
        // L'autre bout n'est pas sur la page où l'on réunit : il n'y a là qu'un renvoi.
        [("A", ["a3", "a4"]), ("C", ["c1", "c2"])],
    ] {
        let mut session = twinned();
        session.go_to_page(1);
        settle(&mut session);
        assert_eq!(drawn(&session), 4);
        session.go_to_page(0);
        let before = session.document().clone();
        session.play(&unite(ends)).unwrap().unwrap();
        settle(&mut session);
        assert_eq!(session.document().aggregates().len(), 2);
        assert_eq!(session.page(), 0, "réunir ne change pas de page");
        let after = session.document().clone();
        // La page d'à côté le montre aussi, sans attendre.
        session.go_to_page(1);
        assert!(session.draft().is_none());
        assert_eq!(drawn(&session), 3);
        session.undo().unwrap();
        assert_eq!((session.page(), session.document() == &before), (0, true));
        session.go_to_page(1);
        settle(&mut session);
        assert_eq!(drawn(&session), 4);
        session.redo().unwrap();
        assert_eq!((session.page(), session.document() == &after), (0, true));
        session.go_to_page(1);
        settle(&mut session);
        assert_eq!(drawn(&session), 3);
    }
}

/// Le titre, les VLAN, les textes et la forme des câbles sont au schéma : les régler depuis une page les change pour toutes.
#[test]
fn les_reglages_du_schema_valent_pour_toutes_ses_pages() {
    let vlan = VlanId::new(30).unwrap();
    let labels = LabelSettings {
        addresses: false,
        ..LabelSettings::default()
    };
    let commands = [
        Command::DeclareVlan {
            number: vlan,
            name: "Voix".to_owned(),
            color: None,
        },
        Command::SetVlan {
            number: vlan,
            change: VlanChange::Name("Téléphonie".to_owned()),
        },
        Command::SetVlan {
            number: vlan,
            change: VlanChange::Subnets(vec!["10.0.30.0/24".to_owned()]),
        },
        Command::SetView(ViewSetting::Labels(labels)),
        Command::SetView(ViewSetting::Shape(CableShape::Angled)),
        Command::RemoveVlan { number: vlan },
    ];
    let mut session = twinned();
    session.go_to_page(1);
    let first = Settings::of(session.document());
    for command in &commands {
        let before = Settings::of(session.document());
        session.play(command).unwrap().unwrap();
        settle(&mut session);
        let own = Settings::of(session.document());
        assert!(own != before, "{command:?}");
        for page in [0, 1] {
            session.go_to_page(page);
            settle(&mut session);
            assert!(Settings::of(session.sheet()) == own, "{command:?}, page {page}");
            assert!(Settings::of(session.plan().document()) == own, "{command:?}");
        }
    }
    while session.undo().unwrap() {
        settle(&mut session);
        assert_eq!(session.page(), 1, "on revient où il a été fait");
        assert!(Settings::of(session.sheet()) == Settings::of(session.document()));
    }
    assert!(Settings::of(session.document()) == first);
}
