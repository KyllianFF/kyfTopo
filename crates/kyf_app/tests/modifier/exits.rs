//! Les renvois d'une page : ce que l'on vise, ce qu'ils disent, où ils mènent.

use crate::session::settle;
use kyf_app::clipboard::Clipboard;
use kyf_app::focus::Target;
use kyf_app::samples;
use kyf_app::session::{Insets, Session};
use kyf_app::shortcuts::{Key, Mods};
use kyf_app::tools::{Button, Cursor, Effect, Input, Tools};
use kyf_edit::{Command, PageCommand};
use kyf_model::ObjectId;
use kyf_scene::{Point, Shape};

/// Le siège, et SW-Core seul avec `also` sur une seconde page, que l'on regarde.
fn second(also: &[&str]) -> Session {
    let mut session = Session::new(samples::siege().unwrap());
    session.resize(1200.0, 800.0);
    let named = |name: &str| {
        let mut all = session.document().devices().iter();
        all.find(|device| device.name == name).unwrap().id.clone()
    };
    let objects: Vec<ObjectId> = ["SW-Core"].iter().chain(also).map(|name| named(name)).collect();
    let show = PageCommand::Show {
        objects,
        from: 0,
        on: None,
    };
    session.play(&Command::Pages(show)).unwrap().unwrap();
    assert!(session.go_to_page(1));
    settle(&mut session);
    session.fit(Insets::default());
    session
}

fn frame(session: &Session, rank: usize) -> Point {
    let exit = session.plan().exit(rank).unwrap();
    session.view().exit(exit, true).frame.unwrap().center()
}

fn click(tools: &mut Tools, session: &mut Session, at: Point) -> Effect {
    let (button, mods) = (Button::Primary, Mods::NONE);
    let clipboard = &mut Clipboard::default();
    tools.handle(Input::Press { at, button, mods }, session, clipboard);
    tools.handle(Input::Release { at, button, mods }, session, clipboard)
}

fn name(session: &Session, id: &ObjectId) -> String {
    session.document().device(id).unwrap().name.clone()
}

#[test]
fn un_clic_sur_le_cadre_mene_a_l_autre_page() {
    let mut session = second(&[]);
    let mut tools = Tools::default();
    let core = session.sheet().devices()[0].id.clone();
    let at = frame(&session, 0);
    session.hover_at(Some(at));
    assert_eq!(session.hovered(), Some(Target::Exit(0)));
    assert!(session.focus().keeps(Target::Exit(0)) && session.focus().fades());
    tools.handle(Input::Move { at }, &mut session, &mut Clipboard::default());
    assert_eq!(tools.cursor(&session), Cursor::Point);
    let hint = session.exit_hint(0).unwrap();
    assert!(
        hint.starts_with("Aller à ") && hint.contains(", page Page 1\n"),
        "{hint}"
    );
    let Effect::Go(way) = click(&mut tools, &mut session, at) else {
        panic!("le renvoi ne mène nulle part");
    };
    // Un groupe : SW-Core est aussi sur la première page, c'est lui qui s'y choisit.
    assert_eq!((way.page, &way.objects), (0, &vec![core.clone()]));
    let before = session.document().clone();
    assert!(session.selection().is_empty());
    session.go_to_page(way.page);
    session.arrive(&way.objects, Insets::default());
    assert_eq!(session.selection(), std::slice::from_ref(&core));
    assert!(session.sees(&core, Insets::default()));
    assert!(*session.document() == before, "aller à une page n'est pas un pas");
    // Le second clic d'un double clic n'ouvre aucun nom.
    click(&mut tools, &mut session, at);
    let twice = tools.handle(Input::DoubleClick { at }, &mut session, &mut Clipboard::default());
    assert_eq!(twice, Effect::None);
}

#[test]
fn appuyer_puis_relacher_ailleurs_ne_mene_nulle_part() {
    let mut session = second(&[]);
    let mut tools = Tools::default();
    let (button, mods, at) = (Button::Primary, Mods::NONE, frame(&session, 0));
    let clipboard = &mut Clipboard::default();
    tools.handle(Input::Press { at, button, mods }, &mut session, clipboard);
    let at = Point::new(5.0, 5.0);
    let done = tools.handle(Input::Release { at, button, mods }, &mut session, clipboard);
    assert_eq!(done, Effect::None);
    assert!(session.selection().is_empty());
}

/// Le trait, lui, choisit les câbles ; les retirer est un pas, et le renvoi part avec eux.
#[test]
fn le_trait_choisit_les_cables() {
    let mut session = second(&[]);
    let exit = session.plan().exit(0).unwrap();
    let start = session.view().exit(exit, true).path.start();
    let middle = Point::new(start.x, start.y + if exit.up { -7.0 } else { 7.0 });
    let at = session.view().to_screen(middle);
    assert_eq!(
        (session.exit_at(at), session.target_at(at)),
        (None, Some(Target::Exit(0)))
    );
    let mut tools = Tools::default();
    assert_eq!(click(&mut tools, &mut session, at), Effect::None);
    let count = session.selection().len();
    assert!(count > 1 && session.focus().is_chosen_exit(0));
    let links = session.document().links().len();
    session.delete_selection().unwrap();
    assert_eq!(session.document().links().len(), links - count);
    assert!(
        session.aside().contains(&Target::Exit(0)),
        "le plan d'avant le montre encore"
    );
    settle(&mut session);
    assert_eq!(session.plan().exit(0), None);
    assert!(session.undo().unwrap());
    settle(&mut session);
    assert!(session.plan().exit(0).is_some());
}

#[test]
fn tab_l_atteint_apres_son_equipement_et_entree_le_suit() {
    let mut session = second(&[]);
    let core = session.sheet().devices()[0].id.clone();
    session.go_to(Some(&core), Insets::default());
    let next = session.spots().next.unwrap();
    assert!(next.name.starts_with("Renvoi vers ") && next.name.ends_with(", page Page 1"));
    assert!(next.place.contains(frame(&session, 0)));
    session.go_to(Some(&next.id), Insets::default());
    let mut tools = Tools::default();
    let clipboard = &mut Clipboard::default();
    let chord = kyf_app::shortcuts::Chord {
        key: Key::Enter,
        mods: Mods::NONE,
    };
    let done = tools.handle(Input::KeyDown { chord, repeat: false }, &mut session, clipboard);
    assert!(matches!(done, Effect::Go(_)), "{done:?}");
    assert_eq!(session.next_device(&core, true), None);
}

/// Pendant un déplacement, et jusqu'au plan suivant, le renvoi suit son équipement ; les autres ne bougent pas.
#[test]
fn il_suit_son_equipement() {
    let mut session = second(&["FW-1"]);
    let core = session
        .sheet()
        .devices()
        .iter()
        .find(|device| device.name == "SW-Core");
    let core = core.unwrap().id.clone();
    let leads = session.sheet().beyond().unwrap().leads.clone();
    let (own, others): (Vec<usize>, Vec<usize>) =
        (0..leads.len()).partition(|rank| leads[*rank].device == core);
    assert!(!own.is_empty());
    assert!(session.start_drag(vec![core]).unwrap());
    session.drag_to(Point::new(80.0, 40.0)).unwrap();
    for _ in 0..2 {
        let moved: Vec<(Target, Point)> = session
            .carried()
            .filter(|(item, ..)| matches!(item.shape, Shape::Exit(_)))
            .map(|(_, target, by)| (target, by))
            .collect();
        let wanted: Vec<_> = own
            .iter()
            .map(|rank| (Target::Exit(*rank), Point::new(80.0, 40.0)))
            .collect();
        assert_eq!(moved, wanted);
        assert!(
            own.iter()
                .all(|rank| session.aside().contains(&Target::Exit(*rank)))
        );
        assert!(
            !others
                .iter()
                .any(|rank| session.aside().contains(&Target::Exit(*rank)))
        );
        session.end_drag().unwrap();
    }
    settle(&mut session);
    assert!(session.aside().is_empty());
}

/// Un câble seul : l'autre bout se choisit, même si l'équipement de départ est aussi là-bas.
#[test]
fn un_cable_seul_mene_a_l_autre_bout() {
    let mut session = second(&[]);
    let links = session.sheet().beyond().unwrap().document.links().to_vec();
    let objects: Vec<ObjectId> = links.iter().skip(1).map(|link| link.id.clone()).collect();
    session.play(&Command::Delete { objects }).unwrap().unwrap();
    settle(&mut session);
    let link = &links[0];
    let way = session.way(&link.id).unwrap();
    let core = &session.sheet().devices()[0].id;
    let other = if link.a.device == *core {
        &link.b.device
    } else {
        &link.a.device
    };
    assert_eq!(way.objects, std::slice::from_ref(other));
    let said = session.name(&link.id).unwrap();
    assert_eq!(
        said,
        format!("Renvoi vers {}, page Page 1", name(&session, other))
    );
}
