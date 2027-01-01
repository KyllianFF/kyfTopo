//! Copier et coller. La copie vit dans l'application, jamais lue du presse-papiers de Windows : elle garde les câbles et les
//! réglages, et sert d'un schéma à l'autre.

use crate::session::{Refused, Session};
use kyf_edit::{Clip, Command};
use kyf_model::Position;
use std::sync::Arc;

/// La dernière copie, et combien de fois elle a été collée.
#[derive(Default)]
pub struct Clipboard {
    clip: Option<Arc<Clip>>,
    pasted: usize,
}

impl Clipboard {
    /// Copie ce qui est choisi. `None` sans équipement : la copie d'avant reste.
    ///
    /// # Errors
    /// Un défaut du programme : la copie d'avant reste.
    pub fn copy(&mut self, session: &Session) -> Result<Option<&Clip>, Refused> {
        let Some(clip) = Clip::copy(session.sheet(), &session.selected_here())? else {
            return Ok(None);
        };
        self.pasted = 0;
        Ok(Some(self.clip.insert(Arc::new(clip))))
    }

    /// Colle la copie au milieu de l'écran, un peu plus loin à chaque fois. Faux s'il n'y en a pas.
    ///
    /// # Errors
    /// Le schéma en aurait trop : rien ne change.
    pub fn paste(&mut self, session: &mut Session) -> Result<bool, Refused> {
        let Some(clip) = &self.clip else {
            return Ok(false);
        };
        let center = session.center();
        let center = Position {
            x: center.x,
            y: center.y,
        };
        let by = clip.shift(center, self.pasted);
        let clip = Arc::clone(clip);
        let is_pasted = session.play(&Command::Paste { clip, by })?.is_some();
        self.pasted += usize::from(is_pasted);
        Ok(is_pasted)
    }
}
