//! Ce qui change tout seul dans l'en-tête ou le pied n'y déplace rien tant que la souris est dessus : un second clic au même endroit
//! retrouve le même bouton.

use crate::egui::{Context, Rect};

/// Les largeurs d'une barre, et ce pour quoi elles valent : la fenêtre, et ce que l'on vient d'ouvrir ou de fermer.
pub struct Steady<K, V>(Option<(K, V)>);

impl<K, V> Default for Steady<K, V> {
    fn default() -> Self {
        Self(None)
    }
}

impl<K: PartialEq, V> Steady<K, V> {
    /// Celles de la dernière image si la souris est sur la barre, sinon celles-ci.
    pub fn keep(&mut self, ctx: &Context, bar: Rect, key: K, fresh: V) -> &mut V {
        let at = ctx.input(|input| input.pointer.latest_pos());
        let is_over = at.is_some_and(|at| bar.contains(at));
        let held = self.0.take().filter(|(own, _)| is_over && *own == key);
        &mut self.0.insert(held.unwrap_or((key, fresh))).1
    }
}
