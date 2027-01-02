//! Les relations : un arc par relation, entre deux équipements, et la place de son mot.
//!
//! Un arc évite les autres équipements et s'arrête avant les noms de ses deux bouts. Son mot passe après tout le reste : il ne touche ni
//! dessin, ni nom, ni adresse, ni étiquette, à aucun zoom ; sans place, il ne s'écrit pas, et l'arc reste. Le travail est borné, quel que
//! soit le document.

pub mod words;

#[cfg(test)]
mod tests;

use crate::grid::Grid;
use crate::placement::{Board, Labels, Speaker, Texts, touch};
use kyf_model::{Document, ObjectId, Relation as Own};
use kyf_scene::font::{self, Face};
use kyf_scene::label::{Label, Line, Owner, Side, TEXT_SIZE};
use kyf_scene::relation::{Relation, STEPS, WORDS_FROM};
use kyf_scene::{Point, Rect, Token};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Objets et cases lus, au plus, pour courber les arcs ; puis pour placer les mots. Ensuite, un arc prend sa courbure habituelle, et un mot
/// ne s'écrit pas.
const MAX_WORK: [usize; 2] = [4_000_000, 6_000_000];
/// De combien le milieu de l'arc s'écarte du droit chemin, en part de sa longueur ; puis au moins, et au plus.
const BOW: (f64, f64, f64) = (0.09, 14.0, 36.0);
/// Les écarts essayés ensuite, pour éviter un équipement.
const MORE: [f64; 4] = [1.0, 1.9, 3.0, 4.5];
/// Morceaux d'un arc, pour voir ce qu'il traverse.
const PIECES: usize = 12;
/// Ce qui reste libre entre un dessin et le bout de l'arc, dans l'unité du plan ; puis entre un nom et lui, en pixels d'écran.
const CLEAR: (f64, f64) = (6.0, 3.0);
/// Pas de la recherche de ce bout, en part de l'arc.
const NOTCHES: usize = 64;
/// Un arc n'est jamais coupé au-delà, à chaque bout : il en reste toujours un peu.
const MOST_CUT: f64 = 0.45;
/// Les zooms où un mot essaie de s'écrire.
const WORD_STEPS: [f64; 6] = [WORDS_FROM, 0.7, 0.85, 1.0, 1.5, 2.2];
/// Zoom à partir duquel il peut passer sur un câble, faute de mieux.
const OVER_CABLES: f64 = 1.0;
/// Où il essaie de se poser, en part de ce qui se voit de l'arc.
const SPOTS: [f64; 7] = [0.5, 0.4, 0.6, 0.3, 0.7, 0.22, 0.78];
/// Ce qui doit se voir de l'arc de chaque côté de son mot, en pixels d'écran : on sait alors d'où il part et où il va.
const AROUND: f64 = 12.0;
/// Largeur d'un mot, au plus, pour une taille de 1 : une trentaine de lettres.
const WIDEST: f64 = 16.0;
/// Mots d'un choix placés à la demande, au plus, et lectures pour cela : il y en a à chaque cran de zoom.
const MOST_NOW: (usize, usize) = (200, 400_000);
/// Cases par côté de la grille des mots, au plus.
const CELLS: f64 = 256.0;
/// Ce que dit une relation dont la sorte ne se connaît pas.
const UNKNOWN: &str = "sorte inconnue";

/// Les relations de cette page entre deux mêmes équipements.
struct Pair {
    /// Les rangs des équipements, le plus petit d'abord.
    ends: [usize; 2],
    relations: Vec<usize>,
}

/// Par paire, dans l'ordre où le document les dit. Une relation d'un équipement avec lui-même ne se dessine pas.
fn pairs(document: &Document) -> Vec<Pair> {
    let mut known: HashMap<[usize; 2], usize> = HashMap::new();
    let mut pairs: Vec<Pair> = Vec::new();
    for (rank, own) in document.relations().iter().enumerate() {
        let (Some(a), Some(b)) = (document.rank(&own.a), document.rank(&own.b)) else {
            continue;
        };
        if a == b {
            continue;
        }
        let ends = [a.min(b), a.max(b)];
        let at = *known.entry(ends).or_insert_with(|| {
            pairs.push(Pair {
                ends,
                relations: Vec::new(),
            });
            pairs.len() - 1
        });
        if let Some(pair) = pairs.get_mut(at) {
            pair.relations.push(rank);
        }
    }
    pairs
}

/// Les relations de cette page qui ont leur propre arc, et donc leur nom écrit si la place ne manque pas. Trois ou plus entre deux mêmes
/// équipements n'en font qu'un, qui ne dit que leur nombre.
pub fn named(document: &Document) -> Vec<usize> {
    let pairs = pairs(document).into_iter();
    let pairs = pairs.filter(|pair| pair.relations.len() <= APART);
    pairs.flat_map(|pair| pair.relations).collect()
}

/// Ce qu'un arc montre : ses relations, ses deux bouts dans l'ordre, et ses flèches.
struct Drawn {
    relations: Arc<[usize]>,
    ends: [usize; 2],
    arrows: [bool; 2],
    /// De quel côté il se courbe : 1 ou -1. `None` : du côté qui le gêne le moins.
    side: Option<f64>,
}

/// Combien de relations entre deux mêmes équipements se dessinent à part.
const APART: usize = 2;

fn arcs(document: &Document, pair: &Pair, newer: &HashSet<ObjectId>) -> Vec<Drawn> {
    let all = document.relations();
    let along = |own: &Own| document.rank(&own.a) == Some(pair.ends[0]);
    let has_arrow = |own: &Own| !own.kind.is_mutual() && !newer.contains(&own.id);
    if pair.relations.len() > APART {
        // Une flèche vers chaque équipement où l'une d'elles mène.
        let leads = |to_last: bool| {
            let mut own = pair.relations.iter().filter_map(|rank| all.get(*rank));
            own.any(|own| has_arrow(own) && along(own) == to_last)
        };
        return vec![Drawn {
            relations: Arc::from(&*pair.relations),
            ends: pair.ends,
            arrows: [leads(false), leads(true)],
            side: None,
        }];
    }
    let is_alone = pair.relations.len() == 1;
    let own = pair.relations.iter().enumerate();
    own.filter_map(|(order, rank)| {
        let own = all.get(*rank)?;
        let [first, last] = pair.ends;
        let ends = if along(own) { [first, last] } else { [last, first] };
        // Un côté chacune, quel que soit leur sens.
        let side = if order == 0 { 1.0 } else { -1.0 };
        Some(Drawn {
            relations: Arc::from([*rank]),
            ends,
            arrows: [false, has_arrow(own)],
            side: (!is_alone).then_some(side),
        })
    })
    .collect()
}

/// Ce que prennent un équipement et ses textes, à chaque zoom de [`STEPS`], et de plus loin.
type Zones = [Vec<Rect>; STEPS.len() + 1];

/// Les zones des équipements qui ont une relation.
fn zones(labels: &Labels, pairs: &[Pair]) -> HashMap<usize, Zones> {
    let mut all: HashMap<usize, Zones> = HashMap::new();
    for device in pairs.iter().flat_map(|pair| pair.ends) {
        all.entry(device).or_insert_with(|| {
            let body = labels.board().body(device).expand(CLEAR.0);
            std::array::from_fn(|_| vec![body])
        });
    }
    for (speaker, label) in labels.placed() {
        let Speaker::Device(device) = speaker else {
            continue;
        };
        let Some(own) = all.get_mut(&device) else { continue };
        let nexts = STEPS.into_iter().skip(1).chain([f64::INFINITY]);
        for ((from, next), zones) in STEPS.into_iter().zip(nexts).zip(own.iter_mut().skip(1)) {
            if label.from < next && label.until > from {
                let zoom = label.from.max(from);
                zones.push(label.zone(zoom).expand(CLEAR.1 / zoom));
            }
        }
    }
    all
}

fn gap(a: Point, b: Point) -> f64 {
    (b.x - a.x).hypot(b.y - a.y)
}

/// Le point qui courbe un arc entre ces deux centres, son milieu écarté de `bow` du droit chemin : vers le haut d'abord, puis à droite.
fn bent(a: Point, b: Point, bow: f64) -> Point {
    let length = gap(a, b).max(f64::EPSILON);
    let (x, y) = ((b.y - a.y) / length, (a.x - b.x) / length);
    let (x, y) = if y > 0.0 || y == 0.0 && x < 0.0 {
        (-x, -y)
    } else {
        (x, y)
    };
    Point::new(
        f64::midpoint(a.x, b.x) + 2.0 * bow * x,
        f64::midpoint(a.y, b.y) + 2.0 * bow * y,
    )
}

/// Celui qui fait passer l'arc par ce point, en son milieu.
fn through(a: Point, b: Point, by: Point) -> Point {
    Point::new(
        2.0 * by.x - f64::midpoint(a.x, b.x),
        2.0 * by.y - f64::midpoint(a.y, b.y),
    )
}

/// Trace les relations du document, et place leurs mots. `labels` : les textes déjà posés. `taken` : les notes et les titres des zones, dans
/// le plan. Aucun mot ne s'y écrit.
pub(crate) fn place(
    document: &Document,
    labels: &mut Labels,
    texts: &Texts,
    taken: Vec<Rect>,
) -> Vec<Relation> {
    if document.relations().is_empty() {
        return Vec::new();
    }
    let pairs = pairs(document);
    let zones = zones(labels, &pairs);
    let board = labels.board_mut();
    let drawn: Vec<Drawn> = pairs
        .iter()
        .flat_map(|pair| arcs(document, pair, &texts.newer))
        .collect();
    let mut all: Vec<Relation> = board.within(MAX_WORK[0], |board| {
        let drawn = drawn.into_iter();
        drawn
            .filter_map(|drawn| traced(document, drawn, &zones, board))
            .collect()
    });
    all.sort_by_key(|own| own.relations.first().copied());
    if texts.cables {
        board.within(MAX_WORK[1], |board| {
            write(document, &texts.newer, &mut all, (board, taken))
        });
    }
    ground(labels, &mut all);
    all
}

fn traced(
    document: &Document,
    drawn: Drawn,
    zones: &HashMap<usize, Zones>,
    board: &mut Board,
) -> Option<Relation> {
    let center = |rank: usize| {
        let at = document.devices().get(rank)?.position;
        Some(Point::new(at.x, at.y))
    };
    let centers = [center(drawn.ends[0])?, center(drawn.ends[1])?];
    let [a, b] = centers;
    let mut own = Relation {
        relations: drawn.relations,
        ends: drawn.ends,
        centers,
        bend: a,
        stops: [[0.0, 1.0]; STEPS.len() + 1],
        arrows: drawn.arrows,
        word: None,
    };
    let alone = match &*own.relations {
        [rank] => document.relations().get(*rank),
        _ => None,
    };
    let fixed = alone.and_then(|own| own.waypoints.get(own.waypoints.len() / 2));
    own.bend = match fixed {
        Some(by) => through(a, b, Point::new(by.x, by.y)),
        None => best(&mut own, drawn.side, board),
    };
    for (step, stop) in own.stops.into_iter().enumerate() {
        let inside = |end: usize, share: f64| {
            let at = own.at(share);
            let zones = zones.get(&own.ends[end]).and_then(|own| own.get(step));
            zones.is_some_and(|zones| zones.iter().any(|zone| zone.contains(at)))
        };
        let notch = |notch: usize| notch as f64 / NOTCHES as f64;
        let most = (MOST_CUT * NOTCHES as f64) as usize;
        // Le dernier point encore caché, en partant du centre.
        let hidden = |end: usize| {
            let share = |at: usize| if end == 0 { notch(at) } else { 1.0 - notch(at) };
            let last = (0..=most).rev().find(|at| inside(end, share(*at)));
            last.map_or(stop[end], |at| share((at + 1).min(most)))
        };
        let cut = [hidden(0), hidden(1)];
        if let Some(own) = own.stops.get_mut(step) {
            *own = cut;
        }
    }
    Some(own)
}

/// La plus petite courbure qui ne passe sur aucun autre équipement ; sinon celle qui en touche le moins.
fn best(own: &mut Relation, side: Option<f64>, board: &mut Board) -> Point {
    let [a, b] = own.centers;
    let bow = (gap(a, b) * BOW.0).clamp(BOW.1, BOW.2);
    let sides: &[f64] = match side {
        Some(side) if side < 0.0 => &[-1.0],
        Some(_) => &[1.0],
        None => &[1.0, -1.0],
    };
    let mut found: Option<(usize, Point)> = None;
    for more in MORE {
        for side in sides {
            let bend = bent(a, b, side * bow * more);
            if !board.has_time() {
                return found.map_or(bend, |(_, bend)| bend);
            }
            own.bend = bend;
            let mut hit = 0;
            let mut from = a;
            for piece in 1..=PIECES {
                let to = own.at(piece as f64 / PIECES as f64);
                hit += board.bodies_under(from, to, own.ends);
                from = to;
            }
            if hit == 0 {
                return bend;
            }
            if found.is_none_or(|(least, _)| hit < least) {
                found = Some((hit, bend));
            }
        }
    }
    found.map_or(own.bend, |(_, bend)| bend)
}

/// Ce qu'écrit un arc, dans cette police. L'état n'est jamais coupé : sans lui, « prévu » se lirait « en service ».
fn line(document: &Document, newer: &HashSet<ObjectId>, own: &Relation, face: Face) -> Option<Line> {
    let written = |text: &str| Line::new(text, face, TEXT_SIZE, Token::Text);
    let [rank] = &*own.relations else {
        return Some(written(&format!("{} relations", own.relations.len())));
    };
    let relation = document.relations().get(*rank)?;
    let status = words::status(relation.status).map_or_else(String::new, |status| format!(", {status}"));
    let room = WIDEST - font::width(face, &status);
    let head = if newer.contains(&relation.id) && relation.name.trim().is_empty() {
        UNKNOWN.to_owned()
    } else {
        words::head(relation)
    };
    let head = Line::shortened(&head, face, TEXT_SIZE, Token::Text, room);
    Some(written(&format!("{}{status}", head.text())))
}

/// Le fond de chaque mot est celui des zones où il est, comme un nom.
fn ground(labels: &mut Labels, all: &mut [Relation]) {
    for word in all.iter_mut().filter_map(|own| own.word.as_mut()) {
        word.ground = labels.under(word);
    }
}

/// Donne un mot à chaque arc qui a la place du sien, du plus loin au plus près : ce qui est écrit reste.
fn write(
    document: &Document,
    newer: &HashSet<ObjectId>,
    all: &mut [Relation],
    (board, taken): (&mut Board, Vec<Rect>),
) {
    let mut waiting: Vec<(usize, Line, Line)> = all
        .iter()
        .enumerate()
        .filter_map(|(rank, own)| {
            // Choisi, son équipement l'écrit plus gras : il lui faut déjà cette place.
            let widest = line(document, newer, own, Face::Strong)?;
            Some((rank, line(document, newer, own, Face::Regular)?, widest))
        })
        .collect();
    let area = all
        .iter()
        .map(Relation::bounds)
        .reduce(|all, one| all.union(&one));
    let Some(area) = area else { return };
    let Some(mut taken) = Taken::new(all, taken) else {
        return;
    };
    // Les mots posés. Les étiquettes du plan n'en savent rien : ce que l'on survole les couvre.
    let (mut words, mut grid): (Vec<Label>, _) = (Vec::new(), Grid::new(&area, CELLS));
    for zoom in WORD_STEPS {
        waiting.retain(|(rank, line, widest)| {
            let Some(own) = all.get_mut(*rank).filter(|_| board.has_time()) else {
                return true;
            };
            let [start, end] = own.shown(zoom);
            let over: &[bool] = if zoom < OVER_CABLES {
                &[false]
            } else {
                &[false, true]
            };
            for over in over {
                for spot in SPOTS {
                    let at = own.at(start + (end - start) * spot);
                    let word = written(at, widest, zoom);
                    let zone = word.zone(zoom);
                    if shows_around(own, &zone, zoom)
                        && taken.is_free(&zone)
                        && !board.on_any_device(&zone, zoom)
                        && (*over || !board.on_cable(&zone, zoom))
                        && !board.on_label(&word, usize::MAX)
                        && !is_taken(&words, &mut grid, &word)
                    {
                        grid.add(&zone);
                        words.push(word);
                        own.word = Some(written(at, line, zoom));
                        return false;
                    }
                }
            }
            true
        });
    }
}

/// Vrai si ce mot en touche un autre, à l'un des zooms où les deux s'écrivent.
fn is_taken(words: &[Label], grid: &mut Grid, word: &Label) -> bool {
    let mut hit = false;
    grid.visit(&word.zone(word.from).expand(1.0 / word.from), |rank| {
        hit = words.get(rank).is_some_and(|other| touch(word, other));
        !hit
    });
    hit
}

/// Un mot posé au milieu de ce point, à partir de ce zoom.
fn written(at: Point, line: &Line, zoom: f64) -> Label {
    Label::beside(
        Owner::Cable,
        at,
        Side::Center,
        0.0,
        Arc::from([line.clone()]),
        zoom,
    )
}

/// Des places prises, rangées par case : un choix de mille équipements en a des milliers.
struct Taken {
    zones: Vec<Rect>,
    grid: Grid,
}

impl Taken {
    /// Celles-ci, autour de ces arcs. `None` s'il n'y a pas d'arc.
    fn new(own: &[Relation], zones: Vec<Rect>) -> Option<Self> {
        let area = own.iter().map(Relation::bounds);
        let area = area.reduce(|all, one| all.union(&one))?;
        let mut all = Self {
            zones: Vec::with_capacity(zones.len() + own.len()),
            grid: Grid::new(&area, CELLS / 4.0),
        };
        zones.into_iter().for_each(|zone| all.add(zone));
        Some(all)
    }

    fn add(&mut self, zone: Rect) {
        self.grid.add(&zone);
        self.zones.push(zone);
    }

    fn is_free(&mut self, zone: &Rect) -> bool {
        let mut is_free = true;
        self.grid.visit(zone, |rank| {
            is_free = self.zones.get(rank).is_none_or(|other| !other.intersects(zone));
            is_free
        });
        is_free
    }
}

/// Ce qu'écrivent, plus gras, les relations de ce qui est choisi. Un mot déjà placé reste où il est ; un autre cherche sa place pour ce zoom
/// seulement. `taken` : ce que le choix révèle, et les mots des autres relations, dans le plan.
pub fn strengthen(
    document: &Document,
    newer: &HashSet<ObjectId>,
    labels: &mut Labels,
    own: &mut [Relation],
    taken: Vec<Rect>,
    zoom: f64,
) {
    let Some(mut taken) = Taken::new(own, taken) else {
        return;
    };
    let mut waiting = Vec::new();
    for (rank, relation) in own.iter_mut().enumerate() {
        let Some(line) = line(document, newer, relation, Face::Strong) else {
            continue;
        };
        if let Some(word) = relation.word.take() {
            let word = written(word.anchor, &line, word.from);
            let zone = word.zone(zoom);
            if !word.shows(zoom) {
                relation.word = Some(word);
                continue;
            }
            if taken.is_free(&zone) {
                taken.add(zone);
                relation.word = Some(word);
                continue;
            }
        }
        waiting.push((rank, line));
    }
    if zoom < WORDS_FROM {
        ground(labels, own);
        return;
    }
    labels.board_mut().within(MOST_NOW.1, |board| {
        for (rank, line) in waiting.into_iter().take(MOST_NOW.0) {
            let Some(relation) = own.get_mut(rank).filter(|_| board.has_time()) else {
                return;
            };
            let [start, end] = relation.shown(zoom);
            let found = [false, true].into_iter().find_map(|over| {
                SPOTS.into_iter().find_map(|spot| {
                    let word = written(relation.at(start + (end - start) * spot), &line, zoom);
                    let zone = word.zone(zoom);
                    let is_free = taken.is_free(&zone)
                        && shows_around(relation, &zone, zoom)
                        && !board.on_any_device(&zone, zoom)
                        && (over || !board.on_cable(&zone, zoom))
                        && !board.on_written(&zone, zoom, |_, _| true);
                    is_free.then_some((word, zone))
                })
            });
            if let Some((word, zone)) = found {
                taken.add(zone);
                relation.word = Some(word);
            }
        }
    });
    ground(labels, own);
}

/// Vrai si l'arc se voit de chaque côté de cette zone, à ce zoom.
fn shows_around(own: &Relation, zone: &Rect, zoom: f64) -> bool {
    let (mut before, mut after) = (0.0, 0.0);
    let mut last: Option<(Point, bool)> = None;
    let mut is_past = false;
    for point in own.points(own.shown(zoom), zoom.max(1.0) * 4.0) {
        let is_in = zone.contains(point);
        is_past |= is_in;
        if let Some((from, was_in)) = last.filter(|_| !is_in) {
            let length = if was_in { 0.0 } else { gap(from, point) };
            *(if is_past { &mut after } else { &mut before }) += length;
        }
        last = Some((point, is_in));
    }
    before.min(after) * zoom >= AROUND
}
