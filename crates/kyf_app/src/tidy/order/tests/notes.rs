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
            let old_bodies = bodies(session.plan());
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
                    if let Some(own) = host(&document, &old_bodies, old) {
                        let other = stolen(&document, &bodies(&made.after), own, new);
                        assert_eq!(other, None, "{name}");
                    }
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

/// Vrai si cette note a toujours l'air de parler de cet équipement : à une icône et demie au plus, et plus près de lui que des autres.
fn is_by(page: &Document, bodies: &[Rect], own: usize, frame: &Rect) -> bool {
    let near = gap(&bodies[own], frame);
    let mut others = bodies.iter().enumerate().filter(|(rank, _)| *rank != own);
    near <= 1.5 * kyf_layout::side(page.devices()[own].size)
        && others.all(|(_, other)| gap(other, frame) >= near + 11.9)
}

/// L'équipement dont cette note a maintenant l'air de parler, alors qu'elle en accompagnait un autre : à une icône et demie au plus,
/// deux fois plus près, et d'au moins une demi-icône.
fn stolen(page: &Document, bodies: &[Rect], own: usize, frame: &Rect) -> Option<usize> {
    let far = gap(&bodies[own], frame);
    (0..bodies.len()).filter(|rank| *rank != own).find(|rank| {
        let (near, side) = (
            gap(&bodies[*rank], frame),
            kyf_layout::side(page.devices()[*rank].size),
        );
        near <= 1.5 * side && far >= 2.0 * near && far - near >= side / 2.0
    })
}

/// Les zones qu'un agrandissement rapproche à moins d'un air d'une autre, ou d'un équipement du dehors.
fn crowded(page: &Document, bodies: &[Rect], grown: &[(usize, Rect)]) -> Vec<String> {
    let before: Vec<Rect> = page
        .areas()
        .iter()
        .map(|area| kyf_layout::area_frame(area).rect)
        .collect();
    let mut after = before.clone();
    for (rank, frame) in grown {
        after[*rank] = *frame;
    }
    let mut found = Vec::new();
    for (rank, _) in grown {
        let (from, to) = (before[*rank], after[*rank]);
        let zones = before
            .iter()
            .zip(&after)
            .zip(page.areas())
            .map(|((was, is), area)| (was, is, &area.name));
        let devices = bodies
            .iter()
            .zip(page.devices())
            .map(|(own, device)| (own, own, &device.name));
        for (was, is, name) in zones.chain(devices) {
            let least = gap(&from, was).min(12.0);
            if !from.intersects(was) && (to.intersects(is) || gap(&to, is) < least - 1e-6) {
                found.push(format!(
                    "{} et {name} : {:.1}",
                    page.areas()[*rank].name,
                    gap(&to, is)
                ));
            }
        }
    }
    found
}

/// Ce que des tirages ont donné.
#[derive(Default)]
struct Tally {
    draws: usize,
    all: usize,
    lone: usize,
    /// Dehors, puis en zone : près d'un équipement, et combien n'ont plus de place près de lui.
    hosted: [usize; 2],
    alone: [usize; 2],
    /// Sorties de leur zone, et celles qui auraient pu l'agrandir.
    homeless: usize,
    cramped: usize,
    /// Zones agrandies, et ce qu'elles serrent.
    grown: usize,
    tight: Vec<String>,
    /// Mauvais voisins : dehors, en zone, puis près de qui ne suivait personne.
    wrong: Vec<(String, usize)>,
    unsaid: usize,
    /// La distance de chacune à son équipement, avant et après.
    gaps: [Vec<f64>; 2],
}

impl Tally {
    fn add(&mut self, other: Self) {
        self.draws += other.draws;
        self.all += other.all;
        self.lone += other.lone;
        for place in 0..2 {
            self.hosted[place] += other.hosted[place];
            self.alone[place] += other.alone[place];
        }
        self.homeless += other.homeless;
        self.cramped += other.cramped;
        self.grown += other.grown;
        self.tight.extend(other.tight);
        self.wrong.extend(other.wrong);
        self.unsaid += other.unsaid;
        for (own, other) in self.gaps.iter_mut().zip(other.gaps) {
            own.extend(other);
        }
    }
}

/// Mille tirages de notes dans des plans rangés. Aucune ne cache rien ni n'a l'air de parler d'un autre équipement que le sien, dehors
/// comme dans une zone, et celles qui n'accompagnent plus personne sont annoncées.
///
/// En quatre parts lancées ensemble, jugées d'un seul compte.
fn draw_a_thousand(how: Tidy) {
    let parts = std::thread::scope(|scope| {
        let parts = [0, 1, 2, 3].map(|part| scope.spawn(move || draw_a_quarter(how, part)));
        parts.map(|part| part.join().unwrap())
    });
    let mut tally = Tally::default();
    parts.into_iter().for_each(|part| tally.add(part));
    let Tally {
        draws,
        all,
        lone,
        hosted,
        alone,
        homeless,
        cramped,
        grown,
        tight,
        wrong,
        unsaid,
        mut gaps,
    } = tally;
    let [before, after] = gaps.each_mut().map(|gaps| {
        gaps.sort_by(f64::total_cmp);
        gaps[gaps.len() / 2]
    });
    let count = |place: usize| wrong.iter().filter(|(_, own)| *own == place).count();
    println!(
        "{how:?} : {draws} tirages, {all} notes, {lone} seules. Près d'un équipement, dehors puis en zone : {hosted:?}, sans place {alone:?}, médiane {before:.0} puis {after:.0}. Hors de leur zone {homeless}, dont {cramped} qui auraient pu l'agrandir. Mauvais voisin {:?}, mal annoncées {unsaid}. Zones agrandies {grown}, serrées {}",
        [count(0), count(1), count(2)],
        tight.len()
    );
    assert_eq!(wrong.first(), None);
    assert_eq!(tight.first(), None);
    assert_eq!((unsaid, cramped), (0, 0));
    assert!(draws >= 1_000 && hosted[0] > 300 && hosted[1] > 300 && lone > 500);
    assert!(
        after < 84.0 && (alone[0] + alone[1]) * 5 < (hosted[0] + hosted[1]) * 2 && homeless * 20 < all,
        "{after} {alone:?} {homeless}"
    );
}

/// Un quart de ces tirages.
fn draw_a_quarter(how: Tidy, part: u64) -> Tally {
    const DRAWS: u64 = 12;
    let (mut draws, mut all, mut lone, mut homeless, mut cramped) = (0, 0, 0, 0, 0);
    // Dehors, puis en zone : près d'un équipement, et combien n'ont plus de place près de lui.
    let (mut hosted, mut alone) = ([0; 2], [0; 2]);
    let (mut grown, mut tight) = (0, Vec::new());
    let (mut wrong, mut unsaid) = (Vec::new(), 0);
    let mut gaps: [Vec<f64>; 2] = Default::default();
    for seed in (part..60).step_by(4) {
        for shape in SHAPES {
            if draws >= 250 {
                break;
            }
            let session = Session::new(rooms(seed, shape));
            let made = go(&session, how);
            if made.still.is_some() {
                continue;
            }
            let (old, new) = (session.plan(), &made.after);
            let rooms = [old, new].map(|plan| tiers::occupied(plan.document(), &plan.labels(), plan.scene()));
            let [was, is] = [old, new].map(|plan| bodies(plan));
            for draw in 0..DRAWS {
                let notes = scattered(old, &mut Dice::new(seed * 100 + draw + 7));
                let page = Document::clone(old.document()).with_notes(notes).unwrap();
                let middles: Vec<Position> = page.notes().iter().map(kyf_edit::middle).collect();
                let looks = [0, 1].map(|rank| Look {
                    page: [&page, new.document()][rank],
                    rooms: &rooms[rank],
                    scene: [old, new][rank].scene(),
                });
                let keeps = how == Tidy::Straighten;
                let found = tiers::notes(looks, &middles, keeps, &AtomicBool::new(false)).unwrap();
                let moves: HashMap<usize, Position> = found.shifts.iter().copied().collect();
                draws += 1;
                grown += found.areas.len();
                tight.extend(crowded(new.document(), &is, &found.areas));
                let mut apart = 0;
                for (rank, frame) in frames(&page) {
                    let by = moves.get(&rank).copied().unwrap_or_default();
                    let min = Point::new(frame.min.x + by.x, frame.min.y + by.y);
                    let max = Point::new(frame.max.x + by.x, frame.max.y + by.y);
                    let after = Rect { min, max };
                    let name = format!("{how:?}, tirage {seed} {draw}, {shape:?}, note {rank}");
                    assert_eq!(covered(new, &after), Vec::<String>::new(), "{name}");
                    assert_eq!(hidden(new, &after), Vec::<String>::new(), "{name}");
                    all += 1;
                    let home = home(&page, rank);
                    let is_home = home.is_some_and(|home| {
                        let grown = found.areas.iter().find(|(area, _)| *area == home);
                        let frame = kyf_layout::area_frame(&new.document().areas()[home]).rect;
                        let frame = grown.map_or(frame, |(_, frame)| *frame);
                        frame.contains(Point::new(middles[rank].x + by.x, middles[rank].y + by.y))
                    });
                    if let Some(home) = home.filter(|_| !is_home) {
                        // Faute de place : sa zone est verrouillée, ou elle n'y tenait pas entière.
                        homeless += 1;
                        let areas = page.areas().iter().filter(|area| area.holds(middles[rank]));
                        let fitted = holds(&kyf_layout::area_frame(&page.areas()[home]).rect, &frame);
                        cramped += usize::from(fitted && !areas.clone().any(|area| area.locked));
                    }
                    if let Some(own) = host(&page, &was, &frame) {
                        let place = usize::from(home.is_some());
                        hosted[place] += 1;
                        gaps[0].push(gap(&was[own], &frame));
                        gaps[1].push(gap(&is[own], &after));
                        if !is_by(&page, &is, own, &after) {
                            alone[place] += 1;
                            apart += 1;
                        }
                        wrong.extend(stolen(&page, &is, own, &after).map(|_| (name, place)));
                    } else {
                        lone += 1;
                        apart += usize::from(!is_home);
                        // Elle ne suivait personne : elle n'a l'air de parler de personne, même si seul un nom a changé de côté.
                        let other = host(&page, &is, &after);
                        wrong.extend(other.map(|_| (name, 2)));
                    }
                }
                unsaid += usize::from(found.apart != apart);
            }
        }
    }
    Tally {
        draws,
        all,
        lone,
        hosted,
        alone,
        homeless,
        cramped,
        grown,
        tight,
        wrong,
        unsaid,
        gaps,
    }
}

/// Les mêmes tirages, du vrai aperçu au plan que « Garder » écrit. Un nom y change de côté sans que son équipement bouge.
fn preview_a_quarter(how: Tidy, part: u64) -> ([usize; 4], Vec<String>) {
    let (mut draws, mut all, mut flips, mut cramped, mut wrong) = (0, 0, 0, 0, Vec::new());
    for seed in (part..).step_by(4) {
        for shape in SHAPES {
            if draws >= 250 {
                return ([draws, all, flips, cramped], wrong);
            }
            let bare = Session::new(rooms(seed, shape));
            if go(&bare, how).still.is_some() {
                continue;
            }
            for draw in 0..6 {
                let notes = scattered(bare.plan(), &mut Dice::new(seed * 100 + draw + 7));
                let page = bare.document().clone().with_notes(notes).unwrap();
                let session = Session::new(page.clone());
                let made = go(&session, how);
                draws += 1;
                let [was, is] = [session.plan(), &made.after].map(|plan| bodies(plan));
                let after = made.after.document();
                let pairs = page
                    .devices()
                    .iter()
                    .zip(after.devices())
                    .zip(was.iter().zip(&is));
                let turned =
                    pairs.filter(|((from, to), (was, is))| from.position == to.position && was != is);
                flips += turned.count();
                for ((rank, old), (_, new)) in frames(&page).iter().zip(&frames(after)) {
                    all += 1;
                    let other = match host(&page, &was, old) {
                        Some(own) => stolen(&page, &is, own, new),
                        None => host(after, &is, new),
                    };
                    let name = format!("{how:?}, tirage {seed} {draw}, {shape:?}, note {rank}");
                    wrong.extend(other.map(|other| format!("{name} : {}", page.devices()[other].name)));
                    if let Some(own) = home(&page, *rank).filter(|own| home(after, *rank) != Some(*own)) {
                        let middle = kyf_edit::middle(&page.notes()[*rank]);
                        let mut areas = page.areas().iter().filter(|area| area.holds(middle));
                        let fitted = holds(&kyf_layout::area_frame(&page.areas()[own]).rect, old);
                        cramped += usize::from(fitted && !areas.any(|area| area.locked));
                    }
                }
            }
        }
    }
    unreachable!()
}

/// Les quatre parts ensemble.
fn preview_a_thousand(how: Tidy) {
    let parts = std::thread::scope(|scope| {
        let parts = [0, 1, 2, 3].map(|part| scope.spawn(move || preview_a_quarter(how, part)));
        parts.map(|part| part.join().unwrap())
    });
    let mut counts = [0; 4];
    let mut wrong = Vec::new();
    for (own, found) in parts {
        counts = std::array::from_fn(|rank| counts[rank] + own[rank]);
        wrong.extend(found);
    }
    let [draws, all, flips, cramped] = counts;
    println!(
        "{how:?}, aperçus : {draws} tirages, {all} notes, {flips} noms qui changent de place seuls, {} mauvais voisins, {cramped} sorties d'une zone libre",
        wrong.len()
    );
    assert_eq!(wrong.first(), None);
    assert_eq!(cramped, 0);
    assert!(draws >= 1_000 && (flips > 100 || how == Tidy::ByRole), "{flips}");
}

#[test]
fn mille_apercus_par_role_ne_trompent_sur_aucun_equipement() {
    preview_a_thousand(Tidy::ByRole);
}

#[test]
fn mille_apercus_redresses_ne_trompent_sur_aucun_equipement() {
    preview_a_thousand(Tidy::Straighten);
}

#[test]
fn mille_tirages_par_role_ne_trompent_sur_aucun_equipement() {
    draw_a_thousand(Tidy::ByRole);
}

#[test]
fn mille_tirages_redresses_ne_trompent_sur_aucun_equipement() {
    draw_a_thousand(Tidy::Straighten);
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
