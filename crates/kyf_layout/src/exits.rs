//! Les renvois d'une page : de quel côté de son équipement chacun se pose, et à partir de quel zoom il a la place de tout dire.
//!
//! Un câble qui quitte la page part vers le haut si l'autre bout est plus près d'Internet, vers le bas sinon ; de l'autre côté, ou un
//! peu à côté, si la place est prise. Plusieurs du même côté partent en peigne. Le travail est borné, quel que soit le document.

use crate::body::Body;
use crate::cables::Cable;
use crate::grid::Grid;
use crate::labels::{VlanLabel, leaving_vlans};
use crate::placement::{DETAILS_FROM, Texts, crosses};
use crate::strokes;
use kyf_model::{Beyond, Document, Lead, Medium};
use kyf_scene::exit::{ARROW_FROM, BETWEEN, Exit, FULL_FROM, Form, SHORT_FROM, SIZES, Tag};
use kyf_scene::font::Face;
use kyf_scene::label::{Frame, Line, TEXT_SIZE};
use kyf_scene::{Point, Rect, Scene, Shape, Stroke, Token};

/// Du centre de l'équipement au cadre : sans étiquette de VLAN, puis avec une.
const LENGTHS: (f64, f64) = (66.0, 100.0);
/// La même chose, du bord d'un grand équipement.
const LEAST: (f64, f64) = (32.0, 62.0);
/// Entre deux traits qui partent du même équipement.
const LANE: f64 = 6.0;
/// Du bord de l'équipement au premier coude ; puis d'un coude à l'autre.
const TURNS: (f64, f64) = (8.0, 5.0);
/// Vide voulu autour d'un cadre, en pixels d'écran.
const MARGIN: f64 = 4.0;
/// Le nom et la page sont coupés au-delà, pour une taille de 1 : une vingtaine de lettres.
const MOST: f64 = 12.0;
/// Les zooms où un renvoi regarde s'il a la place d'en dire plus.
const STEPS: [f64; 15] = [
    ARROW_FROM, 0.18, 0.22, 0.27, 0.34, 0.40, 0.47, 0.55, 0.64, 0.74, 0.85, 1.0, 1.22, 1.5, 2.0,
];
/// Ce que coûte une place : sur un équipement, sur un autre renvoi, sur un câble, du mauvais côté.
const COSTS: [f64; 4] = [100.0, 50.0, 10.0, 5.0];
/// Le premier écart essayé, en part de la largeur du peigne.
const ASIDE: f64 = 0.5;
/// Ce que coûte un peigne décalé : changer de côté passe avant.
const SHIFTED: f64 = 7.0;
/// Objets et cases lus, au plus. Au-delà, un renvoi se pose du côté voulu sans regarder.
const MAX_WORK: usize = 20_000_000;
/// Le zoom où un texte du plan compte, pour un renvoi qui se pose par-dessus : plus loin, il prend trop de place.
const WRITTEN_AT: f64 = 0.85;

/// La hauteur d'un type dans un réseau : Internet, les pare-feu et les routeurs, le cœur, la distribution, les switchs, le reste.
fn level(kind: &str) -> u8 {
    match kyf_catalog::find_or_generic(kind).key {
        "internet" | "cloud" | "reseau-operateur" => 5,
        "modem" | "cpe" | "routeur" | "sd-wan" | "cato-socket" | "passerelle-vpn" | "pare-feu"
        | "reseau-distant" => 4,
        "switch-coeur" => 3,
        "switch-distribution" | "repartiteur" => 2,
        "switch" | "switch-non-administrable" | "switch-stockage" | "equipement-reseau" => 1,
        _ => 0,
    }
}

/// Ce que dit un renvoi, avant d'avoir sa place.
struct Said {
    is_up: bool,
    stroke: Stroke,
    name: Line,
    page: Line,
    tag: Option<Tag>,
}

impl Said {
    fn new(lead: &Lead, beyond: &Beyond, own: u8, vlan: impl Fn(usize) -> Option<VlanLabel>) -> Self {
        let document = &beyond.document;
        let others = lead.others.iter().filter_map(|id| document.device(id));
        let above = others.clone().filter(|other| level(&other.kind) > own).count();
        let name = match &*lead.others {
            [_] => others
                .clone()
                .next()
                .map_or("", |other| other.name.as_str())
                .to_owned(),
            others => format!("{} équipements", others.len()),
        };
        let links = || lead.links.iter().filter_map(|rank| document.links().get(*rank));
        let first = links().next();
        let is_same = links().all(|link| Some(link.medium) == first.map(|first| first.medium));
        let stroke = match first {
            Some(link) if lead.links.len() == 1 => strokes::of(link),
            Some(link) if is_same => strokes::medium_stroke(Some(link.medium)),
            _ => strokes::medium_stroke(Some(Medium::Copper)),
        };
        let tag = match &*lead.links {
            [link] => vlan(*link).map(|vlan| {
                let line = |text: &str| Line::new(text, Face::Regular, TEXT_SIZE, Token::Text);
                Tag {
                    short: line(&vlan.line(true)),
                    whole: line(&vlan.line(false)),
                    whole_from: DETAILS_FROM,
                    frame: Frame {
                        token: vlan.color.unwrap_or(Token::Second),
                        tinted: vlan.color.is_some(),
                        alert: vlan.alert,
                    },
                }
            }),
            _ => None,
        };
        // Un équipement sans nom n'a que sa page : le cadre ne reste pas vide.
        let name = if name.trim().is_empty() { "?" } else { &name };
        Self {
            is_up: 2 * above > lead.others.len(),
            stroke,
            name: Line::shortened(name, Face::Strong, SIZES.0, Token::Text, MOST),
            page: Line::shortened(&lead.page.name, Face::Regular, SIZES.1, Token::Second, MOST),
            tag,
        }
    }
}

/// Les places de cadres de ces largeurs côte à côte. Avec un nombre impair, celui du milieu est droit sous l'équipement.
fn spread(widths: &[f64]) -> Vec<f64> {
    let mut places = vec![0.0; widths.len()];
    let middle = widths.len() / 2;
    let is_odd = widths.len() % 2 == 1;
    let step = |a: usize, b: usize| f64::midpoint(widths[a], widths[b]) + BETWEEN;
    if let (false, Some(width)) = (is_odd, widths.get(middle)) {
        places[middle] = f64::midpoint(*width, BETWEEN);
    }
    for rank in middle + 1..widths.len() {
        places[rank] = places[rank - 1] + step(rank - 1, rank);
    }
    for rank in (0..middle).rev() {
        places[rank] = if !is_odd && rank + 1 == middle {
            -f64::midpoint(widths[rank], BETWEEN)
        } else {
            places[rank + 1] - step(rank, rank + 1)
        };
    }
    places
}

/// Les renvois d'un côté d'un équipement, décalés d'un bloc de `shift`.
fn comb(body: &Body, all: &[&Said], up: bool, shift: f64) -> Vec<Exit> {
    let count = all.len();
    let edge = body.edge();
    let near = if up {
        body.center.y - edge.min.y
    } else {
        edge.max.y - body.center.y
    };
    let pick = |(plain, tagged): (f64, f64)| {
        if all.iter().any(|one| one.tag.is_some()) {
            tagged
        } else {
            plain
        }
    };
    let length = pick(LENGTHS).max(near + pick(LEAST));
    let half = body.extent.width() / 2.0;
    let lane = LANE.min(1.6 * half / count as f64);
    let middle = (count as f64 - 1.0) / 2.0;
    let verb = Line::new("vers", Face::Regular, SIZES.0, Token::Text);
    let mut exits: Vec<Exit> = all
        .iter()
        .enumerate()
        .map(|(rank, said)| {
            // Le plus au bord tourne le premier : aucun trait n'en coupe un autre.
            let from_edge = rank.min(count - 1 - rank) as f64;
            let turn = near + TURNS.0 + TURNS.1 * from_edge;
            Exit {
                from: body.center,
                up,
                near,
                length,
                start: (rank as f64 - middle) * lane + shift.clamp(-half / 2.0, half / 2.0),
                turn: turn.min(length - 12.0),
                shift,
                aside: [0.0; 3],
                from_zoom: [ARROW_FROM, SHORT_FROM, FULL_FROM],
                stroke: said.stroke,
                verb: verb.clone(),
                name: said.name.clone(),
                page: said.page.clone(),
                tag: said.tag.clone(),
            }
        })
        .collect();
    for form in Form::ALL {
        let widths: Vec<f64> = exits.iter().map(|exit| exit.size(form, true).x).collect();
        for (exit, place) in exits.iter_mut().zip(spread(&widths)) {
            exit.aside[form as usize] = place;
        }
    }
    exits
}

/// La largeur qu'ils prennent côte à côte.
fn wide(exits: &[Exit]) -> f64 {
    let widths = exits.iter().map(|exit| exit.size(Form::Full, true).x);
    exits.len() as f64 * BETWEEN + widths.sum::<f64>()
}

/// De combien un peigne de cette largeur s'écarte pour laisser passer les câbles de son équipement.
fn step_aside(width: f64, share: f64) -> f64 {
    share * (width + 48.0)
}

/// Le plan, vu par un renvoi qui cherche sa place.
struct Field {
    bodies: Vec<Rect>,
    body_grid: Grid,
    lines: Vec<(Point, Point)>,
    line_grid: Grid,
    /// Les renvois déjà posés, et leur équipement.
    exits: Vec<(usize, Exit)>,
    exit_grid: Grid,
    left: usize,
}

impl Field {
    fn new(bodies: &[Body], cables: &[Cable]) -> Self {
        let bodies: Vec<Rect> = bodies.iter().map(|body| body.extent).collect();
        let area = bodies.iter().copied().reduce(|all, one| all.union(&one));
        let area = area.unwrap_or(Rect::square(Point::default(), 0.0));
        let mut body_grid = Grid::new(&area, CELLS);
        for body in &bodies {
            body_grid.add(body);
        }
        let traces = cables.iter().flat_map(|cable| cable.trace.windows(2));
        let lines: Vec<(Point, Point)> = traces
            .filter_map(|ends| match ends {
                [a, b] => Some((*a, *b)),
                _ => None,
            })
            .collect();
        let line_grid = Grid::of_lines(&area, CELLS, lines.iter().copied(), 1.0, MAX_ENTRIES);
        Self {
            bodies,
            body_grid,
            lines,
            line_grid,
            exits: Vec::new(),
            exit_grid: Grid::new(&area, CELLS),
            left: MAX_WORK,
        }
    }

    /// Ajoute ce qu'un plan dessiné a déjà : ses câbles, ses renvois et ses textes.
    fn surround(&mut self, scene: &Scene) {
        let area = scene.bounds().unwrap_or(Rect::square(Point::default(), 0.0));
        let mut lines = Vec::new();
        for item in &scene.items {
            match &item.shape {
                Shape::Path { path, .. } => {
                    let points: Vec<Point> = path.points().collect();
                    lines.extend(points.windows(2).filter_map(|ends| match ends {
                        [a, b] => Some((*a, *b)),
                        _ => None,
                    }));
                }
                Shape::Label(label) if label.from <= 1.0 => {
                    let zone = label.zone(label.from.max(WRITTEN_AT));
                    self.body_grid.add(&zone);
                    self.bodies.push(zone);
                }
                Shape::Exit(exit) => {
                    self.exit_grid.add(&exit.reach(ARROW_FROM));
                    self.exits.push((usize::MAX, (**exit).clone()));
                }
                Shape::Note(note) => {
                    self.body_grid.add(&note.rect);
                    self.bodies.push(note.rect);
                }
                Shape::Title(title) => {
                    let zone = title.reach();
                    self.body_grid.add(&zone);
                    self.bodies.push(zone);
                }
                // On écrit sur une zone.
                Shape::Label(_) | Shape::Icon { .. } | Shape::Ring { .. } | Shape::Area(_) => {}
            }
        }
        self.line_grid = Grid::of_lines(&area, CELLS, lines.iter().copied(), 1.0, MAX_ENTRIES);
        self.lines = lines;
    }

    /// Ce que coûtent ces renvois de l'équipement `own`, à 100 %.
    fn cost(&mut self, exits: &[Exit], own: usize) -> f64 {
        let [device, exit_cost, cable, _] = COSTS;
        let mut cost = 0.0;
        for exit in exits {
            let frame = exit.area(Form::Full, 1.0).expand(MARGIN);
            let trace = exit.trace(Form::Full, 1.0);
            let pieces = trace.windows(2).filter_map(|ends| match ends {
                [a, b] => Some(Rect::from_points(*a, *b).expand(2.0)),
                _ => None,
            });
            let zones: Vec<Rect> = [frame].into_iter().chain(pieces).collect();
            let (mut hit, mut met, mut crossed) = (0, 0, 0);
            for zone in &zones {
                let mut work = self.body_grid.visit(zone, |rank| {
                    hit += usize::from(rank != own && self.bodies[rank].intersects(zone));
                    true
                });
                work += self.exit_grid.visit(zone, |rank| {
                    let other = &self.exits[rank].1;
                    met += usize::from(other.area(Form::Full, 1.0).intersects(zone));
                    true
                });
                work += self.line_grid.visit(zone, |rank| {
                    let (a, b) = self.lines[rank];
                    crossed += usize::from(crosses(a, b, zone));
                    true
                });
                self.left = self.left.saturating_sub(work);
            }
            cost += device * hit as f64 + exit_cost * met as f64 + cable * crossed as f64;
        }
        cost
    }

    /// La meilleure place de ces renvois de ce côté, et ce qu'elle coûte.
    fn best(&mut self, body: &Body, own: usize, all: &[&Said], up: bool) -> (f64, Vec<Exit>) {
        let straight = comb(body, all, up, 0.0);
        let mut best = (self.cost(&straight, own), straight);
        if best.0 == 0.0 {
            return best;
        }
        let width = wide(&best.1);
        for shift in [ASIDE, -ASIDE, 0.85, -0.85].map(|share| step_aside(width, share)) {
            let exits = comb(body, all, up, shift);
            let cost = self.cost(&exits, own) + SHIFTED + shift.abs() / 1_000.0;
            if cost < best.0 && self.left > 0 {
                best = (cost, exits);
            }
        }
        best
    }

    /// Les renvois d'un équipement, dans l'ordre où ils sont donnés.
    /// `only` : tous de ce côté, au-dessus si vrai.
    fn settle(&mut self, body: &Body, own: usize, all: &[Said], only: Option<bool>) -> Vec<Exit> {
        let ranks = |up: Option<bool>| {
            let all = all.iter().enumerate();
            all.filter(|(_, said)| up.is_none_or(|up| said.is_up == up))
                .map(|(rank, _)| rank)
                .collect::<Vec<usize>>()
        };
        // Chacun de son côté ; sinon tous en bas, ou tous en haut.
        let ways = [
            [(true, ranks(Some(true))), (false, ranks(Some(false)))],
            [(true, Vec::new()), (false, ranks(None))],
            [(true, ranks(None)), (false, Vec::new())],
        ];
        let mut best: Option<(f64, Vec<(usize, Exit)>)> = None;
        let ways = ways.into_iter().filter(|way| match only {
            None => true,
            Some(up) => way.iter().all(|(own, ranks)| *own == up || ranks.is_empty()),
        });
        for way in ways {
            let (mut cost, mut found) = (0.0, Vec::new());
            for (up, ranks) in way.into_iter().filter(|(_, ranks)| !ranks.is_empty()) {
                let said: Vec<&Said> = ranks.iter().map(|rank| &all[*rank]).collect();
                let (own_cost, exits) = self.best(body, own, &said, up);
                cost += own_cost + COSTS[3] * said.iter().filter(|said| said.is_up != up).count() as f64;
                found.extend(ranks.into_iter().zip(exits));
            }
            if best.as_ref().is_none_or(|(least, _)| cost < *least) {
                best = Some((cost, found));
            }
            if cost == 0.0 || self.left == 0 {
                break;
            }
        }
        let mut found = best.map_or_else(Vec::new, |(_, found)| found);
        found.sort_by_key(|(rank, _)| *rank);
        found.into_iter().map(|(_, exit)| exit).collect()
    }

    /// Vrai si, à ce zoom, cette forme toucherait un autre équipement ou le cadre d'un autre renvoi.
    fn is_tight(&mut self, exit: &Exit, form: Form, zoom: f64, own: usize) -> bool {
        let zone = exit.area(form, zoom).expand(MARGIN / 2.0 / zoom);
        let mut hit = false;
        let mut work = self.body_grid.visit(&zone, |rank| {
            hit = rank != own && self.bodies[rank].intersects(&zone);
            !hit
        });
        if !hit {
            work += self.exit_grid.visit(&zone, |rank| {
                let (_, other) = &self.exits[rank];
                let shown = other.form(zoom);
                hit = shown.is_some_and(|form| other.area(form, zoom).intersects(&zone));
                !hit
            });
        }
        self.left = self.left.saturating_sub(work);
        hit
    }

    /// Dit à partir de quel zoom ces renvois ont la place de chaque forme, puis les pose. Ceux d'un même peigne changent ensemble.
    fn grow(&mut self, exits: &mut [Exit], own: usize) {
        for up in [true, false] {
            let mut from_zoom = [ARROW_FROM, SHORT_FROM, FULL_FROM];
            for form in Form::ALL {
                let least = from_zoom[form as usize];
                // Du plus près au plus loin, jusqu'au premier zoom où il toucherait quelque chose.
                let steps = STEPS.into_iter().rev().skip(1).filter(|step| *step >= least);
                let mut from = STEPS[STEPS.len() - 1];
                for zoom in steps {
                    let mut comb = exits.iter().filter(|exit| exit.up == up);
                    if comb.any(|exit| self.is_tight(exit, form, zoom, own)) {
                        break;
                    }
                    from = zoom;
                }
                from_zoom[form as usize] = if self.left == 0 { least } else { from };
            }
            let [arrow, short, full] = from_zoom;
            for exit in exits.iter_mut().filter(|exit| exit.up == up) {
                exit.from_zoom = [arrow, short.max(arrow), full.max(short).max(arrow)];
            }
        }
        for exit in exits {
            self.exit_grid.add(&exit.reach(ARROW_FROM));
            self.exits.push((own, exit.clone()));
        }
    }
}

/// Cases par côté, au plus.
const CELLS: f64 = 256.0;
/// Places dans les cases de la grille des câbles, au plus.
const MAX_ENTRIES: usize = 4_000_000;

/// Ce que disent les renvois de chaque équipement qui en a, avec son rang, dans l'ordre des [`Beyond::leads`].
fn said(document: &Document, beyond: &Beyond, texts: &Texts) -> Vec<(usize, Vec<Said>)> {
    let vlans = leaving_vlans(&beyond.document, texts.signs.as_deref());
    let all = beyond.leads.chunk_by(|a, b| a.device == b.device);
    all.filter_map(|leads| {
        let own = document.rank(&leads.first()?.device)?;
        let level = level(&document.devices().get(own)?.kind);
        let said = leads
            .iter()
            .map(|lead| Said::new(lead, beyond, level, |link| vlans(link).filter(|_| texts.cables)));
        Some((own, said.collect()))
    })
    .collect()
}

/// Les renvois de cette page, dans l'ordre de ses [`Beyond::leads`]. Leur étiquette de VLAN suit `texts`.
pub fn place(document: &Document, cables: &[Cable], texts: &Texts) -> Vec<Exit> {
    let Some(beyond) = document.beyond() else {
        return Vec::new();
    };
    let bodies: Vec<Body> = document.devices().iter().map(Body::new).collect();
    let mut field = Field::new(&bodies, cables);
    let mut placed = Vec::with_capacity(beyond.leads.len());
    for (own, said) in said(document, beyond, texts) {
        let mut exits = field.settle(&bodies[own], own, &said, None);
        field.grow(&mut exits, own);
        placed.append(&mut exits);
    }
    placed
}

/// Un équipement d'une autre page, à qui une relation mène.
#[derive(Clone, Copy, Debug)]
pub struct Away<'a> {
    /// Son nom, et son type.
    pub name: &'a str,
    /// Voir [`Away::name`].
    pub kind: &'a str,
    /// Le nom de la page où il est.
    pub page: &'a str,
}

/// Renvois d'un équipement choisi, au plus : au-delà, chacun réunit les équipements d'une page.
const MOST_RELATED: usize = 6;

/// Les renvois des relations de cet équipement vers d'autres pages, et les rangs de ce que chacun montre dans `all`. Ils se posent
/// par-dessus un plan déjà dessiné : ils évitent ses textes, ses équipements, ses câbles et ses renvois.
pub fn related(
    document: &Document,
    scene: &Scene,
    device: usize,
    all: &[Away<'_>],
    only: Option<bool>,
) -> Vec<(Exit, Vec<usize>)> {
    let Some(own) = document.devices().get(device).filter(|_| !all.is_empty()) else {
        return Vec::new();
    };
    let groups: Vec<Vec<usize>> = if all.len() <= MOST_RELATED {
        (0..all.len()).map(|rank| vec![rank]).collect()
    } else {
        let mut groups: Vec<Vec<usize>> = Vec::new();
        for (rank, away) in all.iter().enumerate() {
            let same = |group: &&mut Vec<usize>| {
                let first = group.first().and_then(|first| all.get(*first));
                first.is_some_and(|first| first.page == away.page)
            };
            match groups.iter_mut().find(same) {
                Some(group) => group.push(rank),
                None => groups.push(vec![rank]),
            }
        }
        groups
    };
    let level_of = level(&own.kind);
    let said = groups.iter().filter_map(|group| {
        let first = all.get(*group.first()?)?;
        let others = || group.iter().filter_map(|rank| all.get(*rank));
        let above = others().filter(|other| level(other.kind) > level_of).count();
        let name = match &**group {
            [_] if first.name.trim().is_empty() => "?".to_owned(),
            [_] => first.name.to_owned(),
            _ => format!("{} équipements", group.len()),
        };
        Some(Said {
            is_up: 2 * above > group.len(),
            // À l'écran, il garde l'épaisseur et les tirets d'une relation : voir [`kyf_scene::relation::Ink`].
            stroke: Stroke {
                token: Token::Text,
                width: kyf_scene::relation::Ink::STRONG.line,
                dash: None,
            },
            name: Line::shortened(&name, Face::Strong, SIZES.0, Token::Text, MOST),
            page: Line::shortened(first.page, Face::Regular, SIZES.1, Token::Second, MOST),
            tag: None,
        })
    });
    let said: Vec<Said> = said.collect();
    let bodies: Vec<Body> = document.devices().iter().map(Body::new).collect();
    let mut field = Field::new(&bodies, &[]);
    field.surround(scene);
    let Some(body) = bodies.get(device) else {
        return Vec::new();
    };
    let mut exits = field.settle(body, device, &said, only);
    field.grow(&mut exits, device);
    exits.into_iter().zip(groups).collect()
}

/// La place que les renvois d'un équipement demandent pour tout dire à 100 %, au-dessus de lui et au-dessous. De chaque côté, celle du
/// peigne droit et celle du peigne écarté d'un cran : ses câbles passent alors à côté.
pub(crate) struct Room {
    /// Le rang de l'équipement.
    pub device: usize,
    /// Au-dessus.
    pub up: Option<Rect>,
    /// Au-dessous.
    pub down: Option<Rect>,
}

/// Celle de chaque équipement qui a des renvois, là où il est.
pub(crate) fn rooms(document: &Document, texts: &Texts) -> Vec<Room> {
    let Some(beyond) = document.beyond() else {
        return Vec::new();
    };
    let all = said(document, beyond, texts).into_iter();
    all.map(|(device, said)| {
        let body = Body::new(&document.devices()[device]);
        let room = |up: bool| {
            let own: Vec<&Said> = said.iter().filter(|said| said.is_up == up).collect();
            if own.is_empty() {
                return None;
            }
            let straight = comb(&body, &own, up, 0.0);
            let aside = comb(&body, &own, up, step_aside(wide(&straight), ASIDE));
            let frames = straight.iter().chain(&aside).flat_map(|exit| {
                let frame = exit.area(Form::Full, 1.0).expand(MARGIN);
                [frame].into_iter().chain(exit.tag_area(1.0))
            });
            frames.reduce(|all, one| all.union(&one))
        };
        Room {
            device,
            up: room(true),
            down: room(false),
        }
    })
    .collect()
}

#[cfg(test)]
mod tests;
