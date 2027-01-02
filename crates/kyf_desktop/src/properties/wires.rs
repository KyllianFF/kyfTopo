//! « Câbles », dans l'onglet Général d'un équipement (planche 2T) : ce qui le relie, et de quoi tirer un câble de plus. Puis la taille,
//! repliée au bout de l'onglet.

use super::cable::section;
use super::panel::{ROWS, See};
use super::ports::{arrows, option};
use super::related::{ROW, name_link, nothing};
use super::{Ask, Enter, Properties, Tab};
use crate::cables::sample_of;
use crate::theme::{Palette, SMALL, TEXT, regular, strong, written as letters};
use crate::widgets::{Button, Glyph, Look, SMALL_HEIGHT, bound_to, clip_node, focus_ring, written};
use eframe::egui::{
    self, Color32, CursorIcon, Id, Rect, Sense, Stroke, Ui, UiBuilder, WidgetInfo, accesskit::Role, pos2,
    vec2,
};
use kyf_app::details::{self, Wire, Wires};
use kyf_app::files::Work;
use kyf_app::model::ObjectId;
use kyf_app::plan::Version;
use kyf_app::shortcuts::Action;
use kyf_scene::font::Face;
use std::sync::Arc;

/// Le trait du support, et où commence le nom.
const STROKE: f32 = 24.0;
const NAME: f32 = 32.0;
/// La place du chevron, et entre deux morceaux d'une ligne.
const CHEVRON: f32 = 16.0;
const BETWEEN: f32 = 8.0;
/// La flèche entre les deux ports.
const ARROW: f32 = 18.0;
/// Ce que les ports prennent d'une ligne, au plus.
const MOST_PORTS: f32 = 0.55;

/// Ce que l'onglet garde des câbles et de la taille, d'une image à l'autre.
#[derive(Default)]
pub(super) struct Wired {
    /// Relus quand le schéma change.
    seen: Option<(Work, ObjectId, Version)>,
    list: Arc<Wires>,
    /// Où s'arrête le clavier.
    row: usize,
    /// L'équipement dont tous les câbles se montrent ici.
    whole: Option<(Work, ObjectId)>,
    /// La taille est dépliée. Gardé d'un équipement à l'autre.
    sizes: bool,
}

fn row_id(cable: &ObjectId) -> Id {
    Id::unique(("Câble d'un équipement", cable))
}

impl Properties {
    /// La rubrique des câbles.
    pub(super) fn wires(&mut self, ui: &mut Ui, see: &See<'_>, device: &ObjectId, asks: &mut Vec<Ask>) {
        let palette = see.palette;
        let now = (see.work, device.clone(), see.session.version());
        if self.wired.seen.as_ref() != Some(&now) {
            self.wired.list = Arc::new(details::wires(see.session, device));
            self.wired.seen = Some(now);
        }
        let list = Arc::clone(&self.wired.list);
        section(ui, palette);
        let add = Button::text(details::ADD_CABLE, Look::Framed);
        let add = (see.session.changes() && see.session.allows(Action::Connect))
            .then_some((details::ADD_CABLE, add));
        if self.counted(ui, palette, (details::CABLES, list.lines.len()), add) {
            asks.push(Ask::Do(Action::Connect));
        }
        if list.lines.is_empty() {
            return nothing(ui, palette, details::NO_CABLE);
        }
        let own = (see.work, device.clone());
        let is_whole = self.wired.whole.as_ref() == Some(&own);
        let most = if is_whole {
            list.lines.len()
        } else {
            list.lines.len().min(details::MOST_CABLES)
        };
        self.cables(ui, palette, list.lines.get(..most).unwrap_or_default(), asks);
        let Some(rest) = list.rest().filter(|_| !is_whole) else {
            return;
        };
        ui.add_space(4.0);
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), SMALL_HEIGHT));
        let id = Id::unique("Les autres câbles d'un équipement");
        let response = super::cable::link(ui, palette, rect, (id, &rest, &rest));
        self.own.push(id);
        if !response.clicked() {
            return;
        }
        ui.ctx().request_repaint();
        if list.loses {
            self.wired.whole = Some(own);
            self.wired.row = most;
            self.enters = list.lines.get(most).map(|next| Enter::At(row_id(&next.id)));
        } else {
            self.goes_to(ui, Tab::Ports, asks);
        }
    }

    /// Ouvre cet autre onglet, en gardant ce qui se tapait. Le clavier va à son premier champ.
    pub(super) fn goes_to(&mut self, ui: &Ui, tab: Tab, asks: &mut Vec<Ask>) {
        asks.extend(self.leave(ui.ctx(), 0).map(Ask::Write));
        (self.tab, self.resets) = (tab, true);
        self.enters = Some(Enter::First);
        ui.ctx().request_repaint();
    }

    /// Les câbles, l'un sous l'autre : un seul arrêt du clavier, puis le nom de sa ligne. Les flèches vont de l'un à l'autre.
    fn cables(&mut self, ui: &mut Ui, palette: &Palette, all: &[Wire], asks: &mut Vec<Ask>) {
        self.wired.row = self.wired.row.min(all.len().saturating_sub(1));
        let builder = UiBuilder::new()
            .scope_id(Id::unique("Câbles d'un équipement"))
            .accessibility_role(Role::List)
            .accessibility_label(details::CABLES);
        ui.scope_builder(builder, |ui| {
            let (top, at) = (ui.cursor().top(), self.wired.row);
            let mut goes = None;
            for (rank, rect) in super::vlans::panel::seen_rows(ui, 0..all.len(), Some(at)) {
                let Some(one) = all.get(rank) else { continue };
                let id = row_id(&one.id);
                if self.enters == Some(Enter::At(id)) && !ui.is_sizing_pass() {
                    self.enters = None;
                    ui.memory_mut(|memory| memory.request_focus(id));
                }
                if let Some(step) = arrows(ui, id) {
                    goes = Some(step.from(rank, all.len()));
                }
                let response = option(ui, rect, id, rank == at);
                self.own.push(id);
                response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &one.spoken));
                clip_node(ui, &response);
                let name = line(ui, palette, rect, one, response.hovered());
                if rank + 1 < all.len() {
                    let edge = Stroke::new(1.0, palette.rule);
                    ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, edge);
                }
                focus_ring(ui, &response, rect.shrink(2.0), palette);
                if response.clicked() {
                    self.wired.row = rank;
                    asks.push(Ask::Cable {
                        cable: one.id.clone(),
                        by_key: !response.clicked_by(egui::PointerButton::Primary),
                    });
                }
                let id = id.with("nom");
                let response = name_link(ui, palette, name, (id, &one.other), rank == at);
                self.own.push(id);
                if response.clicked() {
                    asks.push(Ask::Go(one.to.clone()));
                }
            }
            if let Some((rank, one)) = goes.and_then(|rank| Some((rank, all.get(rank)?))) {
                self.wired.row = rank;
                ui.memory_mut(|memory| memory.request_focus(row_id(&one.id)));
                let head = top + rank as f32 * ROW;
                let place = Rect::from_x_y_ranges(ui.max_rect().x_range(), head..=head + ROW);
                ui.scroll_to_rect(place.expand2(vec2(0.0, 4.0)), None);
            }
            bound_to(ui, ui.min_rect().intersect(ui.clip_rect()));
        });
    }

    /// Le titre « Taille sur le plan », qui la déplie, et la taille retenue au bout. Vrai si le choix se voit.
    pub(super) fn sizes(&mut self, ui: &mut Ui, palette: &Palette, now: &str) -> bool {
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), SMALL_HEIGHT));
        let id = Id::unique("Déplier la taille d'un équipement");
        let response = ui.interact(rect, id, Sense::click());
        self.own.push(id);
        if response.clicked() {
            self.wired.sizes = !self.wired.sizes;
            ui.ctx().request_repaint();
        }
        let is_open = self.wired.sizes;
        let name = format!("{} : {now}", details::SIZE);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
        ui.ctx()
            .accesskit_node_builder(id, |node| node.set_expanded(is_open));
        clip_node(ui, &response);
        if response.hovered() {
            palette.hover(ui.painter(), rect.expand2(vec2(4.0, 0.0)));
        }
        let chevron = pos2(rect.right() - CHEVRON / 2.0 - 2.0, rect.center().y);
        let glyph = if is_open { Glyph::Down } else { Glyph::Next };
        glyph.paint_in(ui.painter(), chevron, 14.0, palette.second);
        let lay = |text: &str, font, ink| ui.painter().layout_no_wrap(text.to_owned(), font, ink);
        let value = lay(now, regular(SMALL), palette.second);
        let right = rect.right() - CHEVRON - BETWEEN;
        let at = pos2(right - value.size().x, rect.center().y - value.size().y / 2.0);
        ui.painter().galley(at, value, palette.second);
        let title = lay(details::SIZE, strong(TEXT), palette.ink);
        let at = pos2(rect.left(), rect.center().y - title.size().y / 2.0);
        ui.painter().galley(at, title, palette.ink);
        focus_ring(ui, &response, rect.expand2(vec2(4.0, 0.0)), palette);
        _ = response.on_hover_cursor(CursorIcon::PointingHand);
        // Zéro si les animations sont réduites : tout se voit d'un coup.
        let how = ui.ctx().animate_bool(id.with("ouverture"), is_open);
        ui.add_space(ROWS * how);
        if how >= 1.0 {
            return is_open;
        }
        ui.add_space(SMALL_HEIGHT * how);
        false
    }
}

/// Une ligne : le trait du support, l'équipement d'en face, puis les deux ports. Rend la place du nom.
fn line(ui: &Ui, palette: &Palette, rect: Rect, own: &Wire, is_lit: bool) -> Rect {
    if is_lit {
        palette.hover(ui.painter(), rect);
    }
    let (second, middle) = (palette.second, rect.center().y);
    let from = pos2(rect.left(), middle);
    sample_of(ui.painter(), palette, Some(own.medium), (from, STROKE), is_lit);
    let chevron = pos2(rect.right() - CHEVRON / 2.0 - 2.0, middle);
    Glyph::Next.paint_in(ui.painter(), chevron, 14.0, second);
    let (left, right) = (rect.left() + NAME, rect.right() - CHEVRON - BETWEEN);
    let mono = letters(Face::Mono, SMALL);
    let wide = |text: &str, font| {
        let galley = ui
            .painter()
            .layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER);
        galley.size().x.ceil() + 1.0
    };
    let has_both = own.ports.iter().any(Option::is_some) && !own.repeats;
    let ends = own
        .ports
        .each_ref()
        .map(|port| port.as_deref().unwrap_or(details::BARE_END));
    let ends = if has_both { &ends[..] } else { &ends[..1] };
    let arrow = if has_both { ARROW } else { 0.0 };
    let needs: Vec<f32> = ends.iter().map(|end| wide(end, mono.clone())).collect();
    let all = needs.iter().sum::<f32>() + arrow;
    // Le nom passe avant : les ports gardent au moins de quoi se reconnaître.
    let name = wide(&own.other, strong(TEXT));
    let room = right - left - BETWEEN;
    let ports = all.min((room - name).max(room * MOST_PORTS));
    let share = if all > arrow {
        ((ports - arrow) / (all - arrow)).min(1.0)
    } else {
        1.0
    };
    let mut at = right - ports;
    let name = name.min(at - BETWEEN - left).max(0.0);
    for (rank, (end, need)) in ends.iter().zip(needs).enumerate() {
        if rank > 0 {
            Glyph::Right.paint_in(ui.painter(), pos2(at + arrow / 2.0, middle), 11.0, second);
            at += arrow;
        }
        let size = vec2(need * share, rect.height());
        written(ui, end, mono.clone(), second, pos2(at, rect.top()), size);
        at += need * share;
    }
    let size = vec2(name, rect.height());
    written(
        ui,
        &own.other,
        strong(TEXT),
        palette.ink,
        pos2(left, rect.top()),
        size,
    );
    Rect::from_x_y_ranges(left..=left + name, rect.y_range())
}
