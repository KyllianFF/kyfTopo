//! Ce que dessine le panneau « VLAN du schéma » : l'en-tête, le compte, la déclaration, la recherche, puis les lignes.
//!
//! Un schéma peut avoir des milliers de VLAN : seules les lignes qui se voient se dessinent et vont au lecteur d'écran, avec celle où
//! s'arrête le clavier.

use super::{Ask, Enter, Form, Line, MOST_DIGITS, Naming, Place, Vlans, searches};
use crate::catalog::is_repeated;
use crate::properties::cable::heading;
use crate::properties::panel::{ROWS, See, UNDER_LABEL, body_pad, is_step};
use crate::properties::pieces::{Note, Tone, label};
use crate::properties::port_fields::shades;
use crate::properties::ports::{arrows, option, part};
use crate::theme::{self, Palette, RADIUS_PANEL, RADIUS_TOUCH, SMALL, TEXT, regular, strong};
use crate::views;
use crate::widgets::{
    Button, Field, Glyph, Look, MOST_SEARCHED, SMALL_HEIGHT, announce, bound, bound_to, clip_node,
    enter_field, focus_ring, scroll_edge, scroll_style, written,
};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, Id, Key, Modifiers, Order, Pos2, Rect, Response, ScrollArea, Sense,
    Shape, Stroke, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo, accesskit::Role, pos2, vec2,
};
use kyf_app::details::{self, VlanLine};
use kyf_app::model::{MAX_SHORT_TEXT, VlanId};
use kyf_scene::{Token, label as badge};
use std::ops::Range;

/// Hauteur de l'en-tête, filet compris, et côté de sa croix.
const HEAD: f32 = 45.0;
const SQUARE: f32 = 30.0;
/// Une ligne de la liste.
const ROW: f32 = 32.0;
/// La pastille d'un numéro : sa largeur au moins, sa hauteur, et ce qu'elle laisse autour de lui.
const PILL: (f32, f32, f32) = (34.0, 19.0, 6.0);
/// Entre deux morceaux d'une ligne, et la place du chevron.
const BETWEEN: f32 = 8.0;
const CHEVRON: f32 = 16.0;
/// Le champ du numéro que l'on déclare.
const NUMBER: f32 = 84.0;
/// Ce que le cadre de la déclaration laisse autour de ses champs.
const PAD: f32 = 9.0;
/// La place de la loupe dans son champ, et son milieu.
const LOUPE: (f32, f32) = (32.0, 18.0);

/// Le nom du champ qui cherche, pour egui.
pub(super) fn search_id() -> Id {
    Id::unique("Chercher un VLAN du schéma")
}

fn row_id(number: VlanId) -> Id {
    Id::unique(("VLAN du schéma", number))
}

fn carried_id(number: VlanId) -> Id {
    Id::unique(("VLAN porté, pas déclaré", number))
}

impl Vlans {
    /// Le pose s'il se voit. `rises` : de combien il est encore sous sa place. Rend ce qu'il demande.
    pub fn show(&mut self, ui: &Ui, see: &See<'_>, rises: f32) -> Vec<Ask> {
        let mut asks = Vec::new();
        announce(ui, "VLAN du schéma", ui.max_rect().min, &self.said);
        let list = self.seen.as_ref().map(|(.., list)| list.clone());
        let Some((room, list)) = self.room.zip(list) else {
            return asks;
        };
        let rect = room.rect.translate(vec2(0.0, rises));
        self.own.clear();
        egui::Area::new(Id::unique(details::SCHEMA_VLANS))
            .accessible_name(details::SCHEMA_VLANS)
            .role(Role::Group)
            .order(Order::Middle)
            .fixed_pos(rect.min)
            .constrain(false)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                let (rect, _) = ui.allocate_exact_size(rect.size(), Sense::CLICK);
                let radius = if room.is_below { 0 } else { RADIUS_PANEL };
                ui.painter().rect_filled(rect, radius, see.palette.surface);
                let head = rect.with_max_y(rect.top() + HEAD);
                self.head(ui, see.palette, head, &mut asks);
                let top = rect.with_min_y(head.bottom()).shrink2(body_pad(ui));
                let mut child = part(ui, top, "Compte des VLAN du schéma");
                child.spacing_mut().item_spacing = Vec2::ZERO;
                self.top(&mut child, see, &list);
                let body = rect.with_min_y(child.min_rect().bottom() + ROWS - 4.0);
                self.body(ui, see, body, &list, &mut asks);
                if room.is_below {
                    let line = Stroke::new(1.0, see.palette.border);
                    ui.painter().hline(rect.x_range(), rect.top() + 0.5, line);
                } else {
                    let line = Stroke::new(1.0, see.palette.outline);
                    ui.painter().rect_stroke(rect, radius, line, StrokeKind::Inside);
                }
                bound(ui);
                let is_closing = asks.iter().any(|ask| matches!(ask, Ask::Close { .. }));
                self.keep_keyboard(ui, rect, is_closing);
            });
        let open = self.open;
        for line in [Line::Name, Line::Subnets] {
            // Sa ligne s'est repliée : ce qui était tapé se garde.
            let left = self.slot(line).take_if(|own| Some(own.number) != open);
            asks.extend(left.and_then(Naming::ask));
        }
        asks
    }

    /// Un clic dans le panneau, même à côté d'une ligne, lui garde le clavier : au plan, Suppr retirerait ce qui y est choisi.
    fn keep_keyboard(&mut self, ui: &Ui, rect: Rect, is_closing: bool) {
        let (is_down, is_up, at) = ui.input(|input| {
            let pointer = &input.pointer;
            (
                pointer.any_pressed(),
                pointer.any_released(),
                pointer.latest_pos(),
            )
        });
        if is_down {
            let is_here = |at| rect.contains(at) && ui.ctx().layer_id_at(at) == Some(ui.layer_id());
            self.is_pressed = at.is_some_and(is_here);
        }
        let focused = ui.memory(|memory| memory.focused());
        let has = self.enters.is_some() || focused.is_some_and(|id| self.holds(id));
        if is_up && self.is_pressed && !is_closing && !has {
            self.enters = Some(Enter::First);
            ui.ctx().request_repaint();
        }
    }

    fn head(&mut self, ui: &mut Ui, palette: &Palette, rect: Rect, asks: &mut Vec<Ask>) {
        let middle = rect.center().y - 0.5;
        let name = ui
            .painter()
            .layout_no_wrap(details::SCHEMA_VLANS.to_owned(), strong(16.0), palette.ink);
        let at = pos2(rect.left() + body_pad(ui).x, middle - name.size().y / 2.0);
        let whole = Rect::from_min_size(at, name.size());
        ui.painter().galley(at, name, palette.ink);
        let node = ui.interact(whole, ui.scope_id().with("titre"), Sense::hover());
        node.widget_info(|| WidgetInfo::labeled(Role::Heading, true, details::SCHEMA_VLANS));
        let center = pos2(rect.right() - 8.0 - SQUARE / 2.0, middle);
        let close = Button::glyph(details::CLOSE_VLANS, Glyph::Close).tip("Fermer (Échap)");
        let place = Rect::from_center_size(center, Vec2::splat(SQUARE));
        let close = close.height(SQUARE).width(SQUARE);
        let close = close.show(&mut part(ui, place, "Fermer les VLAN"), palette);
        self.own.push(close.id);
        self.arrive(ui, Enter::Close, &close);
        if close.clicked() {
            let by_key = !ui.input(|input| input.pointer.any_released());
            asks.push(Ask::Close { by_key });
        }
        let line = Stroke::new(1.0, palette.outline);
        ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, line);
    }

    /// Ce qui ne défile pas : le compte, le bouton qui déclare, et la recherche.
    fn top(&mut self, ui: &mut Ui, see: &See<'_>, list: &details::Vlans) {
        let (palette, changes) = (see.palette, see.session.changes());
        if !changes {
            Note::new(Tone::Locked, details::READ_ONLY.to_owned()).show(ui, palette);
            ui.add_space(ROWS);
        }
        let height = if changes { SMALL_HEIGHT } else { 18.0 };
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), height));
        let mut room = rect.width();
        if changes {
            let button = Button::text(details::ADD_VLAN, Look::Framed)
                .with(Glyph::Plus)
                .small()
                .expands(self.form.is_some());
            let width = button.needs(ui);
            let place = rect.with_min_x(rect.right() - width);
            let response = button.show(&mut part(ui, place, details::ADD_VLAN), palette);
            self.own.push(response.id);
            self.first(see, list);
            self.arrive(ui, Enter::Add, &response);
            if response.clicked() && !is_repeated(ui) {
                self.turn_form(see);
                ui.ctx().request_repaint();
            }
            room -= width + BETWEEN;
        }
        let text = list.summary();
        let place = Rect::from_min_size(rect.min, vec2(room, height));
        let node = ui.interact(place, ui.scope_id().with("compte"), Sense::hover());
        node.widget_info(|| WidgetInfo::labeled(Role::Label, true, &text));
        written(ui, &text, regular(SMALL), palette.second, place.min, place.size());
        if searches(list) {
            ui.add_space(ROWS);
            self.search(ui, palette);
        }
        self.first(see, list);
    }

    /// Le premier arrêt du clavier : la ligne où l'on était, sinon la première, sinon ce que l'on peut faire.
    fn first(&mut self, see: &See<'_>, list: &details::Vlans) {
        if self.enters != Some(Enter::First) {
            return;
        }
        let [declared, carried] = self.found(list);
        let own = |all: &[&VlanLine], stop: Option<VlanId>| {
            let known = stop.filter(|stop| all.iter().any(|line| line.number == *stop));
            known.or_else(|| all.first().map(|line| line.number))
        };
        let changes = see.session.changes();
        self.enters = match (own(&declared, self.row), own(&carried, self.carried)) {
            (Some(row), _) => Some(Enter::Row(row)),
            (None, Some(first)) if changes => Some(Enter::Carried(first)),
            _ if searches(list) => Some(Enter::Search),
            _ if changes => Some(Enter::Add),
            _ => Some(Enter::Close),
        };
        if let Some(Enter::Row(row)) = self.enters {
            (self.row, self.reveals) = (Some(row), Some(row));
        }
    }

    /// Ouvre la déclaration, ou la ferme si rien n'y est tapé.
    fn turn_form(&mut self, see: &See<'_>) {
        if self.form.take_if(|form| form.is_empty()).is_some() {
            return;
        }
        let document = see.session.document();
        self.form.get_or_insert_with(|| Form::new(see.work, document));
        (self.enters, self.resets) = (Some(Enter::Number), true);
    }

    fn search(&mut self, ui: &mut Ui, palette: &Palette) {
        let id = search_id();
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), SMALL_HEIGHT));
        let enters = self.enters == Some(Enter::Search) && !ui.is_sizing_pass();
        if enters {
            self.enters = None;
            enter_field(ui, id, &self.search, true);
        }
        let field = Field::new(id, details::FIND_VLAN)
            .hint(details::FIND_VLAN)
            .room(LOUPE.0, 8.0)
            .most(MOST_SEARCHED)
            .arrives(enters);
        let response = field.show(ui, palette, rect, &mut self.search);
        self.own.push(id);
        self.resets |= response.changed();
        let loupe = rect.left_center() + vec2(LOUPE.1, 0.0);
        Glyph::Search.paint(ui.painter(), loupe, palette.second);
        if response.has_focus() && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::ArrowDown)) {
            // Bas mène à la liste, comme dans les autres recherches.
            (self.row, self.carried) = (None, None);
            self.enters = Some(Enter::First);
        }
    }

    fn body(&mut self, ui: &mut Ui, see: &See<'_>, rect: Rect, list: &details::Vlans, asks: &mut Vec<Ask>) {
        let mut child = part(ui, rect.shrink2(vec2(1.0, 1.0)), "Corps des VLAN du schéma");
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
                self.content(ui, see, list, asks);
            });
        });
        scroll_edge(&child, see.palette, &out);
    }

    fn content(&mut self, ui: &mut Ui, see: &See<'_>, list: &details::Vlans, asks: &mut Vec<Ask>) {
        let palette = see.palette;
        if see.session.changes() {
            if let Some(form) = self.form.take() {
                self.declare(ui, see, form, asks);
                ui.add_space(ROWS);
            }
        } else {
            self.form = None;
        }
        let [declared, carried] = self.found(list);
        if list.declared.is_empty() {
            Note::new(Tone::Plain, details::EMPTY_VLANS.to_owned()).show(ui, palette);
        } else if declared.is_empty() && carried.is_empty() {
            Note::new(Tone::Plain, details::NO_VLAN_FOUND.to_owned()).show(ui, palette);
        }
        let widest = declared.iter().chain(&carried).map(|line| line.number);
        let pill = widest.max().map_or(PILL.0, |number| pill_width(ui, number));
        if !declared.is_empty() {
            self.list(ui, see, &declared, pill, asks);
        }
        if carried.is_empty() {
            return;
        }
        if !declared.is_empty() || list.declared.is_empty() {
            ui.add_space(2.0 * ROWS);
        }
        heading(ui, palette, details::CARRIED);
        ui.add_space(4.0);
        self.carried(ui, see, &carried, pill, asks);
        let all = list.declare_all().filter(|_| see.session.changes());
        // Une recherche n'en montre qu'une partie : « les 12 » ne se lirait pas.
        if let Some(text) = all.filter(|_| carried.len() == list.carried.len()) {
            ui.add_space(ROWS);
            let (_, line) = ui.allocate_space(vec2(ui.available_width(), SMALL_HEIGHT));
            let button = Button::text(&text, Look::Framed).small();
            let place = line.with_min_x(line.right() - button.needs(ui));
            let response = button.show(&mut part(ui, place, "Déclarer tous les VLAN"), palette);
            clip_node(ui, &response);
            self.own.push(response.id);
            if response.clicked() {
                asks.push(Ask::AdoptAll);
            }
        }
    }

    /// Les VLAN du schéma, et celui qui est déplié.
    fn list(&mut self, ui: &mut Ui, see: &See<'_>, lines: &[&VlanLine], pill: f32, asks: &mut Vec<Ask>) {
        let builder = UiBuilder::new()
            .scope_id(Id::unique("Liste des VLAN du schéma"))
            .accessibility_role(Role::ListBox)
            .accessibility_label(details::SCHEMA_VLANS);
        ui.scope_builder(builder, |ui| {
            let count = lines.len();
            let before = self.open;
            let open = before.and_then(|open| lines.iter().position(|line| line.number == open));
            let stop = self.row;
            let stop = stop.and_then(|stop| lines.iter().position(|line| line.number == stop));
            let stop = stop.unwrap_or(0);
            let end = open.map_or(count, |rank| rank + 1);
            let top = ui.cursor().top();
            let mut goes = self.lines(ui, see.palette, lines, (0..end, stop, pill));
            let mut shown = None;
            if let Some((rank, line)) = open.and_then(|rank| Some((rank, lines.get(rank)?))) {
                self.unfolded(ui, see, line, asks);
                shown = Some((rank, ui.cursor().top()));
                goes = goes.or(self.lines(ui, see.palette, lines, (end..count, stop, pill)));
            }
            if let Some(line) = goes.and_then(|rank| lines.get(rank)) {
                (self.row, self.reveals) = (Some(line.number), Some(line.number));
                self.enters = Some(Enter::Row(line.number));
                ui.ctx().request_repaint();
            }
            // Dépliée à l'instant, une ligne n'a pas encore sa hauteur : c'est pour l'image suivante.
            let is_laid = self.open == before && !ui.is_sizing_pass();
            let wanted = self.reveals.filter(|_| is_laid);
            if let Some(rank) = wanted.and_then(|own| lines.iter().position(|line| line.number == own)) {
                self.reveals = None;
                let under = match shown {
                    Some((open, bottom)) if open < rank => bottom - (top + end as f32 * ROW),
                    _ => 0.0,
                };
                let head = top + rank as f32 * ROW + under;
                let bottom = match shown {
                    Some((open, bottom)) if open == rank => bottom,
                    _ => head + ROW,
                };
                // Plus haut que le panneau, c'est son début qui compte.
                let bottom = bottom.min(head + ui.clip_rect().height() - 12.0);
                let place = Rect::from_x_y_ranges(ui.max_rect().x_range(), head..=bottom);
                ui.scroll_to_rect(place.expand2(vec2(0.0, 4.0)), None);
            }
            bound_to(ui, ui.min_rect().intersect(ui.clip_rect()));
        });
    }

    /// Des lignes qui se suivent. Seules celles que l'on voit se dessinent, et celle où s'arrête le clavier. Rend celle où va une flèche.
    fn lines(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        lines: &[&VlanLine],
        (range, stop, pill): (Range<usize>, usize, f32),
    ) -> Option<usize> {
        let mut goes = None;
        for (rank, rect) in seen_rows(ui, range, Some(stop)) {
            let Some(line) = lines.get(rank) else { continue };
            let id = row_id(line.number);
            if let Some(step) = arrows(ui, id) {
                goes = Some(step.from(rank, lines.len()));
            }
            self.line(ui, palette, (rect, line, pill), (rank, lines.len(), stop));
        }
        goes
    }

    fn line(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        (rect, line, pill): (Rect, &VlanLine, f32),
        (rank, count, stop): (usize, usize, usize),
    ) {
        let is_open = self.open == Some(line.number);
        let response = option(ui, rect, row_id(line.number), rank == stop);
        self.own.push(response.id);
        let spoken = line.spoken();
        response.widget_info(|| WidgetInfo::selected(Role::ListBoxOption, true, is_open, &spoken));
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.clear_toggled();
            node.set_expanded(is_open);
            node.set_position_in_set(rank + 1);
            node.set_size_of_set(count);
        });
        clip_node(ui, &response);
        self.arrive(ui, Enter::Row(line.number), &response);
        if response.hovered() {
            palette.hover(ui.painter(), rect);
        }
        if response.clicked() && !is_repeated(ui) {
            self.row = Some(line.number);
            ui.memory_mut(|memory| memory.request_focus(response.id));
            self.open = (!is_open).then_some(line.number);
            self.reveals = self.open;
            ui.ctx().request_repaint();
        }
        let place = pill_at(rect, pill);
        paint_pill(ui, palette, place, line);
        let at = pos2(rect.right() - CHEVRON / 2.0 - 2.0, rect.center().y);
        let (long, wide) = (4.0, 2.0);
        let points = if is_open {
            [vec2(-long, -wide), vec2(0.0, wide), vec2(long, -wide)]
        } else {
            [vec2(-wide, -long), vec2(wide, 0.0), vec2(-wide, long)]
        };
        let points = points.map(|by| at + by).to_vec();
        let chevron = Stroke::new(1.5, palette.second);
        ui.painter().add(Shape::line(points, chevron));
        let note = line.note();
        let note = ui.painter().layout_no_wrap(note, regular(SMALL), palette.second);
        let left = rect.right() - CHEVRON - BETWEEN - note.size().x;
        let under = pos2(left, rect.center().y - note.size().y / 2.0);
        ui.painter().galley(under, note, palette.second);
        let font = if is_open { strong(TEXT) } else { regular(TEXT) };
        let color = if line.name.is_empty() {
            palette.second
        } else {
            palette.ink
        };
        let from = place.right() + BETWEEN;
        let room = vec2((left - BETWEEN - from).max(0.0), ROW);
        let name = line.shown_name();
        let whole = ui.painter().layout_no_wrap(name.to_owned(), font.clone(), color);
        written(ui, name, font, color, pos2(from, rect.top()), room);
        if !is_open {
            let edge = Stroke::new(1.0, palette.rule);
            ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, edge);
        }
        focus_ring(ui, &response, rect.shrink(2.0), palette);
        if whole.size().x > room.x {
            response.on_hover_text(name);
        }
    }

    /// Le VLAN déplié : son nom, ses sous-réseaux, sa couleur, où il est, et de quoi le voir sur le plan ou le retirer.
    fn unfolded(&mut self, ui: &mut Ui, see: &See<'_>, line: &VlanLine, asks: &mut Vec<Ask>) {
        let (palette, changes) = (see.palette, see.session.changes());
        let (_, top) = ui.allocate_space(vec2(ui.available_width(), 6.0));
        let whole = ui.available_rect_before_wrap();
        let builder = UiBuilder::new()
            .max_rect(whole.shrink2(vec2(2.0, 0.0)))
            .scope_id(Id::unique(("VLAN déplié", see.work, line.number)))
            .accessibility_role(Role::Group)
            .accessibility_label(format!("VLAN {}", line.number));
        let mut child = ui.new_child(builder);
        let inner = &mut child;
        label(inner, palette, details::VLAN_NAME);
        inner.add_space(UNDER_LABEL);
        let place = self.place_of(see, line.number);
        self.field(inner, see, (line.number, Line::Name), (&line.name, &[]), asks);
        inner.add_space(ROWS);
        label(inner, palette, details::SUBNETS);
        inner.add_space(UNDER_LABEL);
        let own = (&*place.subnets.text, &*place.subnets.notes);
        self.field(inner, see, (line.number, Line::Subnets), own, asks);
        if changes {
            inner.add_space(ROWS);
            label(inner, palette, details::COLOR);
            inner.add_space(UNDER_LABEL);
            let (_, place) = inner.allocate_space(vec2(inner.available_width(), SMALL_HEIGHT));
            let before = line.rank();
            let mut chosen = before;
            let name = "Couleur d'un VLAN du schéma";
            shades(inner, palette, place, name, &mut chosen, &mut self.own);
            if let Some((color, _)) = chosen
                .filter(|_| chosen != before)
                .and_then(|rank| details::COLORS.get(rank))
            {
                asks.push(Ask::Color(line.number, *color));
            }
        }
        if let Some(place) = place.cables {
            inner.add_space(ROWS);
            Note::new(Tone::Plain, place).show(inner, palette);
        }
        if let Some(parts) = place.voice {
            inner.add_space(5.0);
            let note = Note {
                tone: Tone::Plain,
                parts,
                to: None,
            };
            note.show(inner, palette);
        }
        inner.add_space(ROWS + 2.0);
        let (_, room) = inner.allocate_space(vec2(inner.available_width(), SMALL_HEIGHT));
        // Regarder n'est pas modifier : il reste en lecture seule. C'est la vue qui dit si elle a de quoi montrer.
        let all = views::known(inner.ctx(), see.session);
        let is_shown = all.iter().any(|own| own.number == line.number && own.is_shown());
        let mut button = Button::text(details::SEE_VLAN, Look::Framed)
            .with(Glyph::Eye)
            .small();
        if !is_shown {
            button = button.because(inner, details::NOWHERE);
        }
        let place = room.with_max_x(room.left() + button.needs(inner));
        let button = button.show(&mut part(inner, place, "Voir où passe ce VLAN"), palette);
        clip_node(inner, &button);
        self.own.push(button.id);
        if !is_shown {
            inner.ctx().accesskit_node_builder(button.id, |node| {
                node.set_description(details::NOWHERE.to_owned());
            });
        } else if button.clicked() && !is_repeated(inner) {
            asks.push(Ask::Follow(line.number));
        }
        if changes {
            let button = Button::text(details::REMOVE_VLAN, Look::Danger).small();
            let left = place.right() + BETWEEN;
            let place = Rect::from_x_y_ranges(left..=left + button.needs(inner), room.y_range());
            let button = button.show(&mut part(inner, place, "Retirer ce VLAN"), palette);
            clip_node(inner, &button);
            self.own.push(button.id);
            if button.clicked() && !is_repeated(inner) {
                asks.push(Ask::Remove(line.clone()));
            }
        }
        inner.add_space(ROWS + 2.0);
        let end = child.min_rect().bottom();
        bound_to(&child, child.min_rect().intersect(ui.clip_rect()));
        ui.advance_cursor_after_rect(Rect::from_min_max(top.min, pos2(whole.right(), end)));
        let edge = Stroke::new(1.0, palette.rule);
        ui.painter().hline(whole.x_range(), end - 0.5, edge);
    }

    /// Où est ce VLAN, et ses sous-réseaux. Le schéma ne se relit que s'il a changé.
    fn place_of(&mut self, see: &See<'_>, number: VlanId) -> Place {
        let now = see.session.version();
        if let Some((.., place)) = self
            .place
            .as_ref()
            .filter(|(own, version, _)| (*own, *version) == (number, now))
        {
            return place.clone();
        }
        let document = see.session.document();
        let place = Place {
            cables: details::vlan_place(document, number),
            voice: details::voice_place(document, number),
            subnets: details::subnets(document, number),
        };
        self.place = Some((number, now, place.clone()));
        place
    }

    /// Un champ de la fiche, qui s'écrit par Entrée ou en le quittant. `value` : ce que dit le schéma ; `notes` : ce qui en étonne.
    fn field(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        (number, line): (VlanId, Line),
        (value, notes): (&str, &[String]),
        asks: &mut Vec<Ask>,
    ) {
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), SMALL_HEIGHT));
        let known = self.slot(line).take();
        let mut naming = match known {
            Some(own) if own.number == number && own.work == see.work => own,
            // Une autre ligne s'est dépliée : ce qui était tapé dans la première se garde.
            other => {
                asks.extend(other.and_then(Naming::ask));
                Naming {
                    line,
                    work: see.work,
                    number,
                    text: value.to_owned(),
                    value: value.to_owned(),
                    had_keyboard: false,
                    why: None,
                    is_told: true,
                }
            }
        };
        if naming.value != value {
            // Annulé ou rétabli : ce qui n'était pas touché suit le schéma.
            if !naming.is_typed() {
                value.clone_into(&mut naming.text);
            }
            value.clone_into(&mut naming.value);
        }
        let id = naming.id();
        self.own.push(id);
        let enters = self.enters == Some(naming.enter()) && !ui.is_sizing_pass();
        if enters {
            self.enters = None;
            enter_field(ui, id, &naming.text, true);
        }
        let spoken = match line {
            Line::Name => format!("Nom du VLAN {number}"),
            Line::Subnets => format!("Sous-réseaux du VLAN {number}"),
        };
        let field = Field::new(id, &spoken)
            .most(naming.most())
            .wrong(naming.why.is_some())
            .arrives(enters);
        if !see.session.changes() {
            let response = field.read(ui, see.palette, rect, value);
            clip_node(ui, &response);
            self.told(ui, see.palette, (id, rect), (None, notes), true);
            // Le schéma vient de passer en lecture seule : ce qui se tapait se dit perdu.
            asks.extend(naming.ask());
            return;
        }
        let has = ui.memory(|memory| memory.has_focus(id));
        if has && !naming.is_typed() {
            // Rien n'est tapé : Ctrl+Z est pour le schéma.
            ui.input_mut(|input| input.events.retain(|event| !is_step(event)));
        }
        let goes = has && !enters && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter));
        naming.join_lines(ui.ctx());
        let response = field.show(ui, see.palette, rect, &mut naming.text);
        clip_node(ui, &response);
        if response.changed() {
            naming.why = None;
        }
        self.told(
            ui,
            see.palette,
            (id, rect),
            (naming.why.as_deref(), notes),
            naming.is_told,
        );
        naming.is_told = true;
        let has = response.has_focus();
        let is_left = naming.had_keyboard && !has && !ui.input(|input| input.pointer.any_down());
        naming.had_keyboard = has || naming.had_keyboard && !is_left;
        if (goes || is_left) && naming.is_typed() {
            asks.push(naming.written(goes));
            // Écrit, il revient du schéma tel qu'il y est gardé, et ce qui en étonne se montre à l'image suivante.
            naming.value.clone_from(&naming.text);
            (naming.why, naming.is_told) = (None, !goes);
        }
        *self.slot(line) = Some(naming);
    }

    /// Ce qu'il y a à dire d'un champ, dessous : pourquoi il est refusé, sinon ce qui étonne. `is_told` : on l'a déjà amené sous les yeux.
    fn told(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        (id, rect): (Id, Rect),
        (why, notes): (Option<&str>, &[String]),
        is_told: bool,
    ) {
        let all: Vec<(Tone, &str)> = match why {
            Some(why) => vec![(Tone::Alert, why)],
            None => notes.iter().map(|note| (Tone::Warning, &**note)).collect(),
        };
        if why.is_some() {
            let edge = Stroke::new(2.0, palette.alert);
            ui.painter().rect_stroke(rect, 2, edge, StrokeKind::Inside);
        }
        let mut whole = rect;
        for (rank, (tone, text)) in all.iter().enumerate() {
            ui.add_space(if rank == 0 { 5.0 } else { 3.0 });
            let note = Note::new(*tone, (*text).to_owned()).show(ui, palette);
            whole = whole.union(note.rect);
        }
        if all.is_empty() {
            return;
        }
        let said: Vec<&str> = all.iter().map(|(_, text)| *text).collect();
        let said = said.join(" ");
        ui.ctx().accesskit_node_builder(id, |node| {
            node.set_description(said.clone());
        });
        if !is_told {
            ui.scroll_to_rect(whole.expand2(vec2(0.0, 6.0)), None);
            self.said = said;
        }
    }

    /// Le numéro, le nom et la couleur d'un VLAN de plus, et le bouton qui le déclare.
    fn declare(&mut self, ui: &mut Ui, see: &See<'_>, mut form: Form, asks: &mut Vec<Ask>) {
        let palette = see.palette;
        let [number, name] = form.ids();
        let under = ui.painter().add(Shape::Noop);
        let whole = ui.available_rect_before_wrap();
        let builder = UiBuilder::new()
            .max_rect(whole.shrink(PAD))
            .scope_id(Id::unique("Ajouter un VLAN au schéma"))
            .accessibility_role(Role::Group)
            .accessibility_label(details::ADD_VLAN);
        let mut child = ui.new_child(builder);
        let inner = &mut child;
        let row = inner.available_rect_before_wrap();
        let left = row.with_max_x(row.left() + NUMBER);
        let right = row.with_min_x(left.right() + BETWEEN);
        let enters = self.enters == Some(Enter::Number) && !inner.is_sizing_pass();
        if enters {
            self.enters = None;
            enter_field(inner, number, &form.number, true);
        }
        let has = |ui: &Ui, id: Id| ui.memory(|memory| memory.has_focus(id));
        if form.is_empty() && (has(inner, number) || has(inner, name)) {
            inner.input_mut(|input| input.events.retain(|event| !is_step(event)));
        }
        let in_field = has(inner, number) || has(inner, name);
        // L'appui qui vient d'ouvrir la déclaration ne la valide pas.
        let is_held = is_repeated(inner);
        let pressed = in_field && inner.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter));
        let mut goes = pressed && !enters && !is_held;
        let refused = |form: &Form| {
            let why = form.is_judged.then(|| form.ask(see.session.document()).err());
            why.flatten()
        };
        let why = refused(&form);
        let mut field = |place: Rect, id: Id, title: &str, most, is_wrong, text: &mut String| {
            let ui = &mut part(inner, place, (id, "place"));
            label(ui, palette, title);
            ui.add_space(UNDER_LABEL);
            let (_, rect) = ui.allocate_space(vec2(ui.available_width(), SMALL_HEIGHT));
            self.own.push(id);
            let field = Field::new(id, title).most(most).wrong(is_wrong);
            let field = field.arrives(enters && id == number);
            let response = field.show(ui, palette, rect, text);
            clip_node(ui, &response);
            (response, rect)
        };
        let (typed, rect) = field(
            left,
            number,
            details::NUMBER,
            MOST_DIGITS,
            why.is_some(),
            &mut form.number,
        );
        let (_, other) = field(
            right,
            name,
            details::VLAN_NAME,
            MAX_SHORT_TEXT,
            false,
            &mut form.name,
        );
        inner.advance_cursor_after_rect(Rect::from_min_max(row.min, other.max));
        if typed.changed() {
            form.is_judged = false;
        }
        let has_number = typed.has_focus();
        // Quitté vide, il ne se juge pas encore.
        form.is_judged |= form.had_number && !has_number && !form.number.trim().is_empty();
        form.had_number = has_number;
        if let Some(why) = why.filter(|_| form.is_judged) {
            let edge = Stroke::new(2.0, palette.alert);
            inner.painter().rect_stroke(rect, 2, edge, StrokeKind::Inside);
            inner.ctx().accesskit_node_builder(number, |node| {
                node.set_description(why.clone());
            });
            inner.add_space(5.0);
            let place = Note::new(Tone::Alert, why).show(inner, palette).rect;
            if !std::mem::replace(&mut form.is_told, true) {
                let whole = Rect::from_min_max(row.min, place.max);
                inner.scroll_to_rect(whole.expand2(vec2(0.0, 6.0)), None);
            }
        } else {
            form.is_told = false;
        }

        inner.add_space(ROWS);
        label(inner, palette, details::COLOR);
        inner.add_space(UNDER_LABEL);
        let button = Button::text(details::DECLARE, Look::Primary).small();
        let wide = button.needs(inner);
        let (_, line) = inner.allocate_space(vec2(inner.available_width(), SMALL_HEIGHT));
        let mut chosen = Some(form.color);
        let salt = "Couleur d'un VLAN à déclarer";
        shades(inner, palette, line, salt, &mut chosen, &mut self.own);
        form.color = chosen.unwrap_or(form.color);
        let place = line.with_min_x(line.right() - wide);
        let button = button.show(&mut part(inner, place, "Déclarer ce VLAN du schéma"), palette);
        clip_node(inner, &button);
        self.own.push(button.id);
        goes |= button.clicked() && !is_held;

        let end = child.min_rect().bottom() + PAD;
        let all = Rect::from_min_max(whole.min, pos2(whole.right(), end));
        let edge = Stroke::new(1.0, palette.border);
        let frame = Shape::rect_stroke(all, RADIUS_TOUCH, edge, StrokeKind::Inside);
        ui.painter().set(under, frame);
        bound_to(&child, all.intersect(ui.clip_rect()));
        ui.advance_cursor_after_rect(all);
        if goes {
            match form.ask(see.session.document()) {
                Ok(ask) => {
                    asks.push(ask);
                    return;
                }
                Err(why) => {
                    (form.is_judged, form.is_told) = (true, false);
                    self.said = why;
                    self.enters = Some(Enter::Number);
                    ui.ctx().request_repaint();
                }
            }
        }
        self.form = Some(form);
    }

    /// Les VLAN qu'un câble porte et que le schéma ne déclare pas. Un seul arrêt du clavier, sur leurs boutons.
    fn carried(&mut self, ui: &mut Ui, see: &See<'_>, lines: &[&VlanLine], pill: f32, asks: &mut Vec<Ask>) {
        let (palette, changes) = (see.palette, see.session.changes());
        let stop = self.carried;
        let stop = stop.and_then(|stop| lines.iter().position(|line| line.number == stop));
        let stop = stop.unwrap_or(0);
        let top = ui.cursor().top();
        let wide = Button::text(details::DECLARE, Look::Framed).small().needs(ui);
        let mut goes = None;
        for (rank, rect) in seen_rows(ui, 0..lines.len(), changes.then_some(stop)) {
            let Some(line) = lines.get(rank) else { continue };
            let place = pill_at(rect, pill);
            paint_dashed(ui, palette, place, line.number);
            let note = line.note();
            let node = ui.interact(rect, carried_id(line.number).with("ligne"), Sense::hover());
            node.widget_info(|| {
                WidgetInfo::labeled(Role::Label, true, format!("VLAN {}, {note}", line.number))
            });
            clip_node(ui, &node);
            let at = pos2(place.right() + BETWEEN, rect.top());
            written(
                ui,
                &note,
                regular(TEXT),
                palette.second,
                at,
                vec2(rect.width(), ROW),
            );
            let edge = Stroke::new(1.0, palette.rule);
            ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, edge);
            if !changes {
                continue;
            }
            let id = carried_id(line.number);
            if let Some(step) = arrows(ui, id) {
                goes = Some(step.from(rank, lines.len()));
            }
            let place = Rect::from_center_size(rect.center(), vec2(wide, ROW - 6.0));
            let place = place.translate(vec2(rect.right() - place.right(), -0.5));
            let response = option(ui, place, id, rank == stop);
            self.own.push(id);
            let spoken = format!("Déclarer le VLAN {}, {note}", line.number);
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &spoken));
            clip_node(ui, &response);
            self.arrive(ui, Enter::Carried(line.number), &response);
            small_button(ui, palette, place, &response);
            if response.clicked() && !is_repeated(ui) {
                self.carried = lines.get(rank + 1).map(|line| line.number);
                asks.push(Ask::Adopt(line.number));
            }
        }
        if let Some((rank, line)) = goes.and_then(|rank| Some((rank, lines.get(rank)?))) {
            self.carried = Some(line.number);
            self.enters = Some(Enter::Carried(line.number));
            let head = top + rank as f32 * ROW;
            let place = Rect::from_x_y_ranges(ui.max_rect().x_range(), head..=head + ROW);
            ui.scroll_to_rect(place.expand2(vec2(0.0, 4.0)), None);
            ui.ctx().request_repaint();
        }
    }

    /// Donne le clavier à ce qui l'attendait.
    fn arrive(&mut self, ui: &Ui, at: Enter, response: &Response) {
        if self.enters == Some(at) && !ui.is_sizing_pass() {
            self.enters = None;
            response.request_focus();
        }
    }
}

/// Les lignes que l'on voit, et `apart` si elle est plus loin : leur rang et leur place. Prend la hauteur de toutes.
pub(in crate::properties) fn seen_rows(
    ui: &mut Ui,
    range: Range<usize>,
    apart: Option<usize>,
) -> Vec<(usize, Rect)> {
    if range.is_empty() {
        return Vec::new();
    }
    let (_, whole) = ui.allocate_space(vec2(ui.available_width(), ROW * range.len() as f32));
    let clip = ui.clip_rect();
    let at = |y: f32| ((y - whole.top()) / ROW).floor().max(0.0) as usize + range.start;
    let shown = at(clip.top())..(at(clip.bottom()) + 1).min(range.end);
    let apart = apart.filter(|own| range.contains(own) && !shown.contains(own));
    let place = |rank: usize| {
        let top = whole.top() + (rank - range.start) as f32 * ROW;
        Rect::from_min_size(pos2(whole.left(), top), vec2(whole.width(), ROW))
    };
    shown.chain(apart).map(|rank| (rank, place(rank))).collect()
}

/// Un bouton cerné à cette place, dont le clavier se règle à part.
fn small_button(ui: &Ui, palette: &Palette, place: Rect, response: &Response) {
    let corner = CornerRadius::same(RADIUS_TOUCH);
    let is_ringed = palette.scene == kyf_scene::theme::Theme::Contrast && response.hovered();
    let is_lit = response.hovered() && !is_ringed;
    let (fill, ink) = if is_lit {
        (palette.active, palette.on_active)
    } else {
        (palette.field, palette.ink)
    };
    let edge = Stroke::new(if is_ringed { 3.0 } else { 1.0 }, palette.border);
    ui.painter().rect(place, corner, fill, edge, StrokeKind::Inside);
    let center = place.center();
    ui.painter().text(
        center,
        Align2::CENTER_CENTER,
        details::DECLARE,
        regular(TEXT),
        ink,
    );
    focus_ring(ui, response, place, palette);
}

/// La largeur de la pastille de ce numéro.
fn pill_width(ui: &Ui, number: VlanId) -> f32 {
    let font = strong(badge::TEXT_SIZE as f32);
    let text = ui
        .painter()
        .layout_no_wrap(number.to_string(), font, Color32::PLACEHOLDER);
    (text.size().x + 2.0 * PILL.2).ceil().max(PILL.0)
}

fn pill_at(row: Rect, width: f32) -> Rect {
    let top = (row.center().y - PILL.1 / 2.0).round();
    Rect::from_min_size(pos2(row.left() + 1.0, top), vec2(width, PILL.1))
}

/// Le numéro d'un VLAN dans sa couleur, comme sur le plan.
fn paint_pill(ui: &Ui, palette: &Palette, place: Rect, line: &VlanLine) {
    let shade = line.shade();
    let fill = shade.map_or(theme::color(palette.scene, Token::Plan), |shade| {
        theme::tint(palette.scene, shade)
    });
    let edge = theme::color(palette.scene, shade.unwrap_or(Token::Second));
    let corner = CornerRadius::same(badge::FRAME_CORNER as u8);
    let stroke = Stroke::new(badge::FRAME_LINE as f32, edge);
    ui.painter().rect(place, corner, fill, stroke, StrokeKind::Inside);
    let ink = theme::color(palette.scene, Token::Text);
    number_in(ui, place.center(), line.number, ink);
}

/// La même, en pointillés : rien ne dit encore sa couleur.
fn paint_dashed(ui: &Ui, palette: &Palette, place: Rect, number: VlanId) {
    let edge = place.shrink(0.5);
    let corners = [
        edge.left_top(),
        edge.right_top(),
        edge.right_bottom(),
        edge.left_bottom(),
        edge.left_top(),
    ];
    let line = Stroke::new(1.0, palette.second);
    ui.painter().extend(Shape::dashed_line(&corners, line, 3.0, 3.0));
    number_in(ui, place.center(), number, palette.ink);
}

fn number_in(ui: &Ui, center: Pos2, number: VlanId, ink: Color32) {
    let font = strong(badge::TEXT_SIZE as f32);
    ui.painter()
        .text(center, Align2::CENTER_CENTER, number.to_string(), font, ink);
}
