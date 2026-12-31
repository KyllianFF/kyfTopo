//! Tous les gestes au hasard, sur plusieurs onglets et quatre noms de fichiers : ouvrir, fermer, rouvrir, enregistrer sous, chercher,
//! choisir, quitter, reprendre ; avec un disque qui tombe en panne, des plans en retard, et un autre programme qui écrit, retire et
//! abîme les fichiers.

use crate::faux_disque::Breakdown;
use crate::hasard::Dice;
use crate::monde::{A, B, Weather, World, bytes, ms, s, small};
use crate::reprise::restarted;
use kyf_app::files::{State, Trouble, Work};
use kyf_app::model::Document;
use kyf_app::tabs::{Choice, KeptWork, Question, Tab};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

const C: &str = "/schemas/c.kyftopo";
/// Le premier, par un autre chemin.
const LINK: &str = "/lien/a.kyftopo";
const DAMAGED: &[u8] = b"abime";
/// Combien de parties. `KYFTOPO_GRAINES` en demande davantage.
const SEEDS: u64 = 160;

struct Witness {
    seed: u64,
    /// Depuis quand chaque onglet montre ce qu'il montre.
    seen: HashMap<Work, (Document, Duration)>,
    /// Où en était le disque quand un autre a touché à ce fichier.
    touched: HashMap<&'static str, usize>,
    /// Ce que d'autres ont écrit.
    others: Vec<Document>,
    /// Ce que d'autres ont détruit : ce n'est plus à nous de le garder.
    destroyed: Vec<Document>,
    /// Les schémas fermés avec une modification, tant qu'aucun fichier ne les a eus.
    closed: HashMap<Work, Document>,
    /// Depuis quand un fichier abîmé se voit, sans copie de ce que montre son onglet.
    bare: Option<(Work, Duration)>,
    /// Depuis quand deux onglets ont le même fichier.
    twins: Option<Duration>,
    saved: usize,
    /// Combien de fois « Fermer sans garder » a été choisi avant de rester.
    given_up: usize,
    trace: Vec<String>,
}

impl Witness {
    fn fail(&self, world: &World, what: &str) -> ! {
        let state = |tab: &Tab| {
            let path = tab.keeping().path().map(Path::to_owned);
            format!("{:?} {path:?} {:?}", tab.work(), tab.state(world.now))
        };
        let tabs: Vec<String> = world.tabs.all().iter().map(state).collect();
        let disk = world.disk.trace();
        panic!(
            "graine {} : {what}, à {:?}\n{tabs:#?}\n{:#?}\n{:?}\n{:?}",
            self.seed,
            world.now,
            &self.trace[self.trace.len().saturating_sub(16)..],
            &world.sent[world.sent.len().saturating_sub(16)..],
            &disk[disk.len().saturating_sub(16)..]
        )
    }

    /// Un autre touche à ce fichier.
    fn touch(&mut self, world: &World, path: &'static str) {
        self.touched.insert(path, world.disk.operations());
        if let Some(before) = world.read_any(path) {
            self.destroyed.push(before);
        }
    }

    /// Vrai si cet onglet n'a pas relu son fichier depuis qu'un autre y a touché.
    fn is_unseen(&self, world: &World, work: Work, path: &str) -> bool {
        let Some(since) = self.touched.get(path) else {
            return false;
        };
        let trace = world.disk.trace();
        let is_read = |(act, at): &(&str, PathBuf)| *act == "read" && at == Path::new(path);
        let mut looked = world.looked.iter().rev();
        !looked.any(|(one, range)| {
            one.work() == work
                && !world.left.contains(one)
                && range.start >= *since
                && trace[range.clone()].iter().any(is_read)
        })
    }

    fn check(&mut self, world: &World) {
        let now = world.now;
        let mut paths = Vec::new();
        let mut twins = false;
        for tab in world.tabs.all() {
            let shown = tab.session().document().clone();
            let entry = self
                .seen
                .entry(tab.work())
                .or_insert_with(|| (shown.clone(), now));
            if entry.0 != shown {
                *entry = (shown.clone(), now);
            }
            let since = entry.1;
            let state = tab.state(now);
            if let Some(path) = tab.keeping().path().and_then(Path::to_str) {
                let path = path.replace('\\', "/").to_lowercase();
                if state == State::Saved && world.is_quiet() && !self.is_unseen(world, tab.work(), &path) {
                    self.saved += 1;
                    if world.read_any(&path).as_ref() != Some(&shown) {
                        self.fail(world, "« enregistré » à tort");
                    }
                }
                // Celui d'un travail repris, pas encore retrouvé, n'est encore à personne.
                if tab.keeping().place().is_some() {
                    twins |= paths.contains(&path);
                    paths.push(path);
                }
            }
            let is_old = now - since > s(14) && tab.session().dragged().is_none() && tab.session().can_undo();
            let is_excused = state == State::Unkept || self.destroyed.contains(&shown);
            if is_old && !is_excused && !world.is_kept(&shown) {
                self.fail(world, "un travail n'est nulle part");
            }
        }
        let bare = world.tabs.shown().filter(|tab| {
            let path = tab.keeping().path().and_then(Path::to_str);
            let is_damaged = path.is_some_and(|path| world.disk.content(path).as_deref() == Some(DAMAGED));
            let is_told = matches!(tab.state(now), State::Trouble(Trouble::Changed(_)));
            is_damaged && is_told && !world.is_kept(tab.session().document())
        });
        self.bare = bare.map(|tab| {
            let before = self.bare.filter(|(work, _)| *work == tab.work());
            before.unwrap_or((tab.work(), now))
        });
        if self.bare.is_some_and(|(_, since)| now - since > s(32)) {
            self.fail(world, "la dernière bonne version n'est nulle part");
        }
        let files = [A, B, C].map(|name| world.read_any(name));
        self.closed.retain(|work, closed| {
            world.tabs.get(*work).is_none() && !files.iter().flatten().any(|file| file == closed)
        });
        // Le temps d'une réponse, un onglet rouvert et un autre peuvent avoir le même fichier. Un disque lent en a plusieurs à rendre.
        self.twins = twins.then(|| self.twins.unwrap_or(now));
        if self
            .twins
            .is_some_and(|since| now - since > s(20) && world.is_quiet())
        {
            self.fail(world, "deux onglets sur un fichier");
        }
    }

    fn act(&mut self, dice: &mut Dice, world: &mut World) {
        let names = [A, B, C, LINK];
        let mut name = |among: u64| names[dice.roll(among) as usize];
        let (any, plain) = (name(4), name(3));
        let what = dice.roll(37);
        self.trace.push(format!("{:?} {what} {any} {plain}", world.now));
        let shown = world.tabs.shown().map(Tab::work);
        let is_dragging = world
            .tabs
            .session_mut()
            .is_some_and(|session| session.dragged().is_some());
        match (what, shown) {
            (0..=2, _) => world.tabs.open([PathBuf::from(any)]),
            (3, _) => {
                let document = small(20 + dice.roll(9) as u32);
                world.tabs.add_from(document, world.now);
            }
            (4..=9, Some(_)) if !is_dragging && !matches!(world.state(), State::ReadOnly(_)) => {
                world.edit(20.0 * (dice.roll(9) as f64 + 1.0));
            }
            (10, Some(_)) => drop(world.tabs.session_mut().unwrap().undo()),
            (11, Some(_)) => while world.tabs.session_mut().unwrap().undo().unwrap() {},
            (12, Some(work)) => drop(world.tabs.save(work, world.now)),
            (13..=14, Some(work)) => {
                if dice.roll(3) == 0 {
                    // Le réseau se coupe au milieu : l'opération s'est peut-être faite quand même.
                    world.disk.break_down(Some(Breakdown {
                        at: world.disk.operations() + dice.roll(30) as usize,
                        code: [64, 53, 1][dice.roll(3) as usize],
                        lasts: false,
                        done_anyway: dice.roll(2) == 0,
                    }));
                }
                world.tabs.save_as(work, Path::new(plain), world.now);
            }
            (15..=16, Some(work)) => {
                let tab = world.tabs.shown().unwrap();
                if tab.session().can_undo() && !is_dragging {
                    self.closed.insert(work, tab.session().document().clone());
                }
                world.tabs.close(work, world.now);
            }
            (17, _) => world.tabs.reopen(world.now),
            // Depuis l'accueil, dans n'importe quel ordre : un travail ancien va à côté.
            (18, _) => {
                let kept: Vec<_> = world.tabs.unsaved().iter().map(|one| one.kept).collect();
                if let Some(kept) = kept.get(dice.roll(3) as usize) {
                    world.tabs.reopen_kept(*kept, world.now);
                }
            }
            (19, Some(_)) => {
                let all = world.tabs.all();
                let work = all[dice.roll(all.len() as u64) as usize].work();
                world.tabs.show(work, world.now);
            }
            (20..=21, _) => {
                self.touch(world, plain);
                let document = small(100 + self.others.len() as u32);
                world.disk.put(plain, &bytes(document.clone()));
                self.others.push(document);
            }
            (22, _) if world.disk.content(plain).is_some() => {
                self.touch(world, plain);
                world.disk.other_removes(plain);
            }
            (23, _) if world.disk.content(plain).is_some() => {
                self.touch(world, plain);
                world.disk.put(plain, DAMAGED);
            }
            (24, _) => {
                let mut weather = world.weather.borrow_mut();
                weather.away = dice.roll(3) == 0;
                weather.files = [None, Some(112), Some(5), Some(64)][dice.roll(4) as usize];
                weather.local = [None, None, Some(112)][dice.roll(3) as usize];
            }
            (25, _) if world.disk.content(plain).is_some() => world.disk.hold(plain, dice.roll(2) == 0),
            (26, _) => {
                let lasts = [ms(20), ms(300), s(2), s(6)][dice.roll(4) as usize];
                world.slow(lasts, ms(20));
            }
            (27, _) => {
                world.plans = [Some(Duration::ZERO), Some(ms(300)), Some(s(3)), None][dice.roll(4) as usize];
            }
            (28, Some(_)) if !is_dragging && !matches!(world.state(), State::ReadOnly(_)) => {
                let session = world.tabs.session_mut().unwrap();
                let id = session.document().devices()[2].id.clone();
                if session.start_drag(vec![id]).unwrap() {
                    session.drag_to(kyf_scene::Point::new(40.0, 60.0)).unwrap();
                }
            }
            (29, Some(work)) => world.tabs.find(work, plain.into()),
            (30, _) => {
                world.tabs.activate(false, world.now);
                world.tabs.activate(true, world.now);
            }
            (31, _) => {
                world.tabs.quit(world.now);
                let time = [ms(1), s(1), s(3)][dice.roll(3) as usize];
                world.pass_with(time, |world| self.check(world));
                if world.tabs.is_ready_to_quit(world.now) && !world.tabs.all().is_empty() {
                    self.quit(dice, world);
                } else {
                    // « Fermer sans garder » pour les uns, puis « Rester » : rien n'est parti.
                    let all = |world: &World| -> Vec<_> {
                        let tabs = world.tabs.all().iter();
                        tabs.map(|tab| (tab.work(), tab.session().version())).collect()
                    };
                    let before = all(world);
                    while let Some(Question::Leave(work)) = world.tabs.question(world.now) {
                        world.tabs.close_anyway(work, world.now);
                        self.given_up += 1;
                        if dice.roll(3) == 0 {
                            break;
                        }
                    }
                    if all(world) != before {
                        self.fail(world, "un travail est jeté avant la fin de la fermeture");
                    }
                    world.tabs.stay(world.now);
                }
            }
            // Les suites qui ont déjà trompé : elles viennent trop rarement seules.
            (32, Some(work)) if !is_dragging => self.renounce(world, work),
            (33, Some(work)) => {
                // « Enregistrer sous » sur le fichier d'un autre onglet, qui vient de disparaître.
                let mut paths = world.tabs.all().iter().filter(|tab| tab.work() != work);
                let path = paths.find_map(|tab| Some(tab.keeping().path()?.to_owned()));
                let key = [A, B, C]
                    .into_iter()
                    .find(|key| path.as_deref() == Some(Path::new(key)));
                if let Some(key) = key.filter(|key| world.disk.content(key).is_some()) {
                    self.touch(world, key);
                    world.disk.other_removes(key);
                    world.tabs.save_as(work, Path::new(key), world.now);
                }
            }
            (34, Some(work)) => {
                // « Enregistrer sous », puis fermer et rouvrir sans attendre.
                let tab = world.tabs.shown().unwrap();
                if tab.session().can_undo() && !is_dragging {
                    self.closed.insert(work, tab.session().document().clone());
                }
                world.slow([ms(20), ms(300), s(6)][dice.roll(3) as usize], ms(20));
                world.tabs.save_as(work, Path::new(plain), world.now);
                world.pass_with(ms(dice.roll(2) * 30), |world| self.check(world));
                world.tabs.close(work, world.now);
                world.pass_with(ms(dice.roll(2) * 400), |world| self.check(world));
                match dice.roll(3) {
                    0 => world.tabs.reopen(world.now),
                    1 => world.tabs.open([PathBuf::from(plain)]),
                    _ => {}
                }
            }
            _ if is_dragging => drop(world.tabs.session_mut().unwrap().end_drag()),
            _ => {}
        }
        match world.tabs.question(world.now) {
            Some(Question::Conflict(work)) if dice.roll(3) == 0 => {
                let choices = [Choice::Beside, Choice::Mine, Choice::Theirs, Choice::Later];
                let choice = choices[dice.roll(4) as usize];
                self.trace.push(format!("{:?} {choice:?}", world.now));
                if choice == Choice::Mine && dice.roll(2) == 0 {
                    // Le choix échoue, et l'utilisateur renonce à tout.
                    world.weather.borrow_mut().files = Some(112);
                    world.tabs.choose(work, choice, world.now);
                    world.pass_with(ms(100), |world| self.check(world));
                    if world.tabs.shown().is_some_and(|tab| tab.work() == work) {
                        while world.tabs.session_mut().unwrap().undo().unwrap() {}
                    }
                    return;
                }
                world.tabs.choose(work, choice, world.now);
            }
            Some(Question::Replace(..)) if dice.roll(3) == 0 => match dice.roll(2) {
                0 => world.tabs.replace(world.now),
                _ => world.tabs.keep_other(),
            },
            Some(Question::Leave(_)) => world.tabs.stay(world.now),
            _ => {}
        }
    }

    /// Un autre change le fichier, « Garder la mienne » échoue, et l'utilisateur renonce à tout.
    fn renounce(&mut self, world: &mut World, work: Work) {
        let tab = world.tabs.shown().unwrap();
        let path = tab.keeping().path().map(Path::to_owned);
        let key = [A, B, C]
            .into_iter()
            .find(|key| path.as_deref() == Some(Path::new(key)));
        let Some(key) = key.filter(|_| tab.state(world.now) == State::Saved) else {
            return;
        };
        self.touch(world, key);
        let document = small(100 + self.others.len() as u32);
        world.disk.put(key, &bytes(document.clone()));
        self.others.push(document);
        world.edit(20.0);
        world.pass_with(s(3), |world| self.check(world));
        if !matches!(world.tabs.question(world.now), Some(Question::Conflict(one)) if one == work) {
            return;
        }
        world.weather.borrow_mut().files = Some(112);
        world.tabs.choose(work, Choice::Mine, world.now);
        world.pass_with(ms(100), |world| self.check(world));
        if world.tabs.shown().is_some_and(|tab| tab.work() == work) {
            world.tabs.session_mut().unwrap().undo().unwrap();
        }
        world.weather.borrow_mut().files = None;
    }

    /// kyfTopo s'arrête, tout prêt qu'il est, et repart : ce qui n'est pas dans un fichier revient.
    fn quit(&mut self, dice: &mut Dice, world: &mut World) {
        self.trace.push(format!("{:?} quitté", world.now));
        for tab in world.tabs.all() {
            let shown = tab.session().document();
            if tab.session().can_undo() && !self.destroyed.contains(shown) && !world.is_kept(shown) {
                self.fail(world, "quitter perd un travail");
            }
        }
        for closed in self.closed.values() {
            if !self.destroyed.contains(closed) && !world.is_kept(closed) {
                self.fail(world, "quitter perd un schéma fermé");
            }
        }
        self.closed.clear();
        let next = World::on(world.disk.clone());
        let before = std::mem::replace(world, next);
        world.now = before.now;
        world.plans = before.plans;
        drop(before);
        *world = restarted(std::mem::replace(world, World::on(world.disk.clone())));
        self.seen.clear();
        let ids: Vec<_> = world.tabs.leftovers().iter().map(|left| left.id).collect();
        for id in ids {
            match dice.roll(3) {
                0 => drop(world.tabs.take(id, dice.roll(3) == 0, world.now)),
                1 => world.tabs.set_aside(id),
                _ if dice.roll(2) == 0 => {
                    let kept = world
                        .tabs
                        .unsaved()
                        .iter()
                        .map(|one| one.kept)
                        .find(|kept| *kept == KeptWork::Left(id));
                    if let Some(kept) = kept {
                        world.tabs.reopen_kept(kept, world.now);
                    }
                }
                _ => {}
            }
        }
    }
}

fn play(seed: u64) -> [usize; 2] {
    let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    for _ in 0..5 {
        dice.roll(2);
    }
    let mut world = World::new();
    world.disk.link("/lien", "/schemas");
    world.disk.put(A, &bytes(small(1)));
    world.disk.put(B, &bytes(small(2)));
    let mut witness = Witness {
        seed,
        seen: HashMap::new(),
        touched: HashMap::new(),
        others: Vec::new(),
        destroyed: Vec::new(),
        closed: HashMap::new(),
        bare: None,
        twins: None,
        saved: 0,
        given_up: 0,
        trace: Vec::new(),
    };
    for _ in 0..45 {
        witness.act(&mut dice, &mut world);
        let time = [0, 30, 700, 2_500, 9_000, 16_000][dice.roll(6) as usize];
        world.pass_with(ms(time), |world| witness.check(world));
    }
    // Tout se calme.
    witness.trace.push(format!("{:?} calme", world.now));
    *world.weather.borrow_mut() = Weather::default();
    world.disk.break_down(None);
    for name in [A, B, C] {
        if world.disk.content(name).is_some() {
            world.disk.hold(name, false);
        }
    }
    world.slow(ms(20), ms(20));
    world.plans = Some(Duration::ZERO);
    world.tabs.stay(world.now);
    if let Some(session) = world.tabs.session_mut() {
        session.cancel_drag();
    }
    world.pass_with(s(150), |world| witness.check(world));
    let count = world.sent.len();
    world.pass(s(1));
    if world.sent.len() > count + 2 {
        witness.fail(&world, "les demandes ne s'arrêtent pas");
    }
    if world.tabs.is_opening() > 0 {
        witness.fail(&world, "une ouverture sans réponse");
    }
    let versions = world.local("versions");
    for other in &witness.others {
        let is_theirs = [A, B, C]
            .iter()
            .any(|name| world.read_any(name).as_ref() == Some(other));
        let is_ours = versions
            .iter()
            .any(|path| world.read_any(path).as_ref() == Some(other));
        if !is_theirs && !is_ours && !witness.destroyed.contains(other) {
            witness.fail(&world, "ce qu'un autre a écrit est perdu");
        }
    }
    for closed in witness.closed.values() {
        if !world.is_kept(closed) && !witness.destroyed.contains(closed) {
            witness.fail(&world, "un schéma fermé est perdu");
        }
    }
    for tab in world.tabs.all() {
        let state = tab.state(world.now);
        let is_calm = matches!(
            state,
            State::Saved
                | State::NoFile
                | State::ReadOnly(_)
                | State::Trouble(Trouble::Changed(_) | Trouble::Missing)
        );
        if !is_calm {
            witness.fail(&world, "un onglet n'a pas fini");
        }
    }
    [witness.saved, witness.given_up]
}

#[test]
fn au_hasard_aucun_geste_ne_perd_ni_ne_trompe() {
    let more = std::env::var("KYFTOPO_GRAINES");
    let seeds = more.map_or(SEEDS, |more| more.parse().unwrap());
    if let Ok(one) = std::env::var("KYFTOPO_GRAINE") {
        play(one.parse().unwrap());
        return;
    }
    let add = |[a, b]: [usize; 2], [c, d]: [usize; 2]| [a + c, b + d];
    let eighth = |first: u64| {
        let runs = (first..seeds).step_by(8).map(|seed| play(seed + 1));
        runs.fold([0, 0], add)
    };
    let [saved, given_up] = std::thread::scope(|scope| {
        let threads = [0, 1, 2, 3, 4, 5, 6, 7].map(|first| scope.spawn(move || eighth(first)));
        threads
            .map(|thread| thread.join().unwrap())
            .into_iter()
            .fold([0, 0], add)
    });
    // Sinon l'essai ne prouverait rien.
    assert!(saved > 1_000 && given_up > 0, "{saved} et {given_up}");
}
