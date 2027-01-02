//! Ce qui change tout seul dans l'en-tête ou le pied n'y déplace rien tant que la souris est dessus, ou que l'on vient d'y appuyer du
//! doigt : un second clic au même endroit retrouve le même bouton.

use crate::egui::{Context, Rect};
use kyf_ui::echo;

/// Les largeurs d'une barre, et ce pour quoi elles valent : la fenêtre, et ce que l'on vient d'ouvrir ou de fermer.
pub struct Steady<K, V>(Option<(K, V)>);

impl<K, V> Default for Steady<K, V> {
    fn default() -> Self {
        Self(None)
    }
}

impl<K: PartialEq, V> Steady<K, V> {
    /// Celles de la dernière image si la souris est sur la barre, ou le temps d'un second clic, sinon celles-ci.
    pub fn keep(&mut self, ctx: &Context, bar: Rect, key: K, fresh: V) -> &mut V {
        let at = ctx.input(|input| input.pointer.latest_pos());
        let is_over = at.is_some_and(|at| bar.contains(at));
        // Le doigt levé, il n'y a plus de souris : le dernier appui compte encore un peu.
        let pressed = echo::around(ctx).filter(|(near, _)| !is_over && bar.contains(near.center()));
        if let Some((_, left)) = pressed {
            ctx.request_repaint_after_secs(left as f32 + 0.01);
        }
        let holds = is_over || pressed.is_some();
        let held = self.0.take().filter(|(own, _)| holds && *own == key);
        &mut self.0.insert(held.unwrap_or((key, fresh))).1
    }
}
