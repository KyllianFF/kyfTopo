//! L'aperçu d'un tableau : le tableau lui-même, qui glisse sous ses titres.

use super::{Exporting, TILE, edge, lay, stage, title};
use crate::theme::{Palette, SMALL, regular, strong};
use crate::widgets::written;
use eframe::egui::{self, Rect, Stroke, Ui, UiBuilder, Vec2, pos2, vec2};
use kyf_app::exporting::table::Table;
use kyf_app::exporting::texts;
use std::sync::Arc;

/// La hauteur d'une ligne, et ce qui borde un texte.
const LINE: f32 = 24.0;
const PAD: f32 = 7.0;
/// La largeur d'une colonne, au plus. Le fichier, lui, a le texte entier.
const MOST: f32 = 280.0;
/// Les signes que l'on lit dans une case, au plus : une longue description figerait la fenêtre.
const READ: usize = 80;
/// Les textes que l'on mesure par colonne : les plus longs.
const MEASURED: usize = 4;

/// Le tableau que l'on regarde.
pub struct Grid {
    table: Arc<Table>,
    /// La largeur de chaque colonne. Vide tant qu'elles ne sont pas mesurées.
    widths: Vec<f32>,
    /// De combien on l'a fait glisser.
    slid: Vec2,
}

impl Grid {
    /// Celui-ci. `before` : le précédent, du même export ; on reste où l'on en était.
    pub fn new(table: Arc<Table>, before: Option<Self>) -> Self {
        Self {
            table,
            widths: Vec::new(),
            slid: before.map_or(Vec2::ZERO, |own| own.slid),
        }
    }

    fn measure(&mut self, ui: &Ui) {
        if !self.widths.is_empty() {
            return;
        }
        let wide = |text: &str, font| {
            let galley = ui
                .painter()
                .layout_no_wrap(text.to_owned(), font, egui::Color32::PLACEHOLDER);
            galley.size().x
        };
        let columns = self.table.head.iter().enumerate().map(|(column, head)| {
            let texts = self.table.rows.iter().filter_map(|row| row.get(column));
            let mut texts: Vec<&str> = texts.map(|text| read(text)).collect();
            texts.sort_by_key(|text| std::cmp::Reverse(text.chars().count()));
            let texts = texts.iter().take(MEASURED);
            let own = texts.map(|text| wide(text, regular(SMALL)));
            let own = own.fold(wide(head, strong(SMALL)), f32::max);
            (own + 2.0 * PAD).ceil().min(MOST)
        });
        self.widths = columns.collect();
    }
}

/// Le début d'un texte.
fn read(text: &str) -> &str {
    text.char_indices()
        .nth(READ)
        .map_or(text, |(end, _)| text.get(..end).unwrap_or(text))
}

impl Exporting {
    /// Le tableau tel qu'il sortira. Il glisse, et ses titres restent en haut.
    pub(super) fn table(&mut self, ui: &mut Ui, palette: &Palette, height: f32) {
        let Some(grid) = &mut self.grid else { return };
        let table = Arc::clone(&grid.table);
        let says = texts::listed_size(table.rows.len(), table.head.len());
        title(ui, palette, texts::PREVIEW, &says);
        let (rect, node, by) = stage(ui, height, true);
        ui.ctx()
            .accesskit_node_builder(node.id, |node| node.set_description(says));
        grid.measure(ui);
        let inner = rect.shrink(TILE);
        let body = inner.with_min_y(inner.top() + LINE);
        let size = vec2(grid.widths.iter().sum(), LINE * table.rows.len() as f32);
        let at = lay(body.size(), size, grid.slid + by).1.min(Vec2::ZERO);
        // `lay` met au milieu ce qui tient en entier : un tableau commence en haut à gauche.
        let start = vec2(((body.width() - size.x) / 2.0).min(0.0), 0.0);
        let at = if grid.slid == Vec2::ZERO && by == Vec2::ZERO {
            Vec2::ZERO
        } else {
            at
        };
        grid.slid = at - start;
        if ui.is_rect_visible(rect) {
            ui.painter().rect_filled(rect, 0, palette.field);
            paint(ui, palette, (&table, &grid.widths), (inner, body), at);
        }
        edge(ui, palette, rect, &node);
    }
}

fn paint(
    ui: &mut Ui,
    palette: &Palette,
    (table, widths): (&Table, &[f32]),
    (inner, body): (Rect, Rect),
    at: Vec2,
) {
    let line = Stroke::new(1.0, palette.rule);
    let row = |ui: &Ui, top: f32, texts: &mut dyn Iterator<Item = &str>, is_head: bool| {
        let mut left = inner.left() + at.x;
        for (text, width) in texts.zip(widths) {
            let place = Rect::from_min_size(pos2(left, top), vec2(*width, LINE));
            left = place.right();
            if !ui.is_rect_visible(place) {
                continue;
            }
            if is_head {
                ui.painter().rect_filled(place, 0, palette.surface);
            }
            let font = if is_head { strong(SMALL) } else { regular(SMALL) };
            let room = vec2(width - 2.0 * PAD, LINE);
            written(
                ui,
                read(text),
                font,
                palette.ink,
                place.min + vec2(PAD, 0.0),
                room,
            );
            let right = place.right() - 0.5;
            ui.painter().vline(right, place.y_range(), line);
        }
        let end = left.min(inner.right());
        ui.painter().hline(inner.left()..=end, top + LINE - 0.5, line);
    };
    let mut own = ui.new_child(UiBuilder::new().max_rect(body));
    own.set_clip_rect(body.intersect(ui.clip_rect()));
    let first = (-at.y / LINE).floor().max(0.0) as usize;
    let count = (body.height() / LINE).ceil() as usize + 1;
    for (rank, texts) in table.rows.iter().enumerate().skip(first).take(count) {
        let top = body.top() + at.y + LINE * rank as f32;
        row(&own, top, &mut texts.iter().map(String::as_str), false);
    }
    let mut head = ui.new_child(UiBuilder::new().max_rect(inner));
    head.set_clip_rect(inner.with_max_y(body.top()).intersect(ui.clip_rect()));
    row(&head, inner.top(), &mut table.head.iter().copied(), true);
    let line = Stroke::new(1.0, palette.border);
    let end = (inner.left() + at.x + widths.iter().sum::<f32>()).min(inner.right());
    head.painter().hline(inner.left()..=end, body.top() - 0.5, line);
}
