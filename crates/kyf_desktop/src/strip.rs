//! La rangée des onglets, en haut de la fenêtre (planches 1B et 1G).

use crate::banner::color;
use crate::bar::{drop_down, key, menu_frame};
use crate::theme::{self, Palette, RADIUS_TOUCH, SMALL, TEXT, regular, strong};
use crate::widgets::{Button, Glyph, Line, Look, bound, focus_ring, menu_rule, menu_title, scroll_style};
use eframe::egui::{
    self, Align2, Color32, Context, Event, EventFilter, FocusDirection, Galley, Id, Popup, PopupKind, Pos2,
    Rect, Response, RichText, ScrollArea, Sense, SetOpenCommand, Ui, WidgetInfo, accesskit::Role, pos2,
    text::LayoutJob, vec2,
};
use kyf_app::file_texts::{self, Tone};
use kyf_app::files::{State, Work, shown_path};
use kyf_app::shortcuts::{self, Action};
use kyf_app::tabs::{Tab, Tabs};
use std::sync::Arc;
use std::time::Duration;

/// Hauteur de la rangée.
pub const HEIGHT: f32 = 34.0;

/// Où elle se dessine.
pub fn layer_id() -> Id {
    Id::unique("Onglets")
}
/// En dessous de cette largeur, l'onglet que l'on regarde reste seul ; les autres sont dans la liste.
const ALONE: f32 = 620.0;
/// Largeur d'un onglet : au moins, au plus.
const WIDTH: (f32, f32) = (112.0, 260.0);
/// Un nom d'une lettre garde de quoi cliquer à côté de la croix.
const CLICKS: f32 = 84.0;
/// Marge à gauche du nom, puis place de la croix.
const PAD: f32 = 12.0;
const CROSS: f32 = 28.0;
/// Côté du triangle ou du cadenas, et l'écart avec ce qui suit.
const ICON: f32 = 14.0;
const GAP: f32 = 6.0;
/// Ce que garde un nom à côté du mot de l'état. En dessous, le mot s'en va : le dessin reste.
const NAME_LEAST: f32 = 64.0;
/// Place du bouton « + », puis de la liste des autres.
const PLUS: f32 = 36.0;
const OTHERS: f32 = 84.0;
/// Largeur d'un menu.
const MENU: f32 = 260.0;
/// Le trait de l'onglet que l'on regarde.
const MARK: f32 = 2.0;
/// Le nom de la liste.
const OTHERS_NAME: &str = file_texts::OTHERS;

/// Ce que la rangée demande.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// Montrer cet onglet.
    Show(Work),
    /// Le fermer.
    Close(Work),
    /// Fermer tous les autres.
    CloseOthers(Work),
    /// Un schéma vide de plus.
    New,
    /// Le mettre à ce rang.
    Place(Work, usize),
    /// Rouvrir le dernier fermé.
    Reopen,
    /// Copier le chemin de son fichier.
    CopyPath(Work),
    /// Ouvrir le dossier de son fichier.
    Reveal(Work),
    /// Le bouton de sa bulle.
    Press(file_texts::Button, Work),
}

/// Ce que la rangée retient d'une image à l'autre.
#[derive(Default)]
pub struct Strip {
    /// L'onglet que l'on glisse.
    drag: Option<Work>,
    /// Celui dont le menu est ouvert, et où.
    menu: Option<(Work, Pos2)>,
    opens: bool,
    /// L'accueil est devant : aucun onglet n'est marqué.
    pub is_home: bool,
    /// Les onglets qui se voient, et leur place.
    places: Vec<(Work, Rect)>,
}

fn id(work: Work) -> Id {
    Id::unique(("Onglet", work))
}

fn menu_id() -> Id {
    Id::unique("Menu d'un onglet")
}

/// Ceux qui se voient, par leur rang, et leur largeur. `natural` : la place que chacun voudrait. Celui que l'on regarde en est
/// toujours. Les autres rétrécissent d'abord ; ensuite les derniers s'en vont.
fn arrange(natural: &[f32], shown: usize, room: f32, alone: bool) -> Vec<(usize, f32)> {
    let least: f32 = natural.iter().map(|width| width.min(WIDTH.0)).sum();
    if natural.len() == 1 || least <= room && !alone {
        return fit((0..natural.len()).collect(), natural, room);
    }
    let room = room - OTHERS;
    let count = if alone { 1 } else { (room / WIDTH.0) as usize };
    let mut ranks: Vec<usize> = (0..natural.len()).take(count.max(1)).collect();
    if !ranks.contains(&shown)
        && let Some(last) = ranks.last_mut()
    {
        *last = shown;
    }
    fit(ranks, natural, room)
}

/// Donne à chacun sa place, ou la même à tous ceux qui en voudraient plus.
fn fit(ranks: Vec<usize>, natural: &[f32], room: f32) -> Vec<(usize, f32)> {
    let mut wanted: Vec<f32> = ranks.iter().map(|rank| natural[*rank]).collect();
    wanted.sort_by(f32::total_cmp);
    let (mut left, mut most) = (room, f32::INFINITY);
    for (rank, width) in wanted.iter().enumerate() {
        let share = left / (wanted.len() - rank) as f32;
        if *width > share {
            most = share.floor();
            break;
        }
        left -= width;
    }
    let ranks = ranks.into_iter();
    ranks.map(|rank| (rank, natural[rank].min(most))).collect()
}

/// Ce qu'un onglet montre de son état.
#[derive(Clone, Copy, PartialEq)]
enum Mark {
    /// Tout est dans le fichier : la croix.
    Nothing,
    /// Pas encore écrit, ou sans fichier : un point.
    Point,
    /// Un dessin et un mot.
    Word(Glyph, &'static str, Tone),
}

impl Mark {
    fn of(state: State) -> Self {
        match (state, file_texts::word(state)) {
            (State::ReadOnly(_), Some((word, tone))) => Self::Word(Glyph::Lock, word, tone),
            (_, Some((word, tone))) => Self::Word(Glyph::Warning, word, tone),
            (State::Saved, None) => Self::Nothing,
            (_, None) => Self::Point,
        }
    }
}

/// Un onglet, mis en page.
struct Drawn {
    work: Work,
    name: String,
    mark: Mark,
    natural: f32,
    /// Largeur de son nom entier.
    text: f32,
    word: Option<Arc<Galley>>,
}

impl Drawn {
    fn new(ui: &Ui, tab: &Tab, is_shown: bool, now: Duration) -> Self {
        let name = tab.name();
        let mark = Mark::of(tab.state(now));
        let font = if is_shown { strong(TEXT) } else { regular(TEXT) };
        let painter = ui.painter();
        let width = |text: &str, font| {
            let galley = painter.layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER);
            (galley.size().x, galley)
        };
        let (text, _) = width(&name, font);
        let (icon, word) = match mark {
            Mark::Word(_, word, _) => {
                let (word_width, word) = width(word, regular(SMALL));
                (ICON + 2.0 * GAP + word_width, Some(word))
            }
            _ => (0.0, None),
        };
        // Un pixel de plus : un nom entier ne doit pas être coupé par un arrondi.
        let natural = (PAD + icon + text + 1.0 + CROSS).ceil().clamp(CLICKS, WIDTH.1);
        Self {
            work: tab.work(),
            name,
            mark,
            natural,
            text,
            word,
        }
    }
}

impl Strip {
    /// À chaque image, avant le plan : les touches de l'onglet qui a le clavier.
    pub fn listen(&mut self, ctx: &Context, tabs: &Tabs) -> Vec<Ask> {
        if self.drag.is_some() && ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
            self.drag = None;
            ctx.stop_dragging();
        }
        let focused = ctx.memory(|memory| memory.focused());
        let own = self
            .places
            .iter()
            .position(|(work, _)| Some(id(*work)) == focused);
        let Some(rank) = own.filter(|_| !Popup::is_any_open(ctx)) else {
            return Vec::new();
        };
        let (work, place) = self.places[rank];
        let mut asks = Vec::new();
        let (mut turn, mut opens) = (0_isize, false);
        ctx.input_mut(|input| {
            input.events.retain(|event| {
                let Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = event
                else {
                    return true;
                };
                match key {
                    egui::Key::ArrowLeft if modifiers.is_none() => turn -= 1,
                    egui::Key::ArrowRight if modifiers.is_none() => turn += 1,
                    egui::Key::Delete if modifiers.is_none() => asks.push(Ask::Close(work)),
                    egui::Key::Menu => opens = true,
                    egui::Key::F10 if modifiers.shift_only() => opens = true,
                    _ => return true,
                }
                false
            });
        });
        if turn != 0 {
            let next = rank as isize + turn;
            let next = next.clamp(0, self.places.len() as isize - 1) as usize;
            ctx.memory_mut(|memory| memory.request_focus(id(self.places[next].0)));
            ctx.request_repaint();
        }
        if opens && tabs.get(work).is_some() {
            self.open_menu(work, place.left_bottom());
            ctx.request_repaint();
        }
        asks
    }

    fn open_menu(&mut self, work: Work, at: Pos2) {
        self.menu = Some((work, at));
        self.opens = true;
    }

    /// Pose la rangée. `bubble` : écrit le texte de la bulle d'un onglet.
    pub fn show(
        &mut self,
        ui: &Ui,
        palette: &Palette,
        tabs: &Tabs,
        now: Duration,
        bubble: &dyn Fn(&Tab) -> Bubble,
    ) -> Vec<Ask> {
        let mut asks = Vec::new();
        let all = ui.max_rect();
        egui::Area::new(layer_id())
            .accessible_name("Schémas ouverts")
            .role(Role::TabList)
            .fixed_pos(all.min)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                let (row, _) = ui.allocate_exact_size(vec2(all.width(), HEIGHT), Sense::CLICK);
                ui.painter().rect_filled(row, 0, palette.surface);
                let line = Rect::from_min_max(row.left_bottom() - vec2(0.0, 1.0), row.max);
                ui.painter().rect_filled(line, 0, palette.outline);
                self.row(ui, palette, tabs, now, row, bubble, &mut asks);
                bound(ui);
            });
        self.show_menu(ui, palette, tabs, &mut asks);
        asks
    }

    #[allow(clippy::too_many_arguments)]
    fn row(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        tabs: &Tabs,
        now: Duration,
        row: Rect,
        bubble: &dyn Fn(&Tab) -> Bubble,
        asks: &mut Vec<Ask>,
    ) {
        let shown = tabs.shown().and_then(|tab| tabs.rank(tab.work()));
        let ranked = tabs.all().iter().enumerate();
        let drawn: Vec<Drawn> = ranked
            .map(|(rank, tab)| Drawn::new(ui, tab, Some(rank) == shown && !self.is_home, now))
            .collect();
        let natural: Vec<f32> = drawn.iter().map(|tab| tab.natural).collect();
        let shown = shown.unwrap_or(0);
        let laid = arrange(&natural, shown, row.width() - PLUS, row.width() < ALONE);
        let focused = ui.memory(|memory| memory.focused());
        // Un seul arrêt de Tab pour toute la rangée : l'onglet qui a le clavier, ou celui que l'on regarde.
        let has_focus = |rank: usize| drawn.get(rank).is_some_and(|tab| Some(id(tab.work)) == focused);
        let stop = laid.iter().map(|(rank, _)| *rank).find(|rank| has_focus(*rank));
        let stop = stop.unwrap_or(shown);
        let mut left = row.left();
        self.places.clear();
        for (rank, width) in &laid {
            let Some((one, tab)) = drawn.get(*rank).zip(tabs.all().get(*rank)) else {
                continue;
            };
            let place = Rect::from_min_size(pos2(left, row.top()), vec2(*width, HEIGHT));
            left += width;
            self.places.push((one.work, place));
            let spoken = file_texts::spoken(tab, *rank, tabs.all().len(), now);
            let marks = (*rank == shown && !self.is_home, *rank == stop);
            let texts = (&*spoken, &*file_texts::close_tab(tab), &bubble(tab));
            self.tab(ui, palette, one, place, marks, texts, asks);
        }
        self.dragging(ui, palette, tabs, &laid, asks);

        let hidden: Vec<&Drawn> = drawn
            .iter()
            .enumerate()
            .filter(|(rank, _)| !laid.iter().any(|(laid, _)| laid == rank))
            .map(|(_, tab)| tab)
            .collect();
        let button = |ui: &mut Ui, left: f32, width: f32, button: Button<'_>| {
            let place = Rect::from_min_max(
                pos2(left + 3.0, row.top() + 3.0),
                pos2(left + width - 3.0, row.bottom() - 3.0),
            );
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(place));
            button.width(place.width()).small().show(&mut child, palette)
        };
        if !hidden.is_empty() {
            others(ui, palette, tabs, now, &hidden, asks, |ui, one| {
                button(ui, left, OTHERS, one)
            });
            left += OTHERS;
        }
        let line = shortcuts::of(Action::New);
        let (name, tip) = line.map_or(("", ""), |line| (line.name, line.tip));
        if button(ui, left, PLUS, Button::glyph(name, Glyph::Plus).tip(tip)).clicked() {
            asks.push(Ask::New);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn tab(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        one: &Drawn,
        place: Rect,
        (is_shown, is_stop): (bool, bool),
        (spoken, closes, bubble): (&str, &str, &Bubble),
        asks: &mut Vec<Ask>,
    ) {
        let work = one.work;
        let focusable = if is_stop { Sense::FOCUSABLE } else { Sense::empty() };
        let response = ui.interact(place, id(work), Sense::CLICK | Sense::DRAG | focusable);
        response.widget_info(|| WidgetInfo::selected(Role::Tab, true, is_shown, spoken));
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.clear_toggled();
            node.set_selected(is_shown);
        });
        if response.has_focus() {
            // Les flèches vont d'un onglet à l'autre : egui n'en fait pas une recherche du plus proche.
            let filter = EventFilter {
                horizontal_arrows: true,
                ..EventFilter::default()
            };
            ui.memory_mut(|memory| memory.set_focus_lock_filter(response.id, filter));
        }
        let cross_place = Rect::from_center_size(
            pos2(place.right() - CROSS / 2.0 - 1.0, place.center().y),
            vec2(22.0, 22.0),
        );
        let cross = ui.interact(cross_place, response.id.with("fermer"), Sense::CLICK | focusable);
        cross.widget_info(|| WidgetInfo::labeled(Role::Button, true, closes));

        let is_over = response.hovered() || cross.hovered();
        let painter = ui.painter().with_clip_rect(place.expand(2.0));
        let (fill, ink) = if is_shown {
            (theme::background(ui.ctx()), palette.ink)
        } else if is_over {
            (palette.active, palette.on_active)
        } else {
            (Color32::TRANSPARENT, palette.second)
        };
        painter.rect_filled(place, 0, fill);
        if is_shown {
            let mark = Rect::from_min_size(place.min, vec2(place.width(), MARK));
            painter.rect_filled(mark, 0, palette.ink);
        }
        for x in [place.left(), place.right() - 1.0] {
            // Un filet autour de celui que l'on regarde, et entre deux autres.
            if is_shown || x > place.left() {
                let edge = Rect::from_min_size(pos2(x, place.top()), vec2(1.0, HEIGHT - 1.0));
                let tint = if is_shown { palette.outline } else { palette.rule };
                painter.rect_filled(edge, 0, tint);
            }
        }

        let mut left = place.left() + PAD;
        let mut right = place.right() - CROSS;
        if let Mark::Word(glyph, _, tone) = one.mark {
            let tint = if is_over && !is_shown {
                ink
            } else {
                color(palette, tone)
            };
            glyph.paint_in(&painter, pos2(left + ICON / 2.0, place.center().y), ICON, tint);
            left += ICON + GAP;
            if let Some(word) = &one.word
                && right - word.size().x - GAP - left >= NAME_LEAST.min(one.text)
            {
                right -= word.size().x;
                let at = pos2(right, place.center().y - word.size().y / 2.0);
                painter.galley(at, Arc::clone(word), tint);
                right -= GAP;
            }
        }
        let font = if is_shown { strong(TEXT) } else { regular(TEXT) };
        let mut job = LayoutJob::simple_singleline(one.name.clone(), font, ink);
        job.wrap = egui::text::TextWrapping::truncate_at_width((right - left).max(0.0));
        let name = painter.layout_job(job);
        painter.galley(pos2(left, place.center().y - name.size().y / 2.0), name, ink);

        let is_cross = one.mark != Mark::Point || is_over || cross.has_focus();
        if cross.hovered() {
            let lit = if is_shown { palette.active } else { palette.surface };
            painter.rect_filled(cross_place, RADIUS_TOUCH, lit);
        }
        let tint = match (cross.hovered(), is_shown) {
            (true, true) => palette.on_active,
            (true, false) => palette.ink,
            (false, _) => ink,
        };
        if is_cross {
            Glyph::Close.paint_in(&painter, cross_place.center(), ICON, tint);
        } else {
            painter.circle_filled(cross_place.center(), 4.0, tint);
        }
        // Le cadre du clavier reste dans la rangée : au bord de la fenêtre, il serait coupé.
        focus_ring(ui, &response, place.shrink(3.0), palette);
        focus_ring(ui, &cross, cross_place, palette);

        if response.clicked() || response.drag_started_by(egui::PointerButton::Primary) {
            asks.push(Ask::Show(work));
        }
        if response.drag_started_by(egui::PointerButton::Primary) {
            self.drag = Some(work);
        }
        if cross.clicked() || response.middle_clicked() {
            asks.push(Ask::Close(work));
        }
        if response.secondary_clicked() {
            let at = response.interact_pointer_pos().unwrap_or(place.left_bottom());
            self.open_menu(work, at);
        }
        if self.drag.is_none() && self.menu.is_none() {
            if let Some(button) = hint(ui, palette, &response, bubble) {
                asks.push(Ask::Press(button, work));
            }
            let tip = shortcuts::of(Action::CloseTab).map_or("", |line| line.tip);
            cross.on_hover_text(tip);
        }
    }

    /// Le trait qui montre où tombera l'onglet que l'on glisse, puis sa place quand le bouton se relâche.
    fn dragging(
        &mut self,
        ui: &Ui,
        palette: &Palette,
        tabs: &Tabs,
        laid: &[(usize, f32)],
        asks: &mut Vec<Ask>,
    ) {
        let Some(work) = self.drag else {
            return;
        };
        let (at, is_down) = ui.input(|input| (input.pointer.latest_pos(), input.pointer.primary_down()));
        if !is_down {
            self.drag = None;
        }
        let Some((at, from)) = at.zip(tabs.rank(work)) else {
            return;
        };
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        let next = self.places.iter().position(|(_, place)| at.x < place.center().x);
        let x = match next.and_then(|next| self.places.get(next)) {
            Some((_, place)) => place.left(),
            None => self.places.last().map_or(0.0, |(_, place)| place.right()),
        };
        let mark = Rect::from_center_size(
            pos2(x.max(1.5), ui.max_rect().top() + HEIGHT / 2.0),
            vec2(3.0, HEIGHT - 6.0),
        );
        // Avant celui-là, dans l'ordre de tous. L'onglet part d'abord : ceux d'après reculent d'un rang.
        let before = match next {
            Some(next) => laid.get(next).map(|(rank, _)| *rank),
            None => laid.last().map(|(rank, _)| rank + 1),
        };
        let Some(before) = before else { return };
        let to = if before > from { before - 1 } else { before };
        if to == from {
            return;
        }
        ui.painter().rect_filled(mark, 0, palette.focus);
        if !is_down {
            asks.push(Ask::Place(work, to));
        }
    }

    /// Le menu d'un onglet, s'il est ouvert.
    fn show_menu(&mut self, ui: &Ui, palette: &Palette, tabs: &Tabs, asks: &mut Vec<Ask>) {
        let Some((work, at)) = self.menu else {
            return;
        };
        let opens = std::mem::take(&mut self.opens);
        let Some(tab) = tabs.get(work) else {
            self.menu = None;
            Popup::close_id(ui.ctx(), menu_id());
            return;
        };
        let has_file = tab.keeping().path().is_some();
        let popup = Popup::new(menu_id(), ui.ctx().clone(), at, ui.layer_id())
            .kind(PopupKind::Menu)
            .open_memory(opens.then_some(SetOpenCommand::Bool(true)))
            .accessible_name(file_texts::TAB_MENU)
            .gap(0.0)
            .frame(menu_frame(palette));
        let shown = popup.show(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            menu_title(ui, palette, &tab.name(), MENU);
            let mut line = |ui: &mut Ui, name: &str, keys: &str, enabled: bool, ask: Ask| {
                let mut line = Line::new(Role::MenuItem, name, MENU).enabled(enabled);
                if !keys.is_empty() {
                    line = line.key(keys);
                }
                if line.show(ui, palette).clicked() && enabled {
                    asks.push(ask);
                }
            };
            line(ui, "Fermer", &key(Action::CloseTab), true, Ask::Close(work));
            let has_others = tabs.all().len() > 1;
            line(
                ui,
                file_texts::CLOSE_OTHERS,
                "",
                has_others,
                Ask::CloseOthers(work),
            );
            let name = shortcuts::of(Action::ReopenTab).map_or("", |line| line.name);
            let keys = key(Action::ReopenTab);
            line(ui, name, &keys, tabs.can_reopen(), Ask::Reopen);
            menu_rule(ui, palette, MENU);
            line(ui, file_texts::COPY_PATH, "", has_file, Ask::CopyPath(work));
            line(ui, file_texts::REVEAL, "", has_file, Ask::Reveal(work));
        });
        if shown.is_none() {
            self.menu = None;
        }
    }
}

/// La liste de ceux qui n'ont pas de place : ceux qui ont un ennui d'abord.
fn others(
    ui: &mut Ui,
    palette: &Palette,
    tabs: &Tabs,
    now: Duration,
    hidden: &[&Drawn],
    asks: &mut Vec<Ask>,
    pose: impl FnOnce(&mut Ui, Button<'_>) -> Response,
) {
    let tone = |tab: &Drawn| match tab.mark {
        Mark::Word(Glyph::Warning, _, tone) => Some(tone),
        _ => None,
    };
    let is_alert = hidden.iter().any(|tab| tone(tab).is_some());
    let count = hidden.len();
    let text = format!("+{count}");
    let name = file_texts::others(count, is_alert);
    let mut button = Button::text(&name, Look::Bare)
        .shows(&text)
        .tight(true)
        .opens_list();
    if is_alert {
        button = button.with(Glyph::Warning);
    }
    let response = pose(ui, button.tip(OTHERS_NAME));
    drop_down(&response, palette, OTHERS_NAME, |ui| {
        menu_title(ui, palette, OTHERS_NAME, MENU);
        let mut sorted = hidden.to_vec();
        sorted.sort_by_key(|tab| match tone(tab) {
            Some(Tone::Alert) => 0,
            Some(_) => 1,
            None => 2,
        });
        let room = (ui.ctx().content_rect().height() - HEIGHT - 60.0).max(90.0);
        scroll_style(ui, palette, 6.0);
        ScrollArea::vertical().max_height(room).show(ui, |ui| {
            for one in sorted {
                let state = tabs.get(one.work).map(|tab| tab.state(now));
                let state = state.map_or("", file_texts::state);
                let line = Line::new(Role::MenuItem, &one.name, MENU).note(state);
                if line.show(ui, palette).clicked() {
                    asks.push(Ask::Show(one.work));
                }
            }
        });
    });
}

/// La bulle : au survol, et quand le clavier s'arrête sur l'onglet. Rend le bouton que l'on y presse.
fn hint(ui: &Ui, palette: &Palette, response: &Response, bubble: &Bubble) -> Option<file_texts::Button> {
    let mut pressed = None;
    let content = |ui: &mut Ui| {
        ui.set_max_width(360.0);
        ui.label(RichText::new(&bubble.title).font(strong(TEXT)));
        for line in &bubble.lines {
            ui.label(RichText::new(line).font(regular(SMALL)).color(palette.second));
        }
        for button in &bubble.buttons {
            ui.add_space(4.0);
            let shown = Button::text(button.text(), Look::Primary).small();
            if shown.show(ui, palette).clicked() {
                pressed = Some(*button);
            }
        }
    };
    let via = ui.memory(|memory| memory.focused_via());
    let by_key = matches!(via, Some(FocusDirection::Next | FocusDirection::Previous));
    if response.has_focus() && by_key && !Popup::is_any_open(ui.ctx()) {
        response.show_tooltip_ui(content);
    } else {
        response.clone().on_hover_ui(content);
    }
    pressed
}

/// La bulle d'un onglet.
pub struct Bubble {
    title: String,
    lines: Vec<String>,
    buttons: Vec<file_texts::Button>,
}

impl Bubble {
    /// Le nom de son fichier, son dossier, et où il en est ; sans fichier, de quoi lui en donner un.
    pub fn new(tab: &Tab, line: String) -> Self {
        let Some(path) = tab.keeping().path() else {
            let banner = file_texts::no_file(tab);
            return Self {
                title: banner.title,
                lines: vec![banner.text],
                buttons: banner.buttons,
            };
        };
        let path = shown_path(path);
        let name = path.file_name().unwrap_or_default();
        let folder = path.parent().map(|folder| folder.display().to_string());
        Self {
            title: name.to_string_lossy().into_owned(),
            lines: folder.into_iter().chain([line]).collect(),
            buttons: Vec::new(),
        }
    }
}

/// Le repère de « déposez ici », pendant qu'un fichier est tenu au-dessus de la fenêtre.
pub fn drop_here(ui: &Ui, palette: &Palette) {
    let layer = egui::LayerId::new(egui::Order::Tooltip, Id::unique("Déposer"));
    let painter = ui.ctx().layer_painter(layer);
    let all = ui.max_rect();
    painter.rect_stroke(
        all.shrink(4.0),
        RADIUS_TOUCH,
        egui::Stroke::new(2.0, palette.focus),
        egui::StrokeKind::Inside,
    );
    let galley = painter.layout_no_wrap(file_texts::DROP.to_owned(), strong(TEXT), palette.ink);
    let place = Align2::CENTER_CENTER.anchor_size(all.center(), galley.size());
    painter.rect(
        place.expand2(vec2(14.0, 10.0)),
        RADIUS_TOUCH,
        palette.surface,
        egui::Stroke::new(1.0, palette.border),
        egui::StrokeKind::Inside,
    );
    painter.galley(place.min, galley, palette.ink);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// À toute largeur et pour tout nombre d'onglets : celui que l'on regarde se voit, rien ne dépasse, l'ordre est gardé.
    #[test]
    fn l_onglet_regarde_se_voit_toujours() {
        for count in [1, 2, 9, 30] {
            for width in [80.0, 150.0, WIDTH.1] {
                let natural = vec![width; count];
                for room in [470.0, 620.0, 980.0, 1440.0, 3440.0].map(|room| room - PLUS) {
                    for shown in 0..count {
                        let laid = arrange(&natural, shown, room, room + PLUS < ALONE);
                        assert!(laid.iter().any(|(rank, _)| *rank == shown));
                        assert!(laid.windows(2).all(|pair| pair[0].0 < pair[1].0));
                        let mut used: f32 = laid.iter().map(|(_, width)| width).sum();
                        if laid.len() < count {
                            used += OTHERS;
                        }
                        assert!(used <= room, "{count} de {width} dans {room} : {used}");
                        assert!(laid.iter().all(|(_, own)| *own >= width.min(WIDTH.0)));
                    }
                }
            }
        }
        assert_eq!(arrange(&[100.0, 260.0, 260.0], 0, 500.0, false)[1].1, 200.0);
    }
}
