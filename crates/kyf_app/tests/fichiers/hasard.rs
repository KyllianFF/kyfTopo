//! Des suites d'événements au hasard, avec un disque qui tombe en panne. Quoi qu'il arrive : « enregistré » n'est jamais dit à tort, le
//! travail n'est jamais absent du fichier et de sa copie plus de dix secondes sans que ce soit dit, et ce qu'un autre a écrit ne se
//! perd pas.

use crate::faux_disque::Breakdown;
use crate::monde::{A, World, bytes, ms, s, small};
use kyf_app::files::{State, Trouble, open};
use kyf_app::model::Document;
use kyf_app::tabs::{Choice, Question};
use std::collections::HashMap;
use std::time::Duration;

/// Combien de parties. `KYFTOPO_GRAINES` en demande davantage.
const SEEDS: u64 = 200;

pub struct Dice(pub u64);

impl Dice {
    pub fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % sides
    }
}

/// Ce que l'essai sait, et que les onglets ne savent pas.
struct Witness {
    /// Chaque état du schéma, avec son heure.
    states: Vec<(Duration, Document)>,
    /// Le plus récent que le fichier ait eu.
    in_file: usize,
    /// Tous ceux qu'il a eus.
    were_in_file: Vec<Document>,
    /// Vrai si un autre a touché au fichier depuis notre dernier enregistrement.
    is_touched: bool,
    /// Ce que le fichier contenait, la dernière fois qu'on l'a regardé.
    file: Option<Vec<u8>>,
    /// Ce qu'il contenait quand un autre l'a retiré.
    away: Option<Vec<u8>>,
    /// Ce que d'autres y ont écrit.
    others: Vec<Vec<u8>>,
    /// Les documents déjà lus, par leurs octets.
    read: HashMap<Vec<u8>, Document>,
    saved: usize,
    unkept: usize,
}

impl Witness {
    fn note(&mut self, now: Duration, document: &Document) {
        if self.states.last().is_none_or(|(_, last)| last != document) {
            self.states.push((now, document.clone()));
            // Revenu à un état déjà enregistré : ce qu'un autre a pu écrire depuis passe avant, et ce n'est pas une perte.
            if self.were_in_file.contains(document) {
                self.in_file = self.states.len() - 1;
            }
        }
    }

    fn rank(&mut self, bytes: &[u8]) -> Option<usize> {
        let states = &self.states;
        let document = self
            .read
            .entry(bytes.to_vec())
            .or_insert_with(|| open(bytes).unwrap().session.document().clone());
        states.iter().rposition(|(_, one)| one == document)
    }

    fn check(&mut self, world: &World, seed: u64) {
        let content = world.disk.content(A);
        if content != self.file {
            // Ce n'est pas un autre qui vient d'écrire : c'est nous.
            if let Some(before) = self.file.take().filter(|before| self.others.contains(before)) {
                let versions = world.local("versions");
                assert!(
                    versions
                        .iter()
                        .any(|path| world.disk.content(path).unwrap() == before),
                    "graine {seed} : la version d'un autre est perdue"
                );
            }
            self.is_touched = false;
            self.file.clone_from(&content);
        }
        if let Some(rank) = content.as_deref().and_then(|content| self.rank(content)) {
            self.in_file = self.in_file.max(rank);
            let document = &self.states[rank].1;
            if !self.were_in_file.contains(document) {
                self.were_in_file.push(document.clone());
            }
        }
        let tab = world.tabs.shown().unwrap();
        let state = tab.state(world.now);
        if state == State::Saved && !self.is_touched {
            self.saved += 1;
            let known = content.as_ref().and_then(|content| self.read.get(content));
            assert!(
                known == Some(tab.session().document()),
                "graine {seed} : « enregistré » à tort, à {:?}",
                world.now
            );
        }
        let copy = world.local("reprise").pop();
        let copy = copy.and_then(|path| self.rank(&world.disk.content(&path).unwrap()));
        let kept = self.in_file.max(copy.unwrap_or(0));
        let waiting = self.states.get(kept + 1);
        self.unkept += usize::from(state == State::Unkept);
        assert!(
            waiting.is_none_or(|(time, _)| world.now - *time <= s(10)) || state == State::Unkept,
            "graine {seed} : à {:?}, un travail de {:?} n'est nulle part, et l'onglet dit {state:?}",
            world.now,
            waiting.unwrap().0
        );
        // Ce qui se dit d'un brouillon est vrai.
        if tab.keeping().has_copy() && matches!(state, State::Trouble(_)) {
            assert!(
                copy.is_some() || self.in_file + 1 == self.states.len(),
                "graine {seed} : un brouillon annoncé n'existe pas"
            );
        }
    }
}

fn play(seed: u64) -> Witness {
    let mut dice = Dice(seed * 7_919 + 1);
    let mut world = World::new();
    world.disk.put(A, &bytes(small(1)));
    let work = world.open(A);
    let mut witness = Witness {
        states: vec![(world.now, world.document())],
        in_file: 0,
        were_in_file: vec![world.document()],
        is_touched: false,
        file: world.disk.content(A),
        away: None,
        others: Vec::new(),
        read: HashMap::new(),
        saved: 0,
        unkept: 0,
    };
    for turn in 0..60 {
        let is_dragging = world.tabs.shown().unwrap().session().dragged().is_some();
        match dice.roll(20) {
            0..=6 if !is_dragging => {
                world.edit(20.0 * (dice.roll(5) as f64 + 1.0));
            }
            7 if !is_dragging && world.tabs.shown().unwrap().session().can_undo() => world.undo(),
            8 => {
                let _ = world.tabs.save(work, world.now);
            }
            9 => {
                let active = dice.roll(2) == 0;
                world.tabs.activate(active, world.now);
            }
            10 => {
                let mut weather = world.weather.borrow_mut();
                weather.away = dice.roll(3) == 0;
                weather.files = [None, Some(112), Some(5)][dice.roll(3) as usize];
            }
            11 => {
                world.weather.borrow_mut().local = [None, Some(112), Some(5)][dice.roll(3) as usize];
            }
            12 if world.disk.content(A).is_some() => {
                let held = dice.roll(2) == 0;
                world.disk.hold(A, held);
            }
            13 => {
                // Le réseau se coupe au milieu : l'opération s'est peut-être faite quand même.
                let at = world.disk.trace().len() + dice.roll(25) as usize;
                world.disk.break_down(Some(Breakdown {
                    at,
                    code: [64, 32, 1][dice.roll(3) as usize],
                    lasts: false,
                    done_anyway: dice.roll(2) == 0,
                }));
            }
            14 => {
                let content = bytes(small(100 + turn));
                if world.disk.other_writes(A, &content) {
                    witness.others.push(content.clone());
                    witness.file = Some(content);
                    witness.is_touched = true;
                }
            }
            15 => {
                let lasts = [ms(5), ms(300), s(4), s(30)];
                let (files, recovery) = (lasts[dice.roll(4) as usize], lasts[dice.roll(2) as usize]);
                world.slow(files, recovery);
            }
            16 => {
                world.tabs.close(work, world.now);
                world.tabs.stay(world.now);
            }
            17 => world.tabs.retry(work, world.now),
            18 => {
                // Parti, ou revenu tel quel.
                if world.disk.content(A).is_some() {
                    witness.away = world.disk.content(A);
                    world.disk.other_removes(A);
                } else if let Some(content) = witness.away.take() {
                    world.disk.put(A, &content);
                }
                witness.file = world.disk.content(A);
                witness.is_touched = true;
            }
            19 => {
                // Un déplacement commencé, tenu un moment, puis lâché ou abandonné.
                let session = world.tabs.session_mut().unwrap();
                if session.dragged().is_some() {
                    session.end_drag().unwrap();
                } else {
                    let id = session.document().devices()[2].id.clone();
                    if session.start_drag(vec![id]).unwrap() {
                        session.drag_to(kyf_scene::Point::new(40.0, 60.0)).unwrap();
                    }
                }
            }
            _ => {}
        }
        if let Some(Question::Conflict(work)) = world.tabs.question(world.now)
            && dice.roll(3) == 0
        {
            let choices = [Choice::Mine, Choice::Theirs, Choice::Later, Choice::Again];
            world.tabs.choose(work, choices[dice.roll(4) as usize], world.now);
        }
        let time = [ms(1), ms(100), ms(700), s(2), s(5), s(13)][dice.roll(6) as usize];
        let now = world.now;
        witness.note(now, &world.document());
        world.pass_with(time, |world| {
            let shown = world.document();
            if witness.states.last().unwrap().1 != shown {
                // Relu : ce qui précède est au choix de l'utilisateur, ou n'avait pas changé.
                witness.were_in_file.push(shown.clone());
                witness.states = vec![(world.now, shown)];
                witness.in_file = 0;
            }
            witness.check(world, seed);
        });
    }
    // Tout revient : le travail aussi.
    *world.weather.borrow_mut() = crate::monde::Weather::default();
    world.disk.break_down(None);
    world.slow(ms(5), ms(5));
    if let Some(content) = witness.away.take().filter(|_| world.disk.content(A).is_none()) {
        world.disk.put(A, &content);
        witness.file = Some(content);
        witness.is_touched = true;
    }
    world.disk.hold(A, false);
    world.tabs.session_mut().unwrap().cancel_drag();
    world.tabs.activate(true, world.now);
    world.pass(s(140));
    // Changé encore depuis la question : elle revient, une fois.
    for _ in 0..2 {
        if !matches!(world.state(), State::Trouble(Trouble::Changed(_))) {
            break;
        }
        let work = world.shown();
        world.tabs.choose(work, Choice::Mine, world.now);
        world.pass(s(10));
    }
    if world.state() != State::Saved {
        let tab = world.tabs.shown().unwrap().keeping();
        eprintln!(
            "{:?} {:?} {:?}",
            tab.failure(),
            tab.path(),
            &world.sent[world.sent.len().saturating_sub(15)..]
        );
    }
    assert_eq!(world.state(), State::Saved, "graine {seed}");
    assert_eq!(world.read(A).unwrap(), world.document(), "graine {seed}");
    assert_eq!(world.local("reprise").len(), 0, "graine {seed}");
    witness
}

#[test]
fn au_hasard_rien_ne_se_perd_ni_ne_se_dit_a_tort() {
    let more = std::env::var("KYFTOPO_GRAINES");
    let seeds = more.map_or(SEEDS, |more| more.parse().unwrap());
    // Sur quatre fils : chaque partie a son disque.
    let quarter = |first: u64| {
        let mut found = (0, 0);
        for seed in (first..seeds).step_by(4) {
            let witness = play(seed);
            found = (found.0 + witness.saved, found.1 + witness.unkept);
        }
        found
    };
    let found: Vec<(usize, usize)> = std::thread::scope(|scope| {
        let threads = [0, 1, 2, 3].map(|first| scope.spawn(move || quarter(first)));
        threads.map(|thread| thread.join().unwrap()).into()
    });
    let saved: usize = found.iter().map(|(saved, _)| saved).sum();
    let unkept: usize = found.iter().map(|(_, unkept)| unkept).sum();
    // Sinon l'essai ne prouverait rien.
    assert!(saved > 1_000 && unkept > 100, "{saved} et {unkept}");
}
