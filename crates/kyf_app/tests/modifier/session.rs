//! La session : entre une action et son plan, puis en revenant en arrière.

use crate::{Dice, documents};
use kyf_app::focus::Target;
use kyf_app::samples;
use kyf_app::session::Session;
use kyf_app::{Command, Texts};
use kyf_model::{Cabling, Document, ObjectId, Position};
use kyf_scene::path::Leg;
use kyf_scene::{Item, Point, Scene, Shape, View};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Les mêmes schémas, et deux avec leurs câbles en peigne : là, tous dépendent les uns des autres.
fn drawings() -> Vec<Document> {
    let combed = [samples::siege().unwrap(), samples::generated(50).unwrap()].map(|document| {
        let cabling = Cabling {
            combed: true,
            ..document.cabling()
        };
        document.with_cabling(cabling)
    });
    documents().into_iter().chain(combed).collect()
}

fn open(document: Document) -> Session {
    let mut session = Session::new(document);
    session.resize(1200.0, 800.0);
    session.set_view(View {
        zoom: 0.6,
        origin: Point::default(),
    });
    session
}

/// Calcule le plan qui manque, comme le fera la fenêtre.
fn settle(session: &mut Session) {
    if let Some(draft) = session.draft() {
        assert!(session.receive(draft.compute()));
    }
    assert!(session.draft().is_none() && session.live().is_none());
    assert_eq!(session.document(), &**session.plan().document());
}

/// Tout ce qui se dessine, et ce que chaque élément représente.
fn picture(session: &Session) -> (Scene, Vec<Option<Target>>) {
    let owners = session.shown(1e12, 1e12, |_| false).map(|shown| shown.target);
    (session.scene().clone(), owners.collect())
}

/// Le nom d'une étiquette qui parle de plusieurs câbles.
const SEVERAL: &str = "plusieurs";

/// L'identifiant de ce que désigne une cible, dans le plan.
fn name(session: &Session, target: Target) -> ObjectId {
    let document = session.plan().document();
    match target {
        Target::Device(rank) => document.devices()[rank].id.clone(),
        Target::Cable(rank) => document.links()[rank].id.clone(),
        Target::Cables(_) => ObjectId::new(SEVERAL),
    }
}

/// Le milieu d'un équipement, à l'écran.
fn place(session: &Session, position: Position) -> Point {
    session.view().to_screen(Point::new(position.x, position.y))
}

/// Où passe chaque trait des câbles d'une scène, sans ses ponts.
fn routes(items: &[Item]) -> HashMap<&str, Vec<Vec<Point>>> {
    let mut found: HashMap<&str, Vec<Vec<Point>>> = HashMap::new();
    for item in items {
        let Shape::Path { path, .. } = &item.shape else {
            continue;
        };
        let points = path.legs().iter().flat_map(|leg| match *leg {
            Leg::Line(end) => vec![end],
            Leg::Corner { corner, end, .. } => vec![corner, end],
            Leg::Curve { from, to, end } => vec![from, to, end],
            Leg::Bridge { .. } => Vec::new(),
        });
        let points = std::iter::once(path.start()).chain(points);
        found.entry(&item.object).or_default().push(points.collect());
    }
    found
}

/// Le plus grand écart d'un point de `a` au tracé `b`.
fn gap(a: &[Point], b: &[Point]) -> f64 {
    let away = |point: &Point| {
        // Un trait peut n'avoir qu'un point.
        let nearest = b.iter().map(|other| (other.x - point.x).hypot(other.y - point.y));
        let ends = b.windows(2).map(|ends| {
            let (from, to) = (ends[0], ends[1]);
            let (x, y) = (to.x - from.x, to.y - from.y);
            let along = ((point.x - from.x) * x + (point.y - from.y) * y) / (x * x + y * y).max(1e-12);
            let along = along.clamp(0.0, 1.0);
            (from.x + x * along - point.x).hypot(from.y + y * along - point.y)
        });
        ends.chain(nearest).fold(f64::INFINITY, f64::min)
    };
    a.iter().map(away).fold(0.0, f64::max)
}

/// Invariant 7 : à l'ouverture, le plan est celui du tracé sans mémoire.
#[test]
fn le_plan_d_ouverture_est_celui_du_trace() {
    for document in drawings() {
        let texts = Texts::of(&document);
        let drawing = kyf_layout::layout(&document).write(&document, &texts);
        let session = open(document);
        assert_eq!(session.scene(), &drawing.scene);
        assert_eq!(session.shortcuts(), drawing.shortcuts);
        assert!(session.draft().is_none() && session.live().is_none());
        assert!(!session.can_undo() && !session.can_redo());
    }
}

/// Invariant 9 : au lâcher, aucun câble touché ne change de route.
///
/// D'un décalage entier, au cent-millième près. Sinon, le tracé recale sur un nombre entier le milieu des câbles à angle, d'une
/// unité au plus, et leur bout peut contourner un coin d'équipement : seul le nombre de traits se compare.
#[test]
fn le_plan_reprend_la_derniere_image_du_geste() {
    let mut dice = Dice(0xd1a6);
    let mut compared = 0;
    for start in drawings() {
        let mut session = open(start);
        for round in 0..40 {
            let objects = dice.objects(session.document());
            if !session.start_drag(objects).unwrap() {
                continue;
            }
            for _ in 0..3 {
                let by = dice.shift();
                let (x, y) = (by.x / 8.0, by.y / 8.0);
                let by = if round % 2 == 0 {
                    Point::new(x.round(), y.round())
                } else {
                    Point::new(x, y)
                };
                session.drag_to(by).unwrap();
            }
            if !session.end_drag().unwrap() {
                continue;
            }
            // Jusqu'au nouveau plan, la dernière image reste.
            let live = session.live().unwrap();
            let seen = live.moving().clone();
            let is_whole = live.by().x.fract() == 0.0 && live.by().y.fract() == 0.0;
            let still = live.still().items.len();
            assert!(session.draft().is_some());
            settle(&mut session);
            let after = &session.scene().items;
            let labels = after.iter().filter(|item| matches!(item.shape, Shape::Label(_)));
            assert_eq!(still + seen.items.len() + labels.count(), after.len());
            let now = routes(after);
            for (cable, before) in routes(&seen.items) {
                let now = &now[cable];
                assert_eq!(before.len(), now.len());
                for (a, b) in before.iter().zip(now).filter(|_| is_whole) {
                    let gap = gap(a, b).max(gap(b, a));
                    assert!(gap < 1e-5, "{cable}, {gap} : {a:?} puis {b:?}");
                    compared += 1;
                }
            }
        }
    }
    assert!(compared > 2_000, "{compared}");
}

/// Invariant 10 : revenir à un état déjà vu rend le même document et le même dessin, même quand des plans ont manqué en route.
#[test]
fn revenir_en_arriere_rend_le_meme_dessin() {
    let mut dice = Dice(0x10f0);
    let mut again = 0;
    for start in drawings() {
        let mut session = open(start);
        let mut states = vec![(session.document().clone(), Some(picture(&session)))];
        let mut now: usize = 0;
        for _ in 0..90 {
            let mut done = false;
            match dice.roll(10) {
                0..=2 => {
                    assert_eq!(session.undo().unwrap(), now > 0);
                    now = now.saturating_sub(1);
                }
                3 | 4 => {
                    let more = now + 1 < states.len();
                    assert_eq!(session.redo().unwrap(), more);
                    now += usize::from(more);
                }
                5..=7 => {
                    if session.start_drag(dice.objects(session.document())).unwrap() {
                        for _ in 0..2 {
                            let by = dice.shift();
                            session.drag_to(Point::new(by.x, by.y)).unwrap();
                        }
                        done = session.end_drag().unwrap();
                    }
                }
                _ => {
                    let mut command = dice.command(session.document());
                    if let Command::Delete { objects } = &mut command {
                        // Il doit rester de quoi continuer.
                        objects.truncate(2);
                    }
                    done = session.play(&command).unwrap().is_some();
                }
            }
            if done {
                states.truncate(now + 1);
                states.push((session.document().clone(), None));
                now += 1;
            }
            assert_eq!(*session.document(), states[now].0);
            assert_eq!(
                (session.can_undo(), session.can_redo()),
                (now > 0, now + 1 < states.len())
            );
            // Une fois sur trois, l'action suivante n'attend pas le plan.
            if dice.roll(3) > 0 {
                settle(&mut session);
                let drawn = picture(&session);
                if let Some(before) = &states[now].1 {
                    assert!(*before == drawn, "{} : pas {now}", session.document().title());
                    again += 1;
                }
                states[now].1 = Some(drawn);
            }
        }
        // Tout annuler sans jamais attendre, jusqu'au tout premier dessin.
        while session.undo().unwrap() {}
        settle(&mut session);
        assert!(states[0].1 == Some(picture(&session)));
    }
    assert!(again > 100, "{again}");
}

/// Chaque sorte d'action, seule, annulée avant puis après l'arrivée de son plan, puis rétablie.
#[test]
fn chaque_action_annulee_rend_le_dessin_d_avant() {
    let mut dice = Dice(0xa11);
    for start in drawings() {
        let mut session = open(start);
        let before = picture(&session);
        for round in 0..24 {
            let (is_drag, waits) = (round % 2 == 0, round % 4 < 2);
            let objects = dice.objects(session.document());
            let done = if is_drag {
                session.start_drag(objects).unwrap()
                    && session.drag_to(Point::new(130.0, -70.0)).unwrap()
                    && session.end_drag().unwrap()
            } else {
                session.play(&Command::Delete { objects }).unwrap().is_some()
            };
            if !done {
                continue;
            }
            let after = waits.then(|| {
                settle(&mut session);
                picture(&session)
            });
            assert!(session.undo().unwrap());
            settle(&mut session);
            assert!(
                picture(&session) == before,
                "{} : {round}",
                session.document().title()
            );
            assert!(session.redo().unwrap());
            settle(&mut session);
            assert!(after.is_none_or(|after| after == picture(&session)));
            assert!(session.undo().unwrap());
            settle(&mut session);
            assert!(picture(&session) == before);
        }
    }
}

/// Invariant 12 : un calcul périmé est jeté, même si le document est redevenu égal, et même s'il vient d'un autre schéma.
#[test]
fn un_calcul_perime_n_est_jamais_affiche() {
    let mut session = open(samples::siege().unwrap());
    let objects = vec![session.document().devices()[0].id.clone()];
    let by = Position { x: 40.0, y: 0.0 };
    let command = Command::Move { objects, by };
    session.play(&command).unwrap();
    // Le calcul est sur un autre fil pendant que le document change encore.
    let draft = session.draft().unwrap();
    let work = std::thread::spawn(move || draft.compute());
    session.undo().unwrap();
    session.redo().unwrap();
    let shown = Arc::clone(session.plan());
    assert!(!session.receive(work.join().unwrap()));
    assert!(Arc::ptr_eq(&shown, session.plan()));

    let [first, second, late] = [(); 3].map(|()| session.draft().unwrap());
    let mut other = open(samples::siege().unwrap());
    other.play(&command).unwrap();
    assert!(!other.receive(first.compute()));
    assert!(session.receive(second.compute()));
    assert!(session.draft().is_none());
    // Le même, une seconde fois.
    assert!(!session.receive(late.compute()));
}

/// Entre une action et son plan, les rangs à l'écran sont ceux de l'ancien document : rien ne vise l'objet d'à côté.
#[test]
fn avant_le_nouveau_plan_rien_ne_vise_le_mauvais_objet() {
    let mut dice = Dice(0xbad);
    for start in drawings() {
        let mut session = open(start.clone());
        // Ce qui est sous chaque équipement et au milieu de chaque câble, tant que le plan est à jour.
        let mut points: Vec<Point> = start
            .devices()
            .iter()
            .map(|device| place(&session, device.position))
            .collect();
        for item in &session.scene().items {
            if let Shape::Path { path, .. } = &item.shape {
                let middle = path.segments().next();
                let middle = middle.map(|(a, b)| Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0));
                points.extend(middle.map(|point| session.view().to_screen(point)));
            }
        }
        let under = |session: &Session| -> Vec<Option<ObjectId>> {
            let under = points.iter().map(|point| session.target_at(*point));
            under
                .map(|target| target.map(|target| name(session, target)))
                .collect()
        };
        let before = under(&session);
        for _ in 0..12 {
            // Le premier du document part : tous les rangs qui suivent changent.
            let mut objects = dice.objects(&start);
            objects.truncate(4);
            objects.push(start.devices()[0].id.clone());
            let kept = start
                .devices()
                .iter()
                .rev()
                .find(|device| !objects.contains(&device.id));
            let chosen = kept.map(|device| device.id.clone());
            session.select(chosen.clone());
            let aimed = dice.roll(points.len());
            session.hover_at(Some(points[aimed]));
            let hovered = session.hovered().map(|target| name(&session, target));

            session.play(&Command::Delete { objects }).unwrap().unwrap();
            let own: HashSet<ObjectId> = {
                let document = session.document();
                let links = document.links().iter().map(|link| link.id.clone());
                document
                    .devices()
                    .iter()
                    .map(|device| device.id.clone())
                    .chain(links)
                    .collect()
            };
            let is_own = |id: &ObjectId| own.contains(id) || id.as_str() == SEVERAL;
            assert_eq!(session.selected().map(|device| device.id.clone()), chosen);
            let still = session.hovered().map(|target| name(&session, target));
            let is_left = |id: &ObjectId| is_own(id) && (id.as_str() != SEVERAL || still.is_some());
            assert_eq!(still, hovered.clone().filter(is_left));
            for (point, (old, new)) in points.iter().zip(before.iter().zip(under(&session))) {
                assert!(new.as_ref().is_none_or(is_own), "{new:?}");
                // Une étiquette de plusieurs câbles part avec le dernier.
                let is_left = |id: &ObjectId| is_own(id) && (id.as_str() != SEVERAL || new.is_some());
                if old.as_ref().is_some_and(is_left) {
                    assert_eq!(*old, new);
                }
                if let Some(device) = session.device_at(*point) {
                    assert_eq!(new, Some(device.id.clone()));
                }
            }
            for found in session.search("a", usize::MAX) {
                assert_eq!(session.document().device(&found.device.id), Some(found.device));
            }

            // Le plan arrive : les rangs changent, pas les objets.
            settle(&mut session);
            assert_eq!(session.selected().map(|device| device.id.clone()), chosen);
            let still = session.hovered().map(|target| name(&session, target));
            let is_left = |id: &ObjectId| is_own(id) && (id.as_str() != SEVERAL || still.is_some());
            assert_eq!(still, hovered.filter(is_left));
            if let Some(id) = &chosen {
                let rank = session.document().rank(id).unwrap();
                assert!(session.focus().keeps(Target::Device(rank)));
            }
            // Ce qui revient ne se vise pas avant d'être à l'écran.
            session.undo().unwrap();
            assert!(under(&session).iter().flatten().all(is_own));
            settle(&mut session);
            session.select(None);
            assert_eq!(under(&session), before);
        }
    }
}

/// Un équipement lâché se vise là où on le voit, pas là où l'ancien plan le montre.
#[test]
fn un_equipement_lache_se_choisit_a_sa_nouvelle_place() {
    let mut session = open(samples::siege().unwrap());
    let device = session.document().devices()[2].clone();
    let old = place(&session, device.position);
    session.start_drag(vec![device.id.clone()]).unwrap();
    session.drag_to(Point::new(5_000.0, 3_000.0)).unwrap();
    session.end_drag().unwrap();
    let new = place(&session, session.document().device(&device.id).unwrap().position);
    for _ in 0..2 {
        assert_eq!(session.device_at(new).map(|device| &device.id), Some(&device.id));
        assert_ne!(session.device_at(old).map(|device| &device.id), Some(&device.id));
        settle(&mut session);
    }
}

/// Pendant un geste, rien d'autre ne change le document ; abandonné, il ne laisse aucune trace.
#[test]
fn un_geste_abandonne_ne_laisse_rien() {
    let mut session = open(samples::siege().unwrap());
    let id = session.document().devices()[0].id.clone();
    let shift = |x: f64| Command::Move {
        objects: vec![id.clone()],
        by: Position { x, y: 0.0 },
    };
    session.play(&shift(20.0)).unwrap();
    settle(&mut session);
    session.undo().unwrap();
    settle(&mut session);
    let (document, drawn, version) = (session.document().clone(), picture(&session), session.version());

    assert!(session.start_drag(vec![id.clone()]).unwrap());
    assert!(!session.start_drag(vec![id.clone()]).unwrap());
    assert!(session.drag_to(Point::new(60.0, 40.0)).unwrap());
    assert!(!session.drag_to(Point::new(60.0, 40.0)).unwrap());
    assert_eq!(
        session.drag_to(Point::new(f64::NAN, 0.0)).unwrap_err().code(),
        "EDT-002"
    );
    assert_eq!(session.live().unwrap().by(), Point::new(60.0, 40.0));
    assert!(session.live().unwrap().touches(&id));
    assert!(!session.undo().unwrap() && !session.redo().unwrap());
    assert_eq!(session.play(&shift(20.0)).unwrap(), None);
    assert!(session.cancel_drag() && !session.cancel_drag());
    // Un geste revenu à son départ ne laisse rien non plus.
    session.start_drag(vec![id.clone()]).unwrap();
    session.drag_to(Point::new(60.0, 40.0)).unwrap();
    session.drag_to(Point::default()).unwrap();
    assert!(!session.end_drag().unwrap() && !session.end_drag().unwrap());

    assert!(session.live().is_none() && session.draft().is_none());
    assert!(!session.can_undo() && session.can_redo());
    assert_eq!(session.version(), version);
    assert_eq!(*session.document(), document);
    assert!(picture(&session) == drawn);
    let lost = ObjectId::new("absent");
    assert_eq!(session.start_drag(vec![lost]).unwrap_err().code(), "EDT-001");
    let link = session.document().links()[0].id.clone();
    assert!(!session.start_drag(vec![link]).unwrap());
}

/// Une flèche tenue ne fait qu'un pas, et revient au même dessin.
#[test]
fn une_fleche_tenue_s_annule_d_un_coup() {
    let mut session = open(samples::siege().unwrap());
    let before = picture(&session);
    let id = session.document().devices()[1].id.clone();
    let push = |session: &mut Session, x: f64| {
        let objects = vec![id.clone()];
        let by = Position { x, y: 0.0 };
        session.play_joined(1, &Command::Move { objects, by }).unwrap();
    };
    for step in 0..9 {
        push(&mut session, 20.0);
        if step % 3 == 0 {
            settle(&mut session);
        }
    }
    session.close();
    assert!(session.undo().unwrap() && !session.can_undo());
    settle(&mut session);
    assert!(picture(&session) == before);
    // Aller et revenir dans le même geste ne laisse aucun pas, ni rien à rétablir.
    push(&mut session, 20.0);
    settle(&mut session);
    push(&mut session, -20.0);
    assert!(!session.can_undo());
    settle(&mut session);
    assert!(picture(&session) == before);
}

/// Les temps d'un geste et de ses suites, à 500 et 2 000 équipements. Ils sont écrits, et bornés très largement.
#[test]
fn les_temps_d_une_action() {
    for count in [500, 2000] {
        let mut session = open(samples::generated(count).unwrap());
        let links = session.document().links().iter();
        let mut ends: HashMap<&ObjectId, usize> = HashMap::new();
        for end in links.flat_map(|link| [&link.a.device, &link.b.device]) {
            *ends.entry(end).or_default() += 1;
        }
        // Le plus relié.
        let (id, _) = ends.into_iter().max_by_key(|(id, count)| (*count, *id)).unwrap();
        let id = id.clone();
        let mut times: Vec<[Duration; 6]> = Vec::new();
        for _ in 0..15 {
            let clock = Instant::now();
            session.start_drag(vec![id.clone()]).unwrap();
            let started = clock.elapsed();
            session.drag_to(Point::new(90.0, 50.0)).unwrap();
            let moved = clock.elapsed();
            session.end_drag().unwrap();
            let ended = clock.elapsed();
            let plan = session.draft().unwrap().compute();
            let computed = clock.elapsed();
            session.receive(plan);
            let received = clock.elapsed();
            session.undo().unwrap();
            let undone = clock.elapsed();
            settle(&mut session);
            times.push([
                started,
                moved - started,
                ended - moved,
                computed - ended,
                received - computed,
                undone - received,
            ]);
        }
        let median = |part: usize| {
            let mut part: Vec<Duration> = times.iter().map(|times| times[part]).collect();
            part.sort();
            part[part.len() / 2]
        };
        let [started, moved, ended, computed, received, undone] = [0, 1, 2, 3, 4, 5].map(median);
        println!(
            "{count} : commencer {started:.1?}, image {moved:.1?}, finir {ended:.1?}, plan {computed:.1?}, recevoir {received:.1?}, annuler {undone:.1?}"
        );
        assert!(started + moved + ended + computed + received + undone < Duration::from_secs(5));
    }
}
