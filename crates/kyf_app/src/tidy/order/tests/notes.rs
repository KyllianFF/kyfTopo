//! Les notes d'un plan que l'on range : rien ne se pose sur elles, et celles d'une zone restent dans leur zone.

use super::zones::rooms;
use super::*;
use kyf_model::{Note, NoteKind};
use kyf_scene::path::Pen;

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

/// Les câbles et les titres de zones que cette note cache à 100 %.
fn hidden(plan: &Plan, frame: &Rect) -> Vec<String> {
    let view = View {
        zoom: 1.0,
        ..View::default()
    };
    let pen = Pen {
        scale: 1.0,
        offset: Point::default(),
        width: 2.0,
        extra: 0.0,
    };
    // À un demi-pixel près : un trait se cale sur les pixels.
    let inner = frame.expand(-1.0);
    let items = plan.scene().items.iter().filter(|item| match &item.shape {
        Shape::Path { path, .. } => {
            let mut is_under = false;
            let mut from = path.start();
            path.draw(&pen, |step| {
                step.flatten(from, |to| {
                    let count = (to.x - from.x).hypot(to.y - from.y).ceil().max(1.0);
                    for rank in 0..=count as usize {
                        let share = rank as f64 / count;
                        let (x, y) = (from.x + share * (to.x - from.x), from.y + share * (to.y - from.y));
                        is_under |= inner.contains(Point::new(x, y));
                    }
                    from = to;
                });
            });
            is_under
        }
        Shape::Title(title) => view.title(title, true).is_some_and(|title| {
            let place = Rect::from_points(view.to_plan(title.place.min), view.to_plan(title.place.max));
            place.intersects(&inner)
        }),
        _ => false,
    });
    items.map(|item| item.object.to_string()).collect()
}

/// L'écart entre deux cadres.
fn gap(one: &Rect, other: &Rect) -> f64 {
    let x = (one.min.x - other.max.x).max(other.min.x - one.max.x).max(0.0);
    let y = (one.min.y - other.max.y).max(other.min.y - one.max.y).max(0.0);
    x.hypot(y)
}

/// Ce que prend chaque équipement, avec son nom.
fn bodies(plan: &Plan) -> Vec<Rect> {
    let rooms = tiers::occupied(plan.document(), &plan.labels(), plan.scene());
    let pairs = plan.document().devices().iter().zip(rooms);
    let all = pairs.map(|(device, own)| {
        let (x, y) = (device.position.x, device.position.y);
        Rect {
            min: Point::new(own.min.x + x, own.min.y + y),
            max: Point::new(own.max.x + x, own.max.y + y),
        }
    });
    all.collect()
}

/// L'équipement que cette note accompagne : à une icône et demie au plus, le deuxième deux fois plus loin, et d'au moins une
/// demi-icône.
fn host(page: &Document, bodies: &[Rect], frame: &Rect) -> Option<usize> {
    let mut all: Vec<(f64, usize)> = bodies.iter().map(|own| gap(own, frame)).zip(0..).collect();
    all.sort_by(|one, other| one.0.total_cmp(&other.0));
    let (near, rank) = *all.first()?;
    let side = kyf_layout::side(page.devices()[rank].size);
    let is_sure = all
        .get(1)
        .is_none_or(|(next, _)| *next >= 2.0 * near && next - near >= side / 2.0);
    (near <= 1.5 * side && is_sure).then_some(rank)
}

/// Huit notes au plus dans ce plan, sans rien cacher : une sur deux près d'un équipement, les autres n'importe où.
fn scattered(plan: &Plan, dice: &mut Dice) -> Vec<Note> {
    const KINDS: [NoteKind; 4] = [
        NoteKind::Text,
        NoteKind::Info,
        NoteKind::Warning,
        NoteKind::Routing,
    ];
    let bounds = plan.scene().bounds().unwrap();
    let (wide, high) = (bounds.width() as usize + 600, bounds.height() as usize + 400);
    let (bodies, mut notes) = (bodies(plan), Vec::<Note>::new());
    let mut frames: Vec<Rect> = Vec::new();
    for rank in 0..200 {
        let width = 120.0 + 20.0 * dice.next(6) as f64;
        let place = if rank % 2 == 0 {
            let by = dice.place(wide, high);
            at(bounds.min.x - 300.0 + by.x, bounds.min.y - 200.0 + by.y)
        } else {
            let (own, by) = (bodies[dice.next(bodies.len())], dice.place(500, 260));
            at(own.min.x - width - 60.0 + by.x, own.min.y - 100.0 + by.y)
        };
        let own = note(format!("n{rank}"), KINDS[rank / 2 % KINDS.len()], place, width);
        let frame = kyf_layout::note_frame(&own).unwrap().rect;
        let taken = bodies.iter().chain(&frames);
        if taken.filter(|own| own.intersects(&frame)).count() == 0 && hidden(plan, &frame).is_empty() {
            notes.push(own);
            frames.push(frame);
        }
        if notes.len() == 8 {
            break;
        }
    }
    notes
}

/// Des salles et des sites, avec des notes posées dans le vide, dehors comme dans les zones.
fn annotated(seed: u64, shape: CableShape) -> Document {
    let document = rooms(seed, shape);
    let session = Session::new(document.clone());
    let notes = scattered(session.plan(), &mut Dice::new(seed + 90));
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
                    assert_eq!(hidden(&made.after, new), Vec::<String>::new(), "{name}");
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

/// Mille tirages de notes dans des plans rangés par rôle. Aucune ne cache rien, celle qui accompagne un équipement reste près de lui, et
/// celle qui n'accompagne personne est à l'écart.
#[test]
fn mille_tirages_ne_cachent_rien_et_gardent_chaque_note_pres_de_son_equipement() {
    const DRAWS: u64 = 25;
    // Ce que l'on a essayé, et ce qui n'a pas eu de place : avec un équipement, puis dans une zone.
    let (mut draws, mut all, mut hosted, mut housed, mut lone) = (0, 0, 0, 0, 0);
    let (mut alone, mut homeless) = (0, 0);
    let mut gaps: [Vec<f64>; 2] = Default::default();
    for seed in 0..14 {
        for shape in SHAPES {
            let session = Session::new(rooms(seed, shape));
            let made = go(&session, Tidy::ByRole);
            if made.still.is_some() {
                continue;
            }
            let (old, new) = (session.plan(), &made.after);
            let rooms = [old, new].map(|plan| tiers::occupied(plan.document(), &plan.labels(), plan.scene()));
            let [was, is] = [old, new].map(|plan| bodies(plan));
            let plan = is.iter().copied().reduce(|one, other| one.union(&other)).unwrap();
            for draw in 0..DRAWS {
                let notes = scattered(old, &mut Dice::new(seed * 100 + draw + 7));
                let page = Document::clone(old.document()).with_notes(notes).unwrap();
                let middles: Vec<Position> = page.notes().iter().map(kyf_edit::middle).collect();
                let looks = [0, 1].map(|rank| Look {
                    page: [&page, new.document()][rank],
                    rooms: &rooms[rank],
                    scene: [old, new][rank].scene(),
                });
                let found = tiers::notes(looks, &middles, false, &AtomicBool::new(false)).unwrap();
                let moves: HashMap<usize, Position> = found.shifts.iter().copied().collect();
                draws += 1;
                for (rank, frame) in frames(&page) {
                    let by = moves.get(&rank).copied().unwrap_or_default();
                    let min = Point::new(frame.min.x + by.x, frame.min.y + by.y);
                    let max = Point::new(frame.max.x + by.x, frame.max.y + by.y);
                    let after = Rect { min, max };
                    let name = format!("tirage {seed} {draw}, {shape:?}, note {rank}");
                    assert_eq!(covered(new, &after), Vec::<String>::new(), "{name}");
                    assert_eq!(hidden(new, &after), Vec::<String>::new(), "{name}");
                    all += 1;
                    let is_out = gap(&plan, &after) > 0.0;
                    if let Some(home) = home(&page, rank) {
                        housed += 1;
                        let grown = found.areas.iter().find(|(area, _)| *area == home);
                        let frame = kyf_layout::area_frame(&new.document().areas()[home]).rect;
                        let frame = grown.map_or(frame, |(_, frame)| *frame);
                        let middle = Point::new(middles[rank].x + by.x, middles[rank].y + by.y);
                        homeless += usize::from(!frame.contains(middle));
                    } else if let Some(own) = host(&page, &was, &frame) {
                        hosted += 1;
                        gaps[0].push(gap(&was[own], &frame));
                        gaps[1].push(gap(&is[own], &after));
                        let near = gap(&is[own], &after);
                        let mut others = is.iter().enumerate().filter(|(rank, _)| *rank != own);
                        let side = kyf_layout::side(page.devices()[own].size);
                        if near > 1.5 * side || others.any(|(_, other)| gap(other, &after) < near + 12.0) {
                            assert!(is_out, "{name}");
                            alone += 1;
                        }
                    } else {
                        lone += 1;
                        assert!(is_out || by == Position::default(), "{name}");
                        assert_eq!(
                            host(&page, &is, &after).filter(|_| by != Position::default()),
                            None,
                            "{name}"
                        );
                    }
                }
            }
        }
    }
    let [before, after] = gaps.each_mut().map(|gaps| {
        gaps.sort_by(f64::total_cmp);
        gaps[gaps.len() / 2]
    });
    println!(
        "{draws} tirages, {all} notes : {hosted} près d'un équipement (médiane {before:.0} puis {after:.0}, {alone} sans place), {housed} en zone ({homeless} sans place), {lone} seules"
    );
    assert!(draws >= 1_000 && hosted > 500 && housed > 500 && lone > 500);
    assert!(
        after < 84.0 && alone * 5 < hosted * 2 && homeless * 20 < housed,
        "{after} {alone} {homeless}"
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
    assert!(said.contains(" 1 note suit, 1 reste à part."), "{said}");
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

/// Une note suit l'équipement qu'elle touche presque. Entre deux, ou trop loin, elle ne suit personne et reste à l'écart.
#[test]
fn une_note_suit_son_equipement_et_au_moindre_doute_personne() {
    let bare = room().document().clone().with_areas(Vec::new()).unwrap();
    let bare = bare.with_notes(Vec::new()).unwrap();
    let was = bodies(Session::new(bare.clone()).plan());
    let pc = was[3];
    // À gauche de PC-2 : à 30, puis à 150. Et entre SW et PC-2, à égale distance des deux.
    let left = |gap: f64| at(pc.min.x - gap - 120.0, pc.center().y - 20.0);
    let between = (was[1].min.x + pc.max.x) / 2.0;
    let cases = [
        (left(30.0), true),
        (left(150.0), false),
        (at(between - 60.0, 30.0), false),
    ];
    for (place, follows) in cases {
        let noted = bare
            .clone()
            .with_notes(vec![note("n", NoteKind::Text, place, 120.0)])
            .unwrap();
        let before = frames(&noted)[0].1;
        assert_eq!(host(&noted, &was, &before), follows.then_some(3), "{before:?}");
        let made = go(&Session::new(noted), Tidy::ByRole);
        let (is, after) = (bodies(&made.after), frames(made.after.document())[0].1);
        let said = made.said(false).1;
        if follows {
            assert!(gap(&is[3], &after) <= 84.0, "{after:?}");
            assert!(said.contains(" 1 note suit."), "{said}");
        } else {
            let plan = is.iter().copied().reduce(|one, other| one.union(&other)).unwrap();
            assert!(gap(&plan, &after) > 0.0 || after == before, "{after:?}");
            assert_eq!(host(made.after.document(), &is, &after), None);
            assert!(said.contains(" 1 note reste à part."), "{said}");
        }
    }
}

/// Cinq mille notes n'arrêtent pas l'aperçu.
#[test]
fn cinq_mille_notes_se_rangent_vite() {
    let bare = room().document().clone();
    let notes = (0..5_000).map(|rank| {
        let (x, y) = (f64::from(rank % 70), f64::from(rank / 70));
        note(
            format!("n{rank}"),
            NoteKind::Text,
            at(x * 150.0 - 5_000.0, y * 60.0 - 2_000.0),
            120.0,
        )
    });
    let session = Session::new(bare.with_notes(notes.collect()).unwrap());
    let start = std::time::Instant::now();
    let made = go(&session, Tidy::ByRole);
    println!("5 000 notes : {:?}, {}", start.elapsed(), made.said(false).1);
    assert!(start.elapsed().as_secs() < 30);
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
