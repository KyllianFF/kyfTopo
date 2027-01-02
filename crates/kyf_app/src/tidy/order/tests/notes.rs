//! Les notes d'un plan que l'on range : rien ne se pose sur elles, et celles d'une zone restent dans leur zone.

use super::zones::rooms;
use super::*;
use kyf_model::{Note, NoteKind};

const TEXT: &str = "Deux routes par défaut : l'opérateur principal, puis le secours.";

fn note(name: impl Into<String>, kind: NoteKind, place: Position, width: f64) -> Note {
    Note {
        size: Some(Extent { width, height: 40.0 }),
        ..Note::new(id(name), kind, TEXT, place)
    }
}

/// Le cadre de chaque note dessinée, avec son rang.
fn frames(document: &Document) -> Vec<(usize, Rect)> {
    let notes = document.notes().iter().enumerate();
    let all = notes.filter_map(|(rank, note)| Some((rank, kyf_layout::note_frame(note)?.rect)));
    all.collect()
}

/// La plus petite zone qui contient cette note.
fn home(document: &Document, rank: usize) -> Option<usize> {
    let middle = kyf_edit::middle(&document.notes()[rank]);
    let areas = document.areas().iter().enumerate();
    let held = areas.filter(|(_, area)| area.holds(middle));
    let surface = |area: &Area| area.size.width * area.size.height;
    held.min_by(|(_, one), (_, other)| surface(one).total_cmp(&surface(other)))
        .map(|(rank, _)| rank)
}

/// Ce que couvre cette note : un équipement ou ce qui s'écrit autour de lui.
fn covered(plan: &Plan, frame: &Rect) -> Vec<String> {
    let page = plan.document();
    let rooms = tiers::occupied(page, &plan.labels(), plan.scene());
    let devices = page.devices().iter().zip(rooms);
    let under = devices.filter(|(device, own)| {
        let (x, y) = (device.position.x, device.position.y);
        let min = Point::new(own.min.x + x, own.min.y + y);
        let max = Point::new(own.max.x + x, own.max.y + y);
        Rect { min, max }.intersects(frame)
    });
    under.map(|(device, _)| device.name.clone()).collect()
}

/// Des salles et des sites, avec des notes posées dans le vide, dehors comme dans les zones.
fn annotated(seed: u64, shape: CableShape) -> Document {
    const KINDS: [NoteKind; 4] = [
        NoteKind::Text,
        NoteKind::Info,
        NoteKind::Warning,
        NoteKind::Routing,
    ];
    let document = rooms(seed, shape);
    let mut dice = Dice::new(seed + 90);
    let session = Session::new(document.clone());
    let bounds = session.plan().scene().bounds().unwrap();
    let (wide, high) = (bounds.width() as usize + 600, bounds.height() as usize + 400);
    let mut notes: Vec<Note> = Vec::new();
    for rank in 0..200 {
        let place = dice.place(wide, high);
        let place = at(bounds.min.x - 300.0 + place.x, bounds.min.y - 200.0 + place.y);
        let width = 120.0 + 20.0 * dice.next(6) as f64;
        let own = note(format!("n{rank}"), KINDS[rank % KINDS.len()], place, width);
        let frame = kyf_layout::note_frame(&own).unwrap().rect;
        let is_free = notes
            .iter()
            .all(|other| !kyf_layout::note_frame(other).unwrap().rect.intersects(&frame));
        if is_free && covered(session.plan(), &frame).is_empty() {
            notes.push(own);
        }
        if notes.len() == 8 {
            break;
        }
    }
    document.with_notes(notes).unwrap()
}

/// Rien ne se pose sous une note, aucune zone ne prend une note du dehors, et celles d'une zone la suivent.
#[test]
fn les_notes_ne_couvrent_personne_et_suivent_leur_zone() {
    let (mut inside, mut outside, mut moved, mut lost) = (0, 0, 0, 0);
    for seed in 0..14 {
        for shape in SHAPES {
            let document = annotated(seed, shape);
            let mut session = Session::new(document.clone());
            for how in [Tidy::ByRole, Tidy::Straighten] {
                let made = go(&session, how);
                if made.still.is_some() {
                    continue;
                }
                let after = Arc::clone(made.after.document());
                let (was, is) = (frames(&document), frames(&after));
                for ((rank, old), (_, new)) in was.iter().zip(&is) {
                    let name = format!("tirage {seed}, {shape:?}, {how:?}, note {rank}");
                    assert_eq!(covered(&made.after, new), Vec::<String>::new(), "{name}");
                    let (own, now) = (home(&document, *rank), home(&after, *rank));
                    if let Some(area) = own.map(|own| &document.areas()[own])
                        && own != now
                    {
                        // Faute de place, et seulement si elle n'y tenait pas entière ou si la zone ne peut pas grandir.
                        let fitted = holds(&kyf_layout::area_frame(area).rect, old);
                        assert!(now.is_none() && (area.locked || !fitted), "{name}");
                        lost += 1;
                        continue;
                    }
                    assert_eq!(own, now, "{name}");
                    let others = is.iter().filter(|(other, _)| other != rank);
                    assert_eq!(others.filter(|(_, own)| own.intersects(new)).count(), 0, "{name}");
                    match home(&document, *rank) {
                        Some(area) => {
                            inside += 1;
                            let [from, to] = [&document, &after].map(|page| &page.areas()[area]);
                            let [from, to] = [from, to].map(|area| kyf_layout::area_frame(area).rect);
                            // Entière dans son cadre, si elle y était.
                            assert!(!holds(&from, old) || holds(&to, new), "{name}");
                            moved += usize::from(old != new);
                        }
                        None => {
                            outside += 1;
                            let meets = |page: &Document, frame: &Rect| {
                                let areas = page.areas().iter();
                                let areas = areas.map(|area| kyf_layout::area_frame(area).rect);
                                areas.filter(|area| area.intersects(frame)).count()
                            };
                            assert!(meets(&after, new) <= meets(&document, old), "{name}");
                        }
                    }
                }
                for (rank, _) in document.areas().iter().enumerate() {
                    assert!(
                        super::zones::is_sound(&document, &after, rank),
                        "tirage {seed}, zone {rank}"
                    );
                }
                // « Garder » écrit ce que montrait l'aperçu, et un seul pas rend tout.
                made.keep(&mut session).unwrap().unwrap();
                assert_eq!(session.document().notes(), after.notes());
                assert!(session.undo().unwrap());
                assert_eq!(*session.document(), document);
                assert!(!session.can_undo());
            }
        }
    }
    assert!(
        inside > 40 && outside > 40 && moved > 20 && lost < 10,
        "{inside} {outside} {moved} {lost}"
    );
}

/// Une salle avec une note sous ses équipements, et une autre note dehors.
fn room() -> Session {
    let device = |(name, kind, x, y): (&str, &str, f64, f64)| Device::new(id(name), kind, name, at(x, y));
    let devices = [
        ("RTR", "routeur", 20.0, 300.0),
        ("SW", "switch", 0.0, 0.0),
        ("PC-1", "pc", 300.0, -40.0),
        ("PC-2", "pc", -250.0, 90.0),
    ];
    let link = |name: &str, a: &str, b: &str| Link::new(id(name), id(a), id(b), Medium::Copper);
    let links = vec![
        link("1", "SW", "PC-1"),
        link("2", "SW", "PC-2"),
        link("3", "RTR", "SW"),
    ];
    let size = Extent {
        width: 900.0,
        height: 620.0,
    };
    let notes = vec![
        note("dans", NoteKind::Info, at(-200.0, 380.0), 200.0),
        note("dehors", NoteKind::Warning, at(900.0, 0.0), 200.0),
    ];
    let document = Document::new("Salle", devices.map(device).to_vec(), links).unwrap();
    let document = document.with_areas(vec![Area::new(id("salle"), at(0.0, 180.0), size)]);
    Session::new(document.unwrap().with_notes(notes).unwrap())
}

/// Le bandeau compte les notes qui bougent. Redemander le même rangement ne change plus rien, notes comprises.
#[test]
fn les_notes_qui_bougent_se_disent_et_un_passage_suffit() {
    let mut session = room();
    let made = go(&session, Tidy::ByRole);
    let said = made.said(false).1;
    assert!(said.contains(" 1 note bouge aussi."), "{said}");
    assert_eq!(made.notes().len(), 1);
    assert_eq!(made.notes()[0].0, id("dans"));
    made.keep(&mut session).unwrap().unwrap();
    if let Some(draft) = session.draft() {
        assert!(session.receive(draft.compute()));
    }
    for how in [Tidy::ByRole, Tidy::Straighten] {
        let again = go(&session, how);
        assert!(again.still.is_some(), "{how:?} : {:?}", again.said(false));
    }
}

/// Une note posée là où arrive un équipement s'écarte, au plus près.
#[test]
fn une_note_du_dehors_s_ecarte_de_qui_arrive() {
    let bare = room().document().clone();
    let bare = bare
        .with_areas(Vec::new())
        .unwrap()
        .with_notes(Vec::new())
        .unwrap();
    let to = go(&Session::new(bare.clone()), Tidy::ByRole).moves()[0].to;
    let noted = bare.with_notes(vec![note(
        "sous",
        NoteKind::Info,
        at(to.x - 20.0, to.y - 20.0),
        160.0,
    )]);
    let made = go(&Session::new(noted.unwrap()), Tidy::ByRole);
    let after = made.after.document();
    let frame = frames(after)[0].1;
    assert_eq!(covered(&made.after, &frame), Vec::<String>::new());
    assert_eq!(made.notes().len(), 1);
    // Au plus près : à une largeur de là, pas à l'autre bout du plan.
    let by = made.notes()[0].1;
    assert!(by.x.hypot(by.y) < 500.0, "{by:?}");
}

fn holds(outer: &Rect, inner: &Rect) -> bool {
    let outer = outer.expand(1e-3);
    outer.contains(inner.min) && outer.contains(inner.max)
}
