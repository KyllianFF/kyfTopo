//! Ce que la fenêtre pose sur le plan sans l'y ajouter : où le plan est libre, et les noms qu'il doit écrire avec.

use super::Session;
use crate::focus::Target;

use kyf_layout::Wanted;
use kyf_model::ObjectId;
use kyf_scene::{Rect, Shape};

impl Session {
    /// Ce qui se lit dans cette place de l'écran, et que rien ne devrait cacher : les noms et les étiquettes, puis les dessins des
    /// équipements. Vrai pour un texte. Un câble n'en est pas.
    pub fn readable(&self, place: &Rect) -> impl Iterator<Item = (Rect, bool)> {
        let view = self.view;
        let area = Rect::from_points(view.to_plan(place.min), view.to_plan(place.max));
        let ranks = self.plan.index.candidates(&area);
        let items = ranks.filter(|rank| !self.revealed.covered.contains(rank));
        let items = items.filter(|rank| {
            let owner = self.plan.ties.owner(*rank);
            owner.is_none_or(|own| !self.is_beyond(own))
        });
        let items = items.filter_map(|rank| self.scene().items.get(rank));
        let all = items.chain(self.revealed.items.iter().map(|(item, _)| item));
        all.filter_map(move |item| {
            let is_text = match &item.shape {
                Shape::Label(_) => true,
                Shape::Icon { .. } => false,
                Shape::Exit(exit) => return Some((view.exit(exit, true).frame?, true)),
                Shape::Title(_) | Shape::Note(_) => true,
                Shape::Path { .. } | Shape::Ring { .. } | Shape::Area(_) => return None,
            };
            Some((item.on_screen(&view)?, is_text))
        })
    }

    /// Le nom de ces équipements s'écrit toujours, même de loin, comme celui d'un équipement choisi.
    pub fn always_name(&mut self, devices: &[ObjectId]) {
        if self.named != devices {
            self.named = devices.to_vec();
            self.reveal_labels();
        }
    }

    /// Ajoute ces équipements à ceux dont le nom s'écrit quoi qu'il arrive.
    pub(super) fn with_named(&self, mut wanted: Wanted) -> Wanted {
        let shown = self.plan.document();
        for rank in self.named.iter().filter_map(|id| shown.rank(id)) {
            let is_first = wanted.devices.iter().take(wanted.always).any(|own| *own == rank);
            if is_first || wanted.chosen == Some(rank) {
                continue;
            }
            wanted.devices.retain(|own| *own != rank);
            wanted.devices.insert(wanted.always, rank);
            wanted.always += 1;
        }
        wanted
    }

    /// Vrai si cet objet est en train de bouger, ou vient de bouger : le plan le montre encore à son ancienne place. Vrai aussi si un
    /// voisinage le cache.
    pub fn is_moving(&self, id: &ObjectId) -> bool {
        let target: Option<Target> = self.plan.target(id.as_str());
        target.is_some_and(|target| self.aside.contains(&target))
    }
}
