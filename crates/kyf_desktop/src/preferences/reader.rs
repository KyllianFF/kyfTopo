//! Les licences, à lire sans quitter la page.

use crate::home::{lay, say};
use crate::theme::{Palette, RADIUS_TOUCH, strong, written};
use crate::widgets::{Button, Glyph, HEIGHT, clip_node, scroll_edge};
use eframe::egui::{
    self, Align, Key, Modifiers, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, WidgetInfo,
    accesskit::Role, pos2, vec2,
};
use kyf_app::settings::page::{self, Row};
use kyf_scene::font::Face;

/// Taille du texte, et hauteur d'une ligne.
const SIZE: f32 = 12.0;
const LINE: f32 = 18.0;
/// Autour du texte.
const PAD: egui::Vec2 = vec2(14.0, 8.0);

/// Le texte, coupé à la largeur de la colonne : chaque ligne a la même hauteur, et seules celles que l'on voit se posent.
#[derive(Default)]
pub struct Reader {
    /// Combien de signes par ligne.
    columns: usize,
    lines: Vec<String>,
}

/// Coupe une ligne entre deux mots, ou dans un mot qui n'y tient pas. La suite garde le retrait.
fn fold(line: &str, columns: usize, lines: &mut Vec<String>) {
    let signs: Vec<char> = line.trim_end().chars().collect();
    let indent = signs
        .iter()
        .take_while(|sign| **sign == ' ')
        .count()
        .min(columns / 2);
    let mut rest = &signs[..];
    let mut is_first = true;
    loop {
        let before = if is_first { 0 } else { indent };
        let room = columns - before;
        let end = if rest.len() <= room {
            rest.len()
        } else {
            let space = rest[..=room].iter().rposition(|sign| *sign == ' ');
            let least = if is_first { indent } else { 0 };
            space.filter(|space| *space > least).unwrap_or(room)
        };
        let text: String = rest[..end].iter().collect();
        lines.push(format!("{}{text}", " ".repeat(before)));
        rest = &rest[end..];
        while let [' ', after @ ..] = rest {
            rest = after;
        }
        if rest.is_empty() {
            return;
        }
        is_first = false;
    }
}

/// Le début d'une ligne : son retrait.
fn indent(line: &str) -> usize {
    line.chars().take_while(|sign| *sign == ' ').count()
}

/// Vrai si cette ligne continue celle d'avant : ni vide, ni au-delà d'un autre retrait, ni « Licence : MIT », ni un filet.
fn goes_on(before: &str, line: &str) -> bool {
    let start: String = line.trim_start().chars().take(24).collect();
    !start.is_empty()
        && indent(before) == indent(line)
        && !start.contains(" : ")
        && start.starts_with(|sign: char| sign.is_alphanumeric() || "(\"'".contains(sign))
}

/// Coupe tout un texte. Ce qui dépasse d'une ligne passe en tête de la suivante : un paragraphe déjà coupé ne finit pas en escalier.
fn flow<'a>(text: impl Iterator<Item = &'a str>, columns: usize) -> Vec<String> {
    let mut text = text.peekable();
    let (mut lines, mut carried) = (Vec::new(), None::<String>);
    while let Some(line) = text.next() {
        let whole = match carried.take() {
            Some(rest) => format!("{rest} {}", line.trim()),
            None => line.to_owned(),
        };
        let before = lines.len();
        fold(&whole, columns, &mut lines);
        let is_cut = lines.len() > before + 1;
        if is_cut && text.peek().is_some_and(|next| goes_on(line, next)) {
            carried = lines.pop();
        }
    }
    lines
}

impl Reader {
    /// Montre le texte. Vrai si « ← » est pressé.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        area: Rect,
        is_narrow: bool,
        scrolls: f32,
    ) -> bool {
        let (mut top, mut is_back) = (area.top() + 4.0, false);
        if !is_narrow {
            top = area.top() + 18.0;
            let place = Rect::from_min_size(pos2(area.left(), top), vec2(HEIGHT, HEIGHT));
            let mut child = ui.new_child(UiBuilder::new().max_rect(place));
            let back = Button::glyph(page::BACK, Glyph::Left).show(&mut child, palette);
            is_back = back.clicked();
            let left = place.right() + 6.0;
            let name = Row::Licences.name();
            let size = lay(ui, name, strong(super::TITLE), palette.ink, 400.0, Align::LEFT).size();
            let at = pos2(left, (place.center().y - size.y / 2.0).round());
            let mut title =
                ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(at, size + vec2(2.0, 0.0))));
            say(&mut title, name, strong(super::TITLE), palette.ink, Role::Heading);
            top = place.bottom() + 9.0;
        }
        let frame = Rect::from_min_max(pos2(area.left(), top), area.max - vec2(0.0, super::EDGE));
        let line = Stroke::new(1.0, palette.outline);
        ui.painter()
            .rect(frame, RADIUS_TOUCH, palette.surface, line, StrokeKind::Inside);
        let font = written(Face::Mono, SIZE);
        // Chaque signe a la même largeur. La barre de défilement garde sa place.
        let sign = ui
            .painter()
            .layout_no_wrap("m".repeat(100), font.clone(), palette.ink);
        let room = frame.width() - 2.0 * PAD.x - 12.0;
        let columns = ((room / (sign.size().x / 100.0)) as usize).max(20);
        if self.columns != columns {
            (self.columns, self.lines) = (columns, flow(page::licences(), columns));
        }
        let inside = Rect::from_min_max(frame.min + PAD, frame.max - vec2(6.0, PAD.y));
        let mut child = ui.new_child(UiBuilder::new().max_rect(inside));
        let ui = &mut child;
        ui.spacing_mut().item_spacing.y = 0.0;
        // Rien ne s'y choisit : les flèches font défiler, comme les pages.
        let steps = ui.input_mut(|input| {
            let mut count = |key| input.count_and_consume_key(Modifiers::NONE, key) as f32;
            count(Key::ArrowUp) - count(Key::ArrowDown)
        });
        let by = scrolls + 3.0 * LINE * steps;
        let shown = ScrollArea::vertical().auto_shrink([false, false]).show_rows(
            ui,
            LINE,
            self.lines.len(),
            |ui, seen| {
                if by != 0.0 {
                    let calm = egui::style::ScrollAnimation::none();
                    ui.scroll_with_delta_animation(vec2(0.0, by.clamp(-1.0e6, 1.0e6)), calm);
                }
                for line in &self.lines[seen] {
                    let (rect, node) = ui.allocate_exact_size(vec2(room, LINE), Sense::hover());
                    if !line.trim().is_empty() {
                        node.widget_info(|| WidgetInfo::labeled(Role::Label, true, line.trim()));
                        clip_node(ui, &node);
                    }
                    let at = pos2(rect.left(), rect.center().y);
                    let align = egui::Align2::LEFT_CENTER;
                    ui.painter().text(at, align, line, font.clone(), palette.ink);
                }
            },
        );
        scroll_edge(ui, palette, &shown);
        is_back
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rien_ne_se_perd_en_coupant() {
        let words = |text: &str| {
            text.split_whitespace()
                .collect::<Vec<_>>()
                .join("")
                .replace(' ', "")
        };
        for columns in [20, 47, 92] {
            let lines = flow(page::licences(), columns);
            assert!(lines.iter().all(|line| line.chars().count() <= columns));
            let whole: String = page::licences().map(words).collect();
            assert_eq!(lines.iter().map(|line| words(line)).collect::<String>(), whole);
        }
    }

    #[test]
    fn un_paragraphe_coupe_ne_finit_pas_en_escalier() {
        let text = [
            "un texte de trente signes ici",
            "puis sa suite",
            "",
            "  Licence : MIT et une autre encore",
            "  Texte : 1",
        ];
        let lines = flow(text.into_iter(), 24);
        let wanted = [
            "un texte de trente",
            "signes ici puis sa suite",
            "",
            "  Licence : MIT et une",
            "  autre encore",
            "  Texte : 1",
        ];
        assert_eq!(lines, wanted);
    }
}
