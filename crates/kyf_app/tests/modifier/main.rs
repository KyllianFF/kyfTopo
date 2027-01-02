//! Modifier un schéma : les règles du document et celles du dessin, sur tous les schémas d'exemple, avec des actions tirées
//! d'une graine fixe.
#![cfg(test)]

mod commands;
mod exits;
mod files;
mod network;
mod pages;
mod relations;
mod session;
mod skipped;

use kyf_app::samples::{self, Template};
use kyf_edit::Command;
use kyf_model::{Document, MAX_COORDINATE, ObjectId, Position};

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
