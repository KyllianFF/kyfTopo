//! L'outil Ajouter : une tuile du catalogue en main, qui suit le pointeur jusqu'à ce qu'on la pose.

use super::magnet::{Landing, MAGNET, Magnets, on_grid, round};
use crate::plan::Version;
use crate::session::{Refused, Session};
use crate::shortcuts::Mods;
use crate::texts::{self, Notice};
use kyf_catalog::DeviceKind;
use kyf_edit::Command;
use kyf_model::Position;
use kyf_scene::Point;
use std::collections::HashSet;

/// Une tuile en main.
pub struct Placing {
    pub kind: &'static DeviceKind,
    /// Ce qui l'attire, pour cet état du document.
    magnets: Option<(Version, Magnets)>,
    /// Où elle tomberait. `None` tant que le pointeur n'est pas sur le plan.
    landing: Option<Landing>,
}

impl Placing {
    pub fn new(kind: &'static DeviceKind) -> Self {
        Self {
            kind,
            magnets: None,
            landing: None,
        }
    }

    /// Où elle tomberait.
    pub fn spot(&self) -> Option<Point> {
        self.landing.as_ref().map(|landing| landing.at)
    }

    /// Les alignements, comme ceux d'un déplacement.
    pub fn guides(&self) -> [Option<(Point, Point)>; 2] {
        let Some(landing) = &self.landing else {
            return [None, None];
        };
        landing.guides.map(|other| Some((landing.at, other?)))
    }

    /// Suit le pointeur. `at` : sa place à l'écran, s'il est sur le plan.
    pub fn follow(&mut self, at: Option<Point>, mods: Mods, session: &Session) {
        let view = session.view();
        self.landing = at.map(|at| {
            let wanted = view.to_plan(at);
            if mods.alt {
                return Landing {
                    at: Point::new(round(wanted.x), round(wanted.y)),
                    guides: [None, None],
                };
            }
            let version = session.version();
            if self.magnets.as_ref().is_none_or(|(own, _)| *own != version) {
                self.magnets = Some((version, Magnets::new(session.document(), &HashSet::new())));
            }
            let grid = Landing {
                at: grid(wanted),
                guides: [None, None],
            };
            let magnets = self.magnets.as_ref();
            magnets.map_or(grid, |(_, magnets)| magnets.fall(wanted, MAGNET / view.zoom))
        });
    }
}

/// Le point de la grille le plus proche.
pub fn grid(place: Point) -> Point {
    Point::new(on_grid(place.x), on_grid(place.y))
}

/// Pose un équipement : un pas à annuler, et lui seul est choisi. Sans place, il va au milieu de l'écran, ou près de là si c'est
/// pris, et un message le dit.
pub fn pose(kind: &DeviceKind, at: Option<Point>, session: &mut Session) -> Result<Option<Notice>, Refused> {
    let position = |point: Point| Position {
        x: point.x,
        y: point.y,
    };
    let place = at.map_or_else(
        || kyf_edit::free_place(session.document(), position(grid(session.center()))),
        position,
    );
    let command = Command::Add {
        kind: kind.key.to_owned(),
        at: place,
    };
    let report = session.play(&command)?;
    let added = report.and_then(|report| report.added.into_iter().next());
    let added = added.filter(|_| at.is_none());
    Ok(added.map(|added| texts::placed(kind.name, &added.name)))
}
