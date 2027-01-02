//! L'outil Ajouter : une tuile du catalogue en main, qui suit le pointeur jusqu'à ce qu'on la pose.

use super::free::Taken;
use super::magnet::{GRID, Landing, MAGNET, Magnets, on_grid, round};
use crate::plan::Version;
use crate::session::{Refused, Session};
use crate::shortcuts::Mods;
use crate::texts::{self, Notice};
use kyf_catalog::DeviceKind;
use kyf_edit::{Added, Command, Refusal};
use kyf_model::{Device, DeviceSize, MAX_COORDINATE, ObjectId, Position};
use kyf_scene::{Point, Rect, View};
use std::collections::HashSet;

/// Une tuile en main.
pub struct Placing {
    pub kind: &'static DeviceKind,
    /// Ce qui l'attire, pour cet état du document.
    /// Pour cet état de la page, et ce que l'on en voit.
    magnets: Option<((Version, Option<Version>), Magnets)>,
    /// Ce qu'elle ne recouvre pas, pour cet état du document, ce plan et cette vue.
    taken: Option<((Version, Version, View), Taken)>,
    /// La dernière place voulue, ce qui se voyait, et la place trouvée : un pointeur immobile ne cherche pas.
    found: Option<(Point, Rect, Point)>,
    /// Où elle tomberait. `None` tant que le pointeur n'est pas sur le plan.
    landing: Option<Landing>,
}

impl Placing {
    pub fn new(kind: &'static DeviceKind) -> Self {
        Self {
            kind,
            magnets: None,
            taken: None,
            found: None,
            landing: None,
        }
    }

    /// Où elle tomberait.
    pub fn spot(&self) -> Option<Point> {
        self.landing.as_ref().map(|landing| landing.at)
    }

    /// La pose là où l'aperçu la montrait : voir [`pose`]. Faux si le pointeur n'est pas sur le plan.
    ///
    /// # Errors
    /// Voir [`Session::play`].
    pub fn pose(self, session: &mut Session) -> Result<bool, Refused> {
        let Some(landing) = self.landing else {
            return Ok(false);
        };
        let wanted = self.found.map(|(wanted, ..)| wanted);
        drop_at(self.kind, landing.at, wanted, session)?;
        Ok(true)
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
        self.landing = at.map(|at| {
            let falls = self.fall(session.view().to_plan(at), mods, session);
            let key = (session.seen(), session.plan().version(), session.view());
            if self.taken.as_ref().is_none_or(|(own, _)| *own != key) {
                self.taken = Some((key, Taken::new(session, None)));
                self.found = None;
            }
            let seen = seen(session);
            let known = self
                .found
                .filter(|(wanted, area, _)| (*wanted, *area) == (falls.at, seen));
            let free = known.map_or_else(
                || {
                    let taken = self.taken.as_ref();
                    taken.map_or(falls.at, |(_, taken)| land(falls.at, taken, session))
                },
                |(.., free)| free,
            );
            self.found = Some((falls.at, seen, free));
            if free == falls.at {
                return falls;
            }
            Landing {
                at: free,
                guides: [None, None],
            }
        });
    }

    /// La place que donnent l'aimant et la grille, libre ou non.
    fn fall(&mut self, wanted: Point, mods: Mods, session: &Session) -> Landing {
        if mods.alt {
            return Landing {
                at: Point::new(round(wanted.x), round(wanted.y)),
                guides: [None, None],
            };
        }
        let version = (session.seen(), session.near_stamp());
        if self.magnets.as_ref().is_none_or(|(own, _)| *own != version) {
            self.magnets = Some((version, Magnets::new(session, &HashSet::new())));
        }
        let grid = Landing {
            at: grid(wanted),
            guides: [None, None],
        };
        let magnets = self.magnets.as_ref();
        magnets.map_or(grid, |(_, magnets)| {
            magnets.fall(wanted, MAGNET / session.view().zoom)
        })
    }
}

/// Le point de la grille le plus proche.
pub fn grid(place: Point) -> Point {
    Point::new(on_grid(place.x), on_grid(place.y))
}

/// Entre un équipement que l'on amène à l'écran et les barres, en pixels : son relief se voit aussi.
const AROUND: f64 = 4.0;

/// Ce qui se voit du plan, à cette marge près.
pub(crate) fn seen(session: &Session) -> Rect {
    session.free_area().expand(-AROUND / session.view().zoom)
}

/// La place que prend un équipement neuf.
fn body(at: Point) -> Rect {
    Rect::square(at, kyf_layout::side(DeviceSize::default()))
}

/// Où viser sans pointeur : le milieu de ce qui se voit du plan, sur la grille si elle y a un point.
fn middle(session: &Session) -> Point {
    let area = session.free_area();
    let inside = seen(session).expand(-kyf_layout::side(DeviceSize::default()) / 2.0);
    // Dans une bande étroite, le point de la grille le plus proche peut en sortir.
    let axis = |middle: f64, from: f64, to: f64| {
        let near = on_grid(middle);
        let next = if near < middle { near + GRID } else { near - GRID };
        let mut places = [near, next, round(middle)].into_iter();
        places.find(|place| (from..=to).contains(place)).unwrap_or(near)
    };
    let middle = area.center();
    Point::new(
        axis(middle.x, inside.min.x, inside.max.x),
        axis(middle.y, inside.min.y, inside.max.y),
    )
}

/// Où tombe un équipement neuf : sous le pointeur, ou au milieu sans lui. S'il y toucherait un équipement ou son nom, à la place libre
/// la plus proche, à l'écran tant qu'il y en a une.
///
/// `from` : l'équipement à qui il arrive relié. S'il s'écarte, il laisse à son câble la place de se lire.
pub fn landing(at: Option<Point>, from: Option<&ObjectId>, session: &Session) -> Point {
    let taken = Taken::new(session, from);
    match at {
        Some(at) => land(at, &taken, session),
        // Personne n'a montré cette place : autant qu'il y soit à l'aise.
        None => search(middle(session), &taken, session),
    }
}

/// Cette place, ou la plus proche si elle est prise. Visé sur un équipement, il s'aligne sur lui.
fn land(wanted: Point, taken: &Taken, session: &Session) -> Point {
    if taken.is_free(&[body(wanted)]) {
        wanted
    } else {
        search(taken.under(wanted).unwrap_or(wanted), taken, session)
    }
}

/// La meilleure place près de celle-ci. Celle-ci si tout le plan est pris.
fn search(wanted: Point, taken: &Taken, session: &Session) -> Point {
    let range = Rect {
        min: Point::new(-MAX_COORDINATE - wanted.x, -MAX_COORDINATE - wanted.y),
        max: Point::new(MAX_COORDINATE - wanted.x, MAX_COORDINATE - wanted.y),
    };
    let by = taken
        .nearest(&[body(wanted)], &seen(session), &range)
        .unwrap_or_default();
    Point::new(wanted.x + by.x, wanted.y + by.y)
}

/// Ce que « Poser et relier » ferait d'un type, dit avant de le faire (planche 2F).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    /// Ce que l'on propose, ou le nom du type s'il ne se relie pas.
    pub title: String,
    /// Les deux ports, ou pourquoi il ne se relie pas.
    pub detail: String,
    /// Le port de l'équipement de départ, puis celui du neuf. `None` : il ne se relie pas.
    pub ports: Option<[String; 2]>,
}

/// Ce que ferait [`attach`] de ce type, relié à cet équipement.
pub fn offer(kind: &DeviceKind, from: &Device, session: &Session) -> Offer {
    match kyf_edit::junction(session.document(), kind.key, &from.id) {
        Ok(junction) => Offer {
            title: texts::attach_to(&from.name),
            detail: texts::junction(&junction, !from.interfaces.is_empty()),
            ports: Some(junction.ports),
        },
        Err(refusal) => Offer {
            title: kind.name.to_owned(),
            detail: match refusal {
                Refusal::NoPlug if kind.port_count() == 0 => texts::NO_PORT.to_owned(),
                Refusal::NoPlug => texts::WIRELESS.to_owned(),
                Refusal::TooMany { what, most } => texts::full(what, most),
                other => texts::refused(&Refused::Command(other)).to_string(),
            },
            ports: None,
        },
    }
}

/// Ce qui n'est pas tombé à la place voulue se montre : la vue glisse juste assez, s'il le faut.
fn follow(wanted: Option<Point>, place: Point, session: &mut Session) {
    if wanted != Some(place) {
        session.show_selection();
    }
}

/// Pose un équipement déjà relié à `from` : un seul pas à annuler. C'est l'équipement posé qui est choisi, pas son câble.
pub fn attach(
    kind: &DeviceKind,
    at: Option<Point>,
    from: &ObjectId,
    session: &mut Session,
) -> Result<Option<Notice>, Refused> {
    let place = landing(at, Some(from), session);
    let owner = session.document().device(from);
    let before = owner.map_or(0, |device| device.interfaces.len());
    let command = Command::Attach {
        kind: kind.key.to_owned(),
        at: Position {
            x: place.x,
            y: place.y,
        },
        from: from.clone(),
    };
    let linked = session.play(&command)?.and_then(|report| report.linked);
    follow(at, place, session);
    let owner = session.document().device(from);
    let is_added = owner.is_some_and(|device| device.interfaces.len() > before);
    Ok(linked.map(|linked| {
        let ([from, name], [port, _]) = (linked.devices, linked.ports);
        texts::attached(&name, &from, port.as_deref(), is_added, session.version())
    }))
}

/// Pose un équipement : un pas à annuler, et lui seul est choisi. Il ne recouvre rien : voir [`landing`]. Sans place, il va
/// au milieu de ce qui se voit, et un message le dit.
pub fn pose(kind: &DeviceKind, at: Option<Point>, session: &mut Session) -> Result<Option<Notice>, Refused> {
    let place = landing(at, None, session);
    let added = drop_at(kind, place, at, session)?;
    let added = added.filter(|_| at.is_none());
    Ok(added.map(|added| texts::placed(kind.name, &added.name)))
}

/// Pose un équipement à cette place, déjà libre. `wanted` : celle que l'on visait ; si c'en est une autre, la vue suit.
fn drop_at(
    kind: &DeviceKind,
    place: Point,
    wanted: Option<Point>,
    session: &mut Session,
) -> Result<Option<Added>, Refused> {
    let command = Command::Add {
        kind: kind.key.to_owned(),
        at: Position {
            x: place.x,
            y: place.y,
        },
    };
    let report = session.play(&command)?;
    follow(wanted, place, session);
    Ok(report.and_then(|report| report.added.into_iter().next()))
}
