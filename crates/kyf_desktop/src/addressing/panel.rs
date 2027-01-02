//! Ce que le panneau dessine : sa tête, le tableau et la plage ouverte, puis la réserve, toujours là.

use super::table::HEAD as TITLES;
use super::{Ask, Enter, Panel, part, search_id};
use crate::review::panel::wrapped;
use crate::theme::{Palette, RADIUS_PANEL, SMALL, TEXT, regular, strong};
use crate::widgets::{
    Button, Field, GAP, Glyph, Look, MOST_SEARCHED, SMALL_HEIGHT, announce, bound, enter_field, scroll_style,
    written,
};
use eframe::egui::{
    self, Id, Order, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui, WidgetInfo, accesskit::Role, pos2, vec2,
};
use kyf_app::addressing::texts;
use kyf_app::details::OPEN_VLANS;

/// Hauteur de la tête, filet compris, et côté de ses boutons.
const HEAD: f32 = 45.0;
const SQUARE: f32 = 30.0;
/// Ses marges, à gauche et à droite.
const SIDES: (f32, f32) = (12.0, 8.0);
/// Autour de la réserve, et sa hauteur de ligne.
const FOOT: (f32, f32) = (12.0, 6.0);
const LINE: f32 = 17.0;
/// La plage ouverte à côté du tableau : sa part, au moins et au plus.
const SIDE: (f32, f32, f32) = (0.327, 400.0, 520.0);
/// Le champ : avec son conseil entier, court, et au moins ; puis quand on cherche.
const FIELD: (f32, f32, f32) = (250.0, 150.0, 110.0);
const SEARCHING: f32 = 302.0;
/// La loupe dans le champ, et ce qu'elle y prend.
const LOUPE: (f32, f32) = (30.0, 16.0);
/// Assez large pour « Copier le tableau » en toutes lettres.
const LETTERED: f32 = 1000.0;
/// Les marges d'une page sans tableau.
const PAGE: f32 = 14.0;

impl Panel {
    /// Le pose s'il se voit. `rises` : de combien il est encore sous sa place. Rend ce qu'il demande.
    pub fn show(&mut self, ui: &Ui, palette: &Palette, rises: f32) -> Vec<Ask> {
        let mut asks = Vec::new();
        announce(ui, "adressage", ui.max_rect().min, &self.said);
        let Some(place) = self.place else { return asks };
        let rect = place
            .rect
            .translate(vec2(0.0, if self.is_full { 0.0 } else { rises }));
        self.own.clear();
        let shown = egui::Area::new(Id::unique(texts::TITLE))
            .accessible_name(texts::TITLE)
            .role(Role::Group)
            .order(Order::Middle)
            .fixed_pos(rect.min)
            .constrain(false)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                let (rect, _) = ui.allocate_exact_size(rect.size(), Sense::CLICK);
                let radius = if place.is_below { 0 } else { RADIUS_PANEL };
                ui.painter().rect_filled(rect, radius, palette.surface);
                let head = rect.with_max_y(rect.top() + HEAD);
                self.head(ui, palette, head, &mut asks);
                let foot = foot(ui, palette, rect);
                let body = rect.with_min_y(head.bottom()).with_max_y(foot);
                self.body(ui, palette, body, &mut asks);
                if place.is_below {
                    let line = Stroke::new(1.0, palette.border);
                    ui.painter().hline(rect.x_range(), rect.top() + 0.5, line);
                } else {
                    let line = Stroke::new(1.0, palette.outline);
                    ui.painter().rect_stroke(rect, radius, line, StrokeKind::Inside);
                }
                bound(ui);
                let is_closing = asks
                    .iter()
                    .any(|ask| matches!(ask, Ask::Close { .. } | Ask::Vlans));
                self.keep_keyboard(ui, rect, is_closing);
            });
        if self.is_full {
            // Il couvre le plan, et tout ce qui y est posé.
            ui.ctx().move_to_top(shown.response.layer_id);
        }
        asks
    }

    fn body(&mut self, ui: &mut Ui, palette: &Palette, rect: Rect, asks: &mut Vec<Ask>) {
        if self.shown.as_ref().is_none_or(|own| own.is_empty()) {
            return self.page(ui, palette, rect, asks);
        }
        let rect = rect.shrink2(vec2(1.0, 0.0));
        let (detail, table) = self.views();
        // Le tableau d'abord, pour Tab et pour le lecteur d'écran.
        match (table, detail) {
            (true, true) => {
                let (share, least, most) = SIDE;
                let side = (share * rect.width()).clamp(least, most).round();
                let split = rect.right() - side;
                self.table(ui, palette, rect.with_max_x(split - 1.0), asks);
                let line = Stroke::new(1.0, palette.outline);
                ui.painter().vline(split - 0.5, rect.y_range(), line);
                let side = rect.with_min_x(split);
                let head = side.with_max_y(side.top() + TITLES);
                self.opened(ui, palette, head);
                self.detail(ui, palette, side.with_min_y(head.bottom()), asks);
            }
            (true, false) => self.table(ui, palette, rect, asks),
            (false, _) => self.detail(ui, palette, rect, asks),
        }
    }

    /// Le titre et le compte, la recherche, puis copier, agrandir et fermer.
    fn head(&mut self, ui: &mut Ui, palette: &Palette, rect: Rect, asks: &mut Vec<Ask>) {
        let Some(place) = self.place else { return };
        let own = self.shown.clone().filter(|own| !own.is_empty());
        let middle = rect.center().y - 0.5;
        ui.painter().hline(
            rect.x_range(),
            rect.bottom() - 0.5,
            Stroke::new(1.0, palette.outline),
        );
        let by_key = !ui.input(|input| input.pointer.any_released());
        let mut right = rect.right() - SIDES.1;
        let mut left = rect.left() + SIDES.0;
        let pose = |panel: &mut Self, ui: &mut Ui, name: &str, button: Button<'_>, at: egui::Pos2| {
            let size = vec2(button.needs(ui), SQUARE);
            let mut child = part(ui, Rect::from_min_size(at, size), ("Adressage", name.to_owned()));
            let response = button.show(&mut child, palette);
            panel.own.push(response.id);
            response
        };
        let top = middle - SQUARE / 2.0;
        let square = |name, glyph| Button::glyph(name, glyph).height(SQUARE).width(SQUARE);

        // Posés de droite à gauche, mais dits dans l'ordre où ils se lisent : la croix vient en dernier.
        let close = pos2(right - SQUARE, top);
        let expand = pos2(close.x - GAP - SQUARE, top);
        right = expand.x - 4.0;
        let finds = !self.text.trim().is_empty();
        let (detail, table) = self.views();
        let is_alone = detail && !table && !finds && own.is_some();
        let mut copy = None;
        if own.is_some() {
            let is_lettered = rect.width() >= LETTERED;
            let button = if is_lettered {
                Button::text(texts::COPY_TABLE, Look::Framed).with(Glyph::Copy)
            } else if place.is_narrow {
                square(texts::COPY_TABLE, Glyph::Copy)
            } else {
                square(texts::COPY_TABLE, Glyph::Copy).framed()
            };
            let button = button.height(SQUARE);
            right -= button.needs(ui);
            copy = Some((button, pos2(right, top)));
            right -= if place.is_narrow { GAP } else { 8.0 };
        }

        let hides_title = place.is_narrow && (self.searches || finds);
        if is_alone && !hides_title {
            let back = square(texts::BACK, Glyph::Back);
            if pose(self, ui, "retour", back, pos2(left - 7.0, top)).clicked() {
                self.back();
                self.rings = by_key;
            }
            left += SQUARE - 3.0;
        }
        let (title, note) = self.titles(is_alone);
        let title_width = {
            let galley = ui
                .painter()
                .layout_no_wrap(title.clone(), strong(16.0), palette.ink);
            galley.size().x
        };
        let note_width = super::table::breadth(ui, &note, regular(TEXT));
        let whole = title_width + 8.0 + note_width;

        // Le champ, ou sa loupe.
        let mut field = None;
        if own.is_some() {
            if place.is_narrow && !hides_title {
                right -= SQUARE;
                let loupe = square(texts::SEARCH, Glyph::Search);
                if pose(self, ui, "loupe", loupe, pos2(right, top)).clicked() {
                    (self.searches, self.enters) = (true, Some(Enter::Search));
                }
                right -= 4.0;
            } else {
                let room = right - left;
                let width = if hides_title {
                    room
                } else if finds {
                    SEARCHING.min(room - title_width - 16.0)
                } else {
                    // Le compte passe avant la longueur du champ.
                    let spare = room - whole - 16.0;
                    spare
                        .min(FIELD.0)
                        .max(FIELD.1.min(room - title_width - 16.0))
                        .max(FIELD.2)
                };
                right -= width;
                field = Some(Rect::from_min_size(pos2(right, top), vec2(width, SQUARE)));
                right -= 12.0;
            }
        }

        if !hides_title {
            let room = (right - left).max(0.0);
            let at = pos2(left, middle - 11.0);
            let wide = title_width.min(room);
            written(ui, &title, strong(16.0), palette.ink, at, vec2(wide + 1.0, 22.0));
            // Coupé, le compte n'apprendrait rien. Le sous-réseau d'une plage, si.
            let has_note = !note.is_empty() && !finds && (whole <= room || is_alone && room - wide > 60.0);
            if has_note {
                let at = pos2(left + wide + 8.0, at.y + 1.0);
                let room = vec2(room - wide - 8.0, 22.0);
                written(ui, &note, regular(TEXT), palette.second, at, room);
            }
            let node = Rect::from_min_size(pos2(left, middle - 11.0), vec2(room.min(whole), 22.0));
            let node = ui.interact(node, ui.scope_id().with("titre"), Sense::hover());
            let spoken = [&title, &note].map(String::as_str);
            let spoken: Vec<&str> = spoken.into_iter().filter(|text| !text.is_empty()).collect();
            node.widget_info(|| WidgetInfo::labeled(Role::Heading, true, spoken.join(", ")));
        }
        if let Some(place) = field {
            self.field(ui, palette, place);
        }
        if let Some((button, at)) = copy
            && pose(self, ui, "copier", button, at).clicked()
        {
            asks.push(Ask::CopyTable);
        }
        let (name, tip) = if self.is_full {
            (texts::SHRINK, "Rendre sa place au plan")
        } else {
            (texts::EXPAND, texts::EXPAND)
        };
        let button = square(name, Glyph::Expand).tip(tip).held(self.is_full);
        if pose(self, ui, "hauteur", button, expand).clicked() {
            self.is_full = !self.is_full;
            ui.ctx().request_repaint();
        }
        let button = square(texts::CLOSE, Glyph::Close).tip("Fermer (Échap)");
        let button = pose(self, ui, "fermer", button, close);
        if button.clicked() {
            asks.push(Ask::Close { by_key });
        }
        // Sans liste où aller, le clavier va à la croix. Pendant le premier calcul, il attend la liste.
        let is_known = self.shown.is_some() || self.reader.has_failed();
        let waits = egui::Popup::is_any_open(ui.ctx());
        if own.is_none()
            && is_known
            && !waits
            && self.enters.take().is_some()
            && !ui.ctx().text_edit_focused()
        {
            button.request_focus();
        }
    }

    /// Le titre et ce qui le suit. `is_alone` : la plage ouverte a pris la place du tableau.
    fn titles(&self, is_alone: bool) -> (String, String) {
        let Some(own) = self.shown.as_ref().filter(|own| !own.is_empty()) else {
            return (texts::TITLE.to_owned(), String::new());
        };
        if is_alone {
            return match own.ranges.get(self.row) {
                Some(range) => (texts::name(range), range.subnet.to_string()),
                None => {
                    let outside = texts::outside(own);
                    (
                        outside.map_or(texts::TITLE, |own| own.0).to_owned(),
                        String::new(),
                    )
                }
            };
        }
        let note = if self.place.is_some_and(|place| place.is_narrow) {
            texts::points(own).unwrap_or_default()
        } else {
            texts::summary(own)
        };
        (texts::TITLE.to_owned(), note)
    }

    fn field(&mut self, ui: &mut Ui, palette: &Palette, rect: Rect) {
        let id = search_id();
        let enters = self.enters == Some(Enter::Search) && !ui.is_sizing_pass();
        if enters {
            self.enters = None;
            enter_field(ui, id, &self.text, true);
        }
        let room = rect.width() - LOUPE.0 - 8.0;
        let fits = super::table::breadth(ui, texts::SEARCH, regular(TEXT)) <= room;
        let hint = if fits { texts::SEARCH } else { texts::SEARCH_SHORT };
        let field = Field::new(id, texts::SEARCH)
            .hint(hint)
            .room(LOUPE.0, 8.0)
            .most(MOST_SEARCHED)
            .arrives(enters);
        let response = field.show(ui, palette, rect, &mut self.text);
        self.own.push(id);
        if response.changed() {
            self.refresh();
            ui.ctx().request_repaint();
        }
        let loupe = rect.left_center() + vec2(LOUPE.1, 0.0);
        Glyph::Search.paint(ui.painter(), loupe, palette.second);
    }

    /// Ce qui se lit quand il n'y a pas de tableau : par où commencer, ou pourquoi il manque.
    fn page(&mut self, ui: &mut Ui, palette: &Palette, rect: Rect, asks: &mut Vec<Ask>) {
        let is_empty = self.shown.is_some();
        let text = if is_empty {
            texts::EMPTY
        } else if self.reader.has_failed() {
            texts::FAILED
        } else if self.reader.is_long(ui.ctx()) {
            texts::READING
        } else {
            return;
        };
        let mut child = part(ui, rect.shrink2(vec2(1.0, 1.0)), "Page de l'adressage");
        scroll_style(&mut child, palette, 6.0);
        let scroll = ScrollArea::vertical().auto_shrink([false, false]);
        scroll.show(&mut child, |ui| {
            egui::Frame::new().inner_margin(PAGE).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                paragraph(ui, text, strong(TEXT), palette.ink);
                if !is_empty {
                    return;
                }
                paragraph(ui, texts::EMPTY_WHY, regular(TEXT), palette.ink);
                let button = Button::text(OPEN_VLANS, Look::Framed).height(SMALL_HEIGHT);
                let button = button.show(ui, palette);
                self.own.push(button.id);
                if button.clicked() {
                    asks.push(Ask::Vlans);
                }
            });
        });
    }
}

/// Un texte qui passe à la ligne, et son nœud pour le lecteur d'écran.
fn paragraph(ui: &mut Ui, text: &str, font: egui::FontId, color: egui::Color32) {
    let galley = wrapped(ui, &[(text, font, color)], 18.0, ui.available_width().min(560.0));
    let (rect, node) = ui.allocate_exact_size(galley.size(), Sense::hover());
    node.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    ui.painter().galley(rect.min, galley, color);
}

/// Ce qu'il faut savoir avant de prendre une adresse. Rend où elle commence.
fn foot(ui: &Ui, palette: &Palette, rect: Rect) -> f32 {
    let text = [(texts::RESERVE, regular(SMALL), palette.second)];
    let galley = wrapped(ui, &text, LINE, rect.width() - 2.0 * FOOT.0);
    let top = (rect.bottom() - galley.size().y - 2.0 * FOOT.1 - 1.0).round();
    let place = Rect::from_min_size(pos2(rect.left() + FOOT.0, top + 1.0 + FOOT.1), galley.size());
    let line = Stroke::new(1.0, palette.outline);
    ui.painter().hline(rect.x_range(), top + 0.5, line);
    ui.painter().galley(place.min, galley, palette.second);
    let node = ui.interact(place, ui.scope_id().with("réserve"), Sense::hover());
    node.widget_info(|| WidgetInfo::labeled(Role::Label, true, texts::RESERVE));
    top
}
