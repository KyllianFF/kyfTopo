//! Revenir à une version d'un schéma de plusieurs pages, et le montrer relu.

use crate::files;
use crate::session::Session;
use kyf_edit::{Command, PageCommand};
use kyf_model::{ObjectId, Position};
use kyf_scene::Point;

fn bytes(session: &Session) -> Vec<u8> {
    session.saving().bytes(None).unwrap()
}

fn settle(session: &mut Session) {
    if let Some(draft) = session.draft() {
        assert!(session.receive(draft.compute()));
    }
}

fn reopen(bytes: &[u8]) -> Session {
    let mut session = files::open(bytes).unwrap_or_else(|_| panic!("illisible")).session;
    session.resize(1200.0, 800.0);
    session
}

fn play(session: &mut Session, command: PageCommand) {
    session.play(&Command::Pages(command)).unwrap().unwrap();
}

fn shift(session: &mut Session) {
    let objects: Vec<ObjectId> = vec![session.sheet().devices()[0].id.clone()];
    let by = Position { x: 140.0, y: 60.0 };
    session.play(&Command::Move { objects, by }).unwrap().unwrap();
    settle(session);
}

/// Le siège, sur une page ou sur trois, chacune un peu différente.
fn siege(pages: usize) -> Session {
    let mut session = Session::new(crate::samples::siege().unwrap());
    session.resize(1200.0, 800.0);
    for page in 1..pages {
        play(&mut session, PageCommand::Duplicate { page: page - 1 });
        shift(&mut session);
    }
    session
}

/// Une version a plus de pages, moins, ou aucune : tout revient, dessins compris, et s'annule d'un seul pas.
#[test]
fn revenir_a_une_version_rend_toutes_les_pages() {
    for (now, then) in [(3, 2), (2, 3), (3, 1), (1, 3)] {
        let past = reopen(&bytes(&siege(then)));
        let mut session = siege(now);
        shift(&mut session);
        session.go_to_page(now - 1);
        let (first, page) = (bytes(&session), session.page());
        for _ in 0..2 {
            assert!(session.go_back_to(&past).unwrap());
            assert_eq!(session.document(), past.document());
            assert!(bytes(&session) == bytes(&past), "de {now} à {then} pages");
            assert!(!session.go_back_to(&past).unwrap(), "c'est déjà elle");
            session.go_to_page(0);
            assert!(session.undo().unwrap());
            assert!(bytes(&session) == first);
            assert_eq!(session.page(), page);
            assert!(session.redo().unwrap());
            assert!(bytes(&session) == bytes(&past));
            assert!(session.undo().unwrap());
            session.go_to_page(page);
        }
        while session.undo().unwrap() {}
        settle(&mut session);
        assert!(bytes(&session) == bytes(&siege(1)));
    }
}

/// Le même schéma, relu : la même page, et chacune vue du même endroit.
#[test]
fn un_schema_relu_se_montre_pareil() {
    let mut session = siege(3);
    session.go_to_page(0);
    session.zoom_to(0.7, Point::new(600.0, 400.0));
    session.go_to_page(1);
    session.zoom_to(0.9, Point::new(300.0, 400.0));
    let mut again = reopen(&bytes(&session));
    again.look_like(&session);
    for page in [1, 0, 2] {
        session.go_to_page(page);
        assert_eq!(again.page(), if page == 1 { 1 } else { again.page() });
        again.go_to_page(page);
        assert_eq!(again.view(), session.view(), "la page {page}");
        assert!(again.scene() == session.scene());
    }
}

/// Un fichier dont des objets ne disent pas leur page : enregistré puis relu, c'est le même schéma. Y revenir n'est pas un pas.
#[test]
fn un_objet_sans_page_ne_fait_pas_une_autre_version() {
    let witness = include_bytes!("../../../../../testdata/format/format-1-pages.kyftopo");
    let mut session = reopen(witness);
    let past = reopen(&bytes(&session));
    assert_eq!(session.document(), past.document());
    assert!(!session.go_back_to(&past).unwrap());
}
