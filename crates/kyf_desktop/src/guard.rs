//! Un clic qui fait bouger une barre ou un panneau met autre chose sous la souris : un port se replie, et « Retirer le port » prend la
//! place de la ligne ; un onglet se ferme, et « + » arrive sous sa croix. Le second clic d'un double ne doit pas l'atteindre.
//!
//! Ici se voit ce qui bouge dans une couche ; [`echo`] perd les clics, et sait seul ce qu'un menu ou une fenêtre cachait.

use eframe::egui::{Id, LayerId, Pos2, Rect, Ui, Vec2, WidgetRects};
use kyf_ui::echo;

/// Jusqu'où, autour du premier clic, et combien de temps, en secondes.
const AROUND: f32 = 4.0;
const LASTS: f64 = 0.5;

/// Le dernier clic dans une couche : le suivant, au même endroit, ne doit pas toucher autre chose.
#[derive(Default)]
pub struct Guard {
    hit: Option<Hit>,
}

#[derive(Clone, Copy)]
struct Hit {
    at: Pos2,
    /// Ce qui était dessous.
    under: Option<Id>,
    until: f64,
}

/// Ce qu'un clic toucherait là, dans cette couche.
fn under(widgets: &WidgetRects, layer: LayerId, at: Pos2) -> Option<Id> {
    let mut all = widgets.get_layer(layer).collect::<Vec<_>>().into_iter().rev();
    let found = all.find(|one| one.enabled && one.sense.senses_click() && one.interact_rect.contains(at));
    found.map(|one| one.id)
}

impl Guard {
    /// Après un clic de la souris, tant que ce qui est dessous n'est plus ce qu'il touchait, rien ne se clique là, sauf ce qu'épargne
    /// `spares`. Un clic perdu compte aussi : le suivant attend encore. À poser après tout le reste de la couche. Le clavier et le lecteur
    /// d'écran n'en savent rien.
    pub fn stand(&mut self, ui: &Ui, spares: impl Fn(Id) -> bool) {
        let (at, now) = ui.input(|input| {
            let pointer = &input.pointer;
            let at = pointer.interact_pos().filter(|_| pointer.primary_clicked());
            (at, input.time)
        });
        let layer = ui.layer_id();
        let at = at.filter(|at| ui.ctx().layer_id_at(*at) == Some(layer));
        if let Some(at) = at {
            self.hit = Some(Hit {
                at,
                under: ui.ctx().viewport(|own| under(&own.prev_pass.widgets, layer, at)),
                until: now + LASTS,
            });
        }
        if let Some(hit) = &mut self.hit
            && let Some((near, left)) = echo::around(ui.ctx())
            && near.center().distance(hit.at) <= 2.0 * AROUND
        {
            hit.until = hit.until.max(now + left);
        }
        self.hit.take_if(|hit| now >= hit.until);
        let Some(hit) = self.hit else {
            echo::refuses(ui.ctx(), layer, None);
            return;
        };
        let found = ui
            .ctx()
            .viewport(|own| under(&own.this_pass.widgets, layer, hit.at));
        // Un nom qui vient de s'ouvrir sous le clic est au même endroit : le second y choisit un mot.
        let is_field = |id| ui.ctx().text_edit_focused() && ui.memory(|memory| memory.has_focus(id));
        let has_moved = found != hit.under && !found.is_some_and(|id| is_field(id) || spares(id));
        let place = Rect::from_center_size(hit.at, Vec2::splat(2.0 * AROUND));
        echo::refuses(ui.ctx(), layer, has_moved.then_some((place, hit.until)));
    }
}
