//! Les pages d'un schéma (planche 2K) : leur bouton, leur liste, et les actions de chacune. Aller à une page, la jouer ou la dire est à
//! l'application : voir [`crate::app`].

use crate::bar::{EDGE, key, menu_frame};
use crate::sheet::said;
use crate::theme::{Palette, RADIUS_TOUCH, SMALL, TEXT, regular, strong};
use crate::widgets::{
    Button, Field, Glyph, Line, Look, MOST_SEARCHED, clip_node, enter_field, enter_field_in, focus_ring,
    menu_rule, menu_title, scroll_edge, scroll_style, written,
};
use eframe::egui::{
    self, Align, Align2, Context, Event, EventFilter, Id, Key, Modifiers, PointerButton, Popup,
    PopupCloseBehavior, PopupKind, Rect, RectAlign, Response, ScrollArea, Sense, SetOpenCommand, Stroke,
    StrokeKind, Ui, WidgetInfo, accesskit::Role, pos2, vec2,
};
use kyf_app::details::READ_ONLY;
use kyf_app::model::{Document, MAX_PAGE_NAME, MAX_PAGES, fold};
use kyf_app::page_texts as texts;
use kyf_app::plan::Version;
use kyf_app::session::Session;
use kyf_app::shortcuts::{Action, Arrow, Chord, Key as Cap, Mods};
use kyf_app::{PageCommand, page_name};

/// Le nom sur le bouton, au plus et au moins.
pub const NAME: (f32, f32) = (160.0, 80.0);
/// Largeur de la liste, tour compris ; puis avec son champ.
const WIDTH: (f32, f32) = (300.0, 340.0);
/// Le tour de la liste et sa marge, des deux côtés.
const AROUND: f32 = 10.0;
/// À partir de tant de pages, la liste se cherche et défile.
const MANY: usize = 11;
/// Les lignes qui se voient alors, au plus.
const ROWS: f32 = 10.0;
const ROW: f32 = 32.0;
/// Hauteur d'un champ.
const FIELD: f32 = 28.0;
/// Entre la liste et l'îlot.
const GAP: f32 = 3.0;
/// La coche d'une ligne, puis son nom, à partir de la gauche.
const CHECK: f32 = 18.0;
const TITLE: f32 = 32.0;
/// Côté de « ··· », et sa marge.
const MORE: (f32, f32) = (26.0, 3.0);
/// La barre de défilement, avec ce qui la sépare des lignes.
const BAR: f32 = 12.0;
/// Largeur du menu d'une page.
const ACTIONS: f32 = 230.0;
/// Près d'un bout de la liste, tirer une ligne la fait défiler.
const PUSH: f32 = 20.0;

/// Échap et les flèches sont à la liste : egui n'y cherche pas le bouton le plus proche.
const KEYS: EventFilter = EventFilter {
    tab: false,
    horizontal_arrows: true,
    vertical_arrows: true,
    escape: true,
};

/// Ce que la liste demande.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Regarder cette page. La liste est déjà fermée.
    Go(usize),
    /// Changer les pages.
    Play(PageCommand),
}

/// Ce que dit le bouton des pages.
pub struct Tag {
    name: String,
    rank: String,
    spoken: String,
    tip: String,
    most: f32,
}

impl Tag {
    /// Pour la page que l'on regarde. `most` : la largeur de son nom.
    pub fn new(ui: &Ui, session: &Session, most: f32) -> Self {
        let (document, page) = (session.document(), session.page());
        let name = page_name(document, page);
        let mut tip = format!(
            "{} ({}, {})",
            texts::NAME,
            key(Action::PreviousPage),
            key(Action::NextPage)
        );
        if wide(ui, &name) > most {
            tip = format!("{name}\n{tip}");
        }
        Self {
            rank: format!("{}/{}", page + 1, document.page_count()),
            spoken: texts::spoken_button(document, page),
            name,
            tip,
            most,
        }
    }

    /// Le bouton.
    pub fn button(&self) -> Button<'_> {
        let button = Button::text(&self.spoken, Look::Bare).shows(&self.name);
        button
            .most(self.most)
            .note(&self.rank)
            .opens_list()
            .tip(&self.tip)
    }
}

/// La largeur que voudrait le nom de la page que l'on regarde.
pub fn natural(ui: &Ui, session: &Session) -> f32 {
    wide(ui, &page_name(session.document(), session.page())).min(NAME.0)
}

fn wide(ui: &Ui, name: &str) -> f32 {
    let color = egui::Color32::PLACEHOLDER;
    let galley = ui.painter().layout_no_wrap(name.to_owned(), regular(TEXT), color);
    galley.size().x.ceil()
}

fn id() -> Id {
    Id::unique(texts::NAME)
}

fn search_id() -> Id {
    id().with("chercher")
}

fn name_id() -> Id {
    id().with("nom")
}

fn row_id(page: usize) -> Id {
    id().with(("page", page))
}

/// Un nom qui s'écrit.
struct Naming {
    page: usize,
    text: String,
    /// Son champ s'ouvre à cette image.
    comes: bool,
}

/// La ligne que l'on tire.
struct Drag {
    page: usize,
    /// Où elle est tenue, sous son bord haut.
    grab: f32,
}

/// La liste, d'une image à l'autre.
#[derive(Default)]
pub struct Pages {
    is_open: bool,
    opens: bool,
    /// Elle vient de se fermer au clavier : il revient au bouton.
    leaves: bool,
    /// La ligne dont parle le clavier.
    at: usize,
    /// Le cadre du clavier se voit.
    rings: bool,
    /// La ligne du clavier se voyait à la dernière image : la molette la cache.
    sees: bool,
    /// Cette ligne prend le clavier dès qu'elle est là : à l'ouverture, elle n'existe pas encore.
    takes: bool,
    /// Amène cette ligne à l'écran : au milieu, ou juste assez.
    reveals: Option<Option<Align>>,
    query: String,
    naming: Option<Naming>,
    /// Le menu de cette page est ouvert.
    menu: Option<usize>,
    drag: Option<Drag>,
    /// Combien d'équipements montre chaque page, pour cet état du document.
    counts: Option<(Version, Vec<usize>)>,
    /// « Nouvelle page », à la dernière image.
    new: Option<Id>,
    /// Change quand les lignes ne sont plus les mêmes : elles ne glissent pas de l'une à l'autre.
    turn: u64,
}

impl Pages {
    /// Vrai si la liste est ouverte.
    pub fn is_open(&self) -> bool {
        self.is_open
    }

    /// Vrai une fois, quand elle vient de se fermer au clavier.
    pub fn leaves(&mut self) -> bool {
        std::mem::take(&mut self.leaves)
    }

    /// L'ouvre sur cette page. `by_key` : le cadre du clavier se voit.
    pub fn open(&mut self, ctx: &Context, page: usize, by_key: bool) {
        *self = Self {
            is_open: true,
            opens: true,
            rings: by_key,
            turn: self.turn + 1,
            ..Self::default()
        };
        self.go_line(ctx, page);
        self.reveals = Some(Some(Align::Center));
    }

    /// La ferme. Le nom qui s'écrit doit déjà être pris : voir [`Pages::leave_name`].
    pub fn close(&mut self, ctx: &Context, by_key: bool) {
        if self.is_open {
            Popup::close_id(ctx, id());
            *self = Self {
                leaves: by_key,
                turn: self.turn,
                ..Self::default()
            };
            ctx.request_repaint();
        }
    }

    /// Donne le clavier à cette ligne.
    pub fn go_line(&mut self, ctx: &Context, page: usize) {
        (self.at, self.sees, self.takes) = (page, false, true);
        self.reveals = Some(None);
        ctx.memory_mut(|memory| memory.request_focus(row_id(page)));
        ctx.request_repaint();
    }

    /// Le donne à celle qui suit une page retirée, ou à la dernière : la recherche en cache peut-être. Sans aucune, il va au champ.
    pub fn go_after(&mut self, ctx: &Context, document: &Document, page: usize) {
        let found = self.found(document);
        let next = found.iter().find(|own| **own >= page).or(found.last());
        if let Some(next) = next {
            self.go_line(ctx, *next);
        } else {
            enter_field_in(ctx, search_id(), &self.query, false);
        }
    }

    /// Ouvre le champ du nom de cette page, tout choisi.
    pub fn name(&mut self, ctx: &Context, session: &Session, page: usize) {
        // Cachée par ce qui est cherché, sa ligne ne se verrait pas.
        self.query.clear();
        self.menu = None;
        self.at = page;
        self.reveals = Some(None);
        self.naming = Some(Naming {
            page,
            text: page_name(session.document(), page),
            comes: true,
        });
        ctx.request_repaint();
    }

    /// Prend le nom qui s'écrit, et ferme son champ.
    pub fn leave_name(&mut self) -> Option<PageCommand> {
        let naming = self.naming.take()?;
        Some(PageCommand::Rename {
            page: naming.page,
            name: naming.text,
        })
    }

    /// Les pages que montre la liste, par leur rang.
    fn found(&self, document: &Document) -> Vec<usize> {
        let wanted = fold(&self.query);
        let is_wanted = |page: &usize| {
            let name = fold(&page_name(document, *page));
            wanted.split_whitespace().all(|word| name.contains(word))
        };
        (0..document.page_count()).filter(is_wanted).collect()
    }

    /// Les touches de la liste, avant que le plan ne les voie.
    pub fn listen(&mut self, ctx: &Context, session: &Session) -> Vec<Ask> {
        let mut asks = Vec::new();
        if !self.is_open {
            return asks;
        }
        let document = session.document();
        let (count, changes) = (document.page_count(), session.changes());
        self.at = self.at.min(count - 1);
        let focused = ctx.memory(|memory| memory.focused());
        let [in_name, in_search] = [name_id(), search_id()].map(|own| focused == Some(own));
        let in_new = focused.is_some() && focused == self.new;
        let on_row = in_search || focused.is_none() || focused == Some(row_id(self.at));
        let in_menu = self.menu.is_some();
        let (mut pressed, mut typed) = (Vec::new(), String::new());
        ctx.input_mut(|input| {
            input.events.retain(|event| match event {
                Event::Text(text) if count >= MANY && !(in_name || in_search || in_menu) => {
                    typed.push_str(text);
                    false
                }
                Event::Key {
                    key: key @ Key::Escape,
                    pressed: true,
                    ..
                } => {
                    pressed.push((*key, Modifiers::NONE));
                    false
                }
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } if !in_menu && is_ours(*key, *modifiers, (in_name, in_search, on_row)) => {
                    pressed.push((*key, *modifiers));
                    false
                }
                _ => true,
            });
        });
        if !typed.trim().is_empty() {
            self.query.push_str(typed.trim_start());
            self.turn += 1;
            enter_field_in(ctx, search_id(), &self.query, false);
        }
        for (key, held) in pressed {
            self.rings = true;
            ctx.request_repaint();
            let found = self.found(document);
            // Ce qui change une page ne parle que de la ligne qui a le clavier, jamais d'une page que la recherche cache.
            let own = Some(row_id(self.at));
            let has_row = found.contains(&self.at) && ctx.memory(|memory| memory.focused()) == own;
            let changes = changes && has_row;
            match key {
                Key::Escape => self.escape(ctx),
                Key::Enter if self.naming.is_some() => {
                    asks.extend(self.leave_name().map(Ask::Play));
                    self.go_line(ctx, self.at);
                }
                Key::Enter | Key::Space => {
                    // Ce qui est cherché n'a pas encore de ligne choisie : la première répond.
                    let page = found.iter().copied().find(|page| *page == self.at);
                    if let Some(page) = page.or_else(|| found.first().copied()) {
                        self.close(ctx, true);
                        asks.push(Ask::Go(page));
                        return asks;
                    }
                }
                Key::ArrowUp | Key::ArrowDown if held.alt => {
                    let to = if key == Key::ArrowUp {
                        self.at.checked_sub(1)
                    } else {
                        Some(self.at + 1).filter(|to| *to < count)
                    };
                    if let Some(to) = to.filter(|_| changes) {
                        asks.push(Ask::Play(PageCommand::Move { page: self.at, to }));
                    }
                }
                Key::ArrowUp | Key::ArrowDown | Key::Home | Key::End | Key::PageUp | Key::PageDown => {
                    self.walk(
                        ctx,
                        key,
                        &found,
                        (in_search, in_new),
                        session.changes() && count < MAX_PAGES,
                    );
                }
                Key::F2 if changes => self.name(ctx, session, self.at),
                Key::Delete if changes && !self.sees => self.reveals = Some(None),
                Key::Delete if changes && count > 1 => {
                    asks.push(Ask::Play(PageCommand::Remove { page: self.at }));
                }
                Key::Menu | Key::F10 if changes => {
                    self.menu = Some(self.at);
                    self.reveals = Some(None);
                }
                _ => {}
            }
        }
        asks
    }

    /// Un appui, un effet : la ligne que l'on tire, le nom, le menu, puis la liste.
    fn escape(&mut self, ctx: &Context) {
        if self.drag.take().is_some() {
            ctx.stop_dragging();
            self.go_line(ctx, self.at);
        } else if self.naming.take().is_some() || self.menu.take().is_some() {
            self.go_line(ctx, self.at);
        } else {
            self.close(ctx, true);
        }
    }

    /// Va d'une ligne à l'autre ; au-dessus, au champ ; en dessous, à « Nouvelle page ».
    fn walk(
        &mut self,
        ctx: &Context,
        key: Key,
        found: &[usize],
        (in_search, in_new): (bool, bool),
        adds: bool,
    ) {
        let own = found.iter().position(|page| *page == self.at);
        let last = found.len().saturating_sub(1);
        let to = match (key, own) {
            (Key::Home, _) => 0,
            (Key::End, _) => last,
            (Key::ArrowUp, _) if in_new => last,
            (Key::ArrowDown, _) if in_search => 0,
            (Key::ArrowUp, Some(0) | None) => {
                if self.turn_to_search(ctx, found) {
                    return;
                }
                0
            }
            (Key::ArrowDown, Some(own)) if own == last && adds => {
                if let Some(new) = self.new {
                    ctx.memory_mut(|memory| memory.request_focus(new));
                }
                return;
            }
            (_, None) => 0,
            (Key::ArrowUp, Some(own)) => own - 1,
            (Key::ArrowDown, Some(own)) => own + 1,
            (Key::PageUp, Some(own)) => own.saturating_sub(ROWS as usize - 1),
            (_, Some(own)) => own + ROWS as usize - 1,
        };
        if let Some(page) = found.get(to.min(last)) {
            self.go_line(ctx, *page);
        }
    }

    fn turn_to_search(&mut self, ctx: &Context, found: &[usize]) -> bool {
        let has_field = !self.query.is_empty() || found.len() >= MANY;
        if has_field {
            enter_field_in(ctx, search_id(), &self.query, false);
        }
        has_field
    }

    /// Pose la liste sous l'îlot, si elle est ouverte. `top` : le bas de l'îlot.
    pub fn show(&mut self, ui: &Ui, palette: &Palette, session: &Session, top: f32) -> Vec<Ask> {
        let mut asks = Vec::new();
        if !self.is_open {
            return asks;
        }
        let opens = std::mem::take(&mut self.opens);
        self.count(session);
        let all = ui.max_rect();
        let at = pos2(all.left() + EDGE, all.top() + top + GAP);
        let popup = Popup::new(id(), ui.ctx().clone(), at, ui.layer_id())
            .kind(PopupKind::Popup)
            .open_memory(opens.then_some(SetOpenCommand::Bool(true)))
            .close_behavior(PopupCloseBehavior::IgnoreClicks)
            .accessible_name(texts::NAME)
            .gap(0.0)
            .frame(menu_frame(palette));
        let Some(shown) = popup.show(|ui| self.content(ui, palette, session, &mut asks)) else {
            // Un autre menu a pris sa place.
            asks.extend(self.leave_name().map(Ask::Play));
            self.close(ui.ctx(), false);
            return asks;
        };
        let more = shown.inner;
        let is_out = shown.response.clicked_elsewhere() && !opens;
        let had_menu = self.menu.is_some();
        let mut is_in_menu = false;
        if let Some((page, anchor)) = self.menu.zip(more) {
            is_in_menu = self.actions(palette, session, page, &anchor, &mut asks);
        }
        if let Some(Ask::Go(_)) = asks.last() {
            self.close(ui.ctx(), false);
        } else if is_out && !(had_menu && is_in_menu) {
            asks.extend(self.leave_name().map(Ask::Play));
            self.close(ui.ctx(), false);
        }
        asks
    }

    /// Compte les équipements de chaque page.
    fn count(&mut self, session: &Session) {
        let version = session.version();
        if self.counts.as_ref().is_some_and(|(own, _)| *own == version) {
            return;
        }
        let document = session.document();
        let mut counts = vec![0; document.page_count()];
        for device in document.devices() {
            for page in document.pages_of(device) {
                if let Some(count) = counts.get_mut(page) {
                    *count += 1;
                }
            }
        }
        self.counts = Some((version, counts));
    }

    /// Ce que contient la liste. Rend « ··· » de la page dont le menu est ouvert.
    fn content(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        session: &Session,
        asks: &mut Vec<Ask>,
    ) -> Option<Response> {
        ui.spacing_mut().item_spacing.y = 0.0;
        let document = session.document();
        let count = document.page_count();
        let width = if count >= MANY { WIDTH.1 } else { WIDTH.0 } - AROUND;
        if count >= MANY {
            self.field(ui, palette, width);
        }
        let found = self.found(document);
        let mut more = None;
        if found.is_empty() {
            let (rect, label) = ui.allocate_exact_size(vec2(width, ROW), Sense::hover());
            label.widget_info(|| WidgetInfo::labeled(Role::Label, true, texts::NOT_FOUND));
            let at = pos2(rect.left() + CHECK - 8.0, rect.top());
            written(
                ui,
                texts::NOT_FOUND,
                regular(TEXT),
                palette.second,
                at,
                rect.size(),
            );
        } else {
            let below = ui.ctx().content_rect().bottom() - ui.cursor().top() - ROW - 7.0 - EDGE - AROUND;
            let most = if count >= MANY { ROWS * ROW } else { f32::INFINITY };
            // Aucune ligne n'est coupée à l'ouverture.
            let most = ((most.min(below) / ROW).floor() * ROW).max(3.0 * ROW);
            let tall = found.len() as f32 * ROW;
            let own = if tall > most { width - BAR } else { width };
            scroll_style(ui, palette, 6.0);
            let shown = ScrollArea::vertical()
                .id_salt(("Pages", count >= MANY))
                .max_height(most)
                .min_scrolled_height(most)
                .show(ui, |ui| self.rows(ui, palette, session, &found, own, asks));
            scroll_edge(ui, palette, &shown);
            more = shown.inner;
        }
        menu_rule(ui, palette, width);
        if !session.changes() {
            said(ui, palette, READ_ONLY, width, Some(Glyph::Lock));
            return None;
        }
        let is_full = count >= MAX_PAGES;
        let line = Line::new(Role::MenuItem, texts::NEW, width)
            .with(Glyph::Plus)
            .stays();
        let line = if is_full {
            line.note(texts::FULL).enabled(false)
        } else {
            line
        };
        let new = line.show(ui, palette);
        self.new = Some(new.id);
        if new.has_focus() {
            ui.memory_mut(|memory| memory.set_focus_lock_filter(new.id, KEYS));
        }
        if new.clicked() && !is_full {
            asks.extend(self.leave_name().map(Ask::Play));
            self.query.clear();
            asks.push(Ask::Play(PageCommand::Add {
                after: session.page(),
            }));
        }
        more
    }

    /// Le champ qui cherche.
    fn field(&mut self, ui: &mut Ui, palette: &Palette, width: f32) {
        let (rect, _) = ui.allocate_exact_size(vec2(width, FIELD + 4.0), Sense::hover());
        let place = Rect::from_min_size(rect.min, vec2(width, FIELD));
        let before = self.query.clone();
        Field::new(search_id(), texts::SEARCH)
            .hint(texts::SEARCH)
            .room(30.0, 8.0)
            .most(MOST_SEARCHED)
            .show(ui, palette, place, &mut self.query);
        let at = pos2(place.left() + CHECK - 2.0, place.center().y);
        Glyph::Search.paint_in(ui.painter(), at, 14.0, palette.second);
        if self.query != before {
            self.turn += 1;
            self.reveals = Some(None);
        }
    }

    /// Les lignes. Celle que l'on tire suit le pointeur, les autres lui font place.
    fn rows(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        session: &Session,
        found: &[usize],
        width: f32,
        asks: &mut Vec<Ask>,
    ) -> Option<Response> {
        let tall = found.len() as f32 * ROW;
        let (all, _) = ui.allocate_exact_size(vec2(width, tall), Sense::hover());
        let document = session.document();
        let (at, is_down) = ui.input(|input| (input.pointer.latest_pos(), input.pointer.primary_down()));
        // Sa place, puis son rang, pour la ligne que l'on tire.
        let held = self.drag.as_ref().zip(at).map(|(drag, at)| {
            let top = (at.y - drag.grab - all.top()).clamp(0.0, tall - ROW);
            (drag.page, top, (top / ROW).round() as usize)
        });
        if let Some((_, top, _)) = held {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            let shown = ui.clip_rect();
            let y = at.map_or(all.top() + top, |at| at.y);
            let push = (shown.top() + PUSH - y).max(0.0) - (y - shown.bottom() + PUSH).max(0.0);
            if push != 0.0 {
                ui.scroll_with_delta(vec2(0.0, push.clamp(-PUSH, PUSH) * 0.5));
                ui.ctx().request_repaint();
            }
        }
        let lasts = ui.style().animation_time;
        let (mut more, mut last) = (None, None);
        for (slot, page) in found.iter().enumerate() {
            let slot = match held {
                Some((own, _, to)) if own < *page && *page <= to => slot - 1,
                Some((own, _, to)) if to <= *page && *page < own => slot + 1,
                _ => slot,
            };
            let own = document.pages().get(*page).map(|page| page.id.clone());
            let own = id().with(("place", self.turn, own));
            let mut top = ui.ctx().animate_value_with_time(own, slot as f32 * ROW, lasts);
            if let Some((_, held, _)) = held.filter(|(own, ..)| own == page) {
                top = held;
            }
            let rect = Rect::from_min_size(all.min + vec2(0.0, top), vec2(width, ROW));
            if held.is_some_and(|(own, ..)| own == *page) {
                // Par-dessus les autres.
                last = Some((*page, rect));
                continue;
            }
            more = self
                .row(ui, palette, session, (*page, rect), false, asks)
                .or(more);
        }
        if let Some(own) = last {
            self.row(ui, palette, session, own, true, asks);
        }
        if let Some((page, _, to)) = held.filter(|_| !is_down) {
            self.drag = None;
            if to != page {
                asks.push(Ask::Play(PageCommand::Move { page, to }));
            }
        } else if !is_down {
            self.drag = None;
        }
        if let Some(align) = self.reveals.take_if(|_| !ui.is_sizing_pass())
            && let Some(slot) = found.iter().position(|page| *page == self.at)
        {
            // Au milieu : tant de lignes entières au-dessus.
            let above = ((ui.clip_rect().height() / ROW).round() / 2.0).floor();
            let slot = match align {
                Some(_) => (slot as f32 - above).max(0.0),
                None => slot as f32,
            };
            let place = Rect::from_min_size(all.min + vec2(0.0, slot * ROW), vec2(width, ROW));
            let align = align.map(|_| Align::TOP);
            ui.scroll_to_rect_animation(place, align, egui::style::ScrollAnimation::none());
        }
        more
    }

    /// Une ligne. Rend « ··· » si son menu est ouvert.
    fn row(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        session: &Session,
        (page, rect): (usize, Rect),
        is_held: bool,
        asks: &mut Vec<Ask>,
    ) -> Option<Response> {
        let document = session.document();
        let (count, changes) = (document.page_count(), session.changes());
        let name = page_name(document, page);
        let is_here = page == session.page();
        let is_named = self.naming.as_ref().is_some_and(|naming| naming.page == page);
        // Un seul arrêt de Tab pour toutes les lignes.
        let focusable = if page == self.at {
            Sense::FOCUSABLE
        } else {
            Sense::empty()
        };
        let drags = changes && count > 1 && self.query.is_empty() && !is_named;
        let pulls = if drags { Sense::DRAG } else { Sense::empty() };
        let response = ui.interact(rect, row_id(page), Sense::CLICK | pulls | focusable);
        if page == self.at && !ui.is_sizing_pass() {
            self.sees = ui.clip_rect().contains(rect.center());
            let focused = ui.memory(|memory| memory.focused());
            if std::mem::take(&mut self.takes) && focused.is_none() {
                response.request_focus();
            }
        }
        let devices = self.counts.as_ref().and_then(|(_, counts)| counts.get(page));
        let devices = devices.copied().unwrap_or_default();
        let spoken = texts::spoken_line(&name, devices);
        response.widget_info(|| WidgetInfo::selected(Role::ListBoxOption, true, is_here, &spoken));
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.clear_toggled();
            node.set_selected(is_here);
            node.set_position_in_set(page + 1);
            node.set_size_of_set(count);
        });
        clip_node(ui, &response);
        if response.has_focus() {
            ui.memory_mut(|memory| memory.set_focus_lock_filter(response.id, KEYS));
        }
        let place = pos2(rect.right() - MORE.1 - MORE.0 / 2.0, rect.center().y);
        let place = Rect::from_center_size(place, vec2(MORE.0, MORE.0));
        let more = (changes && !is_named && !is_held).then(|| {
            let more = ui.interact(place, response.id.with("actions"), Sense::CLICK | focusable);
            let spoken = format!("{}, {name}", texts::ACTIONS);
            more.widget_info(|| WidgetInfo::labeled(Role::Button, true, &spoken));
            clip_node(ui, &more);
            more
        });
        let has_menu = self.menu == Some(page);
        let is_free = self.drag.is_none();
        let on_more = more
            .as_ref()
            .is_some_and(|more| more.hovered() || more.has_focus());
        let has_keyboard = response.has_focus() && self.rings;
        let is_over = is_free && (response.hovered() || on_more || has_menu);

        let ink = if is_held {
            palette.ink
        } else if is_here {
            ui.painter().rect_filled(rect, RADIUS_TOUCH, palette.active);
            palette.on_active
        } else {
            if is_over {
                palette.hover(ui.painter(), rect);
            }
            palette.ink
        };
        if is_held {
            let line = Stroke::new(1.0, palette.ink);
            ui.painter()
                .rect(rect, RADIUS_TOUCH, palette.surface, line, StrokeKind::Inside);
            Glyph::Grip.paint(ui.painter(), pos2(rect.left() + CHECK, rect.center().y), ink);
        } else if is_here {
            Glyph::Check.paint(ui.painter(), pos2(rect.left() + CHECK, rect.center().y), ink);
        }
        if is_named {
            self.writes(ui, palette, rect, asks);
            return None;
        }
        let font = if is_here { strong(TEXT) } else { regular(TEXT) };
        let number = pos2(place.left() - 8.0, rect.center().y);
        let number = ui
            .painter()
            .text(number, Align2::RIGHT_CENTER, devices, regular(SMALL), ink);
        let at = pos2(rect.left() + TITLE, rect.top());
        let room = number.left() - 10.0 - at.x;
        written(ui, &name, font.clone(), ink, at, vec2(room, ROW));
        if let Some(more) = more
            .as_ref()
            .filter(|_| is_free && (is_over || is_here || has_keyboard))
        {
            if more.hovered() || has_menu {
                let line = Stroke::new(1.0, palette.border);
                ui.painter()
                    .rect(place, RADIUS_TOUCH, palette.surface, line, StrokeKind::Inside);
            }
            let ink = if more.hovered() || has_menu {
                palette.ink
            } else {
                ink
            };
            Glyph::More.paint(ui.painter(), place.center(), ink);
            focus_ring(ui, more, place.shrink(1.0), palette);
        }
        if has_keyboard {
            focus_ring(ui, &response, rect.shrink(2.0), palette);
        }

        if response.clicked() && is_free {
            asks.push(Ask::Go(page));
        }
        if response.drag_started_by(PointerButton::Primary)
            && let Some(at) = ui.input(|input| input.pointer.press_origin())
        {
            (self.at, self.menu) = (page, None);
            let grab = (at.y - rect.top()).clamp(0.0, ROW);
            self.drag = Some(Drag { page, grab });
        }
        let asked = response.secondary_clicked() || more.as_ref().is_some_and(Response::clicked);
        if asked && changes && is_free {
            self.at = page;
            self.menu = (!has_menu).then_some(page);
        }
        let whole = ui.painter().layout_no_wrap(name.clone(), font, ink).size().x;
        if whole > room && is_free && !has_menu {
            response.on_hover_text(name);
        }
        more.filter(|_| self.menu == Some(page))
    }

    /// Le champ du nom, à la place de la ligne. Un clic ailleurs, ou Tab, le garde.
    fn writes(&mut self, ui: &mut Ui, palette: &Palette, rect: Rect, asks: &mut Vec<Ask>) {
        let Some(naming) = &mut self.naming else { return };
        let comes = std::mem::take(&mut naming.comes);
        if comes {
            enter_field(ui, name_id(), &naming.text, true);
        }
        let corner = pos2(rect.left() + TITLE - 4.0, rect.center().y - FIELD / 2.0);
        let place = Rect::from_min_max(corner, pos2(rect.right() - 4.0, corner.y + FIELD));
        let field = Field::new(name_id(), texts::RENAMES)
            .most(MAX_PAGE_NAME)
            .arrives(comes)
            .show(ui, palette, place, &mut naming.text);
        if field.lost_focus() && !comes {
            asks.extend(self.leave_name().map(Ask::Play));
        }
    }

    /// Le menu d'une page, sous « ··· ». Vrai si le clic de cette image était pour lui.
    fn actions(
        &mut self,
        palette: &Palette,
        session: &Session,
        page: usize,
        anchor: &Response,
        asks: &mut Vec<Ask>,
    ) -> bool {
        let document = session.document();
        let count = document.page_count();
        let alt = |arrow| Chord::new(Mods::ALT, Cap::Arrow(arrow)).text();
        let (up, down) = (alt(Arrow::Up), alt(Arrow::Down));
        let (mut is_open, mut renames) = (true, false);
        let popup = Popup::from_response(anchor)
            .id(Id::unique(texts::ACTIONS))
            .kind(PopupKind::Menu)
            .open_bool(&mut is_open)
            .align(RectAlign::BOTTOM_END)
            .align_alternatives(&[RectAlign::TOP_END, RectAlign::BOTTOM_START])
            .accessible_name(texts::ACTIONS)
            .gap(GAP)
            .frame(menu_frame(palette));
        let shown = popup.show(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            menu_title(ui, palette, &page_name(document, page), ACTIONS);
            let line = |name| Line::new(Role::MenuItem, name, ACTIONS);
            let own = key(Action::Rename);
            renames = line("Renommer").key(&own).show(ui, palette).clicked();
            let mut play = |ui: &mut Ui, line: Line<'_>, is_on: bool, command| {
                if line.show(ui, palette).clicked() && is_on {
                    asks.push(Ask::Play(command));
                }
            };
            let is_full = count >= MAX_PAGES;
            let copy = line("Dupliquer");
            let copy = if is_full {
                copy.note(texts::FULL).enabled(false)
            } else {
                copy
            };
            play(ui, copy, !is_full, PageCommand::Duplicate { page });
            let first = line(texts::EARLIER).key(&up).enabled(page > 0);
            let to = page.saturating_sub(1);
            play(ui, first, page > 0, PageCommand::Move { page, to });
            let is_last = page + 1 >= count;
            let last = line(texts::LATER).key(&down).enabled(!is_last);
            play(ui, last, !is_last, PageCommand::Move { page, to: page + 1 });
            menu_rule(ui, palette, ACTIONS);
            let own = key(Action::Delete);
            let remove = line(texts::REMOVE).key(&own).alert();
            let is_alone = count < 2;
            let remove = if is_alone {
                remove.because(texts::LAST)
            } else {
                remove
            };
            play(ui, remove, !is_alone, PageCommand::Remove { page });
        });
        let is_inside = shown.is_some_and(|shown| !shown.response.clicked_elsewhere());
        if renames {
            self.name(&anchor.ctx, session, page);
        } else if !is_open {
            self.menu = None;
            self.go_line(&anchor.ctx, page);
        }
        is_inside
    }
}

/// Vrai si cette touche est pour la liste, et non pour ce qui a le clavier.
fn is_ours(key: Key, held: Modifiers, (in_name, in_search, on_row): (bool, bool, bool)) -> bool {
    if in_name {
        return key == Key::Enter;
    }
    match key {
        Key::ArrowUp | Key::ArrowDown => held.is_none() || held == Modifiers::ALT,
        Key::PageUp | Key::PageDown | Key::F2 | Key::Menu => held.is_none(),
        Key::F10 => held.shift_only(),
        Key::Enter => held.is_none() && on_row,
        Key::Space => held.is_none() && on_row && !in_search,
        Key::Home | Key::End | Key::Delete => held.is_none() && !in_search,
        _ => false,
    }
}
