//! Des suites au hasard sur trois emplacements, dont certains se taisent, avec des « Enregistrer sous » de l'un à l'autre. Un emplacement
//! muet ne retient que ses propres fichiers, et deux onglets n'ont jamais le même.

use crate::hasard::Dice;
use crate::monde::{FOLDER, SHARE, STICK, World, bytes, ms, s, small};
use kyf_app::files::{State, Trouble, Work, open};
use kyf_app::model::Document;
use kyf_app::tabs::{Choice, Question};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::Duration;

const SEEDS: u64 = 120;
const SPOTS: [&str; 3] = [FOLDER, SHARE, STICK];
/// Le temps qu'un emplacement rétabli prend pour finir ce qui l'attendait.
const CALM: Duration = s(8);

struct Witness {
    /// Chaque état de chaque schéma, avec son heure.
    states: HashMap<Work, Vec<(Duration, Document)>>,
    /// Le plus récent de ses états que l'on ait vu sur un disque.
    kept: HashMap<Work, usize>,
    /// Depuis quand chaque emplacement répond. `None` : il se tait.
    since: [Option<Duration>; 3],
    /// Les documents déjà lus, par leurs octets.
    read: HashMap<Vec<u8>, Document>,
    seen: HashMap<String, Vec<u8>>,
    saved: usize,
    moved: usize,
    silent: usize,
}

impl Witness {
    fn spot(path: &Path) -> usize {
        let path = path.to_str().unwrap().replace('\\', "/");
        SPOTS
            .iter()
            .position(|spot| path.starts_with(&format!("{spot}/")))
            .unwrap()
    }

    fn is_calm(&self, spot: usize, now: Duration) -> bool {
        self.since[spot].is_some_and(|since| now >= since + CALM)
    }

    fn check(&mut self, world: &World, seed: u64) {
        let now = world.now;
        for path in world.under("/") {
            if path.contains("/versions/") {
                continue;
            }
            let content = world.disk.content(&path).unwrap();
            if self.seen.get(&path) == Some(&content) {
                continue;
            }
            let document = self
                .read
                .entry(content.clone())
                .or_insert_with(|| open(&content).unwrap().session.document().clone());
            for (work, states) in &self.states {
                if let Some(rank) = states.iter().rposition(|(_, one)| one == document) {
                    let kept = self.kept.entry(*work).or_default();
                    *kept = (*kept).max(rank);
                }
            }
            self.seen.insert(path, content);
        }
        let mut paths = HashSet::new();
        for tab in world.tabs.all() {
            let (work, state) = (tab.work(), tab.state(now));
            let place = tab.keeping().place().unwrap();
            assert!(
                paths.insert(place.path.clone()),
                "graine {seed} : deux onglets sur {:?}",
                place.path
            );
            let states = &self.states[&work];
            let content = world
                .disk
                .content(&place.path.to_str().unwrap().replace('\\', "/"));
            let known = content.and_then(|content| self.read.get(&content));
            let is_there = known == Some(tab.session().document());
            if state == State::Saved {
                self.saved += 1;
                assert!(is_there, "graine {seed} : « enregistré » à tort, à {now:?}");
            }
            let waiting = states.get(self.kept[&work] + 1);
            assert!(
                waiting.is_none_or(|(time, _)| now - *time <= s(10)) || state == State::Unkept,
                "graine {seed} : à {now:?}, un travail n'est nulle part, et l'onglet dit {state:?}"
            );
            let spot = Self::spot(&place.path);
            let edited = states.last().unwrap().0;
            if self.is_calm(spot, now) {
                // « Enregistrer sous » attend peut-être encore un muet ; son fichier, lui, ne l'attend pas.
                assert!(
                    now < edited + CALM || is_there,
                    "graine {seed} : à {now:?}, {:?} répond, et l'onglet dit {state:?}",
                    place.path
                );
            }
            self.silent += usize::from(self.since[spot].is_none());
        }
    }
}

fn play(seed: u64) -> Witness {
    let mut dice = Dice(seed * 6_007 + 3);
    let mut world = World::new();
    let mut witness = Witness {
        states: HashMap::new(),
        kept: HashMap::new(),
        since: [Some(Duration::ZERO); 3],
        read: HashMap::new(),
        seen: HashMap::new(),
        saved: 0,
        moved: 0,
        silent: 0,
    };
    let mut works = Vec::new();
    for (number, spot) in (1..).zip(SPOTS) {
        let path = format!("{spot}/{number}.kyftopo");
        world.disk.put(&path, &bytes(small(number)));
        let work = world.open(&path);
        witness.states.insert(work, vec![(world.now, world.document())]);
        witness.kept.insert(work, 0);
        works.push(work);
    }
    for _ in 0..50 {
        let work = works[dice.roll(3) as usize];
        let mut target = None;
        match dice.roll(12) {
            0..=4 => {
                world.tabs.show(work, world.now);
                world.edit(20.0 * (dice.roll(5) as f64 + 1.0));
                let now = (world.now, world.document());
                witness.states.get_mut(&work).unwrap().push(now);
            }
            5 | 6 => {
                let spot = dice.roll(3) as usize;
                let mute = dice.roll(2) == 0;
                world.mute(&format!("{}/x", SPOTS[spot]), mute);
                if mute {
                    witness.since[spot] = None;
                } else if witness.since[spot].is_none() {
                    witness.since[spot] = Some(world.now);
                }
            }
            7 | 8 => {
                let spot = dice.roll(3) as usize;
                let path = format!("{}/{}.kyftopo", SPOTS[spot], dice.roll(5));
                world.tabs.save_as(work, Path::new(&path), world.now);
                target = Some((spot, path));
            }
            9 => {
                let _ = world.tabs.save(work, world.now);
            }
            10 => {
                world.tabs.close(work, world.now);
                world.tabs.stay(world.now);
            }
            _ => {
                let lasts = [ms(5), ms(50), ms(150)];
                world.slow(lasts[dice.roll(3) as usize], ms(20));
            }
        }
        if let Some((spot, path)) = target.filter(|(spot, _)| witness.is_calm(*spot, world.now)) {
            // Un disque sain : c'est fait tout de suite, quoi que fassent les autres.
            world.pass_with(s(1), |world| witness.check(world, seed));
            let is_taken = world.said().iter().any(|one| {
                matches!(
                    one,
                    kyf_app::tabs::Notice::TakenBy(_) | kyf_app::tabs::Notice::Saved(_)
                )
            });
            let place = world.tabs.get(work).unwrap().keeping().place().unwrap();
            assert!(
                is_taken || place.path == Path::new(&path),
                "graine {seed} : {path} ({spot}) n'a rien reçu, à {:?}",
                world.now
            );
            witness.moved += usize::from(!is_taken);
        }
        let time = [ms(1), ms(300), s(1), s(3), s(6), s(15)][dice.roll(6) as usize];
        world.pass_with(time, |world| witness.check(world, seed));
        world.events.clear();
    }
    for (rank, spot) in SPOTS.into_iter().enumerate() {
        world.mute(&format!("{spot}/x"), false);
        witness.since[rank].get_or_insert(world.now);
    }
    world.pass_with(s(140), |world| witness.check(world, seed));
    for work in works {
        world.tabs.show(work, world.now);
        if let State::Trouble(Trouble::Changed(_)) = world.state() {
            assert_eq!(world.tabs.question(world.now), Some(Question::Conflict(work)));
            world.tabs.choose(work, Choice::Mine, world.now);
            world.pass(s(5));
        }
        assert_eq!(world.state(), State::Saved, "graine {seed}");
    }
    world.pass(s(60));
    assert!(world.local("reprise").is_empty(), "graine {seed}");
    witness
}

#[test]
fn au_hasard_un_emplacement_muet_ne_retient_que_les_siens() {
    let more = std::env::var("KYFTOPO_GRAINES");
    let seeds = more.map_or(SEEDS, |more| more.parse().unwrap());
    let quarter = |first: u64| {
        let mut found = [0; 3];
        for seed in (first..seeds).step_by(4) {
            let one = play(seed);
            found = [found[0] + one.saved, found[1] + one.moved, found[2] + one.silent];
        }
        found
    };
    let found: Vec<[usize; 3]> = std::thread::scope(|scope| {
        let threads = [0, 1, 2, 3].map(|first| scope.spawn(move || quarter(first)));
        threads.map(|thread| thread.join().unwrap()).into()
    });
    // Sinon l'essai ne prouverait rien.
    let total = [0, 1, 2].map(|rank| found.iter().map(|one| one[rank]).sum::<usize>());
    assert!(total[0] > 1_000 && total[1] > 50 && total[2] > 1_000, "{total:?}");
}
