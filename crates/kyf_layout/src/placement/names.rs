//! Le nom d'un équipement, puis son adresse dessous.
//!
//! Son côté se choisit une fois, à 85 %, avec l'adresse entière : le nom ne saute donc jamais d'un côté à l'autre. À partir
//! de 55 %, il est à la place qu'il a avec son adresse, même si elle attend encore ; plus loin, il est seul et centré.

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
pub struct Name {
    device: usize,
    /// Son centre.
    center: Point,
    /// Ses places, dans l'ordre où elles s'essaient.
    seats: &'static [Seat; 8],
    /// Le nom entier, s'il a été coupé.
    entire: Option<Arc<str>>,
    /// Le nom seul.
    alone: Arc<[Line]>,
    /// Le nom sur deux lignes, s'il se coupe.
    split: Option<Arc<[Line]>>,
    /// L'adresse, si elle vient sous un nom : il lui garde sa place.
    address: Option<Line>,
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
        let line = |address: &str| Line::new(address, Face::Mono, TEXT_SIZE, Token::Second);
        let block = |address: &str| {
            let line = line(address);
            name.iter().cloned().chain([line]).collect::<Arc<[Line]>>()
        };
        let short = address.map(|address| address.split_once('/').map_or(address, |(short, _)| short));
        if name.is_none() && address.is_none() {
            return None;
        }
        Some(Self {
            device: rank,
            center: Point::new(device.position.x, device.position.y),
            seats: seats(device),
            entire: name
                .as_ref()
                .filter(|name| name.is_cut())
                .map(|_| Arc::from(device.name.trim())),
            split: name.as_ref().and_then(split),
            alone: name.iter().cloned().collect(),
            address: address.filter(|_| name.is_some()).map(line),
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

    /// Le texte le plus complet à ce zoom.
    fn whole_at(&self, zoom: f64) -> &Arc<[Line]> {
        let short = self.short.as_ref().filter(|_| zoom < DETAILS_FROM);
        short.unwrap_or_else(|| self.whole())
    }

    /// L'équipement.
    pub fn device(&self) -> usize {
        self.device
    }

    /// Ses étiquettes posées, de la plus lointaine à la plus proche.
    pub fn placed(&self) -> &[usize] {
        &self.placed
    }

    /// Ce qu'il écrit à ce zoom s'il a la place : du plus complet au plus court.
    fn wanted(&self, zoom: f64) -> impl Iterator<Item = &Arc<[Line]>> {
        let address = if zoom >= DETAILS_FROM {
            &self.full
        } else {
            &self.short
        };
        let address = address.as_ref().filter(|_| zoom >= ADDRESSES_FROM);
        let split = self.split.as_ref().filter(|_| zoom < ADDRESSES_FROM);
        let alone = Some(&self.alone).filter(|alone| !alone.is_empty());
        address.into_iter().chain(alone).chain(split)
    }

    /// Son texte, s'il ne s'écrit pas en entier à ce zoom, à une place qui ne touche ni équipement ni nom. `touches` :
    /// ce qui est déjà révélé ; `kept` : les étiquettes de câble qui restent. `always` : là où il gêne le moins, s'il n'y
    /// a de place nulle part. `held` : la place où il est déjà révélé ; il n'en change pas sans raison.
    pub fn reveal(
        &self,
        board: &mut Board,
        zoom: f64,
        always: bool,
        held: Option<(Side, f64)>,
        touches: impl Fn(&Rect) -> bool,
        kept: &[usize],
    ) -> Option<Label> {
        let body = board.body(self.device);
        let shown = self
            .placed
            .iter()
            .map(|number| board.label(*number))
            .find(|label| label.shows(zoom))
            .map(|label| Arc::clone(&label.lines));
        // À sa place habituelle d'abord.
        let held = held.filter(|_| shown.is_none());
        let held = held.map(|(side, shift)| Seat { side, shift });
        let places: Vec<Seat> = held
            .into_iter()
            .chain(self.seat)
            .chain(self.seats.iter().copied())
            .collect();
        // Là où il est déjà, même en moins complet, avant d'aller ailleurs : un nom écrit ne change pas de côté.
        let split = usize::from(!places.is_empty());
        let (first, others) = places.split_at(split);
        let others = if shown.is_some() { &[] } else { others };
        for places in [first, others] {
            for lines in self.wanted(zoom) {
                if shown.as_ref() == Some(lines) {
                    return None;
                }
                for seat in places {
                    let label = self.label(&body, *seat, lines, zoom);
                    let (zone, back) = (label.zone(zoom), label.area(zoom));
                    let free = !board.on_device(&zone, zoom, self.device)
                        && !touches(&back)
                        && !board.on_written(&back, zoom, |number, other| match other.owner {
                            Owner::Device => !self.placed.contains(&number),
                            Owner::Cable => kept.binary_search(&number).is_ok(),
                        });
                    if free {
                        return Some(label);
                    }
                }
            }
        }
        let lines = self.wanted(zoom).last().filter(|_| always && shown.is_none())?;
        let seat = places.first()?;
        Some(self.label(&body, *seat, lines, zoom))
    }

    /// Une étiquette à cette place, à partir de ce zoom. Le nom seul y garde celle de son adresse, s'il en montre une.
    fn label(&self, body: &Rect, seat: Seat, lines: &Arc<[Line]>, from: f64) -> Label {
        let waits = from >= ADDRESSES_FROM && Arc::ptr_eq(lines, &self.alone);
        let middle = f64::midpoint(body.min.y, body.max.y) + ASIDE * seat.shift;
        let anchor = match seat.side {
            Side::Right => Point::new(body.max.x, middle),
            Side::Left => Point::new(body.min.x, middle),
            Side::Below => Point::new(self.center.x, body.max.y),
            Side::Above => Point::new(self.center.x, body.min.y),
            Side::Center => self.center,
        };
        Label {
            full: self.entire.clone(),
            waiting: self.address.clone().filter(|_| waits),
            ..Label::beside(
                Owner::Device,
                anchor,
                seat.side,
                seat.shift,
                Arc::clone(lines),
                from,
            )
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

/// Place les noms et les adresses. Le résultat suit l'ordre des équipements ; `None` : il n'a rien à écrire.
pub fn place(document: &Document, texts: &Texts, board: &mut Board) -> Vec<Option<Name>> {
    let devices = document.devices();
    let mut names: Vec<Name> = devices
        .iter()
        .enumerate()
        .filter_map(|(rank, device)| Name::new(rank, device, texts))
        .collect();
    choose(document, &mut names, board);
    board.clear();

    // Les noms d'abord, à la place qu'ils ont avec leur adresse.
    for zoom in STEPS.into_iter().filter(|zoom| *zoom >= ADDRESSES_FROM) {
        for name in &mut names {
            let Some(seat) = name
                .seat
                .filter(|_| !name.alone.is_empty() && name.placed.is_empty())
            else {
                continue;
            };
            if !board.has_time() {
                continue;
            }
            let label = name.label(&board.body(name.device), seat, &name.alone, zoom);
            if fits(board, &label, name) {
                put(board, name, name.placed.len(), label);
            }
        }
    }
    // De plus loin, seuls, au même côté. Un nom vu de loin ne disparaît jamais de plus près : il faut qu'il soit là dès
    // 55 %.
    for zoom in STEPS.into_iter().filter(|zoom| *zoom < ADDRESSES_FROM) {
        for name in &mut names {
            let Some((near, far)) = name.placed.split_last() else {
                continue;
            };
            let choices = match far.last().map(|number| board.label(*number).lines.len()) {
                None => [Some(&name.alone), name.split.as_ref()],
                Some(2) => [Some(&name.alone), None],
                Some(_) => continue,
            };
            let Some(seat) = name.seat.filter(|_| board.label(*near).from == ADDRESSES_FROM) else {
                continue;
            };
            if !board.has_time() {
                continue;
            }
            let body = board.body(name.device);
            let label = choices.into_iter().flatten().find_map(|lines| {
                let label = Label {
                    until: ADDRESSES_FROM,
                    ..name.label(&body, seat, lines, zoom)
                };
                fits(board, &label, name).then_some(label)
            });
            if let Some(mut label) = label {
                let rank = name.placed.len() - 1;
                // Un nom sans adresse ne change pas à 55 % : une seule étiquette suffit.
                if name.address.is_none() && label.lines.len() == 1 {
                    label.until = f64::INFINITY;
                    board.end(name.placed.remove(rank), ADDRESSES_FROM);
                }
                put(board, name, rank, label);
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
            let label = name.label(&body, seat, lines, zoom);
            if fits(board, &label, name) {
                put(board, name, name.placed.len(), label);
            }
        }
    }

    let mut found: Vec<Option<Name>> = std::iter::repeat_with(|| None).take(devices.len()).collect();
    for name in names {
        let rank = name.device;
        found[rank] = Some(name);
    }
    found
}

/// Vrai si une étiquette ne touche rien. Celle qui n'a aucune place libre de câbles en cache.
fn fits(board: &mut Board, label: &Label, name: &Name) -> bool {
    let zone = label.zone(label.from);
    !board.on_device(&zone, label.from, name.device)
        && !board.on_label(label, name.device)
        && (name.covers || !board.on_cable(&zone, label.from))
}

/// Pose une étiquette de cet équipement à ce rang parmi les siennes : celle d'avant s'arrête là où elle commence.
fn put(board: &mut Board, name: &mut Name, rank: usize, label: Label) {
    if let Some(before) = rank.checked_sub(1).and_then(|before| name.placed.get(before)) {
        board.end(*before, label.from);
    }
    name.placed.insert(rank, board.put(label, name.device));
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
        let cost = costs_at(board, name, DETAILS_FROM);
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
            let body = board.body(name.device);
            let known = if zoom == DETAILS_FROM {
                costs[*rank]
            } else {
                costs_at(board, name, zoom)
            };
            // À égalité, une place libre aussi à 55 % : le nom et l'adresse s'y écrivent dès leur niveau.
            let early = costs_at(board, name, ADDRESSES_FROM);
            let mut choices: Vec<(usize, bool, Seat)> = known
                .into_iter()
                .zip(early)
                .zip(name.seats)
                .filter_map(|((cost, early), seat)| Some((cost?, early != Some(0), *seat)))
                .collect();
            // Le tri garde l'ordre des places quand elles se valent.
            choices.sort_by_key(|(cost, late, _)| (*cost, *late));
            let choice = choices.into_iter().find_map(|(cost, _, seat)| {
                let label = name.label(&body, seat, name.whole(), zoom);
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
fn costs_at(board: &mut Board, name: &Name, zoom: f64) -> [Option<usize>; 8] {
    let body = board.body(name.device);
    let zones = name
        .seats
        .map(|seat| name.label(&body, seat, name.whole_at(zoom), zoom).zone(zoom));
    let all = zones.iter().fold(body, |all, zone| all.union(zone));
    let around = board.around(&all, zoom, name.device);
    zones.map(|zone| around.cables(&zone))
}
