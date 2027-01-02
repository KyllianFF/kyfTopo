//! Les numéros des points : dans la liste, et les mêmes sur le plan, à côté de ce qu'ils mettent en cause.
//!
//! La fenêtre les peint par-dessus le plan. Ils ne sont ni dans la scène, ni dans la session : un export, un aperçu ou le fichier ne
//! peuvent pas les avoir.

use crate::home::cut;
use crate::theme::{self, Palette, strong};
use eframe::egui::{
    Color32, CursorIcon, Painter, Pos2, Rect, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2,
    vec2,
};
use kyf_app::focus::Target;
use kyf_app::model::{Document, ObjectId, one_line};
use kyf_app::plan::Plan;
use kyf_app::review::{Finding, Review, texts};
use kyf_app::session::Session;
use kyf_scene::{NAMES_FROM, Point, Shape};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Le côté d'un carré. Plusieurs chiffres l'élargissent.
pub const SIDE: f32 = 18.0;
const TEXT: f32 = 12.0;
/// Un chiffre, puis ce qui l'entoure.
const DIGIT: (f32, f32) = (8.0, 6.0);
/// Le tour de la couleur du plan : il détache le numéro d'un câble de la même teinte.
const EDGE: f32 = 1.5;
/// Entre un numéro et son équipement.
const AWAY: f32 = 3.0;
/// D'un essai à l'autre, le long d'un câble, puis combien d'essais de chaque côté du milieu.
const STEP: f32 = 7.0;
const TRIES: usize = 60;
/// Le côté d'une case de [`Board`].
const CELL: f32 = 64.0;
/// Combien s'en posent au plus : au-delà, le plan ne se lirait plus. Ceux du point choisi passent d'abord.
const MOST: usize = 300;
/// Combien d'équipements du point choisi ont leur nom écrit quoi qu'il arrive.
pub const NAMED: usize = 40;
/// La largeur d'un nom, au plus, ce qui l'entoure, et ce qui le sépare de son équipement.
const NAME: f32 = 150.0;
const AROUND: Vec2 = vec2(3.0, 1.0);
/// De combien le cadre d'un équipement choisi dépasse, quand il est petit.
const FRAMED: f32 = 6.0;

/// La largeur d'un carré qui porte ce texte.
pub fn width(text: &str) -> f32 {
    SIDE.max(text.len() as f32 * DIGIT.0 + DIGIT.1)
}

/// Un numéro dans son carré.
pub fn paint(painter: &Painter, place: Rect, text: &str, palette: &Palette) {
    painter.rect_filled(place, 2, palette.warning);
    let galley = painter.layout_no_wrap(text.to_owned(), strong(TEXT), palette.surface);
    let at = place.center() - galley.size() / 2.0;
    painter.galley(at, galley, Color32::PLACEHOLDER);
}

/// Un objet qu'un point, ou plusieurs, mettent en cause.
struct Mark {
    object: ObjectId,
    /// Par où passe un câble, dans le plan. `None` : c'est un équipement.
    way: Option<Vec<Point>>,
    /// Le renvoi d'un câble qui quitte la page : son trait dépend du zoom.
    exit: Option<usize>,
    /// Le premier de ses points.
    rank: usize,
    /// Il en a d'autres.
    has_more: bool,
    /// Le point choisi en est un.
    is_chosen: bool,
}

impl Mark {
    fn text(&self) -> String {
        let more = if self.has_more { "+" } else { "" };
        format!("{}{more}", self.rank + 1)
    }
}

/// Ce dont les numéros dépendent : tant que rien n'en change, les mêmes objets en ont un.
struct Of {
    review: Arc<Review>,
    plan: Arc<Plan>,
    document: Arc<Document>,
    chosen: Option<usize>,
}

/// Ce qu'une place couvre.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Hides {
    Text,
    Icon,
    Mark,
}

/// Ce qui se lit dans la fenêtre, rangé par cases : chercher une place libre ne regarde que ses voisins.
pub(crate) struct Board {
    free: Rect,
    columns: usize,
    cells: Vec<Vec<(Rect, Hides)>>,
}

impl Board {
    pub fn new(session: &Session, whole: Rect, free: Rect) -> Self {
        let columns = (free.width().max(0.0) / CELL) as usize + 1;
        let rows = (free.height().max(0.0) / CELL) as usize + 1;
        let mut board = Self {
            free,
            columns,
            cells: vec![Vec::new(); columns * rows],
        };
        let point = |at: Pos2| Point::new(f64::from(at.x - whole.left()), f64::from(at.y - whole.top()));
        let area = kyf_scene::Rect::from_points(point(free.min), point(free.max));
        for (place, is_text) in session.readable(&area) {
            let kind = if is_text { Hides::Text } else { Hides::Icon };
            board.add(on_window(whole, place.min, place.max), kind);
        }
        board
    }

    /// Les cases que touche cette place, sans sortir du plan libre.
    fn near(&self, place: Rect) -> impl Iterator<Item = usize> + use<> {
        let (columns, rows) = (self.columns, self.cells.len() / self.columns);
        let cell = |at: f32, most: usize| ((at / CELL).max(0.0) as usize).min(most - 1);
        let (low, high) = (place.min - self.free.min, place.max - self.free.min);
        let across = cell(low.x, columns)..=cell(high.x, columns);
        let down = cell(low.y, rows)..=cell(high.y, rows);
        down.flat_map(move |row| across.clone().map(move |column| row * columns + column))
    }

    pub fn add(&mut self, place: Rect, kind: Hides) {
        if !place.intersects(self.free) {
            return;
        }
        for cell in self.near(place) {
            if let Some(cell) = self.cells.get_mut(cell) {
                cell.push((place, kind));
            }
        }
    }

    /// Combien gêne quelque chose posé là. Zéro : rien n'est caché. Un texte ou un numéro caché gêne le plus.
    pub fn harm(&self, place: Rect) -> usize {
        let cells = self.near(place).filter_map(|cell| self.cells.get(cell));
        let under = cells.flatten().filter(|(own, _)| own.intersects(place));
        let worst = under
            .map(|(_, kind)| if *kind == Hides::Icon { 1 } else { 4 })
            .max();
        worst.unwrap_or(0) + 2 * usize::from(!self.free.contains_rect(place))
    }

    /// La première de ces places où rien ne se cache. Aucune : celle qui gêne le moins. `None` : aucune ne se verrait.
    fn take(&mut self, seats: Vec<Rect>) -> Option<Rect> {
        let mut best: Option<(usize, Rect)> = None;
        for place in seats {
            // Un pixel entier : le carré et son chiffre restent nets.
            let place = Rect::from_min_size(place.min.round(), place.size());
            if !self.free.intersects(place) {
                continue;
            }
            let harm = self.harm(place.expand(EDGE));
            if best.is_none_or(|(least, _)| harm < least) {
                best = Some((harm, place));
            }
            if harm == 0 {
                break;
            }
        }
        let (_, place) = best?;
        self.add(place.expand(EDGE), Hides::Mark);
        Some(place)
    }
}

pub(crate) fn on_window(whole: Rect, min: Point, max: Point) -> Rect {
    let pos = |point: Point| whole.min + vec2(point.x as f32, point.y as f32);
    Rect::from_min_max(pos(min), pos(max))
}

/// Les numéros du plan, d'une image à l'autre.
#[derive(Default)]
pub struct Marks {
    of: Option<Of>,
    all: Vec<Mark>,
    /// Ce qui s'y touche, à la dernière image.
    places: Vec<Rect>,
}

impl Marks {
    /// Il n'y en a plus.
    pub fn hide(&mut self) {
        *self = Self::default();
    }

    /// Ce qui s'y touche : le plan n'en prend pas les clics.
    pub fn places(&self) -> &[Rect] {
        &self.places
    }

    fn suit(&mut self, review: &Arc<Review>, chosen: Option<usize>, session: &Session) {
        let (plan, document) = (session.plan(), session.shared());
        let is_same = self.of.as_ref().is_some_and(|of| {
            Arc::ptr_eq(&of.review, review)
                && Arc::ptr_eq(&of.plan, plan)
                && Arc::ptr_eq(&of.document, document)
                && of.chosen == chosen
        });
        if is_same {
            return;
        }
        self.all = gather(&review.findings, chosen, session);
        self.of = Some(Of {
            review: Arc::clone(review),
            plan: Arc::clone(plan),
            document: Arc::clone(document),
            chosen,
        });
    }

    /// Les pose sur le plan. `chosen` : le rang du point choisi. `free` : ce que les barres laissent du plan. `is_busy` : une main tient
    /// quelque chose, et un clic est pour le plan. `pans` : le plan glisse, et garde son curseur. Rend le rang du point dont on
    /// vient de cliquer le numéro.
    pub fn show(
        &mut self,
        ui: &Ui,
        palette: &Palette,
        (review, chosen, named): (&Arc<Review>, Option<usize>, &[ObjectId]),
        session: &Session,
        (free, is_busy, pans): (Rect, bool, bool),
    ) -> Option<usize> {
        self.suit(review, chosen, session);
        self.places.clear();
        let whole = ui.max_rect();
        let painter = ui.painter_at(whole);
        // De loin, seulement ceux du point choisi : les autres se toucheraient tous.
        let is_far = session.view().zoom < NAMES_FROM;
        let mut board = Board::new(session, whole, free);
        let moves = !session.aside().is_empty();
        let mut pressed = None;
        // Le plan n'écrit rien de si loin : ce sont les seuls noms à lire, et les numéros les évitent.
        let names = if is_far { named } else { &[] };
        for id in names.iter().filter(|id| !session.hides(id.as_str())) {
            name((ui, &painter), id, session, palette, (whole, &mut board));
        }
        let mut taken = Vec::new();
        for mark in &self.all {
            if is_far && !mark.is_chosen || moves && session.is_moving(&mark.object) {
                continue;
            }
            let text = mark.text();
            let size = vec2(width(&text), SIDE);
            let Some(place) = board.take(seats(mark, size, session, whole)) else {
                continue;
            };
            taken.push(place);
            let edge = Stroke::new(EDGE, theme::background(ui.ctx()));
            painter.rect_stroke(place, 2, edge, StrokeKind::Outside);
            paint(&painter, place, &text, palette);
            if !is_busy {
                // Pas un arrêt de Tab : la liste dit déjà chaque point.
                let id = ui.scope_id().with(("numéro", mark.object.as_str()));
                let response = ui.interact(place, id, Sense::CLICK);
                let spoken = texts::shows(mark.rank, mark.has_more);
                response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &spoken));
                let response = if pans {
                    response
                } else {
                    response.on_hover_cursor(CursorIcon::PointingHand)
                };
                if response.clicked() {
                    pressed = Some(mark.rank);
                }
            }
            if taken.len() == MOST {
                break;
            }
        }
        if !is_busy {
            self.places = taken;
        }
        pressed
    }
}

/// Les objets à numéroter, ceux du point choisi d'abord, puis dans l'ordre de la liste. Un câble en cause passe avant ses équipements, et
/// un agrégat n'a qu'un numéro, sur le premier de ses câbles. Ce qui n'est plus dans le schéma n'en a pas.
fn gather(findings: &[Finding], chosen: Option<usize>, session: &Session) -> Vec<Mark> {
    let document = session.document();
    let has_links = findings.iter().any(|finding| !finding.links.is_empty());
    let links: HashSet<&ObjectId> = document
        .links()
        .iter()
        .filter(|_| has_links)
        .map(|link| &link.id)
        .collect();
    let mut ways: HashMap<&str, Vec<Point>> = HashMap::new();
    if has_links {
        for item in &session.scene().items {
            if let Shape::Path { path, .. } = &item.shape {
                ways.entry(&*item.object)
                    .or_insert_with(|| path.points().collect());
            }
        }
    }
    let plan = session.plan();
    // Le renvoi d'un câble, et le premier de ses câbles : tous n'y ont qu'un numéro.
    let exit = |link: &ObjectId| {
        let Some(Target::Exit(rank)) = plan.target(link.as_str()) else {
            return None;
        };
        let beyond = plan.document().beyond()?;
        let first = beyond.leads.get(rank)?.links.first()?;
        Some((rank, &beyond.document.links().get(*first)?.id))
    };
    let (mut all, mut known): (Vec<Mark>, HashMap<&ObjectId, usize>) = Default::default();
    for (rank, finding) in findings.iter().enumerate() {
        let mut lines = finding
            .links
            .iter()
            .filter(|id| links.contains(id) && (ways.contains_key(id.as_str()) || exit(id).is_some()));
        let objects: Vec<&ObjectId> = if finding.links.is_empty() {
            finding
                .devices
                .iter()
                .filter(|id| document.device(id).is_some())
                .collect()
        } else {
            lines.next().into_iter().collect()
        };
        let is_chosen = chosen == Some(rank);
        for object in objects {
            let (exit, object) = exit(object).map_or((None, object), |(rank, first)| (Some(rank), first));
            if let Some(own) = known.get(object).and_then(|own| all.get_mut(*own)) {
                own.has_more = true;
                own.is_chosen |= is_chosen;
                continue;
            }
            known.insert(object, all.len());
            all.push(Mark {
                object: object.clone(),
                way: ways.get(object.as_str()).cloned(),
                exit,
                rank,
                has_more: false,
                is_chosen,
            });
        }
    }
    all.sort_by_key(|mark| !mark.is_chosen);
    all
}

/// Écrit le nom d'un équipement à côté de lui, comme le plan le ferait de plus près.
fn name(
    (ui, painter): (&Ui, &Painter),
    id: &ObjectId,
    session: &Session,
    palette: &Palette,
    (whole, board): (Rect, &mut Board),
) {
    let device = session.document().device(id);
    let Some((device, icon)) = device.zip(icon(id, session, whole)) else {
        return;
    };
    let galley = cut(ui, &one_line(&device.name), strong(TEXT), palette.ink, NAME);
    let size = galley.size() + 2.0 * AROUND;
    let middle = icon.center() - size / 2.0;
    let corners = [
        pos2(icon.right(), middle.y),
        pos2(icon.left() - size.x, middle.y),
        pos2(middle.x, icon.bottom()),
        pos2(middle.x, icon.top() - size.y),
    ];
    let seats = corners.map(|corner| Rect::from_min_size(corner, size)).to_vec();
    let Some(place) = board.take(seats) else {
        return;
    };
    painter.rect_filled(place, 0, theme::background(painter.ctx()));
    painter.galley(place.min + AROUND, galley, palette.ink);
}

/// La place d'un équipement dans la fenêtre, avec ce qui l'entoure quand il est choisi.
fn icon(id: &ObjectId, session: &Session, whole: Rect) -> Option<Rect> {
    let place = session.place(id)?;
    let away = if session.is_selected(id) { FRAMED } else { 0.0 };
    Some(on_window(whole, place.min, place.max).expand(away))
}

/// Les places possibles, de la meilleure à la dernière.
fn seats(mark: &Mark, size: Vec2, session: &Session, whole: Rect) -> Vec<Rect> {
    let view = session.view();
    let exit = mark.exit.and_then(|rank| session.plan().exit(rank));
    let exit: Option<Vec<Point>> = exit.map(|exit| view.exit(exit, true).path.points().collect());
    let Some(way) = exit.as_ref().or(mark.way.as_ref()) else {
        let Some(icon) = icon(&mark.object, session, whole) else {
            return Vec::new();
        };
        if !icon.expand(AWAY + size.x).intersects(whole) {
            return Vec::new();
        }
        let (left, right) = (icon.left() - AWAY - size.x, icon.right() + AWAY);
        let (high, low) = (icon.top(), icon.bottom() - size.y);
        let (above, under) = (icon.top() - AWAY - size.y, icon.bottom() + AWAY);
        let corners = [
            (left, high),
            (right, high),
            (left, low),
            (right, low),
            (left, above),
            (right, above),
            (left, under),
            (right, under),
        ];
        return corners
            .map(|(x, y)| Rect::from_min_size(pos2(x, y), size))
            .to_vec();
    };
    let way: Vec<Pos2> = way
        .iter()
        .map(|point| view.to_screen(*point))
        .map(|point| whole.min + vec2(point.x as f32, point.y as f32))
        .collect();
    let length: f32 = way.windows(2).map(|ends| ends[0].distance(ends[1])).sum();
    let along = |mut left: f32| {
        for ends in way.windows(2) {
            let own = ends[0].distance(ends[1]);
            if own > 0.0 && left <= own {
                return Some(ends[0].lerp(ends[1], left / own));
            }
            left -= own;
        }
        None
    };
    // Du milieu vers les bouts : il se pose ainsi juste à côté de l'étiquette du câble.
    let middle = length / 2.0;
    let steps = (0..TRIES).map(|step| step as f32 * STEP.max(length / 2.0 / TRIES as f32));
    let places = steps.take_while(|by| *by <= middle).flat_map(|by| {
        let ways = [Some(middle - by), (by > 0.0).then_some(middle + by)];
        ways.into_iter().flatten()
    });
    let places = places.filter_map(along).filter(|at| whole.contains(*at));
    places.map(|at| Rect::from_center_size(at, size)).collect()
}
