//! La façade d'un équipement, en haut de l'onglet Ports : ses prises, deux par deux, comme sur l'appareil. [`kyf_app::details::front`] dit qui
//! est au-dessus de qui ; ici, combien de colonnes tiennent, et où va chaque case.

use super::Properties;
use super::panel::See;
use super::ports::{breadth, cell_id, named, option};
use crate::theme::{Palette, RADIUS_TOUCH, SMALL, regular, strong};
use crate::widgets::{bound_to, focus_ring, written};
use eframe::egui::{
    EventFilter, Id, Key, Modifiers, Rect, Response, Shape, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
    accesskit::Role, pos2, vec2,
};
use kyf_app::details::{self, Column, Front, PortLine, Socket};
use kyf_app::files::Work;
use kyf_app::model::ObjectId;

/// La hauteur d'une case, et l'écart avec sa voisine.
const HEIGHT: f32 = 22.0;
const GAP: f32 = 3.0;
/// Sa largeur, au moins et au plus.
const SIDE: (f32, f32) = (20.0, 30.0);
/// Ce qu'elle laisse autour d'un numéro, puis d'un nom.
const AROUND: (f32, f32) = (6.0, 12.0);
/// Le petit espace entre deux groupes de prises.
const APART: f32 = 6.0;
/// Combien de colonnes par groupe.
const GROUP: usize = 6;
/// Entre deux blocs, côte à côte puis l'un sous l'autre.
const BLOCKS: Vec2 = vec2(18.0, 9.0);
/// Le préfixe d'une série, au-dessus de son bloc.
const LABEL: f32 = 17.0;

/// Combien de colonnes tiennent dans cette largeur, et si les groupes y sont espacés. `most` : celles de la plus longue série.
fn across(width: f32, side: f32, most: usize) -> (usize, bool) {
    let takes = |count: usize, apart: f32| {
        let groups = count.div_ceil(GROUP).saturating_sub(1);
        count as f32 * (side + GAP) - GAP + groups as f32 * apart <= width
    };
    for apart in [APART, 0.0] {
        if takes(most, apart) {
            return (most, apart > 0.0);
        }
    }
    // Coupée, une série se coupe là où un vrai switch a un espace : 1 à 24, puis 25 à 48.
    let fits = ((width + GAP) / (side + GAP)) as usize;
    let whole = match fits {
        fits if fits >= 2 * GROUP => fits - fits % (2 * GROUP),
        fits if fits >= GROUP => GROUP,
        fits => fits.max(1),
    };
    (whole, takes(whole, APART))
}

/// Où va chaque chose dans la façade, depuis son coin.
#[derive(Default)]
struct Places<'a> {
    /// Dans l'ordre des numéros, série par série.
    cells: Vec<(&'a Socket, Rect)>,
    labels: Vec<(&'a str, Rect)>,
    height: f32,
}

/// La taille d'un bloc de ces colonnes.
fn extent(columns: &[Column], rows: usize, side: f32, apart: f32) -> Vec2 {
    let gaps = columns.iter().skip(1).filter(|column| column.is_apart).count();
    vec2(
        columns.len() as f32 * (side + GAP) - GAP + gaps as f32 * apart,
        rows as f32 * (HEIGHT + GAP) - GAP,
    )
}

/// Pose la façade dans cette largeur. `texts` : la place que demande un texte.
fn places<'a>(front: &'a Front, width: f32, texts: &dyn Fn(&str) -> f32) -> Places<'a> {
    let sockets = front.series.iter().flat_map(|series| &series.columns);
    let sockets = sockets.flat_map(|column| column.ports.iter().flatten());
    let need = sockets.map(|socket| texts(&socket.text)).fold(0.0, f32::max);
    let need = (need + AROUND.0).clamp(SIDE.0, width.max(SIDE.0));
    let most = front.series.iter().map(|series| series.columns.len()).max();
    let (across, is_airy) = across(width, need, most.unwrap_or_default());
    let apart = if is_airy { APART } else { 0.0 };
    let groups = if is_airy {
        across.div_ceil(GROUP).saturating_sub(1)
    } else {
        0
    };
    let side = (width + GAP - groups as f32 * apart) / across as f32 - GAP;
    let side = side.min(SIDE.1).max(need).floor();

    // À côté d'autres prises, « 1 » seul ne dirait pas laquelle.
    let has_labels = front.series.len() > usize::from(front.names.is_empty());
    let mut all = Places::default();
    // Le coin du prochain bloc, le bas de la ligne, et si un bloc peut s'y poser à côté.
    let (mut at, mut bottom, mut is_open) = (pos2(0.0, 0.0), 0.0_f32, false);
    let down = |bottom: f32| if bottom > 0.0 { bottom + BLOCKS.y } else { 0.0 };
    for series in &front.series {
        let label = if has_labels { LABEL } else { 0.0 };
        for (rank, columns) in series.columns.chunks(across).enumerate() {
            let size = extent(columns, series.rows, side, apart);
            let named = if has_labels && rank == 0 {
                texts(&series.name).ceil() + 2.0
            } else {
                0.0
            };
            let wide = size.x.max(named).min(width);
            let is_beside = is_open && rank == 0 && at.x + wide <= width && series.columns.len() <= across;
            if !is_beside {
                at = pos2(0.0, down(bottom));
            }
            let mut top = at.y;
            if rank == 0 && has_labels {
                let place = Rect::from_min_size(at, vec2(wide, label - 2.0));
                all.labels.push((&series.name, place));
                top += label;
            }
            let mut left = at.x;
            for (place, column) in columns.iter().enumerate() {
                if place > 0 && column.is_apart {
                    left += apart;
                }
                for (row, socket) in column.ports.iter().enumerate() {
                    let corner = pos2(left, top + row as f32 * (HEIGHT + GAP));
                    let cell = Rect::from_min_size(corner, vec2(side, HEIGHT));
                    all.cells.extend(socket.iter().map(|socket| (socket, cell)));
                }
                left += side + GAP;
            }
            bottom = bottom.max(top + size.y);
            at.x += wide + BLOCKS.x;
            // À côté de la suite d'une série, un préfixe ne serait pas à sa hauteur.
            is_open = rank == 0;
        }
    }

    let wide = |socket: &Socket| {
        (texts(&socket.text) + AROUND.1)
            .clamp(SIDE.1.min(width), width)
            .ceil()
            .min(width)
    };
    let whole: f32 = front.names.iter().map(|socket| wide(socket) + GAP).sum::<f32>() - GAP;
    let is_beside = at.x > 0.0 && at.x + whole <= width;
    let mut corner = if is_beside {
        at + vec2(0.0, if is_open && has_labels { LABEL } else { 0.0 })
    } else {
        pos2(0.0, down(bottom))
    };
    let start = corner.x;
    for socket in &front.names {
        let size = vec2(wide(socket), HEIGHT);
        if corner.x > start && corner.x + size.x > width {
            corner = pos2(start, corner.y + HEIGHT + GAP);
        }
        all.cells.push((socket, Rect::from_min_size(corner, size)));
        corner.x += size.x + GAP;
        bottom = bottom.max(corner.y + HEIGHT);
    }
    all.height = bottom;
    all
}

/// Où mène une touche, depuis la case de ce rang. Gauche et droite restent dans la rangée ; haut et bas vont à l'autre port de la paire, puis
/// au bloc suivant.
fn beside(cells: &[(&Socket, Rect)], rank: usize, key: Key) -> usize {
    let Some((_, own)) = cells.get(rank) else {
        return rank;
    };
    let others = cells.iter().enumerate().map(|(rank, (_, place))| (rank, place));
    let apart = |place: &Rect| (place.center().x - own.center().x).abs();
    let nearest = |sign: f32| {
        let side = others.clone().filter(|(_, place)| {
            place.top() == own.top() && (place.center().x - own.center().x) * sign > 0.0
        });
        side.min_by(|a, b| apart(a.1).total_cmp(&apart(b.1)))
    };
    let over = |sign: f32| {
        let away = |place: &Rect| (place.top() - own.top()) * sign;
        let rows = others.clone().filter(move |(_, place)| away(place) > 0.0);
        // La même colonne d'abord, dans la rangée la plus proche : une place vide se saute.
        let same = rows
            .clone()
            .filter(|(_, place)| place.x_range().intersects(own.x_range()));
        let near = |a: &(usize, &Rect), b: &(usize, &Rect)| {
            let rows = away(a.1).total_cmp(&away(b.1));
            rows.then(apart(a.1).total_cmp(&apart(b.1)))
        };
        same.min_by(near).or_else(|| rows.min_by(near))
    };
    let found = match key {
        Key::ArrowRight => nearest(1.0),
        Key::ArrowLeft => nearest(-1.0),
        Key::ArrowDown => over(1.0),
        Key::ArrowUp => over(-1.0),
        Key::Home => others.clone().next(),
        Key::End => others.clone().next_back(),
        _ => None,
    };
    found.map_or(rank, |(rank, _)| rank)
}

/// La touche pressée sur cette case, si elle mène à une autre.
fn pressed(ui: &Ui, id: Id) -> Option<Key> {
    if !ui.memory(|memory| memory.has_focus(id)) {
        return None;
    }
    let filter = EventFilter {
        horizontal_arrows: true,
        vertical_arrows: true,
        ..EventFilter::default()
    };
    ui.memory_mut(|memory| memory.set_focus_lock_filter(id, filter));
    let mut keys = [
        Key::ArrowDown,
        Key::ArrowUp,
        Key::ArrowRight,
        Key::ArrowLeft,
        Key::Home,
        Key::End,
    ]
    .into_iter();
    ui.input_mut(|input| keys.find(|key| input.consume_key(Modifiers::NONE, *key)))
}

impl Properties {
    /// La façade : une case par port. Pleine, il est relié ; en pointillés, il est coupé.
    pub(super) fn front(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        key: &(Work, ObjectId),
        (front, lines): (&Front, &[PortLine]),
    ) {
        let width = ui.available_width();
        let Places {
            cells,
            labels,
            height,
        } = places(front, width, &|text| breadth(ui, text, strong(SMALL)));
        let (_, whole) = ui.allocate_space(vec2(width, height));
        let builder = UiBuilder::new()
            .max_rect(whole)
            .scope_id(Id::unique("Façade des ports"))
            .accessibility_role(Role::ListBox)
            .accessibility_label(details::FRONT);
        let ui = &mut ui.new_child(builder);
        bound_to(ui, whole.intersect(ui.clip_rect()));
        ui.ctx()
            .accesskit_node_builder(ui.unique_id(), |node| node.set_multiselectable());
        let from = whole.min.to_vec2();
        for (text, place) in labels {
            let place = place.translate(from);
            written(
                ui,
                text,
                regular(SMALL),
                see.palette.second,
                place.min,
                place.size(),
            );
        }
        let changes = see.session.changes();
        let line_of = |rank: usize| cells.get(rank).and_then(|(socket, _)| lines.get(socket.line));
        let stop = self.ports.cell.clone();
        let stop = stop.or_else(|| line_of(0).map(|line| line.id.clone()));
        let mut goes = None;
        for (rank, (socket, place)) in cells.iter().enumerate() {
            let Some(line) = lines.get(socket.line) else {
                continue;
            };
            let place = place.translate(from);
            let id = cell_id(key, &line.id);
            goes = goes.or(pressed(ui, id).map(|key| beside(&cells, rank, key)));
            let is_on = self.ports.checked.contains(&line.id);
            let response = option(ui, place, id, stop.as_ref() == Some(&line.id));
            self.own.push(id);
            named(ui, &response, line, is_on, (rank, cells.len()));
            if response.clicked() {
                self.ports.cell = Some(line.id.clone());
                ui.memory_mut(|memory| memory.request_focus(id));
                if changes {
                    self.ports.turn(&line.id);
                } else {
                    self.ports.unfold(line.id.clone());
                }
            }
            cell(ui, see.palette, place, (line, &socket.text, is_on), &response);
            if response.hovered() {
                response.on_hover_text(line.spoken());
            }
        }
        if let Some(line) = goes.and_then(line_of) {
            self.ports.cell = Some(line.id.clone());
            ui.memory_mut(|memory| memory.request_focus(cell_id(key, &line.id)));
        }
    }
}

fn cell(
    ui: &Ui,
    palette: &Palette,
    rect: Rect,
    (line, text, is_on): (&PortLine, &str, bool),
    response: &Response,
) {
    let painter = ui.painter();
    // Choisi, il a un second trait autour de lui : jamais le magenta, qui est pour le plan et le clavier.
    let inner = if is_on { rect.shrink(3.0) } else { rect };
    let (fill, ink) = match (line.is_wired, response.hovered()) {
        (true, _) => (palette.ink, palette.on_ink),
        (false, true) => (palette.active, palette.on_active),
        (false, false) => (palette.field, palette.ink),
    };
    painter.rect_filled(inner, RADIUS_TOUCH, fill);
    if line.is_disabled {
        // Coupé et relié : le fond plein reste, et les pointillés passent autour.
        let edge = if line.is_wired { rect } else { inner }.shrink(0.5);
        let corners = [
            edge.left_top(),
            edge.right_top(),
            edge.right_bottom(),
            edge.left_bottom(),
            edge.left_top(),
        ];
        let color = if line.is_wired {
            palette.surface
        } else {
            palette.border
        };
        painter.extend(Shape::dashed_line(&corners, Stroke::new(1.0, color), 3.0, 3.0));
    } else if !line.is_wired {
        let edge = Stroke::new(1.0, palette.border);
        painter.rect_stroke(inner, RADIUS_TOUCH, edge, StrokeKind::Inside);
    }
    if is_on {
        let edge = Stroke::new(2.0, palette.ink);
        painter.rect_stroke(rect, RADIUS_TOUCH, edge, StrokeKind::Inside);
    }
    let font = if is_on { strong(SMALL) } else { regular(SMALL) };
    let galley = painter.layout_no_wrap(text.to_owned(), font.clone(), ink);
    if galley.size().x <= inner.width() {
        painter.galley(rect.center() - galley.size() / 2.0, galley, ink);
    } else {
        let at = inner.min + vec2(2.0, 0.0);
        written(ui, text, font, ink, at, inner.size() - vec2(3.0, 0.0));
    }
    focus_ring(ui, response, rect, palette);
}
