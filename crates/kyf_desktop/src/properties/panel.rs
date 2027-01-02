//! Ce que le tiroir dessine : l'en-tête, les onglets, puis les champs.

use super::cable::Chosen;
use super::pieces::{Note, Tone, choice, label, steps};
use super::relation::Shown;
use super::{Active, Ask, Enter, Entry, Properties, Tab, Typed, entry_id};
use crate::also;
use crate::bar::drop_down_until;
use crate::drawings::Drawings;
use crate::theme::{Palette, RADIUS_PANEL, SMALL, TEXT, regular, strong};
use crate::widgets::{
    Button, Field, GAP, Glyph, Line, Look, SMALL_HEIGHT, announce, bound, bound_to, clip_node, enter_field,
    focus_ring, menu_rule, scroll_edge, scroll_style, written,
};
use eframe::egui::{
    self, Color32, Event, Id, Key, Order, Rect, Response, ScrollArea, Sense, Stroke, StrokeKind, Ui,
    UiBuilder, Vec2, WidgetInfo, accesskit::Role, pos2, text_edit::TextEditState, vec2,
};
use kyf_app::details::{self, DeviceDetails, FieldError};
use kyf_app::files::Work;
use kyf_app::model::ObjectId;
use kyf_app::page_texts;
use kyf_app::review::texts;
use kyf_app::session::Session;
use kyf_app::shortcuts::{self, Action};

/// Hauteur de l'en-tête et de la rangée des onglets, filet compris.
const HEAD: f32 = 59.0;
const TABS: f32 = 32.0;
/// La rangée de « ← Revue ».
const BACK: f32 = 31.0;
/// Marges de l'en-tête : à gauche, à droite, en haut ; puis entre ses morceaux.
const HEAD_PAD: (f32, f32, f32) = (12.0, 8.0, 9.0);
const BETWEEN: f32 = 10.0;
/// Côté de l'image de l'équipement, et d'un bouton de l'en-tête.
pub(super) const PICTURE: f32 = 40.0;
const SQUARE: f32 = 30.0;
/// Au bord de la rangée des onglets, puis de chaque côté d'un mot : à l'aise, puis serré.
const TAB_EDGE: f32 = 6.0;
const TAB_PAD: (f32, f32) = (6.0, 4.0);
/// Entre un onglet et son nombre.
const COUNT: f32 = 4.0;
/// Marges du corps, puis entre deux rangées, et entre un libellé et son champ.
pub(super) const BODY_PAD: Vec2 = vec2(12.0, 11.0);
pub(super) const ROWS: f32 = 9.0;
pub(super) const UNDER_LABEL: f32 = 3.0;
/// Un équipement dont la place ne bouge pas.
const LOCKED: &str = "Verrouillé";
/// Le bouton « ··· », et sa liste.
const MORE: &str = "Actions sur l'équipement";
const MENU: f32 = 230.0;
/// La croix.
const CLOSE: &str = "Fermer les propriétés";
/// Combien de noms se lisent quand plusieurs objets sont choisis. Le reste ne tiendrait pas.
const MOST_NAMES: usize = 12;

/// Ce que le tiroir lit.
pub struct See<'a> {
    pub palette: &'a Palette,
    pub work: Work,
    pub session: &'a Session,
}

/// Une valeur du schéma, et le champ où elle se change.
pub(super) struct Row<'a> {
    pub device: &'a ObjectId,
    pub field: Entry,
    /// Ce que dit le lecteur d'écran.
    pub name: &'a str,
    pub value: &'a str,
    pub hint: &'a str,
    pub font: egui::FontId,
}

impl Properties {
    /// Le pose s'il se voit. Rend ce qu'il demande.
    pub fn show(&mut self, ui: &Ui, see: &See<'_>) -> Vec<Ask> {
        let mut asks = Vec::new();
        if let Some(active) = &mut self.active {
            active.is_shown = false;
        }
        let refusal = self.active.as_ref().and_then(|active| active.refusal.clone());
        announce(
            ui,
            "saisie refusée",
            ui.max_rect().min,
            refusal.as_deref().unwrap_or_default(),
        );
        self.hush(see.work);
        announce(ui, "saisie gardée", ui.max_rect().min, &self.said);
        let Some((room, target)) = self.room.zip(self.target.clone()) else {
            return asks;
        };
        let document = see.session.document();
        let single = match &*target.devices {
            [only] if target.cables == 0 => details::device(document, only).map(|own| (only, own)),
            _ => None,
        };
        let chosen = self.chosen(see, &target.links).or_else(|| {
            let shown = Shown::of(see.session, &target.relations, &mut self.related.several)?;
            Some(Chosen::Relation(shown))
        });
        let title = match (&single, &chosen) {
            (Some((_, own)), _) => own.title.clone(),
            (None, Some(chosen)) => chosen.title(),
            _ => details::several(target.devices.len(), target.cables),
        };
        let mut rect = room.rect;
        if room.is_below {
            // Il monte du bas ; d'un coup si les animations sont réduites.
            let (now, lasts) = (ui.input(|input| input.time), ui.global_style().animation_time);
            let since = now - *self.opened.get_or_insert(now);
            let share = if lasts > 0.0 {
                (since as f32 / lasts).min(1.0)
            } else {
                1.0
            };
            let left = (1.0 - share).powi(3);
            rect = rect.translate(vec2(0.0, (rect.height() * left).round()));
            if share < 1.0 {
                ui.ctx().request_repaint();
            }
        }
        self.own.clear();
        let back = if self.from_review { BACK } else { 0.0 };
        egui::Area::new(Id::unique("Propriétés"))
            .accessible_name(details::properties_of(&title))
            .role(Role::Group)
            .order(Order::Middle)
            .fixed_pos(rect.min)
            .constrain(false)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                let (rect, _) = ui.allocate_exact_size(rect.size(), Sense::CLICK);
                let radius = if room.is_below { 0 } else { RADIUS_PANEL };
                ui.painter().rect_filled(rect, radius, see.palette.surface);
                if back > 0.0 {
                    self.back(ui, see.palette, rect.with_max_y(rect.top() + back), &mut asks);
                }
                let whole = rect;
                let rect = rect.with_min_y(rect.top() + back);
                let head = rect.with_max_y(rect.top() + HEAD);
                match (&single, &chosen) {
                    (Some((device, own)), _) => {
                        self.head(ui, see, head, (title.as_str(), Some(own), None), &mut asks);
                        let tabs = Rect::from_min_size(head.left_bottom(), vec2(rect.width(), TABS));
                        self.tabs(ui, see.palette, tabs, own, &mut asks);
                        let body = rect.with_min_y(tabs.bottom());
                        let name = self.tab.name();
                        self.body(ui, see, body, (Role::TabPanel, name), |own_ui, ui| {
                            match own_ui.tab {
                                Tab::Network => own_ui.network(ui, see, (device, own), &mut asks),
                                Tab::Ports => own_ui.ports(ui, see, device, &mut asks),
                                Tab::Inventory => own_ui.inventory(ui, see, device, &mut asks),
                                Tab::General => own_ui.general(ui, see, (device, own), &mut asks),
                            }
                        });
                    }
                    (None, Some(chosen)) => {
                        self.head(ui, see, head, (title.as_str(), None, Some(chosen)), &mut asks);
                        let body = rect.with_min_y(head.bottom());
                        self.body(ui, see, body, (Role::Group, &title), |own_ui, ui| match chosen {
                            Chosen::One(link, own) => own_ui.cable(ui, see, (link, own), &mut asks),
                            Chosen::Several(seen) => own_ui.several(ui, see, seen, &mut asks),
                            Chosen::Relation(Shown::One { own, is_newer, .. }) => {
                                own_ui.relation(ui, see, (own, *is_newer), &mut asks);
                            }
                            Chosen::Relation(Shown::Several(list)) => {
                                own_ui.relations_shown(ui, see, &list.0, &mut asks);
                            }
                        });
                    }
                    (None, None) if target.cables == 0 => {
                        self.head(ui, see, head, (title.as_str(), None, None), &mut asks);
                        let body = rect.with_min_y(head.bottom());
                        self.body(ui, see, body, (Role::Group, &title), |own_ui, ui| {
                            own_ui.together(ui, see, &target.devices, &mut asks);
                        });
                    }
                    (None, None) => {
                        self.head(ui, see, head, (title.as_str(), None, None), &mut asks);
                        let body = rect.with_min_y(head.bottom()).shrink2(BODY_PAD);
                        let mut ui = ui.new_child(UiBuilder::new().max_rect(body));
                        Note::new(Tone::Plain, details::CHOOSE_ONE.to_owned()).show(&mut ui, see.palette);
                    }
                }
                let rect = whole;
                if room.is_below {
                    let line = Stroke::new(1.0, see.palette.border);
                    ui.painter().hline(rect.x_range(), rect.top() + 0.5, line);
                } else {
                    let line = Stroke::new(1.0, see.palette.outline);
                    ui.painter().rect_stroke(rect, radius, line, StrokeKind::Inside);
                }
                bound(ui);
            });
        if self.active.as_ref().is_some_and(|active| !active.is_shown) {
            // Son champ n'est plus là : ce qui était tapé se garde.
            asks.extend(self.leave(ui.ctx(), 0).map(Ask::Write));
        }
        asks
    }

    /// « ← Revue », au-dessus de l'en-tête : on est venu d'un point.
    fn back(&mut self, ui: &mut Ui, palette: &Palette, rect: Rect, asks: &mut Vec<Ask>) {
        let button = Button::text(texts::BACK_SPOKEN, Look::Bare)
            .shows(texts::BACK)
            .with(Glyph::Back)
            .height(BACK - 4.0);
        let corner = pos2(rect.left() + 4.0, rect.top() + 2.0);
        let place = Rect::from_min_size(corner, vec2(button.needs(ui), BACK - 4.0));
        let response = self.button(ui, palette, (texts::BACK_SPOKEN, button), place);
        if response.clicked() {
            let by_key = !ui.input(|input| input.pointer.any_released());
            asks.push(Ask::Review { by_key });
        }
        let line = Stroke::new(1.0, palette.rule);
        ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, line);
    }

    fn head(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        rect: Rect,
        (title, single, cable): (&str, Option<&DeviceDetails<'_>>, Option<&Chosen<'_>>),
        asks: &mut Vec<Ask>,
    ) {
        let palette = see.palette;
        let (left, right, top) = HEAD_PAD;
        let mut x = rect.left() + left;
        if single.is_some() {
            self.picture(ui, see, pos2(x, rect.top() + top));
            x += PICTURE + BETWEEN;
        }
        let middle = rect.top() + top + PICTURE / 2.0;
        if let Some(chosen) = cable {
            chosen.trace(ui, see.palette, pos2(x, middle));
            x += PICTURE + BETWEEN;
        }
        let actions = cable.and_then(Chosen::actions);
        let has_more = single.is_some() || actions.is_some();
        let square =
            |right: f32| Rect::from_center_size(pos2(right - SQUARE / 2.0, middle), Vec2::splat(SQUARE));
        let close = square(rect.right() - right);
        let more = square(close.left() - GAP);
        let mut end = if has_more { more } else { close }.left() - BETWEEN;
        let under = match (single, cable) {
            (Some(own), _) => own.kind.to_owned(),
            (None, Some(chosen)) => chosen.under(),
            _ => names(see.session),
        };
        if single.is_some_and(|own| own.locked) {
            let lay = |text: &str, font| ui.painter().layout_no_wrap(text.to_owned(), font, palette.second);
            let word = lay(LOCKED, regular(SMALL));
            let at = pos2(end - word.size().x, middle - word.size().y / 2.0);
            // Le type passe avant le mot : sans la place des deux, le cadenas reste seul.
            let fits = x + lay(&under, regular(13.0)).size().x <= at.x - 19.0 - BETWEEN;
            let sign = pos2(if fits { at.x - 12.0 } else { end - 7.0 }, middle);
            Glyph::Lock.paint_in(ui.painter(), sign, 14.0, palette.second);
            if fits {
                ui.painter().galley(at, word, palette.second);
            } else {
                let place = Rect::from_center_size(sign, Vec2::splat(SQUARE - 8.0));
                let sign = ui.interact(place, ui.scope_id().with("cadenas"), Sense::hover());
                sign.on_hover_text(LOCKED);
            }
            end = sign.x - 7.0 - BETWEEN;
        }
        let room = (end - x).max(0.0);
        let name = Rect::from_min_size(pos2(x, rect.top() + top - 1.0), vec2(room, 22.0));
        let kind = Rect::from_min_size(name.left_bottom(), vec2(room, 18.0));
        written(ui, title, strong(16.0), palette.ink, name.min, name.size());
        written(ui, &under, regular(13.0), palette.second, kind.min, kind.size());
        let is_cut = [(title, strong(16.0)), (&*under, regular(13.0))].map(|(text, font)| {
            let whole = ui.painter().layout_no_wrap(text.to_owned(), font, palette.ink);
            whole.size().x > room
        });
        let node = ui.interact(name.union(kind), ui.scope_id().with("titre"), Sense::hover());
        let lock = single.filter(|own| own.locked).map_or("", |_| ", verrouillé");
        let spoken = format!("{title}, {under}{lock}");
        node.widget_info(|| WidgetInfo::labeled(Role::Heading, true, &spoken));
        match is_cut {
            [false, false] => {}
            [true, false] => _ = node.on_hover_text(title),
            [false, true] => _ = node.on_hover_text(&under),
            [true, true] => _ = node.on_hover_text(format!("{title}\n{under}")),
        }

        let mut child = ui.new_child(UiBuilder::new().max_rect(close));
        let button = Button::glyph(CLOSE, Glyph::Close).tip("Fermer (Échap)");
        let button = button.height(SQUARE).width(SQUARE).show(&mut child, palette);
        self.own.push(button.id);
        if button.clicked() {
            let by_key = !ui.input(|input| input.pointer.any_released());
            asks.push(Ask::Close { by_key });
        }
        let line = Stroke::new(1.0, palette.rule);
        ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, line);
        // Les commandes de plusieurs objets sont au clic droit.
        if !has_more {
            return;
        }
        let name = actions.unwrap_or(MORE);
        let mut child = ui.new_child(UiBuilder::new().max_rect(more));
        let button = Button::glyph(name, Glyph::More).height(SQUARE).width(SQUARE);
        let button = button.show(&mut child, palette);
        self.own.push(button.id);
        let target = see.session.selection();
        drop_down_until(&button, palette, name, also::closes(ui), |ui| {
            let is_ready = see.session.changes();
            if single.is_some()
                && let Some(page) = also::inside(ui, palette, see.session, target, MENU)
            {
                asks.extend(page.map(Ask::Also));
                return;
            }
            if let Some(own) = single {
                let text = if own.locked {
                    "Déverrouiller sa place"
                } else {
                    "Verrouiller sa place"
                };
                let line = Line::new(Role::MenuItem, text, MENU).enabled(is_ready);
                if line.show(ui, palette).clicked() {
                    asks.push(Ask::Lock(!own.locked));
                }
                menu_rule(ui, palette, MENU);
                if is_ready {
                    let page = also::line(ui, palette, see.session, target, MENU);
                    asks.extend(page.map(Ask::Also));
                    menu_rule(ui, palette, MENU);
                }
            }
            // Un câble seul ne se copie pas.
            let copies: &[Action] = if single.is_some() {
                &[Action::Copy, Action::Duplicate]
            } else {
                &[]
            };
            for &action in copies {
                let (name, key) =
                    shortcuts::of(action).map_or(("", String::new()), |line| (line.name, line.key()));
                let line = Line::new(Role::MenuItem, name, MENU).key(&key);
                let line = line.enabled(is_ready || action == Action::Copy);
                if line.show(ui, palette).clicked() {
                    asks.push(Ask::Do(action));
                }
            }
            if single.is_some() {
                menu_rule(ui, palette, MENU);
            }
            let key = crate::bar::key(Action::Delete);
            let is_elsewhere = also::is_elsewhere(see.session, target);
            let name = if is_elsewhere {
                page_texts::LEAVE
            } else {
                "Retirer"
            };
            let line = Line::new(Role::MenuItem, name, MENU).key(&key).alert();
            if line.enabled(is_ready).show(ui, palette).clicked() {
                asks.push(Ask::Do(Action::Delete));
            }
            if is_elsewhere {
                let line = Line::new(Role::MenuItem, page_texts::ERASE, MENU).alert();
                if line.enabled(is_ready).show(ui, palette).clicked() {
                    asks.push(Ask::Erase);
                }
            }
        });
    }

    /// L'image de l'équipement.
    fn picture(&mut self, ui: &Ui, see: &See<'_>, at: egui::Pos2) {
        let only = self.target.as_ref().and_then(|target| target.devices.first());
        let Some(device) = only.and_then(|id| see.session.document().device(id)) else {
            return;
        };
        let kind = &*device.kind;
        if self.picture.as_ref().is_none_or(|(own, _)| own != kind) {
            self.picture = Some((kind.to_owned(), Drawings::new([kind])));
        }
        let Some((_, drawings)) = &mut self.picture else {
            return;
        };
        let side = f64::from(PICTURE * ui.ctx().pixels_per_point());
        drawings.begin([side; 3], false);
        let center = at + Vec2::splat(PICTURE / 2.0);
        drawings.paint(ui.painter(), kind, center, PICTURE);
        if drawings.late() {
            ui.ctx().request_repaint();
        }
    }

    fn tabs(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        rect: Rect,
        own: &DeviceDetails<'_>,
        asks: &mut Vec<Ask>,
    ) {
        let builder = UiBuilder::new()
            .max_rect(rect)
            .scope_id(Id::unique("Onglets des propriétés"))
            .accessibility_role(Role::TabList)
            .accessibility_label("Propriétés");
        let ui = &mut ui.new_child(builder);
        bound_to(ui, rect);
        let line = Stroke::new(1.0, palette.outline);
        ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, line);
        let lay = |text: String, font| ui.painter().layout_no_wrap(text, font, Color32::PLACEHOLDER);
        let tabs = Tab::ALL.map(|tab| {
            let count = match tab {
                Tab::Ports => own.ports,
                Tab::Network => own.addresses,
                _ => 0,
            };
            let is_on = tab == self.tab;
            let font = if is_on { strong(SMALL) } else { regular(SMALL) };
            let count = (count > 0).then(|| (count, lay(count.to_string(), regular(SMALL))));
            (tab, lay(tab.name().to_owned(), font), count)
        });
        let needs = |name: &egui::Galley, count: &Option<(usize, std::sync::Arc<egui::Galley>)>| {
            name.size().x + count.as_ref().map_or(0.0, |(_, count)| COUNT + count.size().x)
        };
        let words: f32 = tabs.iter().map(|(_, name, count)| needs(name, count)).sum();
        let pads = (2 * tabs.len()) as f32;
        let fits = words + TAB_PAD.0 * pads + 2.0 * TAB_EDGE <= rect.width();
        let pad = if fits { TAB_PAD.0 } else { TAB_PAD.1 };
        // Encore trop juste : les deux bords donnent ce qu'il manque.
        let edge = ((rect.width() - words - pad * pads) / 2.0).clamp(1.0, TAB_EDGE);
        let mut left = rect.left() + edge;
        let mut next = None;
        for (tab, name, count) in tabs {
            let width = needs(&name, &count) + 2.0 * pad;
            let place = Rect::from_min_size(pos2(left, rect.top()), vec2(width, rect.height()));
            left += width;
            let is_on = tab == self.tab;
            // Celui où les flèches viennent d'aller a déjà le clavier : il n'est retenu qu'à l'image suivante.
            let is_stop = is_on || ui.memory(|memory| memory.has_focus(tab_id(tab)));
            let sense = if is_stop { Sense::click() } else { Sense::CLICK };
            let response = ui.interact(place, tab_id(tab), sense);
            self.own.push(response.id);
            let spoken = match &count {
                Some((count, _)) => format!("{} {count}", tab.name()),
                None => tab.name().to_owned(),
            };
            response.widget_info(|| WidgetInfo::selected(Role::Tab, true, is_on, &spoken));
            ui.ctx().accesskit_node_builder(response.id, |node| {
                node.clear_toggled();
                node.set_selected(is_on);
            });
            let ink = if is_on || response.hovered() {
                palette.ink
            } else {
                palette.second
            };
            let at = pos2(place.left() + pad, place.center().y - name.size().y / 2.0);
            let wide = name.size().x;
            ui.painter().galley(at, name, ink);
            if let Some((_, count)) = count {
                ui.painter().galley(at + vec2(wide + COUNT, 0.0), count, ink);
            }
            if is_on {
                let mark = place.with_min_y(place.bottom() - 2.0);
                ui.painter().rect_filled(mark, 0, palette.ink);
            }
            focus_ring(ui, &response, place.shrink(3.0), palette);
            if response.clicked() {
                next = Some(tab);
            }
            if let Some(forward) = steps(ui, &response) {
                next = Some(tab.beside(forward));
                ui.memory_mut(|memory| memory.request_focus(tab_id(tab.beside(forward))));
            }
        }
        if let Some(next) = next.filter(|next| *next != self.tab) {
            asks.extend(self.leave(ui.ctx(), 0).map(Ask::Write));
            (self.tab, self.resets) = (next, true);
            ui.ctx().request_repaint();
        }
    }

    /// Ce qui est sous l'en-tête, et qui défile. `role` et `name` : ce que dit le lecteur d'écran.
    fn body(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        rect: Rect,
        (role, name): (Role, &str),
        content: impl FnOnce(&mut Self, &mut Ui),
    ) {
        let builder = UiBuilder::new()
            .max_rect(rect.shrink2(vec2(1.0, 1.0)))
            .scope_id(Id::unique("Corps des propriétés"))
            .accessibility_role(role)
            .accessibility_label(name);
        let mut child = ui.new_child(builder);
        bound_to(&child, rect);
        scroll_style(&mut child, see.palette, 6.0);
        let mut scroll = ScrollArea::vertical().auto_shrink([false, false]);
        if std::mem::take(&mut self.resets) {
            scroll = scroll.vertical_scroll_offset(0.0);
        } else if self.ports.shift != 0.0 {
            let offset = self.offset + self.ports.shift;
            scroll = scroll.vertical_scroll_offset(offset.max(0.0));
        }
        self.ports.shift = 0.0;
        let out = scroll.show(&mut child, |ui| {
            let margin = egui::Margin::symmetric(BODY_PAD.x as i8 - 1, BODY_PAD.y as i8);
            egui::Frame::new().inner_margin(margin).show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                if !see.session.changes() {
                    Note::new(Tone::Locked, details::READ_ONLY.to_owned()).show(ui, see.palette);
                    ui.add_space(ROWS);
                }
                let first = self.own.len();
                self.ports.banded = 0..0;
                content(self, ui);
                self.reveal(ui, first);
            });
        });
        self.offset = out.state.clamped_offset().y;
        scroll_edge(&child, see.palette, &out);
    }

    /// Ce qui vient de prendre le clavier vient à la vue, avec son libellé : un champ, un bouton ou un lien de n'importe quel onglet, ou
    /// d'un câble. `first` : le rang du premier objet du corps dans [`Self::own`]. À la souris, rien ne bouge sous le pointeur.
    fn reveal(&mut self, ui: &Ui, first: usize) {
        if ui.is_sizing_pass() {
            return;
        }
        let focused = ui.memory(|memory| memory.focused());
        if std::mem::replace(&mut self.focused, focused) == focused
            || ui.input(|input| input.pointer.any_down())
        {
            return;
        }
        let Some(id) = focused else { return };
        let rank = self.own.iter().position(|own| *own == id);
        let Some(covered) = rank
            .filter(|rank| *rank >= first)
            .and_then(|rank| self.covered_over(rank))
        else {
            return;
        };
        // Sa place seulement : relire sa réponse d'egui lui reprendrait le clavier, à l'image du clic qui vient de le lui donner.
        let place = ui
            .ctx()
            .viewport(|own| own.this_pass.widgets.get(id).map(|one| one.rect));
        let Some(place) = place else { return };
        let view = ui.clip_rect();
        let top = place.top() - SMALL_HEIGHT - covered;
        // Plus haut que le tiroir, c'est son début qui compte.
        let bottom = (place.bottom() + ROWS).min(top + view.height());
        if top < view.top() || bottom > view.bottom() {
            ui.scroll_to_rect(Rect::from_x_y_ranges(place.x_range(), top..=bottom), None);
        }
    }

    fn general(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        (device, own): (&ObjectId, &DeviceDetails<'_>),
        asks: &mut Vec<Ask>,
    ) {
        let name = see
            .session
            .document()
            .device(device)
            .map_or("", |device| &*device.name);
        let row = Row {
            device,
            field: Entry::Name,
            name: Entry::Name.label(),
            value: name,
            hint: "",
            font: regular(TEXT),
        };
        self.entry(ui, see, row, Vec::new(), asks);
        ui.add_space(ROWS);
        self.noted(ui, see, device, asks);
        ui.add_space(ROWS);
        label(ui, see.palette, details::SIZE);
        ui.add_space(UNDER_LABEL);
        let chosen = details::SIZES.iter().position(|(size, _)| *size == own.size);
        let parts = details::SIZES.map(|(_, name)| name);
        let is_ready = see.session.changes();
        let what = (details::SIZE, Id::unique("Taille d'un équipement"));
        let asked = choice(ui, see.palette, what, &parts, chosen, is_ready, &mut self.own);
        let asked = asked.and_then(|rank| details::SIZES.get(rank));
        asks.extend(asked.map(|(size, _)| Ask::Size(*size)));
        self.relations(ui, see, device, asks);
    }

    /// Un champ, son libellé et ses phrases.
    pub(super) fn entry(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        row: Row<'_>,
        notes: Vec<Note>,
        asks: &mut Vec<Ask>,
    ) {
        label(ui, see.palette, row.name);
        ui.add_space(UNDER_LABEL);
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), SMALL_HEIGHT));
        let (response, notes) = self.input(ui, see, &row, rect, notes, asks);
        self.explain(ui, see.palette, &response, notes, asks);
    }

    /// Le champ seul, à cette place. Rend aussi les phrases à poser dessous. Un VLAN voix a sa liste.
    pub(super) fn input(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        row: &Row<'_>,
        rect: Rect,
        notes: Vec<Note>,
        asks: &mut Vec<Ask>,
    ) -> (Response, Vec<Note>) {
        if row.field.is_voice() {
            return self.voiced(ui, see, row, rect, notes, asks);
        }
        self.plain_input(ui, see, row, rect, notes, asks)
    }

    pub(super) fn plain_input(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        row: &Row<'_>,
        rect: Rect,
        notes: Vec<Note>,
        asks: &mut Vec<Ask>,
    ) -> (Response, Vec<Note>) {
        let (palette, id) = (see.palette, entry_id(see.work, row.device, &row.field));
        self.own.push(id);
        let name = if row.name == super::voice::VLAN {
            row.field.label()
        } else {
            row.name
        };
        let field = Field::new(id, name)
            .hint(row.hint)
            .font(row.font.clone())
            .most(row.field.most());
        let enters = match &self.enters {
            Some(Enter::First) => true,
            Some(Enter::Own(own)) => *own == row.field,
            Some(Enter::Add | Enter::Press(_) | Enter::At(_) | Enter::Union) | None => false,
        };
        let enters = enters && !ui.is_sizing_pass();
        let field = field.long(row.field.is_long());
        if enters {
            self.enters = None;
        }
        if !see.session.changes() {
            if enters {
                enter_field(ui, id, row.value, true);
            }
            let response = field.arrives(enters).read(ui, palette, rect, row.value);
            let notes = self.steady(ui, &row.field, notes);
            return (response, notes);
        }
        let response = self.write(ui, see, row, field, rect, enters, asks);
        let own = self
            .active
            .as_ref()
            .filter(|active| active.typed.field == row.field);
        let mut all = Vec::new();
        if let Some(why) = own.and_then(|active| active.refusal.clone()) {
            let edge = Stroke::new(2.0, palette.alert);
            ui.painter().rect_stroke(rect, 2, edge, StrokeKind::Inside);
            all.push(Note::new(Tone::Alert, why));
        }
        if own.is_some_and(|active| active.is_cut) {
            let text = FieldError::TooLong(row.field.most()).to_string();
            all.push(Note::new(Tone::Warning, text));
        }
        // Un avis parle de ce qui est écrit, pas de ce qui se tape.
        let is_typing = own.is_some_and(|active| !active.is_intact());
        all.extend(
            notes
                .into_iter()
                .filter(|note| !is_typing || note.tone == Tone::Plain),
        );
        let all = self.steady(ui, &row.field, all);
        (response, all)
    }

    /// Les phrases d'un champ, dites aussi avec lui.
    pub(super) fn explain(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        field: &Response,
        notes: Vec<Note>,
        asks: &mut Vec<Ask>,
    ) {
        clip_node(ui, field);
        if !notes.is_empty() {
            let text: Vec<String> = notes.iter().map(Note::text).collect();
            ui.ctx()
                .accesskit_node_builder(field.id, |node| node.set_description(text.join(" ")));
        }
        for note in notes {
            ui.add_space(5.0);
            let response = note.show(ui, palette);
            if note.tone == Tone::Alert {
                self.bring(ui, field, response.rect);
            }
            if let Some(to) = note.to {
                self.own.push(response.id);
                if response.clicked() {
                    asks.push(Ask::Go(to));
                }
            }
        }
    }

    /// Un champ vient d'être refusé : l'amène sous les yeux avec sa raison, une seule fois.
    pub(super) fn bring(&mut self, ui: &Ui, field: &Response, why: Rect) {
        let is_own = self.active.as_ref().is_some_and(|active| active.id() == field.id);
        if !is_own || ui.is_sizing_pass() || !std::mem::take(&mut self.explains) {
            return;
        }
        // Son libellé aussi, et sous la bande des ports choisis si elle est là.
        let top = field.rect.top() - SMALL_HEIGHT;
        let is_in_band = self.bulk_field().is_some();
        let covered = if is_in_band { 0.0 } else { self.covered() };
        let whole = field.rect.union(why).with_min_y(top - covered);
        ui.scroll_to_rect(whole.expand2(vec2(0.0, 6.0)), None);
    }

    #[allow(clippy::too_many_arguments)]
    fn write(
        &mut self,
        ui: &mut Ui,
        see: &See<'_>,
        row: &Row<'_>,
        field: Field<'_>,
        rect: Rect,
        enters: bool,
        asks: &mut Vec<Ask>,
    ) -> Response {
        let id = entry_id(see.work, row.device, &row.field);
        let is_own = |active: &Active| {
            let typed = &active.typed;
            typed.work == see.work && typed.device == *row.device && typed.field == row.field
        };
        let fresh = || Active {
            typed: Typed {
                work: see.work,
                device: row.device.clone(),
                field: row.field.clone(),
                text: row.value.to_owned(),
            },
            value: row.value.to_owned(),
            refusal: None,
            is_cut: false,
            rect,
            is_shown: true,
        };
        let had_keyboard = ui.memory(|memory| memory.has_focus(id));
        if (had_keyboard || enters) && !self.active.as_ref().is_some_and(is_own) {
            // Un autre champ attendait encore d'être écrit.
            asks.extend(self.leave(ui.ctx(), 0).map(Ask::Write));
            self.active = Some(fresh());
            forget(ui, id);
        }
        let mut active = self.active.take_if(|active| is_own(active));
        if let Some(active) = &mut active
            && active.is_intact()
        {
            if active.value != row.value {
                // Annulé, ou changé ailleurs : le champ suit.
                active.value = row.value.to_owned();
                active.typed.text.clone_from(&active.value);
                forget(ui, id);
            }
            // Ctrl+Z et Ctrl+Y ont déjà changé le schéma.
            ui.input_mut(|input| input.events.retain(|event| !is_step(event)));
        }
        let mut text = active
            .as_ref()
            .map_or(row.value, |active| &active.typed.text)
            .to_owned();
        if enters {
            enter_field(ui, id, &text, true);
        }
        let pasted = ui.input(|input| {
            let mut pasted = input.events.iter().rev();
            pasted.find_map(|event| match event {
                Event::Paste(text) => Some(text.clone()),
                _ => None,
            })
        });
        // Cliquer ce qu'il propose ne lui retire pas le clavier.
        let stays = enters || self.inventory.is_under(ui);
        let response = field.arrives(stays).show(ui, see.palette, rect, &mut text);
        if response.changed() {
            let active = active.get_or_insert_with(fresh);
            active.is_cut = pasted.is_some_and(|pasted| !text.contains(&pasted));
            active.typed.text = text;
            active.refusal = None;
        }
        if let Some(mut active) = active {
            (active.rect, active.is_shown) = (rect, true);
            let is_left = !response.has_focus() && !enters;
            self.active = Some(active);
            // Celui des ports choisis attend sous eux.
            if is_left && !row.field.is_shared() {
                asks.extend(self.leave(ui.ctx(), 0).map(Ask::Write));
            }
        }
        response
    }
}

/// Le texte n'est plus celui que l'on tapait : Ctrl+Z ne doit pas rendre l'ancien.
pub(super) fn forget(ui: &Ui, id: Id) {
    if let Some(mut state) = TextEditState::load(ui.ctx(), id) {
        state.clear_undoer();
        state.store(ui.ctx(), id);
    }
}

/// Annuler ou rétablir.
pub(crate) fn is_step(event: &Event) -> bool {
    matches!(event, Event::Key { key: Key::Z | Key::Y, pressed: true, modifiers, .. } if modifiers.command)
}

fn tab_id(tab: Tab) -> Id {
    Id::unique(("Onglet des propriétés", tab))
}

/// Les noms de ce qui est choisi, dans l'ordre du choix.
fn names(session: &Session) -> String {
    let devices = session
        .selection()
        .iter()
        .filter_map(|id| session.document().device(id));
    let names: Vec<String> = devices
        .take(MOST_NAMES)
        .map(|device| details::device_named(&device.name))
        .collect();
    names.join(", ")
}
