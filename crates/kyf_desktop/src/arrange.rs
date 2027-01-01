//! Le menu « Réorganiser » (planche 2I) : remettre le schéma en ordre, avec un aperçu, puis aligner et espacer les équipements choisis. Ces
//! trois dernières lignes sont aussi au clic droit.

use crate::bar::Ask;
use crate::sheet::{Sheet, said};
use crate::theme::Palette;
use crate::widgets::{Glyph, Line, menu_rule, menu_title};
use eframe::egui::{Context, Id, Response, Ui, accesskit::Role};
use kyf_app::Arrange;
use kyf_app::arrange::{self as words, LINES};
use kyf_app::session::Session;
use kyf_app::tidy;

fn sheet() -> Sheet {
    Sheet {
        id: Id::unique("Réorganiser le plan"),
        name: words::NAME,
        width: 294.0,
    }
}

/// Vrai si le menu est ouvert.
pub fn is_open(ctx: &Context) -> bool {
    sheet().is_open(ctx)
}

/// Le menu, sur son bouton. Rend ce qui est demandé.
pub fn menu(button: &Response, palette: &Palette, session: &Session) -> Option<Ask> {
    sheet().on(button, palette, |ui, width| content(ui, palette, session, width))?
}

/// Le même, par « ··· » : voir [`Sheet::low`].
pub fn low(
    ui: &Ui,
    button: &Response,
    palette: &Palette,
    session: &Session,
    opens: Option<bool>,
) -> Option<Ask> {
    sheet().low(ui, button, palette, opens, |ui, width| {
        content(ui, palette, session, width)
    })?
}

fn content(ui: &mut Ui, palette: &Palette, session: &Session, width: f32) -> Option<Ask> {
    let takes = sheet().takes(ui);
    let (devices, changes) = (words::devices(session, session.selection()), session.changes());
    menu_title(ui, palette, &tidy::title(session, devices), width);
    let mut picked = None;
    for (rank, (how, name, does)) in tidy::LINES.into_iter().enumerate() {
        let line = Line::new(Role::MenuItem, name, width).under(does);
        let response = show(ui, palette, line, tidy::why(session));
        if response.clicked() {
            picked = Some(Ask::Tidy(how));
        }
        if takes && rank == 0 {
            response.request_focus();
        }
    }
    menu_rule(ui, palette, width);
    for (how, name) in LINES {
        let line = Line::new(Role::MenuItem, name, width).with(glyph(how));
        if show(ui, palette, line, words::why(how, devices, changes)).clicked() {
            picked = Some(Ask::Arrange(how));
        }
    }
    // Ce qui manque à la dernière ligne manque aux autres, ou à elle seule.
    if let Some(why) = words::why(Arrange::Spread, devices, changes) {
        said(ui, palette, why, width, (!changes).then_some(Glyph::Lock));
    }
    picked
}

/// Les mêmes lignes dans le menu du clic droit, pour tant d'équipements.
pub fn lines(
    ui: &mut Ui,
    palette: &Palette,
    (devices, changes): (usize, bool),
    width: f32,
) -> Option<Arrange> {
    let mut picked = None;
    for (how, name) in LINES {
        let line = Line::new(Role::MenuItem, name, width).beside();
        if show(ui, palette, line, words::why(how, devices, changes)).clicked() {
            picked = Some(how);
        }
    }
    picked
}

/// Une ligne, grisée si elle ne sert pas.
fn show<'a>(ui: &mut Ui, palette: &Palette, line: Line<'a>, why: Option<&'a str>) -> Response {
    match why {
        Some(why) => line.because(why).show(ui, palette),
        None => line.show(ui, palette),
    }
}

fn glyph(how: Arrange) -> Glyph {
    match how {
        Arrange::Row => Glyph::AlignRow,
        Arrange::Column => Glyph::AlignColumn,
        Arrange::Spread => Glyph::Spread,
    }
}
