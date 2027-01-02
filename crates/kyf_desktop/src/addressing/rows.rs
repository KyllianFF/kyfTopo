//! Une liste qui peut avoir des milliers de lignes : seules celles qui se voient se dessinent et vont au lecteur d'écran.

use crate::theme::Palette;
use crate::widgets::{bound_to, clip_node, scroll_edge, scroll_style};
use eframe::egui::{
    EventFilter, Id, Key, Rect, Response, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
    WidgetInfo,
    accesskit::{self, Role},
    pos2, vec2,
};
use std::time::{Duration, Instant};

/// Ce que la barre de défilement prend à droite.
pub const BAR: f32 = 12.0;
/// Ce qu'une image peut passer à mesurer.
const BUDGET: Duration = Duration::from_millis(3);

/// Ce que la liste montre.
pub struct About<'a> {
    pub id: Id,
    /// Ce que dit le lecteur d'écran.
    pub name: &'a str,
    /// La ligne où l'on en est.
    pub current: Option<usize>,
    /// Le clavier y va maintenant.
    pub enters: bool,
}

/// Une ligne à dessiner.
#[derive(Clone, Copy)]
pub struct Spot {
    pub rank: usize,
    pub rect: Rect,
    /// On en est là, avec le clavier.
    pub has_ring: bool,
}

/// Où en est une liste, et la hauteur de ses lignes.
#[derive(Default)]
pub struct Rows {
    offset: f32,
    /// Cette ligne doit se voir.
    reveals: Option<usize>,
    /// Ce que ces hauteurs décrivent : la liste, sa largeur, et la densité de l'écran.
    of: Option<(u64, f32, f32)>,
    heights: Vec<f32>,
    /// Où commence chaque ligne, et la fin de la dernière.
    tops: Vec<f32>,
    /// Combien sont mesurées, depuis le début.
    known: usize,
}

impl Rows {
    /// Repart du haut.
    pub fn reset(&mut self) {
        (self.offset, self.reveals) = (0.0, None);
    }

    /// Cette ligne se verra.
    pub fn reveal(&mut self, rank: usize) {
        self.reveals = Some(rank);
    }

    /// Combien de lignes tiennent dans cette hauteur, pour Page suivante.
    pub fn page(&self, room: f32) -> usize {
        let count = self.heights.len().max(1) as f32;
        let usual = self.tops.last().map_or(room, |all| all / count).max(1.0);
        ((room / usual) as usize).saturating_sub(1).max(1)
    }

    /// Les hauteurs pour cette liste. `guess` : celle d'une ligne, sans la mesurer. `measure` : la vraie, ou `None` si c'est la même.
    pub fn suit(
        &mut self,
        ui: &Ui,
        (stamp, width, count): (u64, f32, usize),
        guess: impl Fn(usize) -> f32,
        measure: impl Fn(usize) -> Option<f32>,
    ) {
        let of = (stamp, width, ui.ctx().pixels_per_point());
        let is_new = self.of != Some(of);
        if is_new {
            self.of = Some(of);
            self.heights = (0..count).map(guess).collect();
            self.known = 0;
        } else if self.known == count {
            return;
        }
        // Ce qui se voit ne bouge pas quand une ligne d'avant change de hauteur.
        let first = if is_new {
            None
        } else {
            Some(self.first(self.offset))
        };
        let before = first.and_then(|first| self.tops.get(first)).copied();
        let start = Instant::now();
        while self.known < count && start.elapsed() < BUDGET {
            if let Some(height) = measure(self.known) {
                self.heights[self.known] = height;
            }
            self.known += 1;
        }
        self.tops.clear();
        self.tops.push(0.0);
        let mut top = 0.0;
        self.tops.extend(self.heights.iter().map(|height| {
            top += height;
            top
        }));
        if let Some((first, before)) = first.zip(before) {
            self.offset += self.tops.get(first).copied().unwrap_or(before) - before;
        }
        if self.known < count {
            ui.ctx().request_repaint();
        }
    }

    /// Le rang de la ligne à cette hauteur.
    fn first(&self, at: f32) -> usize {
        self.tops.partition_point(|top| *top <= at).saturating_sub(1)
    }

    /// La pose. `draw` dessine une ligne.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        rect: Rect,
        about: &About<'_>,
        rings: &mut bool,
        mut draw: impl FnMut(&mut Ui, Spot),
    ) {
        let (id, count) = (about.id, self.heights.len());
        let builder = UiBuilder::new()
            .max_rect(rect)
            .scope_id(id)
            .sense(Sense::focusable_noninteractive())
            .accessibility_role(Role::ListBox)
            .accessibility_label(about.name);
        let mut child = ui.new_child(builder);
        bound_to(&child, rect);
        ui.ctx().accesskit_node_builder(id, |node| {
            node.add_action(accesskit::Action::Focus);
        });
        if about.enters && !ui.ctx().text_edit_focused() {
            ui.memory_mut(|memory| memory.request_focus(id));
        }
        let has_keyboard = ui.memory(|memory| memory.has_focus(id));
        if has_keyboard {
            let filter = EventFilter {
                vertical_arrows: true,
                horizontal_arrows: true,
                escape: true,
                ..EventFilter::default()
            };
            ui.memory_mut(|memory| memory.set_focus_lock_filter(id, filter));
            // Tab y mène : le cadre se montre.
            *rings |= ui.input(|input| input.key_pressed(Key::Tab));
        }
        if let Some(rank) = self.reveals.take()
            && let Some((top, bottom)) = self.tops.get(rank).copied().zip(self.tops.get(rank + 1).copied())
        {
            self.offset = self.offset.max(bottom - rect.height()).min(top).max(0.0);
        }
        child.set_clip_rect(rect.intersect(ui.clip_rect()));
        scroll_style(&mut child, palette, 6.0);
        child.spacing_mut().item_spacing = Vec2::ZERO;
        // Le haut d'une liste plus courte que sa place ne rebondit pas.
        child.spacing_mut().scroll.kinetic.rubber_band = false;
        let scroll = ScrollArea::vertical()
            .id_salt(id.with("défile"))
            .auto_shrink([false, false])
            .vertical_scroll_offset(self.offset);
        let whole = self.tops.last().copied().unwrap_or(0.0);
        let rings = has_keyboard && *rings;
        let out = scroll.show_viewport(&mut child, |ui, seen| {
            let origin = ui.max_rect().min;
            let mut rank = self.first(seen.top());
            while rank < count && self.tops[rank] < seen.bottom() {
                let (top, bottom) = (origin.y + self.tops[rank], origin.y + self.tops[rank + 1]);
                let size = vec2(ui.max_rect().width(), bottom - top);
                let has_ring = rings && about.current == Some(rank);
                draw(
                    ui,
                    Spot {
                        rank,
                        rect: Rect::from_min_size(pos2(origin.x, top), size),
                        has_ring,
                    },
                );
                rank += 1;
            }
            ui.allocate_rect(Rect::from_min_size(origin, vec2(1.0, whole)), Sense::hover());
        });
        scroll_edge(&child, palette, &out);
        self.offset = out.state.clamped_offset().y;
        if let Some(current) = about.current {
            ui.ctx().accesskit_node_builder(id, |node| {
                node.set_active_descendant(row_id(id, current).accesskit_id());
            });
        }
    }
}

/// Le nom d'une ligne pour egui.
fn row_id(list: Id, rank: usize) -> Id {
    list.with(("ligne", rank))
}

/// Ce qui se touche d'une ligne, avec son fond et son nœud pour le lecteur d'écran. Rend le clic, et l'encre de ses textes : la première, puis
/// la seconde.
pub fn touch(
    ui: &Ui,
    palette: &Palette,
    (list, count): (Id, usize),
    spot: Spot,
    is_held: bool,
    spoken: &str,
) -> (Response, [eframe::egui::Color32; 2]) {
    let id = row_id(list, spot.rank);
    let response = ui.interact(spot.rect, id, Sense::CLICK);
    response.widget_info(|| WidgetInfo::selected(Role::ListBoxOption, true, is_held, spoken));
    ui.ctx().accesskit_node_builder(id, |node| {
        node.clear_toggled();
        node.set_selected(is_held);
        node.set_position_in_set(spot.rank + 1);
        node.set_size_of_set(count);
    });
    clip_node(ui, &response);
    let fill = spot.rect.with_max_y(spot.rect.bottom() - 1.0);
    if is_held {
        ui.painter().rect_filled(fill, 0, palette.active);
        return (response, [palette.on_active; 2]);
    }
    if response.hovered() {
        palette.hover(ui.painter(), fill);
    }
    (response, [palette.ink, palette.second])
}

/// Le cadre magenta de la ligne où est le clavier.
pub fn ring(ui: &Ui, palette: &Palette, spot: Spot) {
    if spot.has_ring {
        let place = spot.rect.with_max_y(spot.rect.bottom() - 1.0);
        let line = Stroke::new(2.0, palette.focus);
        ui.painter().rect_stroke(place, 0, line, StrokeKind::Inside);
    }
}
