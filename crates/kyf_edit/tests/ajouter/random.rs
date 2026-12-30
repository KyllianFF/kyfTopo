//! Des suites de commandes au hasard, à graine fixe : les invariants 1 à 6 du plan, et le critère 11.

use crate::{add, at, copy, empty, id, ids, line, named};
use kyf_edit::{Clip, Command, History, Ids, plan};
use kyf_model::{Aggregate, Dangling, Document, End, Link, Medium, ObjectId, Patch, Position};
use std::collections::HashSet;
use std::sync::Arc;

/// Un tirage simple, toujours le même pour une même graine.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % sides.max(1) as u64) as usize
    }

    /// Souvent près du centre, parfois hors du plan, rarement sur la grille.
    fn place(&mut self) -> Position {
        let size = [500.0, 5_000.0, 300_000.0][self.roll(3)];
        let mut one = || (self.roll(100_001) as f64 / 50_000.0 - 1.0) * size;
        at(one(), one())
    }

    /// Des équipements et des câbles, dans le désordre.
    fn objects(&mut self, document: &Document) -> Vec<ObjectId> {
        let devices = document.devices().iter().map(|device| &device.id);
        let all: Vec<&ObjectId> = devices
            .chain(document.links().iter().map(|link| &link.id))
            .collect();
        let count = if all.is_empty() { 0 } else { self.roll(9) };
        (0..count).map(|_| all[self.roll(all.len())].clone()).collect()
    }

    fn command(&mut self, document: &Document, clips: &[Arc<Clip>]) -> Command {
        match self.roll(9) {
            0 | 1 => {
                let kinds = kyf_catalog::all();
                let place = self.place();
                add(kinds[self.roll(kinds.len())].key, place.x, place.y)
            }
            2 | 3 => Command::Paste {
                clip: Arc::clone(&clips[self.roll(clips.len())]),
                by: self.place(),
            },
            4 => Command::Duplicate {
                objects: self.objects(document),
            },
            5 | 6 => {
                let names = ["", " Baie\u{200b}4 ", "SW 1", "SW 1 copie", "é", "\u{202e}"];
                let long = "n".repeat(100 + self.roll(40));
                let devices = document.devices();
                let device = devices.get(self.roll(devices.len() + 1));
                Command::Rename {
                    device: device.map_or(id("absent"), |device| device.id.clone()),
                    name: names.get(self.roll(7)).map_or(long, |name| (*name).to_owned()),
                }
            }
            7 => Command::Move {
                objects: self.objects(document),
                by: self.place(),
            },
            _ => Command::Delete {
                objects: self.objects(document),
            },
        }
    }
}

/// Un schéma vide, un complet, des noms en double, et un vieux fichier aux interfaces absentes.
fn documents() -> Vec<Document> {
    let lost = |device: &str| End {
        device: id(device),
        interface: Some(id("perdue")),
    };
    let old = named(&["", "Baie", "Baie", "SW 2 copie 9"]);
    let cables = ["l1", "l2", "l3"].map(|name| Link::new(id(name), lost("n0"), lost("n1"), Medium::Dac));
    let old = Document::new("Vieux", old.devices().to_vec(), cables.to_vec())
        .unwrap()
        .with_aggregates(vec![Aggregate::new(id("p"), id("n0"), "Po", ids("perdue"))])
        .unwrap();
    vec![empty(), line(), old]
}

fn dangling(document: &Document) -> HashSet<Dangling> {
    document.dangling().into_iter().collect()
}

#[test]
fn trois_cents_commandes_s_annulent_et_se_retablissent() {
    let mut dice = Dice(0x3c0d);
    let (mut refusals, mut idle, mut added) = (0, 0, 0);
    for start in documents() {
        for round in 0..12 {
            let mut draw = Ids::seeded(round);
            let mut clips = vec![copy(&line(), "a b c d"), copy(&line(), "b")];
            let mut history: History = History::default();
            let mut states = vec![start.clone()];
            let mut now = 0;
            for _ in 0..300 {
                let document = states[now].clone();
                match dice.roll(10) {
                    0 | 1 => {
                        let restored = history.undo(&document).unwrap();
                        assert_eq!(restored.is_some(), now > 0);
                        now = now.saturating_sub(1);
                        assert!(restored.is_none_or(|restored| restored.document == states[now]));
                    }
                    2 => {
                        let restored = history.redo(&document).unwrap();
                        assert_eq!(restored.is_some(), now + 1 < states.len());
                        now += usize::from(restored.is_some());
                        assert!(restored.is_none_or(|restored| restored.document == states[now]));
                    }
                    3 => {
                        // La copie sert ensuite dans tous les états, même après l'annulation de ce qu'elle a copié.
                        let clip = Clip::copy(&document, &dice.objects(&document)).unwrap();
                        clips.extend(clip.map(Arc::new));
                    }
                    _ => {
                        let command = dice.command(&document, &clips);
                        let Ok(transaction) = plan(&document, &command, &mut draw) else {
                            refusals += 1;
                            continue;
                        };
                        let (patch, report) = (transaction.patch, transaction.report);
                        let next = check(&document, &patch, &command);
                        assert_eq!(
                            next.devices().len() + report.devices.len(),
                            document.devices().len() + report.added.len()
                        );
                        for one in &report.added {
                            let device = next.device(&one.id).unwrap();
                            assert_eq!((&device.name, &device.kind), (&one.name, &one.kind));
                            assert!(document.device(&one.id).is_none());
                            assert!(!document.devices().iter().any(|other| other.name == one.name));
                        }
                        added += report.added.len();
                        if patch.is_empty() {
                            idle += 1;
                            continue;
                        }
                        history.push(patch, Vec::new(), Vec::new());
                        states.truncate(now + 1);
                        states.push(next);
                        now += 1;
                    }
                }
                assert_eq!(
                    (history.can_undo(), history.can_redo()),
                    (now > 0, now + 1 < states.len())
                );
            }
            let last = states[now].clone();
            let mut document = last.clone();
            while let Some(restored) = history.undo(&document).unwrap() {
                document = restored.document;
            }
            assert_eq!(document, start);
            for _ in 0..now {
                document = history.redo(&document).unwrap().unwrap().document;
            }
            assert_eq!(document, last);
        }
    }
    assert!(
        refusals > 100 && idle > 100 && added > 3_000,
        "{refusals}, {idle}, {added}"
    );
}

/// Invariants 1, 3 et 6 : la différence se défait exactement, ne cite rien d'absent, et ne vaut que pour ce document.
fn check(document: &Document, patch: &Patch, command: &Command) -> Document {
    let next = document.apply(patch).unwrap();
    assert_eq!(next.apply(&patch.reversed()).unwrap(), *document, "{command:?}");
    assert_eq!(patch.is_empty(), next == *document);
    assert!(dangling(&next).is_subset(&dangling(document)), "{command:?}");
    if !patch.is_empty() {
        assert!(next.apply(patch).is_err(), "{command:?}");
    }
    next
}
