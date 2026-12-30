//! Les règles de `kyf_edit`, vérifiées sur tous les schémas d'exemple avec des actions tirées d'une graine fixe.
//!
//! Ces essais sont ici parce que `kyf_edit` est plus bas que les exemples dans la table des couches.
#![cfg(test)]

use kyf_app::samples::{self, Template};
use kyf_edit::{Command, History, Ids, MAX_STEPS, Refusal, plan, reach};
use kyf_model::{Dangling, Document, MAX_COORDINATE, ObjectId, Patch, Position};
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// Les cinq modèles, le siège, les faisceaux et un réseau de 500 équipements.
fn documents() -> Vec<Document> {
    let templates = Template::ALL.map(|template| samples::template(template).unwrap());
    let others = [
        samples::siege().unwrap(),
        samples::bundles().unwrap(),
        samples::generated(500).unwrap(),
    ];
    templates.into_iter().chain(others).collect()
}

/// Un tirage simple, toujours le même pour une même graine.
struct Dice(u64);

impl Dice {
    /// Un nombre de 0 à `sides`, exclu.
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % sides.max(1) as u64) as usize
    }

    /// Une sélection : d'un objet à tous, équipements et câbles mêlés, dans le désordre.
    fn objects(&mut self, document: &Document) -> Vec<ObjectId> {
        let devices = document.devices().iter().map(|device| &device.id);
        let all: Vec<&ObjectId> = devices
            .chain(document.links().iter().map(|link| &link.id))
            .collect();
        if all.is_empty() {
            return Vec::new();
        }
        let count = match self.roll(10) {
            0 => all.len(),
            1..4 => self.roll(all.len()) + 1,
            _ => self.roll(3) + 1,
        };
        (0..count).map(|_| all[self.roll(all.len())].clone()).collect()
    }

    /// À la grille, au hasard, ou bien plus loin que le bord du plan.
    fn shift(&mut self) -> Position {
        let mut one = |most: usize, unit: f64| (self.roll(2 * most + 1) as f64 - most as f64) * unit;
        match one(3, 1.0) as i32 {
            -3..=0 => Position {
                x: one(20, 20.0),
                y: one(20, 20.0),
            },
            1 | 2 => Position {
                x: one(1_000_000, 0.000_7),
                y: one(1_000_000, 0.000_7),
            },
            _ => Position {
                x: one(4, MAX_COORDINATE),
                y: one(4, MAX_COORDINATE),
            },
        }
    }

    fn command(&mut self, document: &Document) -> Command {
        let objects = self.objects(document);
        if self.roll(3) == 0 {
            Command::Delete { objects }
        } else {
            Command::Move {
                objects,
                by: self.shift(),
            }
        }
    }
}

fn dangling(document: &Document) -> HashSet<Dangling> {
    document.dangling().into_iter().collect()
}

/// Invariants 1, 2 et 6 : une différence puis son contraire rendent le même document, et elle ne vaut que pour lui.
#[test]
fn toute_commande_se_defait_exactement() {
    let mut dice = Dice(0x5eed);
    let mut deletions = 0;
    for start in documents() {
        for _ in 0..200 {
            let command = dice.command(&start);
            let transaction = plan(&start, &command, &mut Ids::seeded(1)).unwrap();
            let patch = transaction.patch;
            let next = start.apply(&patch).unwrap();
            assert_eq!(next.apply(&patch.reversed()).unwrap(), start, "{command:?}");
            assert_eq!(patch.reversed().reversed(), patch);
            assert_eq!(patch.is_empty(), next == start);
            if !patch.is_empty() {
                let code = |document: &Document, patch: &Patch| document.apply(patch).unwrap_err().code();
                assert_eq!(code(&next, &patch), "MDL-008");
                // Rendre un objet qui est encore là : son identifiant serait en double.
                assert!(["MDL-001", "MDL-008"].contains(&code(&start, &patch.reversed())));
            }
            // Le compte rendu dit exactement ce qui manque.
            let report = transaction.report;
            assert_eq!(start.devices().len() - next.devices().len(), report.devices.len());
            assert_eq!(start.links().len() - next.links().len(), report.links.len());
            assert_eq!(
                start.aggregates().len() - next.aggregates().len(),
                report.aggregates.len()
            );
            deletions += usize::from(!report.devices.is_empty());
        }
    }
    assert!(deletions > 100, "{deletions}");
}

/// Un groupe garde ses écarts, au millionième, et s'arrête d'un bloc au bord.
#[test]
fn un_groupe_deplace_garde_ses_ecarts() {
    let mut dice = Dice(0xb10c);
    for start in documents() {
        for _ in 0..200 {
            let (objects, by) = (dice.objects(&start), dice.shift());
            let real = reach(&start, &objects, by).unwrap();
            let command = Command::Move {
                objects: objects.clone(),
                by,
            };
            let next = start
                .apply(&plan(&start, &command, &mut Ids::seeded(1)).unwrap().patch)
                .unwrap();
            for (before, after) in start.devices().iter().zip(next.devices()) {
                let (x, y) = if objects.contains(&before.id) {
                    (real.x, real.y)
                } else {
                    (0.0, 0.0)
                };
                let away = |from: f64, to: f64, by: f64| (to - from - by).abs();
                assert!(away(before.position.x, after.position.x, x) < 1e-6, "{by:?}");
                assert!(away(before.position.y, after.position.y, y) < 1e-6, "{by:?}");
            }
        }
    }
}

/// Invariants 3, 4 et 5 : 300 actions, des retours en arrière et des refus, comparés à la liste des documents attendus.
#[test]
fn trois_cents_actions_s_annulent_et_se_retablissent() {
    let mut dice = Dice(0xacc0);
    for start in documents() {
        let mut ids = Ids::seeded(1);
        let mut history = History::default();
        // Ce que l'historique doit rendre : chaque document, et la sélection de part et d'autre de chaque pas.
        let mut states = vec![start.clone()];
        let mut sides: Vec<[Vec<ObjectId>; 2]> = Vec::new();
        let mut now = 0;
        for _ in 0..300 {
            let document = states[now].clone();
            match dice.roll(10) {
                0 | 1 => {
                    let restored = history.undo(&document).unwrap();
                    assert_eq!(restored.is_some(), now > 0);
                    if let Some(restored) = restored {
                        now -= 1;
                        assert_eq!(restored.document, states[now]);
                        assert_eq!(restored.selection, sides[now][0]);
                    }
                }
                2 => {
                    let restored = history.redo(&document).unwrap();
                    assert_eq!(restored.is_some(), now + 1 < states.len());
                    if let Some(restored) = restored {
                        now += 1;
                        assert_eq!(restored.document, states[now]);
                        assert_eq!(restored.selection, sides[now - 1][1]);
                    }
                }
                3 => {
                    let lost = ObjectId::new("absent");
                    let objects = vec![lost.clone()];
                    let refusal = plan(&document, &Command::Delete { objects }, &mut ids).unwrap_err();
                    assert_eq!(refusal, Refusal::UnknownObject(lost));
                }
                _ => {
                    let command = dice.command(&document);
                    let patch = plan(&document, &command, &mut ids).unwrap().patch;
                    let next = document.apply(&patch).unwrap();
                    assert!(dangling(&next).is_subset(&dangling(&document)), "{command:?}");
                    let changed = !patch.is_empty();
                    let (Command::Move { objects, .. } | Command::Delete { objects }) = command;
                    history.push(patch, objects.clone(), Vec::new());
                    if changed {
                        states.truncate(now + 1);
                        sides.truncate(now);
                        states.push(next);
                        sides.push([objects, Vec::new()]);
                        now += 1;
                    }
                }
            }
            assert_eq!(history.can_undo(), now > 0);
            assert_eq!(history.can_redo(), now + 1 < states.len());
        }
        let last = states[now].clone();
        let mut document = last.clone();
        for before in states[..now].iter().rev() {
            document = history.undo(&document).unwrap().unwrap().document;
            assert_eq!(document, *before);
        }
        assert_eq!(document, start);
        for _ in 0..now {
            document = history.redo(&document).unwrap().unwrap().document;
        }
        assert_eq!(document, last);
    }
}

/// Le temps d'une commande, à 2 000 équipements : prévoir, appliquer, garder, annuler. Il est écrit, et borné très largement.
#[test]
fn une_commande_a_deux_mille_equipements_est_rapide() {
    let start = samples::generated(2000).unwrap();
    let all: Vec<ObjectId> = start.devices().iter().map(|device| device.id.clone()).collect();
    for (name, objects) in [("un équipement", &all[..1]), ("tous", &all[..])] {
        let objects = objects.to_vec();
        let by = Position { x: 20.0, y: 0.0 };
        for command in [
            Command::Move {
                objects: objects.clone(),
                by,
            },
            Command::Delete { objects },
        ] {
            let kind = if matches!(command, Command::Move { .. }) {
                "déplacer"
            } else {
                "supprimer"
            };
            let mut history = History::default();
            let mut times: Vec<[Duration; 4]> = Vec::new();
            for _ in 0..15 {
                let clock = Instant::now();
                let patch = plan(&start, &command, &mut Ids::seeded(1)).unwrap().patch;
                let planned = clock.elapsed();
                let next = start.apply(&patch).unwrap();
                let applied = clock.elapsed();
                history.push(patch, Vec::new(), Vec::new());
                let kept = clock.elapsed();
                assert_eq!(
                    history
                        .undo(&next)
                        .unwrap()
                        .map(|restored| restored.document)
                        .as_ref(),
                    Some(&start)
                );
                times.push([planned, applied - planned, kept - applied, clock.elapsed() - kept]);
            }
            let median = |part: usize| {
                let mut part: Vec<Duration> = times.iter().map(|times| times[part]).collect();
                part.sort();
                part[part.len() / 2]
            };
            let [planned, applied, kept, undone] = [0, 1, 2, 3].map(median);
            let weight = history.weight();
            println!(
                "{kind} {name} : prévoir {planned:.1?}, appliquer {applied:.1?}, garder {kept:.1?}, annuler {undone:.1?}, {weight} octets"
            );
            assert!(planned + applied + kept + undone < Duration::from_secs(1));
        }
    }
    assert_eq!(MAX_STEPS, 200);
}
