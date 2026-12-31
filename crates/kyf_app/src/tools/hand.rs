//! La main : le plan suit le pointeur.

use crate::session::Session;
use kyf_scene::Point;

/// Le plan est tenu. Abandonner le laisse où il est : le document n'y est pour rien.
pub struct Pan {
    last: Point,
}

impl Pan {
    pub fn new(at: Point) -> Self {
        Self { last: at }
    }

    pub fn follow(&mut self, at: Point, session: &mut Session) {
        session.pan_by(at.x - self.last.x, at.y - self.last.y);
        self.last = at;
    }
}
