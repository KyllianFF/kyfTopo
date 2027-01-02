//! Les zones d'un plan que l'on range : chacune contient ses équipements avec ce qui s'écrit autour d'eux, et rien d'un autre n'y entre.
//!
//! Écarter, c'est ouvrir une bande entre deux colonnes, ou entre deux rangées : tout ce qui est après recule d'autant. Ce qui était aligné
//! le reste, et rien ne se rapproche.

use super::graph::Graph;
use super::place::point;
use super::{GRID, Held, Role, Scope, is_stopped, role, sites, snap, up};
use crate::areas::area_frame;
use crate::body::signed;
use crate::placement::{Labels, STEPS, Speaker};
use kyf_model::{Area, Document};
use kyf_scene::area::AreaTitle;
use kyf_scene::exit::Form;
use kyf_scene::{Point, Rect, Scene, Shape, Token};
use std::sync::atomic::AtomicBool;

/// Le zoom à partir duquel aucun nom ne déborde. De plus loin, un texte garde sa taille à l'écran et prend plus de place dans le plan.
pub const TIDY_FROM: f64 = 0.55;
/// Air entre un nom et le bord de sa zone.
const INNER: f64 = 10.0;
/// Le zoom à partir duquel un câble venu d'en haut ne passe pas sous le titre, l'air entre les deux, et ce que le cadre s'élargit au plus.
const TITLE_FROM: f64 = 0.8;
const TITLE_AIR: f64 = 14.0;
const MOST_WIDER: f64 = 160.0;
/// Air entre une zone et ce qui n'y est pas : de côté, puis dessus et dessous, où passent des câbles.
const OUTER: (f64, f64) = (14.0, 36.0);
/// Le même entre deux rectangles qui se touchent à peine.
const HAIR: f64 = 1e-3;
/// Bandes ouvertes, au plus, pour chaque zone et chaque équipement.
const TURNS: usize = 4;

/// Ce qu'occupe chaque équipement de ce document autour de son centre, dans l'ordre : son dessin, son signe, son nom et son adresse tels
/// qu'ils sont écrits à partir de [`TIDY_FROM`], et ses renvois.
pub fn occupied(document: &Document, labels: &Labels, scene: &Scene) -> Vec<Rect> {
    let devices = document.devices();
    let mut all: Vec<Rect> = devices
        .iter()
        .map(|device| {
            let (place, above) = signed(device);
            Rect {
                min: Point::new(place.min.x, place.min.y - above),
                ..place
            }
        })
        .collect();
    for (speaker, label) in labels.placed().filter(|(_, label)| label.until > TIDY_FROM) {
        if let Speaker::Device(rank) = speaker
            && let Some(own) = all.get_mut(rank)
        {
            // De plus près, sa place ne fait que rétrécir ; mais la police change de pas vers 100 %.
            let zooms = STEPS.into_iter().filter(|zoom| label.shows(*zoom));
            for zoom in zooms.chain([label.from]).filter(|zoom| *zoom >= TIDY_FROM) {
                *own = own.union(&label.area(zoom));
            }
            if label.from < TIDY_FROM {
                *own = own.union(&label.area(TIDY_FROM));
            }
        }
    }
    let exits = scene.items.iter().filter_map(|item| match &item.shape {
        Shape::Exit(exit) => Some((&item.object, exit)),
        _ => None,
    });
    for (object, exit) in exits {
        let rank = devices.iter().position(|device| device.id.as_str() == &**object);
        if let Some(own) = rank.and_then(|rank| all.get_mut(rank)) {
            *own = own.union(&exit.area(Form::Full, TIDY_FROM));
        }
    }
    let around = all.iter().zip(devices).map(|(own, device)| {
        let at = point(device.position);
        shifted(own, -at.x, -at.y)
    });
    around.collect()
}

/// Combien de fois un équipement ou ce qui s'écrit autour de lui sort de sa zone, entre dans celle d'un autre, ou touche un titre.
pub fn spills(document: &Document, occupied: &[Rect]) -> usize {
    let areas = document.areas().iter();
    let count = areas.map(|area| {
        let frame = area_frame(area).rect;
        let inner = below_title(area, &frame);
        let devices = document.devices().iter().zip(occupied);
        let out = devices.filter(|(device, own)| {
            let own = shifted(own, device.position.x, device.position.y);
            if area.holds(device.position) {
                !contains(&inner, &own)
            } else {
                frame.intersects(&own)
            }
        });
        out.count()
    });
    count.sum()
}

/// Ce qui reste du cadre sous le titre.
fn below_title(area: &Area, frame: &Rect) -> Rect {
    Rect {
        min: Point::new(frame.min.x, frame.min.y + banner(area, frame)),
        ..*frame
    }
}

/// Ce que prend le titre de cette zone en haut de son cadre.
pub(super) fn banner(area: &Area, frame: &Rect) -> f64 {
    if area.name.is_empty() && !area.locked {
        return 0.0;
    }
    let title = AreaTitle::new(*frame, &area.name, Token::Text, area.locked);
    title.zone(TIDY_FROM, true).height()
}

pub(super) fn shifted(own: &Rect, x: f64, y: f64) -> Rect {
    Rect {
        min: Point::new(own.min.x + x, own.min.y + y),
        max: Point::new(own.max.x + x, own.max.y + y),
    }
}

/// Vrai si le premier contient l'autre, à un arrondi près.
pub(super) fn contains(outer: &Rect, inner: &Rect) -> bool {
    let outer = outer.expand(HAIR);
    outer.contains(inner.min) && outer.contains(inner.max)
}

/// Un cadre, avec ce qui le sépare du reste.
fn airy(frame: &Rect) -> Rect {
    Rect {
        min: Point::new(frame.min.x - OUTER.0, frame.min.y - OUTER.1),
        max: Point::new(frame.max.x + OUTER.0, frame.max.y + OUTER.1),
    }
}

/// Une zone, et ce qui y tient.
struct Zone<'a> {
    rank: usize,
    area: &'a Area,
    frame: Rect,
    /// Ses équipements, par leur rang.
    devices: Vec<usize>,
    /// Les zones qu'elle contient, par leur numéro dans [`Zones::all`] : toujours avant elle.
    inner: Vec<usize>,
    /// Ceux des siens qui sont reliés au-dehors, et à qui.
    linked: Vec<(usize, usize)>,
    /// Vrai si son cadre suit ce qu'elle contient.
    follows: bool,
}

/// Les zones de la page, de la plus petite à la plus grande.
pub(super) struct Zones<'a> {
    scope: &'a Scope<'a>,
    all: Vec<Zone<'a>>,
}

impl<'a> Zones<'a> {
    pub fn new(scope: &'a Scope<'a>) -> Self {
        let document = scope.document;
        let mut areas: Vec<(usize, &Area)> = document.areas().iter().enumerate().collect();
        let surface = |area: &Area| area.size.width * area.size.height;
        areas.sort_by(|(a, one), (b, other)| surface(one).total_cmp(&surface(other)).then(a.cmp(b)));
        let links = document.links().iter();
        let links =
            links.filter_map(|link| Some((document.rank(&link.a.device)?, document.rank(&link.b.device)?)));
        let links: Vec<(usize, usize)> = links.collect();
        let mut all: Vec<Zone> = Vec::new();
        for (rank, area) in areas {
            let frame = area_frame(area).rect;
            let devices = document.devices().iter().enumerate();
            let devices = devices.filter(|(_, device)| area.holds(device.position));
            let devices: Vec<usize> = devices.map(|(rank, _)| rank).collect();
            let has = |rank: &usize| devices.binary_search(rank).is_ok();
            let linked = links.iter().flat_map(|(a, b)| [(*a, *b), (*b, *a)]);
            let linked = linked.filter(|(own, other)| has(own) && !has(other)).collect();
            let inner = all.iter().enumerate();
            let inner = inner.filter(|(_, own)| !own.devices.is_empty() && contains(&frame, &own.frame));
            all.push(Zone {
                rank,
                area,
                inner: inner.map(|(at, _)| at).collect(),
                linked,
                follows: !area.locked
                    && devices.iter().any(|rank| scope.aimed[*rank])
                    && !scope.frozen.iter().any(|own| own.id == area.id),
                frame,
                devices,
            });
        }
        Self { scope, all }
    }

    /// Range ceux-là par rôle, autour d'une origine quelconque. Une zone dont les équipements seraient mêlés aux autres se range à part, et
    /// se pose à côté. `None` : `stop` est passé à vrai.
    pub fn arrange(&self, chosen: &[bool], stop: &AtomicBool) -> Option<Vec<Option<Point>>> {
        let scope = Scope {
            chosen: chosen.to_vec(),
            ..self.scope.clone()
        };
        let graph = Graph::new(&scope);
        let mut places: Vec<Option<Point>> = vec![None; chosen.len()];
        for (node, at) in sites::page(&graph, stop)?.places {
            places[graph.nodes[node].rank] = Some(at);
        }
        let mixed = self.mixed(&places);
        if mixed.is_empty() {
            self.part(&mut places, |_| false, true, stop)?;
            return Some(places);
        }
        let mut rest = chosen.to_vec();
        let mut parts: Vec<Vec<usize>> = Vec::new();
        for zone in mixed {
            let own = self.all[zone].devices.iter().copied();
            let own: Vec<usize> = own.filter(|rank| std::mem::take(&mut rest[*rank])).collect();
            if !own.is_empty() {
                parts.push(own);
            }
        }
        // Dans l'ordre où l'on les voit.
        let middle = |own: &Vec<usize>| {
            let all = own.iter().map(|rank| self.scope.device(*rank).position.x);
            all.sum::<f64>() / own.len() as f64
        };
        parts.sort_by(|a, b| middle(a).total_cmp(&middle(b)).then_with(|| a.cmp(b)));
        let rest: Vec<usize> = (0..rest.len()).filter(|rank| rest[*rank]).collect();
        let lowest = rest.iter().map(|rank| role(&self.scope.device(*rank).kind)).max();
        let highest = parts.iter().flatten();
        let highest = highest.map(|rank| role(&self.scope.device(*rank).kind)).min();
        // Internet et ce qui sépare du dehors restent au-dessus de tout ; sinon, les autres sont à gauche.
        let is_above = lowest <= highest && lowest <= Some(Role::Edge);
        let place = |own: &[usize]| {
            let mut chosen = vec![false; chosen.len()];
            own.iter().for_each(|rank| chosen[*rank] = true);
            let places = self.arrange(&chosen, stop)?;
            let bounds = self.bounds(&places)?;
            Some((places, bounds))
        };
        let mut row: Vec<(Vec<Option<Point>>, Rect)> = Vec::new();
        let mut above = None;
        if !rest.is_empty() {
            let own = place(&rest)?;
            if is_above {
                above = Some(own);
            } else {
                row.push(own);
            }
        }
        for own in &parts {
            row.push(place(own)?);
        }
        let mut all: Vec<Option<Point>> = vec![None; chosen.len()];
        let mut put = |places: Vec<Option<Point>>, by: Point| {
            for (rank, at) in places.into_iter().enumerate() {
                if let Some(at) = at {
                    all[rank] = Some(Point::new(at.x + by.x, at.y + by.y));
                }
            }
        };
        let mut right = 0.0;
        for (places, bounds) in row {
            let by = Point::new(up(right - bounds.min.x, GRID), up(-bounds.min.y, GRID));
            right = bounds.max.x + by.x + GRID;
            put(places, by);
        }
        if let Some((places, bounds)) = above {
            let center = f64::midpoint(bounds.min.x, bounds.max.x);
            let by = Point::new(snap(right / 2.0 - center), -up(bounds.max.y + GRID, GRID));
            put(places, by);
        }
        Some(all)
    }

    /// Ce que prennent ces équipements, et les zones qu'ils remplissent, air compris. `None` : il n'y en a aucun.
    fn bounds(&self, places: &[Option<Point>]) -> Option<Rect> {
        let rooms = places.iter().enumerate();
        let rooms = rooms.filter_map(|(rank, place)| self.scope.room(rank, (*place)?));
        rooms.chain(self.apart(places)).reduce(|all, one| all.union(&one))
    }

    /// Les zones mêlées à ce qui n'y est pas, de la plus grande à la plus petite : aucune bande ne les en séparerait. Une zone dans une
    /// autre qui l'est déjà n'y est pas.
    fn mixed(&self, places: &[Option<Point>]) -> Vec<usize> {
        let dots = |zone: &Zone| {
            let dots = zone.devices.iter().map(|rank| places[*rank]);
            let dots: Option<Vec<Point>> = dots.collect();
            let dots = dots?.into_iter().map(|at| Rect { min: at, max: at });
            dots.reduce(|all, one| all.union(&one))
        };
        let hulls: Vec<Option<Rect>> = self.all.iter().map(dots).collect();
        let has = |zone: &Zone, rank: usize| zone.devices.binary_search(&rank).is_ok();
        let mut found: Vec<usize> = Vec::new();
        for (at, zone) in self.all.iter().enumerate().rev() {
            let Some(hull) = hulls[at] else { continue };
            if found.iter().any(|outer| self.all[*outer].inner.contains(&at)) {
                continue;
            }
            let mut others = places.iter().enumerate();
            let holds_other = others
                .any(|(rank, place)| !has(zone, rank) && place.is_some_and(|place| hull.contains(place)));
            let mut others = self.all.iter().enumerate();
            let meets_zone = others.any(|(other, own)| {
                let is_apart = own.devices.iter().all(|rank| !has(zone, *rank));
                is_apart && !found.contains(&other) && hulls[other].is_some_and(|own| own.intersects(&hull))
            });
            if holds_other || meets_zone {
                found.push(at);
            }
        }
        found
    }

    /// Le cadre de chacune, ses équipements étant à ces places.
    fn frames(&self, places: &[Option<Point>]) -> Vec<Rect> {
        let mut frames: Vec<Rect> = Vec::with_capacity(self.all.len());
        for zone in &self.all {
            let frame = if zone.follows {
                self.frame(zone, places, &frames)
            } else {
                zone.frame
            };
            frames.push(frame);
        }
        frames
    }

    fn frame(&self, zone: &Zone, places: &[Option<Point>], frames: &[Rect]) -> Rect {
        let document = self.scope.document;
        let dot = |at: Point| Rect { min: at, max: at };
        let hull = |all: &mut dyn Iterator<Item = Rect>| all.reduce(|all, one| all.union(&one));
        let mut frame: Option<Rect> = None;
        let mut add = |own: Rect| frame = Some(frame.map_or(own, |frame| frame.union(&own)));
        // Ce qui séparait la zone de ses équipements du bord reste, et ce qui la séparait de celles qu'elle contient.
        let old = hull(
            &mut zone
                .devices
                .iter()
                .map(|rank| dot(point(document.devices()[*rank].position))),
        );
        let new = hull(&mut zone.devices.iter().filter_map(|rank| places[*rank]).map(dot));
        let old_inner = hull(&mut zone.inner.iter().map(|at| self.all[*at].frame));
        let new_inner = hull(&mut zone.inner.iter().map(|at| frames[*at]));
        for (old, new) in [(old, new), (old_inner, new_inner)] {
            if let (Some(old), Some(new)) = (old, new) {
                add(Rect {
                    min: Point::new(
                        new.min.x - (old.min.x - zone.frame.min.x),
                        new.min.y - (old.min.y - zone.frame.min.y),
                    ),
                    max: Point::new(
                        new.max.x + (zone.frame.max.x - old.max.x),
                        new.max.y + (zone.frame.max.y - old.max.y),
                    ),
                });
            }
        }
        // Et ce qui s'écrit tient dedans, sous le titre.
        let banner = banner(zone.area, &zone.frame);
        let written = zone
            .devices
            .iter()
            .filter_map(|rank| self.scope.room(*rank, places[*rank]?));
        let inner = zone.inner.iter().map(|at| frames[*at]);
        for own in written.chain(inner) {
            let own = own.expand(INNER);
            add(Rect {
                min: Point::new(own.min.x, own.min.y - banner + INNER / 2.0),
                ..own
            });
        }
        let mut frame = frame.unwrap_or(zone.frame);
        // Un câble qui descend dans la zone passe à côté du titre : il suffit souvent d'élargir un peu le cadre à gauche.
        let title = AreaTitle::new(frame, &zone.area.name, Token::Text, zone.area.locked);
        let right = title.zone(TITLE_FROM, true).max.x + TITLE_AIR;
        let falls = zone.linked.iter().filter_map(|(own, other)| {
            let (own, other) = (places[*own]?, places[*other]?);
            (other.y < frame.min.y && own.x > frame.min.x && own.x < right).then_some(right - own.x)
        });
        let wider = falls.fold(0.0, f64::max);
        if wider <= MOST_WIDER && !zone.area.name.is_empty() {
            frame.min.x -= wider;
        }
        frame
    }

    /// Les cadres de celles dont tous les équipements ont une place, avec l'air qu'il leur faut autour.
    pub fn apart(&self, places: &[Option<Point>]) -> Vec<Rect> {
        let frames = self.frames(places).into_iter().zip(&self.all);
        let frames = frames
            .filter(|(_, zone)| zone.follows && zone.devices.iter().all(|rank| places[*rank].is_some()));
        frames.map(|(frame, _)| airy(&frame)).collect()
    }

    /// Les cadres de celles que l'on laisse en place, élargis s'il le faut.
    pub fn walls(&self, held: &Held) -> Vec<Rect> {
        let here = self
            .scope
            .everywhere(&vec![None; self.scope.document.devices().len()]);
        let frames = self.frames(&here).into_iter().zip(&self.all);
        let frames = frames.filter(|(_, zone)| held.areas.iter().any(|area| area.id == zone.area.id));
        frames.map(|(frame, _)| frame).collect()
    }

    /// Les cadres qui suivent ce qu'ils contiennent, par le rang de la zone dans le document.
    pub fn following(&self, places: &[Option<Point>]) -> Vec<(usize, Rect)> {
        let frames = self.frames(places).into_iter().zip(&self.all);
        let frames = frames.filter(|(_, zone)| zone.follows);
        frames.map(|(frame, zone)| (zone.rank, frame)).collect()
    }

    /// Ouvre des bandes jusqu'à ce que rien n'entre dans la zone d'un autre. `None` dans `places` : il n'en est pas. `is_fixed` : il ne
    /// bouge pas. Ce qui ne peut pas s'écarter reste. `None` : `stop` est passé à vrai.
    pub fn part(
        &self,
        places: &mut [Option<Point>],
        is_fixed: impl Fn(usize) -> bool,
        on_grid: bool,
        stop: &AtomicBool,
    ) -> Option<()> {
        // Une zone dont un seul équipement est ailleurs n'a pas de cadre ici.
        let is_here =
            |zone: &Zone| !zone.devices.is_empty() && zone.devices.iter().all(|rank| places[*rank].is_some());
        let here: Vec<bool> = self.all.iter().map(is_here).collect();
        for _ in 0..TURNS * (places.len() + self.all.len()) {
            if is_stopped(stop) {
                return None;
            }
            let frames = self.frames(places);
            let Some(band) = self.conflict(places, &frames, &here, &is_fixed) else {
                break;
            };
            band.open(places, on_grid);
        }
        Some(())
    }

    /// La première bande à ouvrir.
    fn conflict(
        &self,
        places: &[Option<Point>],
        frames: &[Rect],
        here: &[bool],
        is_fixed: &impl Fn(usize) -> bool,
    ) -> Option<Band> {
        let dots = |devices: &[usize]| {
            let dots = devices.iter().filter_map(|rank| places[*rank]);
            dots.map(|at| Rect { min: at, max: at })
                .reduce(|all, one| all.union(&one))
        };
        for (at, zone) in self.all.iter().enumerate().filter(|(at, _)| here[*at]) {
            let own = (dots(&zone.devices)?, frames[at]);
            let air = airy(&own.1);
            let others = self.all[..at].iter().enumerate();
            let others = others.filter(|(other, _)| here[*other] && !zone.inner.contains(other));
            let others = others.filter(|(other, _)| {
                // Deux zones que l'on a fait se couper se coupent encore.
                air.intersects(&frames[*other]) && !zone.frame.intersects(&self.all[*other].frame)
            });
            let others = others.filter_map(|(other, zone)| Some((dots(&zone.devices)?, frames[other])));
            let devices = places.iter().enumerate();
            let devices = devices.filter(|(rank, _)| zone.devices.binary_search(rank).is_err());
            let devices = devices.filter_map(|(rank, place)| {
                let place = (*place)?;
                let room = self.scope.room(rank, place)?;
                air.intersects(&room).then_some((
                    Rect {
                        min: place,
                        max: place,
                    },
                    room,
                ))
            });
            for other in others.chain(devices) {
                if let Some(band) = Band::between(&own, &other, places, is_fixed) {
                    return Some(band);
                }
            }
        }
        None
    }
}

/// Une bande à ouvrir : entre ces deux places, d'autant, en colonne ou en rangée.
struct Band {
    from: f64,
    to: f64,
    by: f64,
    is_column: bool,
    /// Vrai si c'est ce qui est avant qui recule : de l'autre côté, quelqu'un ne bouge pas.
    backward: bool,
}

impl Band {
    /// La plus petite qui sépare ces deux-là : leurs centres, puis ce qu'ils occupent.
    fn between(
        one: &(Rect, Rect),
        other: &(Rect, Rect),
        places: &[Option<Point>],
        is_fixed: &impl Fn(usize) -> bool,
    ) -> Option<Self> {
        let sides = |rect: &Rect, is_column: bool| {
            if is_column {
                (rect.min.x, rect.max.x)
            } else {
                (rect.min.y, rect.max.y)
            }
        };
        let way = |is_column: bool, (a, b): (&(Rect, Rect), &(Rect, Rect))| -> Option<Self> {
            let air = if is_column { OUTER.0 } else { OUTER.1 };
            let (from, to) = (sides(&a.0, is_column).1, sides(&b.0, is_column).0);
            let by = sides(&a.1, is_column).1 + air - sides(&b.1, is_column).0;
            if from + HAIR >= to || by <= HAIR {
                return None;
            }
            let fixed = places.iter().enumerate().filter(|(rank, _)| is_fixed(*rank));
            let fixed = fixed.filter_map(|(_, place)| {
                let place = (*place)?;
                Some(if is_column { place.x } else { place.y })
            });
            let (mut before, mut after) = (false, false);
            for place in fixed {
                before |= place < to;
                after |= place > from;
            }
            (!before || !after).then_some(Self {
                from,
                to,
                by,
                is_column,
                backward: after,
            })
        };
        let ways = [(one, other), (other, one)].map(|pair| [way(true, pair), way(false, pair)]);
        let ways = ways.into_iter().flatten().flatten();
        ways.min_by(|a, b| a.by.total_cmp(&b.by))
    }

    /// Ce qui est entre les deux recule en proportion : un équipement au milieu de deux autres y reste.
    fn open(&self, places: &mut [Option<Point>], on_grid: bool) {
        let step = if on_grid { GRID } else { 1.0 };
        let by = (self.by / (2.0 * step)).ceil() * 2.0 * step;
        for place in places.iter_mut().flatten() {
            let own = if self.is_column {
                &mut place.x
            } else {
                &mut place.y
            };
            let share = ((*own - self.from) / (self.to - self.from)).clamp(0.0, 1.0);
            let share = if self.backward { share - 1.0 } else { share };
            *own += (by * share / step).round() * step;
        }
    }
}
