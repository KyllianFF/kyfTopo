//! Une seule fenêtre par séance : celle-ci ouvre ce que les autres lancements lui confient.

use eframe::egui::Context;
use kyf_app::files::Folders;
use kyf_app::launch::{Door, Launch, MAX_PATHS, Place};
use std::path::PathBuf;

/// Ce que demandent les autres lancements. Vide : cette fenêtre n'écoute personne, et tout le reste marche.
#[derive(Default)]
pub struct Calls {
    folders: Option<Folders>,
    /// Prise au démarrage, tant que la fenêtre n'est pas là pour écouter.
    place: Option<Place>,
    door: Option<Door>,
    /// Les fichiers confiés que l'on n'a pas encore ouverts.
    waiting: Vec<PathBuf>,
}

impl Calls {
    /// Au démarrage, avant toute fenêtre. `None` : une fenêtre déjà ouverte se charge de ces fichiers, et ce programme s'arrête.
    pub fn start(folders: Option<Folders>, paths: &[PathBuf]) -> Option<Self> {
        let place = match folders.as_ref().map(|folders| Launch::start(folders, paths)) {
            Some(Launch::Handed) => return None,
            Some(Launch::First(place)) => Some(place),
            Some(Launch::Alone) | None => None,
        };
        Some(Self {
            folders,
            place,
            ..Self::default()
        })
    }

    /// Se met à écouter. Sans fil pour cela, les autres lancements ouvriront leur fenêtre.
    pub(crate) fn listen(&mut self, ctx: &Context) {
        if let Some(place) = self.place.take() {
            let ctx = ctx.clone();
            self.door = place.listen(move || ctx.request_repaint()).ok();
        }
    }

    /// Relève les appels. Vrai s'il y en a : la fenêtre passe devant.
    pub(crate) fn receive(&mut self) -> bool {
        let mut is_called = false;
        while self.waiting.len() < MAX_PATHS
            && let Some(call) = self.door.as_ref().and_then(Door::receive)
        {
            self.waiting.extend(call.paths);
            is_called = true;
        }
        is_called
    }

    /// Les fichiers à ouvrir maintenant.
    pub(crate) fn take(&mut self) -> Vec<PathBuf> {
        std::mem::take(&mut self.waiting)
    }

    /// Tout est gardé, et la fenêtre va se fermer : n'écoute plus. Faux si un lancement vient de compter sur elle, et s'est déjà
    /// arrêté : elle reste, et se remet à écouter.
    pub(crate) fn leave(&mut self, ctx: &Context) -> bool {
        let left = self.door.take().map(Door::close).unwrap_or_default();
        let may_close = left.is_empty() && self.waiting.is_empty();
        self.waiting.extend(left.into_iter().flat_map(|call| call.paths));
        if !may_close
            && let Some(Launch::First(place)) =
                self.folders.as_ref().map(|folders| Launch::start(folders, &[]))
        {
            self.place = Some(place);
            self.listen(ctx);
        }
        may_close
    }
}
