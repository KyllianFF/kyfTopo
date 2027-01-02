//! « Relations du schéma » (planche 2Q), à la place du tiroir, comme « VLAN du schéma » : toutes les relations, par sorte, et de quoi aller
//! à chacune.
//!
//! Il peut y en avoir vingt mille : seules les lignes qui se voient se dessinent et vont au lecteur d'écran, avec celle où s'arrête le
//! clavier.

use super::panel::{ROWS, See, body_pad};
use super::pieces::{Note, Tone};
use super::ports::{arrows, option, part};
use super::vlans::panel::seen_rows;
use crate::bar::drop_down;
use crate::drawer::Room;
use crate::theme::{Palette, RADIUS_PANEL, SMALL, TEXT, regular, strong};
use crate::widgets::{
    Button, Field, Glyph, Line, Look, MOST_SEARCHED, SMALL_HEIGHT, bound, bound_to, clip_node, enter_field,
    focus_ring, scroll_edge, scroll_style, written,
};
use eframe::egui::{
    self, Color32, Id, Key, Modifiers, Order, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder,
    Vec2, WidgetInfo, accesskit::Role, pos2, vec2,
};
use kyf_app::details;
use kyf_app::files::Work;
use kyf_app::model::ObjectId;
use kyf_app::plan::Version;
use kyf_app::relations::listing::{self, Listing, Row};
use kyf_app::session::Session;
use kyf_app::texts::count;
use std::sync::Arc;

/// Hauteur de l'en-tête, filet compris, et côté de sa croix.
const HEAD: f32 = 45.0;
const SQUARE: f32 = 30.0;
/// Une ligne de la liste.
const ROW: f32 = 32.0;
/// Entre deux morceaux d'une ligne, la place du chevron, et celle de la flèche.
const BETWEEN: f32 = 8.0;
const CHEVRON: f32 = 16.0;
const ARROW: f32 = 14.0;
/// La place de la loupe dans son champ, et son milieu.
const LOUPE: (f32, f32) = (32.0, 18.0);
/// La liste des sortes.
const MENU: f32 = 240.0;
const TICK: f32 = 24.0;

/// Ce que le panneau demande.
pub enum Ask {
    /// Le fermer. `by_key` : le clavier revient au plan.
    Close { by_key: bool },
    /// Prendre une relation en main.
    Add { by_key: bool },
    /// Choisir celle-ci, et y aller.
    Go(ObjectId),
}

/// Où va le clavier.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Enter {
    First,
    Search,
    Row(ObjectId),
}

/// Le panneau, d'une image à l'autre.
#[derive(Default)]
pub struct AllRelations {
    is_open: bool,
    room: Option<Room>,
    /// Ce qu'il montre, pour cet état de ce schéma.
    seen: Option<(Work, Version, Arc<Listing>)>,
    search: String,
    /// La seule sorte à montrer.
    kind: Option<&'static str>,
    /// Où s'arrête le clavier dans la liste.
    row: Option<ObjectId>,
    enters: Option<Enter>,
    resets: bool,
    own: Vec<Id>,
}

fn search_id() -> Id {
    Id::unique("Chercher une relation du schéma")
}

fn row_id(id: &ObjectId) -> Id {
    Id::unique(("Relation du schéma", id))
}

impl AllRelations {
    /// Vrai s'il est ouvert, même si une tuile ou un câble en main prend sa place un instant.
    pub fn is_open(&self) -> bool {
        self.is_open
    }

    /// Sa place, s'il se voit.
    pub fn room(&self) -> Option<Room> {
        self.room
    }

    /// Vrai si cet objet d'egui est à lui.
    pub fn holds(&self, id: Id) -> bool {
        self.own.contains(&id)
    }

    /// L'ouvre. Le clavier y va.
    pub fn open(&mut self) {
        (self.is_open, self.enters) = (true, Some(Enter::First));
    }

    /// Le ferme.
    pub fn close(&mut self) {
        (self.is_open, self.enters) = (false, None);
    }

    /// Un clic ailleurs : le clavier y reste.
    pub fn stay_out(&mut self) {
        self.enters = None;
    }

    /// Échap dans la recherche la vide d'abord. Faux s'il n'y a que le panneau à fermer.
    pub fn revert(&mut self, from: Id) -> bool {
        let has_text = from == search_id() && !self.search.is_empty();
        if has_text {
            self.search.clear();
            self.enters = Some(Enter::Search);
        }
        has_text
    }

    /// Au début d'une image : décide s'il se voit et où, et relit le schéma s'il a changé. `carries` : quelque chose est en main, ou le
    /// catalogue est ouvert ; sans la place des deux, il s'efface.
    pub fn settle(&mut self, room: Room, seen: Option<(Work, &Session)>, carries: bool) {
        let has_room = room.opens_alone || !carries;
        self.room = (self.is_open && has_room && seen.is_some()).then_some(room);
        if !self.is_open {
            *self = Self::default();
            return;
        }
        if self.room.is_none() {
            self.own.clear();
        }
        let Some((work, session)) = seen else { return };
        let was = self.seen.as_ref().map(|(own, version, _)| (*own, *version));
        if was.is_some_and(|(own, _)| own != work) {
            // Un autre schéma : ses lignes ne sont pas celles-ci.
            (self.search, self.kind, self.row) = (String::new(), None, None);
            self.enters = self.enters.take().map(|_| Enter::First);
        }
        if was != Some((work, session.version())) {
            let list = Arc::new(listing::listing(session));
            self.seen = Some((work, session.version(), list));
        }
    }

    /// Le pose s'il se voit. `rises` : de combien il est encore sous sa place. Rend ce qu'il demande.
    pub fn show(&mut self, ui: &Ui, see: &See<'_>, rises: f32) -> Option<Ask> {
        let list = self.seen.as_ref().map(|(.., list)| Arc::clone(list));
        let (room, list) = self.room.zip(list)?;
        let rect = room.rect.translate(vec2(0.0, rises));
        self.own.clear();
        let mut ask = None;
        let area = egui::Area::new(Id::unique(listing::ALL)).accessible_name(listing::ALL);
        let area = area.role(Role::Group).order(Order::Middle).fixed_pos(rect.min);
        area.constrain(false).fade_in(false).show(ui.ctx(), |ui| {
            let (rect, _) = ui.allocate_exact_size(rect.size(), Sense::CLICK);
            let radius = if room.is_below { 0 } else { RADIUS_PANEL };
            ui.painter().rect_filled(rect, radius, see.palette.surface);
            let head = rect.with_max_y(rect.top() + HEAD);
            self.head(ui, see.palette, head, &mut ask);
            let top = rect.with_min_y(head.bottom()).shrink2(body_pad(ui));
            let mut child = part(ui, top, "Compte des relations du schéma");
            child.spacing_mut().item_spacing = Vec2::ZERO;
            self.top(&mut child, see, &list, &mut ask);
            let body = rect.with_min_y(child.min_rect().bottom() + ROWS - 4.0);
            self.body(ui, see, body, &list, &mut ask);
            if room.is_below {
                let line = Stroke::new(1.0, see.palette.border);
                ui.painter().hline(rect.x_range(), rect.top() + 0.5, line);
            } else {
                let line = Stroke::new(1.0, see.palette.outline);
                ui.painter().rect_stroke(rect, radius, line, StrokeKind::Inside);
            }
            bound(ui);
        });
        ask
    }

    fn head(&mut self, ui: &mut Ui, palette: &Palette, rect: Rect, ask: &mut Option<Ask>) {
        let middle = rect.center().y - 0.5;
        let name = ui
            .painter()
            .layout_no_wrap(listing::ALL.to_owned(), strong(16.0), palette.ink);
        let at = pos2(rect.left() + body_pad(ui).x, middle - name.size().y / 2.0);
        let whole = Rect::from_min_size(at, name.size());
        ui.painter().galley(at, name, palette.ink);
        let node = ui.interact(whole, ui.scope_id().with("titre"), Sense::hover());
        node.widget_info(|| WidgetInfo::labeled(Role::Heading, true, listing::ALL));
        let center = pos2(rect.right() - 8.0 - SQUARE / 2.0, middle);
        let place = Rect::from_center_size(center, Vec2::splat(SQUARE));
        let close = Button::glyph(listing::CLOSE_ALL, Glyph::Close).tip("Fermer (Échap)");
        let close = close.height(SQUARE).width(SQUARE);
        let close = close.show(&mut part(ui, place, listing::CLOSE_ALL), palette);
        self.own.push(close.id);
        if close.clicked() {
            let by_key = !close.clicked_by(egui::PointerButton::Primary);
            *ask = Some(Ask::Close { by_key });
        }
        let line = Stroke::new(1.0, palette.outline);
        ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, line);
    }

    /// Ce qui ne défile pas : le compte, le bouton qui en ajoute, la recherche et la sorte.
    fn top(&mut self, ui: &mut Ui, see: &See<'_>, list: &Listing, ask: &mut Option<Ask>) {
        let (palette, changes) = (see.palette, see.session.changes());
        if !changes {
            Note::new(Tone::Locked, details::READ_ONLY.to_owned()).show(ui, palette);
            ui.add_space(ROWS);
        }
        let height = if changes { SMALL_HEIGHT } else { 18.0 };
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), height));
        let mut room = rect.width();
        if changes {
            let button = Button::text(listing::ADD_ONE, Look::Framed)
                .with(Glyph::Plus)
                .small();
            let width = button.needs(ui);
            let place = rect.with_min_x(rect.right() - width);
            let response = button.show(&mut part(ui, place, listing::ADD_ONE), palette);
            self.own.push(response.id);
            if list.is_empty() && self.enters.take_if(|_| !ui.is_sizing_pass()).is_some() {
                response.request_focus();
            }
            if response.clicked() {
                let by_key = !response.clicked_by(egui::PointerButton::Primary);
                *ask = Some(Ask::Add { by_key });
            }
            room -= width + BETWEEN;
        }
        let text = list.summary();
        let place = Rect::from_min_size(rect.min, vec2(room, height));
        let node = ui.interact(place, ui.scope_id().with("compte"), Sense::hover());
        node.widget_info(|| WidgetInfo::labeled(Role::Label, true, &text));
        written(ui, &text, regular(SMALL), palette.second, place.min, place.size());
        if list.is_empty() {
            return;
        }
        ui.add_space(ROWS);
        self.search(ui, palette);
        let kinds: Vec<(&'static str, usize)> = list.kinds().collect();
        // Celle que l'on montrait n'a plus de relation.
        self.kind.take_if(|own| kinds.iter().all(|(kind, _)| kind != own));
        if kinds.len() > 1 {
            ui.add_space(ROWS);
            self.filter(ui, palette, &kinds);
        }
    }

    fn filter(&mut self, ui: &mut Ui, palette: &Palette, kinds: &[(&'static str, usize)]) {
        let shown = self.kind.unwrap_or(listing::EVERY);
        let name = format!("{} : {shown}", listing::FILTER);
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), SMALL_HEIGHT));
        let button = Button::text(&name, Look::Framed)
            .shows(shown)
            .small()
            .opens_list();
        let button = button.width(rect.width());
        let button = button.show(&mut part(ui, rect, listing::FILTER), palette);
        clip_node(ui, &button);
        self.own.push(button.id);
        let all: usize = kinds.iter().map(|(_, number)| number).sum();
        drop_down(&button, palette, listing::FILTER, |ui| {
            let lines = [(None, listing::EVERY, all)].into_iter();
            let lines = lines.chain(kinds.iter().map(|(kind, number)| (Some(*kind), *kind, *number)));
            for (kind, name, number) in lines {
                let is_on = self.kind == kind;
                let number = count(number);
                let line = Line::new(Role::MenuItemRadio, name, MENU)
                    .note(&number)
                    .indent(TICK);
                let line = line.on(is_on).show(ui, palette);
                if is_on {
                    let at = pos2(line.rect.left() + 18.0, line.rect.center().y);
                    Glyph::Check.paint_in(ui.painter(), at, 14.0, palette.on_active);
                }
                if line.clicked() {
                    (self.kind, self.resets) = (kind, true);
                }
            }
        });
    }

    fn search(&mut self, ui: &mut Ui, palette: &Palette) {
        let id = search_id();
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), SMALL_HEIGHT));
        let enters = self.enters == Some(Enter::Search) && !ui.is_sizing_pass();
        if enters {
            self.enters = None;
            enter_field(ui, id, &self.search, true);
        }
        let field = Field::new(id, listing::FIND)
            .hint(listing::FIND)
            .room(LOUPE.0, 8.0)
            .most(MOST_SEARCHED)
            .arrives(enters);
        let response = field.show(ui, palette, rect, &mut self.search);
        self.own.push(id);
        self.resets |= response.changed();
        let loupe = rect.left_center() + vec2(LOUPE.1, 0.0);
        Glyph::Search.paint(ui.painter(), loupe, palette.second);
        if response.has_focus() && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::ArrowDown)) {
            (self.row, self.enters) = (None, Some(Enter::First));
        }
    }

    fn body(&mut self, ui: &mut Ui, see: &See<'_>, rect: Rect, list: &Listing, ask: &mut Option<Ask>) {
        let mut child = part(ui, rect.shrink2(vec2(1.0, 1.0)), "Corps des relations du schéma");
        bound_to(&child, rect);
        scroll_style(&mut child, see.palette, 6.0);
        let mut scroll = ScrollArea::vertical().auto_shrink([false, false]);
        if std::mem::take(&mut self.resets) {
            scroll = scroll.vertical_scroll_offset(0.0);
        }
        let out = scroll.show(&mut child, |ui| {
            let pad = body_pad(ui);
            let margin = egui::Margin {
                left: pad.x as i8 - 1,
                right: pad.x as i8 - 1,
                top: 4,
                bottom: pad.y as i8,
            };
            egui::Frame::new().inner_margin(margin).show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                if list.is_empty() {
                    Note::new(Tone::Plain, listing::EMPTY.to_owned()).show(ui, see.palette);
                    return;
                }
                let found = list.find(&self.search, self.kind);
                if found.is_empty() {
                    Note::new(Tone::Plain, listing::NONE_FOUND.to_owned()).show(ui, see.palette);
                    self.enters.take_if(|own| *own != Enter::Search);
                    return;
                }
                self.list(ui, see, &found, ask);
            });
        });
        scroll_edge(&child, see.palette, &out);
    }

    fn list(&mut self, ui: &mut Ui, see: &See<'_>, found: &[listing::Entry<'_>], ask: &mut Option<Ask>) {
        let palette = see.palette;
        let builder = UiBuilder::new()
            .scope_id(Id::unique("Liste des relations du schéma"))
            .accessibility_role(Role::ListBox)
            .accessibility_label(listing::ALL);
        ui.scope_builder(builder, |ui| {
            let top = ui.cursor().top();
            let place_of = |id: &ObjectId| {
                found
                    .iter()
                    .position(|one| matches!(one, listing::Entry::Row(row) if row.id == *id))
            };
            let stop = self.row.as_ref().and_then(place_of);
            // Le premier est le titre d'une sorte.
            let stop = stop.unwrap_or(1);
            if self.enters == Some(Enter::First)
                && let Some(listing::Entry::Row(row)) = found.get(stop)
            {
                self.enters = Some(Enter::Row(row.id.clone()));
            }
            let chosen = see.session.selection();
            let mut goes = None;
            for (rank, rect) in seen_rows(ui, 0..found.len(), Some(stop)) {
                let row = match found.get(rank) {
                    None => continue,
                    Some(listing::Entry::Head(title, number)) => {
                        head_line(ui, palette, rect, title, *number);
                        continue;
                    }
                    Some(listing::Entry::Row(row)) => row,
                };
                let id = row_id(&row.id);
                if let Some(step) = arrows(ui, id) {
                    goes = Some(step.from(rank, found.len()));
                    // Un titre ne se choisit pas : on passe au suivant, ou à celui d'avant.
                    goes = goes.map(|to| skip_head(found, rank, to));
                }
                let response = option(ui, rect, id, rank == stop);
                self.own.push(id);
                let is_on = matches!(chosen, [only] if *only == row.id);
                response.widget_info(|| WidgetInfo::selected(Role::ListBoxOption, true, is_on, &row.spoken));
                ui.ctx().accesskit_node_builder(response.id, |node| {
                    node.clear_toggled();
                    node.set_selected(is_on);
                });
                clip_node(ui, &response);
                if !ui.is_sizing_pass()
                    && self
                        .enters
                        .take_if(|own| *own == Enter::Row(row.id.clone()))
                        .is_some()
                {
                    response.request_focus();
                }
                line(ui, palette, rect, row, (is_on, response.hovered()));
                focus_ring(ui, &response, rect.shrink(2.0), palette);
                if response.clicked() {
                    self.row = Some(row.id.clone());
                    ui.memory_mut(|memory| memory.request_focus(id));
                    *ask = Some(Ask::Go(row.id.clone()));
                }
            }
            if let Some(to) = goes
                && let Some(listing::Entry::Row(row)) = found.get(to)
            {
                self.row = Some(row.id.clone());
                self.enters = Some(Enter::Row(row.id.clone()));
                let head = top + to as f32 * ROW;
                let place = Rect::from_x_y_ranges(ui.max_rect().x_range(), head..=head + ROW);
                ui.scroll_to_rect(place.expand2(vec2(0.0, 4.0)), None);
                ui.ctx().request_repaint();
            }
            bound_to(ui, ui.min_rect().intersect(ui.clip_rect()));
        });
    }
}

/// La ligne où l'on va depuis `from`, en sautant un titre.
fn skip_head(found: &[listing::Entry<'_>], from: usize, to: usize) -> usize {
    let is_row = |rank: &usize| matches!(found.get(*rank), Some(listing::Entry::Row(_)));
    let beyond = if to > from {
        (to..found.len()).find(is_row)
    } else {
        (0..=to).rev().find(is_row)
    };
    beyond.or_else(|| (0..found.len()).find(is_row)).unwrap_or(from)
}

fn head_line(ui: &Ui, palette: &Palette, rect: Rect, title: &str, number: usize) {
    let number = count(number);
    let node = ui.interact(rect, Id::unique(("Sorte de relations", title)), Sense::hover());
    let spoken = format!("{title}, {number}");
    node.widget_info(|| WidgetInfo::labeled(Role::Label, true, &spoken));
    clip_node(ui, &node);
    let lay = |text: &str, font, ink| ui.painter().layout_no_wrap(text.to_owned(), font, ink);
    let name = lay(title, strong(SMALL), palette.ink);
    let middle = rect.center().y + 3.0;
    let at = pos2(rect.left(), middle - name.size().y / 2.0);
    let wide = name.size().x;
    ui.painter().galley(at, name, palette.ink);
    let number = lay(&number, regular(SMALL), palette.second);
    let at = pos2(rect.left() + wide + 6.0, middle - number.size().y / 2.0);
    ui.painter().galley(at, number, palette.second);
}

/// « APP-01 → SQL-02   SQL › ». `is_on` : elle est choisie.
fn line(ui: &Ui, palette: &Palette, rect: Rect, row: &Row, (is_on, is_hovered): (bool, bool)) {
    let (ink, second) = if is_on {
        ui.painter().rect_filled(rect, 0, palette.active);
        (palette.on_active, palette.on_active)
    } else {
        if is_hovered {
            palette.hover(ui.painter(), rect);
        }
        (palette.ink, palette.second)
    };
    let middle = rect.center().y;
    let chevron = pos2(rect.right() - CHEVRON / 2.0 - 2.0, middle);
    Glyph::Next.paint_in(ui.painter(), chevron, 14.0, second);
    let lay = |text: &str, font| {
        ui.painter()
            .layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER)
    };
    let (from, mut end) = (rect.left() + 6.0, rect.right() - CHEVRON - BETWEEN);
    let height = rect.height();
    if !row.note.is_empty() {
        let note = lay(&row.note, regular(SMALL)).size().x;
        // Les noms passent avant : le mot garde un tiers de la ligne au plus s'ils en ont besoin.
        let names = lay(&row.ends[0], regular(TEXT)).size().x + lay(&row.ends[1], regular(TEXT)).size().x;
        let spare = end - from - names - ARROW - 3.0 * BETWEEN;
        let wide = note.min(spare.max((end - from) / 3.0));
        end -= wide;
        written(
            ui,
            &row.note,
            regular(SMALL),
            second,
            pos2(end, rect.top()),
            vec2(wide + 1.0, height),
        );
        end -= BETWEEN;
    }
    let room = end - from - ARROW - 2.0 * BETWEEN;
    let widths = [0, 1].map(|rank| lay(&row.ends[rank], regular(TEXT)).size().x);
    // Un nom court laisse sa place à l'autre.
    let first = widths[0].min((room - widths[1]).max(room / 2.0)).max(0.0);
    let second_room = (room - first).max(0.0);
    let top = rect.top();
    written(
        ui,
        &row.ends[0],
        regular(TEXT),
        ink,
        pos2(from, top),
        vec2(first + 1.0, height),
    );
    let at = from + first + BETWEEN;
    let glyph = if row.is_mutual { Glyph::Both } else { Glyph::Right };
    glyph.paint_in(ui.painter(), pos2(at + ARROW / 2.0, middle), ARROW, second);
    let at = at + ARROW + BETWEEN;
    written(
        ui,
        &row.ends[1],
        regular(TEXT),
        ink,
        pos2(at, top),
        vec2(second_room + 1.0, height),
    );
    if !is_on {
        let edge = Stroke::new(1.0, palette.rule);
        ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, edge);
    }
}
