//! Le catalogue des équipements, au-dessus de la barre du bas (planche 2A).

use crate::bar::{BETWEEN, EDGE, drop_down};
use crate::drawings::Drawings;
use crate::theme::{Palette, RADIUS_TOUCH, SMALL, regular, shadow, strong};
use crate::widgets::{
    Button, Field, Glyph, HEIGHT, Keyed, Line, Look, announce, enter_field, focus_ring, menu_title,
    panel_frame,
};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Event, EventFilter, Id, Key, Modifiers, PointerButton, Rect,
    RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, WidgetInfo,
    accesskit::Role,
    pos2,
    scroll_area::{ScrollBarVisibility, ScrollSource},
    vec2,
};
use kyf_app::catalog::{self, DeviceKind};

/// Largeur du panneau, au plus.
const WIDTH: f32 = 580.0;
/// Marge autour de ce qu'il contient.
const PAD: f32 = 10.0;
/// En dessous de cette largeur de fenêtre, quatre colonnes et une aide plus courte.
const NARROW: f32 = 620.0;
/// Hauteur d'une tuile, côté de son dessin, et écart entre deux tuiles.
const TILE: (f32, f32, f32) = (78.0, 44.0, 6.0);
/// Rangées visibles et présence de l'aide, de la forme la plus haute à la plus basse.
const SHAPES: [(f32, bool); 3] = [(3.0, true), (2.0, true), (2.0, false)];
/// Hauteur de l'aide : large, puis étroite.
const HELP_TALL: (f32, f32) = (32.0, 16.0);
/// Ce que le catalogue laisse au plan, pour un message et un équipement posé.
const LEFT: f32 = 140.0;
/// Largeur de la barre de défilement.
const BAR: f32 = 6.0;
/// Largeur de la liste des familles : large, puis étroite.
const LIST: (f32, f32) = (172.0, 122.0);
/// Les familles : leur nom, et leur clé dans le catalogue.
const FAMILIES: [(&str, &str); 7] = [
    ("Tous", ""),
    ("Réseau", "reseau"),
    ("Serveurs", "serveurs"),
    ("Postes", "terminaux"),
    ("Stockage", "stockage"),
    ("Infrastructure", "infrastructure"),
    ("Contexte", "contexte"),
];
/// Ce que le champ demande.
const NAME: &str = "Chercher un équipement";
const NOBODY: &str = "Aucun équipement ne correspond. L'équipement « Générique » convient à tout le reste.";
const HELP: &str = "Cliquer, puis cliquer sur le plan ; ou glisser";
const MORE_HELP: &str = "     `Maj` pose tout de suite et garde ouvert\n `/` insère sous le pointeur";

/// Ce qui est demandé d'une tuile.
#[derive(Clone, Copy, Debug)]
pub enum Pick {
    /// La prendre en main, ou la reposer si elle y est déjà.
    Arm(&'static DeviceKind),
    /// La faire glisser jusqu'au plan.
    Carry(&'static DeviceKind),
    /// La poser tout de suite.
    Pose {
        kind: &'static DeviceKind,
        /// Le catalogue reste ouvert.
        stays: bool,
    },
}

/// Où va le clavier.
#[derive(Clone, Copy, PartialEq)]
enum To {
    Search,
    Tile,
}

/// Le catalogue, ouvert ou non.
#[derive(Default)]
pub struct Catalog {
    is_open: bool,
    text: String,
    family: usize,
    /// Le rang de la tuile où le clavier s'arrête.
    active: usize,
    asks: Option<To>,
    /// La liste vient de changer : elle se montre depuis le haut.
    is_new: bool,
    /// Tout ce qui peut avoir le clavier.
    ids: Vec<Id>,
    height: f32,
}

impl Catalog {
    /// Vrai s'il est ouvert.
    pub fn is_open(&self) -> bool {
        self.is_open
    }

    /// Sa hauteur à la dernière image.
    pub fn height(&self) -> f32 {
        self.height
    }

    /// L'ouvre, la recherche prête. `text` : ce qui est déjà tapé.
    pub fn open(&mut self, text: String) {
        *self = Self {
            height: self.height,
            is_open: true,
            text,
            asks: Some(To::Search),
            is_new: true,
            ..Self::default()
        };
    }

    /// Donne le clavier à la recherche, qui garde son texte.
    pub fn take_keyboard(&mut self) {
        self.asks = Some(To::Search);
    }

    /// Le ferme.
    pub fn close(&mut self) {
        *self = Self::default();
    }

    /// Échap : vide la recherche, puis ferme. Faux s'il n'était pas ouvert.
    pub fn escape(&mut self) -> bool {
        let was_open = self.is_open;
        if self.text.is_empty() {
            self.close();
        } else {
            self.open(String::new());
        }
        was_open
    }

    /// Vrai si cet objet d'egui est à lui.
    pub fn holds(&self, id: Id) -> bool {
        self.is_open && self.ids.contains(&id)
    }

    /// Vrai si le clavier y est.
    pub fn has_keyboard(&self, ctx: &egui::Context) -> bool {
        let focused = ctx.memory(|memory| memory.focused());
        // Le premier passage d'un panneau ne pose rien : le clavier lui est déjà promis.
        self.is_open && (self.asks.is_some() || focused.is_some_and(|id| self.ids.contains(&id)))
    }

    /// Pose le catalogue, `bottom` pixels au-dessus du bord. `top` : ce que les barres du haut prennent. `armed` : la tuile en main. Rend ce qui est demandé.
    pub fn show(
        &mut self,
        ui: &Ui,
        palette: &Palette,
        (top, bottom): (f32, f32),
        armed: Option<&'static DeviceKind>,
        drawings: &mut Drawings,
    ) -> Option<Pick> {
        if !self.is_open {
            return None;
        }
        let whole = ui.max_rect().width();
        let is_narrow = whole < NARROW;
        let width = (whole - 2.0 * EDGE).min(WIDTH);
        let help = if is_narrow { HELP_TALL.1 } else { HELP_TALL.0 };
        let free = ui.max_rect().height() - top - bottom - LEFT;
        let fits = |(rows, has_help): &(f32, bool)| {
            let help = if *has_help { BETWEEN + help } else { 0.0 };
            2.0 * PAD + 2.0 + HEIGHT + BETWEEN + rows * (TILE.0 + TILE.2) - TILE.2 + help <= free
        };
        let shape = SHAPES.into_iter().find(fits).unwrap_or(SHAPES[2]);
        let frame = panel_frame(palette)
            .stroke(Stroke::new(1.0, palette.border))
            .shadow(shadow(palette))
            .inner_margin(PAD);
        let area = egui::Area::new(Id::unique("Catalogue"))
            .accessible_name("Ajouter un équipement")
            .role(Role::Group)
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -bottom))
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                frame
                    .show(ui, |ui| {
                        ui.set_width(width - 2.0 * PAD - 2.0);
                        ui.spacing_mut().item_spacing = vec2(BETWEEN, BETWEEN);
                        self.content(ui, palette, (is_narrow, shape), armed, drawings)
                    })
                    .inner
            });
        self.height = area.response.rect.height();
        area.inner
    }

    fn content(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        (is_narrow, (rows, has_help)): (bool, (f32, bool)),
        armed: Option<&'static DeviceKind>,
        drawings: &mut Drawings,
    ) -> Option<Pick> {
        let mut ids = Vec::new();
        let search = Id::unique("Catalogue").with("recherche");
        let is_ready = !ui.is_sizing_pass();
        let arrives = is_ready && self.asks.take_if(|to| *to == To::Search).is_some();
        if arrives {
            // Avant le champ : une lettre tapée à cette image est déjà pour lui.
            enter_field(ui, search, &self.text, false);
        }
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::hover());
        let list = if is_narrow { LIST.1 } else { LIST.0 };
        let mut field = row;
        field.max.x -= list + BETWEEN;

        // La liste des familles vient avant la recherche pour le clavier : après la recherche, Tab va aux tuiles.
        let place = Rect::from_min_max(pos2(row.right() - list, row.top()), row.max);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(place));
        let shown = FAMILIES.get(self.family).map_or("", |(name, _)| *name);
        let name = format!("Famille : {shown}");
        let button = Button::text(&name, Look::Framed).shows(shown).opens_list();
        let button = button.width(list).show(&mut child, palette);
        ids.push(button.id);
        drop_down(&button, palette, "Familles", |ui| {
            menu_title(ui, palette, "Familles", LIST.0);
            for (rank, (name, _)) in FAMILIES.iter().enumerate() {
                let line = Line::new(Role::MenuItemRadio, name, LIST.0).on(rank == self.family);
                if line.show(ui, palette).clicked() {
                    (self.family, self.active, self.is_new) = (rank, 0, true);
                    self.text.clear();
                    self.asks = Some(To::Search);
                }
            }
        });

        if ui.memory(|memory| memory.has_focus(search)) {
            // Prises avant le champ : depuis lui, on descend dans les tuiles.
            let goes_down = ui.input_mut(|input| {
                let down = input.consume_key(Modifiers::NONE, Key::ArrowDown);
                input.consume_key(Modifiers::NONE, Key::Enter) || down
            });
            if goes_down {
                self.asks = Some(To::Tile);
            }
        }
        ids.push(search);
        let response = Field::new(search, NAME)
            .hint(NAME)
            .room(32.0, 8.0)
            .arrives(arrives)
            .show(ui, palette, field, &mut self.text);
        let glyph = pos2(field.left() + 18.0, field.center().y);
        Glyph::Search.paint(ui.painter(), glyph, palette.second);
        if response.changed() {
            (self.family, self.active, self.is_new) = (0, 0, true);
        }

        let family = FAMILIES.get(self.family).map_or("", |(_, key)| *key);
        let found = catalog::search(&self.text);
        let found: Vec<_> = found
            .filter(|kind| family.is_empty() || kind.category == family)
            .collect();
        let said = match &*found {
            _ if self.text.trim().is_empty() => String::new(),
            [] => NOBODY.to_owned(),
            [kind] => format!("1 équipement, {}", kind.name),
            [kind, ..] => format!("{} équipements, {}", found.len(), kind.name),
        };
        announce(ui, "found", row.min, &said);
        let pick = self.tiles(ui, palette, (is_narrow, rows), armed, &found, drawings, &mut ids);

        if has_help {
            let help = if is_narrow {
                HELP.to_owned()
            } else {
                format!("{HELP}{MORE_HELP}")
            };
            let spoken = help.replace(['`', '\n'], " ");
            let help = Keyed::new(ui.painter(), &help, 12.0, ui.available_width(), Align::Min);
            let (rect, label) = ui.allocate_exact_size(help.size(), Sense::hover());
            label.widget_info(|| WidgetInfo::labeled(Role::Label, true, &spoken));
            help.paint(ui.painter(), palette, rect.min, palette.second);
        }

        if is_ready {
            if self.asks.take_if(|to| *to == To::Tile).is_some()
                && let Some(kind) = found.get(self.active)
            {
                ui.memory_mut(|memory| memory.request_focus(tile(kind)));
            }
            if self.asks.is_some() {
                ui.ctx().request_repaint();
            }
            self.ids = ids;
        } else {
            ui.ctx().request_repaint();
        }
        pick
    }

    #[allow(clippy::too_many_arguments)]
    fn tiles(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        (is_narrow, rows): (bool, f32),
        armed: Option<&'static DeviceKind>,
        found: &[&'static DeviceKind],
        drawings: &mut Drawings,
        ids: &mut Vec<Id>,
    ) -> Option<Pick> {
        let (height, _, gap) = TILE;
        let columns = if is_narrow { 4 } else { 6 };
        let width = ui.available_width();
        let tall = rows * height + (rows - 1.0) * gap;
        self.active = self.active.min(found.len().saturating_sub(1));
        let moved = self.keys(ui, found, columns);
        let scroll = &mut ui.spacing_mut().scroll;
        *scroll = egui::style::ScrollStyle::solid();
        (scroll.bar_width, scroll.bar_inner_margin, scroll.bar_outer_margin) = (BAR, gap, 0.0);
        scroll.fade.strength = 0.0;
        ui.visuals_mut().extreme_bg_color = palette.rule;
        let visuals = &mut ui.visuals_mut().widgets;
        visuals.inactive.bg_fill = palette.border;
        for own in [&mut visuals.hovered, &mut visuals.active] {
            own.bg_fill = palette.ink;
            own.fg_stroke.color = palette.ink;
        }
        visuals.inactive.fg_stroke.color = palette.border;
        let mut area = ScrollArea::vertical()
            .id_salt("tuiles")
            .max_height(tall)
            .min_scrolled_height(tall)
            .auto_shrink(false)
            .scroll_bar_visibility(ScrollBarVisibility::VisibleWhenNeeded)
            .scroll_source(ScrollSource::SCROLL_BAR | ScrollSource::MOUSE_WHEEL);
        if std::mem::take(&mut self.is_new) {
            area = area.vertical_scroll_offset(0.0);
        }
        let mut pick = None;
        area.show(ui, |ui| {
            if found.is_empty() {
                let text = RichText::new(NOBODY).color(palette.second);
                ui.allocate_ui_with_layout(
                    vec2(width - BAR - gap, height),
                    egui::Layout::top_down(Align::Center),
                    |ui| {
                        ui.add_space(20.0);
                        ui.add(egui::Label::new(text).wrap());
                    },
                );
                return;
            }
            let count = columns as f32;
            let side = (width - BAR - gap - (count - 1.0) * gap) / count;
            let rows = found.len().div_ceil(columns) as f32;
            let whole = vec2(width - BAR - gap, rows * (height + gap) - gap);
            let (whole, _) = ui.allocate_exact_size(whole, Sense::hover());
            for (rank, kind) in found.iter().enumerate() {
                let (row, column) = ((rank / columns) as f32, (rank % columns) as f32);
                let corner = whole.min + vec2(column * (side + gap), row * (height + gap));
                let rect = Rect::from_min_size(corner, vec2(side, height));
                let is_active = rank == self.active;
                let is_armed = armed.is_some_and(|armed| armed.key == kind.key);
                let response = tile_at(ui, palette, rect, kind, (is_active, is_armed), drawings);
                if is_active {
                    ids.push(response.id);
                    if moved {
                        ui.scroll_to_rect(rect, None);
                    }
                }
                if response.has_focus() && !is_active {
                    self.active = rank;
                }
                if response.drag_started_by(PointerButton::Primary) {
                    pick = Some(Pick::Carry(kind));
                } else if response.clicked() {
                    let shift = ui.input(|input| input.modifiers.shift);
                    let by_mouse = response.clicked_by(PointerButton::Primary);
                    pick = Some(if by_mouse && !shift {
                        Pick::Arm(kind)
                    } else {
                        Pick::Pose { kind, stays: shift }
                    });
                }
            }
        });
        pick.filter(|_| !is_repeated(ui))
    }

    /// Les touches prises par une tuile. Vrai si le clavier passe à une autre.
    fn keys(&mut self, ui: &Ui, found: &[&'static DeviceKind], columns: usize) -> bool {
        let Some(own) = found.get(self.active).map(|kind| tile(kind)) else {
            return false;
        };
        if self.asks == Some(To::Tile) {
            return true;
        }
        if !ui.memory(|memory| memory.has_focus(own)) {
            return false;
        }
        let last = found.len() - 1;
        let before = self.active;
        let mut typed = String::new();
        ui.input(|input| {
            for event in &input.events {
                match event {
                    Event::Text(text) if !text.trim().is_empty() => typed.push_str(text),
                    Event::Key {
                        key, pressed: true, ..
                    } => {
                        self.active = match key {
                            Key::ArrowLeft => self.active.saturating_sub(1),
                            Key::ArrowRight => (self.active + 1).min(last),
                            Key::ArrowDown if self.active + columns <= last => self.active + columns,
                            // La dernière rangée n'est pas toujours pleine.
                            Key::ArrowDown if self.active / columns < last / columns => last,
                            Key::ArrowUp if self.active >= columns => self.active - columns,
                            Key::ArrowUp => {
                                self.asks = Some(To::Search);
                                self.active
                            }
                            Key::Home => 0,
                            Key::End => last,
                            _ => self.active,
                        };
                    }
                    _ => {}
                }
            }
        });
        if !typed.is_empty() {
            // On tape depuis une tuile : c'est une recherche.
            self.text.push_str(&typed);
            (self.family, self.active, self.is_new) = (0, 0, true);
            self.asks = Some(To::Search);
            ui.ctx().request_repaint();
            return false;
        }
        if self.active == before {
            return false;
        }
        let next = tile(found[self.active]);
        ui.memory_mut(|memory| memory.request_focus(next));
        true
    }
}

/// Le nom d'une tuile pour egui.
fn tile(kind: &DeviceKind) -> Id {
    Id::unique("Catalogue").with(kind.key)
}

/// Une touche tenue ne pose pas dix équipements.
fn is_repeated(ui: &Ui) -> bool {
    ui.input(|input| {
        let mut events = input.events.iter();
        events.any(|event| {
            matches!(
                event,
                Event::Key {
                    key: Key::Enter | Key::Space,
                    pressed: true,
                    repeat: true,
                    ..
                }
            )
        })
    })
}

/// Pose une tuile. `is_active` : le clavier s'y arrête, et sur elle seule. `is_armed` : elle est en main.
fn tile_at(
    ui: &Ui,
    palette: &Palette,
    rect: Rect,
    kind: &'static DeviceKind,
    (is_active, is_armed): (bool, bool),
    drawings: &mut Drawings,
) -> egui::Response {
    let stops = if is_active {
        Sense::FOCUSABLE
    } else {
        Sense::empty()
    };
    let response = ui.interact(rect, tile(kind), Sense::CLICK | Sense::DRAG | stops);
    let name = format!("Ajouter : {}", kind.name);
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, is_armed, &name));
    if response.has_focus() {
        let filter = EventFilter {
            horizontal_arrows: true,
            vertical_arrows: true,
            ..EventFilter::default()
        };
        ui.memory_mut(|memory| memory.set_focus_lock_filter(response.id, filter));
    }
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let painter = ui.painter();
    let corner = CornerRadius::same(RADIUS_TOUCH);
    let is_lit = response.hovered();
    let (fill, ink) = if is_lit {
        (palette.active, palette.on_active)
    } else {
        (palette.field, palette.ink)
    };
    let edge = if is_armed {
        Stroke::new(2.0, palette.ink)
    } else {
        Stroke::new(1.0, palette.rule)
    };
    painter.rect(rect, corner, fill, edge, StrokeKind::Inside);
    let (_, side, _) = TILE;
    drawings.paint(painter, kind.key, pos2(rect.center().x, rect.top() + 30.0), side);
    let font = if is_armed { strong(SMALL) } else { regular(SMALL) };
    let galley = painter.layout_no_wrap(kind.short.to_owned(), font, Color32::PLACEHOLDER);
    let place = pos2(
        rect.center().x - galley.size().x / 2.0,
        rect.top() + 62.0 - galley.size().y / 2.0,
    );
    painter
        .with_clip_rect(rect.intersect(ui.clip_rect()))
        .galley(place, galley, ink);
    focus_ring(ui, &response, rect.shrink(3.0), palette);
    response.on_hover_text(kind.name)
}
