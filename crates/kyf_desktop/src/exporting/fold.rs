//! L'avertissement d'un format : ses premières lignes, et un bouton pour les autres. Les plus graves viennent d'abord, voir
//! `kyf_app::exporting` ; ce que le format n'a pas du tout reste toujours visible.

use super::{BUTTON, DOTTED, WARNED, dot, dotted, framed_with};
use crate::importing::into_view;
use crate::theme::Palette;
use crate::widgets::{Button, Look};
use eframe::egui::{Ui, vec2};
use kyf_app::exporting::{Made, texts};

/// Lignes montrées avant d'ouvrir la suite.
const FIRST: usize = 4;

/// Si l'avertissement montre tout.
#[derive(Default)]
pub struct Fold {
    is_open: bool,
    /// Il vient de s'ouvrir ou de se refermer : le clavier reste à son bouton, qui a bougé.
    calls: bool,
}

/// Ce qui change dans ce format, puis ce qu'il ne porte pas. `warns` : avec le triangle.
pub fn told(ui: &mut Ui, palette: &Palette, made: &Made, warns: bool, fold: &mut Fold) {
    // Un titre qui annonce des changements en a au moins un dessous.
    if made.changes.is_empty() && made.lacks.is_none() {
        return;
    }
    let indent = if warns { WARNED } else { 0.0 };
    let first = FIRST - usize::from(made.lacks.is_some());
    let others = made.changes.len().saturating_sub(first);
    let shown = if fold.is_open {
        made.changes.len()
    } else {
        made.changes.len().min(first)
    };
    framed_with(ui, palette, texts::change(made.wish.format), warns, |ui| {
        dotted(ui, palette, &made.changes[..shown], indent);
        if let Some(lacks) = &made.lacks {
            let node = dot(ui, palette, (&lacks.line, &lacks.whole), indent);
            // La liste entière, au survol ; le lecteur d'écran la lit toujours.
            if lacks.line != lacks.whole {
                node.on_hover_text(&lacks.whole);
            }
        }
        if others == 0 {
            return;
        }
        let text = if fold.is_open {
            texts::FEWER.to_owned()
        } else {
            texts::more(others)
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 3.0);
            ui.add_space(indent + DOTTED - BUTTON);
            let button = Button::text(&text, Look::Bare).small();
            // La flèche dit qu'il y a une suite.
            let button = if fold.is_open { button } else { button.opens_list() };
            let button = button.show(ui, palette);
            if std::mem::take(&mut fold.calls) {
                button.request_focus();
            }
            into_view(&button);
            if button.clicked() {
                (fold.is_open, fold.calls) = (!fold.is_open, true);
                ui.ctx().request_repaint();
            }
        });
    });
}
