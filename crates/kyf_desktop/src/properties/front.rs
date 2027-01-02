//! La façade d'un équipement, en haut de l'onglet Ports : ses prises, deux par deux, comme sur l'appareil. [`kyf_app::details::front`] dit qui
//! est au-dessus de qui ; ici, combien de colonnes tiennent, et où va chaque case.

use super::Properties;
use super::panel::See;
use super::pieces::{Note, Tone};
use super::ports::{ROWS, breadth, cell_id, is_pointed, named, option};
use crate::theme::{Palette, RADIUS_TOUCH, SMALL, regular, strong};
use crate::widgets::{bound_to, focus_ring, written};
use eframe::egui::{
    Color32, EventFilter, Id, Key, Modifiers, Rect, Shape, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
    accesskit::Role, pos2, vec2,
};
use kyf_app::details::{self, Column, Front, PortLine, Series, Socket};
use kyf_app::files::Work;
use kyf_app::model::{ObjectId, PortMode};
use kyf_scene::theme::Theme as Scene;
use std::iter;

/// La hauteur d'une case, et l'écart avec sa voisine.
const HEIGHT: f32 = 22.0;
const GAP: f32 = 3.0;
/// Sa largeur, au moins et au plus.
const SIDE: (f32, f32) = (22.0, 24.0);
/// Celle d'une case à son nom, au moins.
const NAMED: f32 = 30.0;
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
/// Plus haute, la façade pousserait la liste hors du tiroir : elle ne se montre pas. Deux switchs empilés de 48 ports et leurs montants en prennent
/// un peu plus de la moitié.
const MOST_HEIGHT: f32 = 480.0;
/// Dans la légende : la taille d'une case, ce qui la sépare de son mot, la hauteur d'une ligne, puis l'écart entre deux colonnes et avec la
/// façade.
const MARK: Vec2 = vec2(16.0, 13.0);
const AFTER_MARK: f32 = 6.0;
const LINE: f32 = 20.0;
const APARTS: Vec2 = vec2(14.0, 7.0);

/// La mesure des cases : combien de colonnes de suite, leur largeur, et le petit espace devant celles qui sont à part.
#[derive(Clone, Copy)]
struct Grid {
    count: usize,
    side: f32,
    apart: f32,
}

impl Grid {
    /// Les morceaux d'une série, l'un sous l'autre. Un port 0 posé devant reste avec le premier, sans compter.
    fn cut<'a>(&self, series: &'a Series) -> impl Iterator<Item = &'a [Column]> + use<'a> {
        let ahead = usize::from(series.has_zero_ahead && self.count > 1);
        let first = (self.count + ahead).min(series.columns.len());
        let (first, rest) = series.columns.split_at(first);
        iter::once(first).chain(rest.chunks(self.count))
    }

    /// Ces colonnes, et où chacune commence. Ce qui se mesure et ce qui se dessine passent par là.
    fn lay<'a>(self, columns: &'a [Column]) -> impl Iterator<Item = (f32, &'a Column)> + use<'a> {
        let mut next = 0.0;
        columns.iter().enumerate().map(move |(rank, column)| {
            let apart = if rank > 0 && column.is_apart {
                self.apart
            } else {
                0.0
            };
            let left = next + apart;
            next = left + self.side + GAP;
            (left, column)
        })
    }

    fn breadth(self, columns: &[Column]) -> f32 {
        self.lay(columns).last().map_or(0.0, |(left, _)| left + self.side)
    }

    /// La mesure qui tient dans cette largeur, pour toutes les séries. `need` : ce que demande un numéro.
    fn fit(all: &[Series], width: f32, need: f32) -> Self {
        let holds = |grid: &Self| {
            let mut cuts = all.iter().flat_map(|series| grid.cut(series));
            cuts.all(|columns| grid.breadth(columns) <= width)
        };
        let most = all.iter().map(|series| series.columns.len()).max();
        let most = most.unwrap_or_default().max(1);
        // Coupée, une série se coupe là où un vrai switch a un espace : 1 à 24, puis 25 à 48.
        let less = (1..most).rev();
        let less = less.filter(|count| count % (2 * GROUP) == 0 || *count <= GROUP);
        let all = iter::once(most).chain(less);
        let mut all = all.flat_map(|count| {
            [APART, APART / 2.0, 0.0].map(|apart| Self {
                count,
                side: need,
                apart,
            })
        });
        let own = all.find(holds).unwrap_or(Self {
            count: 1,
            side: need,
            apart: 0.0,
        });
        let wider = iter::successors(Some(own), |grid| {
            Some(Self {
                side: grid.side + 1.0,
                ..*grid
            })
        });
        let wider = wider
            .skip(1)
            .take_while(|grid| grid.side <= SIDE.1 && holds(grid));
        wider.last().unwrap_or(own)
    }
}

/// Où va chaque chose dans la façade, depuis son coin.
#[derive(Default)]
struct Places<'a> {
    /// Dans l'ordre des numéros, série par série.
    cells: Vec<(&'a Socket, Rect)>,
    /// Vrai pour celles de la rangée du haut, quand une autre est juste dessous.
    uppers: Vec<bool>,
    labels: Vec<(&'a str, Rect)>,
    height: f32,
}

/// Pose la façade dans cette largeur. `texts` : la place que demande un texte.
fn places<'a>(front: &'a Front, width: f32, texts: &dyn Fn(&str) -> f32) -> Places<'a> {
    let sockets = front.series.iter().flat_map(|series| &series.columns);
    let sockets = sockets.flat_map(|column| column.ports.iter().flatten());
    let need = sockets.map(|socket| texts(&socket.text)).fold(0.0, f32::max);
    let need = (need + AROUND.0).ceil().clamp(SIDE.0, width.max(SIDE.0));
    let grid = Grid::fit(&front.series, width, need);

    // À côté d'autres prises, « 1 » seul ne dirait pas laquelle.
    let has_labels = front.series.len() > usize::from(front.names.is_empty());
    let mut all = Places::default();
    // Le coin du prochain bloc, le bas de la ligne, et si un bloc peut s'y poser à côté.
    let (mut at, mut bottom, mut is_open) = (pos2(0.0, 0.0), 0.0_f32, false);
    let down = |bottom: f32| if bottom > 0.0 { bottom + BLOCKS.y } else { 0.0 };
    for series in &front.series {
        let label = if has_labels { LABEL } else { 0.0 };
        for (rank, columns) in grid.cut(series).enumerate() {
            // Que des impairs, ou que des pairs : l'autre rangée ne se dessine pas.
            let has = |row: usize| {
                columns
                    .iter()
                    .any(|one| one.ports.get(row).is_some_and(Option::is_some))
            };
            let rows = (0..series.rows).filter(|row| has(*row));
            let tall = rows.clone().count() as f32 * (HEIGHT + GAP) - GAP;
            let named = if has_labels && rank == 0 {
                texts(&series.name).ceil() + 2.0
            } else {
                0.0
            };
            let wide = grid.breadth(columns).max(named).min(width);
            let is_whole = columns.len() == series.columns.len();
            let is_beside = is_open && is_whole && at.x + wide <= width;
            if !is_beside {
                at = pos2(0.0, down(bottom));
            }
            let mut top = at.y;
            if rank == 0 && has_labels {
                let place = Rect::from_min_size(at, vec2(wide, label - 2.0));
                all.labels.push((&series.name, place));
                top += label;
            }
            for (left, column) in grid.lay(columns) {
                for (down, row) in rows.clone().enumerate() {
                    let socket = column.ports.get(row).and_then(Option::as_ref);
                    let corner = pos2(at.x + left, top + down as f32 * (HEIGHT + GAP));
                    let cell = Rect::from_min_size(corner, vec2(grid.side, HEIGHT));
                    all.cells.extend(socket.map(|socket| (socket, cell)));
                    let is_upper = down + 1 < rows.clone().count();
                    all.uppers.resize(all.cells.len(), is_upper);
                }
            }
            bottom = bottom.max(top + tall);
            at.x += wide + BLOCKS.x;
            // À côté de la suite d'une série, un préfixe ne serait pas à sa hauteur.
            is_open = rank == 0;
        }
    }

    let wide = |socket: &Socket| {
        (texts(&socket.text) + AROUND.1)
            .clamp(NAMED.min(width), width)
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
    let named = all.cells.iter().skip(all.uppers.len());
    let uppers: Vec<bool> = named.map(|(_, place)| place.top() < corner.y).collect();
    all.uppers.extend(uppers);
    all.height = bottom;
    all
}

/// Où vont les quatre états de la légende, et la hauteur de la façade avec elle : en carré dans le coin du bas s'il est vide, sinon dessous, sur
/// une ligne si elle y tient. `texts` : la largeur de leurs mots.
fn legend(all: &Places<'_>, width: f32, texts: [f32; 4]) -> ([Rect; 4], f32) {
    let wide = texts.map(|text| MARK.x + AFTER_MARK + text);
    let item = |at: eframe::egui::Pos2, rank: usize| Rect::from_min_size(at, vec2(wide[rank], LINE));
    let columns = [wide[0].max(wide[2]), wide[1].max(wide[3])];
    let size = vec2(columns[0] + APARTS.x + columns[1], 2.0 * LINE);
    let square = |corner: eframe::egui::Pos2| {
        [0, 1, 2, 3].map(|rank| {
            let left = (rank % 2) as f32 * (columns[0] + APARTS.x);
            item(corner + vec2(left, (rank / 2) as f32 * LINE), rank)
        })
    };
    let corner = Rect::from_min_size(pos2(width - size.x, all.height - size.y), size);
    let cells = all.cells.iter().map(|(_, place)| place);
    let mut taken = cells.chain(all.labels.iter().map(|(_, place)| place));
    let around = corner.expand2(vec2(APARTS.x, 1.0));
    if corner.top() >= 0.0 && corner.left() >= 0.0 && !taken.any(|place| place.intersects(around)) {
        return (square(corner.min), all.height);
    }
    let top = all.height + APARTS.y;
    if wide.iter().sum::<f32>() + 3.0 * APARTS.x > width {
        return (square(pos2(0.0, top)), top + size.y);
    }
    let mut left = 0.0;
    let line = [0, 1, 2, 3].map(|rank| {
        let place = item(pos2(left, top), rank);
        left += wide[rank] + APARTS.x;
        place
    });
    (line, top + LINE)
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

/// La touche pressée sur cette case, si elle mène à une autre ou fait défiler le tiroir.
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
        Key::PageDown,
        Key::PageUp,
    ]
    .into_iter();
    ui.input_mut(|input| keys.find(|key| input.consume_key(Modifiers::NONE, *key)))
}

impl Properties {
    /// La façade : une case par port. Pleine, il est relié ; un trait dedans, il porte plusieurs VLAN ; en pointillés, il est coupé ; grisée, un
    /// trait dehors, il est déplié. Un clic ou Entrée ouvre sa ligne, et replie les autres. Ctrl+clic, Maj+clic et Espace choisissent.
    pub(super) fn front(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        key: &(Work, ObjectId),
        (front, lines): (&Front, &[PortLine]),
    ) {
        let width = ui.available_width();
        let all = places(front, width, &|text| breadth(ui, text, strong(SMALL)));
        if all.height > MOST_HEIGHT {
            Note::new(Tone::Plain, details::NO_FRONT.to_owned()).show(ui, see.palette);
            return;
        }
        let words = words(lines);
        let (marks, height) = legend(&all, width, words.map(|word| breadth(ui, word, regular(SMALL))));
        ui.add_space(ROWS);
        let (_, whole) = ui.allocate_space(vec2(width, height));
        let from = whole.min.to_vec2();
        // Hors de la liste des cases : chacune dit déjà son état.
        for ((place, word), state) in marks.into_iter().zip(words).zip(State::ALL) {
            let place = place.translate(from);
            let mark = Rect::from_center_size(pos2(place.left() + MARK.x / 2.0, place.center().y), MARK);
            shell(ui, see.palette, (mark, mark), state, (false, false));
            let at = pos2(mark.right() + AFTER_MARK, place.top());
            let room = vec2(place.right() - at.x + 1.0, LINE);
            written(ui, word, regular(SMALL), see.palette.second, at, room);
        }
        let whole = whole.with_max_y(whole.top() + all.height);
        let Places {
            cells,
            uppers,
            labels,
            ..
        } = all;
        let builder = UiBuilder::new()
            .max_rect(whole)
            .scope_id(Id::unique("Façade des ports"))
            .accessibility_role(Role::ListBox)
            .accessibility_label(details::FRONT);
        let ui = &mut ui.new_child(builder);
        bound_to(ui, whole.intersect(ui.clip_rect()));
        ui.ctx()
            .accesskit_node_builder(ui.unique_id(), |node| node.set_multiselectable());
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
        let line_of = |rank: usize| {
            let (socket, place) = cells.get(rank)?;
            Some((lines.get(socket.line)?, *place))
        };
        // Une prise devenue un VLAN n'y est plus : l'entrée au clavier revient à la première.
        let is_here = |id: &ObjectId| {
            (0..cells.len()).any(|rank| line_of(rank).is_some_and(|(line, _)| line.id == *id))
        };
        let stop = self.ports.cell.clone().filter(is_here);
        let stop = stop.or_else(|| line_of(0).map(|(line, _)| line.id.clone()));
        let mut hit = None;
        for (rank, (socket, place)) in cells.iter().enumerate() {
            let Some(line) = lines.get(socket.line) else {
                continue;
            };
            let place = place.translate(from);
            let id = cell_id(key, &line.id);
            hit = hit.or(pressed(ui, id).map(|key| (rank, key)));
            let is_on = self.ports.checked.contains(&line.id);
            // Espace choisit, Entrée ouvre : egui en fait le même clic.
            let checks = ui.memory(|memory| memory.has_focus(id))
                && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Space));
            let response = option(ui, place, id, stop.as_ref() == Some(&line.id));
            self.own.push(id);
            named(ui, &response, line, is_on, (rank, cells.len()));
            let is_open = self.ports.open.has(&line.id);
            ui.ctx()
                .accesskit_node_builder(id, |node| node.set_expanded(is_open));
            if checks || response.clicked() {
                let keys = ui.input(|input| input.modifiers);
                self.ports.is_quiet = is_pointed(ui);
                let before = self.ports.cell.replace(line.id.clone());
                if changes && !checks && keys.shift {
                    // De la dernière case touchée à celle-ci, dans l'ordre des numéros. Ce que le filtre cache n'est pas pris sans le voir.
                    let own = |id: &ObjectId| line_of_id(&cells, lines, id);
                    let first = before.as_ref().and_then(own).unwrap_or(rank);
                    let suite = first.min(rank)..=first.max(rank);
                    let suite = suite.filter_map(line_of).map(|(line, _)| line);
                    let suite: Vec<_> = suite.filter(|line| self.ports.passes(line)).collect();
                    let suite = suite.into_iter().map(|line| line.id.clone());
                    self.ports.checked.extend(suite);
                } else if changes && (checks || keys.command) {
                    self.ports.turn(&line.id);
                } else {
                    self.ports.unfold_alone(line.id.clone());
                    self.ports.lands = true;
                    ui.ctx().request_repaint();
                }
                if !self.ports.lands {
                    ui.memory_mut(|memory| memory.request_focus(id));
                }
            }
            let says = (is_on, is_open, response.hovered());
            cell(ui, see.palette, place, (line, &socket.text), says);
            if is_open {
                // Dehors, et large comme la case : le trait d'un trunk est dedans, et court.
                let is_upper = uppers.get(rank).is_some_and(|is_upper| *is_upper);
                let top = if is_upper {
                    place.top() - 3.0
                } else {
                    place.bottom() + 1.0
                };
                let under = Rect::from_x_y_ranges(place.x_range(), top..=top + 2.0);
                ui.painter().rect_filled(under, 0, see.palette.ink);
            }
            if !self.ports.is_quiet {
                focus_ring(ui, &response, place, see.palette);
            }
            if response.hovered() {
                response.on_hover_text(line.spoken());
            }
        }
        // Une page de tiroir, moins une rangée pour garder un repère. Le clavier reste sur son port.
        let page = (self.ports.page - HEIGHT).max(HEIGHT);
        match hit {
            Some((_, Key::PageDown)) => ui.scroll_with_delta(vec2(0.0, -page)),
            Some((_, Key::PageUp)) => ui.scroll_with_delta(vec2(0.0, page)),
            Some((rank, pressed)) => {
                if let Some((line, place)) = line_of(beside(&cells, rank, pressed)) {
                    self.ports.cell = Some(line.id.clone());
                    ui.memory_mut(|memory| memory.request_focus(cell_id(key, &line.id)));
                    ui.scroll_to_rect(place.translate(from).expand(ROWS), None);
                }
            }
            None => {}
        }
    }
}

/// Le rang de la case de ce port.
fn line_of_id(cells: &[(&Socket, Rect)], lines: &[PortLine], id: &ObjectId) -> Option<usize> {
    let mut all = cells.iter();
    all.position(|(socket, _)| lines.get(socket.line).is_some_and(|line| line.id == *id))
}

/// Les mots de la légende. Un port relié sans mode n'est pas en accès : le premier dit alors « Relié ».
fn words(lines: &[PortLine]) -> [&'static str; 4] {
    let [access, trunk, free, off] = details::LEGEND;
    let mut sockets = lines.iter().filter(|line| line.is_socket && line.is_wired);
    let is_plain = sockets.any(|line| line.mode.is_none());
    [if is_plain { details::WIRED } else { access }, trunk, free, off]
}

/// Ce que dit une case.
#[derive(Clone, Copy)]
struct State {
    is_wired: bool,
    /// Il porte plusieurs VLAN.
    is_trunk: bool,
    is_disabled: bool,
}

impl State {
    /// Dans l'ordre de la légende.
    const ALL: [Self; 4] = [
        Self::new(true, false, false),
        Self::new(true, true, false),
        Self::new(false, false, false),
        Self::new(false, false, true),
    ];

    const fn new(is_wired: bool, is_trunk: bool, is_disabled: bool) -> Self {
        Self {
            is_wired,
            is_trunk,
            is_disabled,
        }
    }

    fn of(line: &PortLine) -> Self {
        let is_trunk = matches!(line.mode, Some(PortMode::Trunk | PortMode::Hybrid));
        Self::new(line.is_wired, is_trunk, line.is_disabled)
    }
}

/// Le fond et le bord d'une case ou d'un signe de la légende. `inner` : ce que laisse le second trait d'une case choisie. Rend la couleur
/// de ce qui s'écrit dessus.
fn shell(
    ui: &Ui,
    palette: &Palette,
    (rect, inner): (Rect, Rect),
    state: State,
    (is_open, is_hovered): (bool, bool),
) -> Color32 {
    let painter = ui.painter();
    // En contraste élevé, le fond retenu est blanc : déplié, un port libre passerait pour relié. Son trait suffit.
    let is_lit = is_hovered || is_open && palette.scene != Scene::Contrast;
    let (fill, ink) = match (state.is_wired, is_lit) {
        (true, _) => (palette.ink, palette.on_ink),
        (false, true) => (palette.active, palette.on_active),
        (false, false) => (palette.field, palette.ink),
    };
    let border = if is_open { palette.ink } else { palette.border };
    painter.rect_filled(inner, RADIUS_TOUCH, fill);
    if state.is_disabled {
        // Coupé et relié : le fond plein reste, et les pointillés passent autour.
        let edge = if state.is_wired { rect } else { inner }.shrink(0.5);
        let corners = [
            edge.left_top(),
            edge.right_top(),
            edge.right_bottom(),
            edge.left_bottom(),
            edge.left_top(),
        ];
        let color = if state.is_wired { palette.surface } else { border };
        painter.extend(Shape::dashed_line(&corners, Stroke::new(1.0, color), 3.0, 3.0));
    } else if !state.is_wired {
        let edge = Stroke::new(1.0, border);
        painter.rect_stroke(inner, RADIUS_TOUCH, edge, StrokeKind::Inside);
    }
    if state.is_trunk {
        let half = (inner.width() / 2.0 - 4.0).min(6.0);
        let (center, line) = (inner.center().x, Stroke::new(2.0, ink));
        painter.hline(center - half..=center + half, inner.bottom() - 4.0, line);
    }
    ink
}

/// Une case : choisie, dépliée, sous la souris.
fn cell(
    ui: &Ui,
    palette: &Palette,
    rect: Rect,
    (line, text): (&PortLine, &str),
    (is_on, is_open, is_hovered): (bool, bool, bool),
) {
    let painter = ui.painter();
    // Choisi, il a un second trait autour de lui : jamais le magenta, qui est pour le plan et le clavier.
    let inner = if is_on { rect.shrink(3.0) } else { rect };
    let state = State::of(line);
    let ink = shell(ui, palette, (rect, inner), state, (is_open, is_hovered));
    if is_on {
        let edge = Stroke::new(2.0, palette.ink);
        painter.rect_stroke(rect, RADIUS_TOUCH, edge, StrokeKind::Inside);
    }
    // Pleine, une case ne change pas de fond sous la souris : son numéro le dit.
    let is_strong = is_on || is_open || is_hovered && state.is_wired;
    let font = if is_strong { strong(SMALL) } else { regular(SMALL) };
    let galley = painter.layout_no_wrap(text.to_owned(), font.clone(), ink);
    // Le trait d'un trunk est sous le numéro, qui monte un peu.
    let up = vec2(0.0, if state.is_trunk { 2.0 } else { 0.0 });
    if galley.size().x <= inner.width() {
        painter.galley(rect.center() - galley.size() / 2.0 - up, galley, ink);
    } else {
        let at = inner.min + vec2(2.0, 0.0) - up;
        written(ui, text, font, ink, at, inner.size() - vec2(3.0, 0.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kyf_app::model::{Device, Document, Interface, Position};

    /// Aux largeurs du tiroir à 620, 1280 et 470, des numéros tirés au hasard, serrés ou espacés : rien ne déborde ni ne se recouvre.
    #[test]
    fn la_facade_tient_dans_sa_largeur() {
        let mut dice = 7_u64;
        let mut roll = |most: u64| {
            dice = dice
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (dice >> 33) % most
        };
        let starts = ["P", "1/", "Gi1/0/"];
        for _ in 0..400 {
            let mut names = Vec::new();
            for start in &starts[..=roll(3) as usize] {
                let (mut number, step) = (roll(3), 1 + roll(40));
                for _ in 0..2 + roll(40) {
                    names.push(format!("{start}{number}"));
                    number += 1 + roll(step);
                }
            }
            let ports = names.iter().enumerate();
            let ports = ports.map(|(rank, name)| Interface::new(ObjectId::new(format!("p{rank}")), name));
            let id = ObjectId::new("core");
            let mut device = Device::new(id.clone(), "switch", "Un switch", Position::default());
            device.interfaces = ports.collect();
            let document = Document::new("Essai", vec![device], Vec::new()).unwrap();
            let front = details::front(&details::port_list(&document, &id).lines);
            for width in [304.0, 328.0, 446.0] {
                let all = places(&front, width, &|text| text.chars().count() as f32 * 7.3);
                let (marks, height) = legend(&all, width, [32.0, 34.0, 30.0, 56.0]);
                for (rank, mark) in marks.iter().enumerate() {
                    let is_in = mark.left() >= 0.0 && mark.right() <= width && mark.bottom() <= height;
                    assert!(is_in && mark.top() >= 0.0, "{mark:?} {names:?}");
                    let mut cells = all.cells.iter();
                    let is_free = cells.all(|(_, place)| !place.intersects(*mark));
                    let mut next = marks[rank + 1..].iter();
                    assert!(
                        is_free && next.all(|other| !other.shrink(0.1).intersects(mark.shrink(0.1))),
                        "{mark:?} {names:?}"
                    );
                }
                assert_eq!(all.cells.len(), names.len());
                for (rank, (socket, place)) in all.cells.iter().enumerate() {
                    let is_in = place.left() >= 0.0 && place.right() <= width;
                    assert!(
                        is_in && place.bottom() <= all.height,
                        "{} {place:?} {names:?}",
                        socket.text
                    );
                    let mut next = all.cells[rank + 1..].iter();
                    assert!(next.all(|(_, other)| !other.intersects(*place)), "{names:?}");
                }
            }
        }
    }
}
