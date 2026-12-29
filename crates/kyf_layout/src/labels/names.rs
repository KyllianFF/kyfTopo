//! Le nom d'un équipement, puis son adresse dessous.
//!
//! Son côté se choisit une fois, à 85 %, avec l'adresse entière : le nom ne saute donc jamais d'un côté à l'autre.

use super::board::Board;
use super::{ADDRESSES_FROM, DETAILS_FROM, STEPS, Texts};
use kyf_model::{Device, Document};
use kyf_scene::font::Face;
use kyf_scene::label::{Label, Line, NAME_SIZE, Owner, Side, TEXT_SIZE};
use kyf_scene::{Point, Rect, Token};
use std::cmp::Reverse;
use std::sync::Arc;

/// De quoi passer au-dessus ou au-dessous d'un câble qui part du milieu d'un équipement, dans l'unité du plan.
const ASIDE: f64 = 4.0;

/// Une place possible autour d'un équipement.
#[derive(Clone, Copy)]
struct Seat {
    side: Side,
    shift: f64,
}

/// À droite et à gauche, trois hauteurs : centrée, haute, basse.
const fn beside(side: Side) -> [Seat; 3] {
    [
        Seat { side, shift: 0.0 },
        Seat { side, shift: -1.0 },
        Seat { side, shift: 1.0 },
    ]
}
const BELOW: Seat = Seat {
    side: Side::Below,
    shift: 0.0,
};
const ABOVE: Seat = Seat {
    side: Side::Above,
    shift: 0.0,
};
const RIGHT: [Seat; 3] = beside(Side::Right);
const LEFT: [Seat; 3] = beside(Side::Left);
/// Réseau et contexte : le nom à côté, les câbles arrivent dessus et dessous.
const BESIDE_FIRST: [Seat; 8] = [
    RIGHT[0], LEFT[0], RIGHT[1], RIGHT[2], LEFT[1], LEFT[2], BELOW, ABOVE,
];
/// Les autres : au bout d'un câble qui vient d'en haut.
const BELOW_FIRST: [Seat; 8] = [
    BELOW, RIGHT[0], LEFT[0], RIGHT[1], RIGHT[2], LEFT[1], LEFT[2], ABOVE,
];

fn seats(device: &Device) -> &'static [Seat; 8] {
    let kind = kyf_catalog::find_or_generic(&device.kind);
    if matches!(kind.category, "reseau" | "contexte") && !kind.name_below {
        &BESIDE_FIRST
    } else {
        &BELOW_FIRST
    }
}

/// Ce qu'un équipement écrit.
struct Name {
    device: usize,
    /// Le nom seul.
    alone: Arc<[Line]>,
    /// Le nom sur deux lignes, s'il se coupe.
    split: Option<Arc<[Line]>>,
    /// Avec l'adresse sans son masque.
    short: Option<Arc<[Line]>>,
    /// Avec l'adresse entière.
    full: Option<Arc<[Line]>>,
    /// Sa place, une fois choisie.
    seat: Option<Seat>,
    /// Aucune place n'est libre de câbles : son fond en cache.
    covers: bool,
    /// Ses étiquettes posées, de la plus lointaine à la plus proche.
    placed: Vec<usize>,
}

impl Name {
    fn new(rank: usize, device: &Device, texts: &Texts) -> Option<Self> {
        let name = (!device.name.trim().is_empty())
            .then(|| Line::new(&device.name, Face::Strong, NAME_SIZE, Token::Text));
        let address = texts.addresses.get(rank).and_then(Option::as_deref);
        let address = address.map(str::trim).filter(|address| !address.is_empty());
        let block = |address: &str| {
            let line = Line::new(address, Face::Mono, TEXT_SIZE, Token::Second);
            name.iter().cloned().chain([line]).collect::<Arc<[Line]>>()
        };
        let short = address.map(|address| address.split_once('/').map_or(address, |(short, _)| short));
        if name.is_none() && address.is_none() {
            return None;
        }
        Some(Self {
            device: rank,
            split: name.as_ref().and_then(split),
            alone: name.iter().cloned().collect(),
            short: short.map(block),
            full: address.map(block),
            seat: None,
            covers: false,
            placed: Vec::new(),
        })
    }

    /// Le texte le plus complet : c'est avec lui que la place se choisit.
    fn whole(&self) -> &Arc<[Line]> {
        self.full.as_ref().unwrap_or(&self.alone)
    }

    fn label(&self, body: &Rect, center: Point, seat: Seat, lines: &Arc<[Line]>, from: f64) -> Label {
        let middle = f64::midpoint(body.min.y, body.max.y) + ASIDE * seat.shift;
        let anchor = match seat.side {
            Side::Right => Point::new(body.max.x, middle),
            Side::Left => Point::new(body.min.x, middle),
            Side::Below => Point::new(center.x, body.max.y),
            Side::Above => Point::new(center.x, body.min.y),
            Side::Center => center,
        };
        Label {
            owner: Owner::Device,
            anchor,
            side: seat.side,
            shift: seat.shift,
            lines: Arc::clone(lines),
            from,
            until: f64::INFINITY,
        }
    }
}

/// Coupe un nom en deux lignes, après un tiret ou un espace, là où la plus longue est la plus courte.
fn split(name: &Line) -> Option<Arc<[Line]>> {
    let text = name.text();
    let line = |text: &str| Line::new(text, Face::Strong, NAME_SIZE, Token::Text);
    text.char_indices()
        .filter(|(_, letter)| matches!(letter, '-' | ' '))
        .map(|(at, _)| text.split_at(at + 1))
        .filter(|(first, second)| !first.trim().is_empty() && !second.trim().is_empty())
        .map(|(first, second)| [line(first), line(second)])
        .min_by(|a, b| {
            let widest = |lines: &[Line; 2]| lines[0].width().max(lines[1].width());
            widest(a).total_cmp(&widest(b))
        })
        .map(Arc::from)
}

/// Place les noms et les adresses. Le résultat a une liste par équipement.
pub fn place(document: &Document, texts: &Texts, board: &mut Board) -> Vec<Vec<Label>> {
    let devices = document.devices();
    let center = |device: usize| {
        let place = devices[device].position;
        Point::new(place.x, place.y)
    };
    let mut names: Vec<Name> = devices
        .iter()
        .enumerate()
        .filter_map(|(rank, device)| Name::new(rank, device, texts))
        .collect();
    choose(document, &mut names, board);
    board.clear();

    // Les noms d'abord, à tous les paliers.
    for zoom in STEPS {
        for name in &mut names {
            if name.alone.is_empty() {
                continue;
            }
            let shown = name.placed.last().map(|number| board.label(*number).lines.len());
            let split = name.split.as_ref().filter(|_| zoom < ADDRESSES_FROM);
            let choices = match shown {
                None => [Some(&name.alone), split],
                Some(2) => [Some(&name.alone), None],
                Some(_) => continue,
            };
            let Some(seat) = name.seat else { continue };
            if !board.has_time() {
                continue;
            }
            let body = board.body(name.device);
            let label = choices.into_iter().flatten().find_map(|lines| {
                let label = name.label(&body, center(name.device), seat, lines, zoom);
                fits(board, &label, name).then_some(label)
            });
            if let Some(label) = label {
                put(board, name, label);
            }
        }
    }
    // Puis les adresses, qui évitent tous les noms.
    for zoom in STEPS.into_iter().filter(|zoom| *zoom >= ADDRESSES_FROM) {
        for name in &mut names {
            let lines = if zoom < DETAILS_FROM {
                &name.short
            } else {
                &name.full
            };
            let (Some(lines), Some(seat)) = (lines, name.seat) else {
                continue;
            };
            // Elle est déjà là, ou son nom attend encore.
            let last = name.placed.last().map(|number| board.label(*number));
            let waits = match last {
                Some(last) => last.from > zoom || last.lines == *lines,
                None => !name.alone.is_empty(),
            };
            if waits || !board.has_time() {
                continue;
            }
            let body = board.body(name.device);
            let label = name.label(&body, center(name.device), seat, lines, zoom);
            if fits(board, &label, name) {
                put(board, name, label);
            }
        }
    }

    let mut labels = vec![Vec::new(); devices.len()];
    for name in &names {
        labels[name.device] = name
            .placed
            .iter()
            .map(|number| board.label(*number).clone())
            .filter(|label| label.from < label.until)
            .collect();
    }
    labels
}

/// Vrai si une étiquette ne touche rien. Celle qui n'a aucune place libre de câbles en cache.
fn fits(board: &mut Board, label: &Label, name: &Name) -> bool {
    let zone = label.zone(label.from);
    !board.on_device(&zone, label.from, name.device)
        && !board.on_label(label, name.device)
        && (name.covers || !board.on_cable(&zone, label.from))
}

/// Pose une étiquette à la suite des autres de cet équipement.
fn put(board: &mut Board, name: &mut Name, label: Label) {
    if let Some(last) = name.placed.last() {
        board.end(*last, label.from);
    }
    name.placed.push(board.put(label, name.device));
}

/// Choisit la place de chaque nom, à 85 %. Les noms qui ont le moins de choix passent les premiers.
fn choose(document: &Document, names: &mut [Name], board: &mut Board) {
    let devices = document.devices();
    let mut cables = vec![0_usize; devices.len()];
    for link in document.links() {
        for end in [&link.a, &link.b] {
            if let Some(rank) = document.rank(&end.device) {
                cables[rank] += 1;
            }
        }
    }
    // Pour chaque nom, ce que chaque place toucherait : un équipement, ou tant de câbles.
    let mut free = Vec::with_capacity(names.len());
    let mut costs = Vec::with_capacity(names.len());
    for name in names.iter() {
        let cost = costs_at(board, devices, name, DETAILS_FROM);
        free.push(cost.iter().filter(|cost| **cost == Some(0)).count());
        costs.push(cost);
    }
    let mut order: Vec<usize> = (0..names.len()).collect();
    order.sort_by_key(|rank| (free[*rank], Reverse(cables[names[*rank].device]), *rank));

    // De plus en plus près, pour ceux qui ne tiennent nulle part à 85 %.
    for zoom in STEPS.into_iter().filter(|zoom| *zoom >= DETAILS_FROM) {
        for rank in &order {
            let name = &mut names[*rank];
            if name.seat.is_some() || !board.has_time() {
                continue;
            }
            let device = &devices[name.device];
            let body = board.body(name.device);
            let center = Point::new(device.position.x, device.position.y);
            let known = if zoom == DETAILS_FROM {
                costs[*rank]
            } else {
                costs_at(board, devices, name, zoom)
            };
            let mut choices: Vec<(usize, Seat)> = known
                .into_iter()
                .zip(seats(device))
                .filter_map(|(cost, seat)| Some((cost?, *seat)))
                .collect();
            // Le tri garde l'ordre des places quand elles se valent.
            choices.sort_by_key(|(cost, _)| *cost);
            let choice = choices.into_iter().find_map(|(cost, seat)| {
                let label = name.label(&body, center, seat, name.whole(), zoom);
                (!board.on_label(&label, name.device)).then_some((cost, seat, label))
            });
            if let Some((cost, seat, label)) = choice {
                board.put(label, name.device);
                name.seat = Some(seat);
                name.covers = cost > 0;
            }
        }
    }
}

/// Pour chaque place, combien de câbles ce nom cacherait ; `None` s'il toucherait un équipement.
fn costs_at(board: &mut Board, devices: &[Device], name: &Name, zoom: f64) -> [Option<usize>; 8] {
    let device = &devices[name.device];
    let center = Point::new(device.position.x, device.position.y);
    let body = board.body(name.device);
    let zones = seats(device).map(|seat| name.label(&body, center, seat, name.whole(), zoom).zone(zoom));
    let all = zones.iter().fold(body, |all, zone| all.union(zone));
    let around = board.around(&all, zoom, name.device);
    zones.map(|zone| around.cables(&zone))
}
