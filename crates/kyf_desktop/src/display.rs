//! Le menu « Affichage » (planche 2H) : ce qui s'écrit sur le plan, et la forme des câbles. Il reste ouvert, pour comparer.

use crate::bar::{Ask, BETWEEN, EDGE, ISLAND, State, menu_frame};
use crate::ports::is_low;
use crate::theme::{Palette, RADIUS_TOUCH, SMALL, TEXT, regular, strong};
use crate::widgets::{
    Button, Glyph, HEIGHT, ISLAND_PAD, announce, clip_node, focus_ring, menu_rule, menu_title,
};
use eframe::egui::{
    self, Align, Color32, Context, EventFilter, FocusDirection, Id, Key, Modifiers, PointerButton, Popup,
    PopupCloseBehavior, PopupKind, Rect, RectAlign, Response, ScrollArea, Sense, SetOpenCommand, Stroke,
    StrokeKind, Ui, WidgetInfo, accesskit::Role, pos2, vec2,
};
use kyf_app::ViewSetting;
use kyf_app::display::{self as words, Level, SHAPES};
use kyf_app::legend;
use kyf_app::model::{CableShape, LabelSettings};

/// Largeur du menu, sans son cadre.
const WIDTH: f32 = 296.0;
/// Hauteur d'un niveau, puis celle d'un niveau qui s'explique sur une seconde ligne.
const ROWS: (f32, f32) = (34.0, 46.0);
/// Avant la coche, et après elle.
const MARK: (f32, f32) = (10.0, 8.0);
/// La taille de la coche, et la place qu'elle a.
const CHECK: (f32, f32) = (16.0, 18.0);

/// Le nom du menu pour egui : le même, qu'il soit sur son bouton ou en bas.
fn id() -> Id {
    Id::unique("Affichage du plan")
}

/// Vrai si le menu est ouvert.
pub fn is_open(ctx: &Context) -> bool {
    Popup::is_id_open(ctx, id())
}

/// Ce que le menu a dit, et où était le clavier, à l'image d'avant.
#[derive(Clone)]
struct Last {
    pass: u64,
    labels: LabelSettings,
    shape: CableShape,
    said: String,
    has_keyboard: bool,
}

/// Le menu, sur son bouton. Rend ce qui est choisi.
pub fn menu(button: &Response, palette: &Palette, state: &State<'_>) -> Option<Ask> {
    let popup = Popup::menu(button)
        .id(id())
        .anchor(button.rect.expand(ISLAND_PAD))
        .gap(3.0);
    if button.clicked() && !button.clicked_by(PointerButton::Primary) {
        take_keyboard(&button.ctx);
    }
    show(popup, button, palette, |ui| content(ui, palette, state, WIDTH))
}

/// Le même, quand son bouton n'a pas la place : au-dessus de « ··· », ou en bas d'une petite fenêtre, d'un bord à l'autre. `opens` : on vient de le demander ; vrai si c'est au clavier. `button` : d'où l'on vient.
pub fn low(
    ui: &Ui,
    button: &Response,
    palette: &Palette,
    state: &State<'_>,
    opens: Option<bool>,
) -> Option<Ask> {
    let all = ui.ctx().content_rect();
    let (from, align, width) = if is_low(all.width()) {
        let corner = pos2(all.left() + EDGE, all.bottom() - EDGE);
        let width = all.width() - 2.0 * EDGE - 10.0;
        (
            Rect::from_min_size(corner, vec2(0.0, 0.0)),
            RectAlign::TOP_START,
            width,
        )
    } else {
        let from = button.rect.expand(ISLAND_PAD).translate(vec2(0.0, -3.0));
        (from, RectAlign::TOP_END, WIDTH)
    };
    if opens == Some(true) {
        take_keyboard(ui.ctx());
    }
    let popup = Popup::new(id(), ui.ctx().clone(), from, ui.layer_id())
        .kind(PopupKind::Menu)
        .open_memory(opens.map(|_| SetOpenCommand::Bool(true)))
        .align(align)
        .align_alternatives(&[]);
    show(popup, button, palette, |ui| {
        header(ui, palette, width);
        content(ui, palette, state, width)
    })
}

/// Ouvert au clavier, il le prendra sur ce qui est retenu, dès qu'il aura sa place.
fn take_keyboard(ctx: &Context) {
    ctx.data_mut(|data| data.insert_temp(id().with("clavier"), true));
}

fn show(
    popup: Popup<'_>,
    button: &Response,
    palette: &Palette,
    content: impl FnOnce(&mut Ui) -> Option<Ask>,
) -> Option<Ask> {
    let ctx = &button.ctx;
    // Échap a déjà repris le clavier : il compte tel qu'il était à l'image d'avant.
    let last: Option<Last> = ctx.data(|data| data.get_temp(id()));
    let shown = popup
        .accessible_name(words::NAME)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .frame(menu_frame(palette))
        .show(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            content(ui)
        })?;
    let by_mouse = ctx.input(|input| input.pointer.any_click());
    if shown.response.should_close() && !by_mouse && last.is_some_and(|last| last.has_keyboard) {
        // Le clavier retourne d'où il vient, pas au plan.
        button.request_focus();
    }
    shown.inner
}

/// Le nom du menu et sa croix, quand aucun bouton ne dit d'où il sort.
fn header(ui: &mut Ui, palette: &Palette, width: f32) {
    let (rect, title) = ui.allocate_exact_size(vec2(width, ROWS.0), Sense::hover());
    title.widget_info(|| WidgetInfo::labeled(Role::Heading, true, words::NAME));
    let galley = ui
        .painter()
        .layout_no_wrap(words::NAME.to_owned(), strong(15.0), palette.ink);
    let at = pos2(rect.left() + MARK.0, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(at, galley, palette.ink);
    let cross = Rect::from_center_size(
        pos2(rect.right() - HEIGHT / 2.0, rect.center().y),
        vec2(HEIGHT, HEIGHT),
    );
    let mut own = ui.new_child(egui::UiBuilder::new().max_rect(cross));
    if Button::glyph("Fermer", Glyph::Close)
        .show(&mut own, palette)
        .clicked()
    {
        ui.close();
    }
}

fn content(ui: &mut Ui, palette: &Palette, state: &State<'_>, width: f32) -> Option<Ask> {
    let takes = id().with("clavier");
    let takes = !ui.is_sizing_pass() && ui.data_mut(|data| data.remove_temp::<bool>(takes)).is_some();
    // Ce que la barre du bas et les marges laissent de la fenêtre.
    let most = ui.ctx().content_rect().height() - ISLAND - 2.0 * EDGE - 4.0 * BETWEEN;
    let session = state.session;
    let document = session.document();
    let (labels, shape) = (document.labels(), document.cabling().shape);
    let changes = session.changes();
    let mut picked = None;
    let scrolled = ScrollArea::vertical().max_height(most).min_scrolled_height(most);
    scrolled.show(ui, |ui| {
        menu_title(ui, palette, words::WRITTEN, width);
        let level = Level::of(labels);
        let mixed = level.is_none().then(|| words::mixed(labels));
        let count = Level::ALL.len() + usize::from(mixed.is_some());
        for (rank, one) in Level::ALL.into_iter().enumerate() {
            let row = Row {
                name: one.name(),
                note: one.note(),
                below: None,
                is_on: level == Some(one),
                changes,
                place: (rank, count),
            };
            let response = row.show(ui, palette, width);
            if response.clicked() {
                picked = Some(Ask::View(ViewSetting::Labels(one.over(labels))));
            }
            if takes && level == Some(one) {
                response.request_focus();
            }
        }
        if let Some(mixed) = &mixed {
            let row = Row {
                name: words::FROM_FILE,
                note: "",
                below: Some(mixed),
                is_on: true,
                changes,
                place: (count - 1, count),
            };
            let response = row.show(ui, palette, width);
            if takes {
                response.request_focus();
            }
        }
        if changes {
            said(ui, palette, words::PLAN_ONLY, width, None);
        }
        if let Some(still) = words::still_shown(document) {
            said(ui, palette, &still, width, None);
        }
        menu_rule(ui, palette, width);
        menu_title(ui, palette, words::SHAPE, width);
        if let Some(shape) = shapes(ui, palette, shape, changes, width) {
            picked = Some(Ask::View(ViewSetting::Shape(shape)));
        }
        if changes {
            said(ui, palette, words::OWN_SHAPE, width, None);
        }
        menu_rule(ui, palette, width);
        if tick(ui, palette, legend::NAME, state.legend, width).clicked() {
            picked = Some(Ask::Legend(!state.legend));
        }
        if !changes {
            menu_rule(ui, palette, width);
            said(ui, palette, legend::LOCKED, width, Some(Glyph::Lock));
        }
    });
    remember(ui, labels, shape);
    picked
}

/// Dit ce qui vient de changer, par un choix ou par « Annuler », et retient si le clavier est ici.
fn remember(ui: &Ui, labels: LabelSettings, shape: CableShape) {
    let pass = ui.ctx().cumulative_pass_nr();
    let last: Option<Last> = ui.data(|data| data.get_temp(id()));
    // Une image sans lui : il vient de s'ouvrir, et n'a rien à dire.
    let last = last.filter(|last| last.pass + 1 >= pass);
    let said = match last {
        None => String::new(),
        Some(last) if last.labels != labels => words::says(labels),
        Some(last) if last.shape != shape => words::says_shape(shape).to_owned(),
        Some(last) => last.said,
    };
    announce(ui, "affichage changé", ui.min_rect().min, &said);
    let focused = ui.memory(|memory| memory.focused());
    let layer = ui.layer_id();
    let has_keyboard = focused
        .and_then(|focused| ui.ctx().read_response(focused))
        .is_some_and(|response| response.layer_id == layer);
    let last = Last {
        pass,
        labels,
        shape,
        said,
        has_keyboard,
    };
    ui.data_mut(|data| data.insert_temp(id(), last));
}

/// Un niveau.
struct Row<'a> {
    name: &'a str,
    /// Ce qui se dit à droite.
    note: &'a str,
    /// Ce qui se dit dessous.
    below: Option<&'a str>,
    is_on: bool,
    changes: bool,
    /// Son rang, et combien il y en a.
    place: (usize, usize),
}

impl Row<'_> {
    fn show(self, ui: &mut Ui, palette: &Palette, width: f32) -> Response {
        let left = MARK.0 + CHECK.1 + MARK.1;
        let below = self.below.map(|text| {
            let room = width - left - MARK.0;
            ui.painter()
                .layout(text.to_owned(), regular(SMALL), Color32::PLACEHOLDER, room)
        });
        let sense = if self.changes {
            Sense::click()
        } else {
            Sense::focusable_noninteractive()
        };
        let height = below
            .as_ref()
            .map_or(ROWS.0, |below| (below.size().y + 30.0).max(ROWS.1));
        let (rect, response) = ui.allocate_exact_size(vec2(width, height), sense);
        let spoken = [self.name, self.note, self.below.unwrap_or_default()];
        let spoken: Vec<&str> = spoken.into_iter().filter(|text| !text.is_empty()).collect();
        let spoken = spoken.join(", ");
        response.widget_info(|| WidgetInfo::selected(Role::MenuItemRadio, self.changes, self.is_on, &spoken));
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_position_in_set(self.place.0);
            node.set_size_of_set(self.place.1);
            if !self.changes {
                node.set_description(legend::LOCKED.to_owned());
            }
        });
        clip_node(ui, &response);
        if response.gained_focus() {
            response.scroll_to_me(None);
        }
        let painter = ui.painter();
        let is_lit = self.is_on || self.changes && (response.hovered() || response.has_focus());
        let (ink, second) = match (is_lit, self.changes) {
            (true, _) => (palette.on_active, palette.on_active),
            (false, true) => (palette.ink, palette.second),
            (false, false) => (palette.second, palette.second),
        };
        if is_lit {
            painter.rect_filled(rect, RADIUS_TOUCH, palette.active);
        }
        let font = if self.is_on { strong(TEXT) } else { regular(TEXT) };
        let name = painter.layout_no_wrap(self.name.to_owned(), font, ink);
        let whole = name.size().y + below.as_ref().map_or(0.0, |below| below.size().y);
        let top = rect.center().y - whole / 2.0;
        if self.is_on {
            let at = pos2(rect.left() + MARK.0 + CHECK.1 / 2.0, rect.center().y);
            Glyph::Check.paint_in(painter, at, CHECK.0, ink);
        }
        let under = top + name.size().y;
        painter.galley(pos2(rect.left() + left, top), name, ink);
        if let Some(below) = below {
            painter.galley(pos2(rect.left() + left, under), below, second);
        }
        if !self.note.is_empty() {
            let at = pos2(rect.right() - MARK.0, rect.center().y);
            painter.text(at, egui::Align2::RIGHT_CENTER, self.note, regular(SMALL), second);
        }
        focus_ring(ui, &response, rect.shrink(1.0), palette);
        response
    }
}

/// Une ligne à cocher.
fn tick(ui: &mut Ui, palette: &Palette, name: &str, is_on: bool, width: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(width, ROWS.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::MenuItemCheckBox, true, is_on, name));
    clip_node(ui, &response);
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    let painter = ui.painter();
    let is_lit = response.hovered() || response.has_focus();
    let ink = if is_lit { palette.on_active } else { palette.ink };
    if is_lit {
        painter.rect_filled(rect, RADIUS_TOUCH, palette.active);
    }
    let square = Rect::from_center_size(
        pos2(rect.left() + MARK.0 + CHECK.0 / 2.0, rect.center().y),
        vec2(CHECK.0, CHECK.0),
    );
    // Sur une ligne choisie, le fond a changé : la case prend l'encre de la ligne.
    let (mark, field) = if is_lit {
        (palette.active, palette.active)
    } else {
        (palette.on_ink, palette.field)
    };
    let fill = if is_on { ink } else { field };
    let edge = Stroke::new(1.0, ink);
    painter.rect(square, RADIUS_TOUCH, fill, edge, StrokeKind::Inside);
    if is_on {
        Glyph::Check.paint_in(painter, square.center(), CHECK.0 - 2.0, mark);
    }
    let name = painter.layout_no_wrap(name.to_owned(), regular(TEXT), ink);
    let left = rect.left() + MARK.0 + CHECK.1 + MARK.1;
    painter.galley(pos2(left, rect.center().y - name.size().y / 2.0), name, ink);
    focus_ring(ui, &response, rect.shrink(1.0), palette);
    response
}

/// Une phrase sous un groupe. Trop longue, elle passe à la ligne.
fn said(ui: &mut Ui, palette: &Palette, text: &str, width: f32, glyph: Option<Glyph>) {
    let before = MARK.0 + glyph.map_or(0.0, |_| CHECK.0 + 4.0);
    let mut job = egui::text::LayoutJob::simple(
        text.to_owned(),
        regular(SMALL),
        palette.second,
        width - before - MARK.0,
    );
    job.halign = Align::Min;
    let galley = ui.painter().layout_job(job);
    let (rect, label) = ui.allocate_exact_size(vec2(width, galley.size().y + 8.0), Sense::hover());
    label.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    clip_node(ui, &label);
    if let Some(glyph) = glyph {
        let at = pos2(rect.left() + MARK.0 + CHECK.0 / 2.0, rect.center().y);
        glyph.paint_in(ui.painter(), at, 14.0, palette.second);
    }
    let at = pos2(rect.left() + before, rect.top() + 2.0);
    ui.painter().galley(at, galley, palette.second);
}

/// Les trois formes, en boutons joints. Gauche et droite vont de l'une à l'autre.
fn shapes(ui: &mut Ui, palette: &Palette, own: CableShape, changes: bool, width: f32) -> Option<CableShape> {
    let (rect, _) = ui.allocate_exact_size(vec2(width, HEIGHT + 6.0), Sense::hover());
    let rect = Rect::from_min_size(rect.min + vec2(MARK.0, 2.0), vec2(width - 2.0 * MARK.0, HEIGHT));
    let each = rect.width() / SHAPES.len() as f32;
    let sense = if changes {
        Sense::click()
    } else {
        Sense::focusable_noninteractive()
    };
    let mut picked = None;
    let mut all = Vec::new();
    for (rank, (shape, name)) in SHAPES.into_iter().enumerate() {
        let left = rect.left() + each * rank as f32;
        let place = Rect::from_min_size(pos2(left, rect.top()), vec2(each, HEIGHT));
        let response = ui.interact(place, id().with(name), sense);
        let is_on = shape == own;
        response.widget_info(|| WidgetInfo::selected(Role::MenuItemRadio, changes, is_on, name));
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_position_in_set(rank);
            node.set_size_of_set(SHAPES.len());
            if !changes {
                node.set_description(legend::LOCKED.to_owned());
            }
        });
        clip_node(ui, &response);
        if response.gained_focus() {
            response.scroll_to_me(None);
        }
        if response.clicked() && changes {
            picked = Some(shape);
        }
        let is_lit = is_on || changes && response.hovered();
        let (fill, ink) = match (is_lit, changes) {
            (true, _) => (palette.active, palette.on_active),
            (false, true) => (palette.field, palette.ink),
            (false, false) => (palette.surface, palette.second),
        };
        ui.painter().rect_filled(place, 0, fill);
        let font = if is_on { strong(TEXT) } else { regular(TEXT) };
        ui.painter()
            .text(place.center(), egui::Align2::CENTER_CENTER, name, font, ink);
        all.push((response, place));
    }
    let line = Stroke::new(1.0, palette.border);
    for (_, place) in &all[1..] {
        ui.painter().vline(place.left(), place.y_range(), line);
    }
    ui.painter()
        .rect_stroke(rect, RADIUS_TOUCH, line, StrokeKind::Inside);
    for (response, place) in &all {
        focus_ring(ui, response, *place, palette);
    }
    walk(ui, &all);
    picked
}

fn walk(ui: &Ui, all: &[(Response, Rect)]) {
    let Some(own) = all.iter().position(|(response, _)| response.has_focus()) else {
        return;
    };
    let pressed = |key| ui.input_mut(|input| input.count_and_consume_key(Modifiers::NONE, key));
    let (back, on) = (pressed(Key::ArrowLeft), pressed(Key::ArrowRight));
    let next = (own + on).saturating_sub(back).min(all.len() - 1);
    let filter = EventFilter {
        horizontal_arrows: true,
        ..EventFilter::default()
    };
    ui.memory_mut(|memory| {
        memory.set_focus_lock_filter(all[own].0.id, filter);
        if next != own {
            memory.move_focus(FocusDirection::None);
            memory.request_focus(all[next].0.id);
        }
    });
}
