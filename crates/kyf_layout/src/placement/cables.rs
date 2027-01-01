//! Les VLAN sur les câbles, puis les ports et les débits à leurs bouts.
//!
//! La place d'un VLAN se choisit avec son texte entier, au premier zoom où il tient : le texte court, plus loin, est au
//! même endroit, et rien ne saute quand l'un remplace l'autre.

use super::along::{self, Spot};
use super::board::Board;
use super::curve::Cuts;
use super::{ADDRESSES_FROM, DETAILS_FROM, PORTS_FROM, STEPS, Speaker};
use crate::Layout;
use crate::cables::{CableGroup, GroupKind};
use crate::labels::{CableLabels, PortLabel, VlanLabel};
use kyf_model::CableShape;
use kyf_scene::font::Face;
use kyf_scene::label::{Frame, Label, Line, Owner, Row, Side, TEXT_SIZE};
use kyf_scene::{MAX_ZOOM, Point, Rect, Token};
use std::sync::Arc;

/// Lignes au bout de câbles parallèles, au plus ; les autres sont comptées.
const MAX_LINES: usize = 8;
/// Entre un équipement et une étiquette de son câble, en pixels d'écran.
const CLEAR: f64 = 6.0;
/// De part et d'autre du milieu d'une ellipse, dans l'unité du plan, et ce qui s'y ajoute en pixels d'écran.
const RING_ROOM: (f64, f64) = (6.0, 4.0);
/// Ce qu'un cadre dépasse du trait le plus loin de son faisceau, dans l'unité du plan.
const COVER: f64 = 4.0;
/// Au-delà de cette demi-largeur par cadre, une pile ne couvre plus tout son faisceau : elle ferait un pavé.
const MAX_COVER: f64 = 48.0;

/// Un cadre : ce qu'il dit de près, et de loin.
struct Framed {
    whole: Line,
    short: Line,
    frame: Frame,
    full: Option<Arc<str>>,
    speaker: Speaker,
}

/// Ce qui s'écrit au bout d'un câble.
struct Port {
    lines: Arc<[Line]>,
    full: Option<Arc<str>>,
    speaker: Speaker,
}

/// Tout ce qu'un câble écrit, ou un groupe de câbles.
pub struct CableText {
    family: u32,
    axis: Vec<Point>,
    curved: bool,
    /// De l'axe au trait le plus loin.
    half: f64,
    /// La demi-épaisseur de ce trait : de près, elle dépasserait l'écart entre un câble et le texte de ses ports.
    edge: f64,
    rows: Vec<Framed>,
    ports: [Option<Port>; 2],
    /// Le milieu de l'ellipse de son agrégat.
    ring: Option<Point>,
    /// La place de ses VLAN, une fois choisie.
    seat: Option<Spot>,
    /// Ses étiquettes posées, et ce dont elles parlent.
    pub placed: Vec<(usize, Speaker)>,
}

/// Le texte entier d'une ligne, si elle l'abrège.
fn entire(line: &Line, text: &str, full: Option<&String>) -> Option<Arc<str>> {
    full.map(String::as_str)
        .or(line.is_cut().then_some(text))
        .map(Arc::from)
}

impl Framed {
    fn new(vlan: &VlanLabel, speaker: Speaker) -> Self {
        let line = |text: &str| Line::new(text, Face::Strong, TEXT_SIZE, Token::Text);
        let text = vlan.line(false);
        let whole = line(&text);
        // Le texte entier d'une liste coupée ne redit pas les ports : on les remet.
        let full = vlan.full.as_ref().map(|full| match &vlan.prefix {
            Some(prefix) => format!("{prefix} : {full}"),
            None => full.clone(),
        });
        Self {
            full: entire(&whole, &text, full.as_ref()),
            whole,
            short: line(&vlan.line(true)),
            frame: Frame {
                token: vlan.color.unwrap_or(Token::Second),
                tinted: vlan.color.is_some(),
                alert: vlan.alert,
            },
            speaker,
        }
    }
}

impl Port {
    fn new(port: &PortLabel, speaker: Speaker) -> Option<Self> {
        let line = |text: &str| Line::new(text, Face::Regular, TEXT_SIZE, Token::Text);
        let mut lines: Vec<Line> = port.lines.iter().map(|text| line(text)).collect();
        let cut = lines.iter().any(Line::is_cut);
        let mut full = port.full.clone();
        if full.is_none() && (cut || lines.len() > MAX_LINES) {
            full = Some(port.lines.join("\n"));
        }
        if lines.len() > MAX_LINES {
            let others = lines.len() - MAX_LINES + 1;
            lines.truncate(MAX_LINES - 1);
            lines.push(line(&format!("et {others} autres")));
        }
        (!lines.is_empty()).then(|| Self {
            lines: lines.into(),
            full: full.map(Arc::from),
            speaker,
        })
    }
}

/// Réunit les textes de chaque câble ou de chaque groupe, dans l'ordre du document. `speaker` dit de quoi parle une
/// étiquette de ce câble, ou de tous ceux-ci.
pub fn texts(
    layout: &Layout,
    labels: &[CableLabels],
    mut speaker: impl FnMut(usize, &[usize]) -> Speaker,
) -> Vec<CableText> {
    let mut texts: Vec<CableText> = Vec::new();
    let mut cuts = Cuts::default();
    let mut of_group: Vec<Option<usize>> = vec![None; layout.groups.len()];
    // La place de chaque cadre dans sa pile, le temps de les réunir.
    let mut places: Vec<Vec<usize>> = Vec::new();
    for (rank, (cable, label)) in layout.cables.iter().zip(labels).enumerate() {
        let empty = label.vlan.is_none() && label.ports.iter().all(Option::is_none);
        if empty {
            continue;
        }
        let group = shared(layout, label);
        let known = group.and_then(|(group, _)| of_group[group]);
        let at = known.unwrap_or_else(|| {
            let (axis, half) = match group {
                Some((_, group)) => (layout.axis(group), group.half),
                None => (cable.trace.as_slice(), 0.0),
            };
            let curved = cable.shape == CableShape::Curved;
            texts.push(CableText {
                family: group.map_or(rank as u32, |(group, _)| group_family(layout, group)),
                axis: if curved { cuts.smooth(axis) } else { axis.to_vec() },
                curved,
                half,
                edge: cable.stroke.width / 2.0,
                rows: Vec::new(),
                ports: [None, None],
                ring: cable.ring.as_ref().map(|ring| ring.center),
                seat: None,
                placed: Vec::new(),
            });
            places.push(Vec::new());
            if let Some((group, _)) = group {
                of_group[group] = Some(texts.len() - 1);
            }
            texts.len() - 1
        });
        // Un groupe a son axe dans le sens de son premier câble : le sien.
        let text = &mut texts[at];
        for (own, port) in text.ports.iter_mut().zip(&label.ports) {
            if let Some(port) = port {
                *own = Port::new(port, speaker(rank, &label.cables));
            }
        }
        if let Some(vlan) = &label.vlan {
            let place = vlan.stacked.unwrap_or(0);
            let before = places[at].partition_point(|other| *other <= place);
            places[at].insert(before, place);
            text.rows
                .insert(before, Framed::new(vlan, speaker(rank, &vlan.cables)));
        }
    }
    texts
}

/// Le numéro de chaque câble, ou celui de son groupe s'il en partage un texte. Un câble qui ne parle que pour lui n'est à
/// personne d'autre, même au milieu d'un groupe : son texte doit être plus près de lui que de ses voisins.
pub fn families(layout: &Layout, labels: &[CableLabels]) -> Vec<u32> {
    let mut family: Vec<u32> = (0..layout.cables.len() as u32).collect();
    for label in labels {
        let Some((rank, group)) = shared(layout, label) else {
            continue;
        };
        let vlan = label.vlan.iter().flat_map(|vlan| &vlan.cables);
        let all: &[usize] = match group.kind {
            GroupKind::Aggregate => &group.cables,
            GroupKind::Parallel => &[],
        };
        for cable in label.cables.iter().chain(vlan).chain(all) {
            family[*cable] = group_family(layout, rank);
        }
    }
    // Un seul câble dit son VLAN, et pas ses ports : ses voisins ont le même, ou rien à dire. Il peut les couvrir.
    for group in layout
        .groups
        .iter()
        .filter(|group| group.kind == GroupKind::Parallel)
    {
        let own = |cable: &&usize| family[**cable] == **cable as u32;
        let speaks = |label: &CableLabels| label.vlan.is_some() || label.ports.iter().any(Option::is_some);
        let mut speaking = group
            .cables
            .iter()
            .filter(|cable| !own(cable) || labels.get(**cable).is_some_and(speaks));
        if let (Some(only), None) = (speaking.next(), speaking.next())
            && own(&only)
            && labels[*only].ports.iter().all(Option::is_none)
        {
            for cable in &group.cables {
                family[*cable] = *only as u32;
            }
        }
    }
    family
}

/// Le groupe pour lequel parle un câble.
fn shared<'a>(layout: &'a Layout, label: &CableLabels) -> Option<(usize, &'a CableGroup)> {
    label
        .group
        .and_then(|rank| Some((rank, layout.groups.get(rank)?)))
}

fn group_family(layout: &Layout, group: usize) -> u32 {
    (layout.cables.len() + group) as u32
}

impl CableText {
    /// Ce dont parle chacune de ses étiquettes.
    pub fn speakers(&self) -> impl Iterator<Item = Speaker> {
        let rows = self.rows.iter().map(|row| row.speaker);
        rows.chain(self.ports.iter().flatten().map(|port| port.speaker))
    }

    /// Les cadres de sa pile, à cette ancre.
    fn stack(&self, short: bool, spot: Spot, from: f64) -> impl Iterator<Item = (Label, Speaker)> {
        let of = self.rows.len();
        let cover = self.cover(spot);
        let line = move |row: &'_ Framed| {
            let line = if short { &row.short } else { &row.whole };
            line.width() + row.frame.before()
        };
        let width = self.rows.iter().map(line).fold(0.0, f64::max);
        self.rows.iter().enumerate().map(move |(rank, row)| {
            let line = if short { &row.short } else { &row.whole };
            let label = Label {
                full: row.full.clone(),
                cover,
                ..Label::framed(spot.at, line.clone(), row.frame, Row { rank, of, width }, from)
            };
            (label, row.speaker)
        })
    }

    /// Ce qu'un cadre de la pile couvre au moins, à cette place.
    fn cover(&self, spot: Spot) -> Point {
        let whole = self.half > 0.0 && self.half <= MAX_COVER * self.rows.len() as f64;
        spot.cover(if whole { self.half + COVER } else { 0.0 })
    }

    /// De quoi essayer des places sans refaire les textes : un cadre de la pile, qui en a déjà la largeur et la hauteur.
    /// `None` si ce câble ne dit rien de ses VLAN.
    fn probe(&self, short: bool, from: f64) -> Option<Label> {
        let nowhere = Spot {
            at: Point::default(),
            ways: [Point::new(1.0, 1.0); 2],
        };
        self.stack(short, nowhere, from).next().map(|(label, _)| label)
    }

    /// Porte ce cadre à une place.
    fn moved(&self, probe: &mut Label, spot: Spot) {
        probe.anchor = spot.at;
        probe.cover = self.cover(spot);
    }

    fn spots(&self, probe: &Label, zoom: f64) -> Vec<Spot> {
        let zone = probe.zone(zoom);
        let course = along::Course {
            axis: &self.axis,
            curved: self.curved,
            clear: CLEAR / zoom,
            ring: self.ring.map(|ring| (ring, RING_ROOM.0 + RING_ROOM.1 / zoom)),
        };
        along::spots(&course, zone.width(), zone.height())
    }

    /// Le texte d'un bout, sans place encore.
    fn port(&self, end: usize, from: f64) -> Option<(Label, Speaker)> {
        let port = self.ports[end].as_ref()?;
        let label = Label {
            full: port.full.clone(),
            ..Label::beside(
                Owner::Cable,
                Point::default(),
                Side::Right,
                0.0,
                Arc::clone(&port.lines),
                from,
            )
        };
        Some((label, port.speaker))
    }

    fn port_seats(&self, end: usize, label: &Label, zoom: f64) -> Vec<along::Seat> {
        let zone = label.area(zoom);
        let size = (zone.width(), zone.height());
        let half = self.half + self.edge;
        if end == 0 {
            along::seats(&self.axis, half, size, CLEAR / zoom, false)
        } else {
            let back: Vec<Point> = self.axis.iter().rev().copied().collect();
            along::seats(&back, half, size, CLEAR / zoom, true)
        }
    }
}

/// Un numéro pour chaque chose qu'un câble écrit : deux d'entre elles ne se touchent pas non plus.
fn own(rank: usize, part: usize) -> usize {
    rank * 3 + part
}

/// Ce que coûte une place à toute la pile, ou `None` si elle n'y tient pas. `probe` y est déjà.
fn cost(
    board: &mut Board,
    text: &CableText,
    rank: usize,
    probe: &Label,
    ways: [Point; 2],
    zoom: f64,
) -> Option<usize> {
    let zone = probe.zone(zoom);
    if board.on_any_device(&zone, zoom) {
        return None;
    }
    let under = board.under(&zone, zoom, text.family, ways, false);
    (!under.ring && !under.beside && !board.on_label(probe, own(rank, 0))).then_some(under.crossed)
}

/// Le zoom où le texte entier de ce câble remplace le court.
fn short_until(text: &CableText, board: &Board) -> f64 {
    let first = text.placed.first();
    first.map_or(f64::INFINITY, |(number, _)| board.label(*number).from)
}

/// La meilleure place : aucun câble croisé, sinon le moins possible ; à égalité, la première.
fn best(
    board: &mut Board,
    text: &CableText,
    rank: usize,
    mut probe: Label,
    spots: &[Spot],
    zoom: f64,
) -> Option<Spot> {
    let mut best: Option<(usize, Spot)> = None;
    for spot in spots.iter().copied() {
        text.moved(&mut probe, spot);
        match cost(board, text, rank, &probe, spot.ways, zoom) {
            Some(0) => return Some(spot),
            Some(cost) if best.is_none_or(|(least, _)| cost < least) => best = Some((cost, spot)),
            _ => {}
        }
    }
    best.map(|(_, spot)| spot)
}

/// Place tous les VLAN, puis tous les ports.
pub fn place(texts: &mut [CableText], board: &mut Board) {
    // Le texte entier choisit la place, le plus tôt possible.
    for zoom in STEPS.into_iter().filter(|zoom| *zoom >= DETAILS_FROM) {
        for (rank, text) in texts.iter_mut().enumerate() {
            if text.seat.is_some() || !board.has_time() {
                continue;
            }
            let Some(probe) = text.probe(false, zoom) else {
                continue;
            };
            let spots = text.spots(&probe, zoom);
            if let Some(at) = best(board, text, rank, probe, &spots, zoom) {
                text.seat = Some(at);
                put(text, board, rank, false, at, zoom, f64::INFINITY);
            }
        }
    }
    // Le court, de plus loin, au même endroit. S'il est seul, où il peut.
    let mut shown = vec![false; texts.len()];
    for zoom in STEPS.into_iter().filter(|zoom| *zoom >= ADDRESSES_FROM) {
        for (rank, text) in texts.iter_mut().enumerate() {
            let until = short_until(text, board);
            if shown[rank] || zoom >= until || !board.has_time() {
                continue;
            }
            let Some(probe) = text.probe(true, zoom) else {
                continue;
            };
            let probe = Label { until, ..probe };
            let spots = match text.seat {
                Some(spot) => vec![spot],
                None => text.spots(&probe, zoom),
            };
            if let Some(at) = best(board, text, rank, probe, &spots, zoom) {
                shown[rank] = true;
                text.seat = Some(at);
                put(text, board, rank, true, at, zoom, until);
            }
        }
    }
    // Un entier trop long pour toutes les places tient peut-être là où le court est seul.
    for zoom in STEPS.into_iter().filter(|zoom| *zoom >= DETAILS_FROM) {
        for (rank, text) in texts.iter_mut().enumerate() {
            let Some(spot) = text
                .seat
                .filter(|_| shown[rank] && text.placed.len() == text.rows.len())
            else {
                continue;
            };
            let first = text.placed.first().map(|(number, _)| board.label(*number));
            let waits = first.is_some_and(|label| label.until == f64::INFINITY && label.from <= zoom);
            if !waits || !board.has_time() {
                continue;
            }
            let Some(probe) = text.probe(false, zoom) else {
                continue;
            };
            if best(board, text, rank, probe, &[spot], zoom).is_some() {
                for (number, _) in &text.placed {
                    board.end(*number, zoom);
                }
                put(text, board, rank, false, spot, zoom, f64::INFINITY);
            }
        }
    }
    for zoom in STEPS.into_iter().filter(|zoom| *zoom >= PORTS_FROM) {
        for (rank, text) in texts.iter_mut().enumerate() {
            for end in 0..2 {
                let there = text
                    .placed
                    .iter()
                    .any(|(number, _)| board.owner(*number) == own(rank, 1 + end));
                if text.ports[end].is_none() || there || !board.has_time() {
                    continue;
                }
                let Some((mut label, speaker)) = text.port(end, zoom) else {
                    continue;
                };
                let found = text.port_seats(end, &label, zoom).into_iter().any(|seat| {
                    seat.hold(&mut label);
                    let (zone, back) = (label.zone(zoom), label.area(zoom));
                    !board.on_any_device(&zone, zoom)
                        && board.next_to(&zone, &back, zoom, text.family) == Some(0)
                        && !board.on_label(&label, own(rank, 1 + end))
                        && board.is_clear(&back, zoom, text.family)
                        && (!text.curved || stays_beside(board, &label, text.family))
                });
                if found {
                    let number = board.put(label, own(rank, 1 + end));
                    text.placed.push((number, speaker));
                }
            }
        }
    }
}

/// Vrai si de plus près, quand le texte se rapproche de son ancre, il ne vient pas sur sa propre courbe. Le bord du fond,
/// d'un pixel, peut la frôler : elle n'y touche aucune lettre.
fn stays_beside(board: &mut Board, label: &Label, family: u32) -> bool {
    let closer = STEPS
        .into_iter()
        .chain([MAX_ZOOM])
        .filter(|zoom| *zoom > label.from);
    closer.into_iter().all(|zoom| {
        let back = label.area(zoom).expand(-1.5 / zoom);
        board.next_to(&back, &back, zoom, family).is_some()
    })
}

fn put(text: &mut CableText, board: &mut Board, rank: usize, short: bool, at: Spot, from: f64, until: f64) {
    let stack: Vec<_> = text.stack(short, at, from).collect();
    for (label, speaker) in stack {
        let number = board.put(Label { until, ..label }, own(rank, 0));
        text.placed.push((number, speaker));
    }
}

/// Un texte à révéler, et son fond.
pub type Shown = (Label, Speaker);

impl CableText {
    /// Ses VLAN et ses ports qui ne s'écrivent pas encore à ce zoom, à la place qui cache le moins de câbles. `free` dit
    /// si un fond ne touche aucun texte qui doit rester.
    pub fn reveal(
        &self,
        board: &mut Board,
        zoom: f64,
        out: &mut Vec<Shown>,
        mut free: impl FnMut(&mut Board, &Rect, &[Shown]) -> bool,
    ) {
        let written = |board: &Board, frame: bool, end: Option<usize>| {
            self.placed.iter().any(|(number, _)| {
                let label = board.label(*number);
                label.shows(zoom)
                    && label.frame.is_some() == frame
                    && end.is_none_or(|end| board.owner(*number) % 3 == 1 + end)
            })
        };
        if zoom >= ADDRESSES_FROM && !self.rows.is_empty() && !written(board, true, None) {
            let kinds: &[bool] = if zoom >= DETAILS_FROM {
                &[false, true]
            } else {
                &[true]
            };
            for short in kinds.iter().copied() {
                let Some(mut probe) = self.probe(short, 0.0) else {
                    continue;
                };
                let mut spots = self.spots(&probe, zoom);
                if let Some(spot) = self.seat {
                    spots.insert(0, spot);
                }
                let mut best: Option<(usize, Spot)> = None;
                for spot in spots {
                    self.moved(&mut probe, spot);
                    let zone = probe.zone(zoom);
                    if board.on_any_device(&zone, zoom) || !free(board, &zone, out) {
                        continue;
                    }
                    let under = board.under(&zone, zoom, self.family, spot.ways, true);
                    // Une ellipse de plus, ou un câble dans le même sens, pèsent plus que des croisements.
                    let cost = under.crossed + 100 * usize::from(under.ring) + 10 * usize::from(under.beside);
                    if best.is_none_or(|(least, _)| cost < least) {
                        best = Some((cost, spot));
                    }
                }
                if let Some((_, at)) = best {
                    out.extend(self.stack(short, at, 0.0));
                    break;
                }
            }
        }
        if zoom < PORTS_FROM {
            return;
        }
        for end in 0..2 {
            if self.ports[end].is_none() || written(board, false, Some(end)) {
                continue;
            }
            let Some((mut label, speaker)) = self.port(end, 0.0) else {
                continue;
            };
            let mut best: Option<(usize, Label)> = None;
            for seat in self.port_seats(end, &label, zoom) {
                seat.hold(&mut label);
                let (zone, back) = (label.zone(zoom), label.area(zoom));
                if board.on_any_device(&zone, zoom) || !free(board, &back, out) {
                    continue;
                }
                let Some(crossed) = board.next_to(&zone, &back, zoom, self.family) else {
                    continue;
                };
                let cost = crossed * 2 + usize::from(!board.is_clear(&back, zoom, self.family));
                if best.as_ref().is_none_or(|(least, _)| cost < *least) {
                    best = Some((cost, label.clone()));
                }
            }
            out.extend(best.map(|(_, label)| (label, speaker)));
        }
    }
}
