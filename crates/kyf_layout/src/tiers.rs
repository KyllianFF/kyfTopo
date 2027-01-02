//! Réorganiser un plan : chercher d'autres places à ses équipements, sans rien changer d'autre.
//!
//! [`by_role`] range tout par étages : Internet en haut, les postes en bas. [`straighten`] met en ligne ce qui l'est presque. Un plan
//! se lit d'abord par ses rôles : un croisement de redondance reste, plutôt que d'éparpiller les équipements pour l'éviter.
//!
//! Les places ne viennent que du schéma, jamais du hasard : le même donne toujours le même. Un plan déjà rangé ne bouge plus.

mod astray;
mod blocks;
mod flaws;
mod graph;
mod lanes;
mod leaves;
mod notes;
mod pack;
mod place;
mod rows;
mod sites;
mod straight;
mod zones;

#[cfg(test)]
mod tests;

use crate::body::side;
use crate::{Texts, exits};
use kyf_model::{Area, Device, Document, MAX_COORDINATE, ObjectId, Position};
use kyf_scene::font::Face;
use kyf_scene::label::{GAP, Line, NAME_SIZE, TEXT_SIZE, text_size};
use kyf_scene::{Point, Rect, Token};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};

pub use flaws::{Fault, Flaws, Written, examine, flaws};
pub use lanes::routes;
pub use notes::{Look, Notes, notes};
pub use straight::{Along, straighten};
pub use zones::{TIDY_FROM, occupied, spills};

/// Le pas des places trouvées. C'est celui de la grille du plan.
const GRID: f64 = 24.0;
/// Place gardée pour un nom, au plus. Un nom plus long s'écrit sur deux lignes, ou coupé : sans cette borne, un seul écarterait tous
/// ses voisins.
const WIDEST_NAME: f64 = 192.0;
/// Hauteur d'une ligne de texte sous un équipement.
const TEXT_LINE: f64 = 17.0;
/// Le zoom où un nom choisit son côté. De plus près, il prend moins de place dans le plan.
const NAMED_AT: f64 = 0.85;

/// L'étage d'un équipement, du haut vers le bas.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {
    /// Internet, un opérateur, un nuage, un site distant.
    Outside,
    /// Une box, un routeur, un pare-feu : ce qui sépare le dehors du dedans.
    Edge,
    /// Un cœur de réseau.
    Core,
    /// Un switch.
    Switch,
    /// Tout ce qui se branche au bout : serveurs, stockage, postes, bornes, téléphones.
    Host,
}

/// L'étage d'un type d'équipement. Un type inconnu se branche au bout.
pub fn role(kind: &str) -> Role {
    let kind = kyf_catalog::find_or_generic(kind);
    match kind.key {
        "cpe" | "modem" | "routeur" | "pare-feu" | "sd-wan" | "cato-socket" | "passerelle-vpn"
        | "repartiteur" => Role::Edge,
        "switch-coeur" => Role::Core,
        "switch" | "switch-non-administrable" | "switch-distribution" | "equipement-reseau" => Role::Switch,
        _ if kind.category == "contexte" => Role::Outside,
        _ => Role::Host,
    }
}

/// Sa place dans son étage, de gauche à droite : les serveurs, leur stockage, les postes, les bornes, les téléphones, puis le reste.
fn order(kind: &str) -> u8 {
    let kind = kyf_catalog::find_or_generic(kind);
    match kind.key {
        "cpe" | "modem" | "switch-distribution" => 0,
        "routeur" | "sd-wan" | "cato-socket" => 1,
        "pare-feu" | "passerelle-vpn" => 2,
        "repartiteur" => 3,
        "pc" | "portable" | "client-leger" => 6,
        "point-acces" => 7,
        "telephone-ip" | "mobile" => 8,
        _ => match kind.category {
            "serveurs" => 4,
            "stockage" => 5,
            "infrastructure" => 10,
            "terminaux" => 9,
            _ => 3,
        },
    }
}

/// Ce qu'occupe un équipement autour de son centre, avec son nom et son adresse. Toutes les valeurs sont positives.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Foot {
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
}

impl Foot {
    /// Le nom est gardé là où il se pose d'abord : à droite pour un équipement réseau, et si `aside`, dessous pour les autres. Il prend la
    /// place qu'il a à ce zoom.
    fn of(device: &Device, address: Option<&str>, aside: bool, zoom: f64) -> Self {
        let kind = kyf_catalog::find_or_generic(&device.kind);
        let half = side(device.size) / 2.0;
        let width = |text: &str, face, size| match text.trim() {
            "" => 0.0,
            text => Line::new(text, face, size, Token::Text).width() * text_size(size, zoom) / zoom,
        };
        let widths = [
            width(&device.name, Face::Strong, NAME_SIZE),
            width(address.unwrap_or_default(), Face::Mono, TEXT_SIZE),
        ];
        let lines = widths.iter().filter(|width| **width > 0.0).count() as f64;
        let most = widths[0].max(widths[1]);
        let widest = WIDEST_NAME * NAMED_AT / zoom;
        let cut = f64::from(u8::from(most > widest));
        let most = most.min(widest);
        if aside || (matches!(kind.category, "reseau" | "contexte") && !kind.name_below) {
            Self {
                left: half,
                right: half + if most > 0.0 { GAP + most } else { 0.0 },
                top: half,
                bottom: half,
            }
        } else {
            Self {
                left: half.max(most / 2.0),
                right: half.max(most / 2.0),
                top: half,
                bottom: half
                    + if lines > 0.0 {
                        GAP + (lines + cut) * TEXT_LINE
                    } else {
                        0.0
                    },
            }
        }
    }

    /// Le même, avec cette zone du plan.
    fn around(self, device: &Device, zone: &Rect) -> Self {
        let at = device.position;
        let own = Self {
            left: at.x - zone.min.x,
            right: zone.max.x - at.x,
            top: at.y - zone.min.y,
            bottom: zone.max.y - at.y,
        };
        self.with(own, 0.0, 0.0)
    }

    /// De quoi contenir les deux, autour du même centre.
    fn with(self, other: Self, x: f64, y: f64) -> Self {
        Self {
            left: self.left.max(other.left - x),
            right: self.right.max(other.right + x),
            top: self.top.max(other.top - y),
            bottom: self.bottom.max(other.bottom + y),
        }
    }
}

/// Des équipements rangés ensemble, autour de leur propre origine.
#[derive(Clone, Debug, Default)]
struct Tile {
    /// Chacun, par son numéro dans le graphe.
    places: Vec<(usize, Point)>,
    /// Ce qu'ils occupent, noms compris.
    foot: Foot,
}

impl Tile {
    fn width(&self) -> f64 {
        self.foot.left + self.foot.right
    }

    fn height(&self) -> f64 {
        self.foot.top + self.foot.bottom
    }

    /// Ajoute les équipements d'un autre, décalés.
    fn take(&mut self, other: &Self, x: f64, y: f64) {
        self.foot = if self.places.is_empty() {
            Foot {
                left: other.foot.left - x,
                right: other.foot.right + x,
                top: other.foot.top - y,
                bottom: other.foot.bottom + y,
            }
        } else {
            self.foot.with(other.foot, x, y)
        };
        let places = other.places.iter();
        self.places
            .extend(places.map(|(node, at)| (*node, Point::new(at.x + x, at.y + y))));
    }
}

/// Au pas de la grille, jamais moins.
fn up(value: f64, step: f64) -> f64 {
    (value / step).ceil() * step
}

/// Au pas de la grille, au plus près.
fn snap(value: f64) -> f64 {
    (value / GRID).round() * GRID
}

/// Pose une suite au plus près de ce que chacun veut (une place et son poids), sans changer l'ordre. `apart` : ce que celui de ce rang
/// garde avec le précédent, un multiple du pas. C'est une régression isotone : la meilleure réponse, en un seul passage.
fn spread(want: &[(f64, f64)], apart: impl Fn(usize) -> f64) -> Vec<f64> {
    let mut shift = 0.0;
    let mut shifts = Vec::with_capacity(want.len());
    // La somme des envies, leur poids, et combien sont ensemble.
    let mut blocks: Vec<(f64, f64, usize)> = Vec::new();
    for (rank, (place, weight)) in want.iter().enumerate() {
        if rank > 0 {
            shift += apart(rank);
        }
        shifts.push(shift);
        let mut block = ((place - shift) * weight, *weight, 1);
        while let Some((sum, weight, count)) = blocks.last().copied() {
            if sum / weight < block.0 / block.1 {
                break;
            }
            block = (sum + block.0, weight + block.1, count + block.2);
            blocks.pop();
        }
        blocks.push(block);
    }
    // Les écarts sont des multiples du pas : arrondir un morceau entier n'en serre aucun.
    let bases = blocks.into_iter();
    let bases = bases.flat_map(|(sum, weight, count)| std::iter::repeat_n(snap(sum / weight), count));
    bases.zip(shifts).map(|(base, shift)| base + shift).collect()
}

/// Combien un plan se lit mal : ce qu'il faut reculer pour le voir en entier, sur un écran une fois et demie plus large que haut. Sous
/// `SMALL`, il se lit d'un coup d'œil, et sa forme ne compte pas.
fn glance(width: f64, height: f64) -> f64 {
    const SMALL: f64 = 1_250.0;
    (width / 1.6).max(height).max(SMALL)
}

/// Ce que l'on laisse en place, en plus des verrouillés. Le reste se range à part, et se pose à côté.
#[derive(Clone, Debug, Default)]
pub struct Held<'a> {
    /// Des zones, avec les équipements qu'elles contiennent : [`by_role`] ne pose rien dessus.
    pub areas: Vec<&'a Area>,
    /// D'autres équipements.
    pub devices: HashSet<&'a ObjectId>,
    /// Celles où plus rien ne bouge, même si un nom en sort : grandir en couvrirait une autre.
    pub frozen: Vec<&'a Area>,
    /// Ce qu'occupe chacun autour de son centre, tel que dessiné : voir [`occupied`]. Vide : on le devine.
    pub rooms: &'a [Rect],
}

/// De nouvelles places.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Places {
    /// Ceux qui bougent, et où.
    pub devices: Vec<(ObjectId, Position)>,
    /// Le cadre de chaque zone qui suit ce qu'elle contient, qu'il change ou non, par son rang dans [`Document::areas`].
    pub areas: Vec<(usize, Rect)>,
}

/// Ce qu'occupe chaque équipement avec son nom et son adresse, sans signe ni renvoi. `aside` : tous les noms sont à droite. Un renvoi qui
/// part vers le bas prend la place du nom : celui-ci va alors à droite aussi.
fn named(document: &Document, texts: &Texts, rooms: &[exits::Room], aside: bool, zoom: f64) -> Vec<Foot> {
    let falls: HashSet<usize> = rooms
        .iter()
        .filter(|room| room.down.is_some())
        .map(|room| room.device)
        .collect();
    let address = |rank: usize| texts.addresses.get(rank).and_then(Option::as_deref);
    let devices = document.devices().iter().enumerate();
    devices
        .map(|(rank, device)| Foot::of(device, address(rank), aside || falls.contains(&rank), zoom))
        .collect()
}

/// Ce qui est demandé : un document d'une seule page, et ceux qui bougent.
#[derive(Clone)]
struct Scope<'a> {
    document: &'a Document,
    /// Vrai pour chaque équipement à ranger, verrouillé ou non. Ce que l'on laisse en place n'en est pas.
    chosen: Vec<bool>,
    /// Vrai pour ceux dont la demande parle, même laissés en place.
    aimed: Vec<bool>,
    /// Vrai pour ceux qui reculent s'il faut de la place à une zone : ce que l'on range, et ce que l'on laisse en place, qui ne se dérange
    /// que pour cela.
    yields: Vec<bool>,
    /// Vrai si tout le schéma est rangé.
    is_whole: bool,
    feet: Vec<Foot>,
    /// Les mêmes, avec leur nom à droite.
    aside: Vec<Foot>,
    /// Ce qu'occupera chacun autour de son centre, à peu près, au zoom où les zones se règlent. Vide s'il n'y en a pas.
    guess: Vec<Rect>,
    /// Les zones laissées en place.
    walls: Vec<Rect>,
    /// Voir [`Held::rooms`].
    rooms: &'a [Rect],
    /// Voir [`Held::frozen`].
    frozen: Vec<&'a Area>,
}

impl<'a> Scope<'a> {
    fn new(document: &'a Document, texts: &Texts, chosen: &[ObjectId], held: &Held<'a>) -> Self {
        let wanted: HashSet<&ObjectId> = chosen.iter().collect();
        let devices = document.devices().iter();
        let aimed = devices.clone();
        let aimed = aimed.map(|device| wanted.is_empty() || wanted.contains(&device.id));
        let aimed: Vec<bool> = aimed.collect();
        let chosen: Vec<bool> = devices
            .clone()
            .zip(&aimed)
            .map(|(device, is_aimed)| {
                *is_aimed
                    && !held.devices.contains(&device.id)
                    && !held.areas.iter().any(|area| area.holds(device.position))
            })
            .collect();
        let yields = devices.clone().zip(&aimed).map(|(device, is_aimed)| {
            let is_stuck = |area: &&Area| area.locked && area.holds(device.position);
            let is_frozen = held.frozen.iter().any(|area| area.holds(device.position));
            *is_aimed && !device.locked && !is_frozen && !held.areas.iter().any(is_stuck)
        });
        let yields = yields.collect();
        let walls = held.areas.iter().map(|area| {
            let (at, x, y) = (area.position, area.size.width / 2.0, area.size.height / 2.0);
            Rect {
                min: Point::new(at.x - x, at.y - y),
                max: Point::new(at.x + x, at.y + y),
            }
        });
        let rooms = exits::rooms(document, texts);
        let feet = |aside: bool, zoom: f64| {
            let mut feet = named(document, texts, &rooms, aside, zoom);
            for room in &rooms {
                for zone in [&room.up, &room.down].into_iter().flatten() {
                    feet[room.device] = feet[room.device].around(&document.devices()[room.device], zone);
                }
            }
            feet
        };
        Self {
            document,
            is_whole: chosen.iter().all(|chosen| *chosen),
            chosen,
            aimed,
            yields,
            feet: feet(false, NAMED_AT),
            aside: feet(true, NAMED_AT),
            guess: if document.areas().is_empty() {
                Vec::new()
            } else {
                let feet = feet(false, TIDY_FROM).into_iter();
                feet.map(|foot| place::area(foot, Point::default(), 0.0))
                    .collect()
            },
            walls: walls.collect(),
            rooms: held.rooms,
            frozen: held.frozen.clone(),
        }
    }

    /// Ce qu'occupe celui-ci, posé là, avec ce qui s'écrit autour de lui.
    fn room(&self, rank: usize, at: Point) -> Option<Rect> {
        match self.rooms.get(rank) {
            Some(room) => Some(zones::shifted(room, at.x, at.y)),
            None => Some(place::area(*self.feet.get(rank)?, at, 0.0)),
        }
    }

    /// Ce qu'il lui faut de libre, posé là, avec cet air autour.
    fn area(&self, rank: usize, at: Point, air: f64) -> Rect {
        let area = place::area(self.feet[rank], at, air);
        match self.rooms.get(rank) {
            Some(room) => area.union(&zones::shifted(room, at.x, at.y).expand(air)),
            None => area,
        }
    }

    /// Les places trouvées, et le cadre des zones qui les suivent. S'il y a des zones, tous ont une place.
    fn placed(&self, places: &[Option<Point>]) -> Places {
        let devices = self.moved(places);
        if self.document.areas().is_empty() {
            return Places {
                devices,
                areas: Vec::new(),
            };
        }
        Places {
            devices,
            areas: zones::Zones::new(self).following(places),
        }
    }

    /// Les mêmes, avec ceux qui restent où ils sont.
    fn everywhere(&self, places: &[Option<Point>]) -> Vec<Option<Point>> {
        let places = places.iter().enumerate();
        let places = places.map(|(rank, place)| {
            let own = place::point(self.device(rank).position);
            Some(place.filter(|_| self.moves(rank)).unwrap_or(own))
        });
        places.collect()
    }

    fn device(&self, rank: usize) -> &'a Device {
        &self.document.devices()[rank]
    }

    /// Vrai pour un équipement qui peut bouger.
    fn moves(&self, rank: usize) -> bool {
        self.chosen[rank] && !self.device(rank).locked
    }

    /// Ceux qui ont vraiment bougé, dans l'ordre du document. Une place s'arrondit au millionième, comme à la lecture d'un fichier.
    fn moved(&self, places: &[Option<Point>]) -> Vec<(ObjectId, Position)> {
        let exact = |place: f64| ((place * 1e6).round() / 1e6).clamp(-MAX_COORDINATE, MAX_COORDINATE) + 0.0;
        let all = places.iter().enumerate();
        all.filter(|(rank, _)| self.moves(*rank) || self.yields[*rank])
            .filter_map(|(rank, place)| {
                let (device, place) = (self.device(rank), (*place)?);
                let place = Position {
                    x: exact(place.x),
                    y: exact(place.y),
                };
                (place != device.position).then(|| (device.id.clone(), place))
            })
            .collect()
    }
}

/// Vrai s'il faut s'arrêter là.
fn is_stopped(stop: &AtomicBool) -> bool {
    stop.load(Ordering::Relaxed)
}

/// Range un schéma par rôle, du haut vers le bas, et rend la nouvelle place de ce qui bouge. Sans rien de choisi, tout se range. Un
/// équipement verrouillé garde sa place, et les autres se posent autour de lui. `held` : ce que l'on laisse en place aussi.
///
/// `document` n'a qu'une page : voir [`Document::on_page`]. `None` : `stop` est passé à vrai avant la fin.
pub fn by_role(
    document: &Document,
    texts: &Texts,
    chosen: &[ObjectId],
    held: &Held,
    stop: &AtomicBool,
) -> Option<Places> {
    let mut scope = Scope::new(document, texts, chosen, held);
    if !held.areas.is_empty() {
        // Une zone laissée en place peut grandir autour de ses noms : rien ne se pose là non plus.
        scope.walls = zones::Zones::new(&scope).walls(held);
    }
    let graph = graph::Graph::new(&scope);
    if document.areas().is_empty() {
        let tile = sites::page(&graph, 1.0, stop)?;
        let places = place::settle(&scope, &graph, &tile, &[], stop)?;
        return Some(scope.placed(&places));
    }
    let zones = zones::Zones::new(&scope);
    let places = zones.arrange(&scope.chosen, stop)?;
    let frames = zones.apart(&places);
    let nodes = graph.nodes.iter().enumerate();
    let nodes = nodes.filter_map(|(node, one)| Some((node, places[one.rank]?)));
    let tile = Tile {
        places: nodes.collect(),
        foot: Foot::default(),
    };
    let places = place::settle(&scope, &graph, &tile, &frames, stop)?;
    // Un verrouillé, ou ce que l'on n'a pas choisi, peut encore gêner.
    let mut places = scope.everywhere(&places);
    zones.part(&mut places, |rank| !scope.yields[rank], true, stop)?;
    Some(scope.placed(&places))
}
