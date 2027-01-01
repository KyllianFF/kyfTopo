//! Les actions qui n'attendent pas le plan : le même travail, mené vite puis lentement, doit donner un plan aussi lisible.

use crate::{Dice, documents};
use kyf_app::Command;
use kyf_app::samples;
use kyf_app::session::Session;
use kyf_model::{ObjectId, Position};
use kyf_scene::{Item, Point, Rect, Scene, Shape};
use std::collections::{BTreeSet, HashMap};

fn settle(session: &mut Session) {
    if let Some(draft) = session.draft() {
        assert!(session.receive(draft.compute()));
    }
}

/// Chaque câble qui passe sur un équipement où il ne mène pas. Un trait qui en frôle le bord ne compte pas.
fn passages(session: &Session) -> BTreeSet<(ObjectId, ObjectId)> {
    let document = session.plan().document();
    let links: HashMap<&str, _> = document
        .links()
        .iter()
        .map(|link| (link.id.as_str(), link))
        .collect();
    let bodies: Vec<(&ObjectId, Rect)> = document
        .devices()
        .iter()
        .map(|device| {
            let center = Point::new(device.position.x, device.position.y);
            (
                &device.id,
                Rect::square(center, kyf_layout::side(device.size) * 0.7),
            )
        })
        .collect();
    let mut found = BTreeSet::new();
    for item in &session.scene().items {
        let Shape::Path { path, .. } = &item.shape else {
            continue;
        };
        let link = links[&*item.object];
        for (a, b) in path.segments() {
            let zone = Rect::from_points(a, b);
            for (device, body) in &bodies {
                if zone.intersects(body) && ![&link.a.device, &link.b.device].contains(device) {
                    found.insert((link.id.clone(), (*device).clone()));
                }
            }
        }
    }
    found
}

/// De quoi poser un équipement au milieu d'un câble, au hasard.
fn onto_a_cable(dice: &mut Dice, session: &Session) -> Option<(ObjectId, Position)> {
    let document = session.document();
    let link = document.links().get(dice.roll(document.links().len()))?;
    let device = &document.devices()[dice.roll(document.devices().len())];
    if [&link.a.device, &link.b.device].contains(&&device.id) {
        return None;
    }
    let (a, b) = session.scene().items.iter().find_map(|item| match &item.shape {
        Shape::Path { path, .. } if *item.object == *link.id.as_str() => {
            let segments: Vec<_> = path.segments().collect();
            segments.get(segments.len() / 2).copied()
        }
        _ => None,
    })?;
    let by = Position {
        x: ((a.x + b.x) / 2.0 - device.position.x).round(),
        y: ((a.y + b.y) / 2.0 - device.position.y).round(),
    };
    Some((device.id.clone(), by))
}

fn shift(id: &ObjectId, by: Position) -> Command {
    Command::Move {
        objects: vec![id.clone()],
        by,
    }
}

fn drag(session: &mut Session, id: &ObjectId, by: Position) {
    session.start_drag(vec![id.clone()]).unwrap();
    session.drag_to(Point::new(by.x, by.y)).unwrap();
    session.end_drag().unwrap();
}

/// Un équipement posé sur un câble juste après une autre action : le câble s'écarte, même sans attendre le plan.
#[test]
fn un_equipement_pose_sans_attendre_ecarte_les_cables() {
    let mut dice = Dice(0x51ed);
    for document in [samples::siege().unwrap(), samples::generated(50).unwrap()] {
        for mode in 0..5 {
            let (mut tried, mut worse) = (0, 0);
            // Deux lâchers de suite se gênent rarement : il faut plus d'essais pour le voir.
            let rounds = if mode == 2 { 150 } else { 30 };
            for _ in 0..rounds {
                let start = Session::new(document.clone());
                let other = &document.devices()[dice.roll(document.devices().len())].id;
                let Some((device, by)) = onto_a_cable(&mut dice, &start).filter(|(id, _)| id != other) else {
                    continue;
                };
                let near = Position { x: 140.0, y: 60.0 };
                let run = |waits: bool| {
                    let mut session = Session::new(document.clone());
                    let settle = |session: &mut Session| {
                        if waits {
                            settle(session);
                        }
                    };
                    // D'abord l'autre action, puis la pose ; ou la pose, puis une autre action défaite.
                    match mode {
                        0 | 1 => {
                            drag(&mut session, other, near);
                            settle(&mut session);
                            session.undo().unwrap();
                            settle(&mut session);
                        }
                        2 => {
                            drag(&mut session, other, near);
                            settle(&mut session);
                        }
                        _ => {}
                    }
                    if mode == 0 || mode == 3 {
                        session.play(&shift(&device, by)).unwrap();
                    } else {
                        drag(&mut session, &device, by);
                    }
                    settle(&mut session);
                    if mode >= 3 {
                        session.play(&shift(other, near)).unwrap();
                        settle(&mut session);
                        session.undo().unwrap();
                    }
                    self::settle(&mut session);
                    let mut found = passages(&session);
                    found.retain(|(_, under)| *under == device);
                    found.len()
                };
                tried += 1;
                worse += usize::from(run(false) > run(true));
            }
            assert!(tried > rounds / 2);
            assert_eq!(worse, 0, "{} : {mode}", document.title());
        }
    }
}

/// Des suites d'actions au hasard, menées deux fois : l'une attend chaque plan, l'autre presque aucun.
///
/// Les deux ne choisissent pas toujours les mêmes routes : c'est le total qui se compare, pas chaque suite.
#[test]
fn sauter_des_plans_ne_laisse_pas_plus_de_cables_sous_les_equipements() {
    let mut dice = Dice(0x5ea1);
    let (mut fast_all, mut slow_all, mut worse, mut runs) = (0, 0, 0, 0);
    for document in documents() {
        let rounds = if document.devices().len() > 100 { 6 } else { 40 };
        for _ in 0..rounds {
            let mut slow = Session::new(document.clone());
            let mut fast = Session::new(document.clone());
            for _ in 0..8 {
                match dice.roll(8) {
                    0 | 1 => {
                        assert_eq!(slow.undo().unwrap(), fast.undo().unwrap());
                    }
                    2 => {
                        assert_eq!(slow.redo().unwrap(), fast.redo().unwrap());
                    }
                    3 => {
                        let count = slow.document().devices().len();
                        let objects = vec![slow.document().devices()[dice.roll(count)].id.clone()];
                        let command = Command::Delete { objects };
                        assert_eq!(slow.play(&command).unwrap(), fast.play(&command).unwrap());
                    }
                    kind => {
                        let Some((device, by)) = onto_a_cable(&mut dice, &slow) else {
                            continue;
                        };
                        for session in [&mut slow, &mut fast] {
                            if kind < 6 {
                                session.play(&shift(&device, by)).unwrap();
                            } else {
                                drag(session, &device, by);
                            }
                        }
                    }
                }
                settle(&mut slow);
                if dice.roll(5) == 0 {
                    settle(&mut fast);
                }
                if slow.document().devices().len() < 3 {
                    break;
                }
            }
            settle(&mut fast);
            assert_eq!(slow.document(), fast.document());
            let (slow, fast) = (passages(&slow).len(), passages(&fast).len());
            slow_all += slow;
            fast_all += fast;
            worse += usize::from(fast > slow);
            runs += 1;
        }
    }
    println!(
        "{runs} suites : {fast_all} passages sans attendre, {slow_all} en attendant, {worse} suites plus chargées"
    );
    assert!(runs > 200);
    assert!(fast_all <= slow_all);
}

/// Où une scène montre un équipement ; `None` si elle ne le montre pas.
fn seen(scene: &Scene, id: &ObjectId) -> Option<Point> {
    let icon = |item: &Item| match item.shape {
        Shape::Icon { rect, .. } if *item.object == *id.as_str() => Some(rect.center()),
        _ => None,
    };
    scene.items.iter().find_map(icon)
}

/// Annuler juste après un lâcher : le plan encore à l'écran est déjà le bon, plus rien ne se dessine par-dessus.
#[test]
fn annuler_un_lacher_rend_aussitot_le_plan_d_avant() {
    let mut session = Session::new(samples::siege().unwrap());
    let id = session.document().devices()[2].id.clone();
    drag(&mut session, &id, Position { x: 200.0, y: 100.0 });
    assert!(session.live().is_some());
    session.undo().unwrap();
    assert!(session.live().is_none());
    // Rétabli, il se montre avec le plan ; annulé par une autre commande, il disparaît aussi.
    drag(&mut session, &id, Position { x: 200.0, y: 100.0 });
    session
        .play(&shift(&id, Position { x: -200.0, y: -100.0 }))
        .unwrap();
    assert!(session.live().is_none());
    // Un autre lâcher annulé laisse voir le premier.
    drag(&mut session, &id, Position { x: 200.0, y: 100.0 });
    let place = session.document().device(&id).unwrap().position;
    session.play(&shift(&id, Position { x: 20.0, y: 0.0 })).unwrap();
    session.undo().unwrap();
    let shown = seen(session.live().unwrap().moving(), &id);
    assert_eq!(shown, Some(Point::new(place.x, place.y)));
}

/// Supprimer juste après un lâcher : ce qui est parti ne se dessine plus, qu'il ait bougé ou non.
#[test]
fn ce_qui_est_supprime_quitte_aussitot_la_derniere_image() {
    let mut session = Session::new(samples::siege().unwrap());
    let [moved, still] = [2, 5].map(|rank: usize| session.document().devices()[rank].id.clone());
    drag(&mut session, &moved, Position { x: 200.0, y: 100.0 });
    let live = session.live().unwrap();
    assert!(seen(live.moving(), &moved).is_some() && seen(live.still(), &still).is_some());
    let objects = vec![moved, still];
    session.play(&Command::Delete { objects }).unwrap();
    let live = session.live().unwrap();
    let document = session.document();
    let devices = document.devices().iter().map(|device| device.id.as_str());
    let links = document.links().iter().map(|link| link.id.as_str());
    let own: BTreeSet<&str> = devices.chain(links).collect();
    let shown = live.still().items.iter().chain(&live.moving().items);
    let shown: BTreeSet<&str> = shown.map(|item| &*item.object).collect();
    // Un agrégat réduit à un câble n'a plus d'ellipse, mais tout ce qui reste se voit encore.
    assert!(shown.is_subset(&own), "{:?}", shown.difference(&own));
    assert!(
        document
            .devices()
            .iter()
            .all(|device| shown.contains(device.id.as_str()))
    );
}

/// Pendant un geste, le nom révélé d'un équipement déplacé ne reste pas à son ancienne place.
#[test]
fn un_geste_ne_revele_rien_a_l_ancienne_place() {
    let document = samples::generated(500).unwrap();
    let mut session = Session::new(document.clone());
    session.resize(1200.0, 800.0);
    session.zoom_to(0.36, Point::default());
    let mut tried = 0;
    for device in document.devices() {
        session.select(Some(device.id.clone()));
        if session.revealed().count() == 0 {
            continue;
        }
        tried += 1;
        session.start_drag(vec![device.id.clone()]).unwrap();
        session.drag_to(Point::new(300.0, 0.0)).unwrap();
        assert!(
            session
                .revealed()
                .all(|(item, _)| *item.object != *device.id.as_str())
        );
        assert!(session.name_place(&device.id).is_none());
        session.cancel_drag();
        assert!(
            session
                .revealed()
                .any(|(item, _)| *item.object == *device.id.as_str())
        );
        assert!(session.name_place(&device.id).is_some());
    }
    assert!(tried > 10, "{tried}");
}

/// Lâcher, jouer autre chose, l'annuler : le plan reprend la dernière image, comme si rien n'avait suivi.
#[test]
fn la_derniere_image_revient_apres_une_action_annulee() {
    let mut dice = Dice(0x1a57);
    let mut tried = 0;
    for document in documents() {
        let rounds = if document.devices().len() > 100 { 5 } else { 30 };
        for _ in 0..rounds {
            let mut session = Session::new(document.clone());
            let Some((device, by)) = onto_a_cable(&mut dice, &session) else {
                continue;
            };
            let other = document.devices()[dice.roll(document.devices().len())].id.clone();
            let mut plain = Session::new(document.clone());
            drag(&mut plain, &device, by);
            settle(&mut plain);
            drag(&mut session, &device, by);
            session
                .play(&shift(&other, Position { x: 40.0, y: 20.0 }))
                .unwrap();
            session.undo().unwrap();
            settle(&mut session);
            assert_eq!(session.scene(), plain.scene(), "{}", document.title());
            tried += 1;
        }
    }
    assert!(tried > 150, "{tried}");
}
