//! Le bandeau d'un schéma qui ne s'enregistre pas, sous les barres (planche 1G). Il ne prend jamais le clavier.

use crate::bar::EDGE;
use crate::theme::{Palette, TEXT, regular, strong};
use crate::widgets::{Button, Glyph, Look, SMALL_HEIGHT, announce, bound, panel_frame};
use eframe::egui::{
    self, Color32, Galley, Margin, Rect, Sense, Stroke, Ui, WidgetInfo, accesskit::Role, pos2,
    text::LayoutJob, vec2,
};
use kyf_app::file_texts::{self, Tone};
use std::sync::Arc;

/// Marge autour, en largeur puis en hauteur.
const PAD: (i8, i8) = (12, 6);
/// Entre le dessin, le texte et les boutons.
const GAP: f32 = 10.0;
/// Entre deux boutons.
const BETWEEN: f32 = 6.0;
/// Côté du dessin.
const ICON: f32 = 16.0;
/// En dessous de cette largeur de texte, les boutons passent dessous.
const TEXT_LEAST: f32 = 340.0;

/// La couleur d'un mot ou d'un dessin de cette force.
pub fn color(palette: &Palette, tone: Tone) -> Color32 {
    match tone {
        Tone::Quiet | Tone::Warning => palette.warning,
        Tone::Alert => palette.alert,
    }
}

/// Un bandeau mis en page.
pub struct Banner {
    what: file_texts::Banner,
    text: Arc<Galley>,
    /// Les boutons sont sous le texte.
    is_tall: bool,
    /// Sa hauteur, tour compris.
    pub height: f32,
}

fn buttons(what: &file_texts::Banner) -> impl Iterator<Item = (Button<'static>, file_texts::Button)> {
    let all = what.buttons.iter().copied();
    all.map(|button| (Button::text(button.text(), Look::Framed).small(), button))
}

impl Banner {
    /// Le met en page pour cette fenêtre.
    pub fn new(ui: &Ui, what: file_texts::Banner) -> Self {
        let inside = ui.max_rect().width() - 2.0 * EDGE - 2.0 * f32::from(PAD.0) - 2.0;
        let needs: f32 = buttons(&what).map(|(button, _)| button.needs(ui) + BETWEEN).sum();
        let beside = inside - ICON - 2.0 * GAP - needs + BETWEEN;
        let is_tall = beside < TEXT_LEAST;
        let mut job = LayoutJob::default();
        job.wrap.max_width = if is_tall { inside - ICON - GAP } else { beside };
        let mut write = |text: &str, font| {
            job.append(text, 0.0, egui::TextFormat::simple(font, Color32::PLACEHOLDER));
        };
        write(&what.title, strong(TEXT));
        if !what.text.is_empty() {
            write(" ", regular(TEXT));
            write(&what.text, regular(TEXT));
        }
        let text = ui.painter().layout_job(job);
        let row = if is_tall {
            text.size().y + BETWEEN + SMALL_HEIGHT
        } else {
            text.size().y.max(SMALL_HEIGHT)
        };
        Self {
            what,
            text,
            is_tall,
            height: row.ceil() + 2.0 * f32::from(PAD.1) + 2.0,
        }
    }

    /// Le pose, son haut à `top` du haut de la fenêtre. `stands_out` : il vient de répondre à l'utilisateur, et ressort un instant.
    /// Rend le bouton cliqué.
    pub fn show(self, ui: &Ui, palette: &Palette, top: f32, stands_out: bool) -> Option<file_texts::Button> {
        let all = ui.max_rect();
        let tint = color(palette, self.what.tone);
        // Sur le fond d'un choix, la couleur de l'ennui ne se lirait plus en contraste élevé.
        let (fill, ink, tint, line) = if stands_out {
            (palette.active, palette.on_active, palette.on_active, 3.0)
        } else {
            (palette.surface, palette.ink, tint, 1.0)
        };
        // Le trait épais prend sur la marge : rien ne bouge.
        let pad = |pad: i8| f32::from(pad) + 1.0 - line;
        let frame = panel_frame(palette)
            .fill(fill)
            .stroke(Stroke::new(line, tint))
            .inner_margin(Margin::symmetric(pad(PAD.0) as i8, pad(PAD.1) as i8));
        let inside = vec2(
            all.width() - 2.0 * EDGE - 2.0 * f32::from(PAD.0) - 2.0,
            self.height - 2.0 * f32::from(PAD.1) - 2.0,
        );
        egui::Area::new(egui::Id::unique("Bandeau"))
            .accessible_name("État du fichier")
            .role(Role::Group)
            .fixed_pos(pos2(all.left() + EDGE, all.top() + top))
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                let clicked = frame
                    .show(ui, |ui| self.content(ui, palette, inside, (tint, ink)))
                    .inner;
                bound(ui);
                clicked
            })
            .inner
    }

    fn content(
        self,
        ui: &mut Ui,
        palette: &Palette,
        size: egui::Vec2,
        (tint, ink): (Color32, Color32),
    ) -> Option<file_texts::Button> {
        let (place, _) = ui.allocate_exact_size(size, Sense::hover());
        let row = if self.is_tall { self.text.size().y } else { size.y };
        let icon = pos2(
            place.left() + ICON / 2.0,
            place.top() + if self.is_tall { ICON / 2.0 } else { row / 2.0 },
        );
        let glyph = if self.what.tone == Tone::Quiet {
            Glyph::Lock
        } else {
            Glyph::Warning
        };
        glyph.paint(ui.painter(), icon, tint);
        let at = pos2(
            place.left() + ICON + GAP,
            place.top() + (row - self.text.size().y) / 2.0,
        );
        let whole = format!("{} {}", self.what.title, self.what.text);
        let node = ui.interact(
            Rect::from_min_size(at, self.text.size()),
            ui.scope_id().with("texte"),
            Sense::hover(),
        );
        node.widget_info(|| WidgetInfo::labeled(Role::Label, true, whole.trim_end()));
        ui.painter().galley(at, Arc::clone(&self.text), ink);
        let all: Vec<_> = buttons(&self.what).collect();
        let width: f32 = all.iter().map(|(button, _)| button.needs(ui) + BETWEEN).sum();
        let left = if self.is_tall {
            at.x
        } else {
            place.right() - width + BETWEEN
        };
        let top = if self.is_tall {
            place.bottom() - SMALL_HEIGHT
        } else {
            place.center().y - SMALL_HEIGHT / 2.0
        };
        let line = Rect::from_min_max(pos2(left, top), pos2(place.right(), top + SMALL_HEIGHT));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(line));
        child.spacing_mut().item_spacing.x = BETWEEN;
        let mut clicked = None;
        child.horizontal(|ui| {
            for (button, does) in all {
                if button.show(ui, palette).clicked() {
                    clicked = Some(does);
                }
            }
        });
        clicked
    }
}

/// Fait dire le bandeau quand il change. À appeler à chaque image, même sans bandeau.
pub fn say(ui: &Ui, banner: Option<&file_texts::Banner>) {
    let text = banner.map_or_else(String::new, |banner| {
        format!("{} {}", banner.title, banner.text).trim_end().to_owned()
    });
    announce(ui, "bandeau", ui.max_rect().min, &text);
}
