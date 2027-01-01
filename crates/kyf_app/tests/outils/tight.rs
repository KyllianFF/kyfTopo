//! Ce qui arrive ne recouvre ni un équipement, ni son nom : sur des plans serrés tirés au hasard, à graine fixe, de toutes les façons
//! de poser.

use crate::{Bench, device, document, id};
use kyf_app::catalog;
use kyf_app::device_side;
use kyf_app::shortcuts::{Action, Key, Mods};
use kyf_app::tools::{Effect, landing};
use kyf_model::{Device, DeviceSize, Document, MAX_COORDINATE, ObjectId, Position};
use kyf_scene::{Point, Rect};

struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % sides.max(1) as u64) as usize
    }
}

/// Ce que le calcul des noms laisse mordre sur une icône, au plus, dans l'unité du plan.
const BITE: f64 = 7.0;

fn icon(device: &Device) -> Rect {
    let center = Point::new(device.position.x, device.position.y);
    Rect::square(center, device_side(device.size))
}

fn covers(one: &Rect, other: &Rect) -> bool {
    // Deux bords qui se touchent ne se recouvrent pas.
    one.expand(-0.01).intersects(&other.expand(-0.01))
}

/// Au plus `count` équipements dans un carré de ce côté, aussi serrés que le hasard le veut, sans se recouvrir.
fn tight(dice: &mut Dice, count: usize, side: usize) -> Document {
    let mut devices: Vec<Device> = Vec::new();
    for rank in 0..count {
        let place = |dice: &mut Dice| dice.roll(side) as f64 - side as f64 / 2.0;
        let (x, y) = (place(dice), place(dice));
        let mut one = device(&format!("d{rank}"), x.round(), y.round());
        one.size = [DeviceSize::Small, DeviceSize::Normal, DeviceSize::Large][dice.roll(3)];
        one.name = format!("SW-{}", "étage".repeat(dice.roll(5)));
        one.address = (dice.roll(3) == 0).then(|| format!("10.0.99.{rank}/24"));
        if !devices.iter().any(|other| covers(&icon(other), &icon(&one))) {
            devices.push(one);
        }
    }
    let links = devices.windows(2).enumerate();
    let links =
        links.map(|(rank, two)| crate::link(&format!("l{rank}"), two[0].id.as_str(), two[1].id.as_str()));
    let links = links.collect();
    document(devices, links)
}

/// Aucun équipement n'en recouvre un autre, et aucun arrivant ne recouvre un nom écrit avant lui.
fn check(bench: &mut Bench, texts: &[(ObjectId, Rect)], old: usize, case: &str) {
    let all = bench.session.document().devices();
    for (rank, new) in all.iter().enumerate().skip(old) {
        for other in &all[..rank] {
            assert!(
                !covers(&icon(new), &icon(other)),
                "{case} : {} sur {}",
                new.name,
                other.name
            );
        }
        for (owner, text) in texts {
            assert!(
                !covers(&icon(new), text),
                "{case} : {} sur le nom de {owner}",
                new.name
            );
        }
    }
    // Le plan calculé ensuite n'écrit pas non plus un nom sous l'arrivant. Un groupe copié garde sa forme, serrée ou non : entre ses
    // équipements, rien n'est promis. Dans un plan serré, ce calcul laisse parfois un nom mordre de quelques unités sur le bord d'une
    // icône plutôt que de barrer un câble : ici, seul un nom caché compte.
    bench.settle();
    let session = &bench.session;
    let (here, arrived) = session.document().devices().split_at(old);
    for new in arrived {
        let own = session.view().rect_to_screen(&icon(new).expand(-BITE));
        for other in here {
            let text = session.name_place(&other.id);
            let is_clear = text.is_none_or(|(_, text)| !covers(&own, &text));
            assert!(is_clear, "{case} : le nom de {} sous {}", other.name, new.name);
        }
    }
}

/// Les noms écrits sur le plan, dans son unité.
fn texts(bench: &Bench) -> Vec<(ObjectId, Rect)> {
    let view = bench.session.view();
    let devices = bench.session.document().devices().iter();
    let texts = devices.filter_map(|device| {
        let (_, text) = bench.session.name_place(&device.id)?;
        let place = Rect {
            min: view.to_plan(text.min),
            max: view.to_plan(text.max),
        };
        Some((device.id.clone(), place))
    });
    texts.collect()
}

/// Un point d'où l'on pose : souvent sur un équipement, parfois juste à côté ou n'importe où.
fn point(dice: &mut Dice, bench: &Bench) -> Point {
    let devices = bench.session.document().devices();
    let place = devices[dice.roll(devices.len())].position;
    let off = |dice: &mut Dice, most: usize| dice.roll(2 * most + 1) as f64 - most as f64;
    match dice.roll(3) {
        0 => Point::new(place.x, place.y),
        1 => Point::new(place.x + off(dice, 120), place.y + off(dice, 120)),
        _ => Point::new(off(dice, 500), off(dice, 400)),
    }
}

#[test]
fn rien_ne_se_pose_sur_un_equipement_ni_sur_un_nom() {
    let kinds = catalog::all();
    let mut posed = 0;
    for seed in 1..=60_u64 {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let (count, side) = (10 + dice.roll(200), 400 + dice.roll(1000));
        let zoom = [0.3, 0.6, 1.0, 1.0, 1.5][dice.roll(5)];
        let mut bench = Bench::new(tight(&mut dice, count, side), zoom);
        for turn in 0..8 {
            let old = bench.session.document().devices().len();
            let texts = texts(&bench);
            let kind = &kinds[dice.roll(kinds.len())];
            let at = point(&mut dice, &bench);
            let chosen = bench.session.document().devices()[dice.roll(old)].id.clone();
            let way = dice.roll(7);
            let case = format!("graine {seed}, tour {turn}, façon {way}");
            let told = match way {
                0 | 1 => {
                    let at = (way == 0).then_some(at);
                    let told = landing(at, None, &bench.session);
                    bench.tools.pose(kind, at, &mut bench.session);
                    Some(told)
                }
                2 => {
                    let told = landing(Some(at), Some(&chosen), &bench.session);
                    let kind = catalog::find("switch").unwrap();
                    let effect = bench.tools.attach(kind, Some(at), &chosen, &mut bench.session);
                    assert!(matches!(effect, Effect::Say(_)), "{case} {effect:?}");
                    Some(told)
                }
                3 => {
                    // Une tuile du catalogue, avec ou sans Alt.
                    bench.mods = [Mods::NONE, Mods::ALT][dice.roll(2)];
                    bench.tools.arm(kind, &mut bench.session);
                    bench.move_to(at.x, at.y);
                    let told = bench.tools.preview().unwrap().1;
                    bench.click(at.x, at.y);
                    bench.mods = Mods::NONE;
                    Some(told)
                }
                4 => {
                    bench.select("");
                    bench.move_to(at.x, at.y);
                    bench.key(Mods::NONE, Key::Char('s'));
                    None
                }
                _ => {
                    let some = bench.session.document().devices().iter();
                    let some: Vec<_> = some
                        .map(|device| device.id.clone())
                        .take(1 + dice.roll(5))
                        .collect();
                    bench.session.select_only(some);
                    if way == 5 {
                        bench.act(Action::Copy);
                        bench.act(Action::Paste);
                        bench.act(Action::Paste);
                    } else {
                        bench.act(Action::Duplicate);
                    }
                    None
                }
            };
            let all = bench.session.document().devices();
            assert!(all.len() > old, "{case}");
            posed += all.len() - old;
            if let Some(told) = told {
                // L'aperçu a dit vrai.
                assert_eq!(all[old].position, Position { x: told.x, y: told.y }, "{case}");
            }
            check(&mut bench, &texts, old, &case);
        }
    }
    println!("{posed} équipements posés");
}

/// Tant qu'il reste une place à l'écran, il s'y pose et la vue ne bouge pas. Sinon, il va au plus près et la vue l'y suit.
#[test]
fn sans_place_a_l_ecran_la_vue_suit_sans_rien_empiler() {
    for hole in [Some((480.0, -400.0)), None] {
        // De 80 en 80, jusqu'à bien au-delà de l'écran : aucune place entre deux.
        let all =
            (-12..=12).flat_map(|x| (-10..=10).map(move |y| (80.0 * f64::from(x), 80.0 * f64::from(y))));
        let all =
            all.filter(|(x, y)| hole.is_none_or(|(at, up)| (x - at).abs() > 80.0 || (y - up).abs() > 80.0));
        let devices = all
            .enumerate()
            .map(|(rank, (x, y))| device(&format!("d{rank}"), x, y));
        let mut bench = Bench::new(document(devices.collect(), Vec::new()), 1.0);
        let old = bench.session.document().devices().len();
        for at in [Some(Point::default()), None] {
            let (before, texts) = (bench.session.view(), texts(&bench));
            bench
                .tools
                .pose(catalog::find("nas").unwrap(), at, &mut bench.session);
            let new = bench.session.selected().unwrap().clone();
            let seen = bench.session.view().rect_to_screen(&icon(&new));
            let screen = Rect::from_points(Point::default(), Point::new(1200.0, 1000.0));
            assert!(
                screen.contains(seen.min) && screen.contains(seen.max),
                "{hole:?} {seen:?}"
            );
            assert_eq!(bench.session.view() == before, hole.is_some(), "{hole:?}");
            bench.session.set_view(before);
            check(&mut bench, &texts, old, "plein");
            bench.act(Action::Undo);
            bench.settle();
        }
    }
}

/// Viser juste à côté d'un équipement ne déplace rien : seul ce qui recouvrirait va ailleurs.
#[test]
fn une_place_libre_se_prend_telle_quelle() {
    let bench = Bench::new(document(vec![device("a", 0.0, 0.0)], Vec::new()), 1.0);
    for (x, y) in [(-60.0, 0.0), (0.0, -60.0), (-500.0, -400.0), (900.0, 0.0)] {
        assert_eq!(
            landing(Some(Point::new(x, y)), None, &bench.session),
            Point::new(x, y)
        );
    }
    // Dans un coin du plan, il n'y a de place que vers l'intérieur.
    let corner = device("a", MAX_COORDINATE, -MAX_COORDINATE);
    let bench = Bench::new(document(vec![corner], Vec::new()), 1.0);
    let place = landing(
        Some(Point::new(MAX_COORDINATE, -MAX_COORDINATE)),
        None,
        &bench.session,
    );
    assert!(place.x <= MAX_COORDINATE && place.y >= -MAX_COORDINATE);
    assert!(
        (place.x - MAX_COORDINATE).hypot(place.y + MAX_COORDINATE) <= 200.0,
        "{place:?}"
    );
    assert!(bench.session.document().device(&id("a")).is_some());
}

/// Un groupe de `side` × `side`, tous les 120, et quatre équipements au loin.
fn crowd(side: usize) -> Document {
    let middle = (side as f64 - 1.0) * 60.0;
    let place = |rank: usize| (rank as f64).mul_add(120.0, -middle);
    let all = (0..side * side).map(|rank| (format!("g{rank}"), place(rank % side), place(rank / side)));
    let far = [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)];
    let far = far.into_iter().enumerate();
    let far = far.map(|(rank, (x, y))| (format!("f{rank}"), 9000.0 * x, 9000.0 * y));
    let devices = all.chain(far).enumerate().map(|(rank, (name, x, y))| {
        let mut one = device(&name, x, y);
        one.name = format!("SW-Salle-{rank}");
        one.address = Some(format!("10.0.{}.{}/24", rank / 250, rank % 250 + 1));
        one
    });
    document(devices.collect(), Vec::new())
}

/// Colle ou double le groupe, et rend le décalage de son premier équipement.
fn shifted(bench: &mut Bench, side: usize, action: Action) -> Point {
    let all = bench.session.document().devices();
    let (old, first) = (all.len(), all[0].position);
    bench
        .session
        .select_only((0..side * side).map(|rank| id(&format!("g{rank}"))));
    bench.act(Action::Copy);
    bench.act(action);
    let all = bench.session.document().devices();
    let (here, new) = all.split_at(old);
    assert_eq!(new.len(), side * side);
    for one in new {
        assert!(
            !here.iter().any(|other| covers(&icon(one), &icon(other))),
            "{side}"
        );
    }
    Point::new(new[0].position.x - first.x, new[0].position.y - first.y)
}

/// Un groupe collé va à la place la plus proche, qu'il compte quatre équipements ou deux mille : il ne part pas au bout du schéma.
#[test]
fn un_groupe_colle_reste_tout_pres_a_toute_taille() {
    for side in [2, 5, 6, 7, 8, 10, 15, 20, 30, 45] {
        for action in [Action::Paste, Action::Duplicate] {
            let mut bench = Bench::new(crowd(side), 0.3);
            let (view, size) = (bench.session.view(), side as f64 * 120.0);
            let by = shifted(&mut bench, side, action);
            // Sa largeur, et de quoi laisser les noms se lire.
            let away = by.x.hypot(by.y);
            assert!(away <= size + 200.0, "{side} {action:?} : {by:?}");
            // L'écran montre 4 000 sur 3 333 : à droite, il y tient encore.
            if side <= 10 {
                assert_eq!(bench.session.view(), view, "{side} {action:?} : {by:?}");
            }
        }
    }
}

/// L'écran et ses alentours sont pleins : le groupe va juste après, pas au bout du schéma.
#[test]
fn un_groupe_colle_dans_un_plan_plein_va_juste_apres() {
    for side in [1, 4, 8, 12] {
        let mut all = crowd(side).devices().to_vec();
        let wall =
            (-12..=12).flat_map(|x| (-12..=12).map(move |y| (80.0 * f64::from(x), 80.0 * f64::from(y))));
        for (rank, (x, y)) in wall.enumerate() {
            let one = device(&format!("w{rank}"), x, y);
            if !all.iter().any(|other| covers(&icon(other), &icon(&one))) {
                all.push(one);
            }
        }
        let mut bench = Bench::new(document(all, Vec::new()), 1.0);
        let by = shifted(&mut bench, side, Action::Paste);
        let away = by.x.hypot(by.y);
        assert!(away <= 960.0 + side as f64 * 60.0 + 240.0, "{side} : {by:?}");
    }
}

/// Une tuile en main, quand l'écran est plein : elle se pose où l'aperçu le disait, et la vue l'y suit. S'il reste une place à l'écran,
/// la vue ne bouge pas.
#[test]
fn une_tuile_posee_hors_de_l_ecran_se_montre() {
    for hole in [false, true] {
        let all =
            (-22..=22).flat_map(|x| (-12..=12).map(move |y| (80.0 * f64::from(x), 80.0 * f64::from(y))));
        let all = all.filter(|(x, y)| !hole || (x - 400.0).abs() > 80.0 || (y + 240.0).abs() > 80.0);
        let devices = all
            .enumerate()
            .map(|(rank, (x, y))| device(&format!("d{rank}"), x, y));
        let mut bench = Bench::new(document(devices.collect(), Vec::new()), 1.0);
        bench.session.resize(1280.0, 800.0);
        let before = bench.session.view();
        bench.tools.arm(catalog::find("nas").unwrap(), &mut bench.session);
        bench.move_to(0.0, 0.0);
        let told = bench.tools.preview().unwrap().1;
        bench.click(0.0, 0.0);
        let new = bench.session.selected().unwrap().clone();
        assert_eq!(new.position, Position { x: told.x, y: told.y });
        let seen = bench.session.view().rect_to_screen(&icon(&new));
        let screen = Rect::from_points(Point::default(), Point::new(1280.0, 800.0));
        assert!(
            screen.contains(seen.min) && screen.contains(seen.max),
            "{hole} {seen:?}"
        );
        assert_eq!(bench.session.view() == before, hole);
    }
}
