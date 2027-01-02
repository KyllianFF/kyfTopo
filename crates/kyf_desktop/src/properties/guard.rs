//! Un clic qui fait bouger le tiroir met autre chose sous la souris : un port se replie, et « Retirer le port » prend la place de la ligne.
//! Le second clic d'un double ne doit pas l'atteindre.

use super::Properties;
use eframe::egui::{Id, LayerId, Pos2, Rect, Sense, Ui, Vec2, WidgetRects};

/// Jusqu'où, autour du premier clic, et combien de temps, en secondes.
const AROUND: f32 = 4.0;
const LASTS: f64 = 0.5;

/// Le dernier clic dans le tiroir.
#[derive(Clone, Copy)]
pub(super) struct Hit {
    at: Pos2,
    /// Ce qui était dessous.
    under: Option<Id>,
    until: f64,
}

fn shield() -> Id {
    Id::unique("Second clic des propriétés")
}

/// Ce qu'un clic toucherait là, dans ce tiroir.
fn under(widgets: &WidgetRects, layer: LayerId, at: Pos2) -> Option<Id> {
    let mut all = widgets.get_layer(layer).collect::<Vec<_>>().into_iter().rev();
    let found = all.find(|one| {
        one.id != shield() && one.enabled && one.sense.senses_click() && one.interact_rect.contains(at)
    });
    found.map(|one| one.id)
}

impl Properties {
    /// Après un clic de la souris, tant que ce qui est dessous n'est plus ce qu'il touchait, rien ne se clique là. À poser après tout le
    /// reste. Le clavier et le lecteur d'écran n'en savent rien.
    pub(super) fn guard(&mut self, ui: &Ui) {
        let (at, now) = ui.input(|input| {
            let pointer = &input.pointer;
            let at = pointer.interact_pos().filter(|_| pointer.primary_clicked());
            (at, input.time)
        });
        let layer = ui.layer_id();
        let at = at.filter(|at| ui.ctx().layer_id_at(*at) == Some(layer));
        let clicked = ui.ctx().interaction_snapshot(|own| own.clicked);
        if let Some(at) = at.filter(|_| clicked != Some(shield())) {
            self.hit = Some(Hit {
                at,
                under: ui.ctx().viewport(|own| under(&own.prev_pass.widgets, layer, at)),
                until: now + LASTS,
            });
        }
        self.hit.take_if(|hit| now >= hit.until);
        let Some(hit) = self.hit else { return };
        let found = ui
            .ctx()
            .viewport(|own| under(&own.this_pass.widgets, layer, hit.at));
        // Un nom qui vient de s'ouvrir sous le clic est au même endroit : le second y choisit un mot.
        let is_field = |id| ui.ctx().text_edit_focused() && ui.memory(|memory| memory.has_focus(id));
        if found != hit.under && !found.is_some_and(is_field) {
            let place = Rect::from_center_size(hit.at, Vec2::splat(2.0 * AROUND));
            // Un champ prend le clavier dès que l'on appuie : il ne faut pas non plus qu'il reçoive un glissement.
            ui.interact(place, shield(), Sense::CLICK | Sense::DRAG);
            ui.ctx().request_repaint_after_secs((hit.until - now) as f32);
        }
    }
}
