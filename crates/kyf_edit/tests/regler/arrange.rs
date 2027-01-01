//! Aligner et espacer.

use crate::random::Dice;
use crate::{done, id, idle, refused};
use kyf_edit::{Arrange, Command, Ids, Refusal, plan, side};
use kyf_model::{Device, DeviceSize, Document, Landing, Link, MAX_COORDINATE, Medium, ObjectId, Position};

fn at(x: f64, y: f64) -> Position {
    Position { x, y }
}

/// Des équipements nommés par leur rang : « d0 », « d1 »…
fn document(places: &[(f64, f64)], links: Vec<Link>) -> Document {
    let device = |(rank, (x, y)): (usize, &(f64, f64))| {
        let name = format!("d{rank}");
        Device::new(id(&name), "switch", name, at(*x, *y))
    };
    Document::new("Plan", places.iter().enumerate().map(device).collect(), links).unwrap()
}

fn with(document: &Document, change: impl Fn(usize, &mut Device)) -> Document {
    let mut devices = document.devices().to_vec();
    for (rank, device) in devices.iter_mut().enumerate() {
        change(rank, device);
    }
    Document::new("Plan", devices, document.links().to_vec()).unwrap()
}

fn lock(document: &Document, ranks: &[usize]) -> Document {
    with(document, |rank, device| device.locked = ranks.contains(&rank))
}

fn arrange(ranks: &[usize], how: Arrange) -> Command {
    Command::Arrange {
        objects: ranks.iter().map(|rank| id(&format!("d{rank}"))).collect(),
        how,
    }
}

fn places(document: &Document) -> Vec<(f64, f64)> {
    let devices = document.devices().iter();
    devices
        .map(|device| (device.position.x, device.position.y))
        .collect()
}

#[test]
fn la_ligne_est_celle_de_l_equipement_du_milieu() {
    let plan = document(
        &[(0.0, 50.0), (200.0, 10.0), (400.0, 90.0), (600.0, 300.0)],
        Vec::new(),
    );
    let next = done(&plan, &arrange(&[2, 0, 1], Arrange::Row));
    assert_eq!(
        places(&next),
        [(0.0, 50.0), (200.0, 50.0), (400.0, 50.0), (600.0, 300.0)]
    );
    // De deux, le plus haut.
    let next = done(&plan, &arrange(&[2, 0], Arrange::Row));
    assert_eq!(places(&next)[2], (400.0, 50.0));
    let tall = document(&[(50.0, 0.0), (10.0, 200.0), (90.0, 400.0)], Vec::new());
    let next = done(&tall, &arrange(&[0, 1, 2], Arrange::Column));
    assert_eq!(places(&next), [(50.0, 0.0), (50.0, 200.0), (50.0, 400.0)]);
}

#[test]
fn les_ecarts_sont_egaux_dans_le_sens_le_plus_etendu() {
    let wide = document(
        &[(0.0, 5.0), (700.0, 9.0), (100.0, 40.0), (250.0, 80.0)],
        Vec::new(),
    );
    let next = done(&wide, &arrange(&[0, 1, 2, 3], Arrange::Spread));
    let third = 233.333_333;
    assert_eq!(
        places(&next),
        [(0.0, 5.0), (700.0, 9.0), (third, 40.0), (466.666_667, 80.0)]
    );
    let tall = document(&[(0.0, 0.0), (30.0, 100.0), (60.0, 800.0)], Vec::new());
    let next = done(&tall, &arrange(&[0, 1, 2], Arrange::Spread));
    assert_eq!(places(&next), [(0.0, 0.0), (30.0, 400.0), (60.0, 800.0)]);
}

#[test]
fn un_verrouille_donne_sa_ligne_et_ne_bouge_jamais() {
    let plain = document(&[(0.0, 50.0), (200.0, 10.0), (400.0, 90.0)], Vec::new());
    let all = &[0, 1, 2];
    let next = done(&lock(&plain, &[2]), &arrange(all, Arrange::Row));
    assert!(places(&next).iter().all(|(_, y)| *y == 90.0));
    assert_eq!(
        refused(&lock(&plain, &[1, 2]), &arrange(all, Arrange::Row)),
        Refusal::LockedApart {
            how: Arrange::Row,
            devices: vec!["d1".to_owned(), "d2".to_owned()],
        }
    );
    // Deux verrouillés déjà sur la même ligne s'accordent.
    let level = document(&[(0.0, 50.0), (200.0, 10.0), (400.0, 50.0)], Vec::new());
    done(&lock(&level, &[0, 2]), &arrange(all, Arrange::Row));
    // Au bout, il reste où il est ; au milieu, il gêne.
    let apart = document(&[(0.0, 0.0), (100.0, 0.0), (400.0, 0.0)], Vec::new());
    done(&lock(&apart, &[0, 2]), &arrange(all, Arrange::Spread));
    assert_eq!(
        refused(&lock(&apart, &[1]), &arrange(all, Arrange::Spread)),
        Refusal::LockedBetween {
            devices: vec!["d1".to_owned()],
        }
    );
    // Il est déjà à sa place : rien à faire, donc rien à refuser.
    let even = document(&[(0.0, 0.0), (200.0, 0.0), (400.0, 0.0)], Vec::new());
    idle(&lock(&even, &[1]), &arrange(all, Arrange::Spread));
}

#[test]
fn rien_ne_se_pose_sur_un_autre() {
    let touching = |document: &Document, ranks: &[usize], how| {
        let Refusal::Touching { devices } = refused(document, &arrange(ranks, how)) else {
            panic!("rien ne se touche");
        };
        devices
    };
    // L'un sous l'autre, ou sur un équipement qui n'est pas choisi.
    let stacked = document(
        &[(0.0, 0.0), (10.0, 300.0), (400.0, 0.0), (400.0, 300.0)],
        Vec::new(),
    );
    assert_eq!(touching(&stacked, &[0, 1], Arrange::Row), ["d1", "d0"]);
    assert_eq!(touching(&stacked, &[0, 3], Arrange::Row), ["d3", "d2"]);
    // Trop serrés pour s'espacer.
    let tight = document(&[(0.0, 0.0), (20.0, 0.0), (100.0, 0.0)], Vec::new());
    assert_eq!(touching(&tight, &[0, 1, 2], Arrange::Spread), ["d1", "d0"]);
    // Tous au même endroit, comme un fichier peut le dire.
    let same = document(&[(0.0, 0.0); 3], Vec::new());
    assert_eq!(touching(&same, &[0, 1, 2], Arrange::Spread), ["d0", "d2"]);
    // Bord contre bord, selon les tailles : toucher, c'est déjà trop.
    for size in [DeviceSize::Small, DeviceSize::Normal, DeviceSize::Large] {
        let least = side(size);
        let sized = |gap: f64| {
            let plain = document(&[(0.0, 0.0), (gap, 200.0)], Vec::new());
            with(&plain, |_, device| device.size = size)
        };
        touching(&sized(least), &[0, 1], Arrange::Row);
        done(&sized(least + 0.001), &arrange(&[0, 1], Arrange::Row));
    }
}

#[test]
fn trop_peu_d_equipements_ne_se_rangent_pas() {
    let cable = Link::new(id("c"), id("d0"), id("d1"), Medium::Copper);
    let plan = document(&[(0.0, 0.0), (200.0, 50.0)], vec![cable]);
    for (ranks, how, least) in [
        (&[0][..], Arrange::Row, 2),
        (&[][..], Arrange::Column, 2),
        // Le même deux fois n'en fait pas deux.
        (&[0, 0], Arrange::Row, 2),
        (&[0, 1], Arrange::Spread, 3),
    ] {
        let refusal = refused(&plan, &arrange(ranks, how));
        assert_eq!(refusal, Refusal::TooFew { least });
        assert_eq!(refusal.code(), "EDT-025");
    }
    // Un câble choisi ne compte pas.
    let objects = vec![id("d0"), id("c")];
    let how = Arrange::Row;
    assert_eq!(
        refused(&plan, &Command::Arrange { objects, how }),
        Refusal::TooFew { least: 2 }
    );
}

/// Un câble plié à la main suit si ses deux bouts bougent d'autant, comme à la souris ; sinon ses coudes restent.
#[test]
fn les_coudes_suivent_comme_a_la_souris() {
    let bent = |name: &str, a: &str, b: &str| Link {
        waypoints: vec![at(70.0, 120.0)],
        landing: Some(Landing::Horizontal(120.0)),
        ..Link::new(id(name), id(a), id(b), Medium::Copper)
    };
    let links = vec![
        bent("pareil", "d1", "d2"),
        bent("autre", "d1", "d3"),
        bent("fixe", "d0", "d1"),
    ];
    let plan = document(&[(0.0, 0.0), (200.0, 40.0), (400.0, 40.0), (600.0, 90.0)], links);
    let plan = lock(&plan, &[0]);
    let next = done(&plan, &arrange(&[0, 1, 2, 3], Arrange::Row));
    assert_eq!(next.links()[0].waypoints, [at(70.0, 80.0)]);
    assert_eq!(next.links()[0].landing, Some(Landing::Horizontal(80.0)));
    assert_eq!(next.links()[1..], plan.links()[1..]);
}

/// Des plans au hasard, serrés ou non, avec des verrous et des coudes : jamais deux équipements l'un sur l'autre, jamais un verrouillé
/// déplacé, rien d'autre ne change, et annuler rend tout.
#[test]
fn des_plans_au_hasard_se_rangent_ou_ne_bougent_pas() {
    let mut dice = Dice(0x51);
    let (mut moved, mut still, mut codes) = (0, 0, std::collections::BTreeMap::new());
    for _ in 0..4_000 {
        let count = 2 + dice.roll(9);
        // Sur une grille d'un côté au plus, ou loin, jusqu'au bord du plan.
        let (most, unit) = [(8, 70.0), (20, 70.0), (40, 33.3), (2, MAX_COORDINATE / 2.0)][dice.roll(4)];
        let place = |dice: &mut Dice| {
            let mut one = || (dice.roll(2 * most + 1) as f64 - most as f64) * unit;
            ((one() * 1e6).round() / 1e6, (one() * 1e6).round() / 1e6)
        };
        let places: Vec<_> = (0..count).map(|_| place(&mut dice)).collect();
        let links = (0..dice.roll(6)).map(|rank| {
            let (a, b) = (dice.roll(count), dice.roll(count));
            let ends = [a, b].map(|own| id(&format!("d{own}")));
            let [a, b] = ends;
            let (x, y) = place(&mut dice);
            Link {
                waypoints: vec![at(x, y)],
                ..Link::new(id(&format!("c{rank}")), a, b, Medium::Copper)
            }
        });
        let links = links.collect();
        let locks: Vec<bool> = (0..count).map(|_| dice.roll(8) == 0).collect();
        let sizes: Vec<DeviceSize> = (0..count)
            .map(|_| dice.one(&[DeviceSize::Small, DeviceSize::Normal, DeviceSize::Large]))
            .collect();
        let before = with(&document(&places, links), |rank, device| {
            (device.locked, device.size) = (locks[rank], sizes[rank]);
        });
        let how = dice.one(&[Arrange::Row, Arrange::Column, Arrange::Spread]);
        let chosen: Vec<usize> = (0..count).filter(|_| dice.roll(3) > 0).collect();
        let command = arrange(&chosen, how);
        let made = match plan(&before, &command, &mut Ids::seeded(1)) {
            Ok(made) => made,
            Err(refusal) => {
                *codes.entry(refusal.code()).or_insert(0) += 1;
                continue;
            }
        };
        if made.patch.is_empty() {
            still += 1;
            continue;
        }
        moved += 1;
        let after = done(&before, &command);
        check(&before, &after, &chosen, how);
    }
    assert!(moved > 800 && still > 20, "{moved} {still}");
    assert_eq!(codes.len(), 4, "{codes:?}");
}

fn check(before: &Document, after: &Document, chosen: &[usize], how: Arrange) {
    let (old, new) = (before.devices(), after.devices());
    let mut changed: Vec<&ObjectId> = Vec::new();
    for (rank, (old, new)) in old.iter().zip(new).enumerate() {
        if old == new {
            continue;
        }
        assert!(chosen.contains(&rank) && !old.locked);
        let moved = Device {
            position: new.position,
            ..old.clone()
        };
        assert_eq!(moved, *new);
        assert!(new.position.x.abs() <= MAX_COORDINATE && new.position.y.abs() <= MAX_COORDINATE);
        changed.push(&new.id);
        for other in after.devices().iter().filter(|other| other.id != new.id) {
            let least = f64::midpoint(side(new.size), side(other.size));
            let (x, y) = (
                new.position.x - other.position.x,
                new.position.y - other.position.y,
            );
            assert!(
                x.abs() > least || y.abs() > least,
                "{} sur {}",
                new.name,
                other.name
            );
        }
    }
    for (old, new) in before.links().iter().zip(after.links()) {
        assert!(old == new || changed.contains(&&old.a.device) && changed.contains(&&old.b.device));
    }
    let of = |axis: usize| {
        let all = chosen
            .iter()
            .map(|rank| [new[*rank].position.x, new[*rank].position.y][axis]);
        let mut all: Vec<f64> = all.collect();
        all.sort_by(f64::total_cmp);
        all
    };
    let is_even = |all: Vec<f64>| {
        let steps: Vec<f64> = all.windows(2).map(|two| two[1] - two[0]).collect();
        steps.iter().all(|step| (step - steps[0]).abs() < 3e-6)
    };
    match how {
        Arrange::Row => assert!(of(1).windows(2).all(|two| two[0] == two[1])),
        Arrange::Column => assert!(of(0).windows(2).all(|two| two[0] == two[1])),
        Arrange::Spread => assert!(is_even(of(0)) || is_even(of(1))),
    }
}

/// Tout un grand schéma d'un coup, sans attendre.
#[test]
fn un_grand_schema_se_range_vite() {
    let places: Vec<(f64, f64)> = (0..20_000)
        .map(|rank| (f64::from(rank) * 9.0 - 90_000.0, f64::from(rank % 7) * 200.0))
        .collect();
    let plan_of = document(&places, Vec::new());
    let all: Vec<usize> = (0..places.len()).collect();
    let since = std::time::Instant::now();
    assert_eq!(refused(&plan_of, &arrange(&all, Arrange::Row)).code(), "EDT-026");
    assert!(since.elapsed().as_secs() < 5);
}
