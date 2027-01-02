//! Copier et coller. La copie vit dans l'application, jamais lue du presse-papiers de Windows : elle garde les câbles et les
//! réglages, et sert d'un schéma à l'autre.

use crate::session::{Refused, Session};
use crate::tools::{Taken, seen};
use kyf_edit::{Clip, Unique};
use kyf_format::Kinds;
use kyf_model::{Device, Position};
use kyf_scene::{Point, Rect};
use std::sync::Arc;

/// La dernière copie, et combien de fois elle a été collée.
#[derive(Default)]
pub struct Clipboard {
    clip: Option<Arc<Clip>>,
    /// Les sortes de ses relations que cette version ne connaît pas.
    kinds: Kinds,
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
        self.kinds = session.kinds_of(&clip);
        Ok(Some(self.clip.insert(Arc::new(clip))))
    }

    /// Ce que les originaux de la copie avaient, et qu'elle n'a pas.
    pub fn left(&self) -> Unique {
        self.clip.as_ref().map(|clip| clip.left()).unwrap_or_default()
    }

    /// Colle la copie au milieu de l'écran, un peu plus loin à chaque fois, ou à la place la plus proche où elle ne recouvre rien. Faux
    /// s'il n'y en a pas.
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
        let wanted = clip.shift(center, self.pasted);
        let by = free_shift(clip, wanted, session);
        let clip = Arc::clone(clip);
        let is_pasted = session.paste(&clip, by, &self.kinds)?.is_some();
        if by != wanted {
            session.show_selection();
        }
        self.pasted += usize::from(is_pasted);
        Ok(is_pasted)
    }
}

/// Copie et colle d'un coup ce qui est choisi, à côté de l'original, sans toucher à la copie gardée. Rend ce que les originaux avaient,
/// et que la copie n'a pas ; `None` sans équipement choisi.
///
/// # Errors
/// Le schéma en aurait trop : rien ne change.
pub(crate) fn duplicate(session: &mut Session) -> Result<Option<Unique>, Refused> {
    let Some(clip) = Clip::copy(session.sheet(), &session.selected_here())? else {
        return Ok(None);
    };
    let by = free_shift(&clip, clip.beside(session.sheet()), session);
    let left = clip.left();
    let kinds = session.kinds_of(&clip);
    let is_done = session.paste(&Arc::new(clip), by, &kinds)?.is_some();
    if is_done {
        session.show_selection();
    }
    Ok(is_done.then_some(left))
}

/// Le décalage le plus proche de `wanted` où la copie, d'un bloc, ne recouvre ni un équipement ni son nom.
fn free_shift(clip: &Clip, wanted: Position, session: &Session) -> Position {
    let body = |device: &Device| {
        let center = Point::new(device.position.x + wanted.x, device.position.y + wanted.y);
        Rect::square(center, kyf_layout::side(device.size))
    };
    let bodies: Vec<Rect> = clip.devices().iter().map(body).collect();
    let taken = Taken::new(session, None);
    if taken.is_free(&bodies) {
        return wanted;
    }
    let (low, high) = clip.range();
    let range = Rect {
        min: Point::new(low.x - wanted.x, low.y - wanted.y),
        max: Point::new(high.x - wanted.x, high.y - wanted.y),
    };
    let by = taken.nearest(&bodies, &seen(session), &range).unwrap_or_default();
    Position {
        x: wanted.x + by.x,
        y: wanted.y + by.y,
    }
}
