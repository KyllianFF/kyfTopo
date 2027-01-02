//! Les ports dépliés dans la liste (planche 2V) : autant que l'on veut. Chacun garde la hauteur de ses réglages : hors de la vue, ils
//! tiennent leur place sans se dessiner.

use kyf_app::model::ObjectId;
use std::collections::{HashMap, HashSet};

/// La hauteur des réglages d'un port libre : ce que l'on suppose tant qu'aucun ne s'est dessiné.
const USUAL: f32 = 270.0;

pub(super) struct Opened {
    /// Les ports dépliés, et la hauteur de leurs réglages la dernière fois qu'ils se sont vus.
    ports: HashMap<ObjectId, f32>,
    /// Change dès qu'un port se déplie ou se replie.
    turn: u64,
    /// La dernière hauteur mesurée : celle que l'on suppose au suivant.
    usual: f32,
}

impl Default for Opened {
    fn default() -> Self {
        Self {
            ports: HashMap::new(),
            turn: 0,
            usual: USUAL,
        }
    }
}

impl Opened {
    /// Déplie ce port, sans toucher aux autres.
    pub(super) fn add(&mut self, port: ObjectId) {
        self.ports.entry(port).or_insert(self.usual);
        self.turn += 1;
    }

    pub(super) fn fold(&mut self, port: &ObjectId) {
        self.ports.remove(port);
        self.turn += 1;
    }

    pub(super) fn fold_all(&mut self) {
        self.ports.clear();
        self.turn += 1;
    }

    /// Oublie ceux qui ne sont plus dans le schéma.
    pub(super) fn keep(&mut self, known: &HashSet<&ObjectId>) {
        self.ports.retain(|port, _| known.contains(port));
        self.turn += 1;
    }

    pub(super) fn has(&self, port: &ObjectId) -> bool {
        self.ports.contains_key(port)
    }

    pub(super) fn turn(&self) -> u64 {
        self.turn
    }

    /// Ce que prennent les réglages de ce port. Replié, rien.
    pub(super) fn tall(&self, port: &ObjectId) -> f32 {
        self.ports.get(port).copied().unwrap_or_default()
    }

    /// Retient ce que ses réglages viennent de prendre.
    pub(super) fn measure(&mut self, port: &ObjectId, tall: f32) {
        self.usual = tall;
        if let Some(own) = self.ports.get_mut(port) {
            *own = tall;
        }
    }
}
