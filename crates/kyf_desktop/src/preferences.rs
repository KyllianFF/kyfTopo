//! « Paramètres » (planche 4A) : une page entière à la place du plan ou de l'accueil, qui attendent derrière sans bouger.
//!
//! Ce qu'elle dit et où chaque réglage se trouve est dans [`kyf_app::settings::page`]. Un réglage prend effet tout de suite.

mod reader;
pub mod rows;

use crate::echo;
use crate::home::{into_view, lay, say};
use crate::strip;
use crate::theme::{Palette, RADIUS_TOUCH, TEXT, regular, strong};
use crate::widgets::{
    Button, Field, Glyph, HEIGHT, MOST_SEARCHED, announce, bound_to, clip_node, focus_ring, scroll_edge,
    scroll_style,
};
use eframe::egui::{
    self, Align, Context, Event, EventFilter, Id, Key, Rect, Response, ScrollArea, Sense, Stroke, StrokeKind,
    Ui, UiBuilder, WidgetInfo, accesskit::Role, pos2, vec2,
};
use kyf_app::settings::page::{self, Category, Row, Weight, words};
use kyf_app::settings::{Change, Settings};
use reader::Reader;

/// En dessous de cette largeur : la liste des catégories, puis la page.
const NARROW: f32 = 700.0;
/// Autour du volet et de la colonne.
const EDGE: f32 = 16.0;
/// Largeur du volet, et de la colonne, au plus.
const PANE: f32 = 258.0;
const COLUMN: f32 = 720.0;
/// Hauteur d'une catégorie dans le volet, puis en fenêtre étroite.
const ROWS: (f32, f32) = (36.0, 48.0);
/// Entre deux catégories, puis entre deux blocs.
const GAPS: (f32, f32) = (1.0, 12.0);
/// Taille d'un titre.
const TITLE: f32 = 19.0;
/// Au-dessus du titre de la colonne, puis dessous.
const ABOVE: (f32, f32) = (24.0, 14.0);

/// Ce que l'on y demande.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// Revenir d'où l'on vient.
    Close,
    /// Changer un réglage.
    Set(Change),
    /// Choisir le dossier par défaut.
    Folder,
    /// Effacer les versions anciennes.
    Erase(Weight),
    /// Copier la version de kyfTopo.
    Copy,
}

/// Ce que la page montre.
pub struct See<'a> {
    /// Les réglages.
    pub settings: &'a Settings,
    /// La taille du texte que la fenêtre permet.
    pub fitting: u16,
    /// Ceux que le disque refuse encore.
    pub unsaved: &'a [Row],
    /// La place des versions. `None` : elle se compte.
    pub weight: Option<Weight>,
    /// Windows demande un contraste élevé.
    pub has_contrast: bool,
    /// Une question est posée par-dessus.
    pub is_asking: bool,
}

/// Où va le clavier à la prochaine image.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Arrival {
    Category,
    Search,
    Back,
    Keys,
}

/// La page, d'une image à l'autre.
#[derive(Default)]
pub struct Preferences {
    is_open: bool,
    category: Category,
    /// En fenêtre étroite : la page de la catégorie se voit, et non la liste.
    is_inside: bool,
    /// Ce qui est cherché dans toute la page, puis parmi les raccourcis.
    text: String,
    keys: String,
    /// Les licences, quand on les lit.
    reader: Option<Reader>,
    arrives: Option<Arrival>,
    /// Combien la colonne doit défiler, demandé au clavier.
    scrolls: f32,
}

fn category_id(category: Category) -> Id {
    Id::unique(("Catégorie", category))
}

fn back_id() -> Id {
    Id::unique("Quitter les paramètres")
}

fn search_id() -> Id {
    Id::unique(page::SEARCH)
}

fn keys_id() -> Id {
    Id::unique(page::SEARCH_KEYS)
}

fn glyph(category: Category) -> Glyph {
    match category {
        Category::Look => Glyph::Sun,
        Category::Plan => Glyph::Network,
        Category::Files => Glyph::Shield,
        Category::Keys => Glyph::Keyboard,
        Category::About => Glyph::Info,
    }
}

/// Ce que montre la page, pour que le second clic d'un double clic n'y réponde pas.
pub fn shows(ctx: &Context, layer: Id) {
    echo::shows(ctx, layer, Some(layer.with(page::NAME)));
}

impl Preferences {
    /// Vrai si elle se voit.
    pub fn is_open(&self) -> bool {
        self.is_open
    }

    /// La montre. `is_keyed` : on y vient au clavier, qui va à la catégorie. Elle s'ouvre où on l'a laissée.
    pub fn open(&mut self, is_keyed: bool) {
        *self = Self {
            is_open: true,
            category: self.category,
            arrives: is_keyed.then_some(Arrival::Category),
            ..Self::default()
        };
    }

    /// La ferme. Ce qui est derrière n'a pas bougé.
    pub fn close(&mut self) {
        self.is_open = false;
    }

    /// Mène à la recherche, avec ce qui a déjà été tapé.
    pub fn find(&mut self, typed: &str) {
        self.reader = None;
        // En fenêtre étroite, le champ est au-dessus de la liste.
        self.is_inside = false;
        self.text.push_str(typed);
        self.arrives = Some(Arrival::Search);
    }

    /// Un cran en arrière. Vrai si c'est hors de la page.
    fn step_back(&mut self, is_narrow: bool) -> bool {
        if self.reader.take().is_some() {
            return false;
        }
        if is_narrow && self.is_inside {
            self.is_inside = false;
            self.arrives = Some(Arrival::Category);
            return false;
        }
        true
    }

    /// Dessine la page.
    pub fn show(&mut self, ui: &mut Ui, palette: &Palette, see: &See<'_>) -> Vec<Ask> {
        let mut asks = Vec::new();
        let all = ui.max_rect();
        let all = all.with_min_y(all.top() + strip::HEIGHT);
        let is_narrow = all.width() < NARROW;
        if !is_narrow {
            // Rétrécie, la fenêtre garde la catégorie que l'on regarde.
            self.is_inside = true;
        }
        if !see.is_asking {
            self.listen(ui.ctx(), is_narrow, &mut asks);
        }
        let builder = UiBuilder::new()
            .max_rect(all)
            .scope_id(Id::unique(page::NAME))
            .accessibility_role(Role::Group)
            .accessibility_label(page::NAME);
        let mut whole = ui.new_child(builder);
        bound_to(&whole, all);
        let ui = &mut whole;
        if is_narrow {
            self.narrow(ui, palette, see, all, &mut asks);
        } else {
            let pane = all.shrink(EDGE);
            let pane = pane.with_max_x(pane.left() + PANE);
            self.pane(ui, palette, pane, &mut asks);
            let column = all.with_min_x(pane.right() + EDGE);
            self.column(ui, palette, see, column, false, &mut asks);
        }
        let said = match page::search(&self.text) {
            Some(found) => found.says(),
            None if self.category == Category::Keys && !self.keys.trim().is_empty() => {
                let found = page::Found {
                    keys: page::keys(&self.keys),
                    ..page::Found::default()
                };
                if found.is_empty() {
                    page::NO_KEY.to_owned()
                } else {
                    found.says()
                }
            }
            None => String::new(),
        };
        announce(ui, "réglages trouvés", all.min, &said);
        asks
    }

    /// Échap ramène d'un cran, les flèches vont d'une catégorie à l'autre, et la colonne défile au clavier : ses listes n'ont rien où
    /// s'arrêter.
    fn listen(&mut self, ctx: &Context, is_narrow: bool, asks: &mut Vec<Ask>) {
        // Un menu passe avant.
        if egui::Popup::is_any_open(ctx) {
            return;
        }
        let focused = ctx.memory(|memory| memory.focused());
        let all = Category::ALL;
        let own = all
            .iter()
            .position(|category| Some(category_id(*category)) == focused);
        let has_field = [search_id(), keys_id()].map(Some).contains(&focused);
        let (mut at, mut escapes, mut scrolls) = (own, false, 0.0);
        let height = ctx.content_rect().height();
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
                if !modifiers.is_none() {
                    return true;
                }
                match (key, at) {
                    (Key::Escape, _) => escapes = true,
                    (Key::ArrowDown, Some(rank)) => at = Some((rank + 1).min(all.len() - 1)),
                    (Key::ArrowUp, Some(rank)) => at = Some(rank.saturating_sub(1)),
                    (Key::Home, Some(_)) => at = Some(0),
                    (Key::End, Some(_)) => at = Some(all.len() - 1),
                    (Key::PageDown, _) => scrolls -= height * 0.7,
                    (Key::PageUp, _) => scrolls += height * 0.7,
                    (Key::Home, None) if !has_field => scrolls = f32::INFINITY,
                    (Key::End, None) if !has_field => scrolls = f32::NEG_INFINITY,
                    _ => return true,
                }
                false
            });
        });
        self.scrolls = scrolls;
        if let Some(rank) = at.filter(|_| at != own) {
            if !is_narrow {
                self.go(all[rank]);
            }
            ctx.memory_mut(|memory| memory.request_focus(category_id(all[rank])));
        }
        if !escapes {
            return;
        }
        // egui a déjà retiré le clavier au champ : il y revient, vidé.
        for (text, to, id) in [
            (&mut self.keys, Arrival::Keys, keys_id()),
            (&mut self.text, Arrival::Search, search_id()),
        ] {
            let is_keys = to == Arrival::Keys;
            let was = ctx.memory(|memory| memory.had_focus_last_frame(id));
            if !text.is_empty() && (was || !is_keys) {
                text.clear();
                self.arrives = Some(to);
                return;
            }
        }
        if self.step_back(is_narrow) {
            asks.push(Ask::Close);
        }
    }

    /// Montre cette catégorie.
    fn go(&mut self, category: Category) {
        if self.category != category {
            self.keys.clear();
        }
        self.category = category;
        self.reader = None;
        self.text.clear();
    }

    /// Donne le clavier à ce que l'on vient de poser, si c'est là qu'il va.
    fn welcome(&mut self, response: &Response, to: Arrival) {
        if self.arrives.take_if(|arrival| *arrival == to).is_some() {
            response.request_focus();
        }
    }

    /// « ← » et un titre. Rend le bas de la ligne.
    fn head(&mut self, ui: &mut Ui, palette: &Palette, row: Rect, title: &str) -> bool {
        let place = Rect::from_min_size(row.min, vec2(HEIGHT, HEIGHT));
        let mut child = ui.new_child(UiBuilder::new().max_rect(place).scope_id(back_id()));
        let back = Button::glyph(page::BACK, Glyph::Left).show(&mut child, palette);
        self.welcome(&back, Arrival::Back);
        let name = lay(
            ui,
            title,
            strong(TITLE),
            palette.ink,
            row.width() - HEIGHT - 6.0,
            Align::LEFT,
        );
        let corner = pos2(
            place.right() + 6.0,
            (place.center().y - name.size().y / 2.0).round(),
        );
        let node = Rect::from_min_size(corner, name.size());
        let node = ui.interact(node, ui.scope_id().with("titre"), Sense::hover());
        node.widget_info(|| WidgetInfo::labeled(Role::Heading, true, title));
        ui.painter().galley(corner, name, palette.ink);
        back.clicked()
    }

    /// Le champ de recherche, avec sa croix.
    fn search(&mut self, ui: &mut Ui, palette: &Palette, rect: Rect) {
        let has_text = !self.text.is_empty();
        let response = field(ui, palette, rect, (search_id(), page::SEARCH), &mut self.text);
        if response.changed() {
            self.reader = None;
        }
        self.welcome(&response, Arrival::Search);
        if has_text && clear(ui, palette, rect) {
            self.text.clear();
            self.arrives = Some(Arrival::Search);
        }
    }

    /// Le volet de gauche.
    fn pane(&mut self, ui: &mut Ui, palette: &Palette, rect: Rect, asks: &mut Vec<Ask>) {
        let line = Stroke::new(1.0, palette.outline);
        ui.painter()
            .rect(rect, RADIUS_TOUCH, palette.surface, line, StrokeKind::Inside);
        let inner = rect.shrink2(vec2(9.0, 9.0));
        let head = inner.with_max_y(inner.top() + HEIGHT);
        if self.head(ui, palette, head, page::NAME) && self.step_back(false) {
            asks.push(Ask::Close);
        }
        let place = Rect::from_min_size(
            pos2(inner.left() + 4.0, head.bottom() + 7.0),
            vec2(inner.width() - 8.0, HEIGHT - 2.0),
        );
        self.search(ui, palette, place);
        let list = inner.with_min_y(place.bottom() + 9.0);
        self.categories(ui, palette, list, false);
    }

    /// La liste des catégories. Étroite, chaque ligne mène à une page.
    fn categories(&mut self, ui: &mut Ui, palette: &Palette, area: Rect, is_narrow: bool) -> f32 {
        let builder = UiBuilder::new()
            .max_rect(area)
            .accessibility_role(Role::TabList)
            .accessibility_label(page::CATEGORIES);
        let mut list = ui.new_child(builder);
        let ui = &mut list;
        let (height, gap) = if is_narrow {
            (ROWS.1, 0.0)
        } else {
            (ROWS.0, GAPS.0)
        };
        let is_searching = !self.text.trim().is_empty();
        let count = Category::ALL.len() as f32;
        let whole = Rect::from_min_size(area.min, vec2(area.width(), count * (height + gap) - gap));
        if is_narrow {
            let line = Stroke::new(1.0, palette.outline);
            ui.painter()
                .rect(whole, RADIUS_TOUCH, palette.surface, line, StrokeKind::Inside);
        }
        let mut shown = Vec::new();
        for (rank, category) in Category::ALL.into_iter().enumerate() {
            let top = area.top() + rank as f32 * (height + gap);
            let rect = Rect::from_min_size(pos2(area.left(), top), vec2(area.width(), height));
            let response = ui.interact(rect, category_id(category), Sense::click());
            let is_on = !is_narrow && !is_searching && category == self.category;
            let name = category.name();
            response.widget_info(|| WidgetInfo::selected(Role::Tab, true, is_on, name));
            ui.ctx().accesskit_node_builder(response.id, |node| {
                node.clear_toggled();
                node.set_selected(is_on);
                node.set_position_in_set(rank);
                node.set_size_of_set(Category::ALL.len());
            });
            let inside = if is_narrow {
                rect.shrink2(vec2(1.0, 0.0))
            } else {
                rect
            };
            let is_over = response.hovered() && !is_on;
            let ink = if is_on {
                ui.painter().rect_filled(inside, RADIUS_TOUCH, palette.active);
                palette.on_active
            } else {
                if is_over {
                    palette.hover(ui.painter(), inside);
                }
                palette.ink
            };
            if is_narrow && rank > 0 {
                let line = Stroke::new(1.0, palette.rule);
                ui.painter().hline(inside.x_range(), rect.top() + 0.5, line);
            }
            let left = rect.left() + if is_narrow { 20.0 } else { 10.0 };
            let middle = rect.center().y;
            glyph(category).paint(ui.painter(), pos2(left + 8.0, middle), ink);
            let font = if is_on { strong(TEXT) } else { regular(TEXT) };
            let at = pos2(left + 26.0, middle);
            ui.painter().text(at, egui::Align2::LEFT_CENTER, name, font, ink);
            if is_narrow {
                let at = pos2(rect.right() - 26.0, middle);
                Glyph::Next.paint(ui.painter(), at, palette.second);
            }
            if response.has_focus() {
                let filter = EventFilter {
                    vertical_arrows: true,
                    ..EventFilter::default()
                };
                ui.memory_mut(|memory| memory.set_focus_lock_filter(response.id, filter));
            }
            if category == self.category {
                self.welcome(&response, Arrival::Category);
            }
            if response.clicked() {
                self.go(category);
                self.is_inside = true;
                if is_narrow && !ui.input(|input| input.pointer.any_click()) {
                    self.arrives = Some(Arrival::Back);
                }
                ui.ctx().request_repaint();
            }
            shown.push((response, inside));
        }
        for (response, rect) in &shown {
            focus_ring(ui, response, rect.shrink(1.0), palette);
        }
        whole.bottom()
    }

    /// En fenêtre étroite : la liste, ou ce que l'on cherche, ou une catégorie.
    fn narrow(&mut self, ui: &mut Ui, palette: &Palette, see: &See<'_>, all: Rect, asks: &mut Vec<Ask>) {
        let inner = all.shrink2(vec2(EDGE, 0.0));
        let head = inner.with_min_y(all.top() + 12.0);
        let head = head.with_max_y(head.top() + HEIGHT);
        let is_page = self.is_inside && self.text.trim().is_empty();
        let title = match (is_page, &self.reader) {
            (_, Some(_)) => page::Row::Licences.name(),
            (true, None) => self.category.name(),
            (false, None) => page::NAME,
        };
        if self.head(ui, palette, head, title) {
            if !self.text.is_empty() && self.reader.is_none() {
                self.text.clear();
                self.is_inside = false;
                self.arrives = Some(Arrival::Category);
            } else if self.step_back(true) {
                asks.push(Ask::Close);
            }
            ui.ctx().request_repaint();
            return;
        }
        let mut below = head.bottom() + 10.0;
        if !is_page && self.reader.is_none() {
            let field = Rect::from_min_size(pos2(inner.left(), below), vec2(inner.width(), HEIGHT));
            self.search(ui, palette, field);
            below = field.bottom() + 10.0;
            if self.text.trim().is_empty() {
                self.categories(ui, palette, inner.with_min_y(below), true);
                return;
            }
        }
        self.column(ui, palette, see, inner.with_min_y(below), true, asks);
    }

    /// La colonne : une catégorie, ce que la recherche trouve, ou les licences. `is_narrow` : son titre est déjà au-dessus.
    fn column(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        see: &See<'_>,
        area: Rect,
        is_narrow: bool,
        asks: &mut Vec<Ask>,
    ) {
        // La barre de défilement est dans la marge : rien ne se déplace quand elle arrive.
        let right = ui.max_rect().right();
        let room = right - EDGE - area.left();
        let width = room.min(COLUMN).round();
        let left = (area.left() + (room - width) / 2.0).round();
        let found = page::search(&self.text);
        let what = match (&found, &self.reader) {
            (Some(_), _) => "résultats",
            (None, Some(_)) => "licences",
            (None, None) => self.category.name(),
        };
        let builder = UiBuilder::new()
            .max_rect(area.with_max_x(right - 2.0))
            .scope_id(Id::unique(("Colonne", what)))
            .accessibility_role(Role::TabPanel)
            .accessibility_label(what);
        let mut child = ui.new_child(builder);
        bound_to(&child, area.with_max_x(right - 2.0));
        scroll_style(&mut child, palette, 6.0);
        let scrolls = std::mem::take(&mut self.scrolls);
        if found.is_none()
            && let Some(reader) = &mut self.reader
        {
            let place = Rect::from_min_max(pos2(left, area.top()), pos2(left + width, area.bottom()));
            let back = reader.show(&mut child, palette, place, is_narrow, scrolls);
            if back {
                self.reader = None;
            }
            return;
        }
        let shown = ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                if scrolls != 0.0 {
                    let by = scrolls.clamp(-1.0e6, 1.0e6);
                    let calm = egui::style::ScrollAnimation::none();
                    ui.scroll_with_delta_animation(vec2(0.0, by), calm);
                }
                let (top, _) = ui.allocate_exact_size(vec2(1.0, 0.0), Sense::hover());
                let place = Rect::from_min_size(pos2(left, top.top()), vec2(width, area.height()));
                let mut column = ui.new_child(UiBuilder::new().max_rect(place).id_salt("contenu"));
                let ui_column = &mut column;
                ui_column.spacing_mut().item_spacing.y = 0.0;
                match &found {
                    Some(found) => self.found(ui_column, palette, see, found, is_narrow, asks),
                    None => self.category(ui_column, palette, see, is_narrow, asks),
                }
                ui_column.add_space(EDGE);
                let bottom = column.min_rect().bottom();
                ui.allocate_exact_size(vec2(1.0, bottom - top.top()), Sense::hover());
            });
        scroll_edge(&child, palette, &shown);
    }

    /// Une catégorie : son titre et ses blocs.
    fn category(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        see: &See<'_>,
        is_narrow: bool,
        asks: &mut Vec<Ask>,
    ) {
        if !is_narrow {
            ui.add_space(ABOVE.0);
            say(
                ui,
                self.category.name(),
                strong(TITLE),
                palette.ink,
                Role::Heading,
            );
            ui.add_space(ABOVE.1);
        } else {
            ui.add_space(4.0);
        }
        if self.category == Category::Keys {
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::hover());
            let has_text = !self.keys.is_empty();
            let response = field(ui, palette, rect, (keys_id(), page::SEARCH_KEYS), &mut self.keys);
            into_view(&response);
            self.welcome(&response, Arrival::Keys);
            if has_text && clear(ui, palette, rect) {
                self.keys.clear();
                self.arrives = Some(Arrival::Keys);
            }
            ui.add_space(GAPS.1);
            let lines = page::keys(&self.keys);
            if lines.is_empty() {
                say(ui, page::NO_KEY, regular(TEXT), palette.second, Role::Label);
            } else {
                rows::keys(ui, palette, &lines);
            }
            return;
        }
        for (rank, block) in self.category.blocks().iter().enumerate() {
            if rank > 0 {
                ui.add_space(GAPS.1);
            }
            self.block(ui, palette, see, block, asks);
        }
    }

    fn block(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        see: &See<'_>,
        block: &[page::Row],
        asks: &mut Vec<Ask>,
    ) {
        rows::block(ui, palette, |ui| {
            for (rank, row) in block.iter().enumerate() {
                if rank > 0 {
                    rows::rule(ui, palette);
                }
                match rows::show(ui, palette, see, *row) {
                    Some(rows::Did::Ask(ask)) => asks.push(ask),
                    Some(rows::Did::Read) => {
                        self.reader = Some(Reader::default());
                        self.text.clear();
                        self.category = Category::About;
                        self.is_inside = true;
                        ui.ctx().request_repaint();
                    }
                    None => {}
                }
            }
        });
    }

    /// Ce que la recherche trouve, chaque réglage prêt à servir.
    fn found(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        see: &See<'_>,
        found: &page::Found,
        is_narrow: bool,
        asks: &mut Vec<Ask>,
    ) {
        if !is_narrow {
            ui.add_space(ABOVE.0);
            say(ui, page::FOUND, strong(TITLE), palette.ink, Role::Heading);
            ui.add_space(ABOVE.1);
        }
        if found.is_empty() {
            ui.add_space(4.0);
            say(ui, page::NOTHING, regular(TEXT), palette.second, Role::Label);
            return;
        }
        let mut is_first = true;
        let mut heading = |ui: &mut Ui, category: Category| {
            if !std::mem::take(&mut is_first) {
                ui.add_space(18.0);
            }
            let name = category.name();
            say(ui, name, strong(TEXT), palette.second, Role::Heading);
            ui.add_space(8.0);
        };
        for (category, all) in &found.rows {
            heading(ui, *category);
            self.block(ui, palette, see, all, asks);
        }
        if !found.keys.is_empty() {
            heading(ui, Category::Keys);
            rows::keys(ui, palette, &found.keys);
        }
    }
}

/// Un champ où l'on cherche, avec sa loupe.
fn field(ui: &mut Ui, palette: &Palette, rect: Rect, (id, name): (Id, &str), text: &mut String) -> Response {
    let after = if text.is_empty() { 8.0 } else { HEIGHT };
    let field = Field::new(id, name)
        .hint(name)
        .most(MOST_SEARCHED)
        .room(34.0, after);
    let response = field.show(ui, palette, rect, text);
    clip_node(ui, &response);
    Glyph::Search.paint(
        ui.painter(),
        pos2(rect.left() + 18.0, rect.center().y),
        palette.ink,
    );
    response
}

/// La croix qui vide un champ. Vrai si on la presse.
fn clear(ui: &mut Ui, palette: &Palette, rect: Rect) -> bool {
    let place = rect.with_min_x(rect.right() - rect.height()).shrink(3.0);
    let mut child = ui.new_child(UiBuilder::new().max_rect(place));
    let clear = Button::glyph(words::CLEAR, Glyph::Close).height(place.height());
    clear.show(&mut child, palette).clicked()
}
