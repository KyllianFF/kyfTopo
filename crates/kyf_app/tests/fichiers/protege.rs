//! Un schéma que Windows chiffre, et dont le fichier perd cette protection : rien ne part en clair sans un oui, pour ce fichier-là.

use crate::ailleurs::{KEY, secret};
use crate::faux_disque::FakeDress;
use crate::hasard::Dice;
use crate::monde::{A, B, World, bytes, ms, s, small};
use crate::reprise::restarted;
use kyf_app::file_texts::{self, Button, Clock, Moment};
use kyf_app::files::{State, Trouble, Work};
use kyf_app::model::Document;
use kyf_app::tabs::{Choice, Question};
use std::path::Path;

const SEEDS: u64 = 200;

fn encrypted(yes: bool) -> FakeDress {
    FakeDress {
        encrypted: yes,
        ..FakeDress::default()
    }
}

/// Ni version ni copie de reprise en clair.
fn local_is_safe(world: &World) -> bool {
    let all = world.under("/local");
    all.iter().all(|path| world.disk.dress(path).encrypted)
}

fn asks(world: &World, work: Work, path: &str) -> bool {
    world.tabs.question(world.now) == Some(Question::Unprotected(work, path.into()))
}

/// Son fichier n'est plus chiffré, avec le même contenu, puis une modification.
fn stripped() -> World {
    let mut world = secret("/usb");
    world.pass(s(3));
    world.disk.set_dress(A, encrypted(false));
    world.edit(20.0);
    world.pass(s(5));
    world
}

#[test]
fn un_fichier_qui_perd_sa_protection_se_demande() {
    let mut world = stripped();
    let work = world.shown();
    assert!(asks(&world, work, A));
    assert_eq!(world.read(A).unwrap(), small(1));
    assert_eq!(world.state(), State::Trouble(Trouble::Refused));
    assert!(world.tabs.shown().unwrap().keeping().has_copy() && local_is_safe(&world));
    let asked = file_texts::unprotected(world.tabs.shown().unwrap());
    assert_eq!(asked.title, "Ce fichier n'est pas protégé");
    assert!(asked.buttons.contains(&Button::InClear) && asked.keyboard != Button::InClear);
    // Non : la question ne revient pas d'elle-même, et rien n'est écrit.
    world.tabs.refuse_in_clear();
    world.edit(20.0);
    world.pass(s(90));
    assert_eq!(world.tabs.question(world.now), None);
    assert_eq!(world.read(A).unwrap(), small(1));
    assert!(local_is_safe(&world));
    let clock = Clock {
        now: Moment::default(),
        local: &|_| Moment::default(),
    };
    let banner = file_texts::banner(world.tabs.shown().unwrap(), world.now, clock).unwrap();
    assert!(banner.title.starts_with("Non enregistré") && banner.buttons.contains(&Button::Retry));
    // Ctrl+S la repose.
    let _ = world.tabs.save(work, world.now);
    world.pass(s(1));
    assert!(asks(&world, work, A));
    // Oui, et pour la suite aussi.
    world.tabs.accept_in_clear(world.now);
    world.pass(s(1));
    for _ in 0..3 {
        assert_eq!(world.tabs.question(world.now), None);
        assert_eq!(
            (world.state(), world.read(A).unwrap()),
            (State::Saved, world.document())
        );
        world.edit(20.0);
        world.pass(ms(1200));
        assert!(local_is_safe(&world));
        world.pass(s(4));
    }
    assert!(!world.local("versions").is_empty());
    // Mais pas pour un autre fichier.
    world.tabs.save_as(work, Path::new(KEY), world.now);
    world.pass(s(1));
    assert!(asks(&world, work, KEY));
    assert!(world.disk.content(KEY).is_none());
}

#[test]
fn la_protection_revenue_l_enregistrement_reprend() {
    let mut world = stripped();
    world.tabs.refuse_in_clear();
    world.disk.set_dress(A, encrypted(true));
    world.pass(s(40));
    assert_eq!(
        (world.state(), world.read(A).unwrap()),
        (State::Saved, world.document())
    );
    assert!(world.disk.dress(A).encrypted && world.local("reprise").is_empty());
}

/// Tout est annulé pendant la question : elle n'a plus d'objet.
#[test]
fn annuler_retire_la_question() {
    let mut world = stripped();
    world.undo();
    world.pass(s(40));
    assert_eq!(
        (world.state(), world.tabs.question(world.now)),
        (State::Saved, None)
    );
    assert!(world.local("reprise").is_empty());
}

#[test]
fn garder_la_mienne_se_demande_aussi() {
    let mut world = stripped();
    let work = world.shown();
    world.disk.other_writes(A, &bytes(small(7)));
    world.tabs.refuse_in_clear();
    let _ = world.tabs.save(work, world.now);
    world.pass(s(1));
    assert_eq!(world.tabs.question(world.now), Some(Question::Conflict(work)));
    world.tabs.choose(work, Choice::Mine, world.now);
    world.pass(s(1));
    assert!(asks(&world, work, A));
    world.tabs.refuse_in_clear();
    world.pass(s(1));
    assert_eq!(world.tabs.question(world.now), Some(Question::Conflict(work)));
    assert_eq!(world.read(A).unwrap(), small(7));
    world.tabs.choose(work, Choice::Mine, world.now);
    world.pass(s(1));
    world.tabs.accept_in_clear(world.now);
    world.pass(s(1));
    assert_eq!(
        (world.state(), world.read(A).unwrap()),
        (State::Saved, world.document())
    );
    assert!(local_is_safe(&world));
}

/// Une copie de reprise chiffrée, dont le fichier est en clair : le même, ou un autre contenu.
#[test]
fn une_reprise_chiffree_ne_part_pas_en_clair() {
    for other in [false, true] {
        let world = stripped();
        if other {
            world.disk.other_writes(A, &bytes(small(7)));
        }
        let mine = world.document();
        let mut world = restarted(world);
        let id = world.tabs.leftovers()[0].id;
        let work = world.tabs.take(id, false, world.now).unwrap();
        world.pass(s(5));
        if other {
            assert_eq!(world.tabs.question(world.now), Some(Question::Conflict(work)));
            // La mienne va dans les versions, chiffrée.
            world.tabs.choose(work, Choice::Theirs, world.now);
            world.pass(s(5));
            assert_eq!(world.document(), small(7));
            let kept = world.local("versions");
            assert!(kept.iter().any(|path| world.read_any(path) == Some(mine.clone())));
            world.edit(20.0);
            world.pass(s(5));
        }
        assert!(asks(&world, work, A), "{other}");
        assert!(world.read(A).unwrap() != world.document() && local_is_safe(&world));
        world.tabs.accept_in_clear(world.now);
        world.pass(ms(1200));
        assert!(local_is_safe(&world));
        world.pass(s(2));
        assert_eq!(
            (world.state(), world.read(A).unwrap()),
            (State::Saved, world.document())
        );
        world.edit(20.0);
        world.pass(ms(1200));
        assert!(local_is_safe(&world));
    }
}

/// Au hasard : le fichier perd et reprend sa protection, un autre y écrit, on enregistre ailleurs, on reprend. Un schéma en clair est
/// toujours un contenu venu d'un autre, ou un oui.
#[test]
fn au_hasard_rien_ne_part_en_clair_sans_un_oui() {
    let more = std::env::var("KYFTOPO_GRAINES").ok();
    let seeds = more.and_then(|text| text.parse().ok()).unwrap_or(SEEDS);
    let (mut questions, mut saved) = (0, 0);
    for seed in 1..=seeds {
        let mut dice = Dice(seed * 7_919 + 1);
        let mut world = secret("/usb");
        let mut public: Vec<Document> = vec![small(1)];
        let mut accepted: Vec<String> = Vec::new();
        for step in 0..40 {
            let Some(work) = world.tabs.shown().map(kyf_app::tabs::Tab::work) else {
                break;
            };
            let path = [A, B, KEY][dice.roll(3) as usize];
            let is_there = world.disk.content(path).is_some();
            match dice.roll(12) {
                0..=2 => world.edit(20.0),
                3 => {
                    let _ = world.tabs.session_mut().unwrap().undo();
                }
                4 | 5 if is_there => {
                    public.extend(world.read(path));
                    world.disk.set_dress(path, encrypted(false));
                }
                6 if is_there && path != KEY => world.disk.set_dress(path, encrypted(true)),
                7 if is_there => {
                    let other = small(10 + step);
                    if world.disk.other_writes(path, &bytes(other.clone())) {
                        public.push(other);
                    }
                }
                8 => world.tabs.save_as(work, Path::new(path), world.now),
                9 => {
                    let _ = world.tabs.save(work, world.now);
                }
                10 if dice.roll(4) == 0 => {
                    world = restarted(world);
                    match world.tabs.leftovers().first().map(|left| left.id) {
                        Some(id) => {
                            world.tabs.take(id, false, world.now);
                        }
                        None => break,
                    }
                }
                _ => match world.tabs.question(world.now) {
                    Some(Question::Unprotected(_, path)) => {
                        questions += 1;
                        if dice.roll(2) == 0 {
                            accepted.push(path.to_str().unwrap().replace('\\', "/"));
                            world.tabs.accept_in_clear(world.now);
                        } else {
                            world.tabs.refuse_in_clear();
                        }
                    }
                    Some(Question::Conflict(work)) => {
                        let choices = [Choice::Mine, Choice::Theirs, Choice::Beside];
                        world.tabs.choose(work, choices[dice.roll(3) as usize], world.now);
                    }
                    Some(Question::Replace(..)) => world.tabs.replace(world.now),
                    _ => {}
                },
            }
            let time = [ms(0), ms(30), ms(700), s(3), s(20)][dice.roll(5) as usize];
            world.pass_with(time, |world| {
                for path in world.under("/") {
                    if world.disk.dress(&path).encrypted || accepted.contains(&path) {
                        continue;
                    }
                    let is_public = !path.starts_with("/local")
                        && world.read_any(&path).is_some_and(|found| public.contains(&found));
                    assert!(is_public, "graine {seed}, pas {step} : {path} en clair");
                }
            });
            saved += usize::from(
                world
                    .tabs
                    .shown()
                    .is_some_and(|tab| tab.state(world.now) == State::Saved),
            );
        }
    }
    assert!(
        questions > seeds as usize / 4 && saved > seeds as usize,
        "{questions} {saved}"
    );
}

/// Le oui valait pour l'ancien fichier, pas pour celui que l'on retrouve à sa place.
#[test]
fn un_autre_fichier_retrouve_se_demande_de_nouveau() {
    let mut world = stripped();
    let work = world.shown();
    world.tabs.accept_in_clear(world.now);
    world.pass(s(3));
    assert_eq!(world.state(), State::Saved);
    world.disk.put(B, &world.disk.content(A).unwrap());
    world.disk.other_removes(A);
    world.pass(s(10));
    assert_eq!(world.state(), State::Trouble(Trouble::Missing));
    let before = world.document();
    world.tabs.find(work, B.into());
    world.pass(s(3));
    world.edit(20.0);
    world.pass(s(3));
    assert!(asks(&world, work, B));
    assert_eq!(world.read(B).unwrap(), before);
}
