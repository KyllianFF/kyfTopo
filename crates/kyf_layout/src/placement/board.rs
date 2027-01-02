//! Ce qu'une étiquette ne doit pas toucher : les équipements, les câbles et les étiquettes déjà posées.

use super::curve::Cuts;
use crate::body::signed;
use crate::cables::Cable;
use crate::grid::Grid;
use kyf_model::Document;
use kyf_scene::exit::{Exit, FULL_FROM, Form};
use kyf_scene::label::Label;
use kyf_scene::path::Leg;
use kyf_scene::{MIN_STROKE, Point, Rect};

/// Étiquettes d'un plan, au plus.
const MAX_LABELS: usize = 60_000;
/// Objets et cases lus pour tout placer, au plus. Un réseau de 2 000 équipements en demande vingt fois moins.
pub const MAX_WORK: usize = 50_000_000;
/// Cases par côté, au plus.
const CELLS: f64 = 256.0;
/// Places dans les cases de la grille des câbles, au plus : 32 Mo. Un réseau de 2 000 équipements en demande bien moins.
const MAX_ENTRIES: usize = 8_000_000;
/// Vide gardé entre une étiquette et ce qui l'entoure, en pixels d'écran : chacun se cale sur un pixel entier.
const MARGIN: f64 = 1.0;
/// Vide gardé entre une étiquette et un autre équipement, en pixels d'écran : presque autant qu'avec le sien. Au-delà de
/// 5, deux fois plus de noms finissent sur un câble.
const DEVICE_MARGIN: f64 = 5.0;
/// Sinus de l'angle sous lequel deux câbles vont dans le même sens : 20 degrés.
const PARALLEL: f64 = 0.342;
/// Un autre câble doit être au moins tant de fois plus loin d'un texte que le sien : sinon, on lirait le mauvais port.
const CLEARER: f64 = 1.5;
/// Jusqu'où chercher les câbles autour d'un texte, en pixels d'écran.
const REACH: f64 = 30.0;
/// De quoi couvrir la demi-épaisseur d'un câble au plus petit zoom, dans l'unité du plan.
const CABLE_MARGIN: f64 = 6.0;

/// Un morceau droit de câble.
struct Piece {
    cable: u32,
    /// Vrai pour l'ellipse d'un agrégat.
    ring: bool,
    a: Point,
    b: Point,
    /// Demi-épaisseur du trait, dans l'unité du plan.
    half: f64,
}

impl Piece {
    /// Vrai si ce morceau passe dans cette zone à ce zoom.
    fn crosses(&self, zone: &Rect, zoom: f64) -> bool {
        let half = self.half.max(MIN_STROKE / 2.0 / zoom) + MARGIN / 2.0 / zoom;
        crosses(self.a, self.b, &zone.expand(half))
    }
}

/// Ce qu'une étiquette trouve autour de son équipement, à un zoom donné.
pub struct Around<'a> {
    /// Ce qu'occupe son équipement.
    own: Rect,
    /// Ce qu'occupent les autres.
    bodies: Vec<Rect>,
    exits: Vec<&'a Exit>,
    pieces: Vec<&'a Piece>,
    zoom: f64,
}

impl Around<'_> {
    /// Combien de câbles passent dans cette zone ; `None` si elle touche un autre équipement, ou un renvoi.
    pub fn cables(&self, zone: &Rect) -> Option<usize> {
        let close = |body: &Rect| too_close(zone, self.zoom, &self.own, body);
        let back = zone.expand(MARGIN / self.zoom);
        if self.bodies.iter().any(close) || self.exits.iter().any(|exit| covers(exit, &back, self.zoom)) {
            return None;
        }
        let mut crossed: Vec<u32> = Vec::new();
        for piece in &self.pieces {
            if !crossed.contains(&piece.cable) && piece.crosses(zone, self.zoom) {
                crossed.push(piece.cable);
            }
        }
        Some(crossed.len())
    }
}

/// Ce que cache une étiquette posée sur son câble.
#[derive(Clone, Copy, Debug, Default)]
pub struct Under {
    /// Une ellipse.
    pub ring: bool,
    /// Un autre câble qui va dans le même sens : on ne saurait plus à qui elle est.
    pub beside: bool,
    /// Tant de câbles en tout.
    pub crossed: usize,
}

/// Le plan, vu par une étiquette qui cherche sa place.
pub struct Board {
    /// Ce qu'occupe chaque équipement, dans l'ordre du document.
    bodies: Vec<Rect>,
    body_grid: Grid,
    pieces: Vec<Piece>,
    piece_grid: Grid,
    /// À qui est chaque câble : à lui-même, ou à ceux qui partagent un texte avec lui.
    family: Vec<u32>,
    /// Les étiquettes posées, et le rang de ce qu'elles nomment.
    labels: Vec<(usize, Label)>,
    label_grid: Grid,
    /// Les renvois : leur cadre ne se couvre pas.
    exits: Vec<Exit>,
    exit_grid: Grid,
    /// Les câbles déjà comptés par l'essai en cours.
    crossed: Vec<u32>,
    left: usize,
    skipped: bool,
}

impl Board {
    /// `work` : objets et cases à lire, au plus.
    pub fn new(document: &Document, cables: &[Cable], exits: &[Exit], work: usize) -> Self {
        let bodies: Vec<Rect> = document.devices().iter().map(|device| signed(device).0).collect();
        let area = bodies
            .iter()
            .copied()
            .reduce(|all, one| all.union(&one))
            .unwrap_or(Rect::square(Point::default(), 0.0));
        let mut body_grid = Grid::new(&area, CELLS);
        for body in &bodies {
            body_grid.add(body);
        }
        let legs = |cable: &Cable| cable.paths.iter().map(|path| path.legs().len()).sum::<usize>();
        let mut pieces = Vec::with_capacity(cables.iter().map(legs).sum());
        let mut cuts = Cuts::default();
        for (rank, cable) in cables.iter().enumerate() {
            let mut add = |a: Point, b: Point, half: f64, ring: bool| {
                // Les ellipses et les courbes coupées s'ajoutent : un peu à la fois, sans doubler la place prise.
                if pieces.len() == pieces.capacity() {
                    pieces.reserve_exact(pieces.len() / 8 + 64);
                }
                pieces.push(Piece {
                    cable: rank as u32,
                    ring,
                    a,
                    b,
                    half,
                });
            };
            let half = cable.stroke.width / 2.0;
            for path in &cable.paths {
                let mut from = path.start();
                for leg in path.legs() {
                    match *leg {
                        // Le demi-cercle, pris comme un trait debout de sa largeur.
                        Leg::Bridge { center, radius } => {
                            add(
                                center,
                                Point::new(center.x, center.y - radius),
                                radius + half,
                                false,
                            );
                        }
                        // L'arrondi reste dans l'angle.
                        _ => cuts.follow(from, leg, |end| {
                            add(from, end, half, false);
                            from = end;
                        }),
                    }
                }
            }
            if let Some(ring) = &cable.ring {
                let points: Vec<Point> = ring.outline().collect();
                for (a, b) in points.iter().zip(points.iter().cycle().skip(1)) {
                    add(*a, *b, crate::RING_WIDTH / 2.0, true);
                }
            }
        }
        // Le trait d'un renvoi compte comme un câble, qui n'est à personne.
        let mut exit_grid = Grid::new(&area, CELLS);
        for (rank, exit) in exits.iter().enumerate() {
            exit_grid.add(&exit.reach(0.0));
            let trace = exit.trace(Form::Full, 1.0);
            pieces.extend(trace.windows(2).filter_map(|ends| match ends {
                [a, b] => Some(Piece {
                    cable: (cables.len() + rank) as u32,
                    ring: false,
                    a: *a,
                    b: *b,
                    half: exit.stroke.width / 2.0,
                }),
                _ => None,
            }));
        }
        let lines = pieces.iter().map(|piece| (piece.a, piece.b));
        let piece_grid = Grid::of_lines(&area, CELLS, lines, CABLE_MARGIN, MAX_ENTRIES);
        Self {
            bodies,
            body_grid,
            pieces,
            piece_grid,
            family: (0..cables.len() as u32).collect(),
            labels: Vec::new(),
            label_grid: Grid::new(&area, CELLS),
            exits: exits.to_vec(),
            exit_grid,
            crossed: Vec::new(),
            left: work,
            skipped: cuts.is_spent(),
        }
    }

    /// Dit quels câbles partagent un texte : ils ne se gênent pas.
    pub fn share(&mut self, family: Vec<u32>) {
        self.family = family;
    }

    /// Ce qu'occupe un équipement.
    pub fn body(&self, device: usize) -> Rect {
        self.bodies[device]
    }

    /// Vrai si des essais ont été abandonnés, faute de temps ou de place.
    pub fn skipped(&self) -> bool {
        self.skipped
    }

    /// Vrai s'il reste du temps pour un essai.
    pub fn has_time(&mut self) -> bool {
        let time = self.left > 0 && self.labels.len() < MAX_LABELS;
        self.skipped |= !time;
        time
    }

    /// Fait ce travail avec son temps à lui, sans prendre celui des étiquettes : elles seules disent si elles ont tout essayé.
    pub fn within<T>(&mut self, work: usize, does: impl FnOnce(&mut Self) -> T) -> T {
        let (left, skipped) = (std::mem::replace(&mut self.left, work), self.skipped);
        let done = does(self);
        (self.left, self.skipped) = (left, skipped);
        done
    }

    /// Combien d'équipements ce segment touche, sans compter ceux-là.
    pub fn bodies_under(&mut self, a: Point, b: Point, but: [usize; 2]) -> usize {
        let zone = Rect::from_points(a, b).expand(DEVICE_MARGIN);
        let mut hit = 0;
        let work = self.body_grid.visit(&zone, |rank| {
            let body = self.bodies[rank].expand(DEVICE_MARGIN);
            hit += usize::from(!but.contains(&rank) && crosses(a, b, &body));
            true
        });
        self.left = self.left.saturating_sub(work);
        hit
    }

    /// Vrai si cette zone touche un renvoi, à ce zoom ou de plus près.
    fn on_exit(&mut self, zone: &Rect, zoom: f64) -> bool {
        if self.exits.is_empty() {
            return false;
        }
        let zone = zone.expand(MARGIN / zoom);
        let mut hit = false;
        let work = self.exit_grid.visit(&zone, |rank| {
            hit = covers(&self.exits[rank], &zone, zoom);
            !hit
        });
        self.left = self.left.saturating_sub(work);
        hit
    }

    /// Vrai si cette zone touche un autre équipement que `own`, ou un renvoi, à ce zoom.
    pub fn on_device(&mut self, zone: &Rect, zoom: f64, own: usize) -> bool {
        if self.on_exit(zone, zoom) {
            return true;
        }
        let mut hit = false;
        let work = self.body_grid.visit(&zone.expand(DEVICE_MARGIN / zoom), |rank| {
            hit = rank != own && too_close(zone, zoom, &self.bodies[own], &self.bodies[rank]);
            !hit
        });
        self.left = self.left.saturating_sub(work);
        hit
    }

    /// Vrai si un câble passe dans cette zone à ce zoom.
    pub fn on_cable(&mut self, zone: &Rect, zoom: f64) -> bool {
        let mut hit = false;
        let work = self.piece_grid.visit(zone, |rank| {
            hit = self.pieces[rank].crosses(zone, zoom);
            !hit
        });
        self.left = self.left.saturating_sub(work);
        hit
    }

    /// Vrai si cette zone touche un équipement, quel qu'il soit, ou un renvoi, à ce zoom.
    pub fn on_any_device(&mut self, zone: &Rect, zoom: f64) -> bool {
        if self.on_exit(zone, zoom) {
            return true;
        }
        let zone = zone.expand(DEVICE_MARGIN / zoom);
        let mut hit = false;
        let work = self.body_grid.visit(&zone, |rank| {
            hit = self.bodies[rank].intersects(&zone);
            !hit
        });
        self.left = self.left.saturating_sub(work);
        hit
    }

    /// Ce que cache une étiquette posée sur un câble de `family`, qui va dans les directions `ways`. `whole` : tout compter,
    /// même quand elle gêne déjà.
    pub fn under(&mut self, zone: &Rect, zoom: f64, family: u32, ways: [Point; 2], whole: bool) -> Under {
        let mut found = Under::default();
        let crossed = &mut self.crossed;
        crossed.clear();
        let work = self.piece_grid.visit(zone, |rank| {
            let piece = &self.pieces[rank];
            if (self.family.get(piece.cable as usize) == Some(&family) && !piece.ring)
                || !piece.crosses(zone, zoom)
            {
                return true;
            }
            if piece.ring {
                found.ring = true;
                return whole;
            }
            let (x, y) = (piece.b.x - piece.a.x, piece.b.y - piece.a.y);
            let along = |way: Point| (x * way.y - y * way.x).abs() < PARALLEL * x.hypot(y);
            if ways.into_iter().any(along) {
                found.beside = true;
                if !whole {
                    return false;
                }
            }
            if !crossed.contains(&piece.cable) {
                crossed.push(piece.cable);
            }
            true
        });
        self.left = self.left.saturating_sub(work);
        found.crossed = crossed.len();
        found
    }

    /// Combien de câbles passent sous un texte posé à côté du sien. `zone` va jusqu'à son ancre, `back` est son fond seul.
    /// `None` s'il cache son propre câble ou une ellipse.
    pub fn next_to(&mut self, zone: &Rect, back: &Rect, zoom: f64, family: u32) -> Option<usize> {
        let crossed = &mut self.crossed;
        crossed.clear();
        let mut free = true;
        let work = self.piece_grid.visit(zone, |rank| {
            let piece = &self.pieces[rank];
            let own = self.family.get(piece.cable as usize) == Some(&family);
            if piece.crosses(if own { back } else { zone }, zoom) {
                free = !own && !piece.ring;
                if !crossed.contains(&piece.cable) {
                    crossed.push(piece.cable);
                }
            }
            free
        });
        self.left = self.left.saturating_sub(work);
        free.then_some(crossed.len())
    }

    /// Vrai si le câble le plus proche de ce fond est nettement le sien.
    pub fn is_clear(&mut self, back: &Rect, zoom: f64, family: u32) -> bool {
        let reach = REACH / zoom;
        let (mut own, mut other) = (reach, f64::INFINITY);
        let around = back.expand(reach);
        let work = self.piece_grid.visit(&around, |rank| {
            let piece = &self.pieces[rank];
            if !crosses(piece.a, piece.b, &around) {
                return true;
            }
            let nearest = if self.family.get(piece.cable as usize) == Some(&family) {
                &mut own
            } else {
                &mut other
            };
            *nearest = nearest.min(gap(piece.a, piece.b, back) - piece.half);
            true
        });
        self.left = self.left.saturating_sub(work);
        own < reach && other >= own * CLEARER
    }

    /// Ce qui est dans cette zone, autour de l'équipement `own` : de quoi comparer plusieurs places sans tout relire.
    pub fn around(&mut self, zone: &Rect, zoom: f64, own: usize) -> Around<'_> {
        let zone = zone.expand(DEVICE_MARGIN / zoom);
        let mut bodies = Vec::new();
        let mut work = self.body_grid.visit(&zone, |rank| {
            if rank != own && self.bodies[rank].intersects(&zone) {
                bodies.push(self.bodies[rank]);
            }
            true
        });
        let mut exits = Vec::new();
        if !self.exits.is_empty() {
            work += self.exit_grid.visit(&zone, |rank| {
                exits.push(&self.exits[rank]);
                true
            });
        }
        let mut pieces = Vec::new();
        work += self.piece_grid.visit(&zone, |rank| {
            let piece = &self.pieces[rank];
            if piece.crosses(&zone, zoom) {
                pieces.push(piece);
            }
            true
        });
        self.left = self.left.saturating_sub(work);
        Around {
            own: self.bodies[own],
            bodies,
            exits,
            pieces,
            zoom,
        }
    }

    /// Vrai si cette étiquette de `own` en toucherait une autre, à l'un des zooms où les deux s'écrivent.
    pub fn on_label(&mut self, label: &Label, own: usize) -> bool {
        self.on_label_but(label, own, |_| false)
    }

    /// [`Board::on_label`], sans compter celles que `skips` désigne.
    pub fn on_label_but(&mut self, label: &Label, own: usize, skips: impl Fn(&Label) -> bool) -> bool {
        let mut hit = false;
        self.near(label, own, |_, other| {
            hit = !skips(other);
            !hit
        });
        hit
    }

    /// Les numéros des étiquettes que celle-ci toucherait.
    pub fn hits(&mut self, label: &Label, own: usize) -> Vec<usize> {
        let mut found = Vec::new();
        self.near(label, own, |number, _| {
            found.push(number);
            true
        });
        found
    }

    /// Montre à `next` chaque étiquette que celle-ci de `own` toucherait, tant qu'il en veut.
    fn near(&mut self, label: &Label, own: usize, mut next: impl FnMut(usize, &Label) -> bool) {
        let widest = label.zone(label.from).expand(MARGIN / label.from);
        let work = self.label_grid.visit(&widest, |rank| {
            let (owner, other) = &self.labels[rank];
            let is_own = *owner == own && other.owner == label.owner;
            is_own || !touch(label, other) || next(rank, other)
        });
        self.left = self.left.saturating_sub(work);
    }

    /// Vrai si ce fond, à ce zoom, touche une étiquette écrite que `matters` retient.
    pub fn on_written(&mut self, back: &Rect, zoom: f64, matters: impl Fn(usize, &Label) -> bool) -> bool {
        let back = back.expand(MARGIN / zoom);
        let mut hit = false;
        self.label_grid.visit(&back, |number| {
            let label = &self.labels[number].1;
            hit = label.shows(zoom) && matters(number, label) && label.area(zoom).intersects(&back);
            !hit
        });
        hit
    }

    /// Pose une étiquette et rend son numéro.
    pub fn put(&mut self, label: Label, own: usize) -> usize {
        self.label_grid.add(&label.zone(label.from));
        self.labels.push((own, label));
        self.labels.len() - 1
    }

    /// Une étiquette posée s'arrête là où la suivante du même objet commence.
    pub fn end(&mut self, number: usize, zoom: f64) {
        self.labels[number].1.until = zoom;
    }

    /// Le numéro donné par l'objet qui a posé cette étiquette.
    pub fn owner(&self, number: usize) -> usize {
        self.labels[number].0
    }

    /// Une étiquette posée.
    pub fn label(&self, number: usize) -> &Label {
        &self.labels[number].1
    }

    /// Ôte toutes les étiquettes : elles n'étaient là que pour choisir les côtés.
    pub fn clear(&mut self) {
        self.labels.clear();
        self.label_grid.clear();
    }
}

/// Vrai si ces deux étiquettes se touchent à l'un des zooms où elles s'écrivent toutes les deux.
pub fn touch(a: &Label, b: &Label) -> bool {
    // De plus près, elles ne feront que s'écarter : le premier zoom qu'elles partagent suffit.
    let zoom = a.from.max(b.from);
    zoom < a.until.min(b.until) && a.zone(zoom).expand(MARGIN / zoom).intersects(&b.zone(zoom))
}

/// Vrai si une étiquette de l'équipement `own`, qui prend `zone`, est trop près de l'équipement `other`.
///
/// Deux équipements superposés n'ont pas de vide entre eux : leurs noms partent du même bord, sans mordre dessus.
fn too_close(zone: &Rect, zoom: f64, own: &Rect, other: &Rect) -> bool {
    let bites =
        |a: &Rect, b: &Rect| a.min.x < b.max.x && b.min.x < a.max.x && a.min.y < b.max.y && b.min.y < a.max.y;
    if bites(own, other) {
        bites(zone, other)
    } else {
        zone.expand(DEVICE_MARGIN / zoom).intersects(other)
    }
}

/// Vrai si le cadre de ce renvoi, ou son étiquette, touche cette zone à ce zoom ou de plus près. De plus près, la zone et chaque forme ne
/// font que rétrécir : il suffit de regarder le zoom où chacune commence.
fn covers(exit: &Exit, zone: &Rect, zoom: f64) -> bool {
    let nexts = exit.from_zoom.into_iter().skip(1).chain([f64::INFINITY]);
    let forms = Form::ALL.into_iter().zip(exit.from_zoom).zip(nexts);
    let mut shown = forms.filter(|((_, from), next)| *next > zoom && from < next);
    shown.any(|((form, from), _)| exit.area(form, from.max(zoom)).intersects(zone))
        || exit.tag.as_ref().is_some_and(|tag| {
            let texts = [FULL_FROM, tag.whole_from].map(|from| exit.tag_area(from.max(zoom)));
            texts.into_iter().flatten().any(|area| area.intersects(zone))
        })
}

/// Le vide entre un segment et un rectangle.
fn gap(a: Point, b: Point, area: &Rect) -> f64 {
    if crosses(a, b, area) {
        return 0.0;
    }
    let to_area = |point: Point| {
        let x = (area.min.x - point.x).max(point.x - area.max.x).max(0.0);
        let y = (area.min.y - point.y).max(point.y - area.max.y).max(0.0);
        x.hypot(y)
    };
    let (x, y) = (b.x - a.x, b.y - a.y);
    let length = x * x + y * y;
    let to_segment = |corner: Point| {
        let along = ((corner.x - a.x) * x + (corner.y - a.y) * y) / length;
        let along = if length > 0.0 { along.clamp(0.0, 1.0) } else { 0.0 };
        (corner.x - a.x - along * x).hypot(corner.y - a.y - along * y)
    };
    let corners = [
        area.min,
        area.max,
        Point::new(area.min.x, area.max.y),
        Point::new(area.max.x, area.min.y),
    ];
    let ends = [a, b].into_iter().map(to_area);
    ends.chain(corners.into_iter().map(to_segment))
        .fold(f64::INFINITY, f64::min)
}

/// Vrai si le segment touche le rectangle.
pub(crate) fn crosses(a: Point, b: Point, area: &Rect) -> bool {
    let (mut enter, mut leave) = (0.0_f64, 1.0_f64);
    for (start, step, low, high) in [
        (a.x, b.x - a.x, area.min.x, area.max.x),
        (a.y, b.y - a.y, area.min.y, area.max.y),
    ] {
        if step == 0.0 {
            if start < low || start > high {
                return false;
            }
        } else {
            let (first, second) = ((low - start) / step, (high - start) / step);
            enter = enter.max(first.min(second));
            leave = leave.min(first.max(second));
        }
    }
    enter <= leave
}
