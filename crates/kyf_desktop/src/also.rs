//! « Montrer aussi sur… » (planche 2K) : les pages où ce qui est choisi peut aussi se voir. À côté du menu d'où il vient, ou à sa place
//! dans une petite fenêtre.

use crate::bar::MEDIUM;
use crate::theme::Palette;
use crate::widgets::{Glyph, Line, menu_rule, scroll_edge, scroll_style};
use eframe::egui::{
    Id, PopupCloseBehavior, ScrollArea, Style, Ui,
    accesskit::Role,
    containers::menu::{MenuConfig, MenuState, SubMenu},
};
use kyf_app::model::{MAX_PAGES, ObjectId};
use kyf_app::page_name;
use kyf_app::page_texts as texts;
use kyf_app::session::Session;

/// Largeur de la liste.
const WIDTH: f32 = 250.0;
/// Ce que la coche prend avant un nom.
const INDENT: f32 = 22.0;
/// Les lignes qui se voient, au plus : la liste défile ensuite.
const ROWS: f32 = 10.0;
const ROW: f32 = 30.0;

/// Une page : celle de ce rang, ou une neuve.
pub type Page = Option<usize>;

/// Vrai si la liste prend la place du menu : il n'y a pas de quoi la poser à côté. Le menu ne se ferme alors qu'à un choix.
pub fn is_small(ui: &Ui) -> bool {
    ui.ctx().content_rect().width() < MEDIUM
}

/// Quand un clic ferme un menu qui a cette ligne.
pub fn closes(ui: &Ui) -> PopupCloseBehavior {
    if is_small(ui) {
        PopupCloseBehavior::CloseOnClickOutside
    } else {
        PopupCloseBehavior::CloseOnClick
    }
}

/// Où se retient que la liste a pris la place de ce menu : à l'image près, pour qu'un menu rouvert montre ses lignes.
fn inside_id(ui: &Ui) -> Id {
    ui.layer_id().id.with("Montrer aussi sur")
}

/// La liste à la place du menu. `None` : c'est au menu de se montrer.
pub fn inside(
    ui: &mut Ui,
    palette: &Palette,
    session: &Session,
    target: &[ObjectId],
    width: f32,
) -> Option<Option<Page>> {
    let (id, pass) = (inside_id(ui), ui.ctx().cumulative_pass_nr());
    let last: Option<u64> = ui.data(|data| data.get_temp(id));
    last.filter(|last| last + 1 >= pass)?;
    ui.data_mut(|data| data.insert_temp(id, pass));
    let back = Line::new(Role::MenuItem, texts::ALSO, width)
        .with(Glyph::Back)
        .stays();
    if back.show(ui, palette).clicked() {
        ui.data_mut(|data| data.remove::<u64>(id));
    }
    menu_rule(ui, palette, width);
    Some(pages(ui, palette, session, target, width))
}

/// La ligne du menu, et la liste à côté. Rend la page voulue.
pub fn line(
    ui: &mut Ui,
    palette: &Palette,
    session: &Session,
    target: &[ObjectId],
    width: f32,
) -> Option<Page> {
    let line = Line::new(Role::MenuItem, texts::ALSO, width).leads();
    if is_small(ui) {
        if line.show(ui, palette).clicked() {
            let (id, pass) = (inside_id(ui), ui.ctx().cumulative_pass_nr());
            ui.data_mut(|data| data.insert_temp(id, pass));
            ui.ctx().request_repaint();
        }
        return None;
    }
    // Tant que la liste est ouverte, sa ligne reste marquée.
    let own = SubMenu::id_from_widget_id(ui.next_auto_id());
    let is_open = MenuState::from_ui(ui, |state, _| state.open_item == Some(own));
    let response = line.lit(is_open).show(ui, palette);
    let config = MenuConfig::new().submenu_gap(0.0).style(|style: &mut Style| {
        style.spacing.menu_margin = 4.0.into();
        style.spacing.item_spacing.y = 0.0;
    });
    let shown = SubMenu::new()
        .config(config)
        .show(ui, &response, |ui| pages(ui, palette, session, target, WIDTH));
    shown.and_then(|shown| shown.inner)
}

/// Les pages, dans l'ordre, puis une neuve. Celle que l'on regarde et celles où tout se voit déjà sont cochées et grisées.
fn pages(ui: &mut Ui, palette: &Palette, session: &Session, target: &[ObjectId], width: f32) -> Option<Page> {
    let document = session.document();
    let count = document.page_count();
    let devices: Vec<_> = target.iter().filter_map(|id| document.device(id)).collect();
    let mut picked = None;
    // Trop près du bas, la liste remonte : sa hauteur ne dépend que de la fenêtre.
    let room = ui.ctx().content_rect().height() - 5.0 * ROW;
    let most = ((room / ROW).floor() * ROW).clamp(3.0 * ROW, ROWS * ROW);
    let own = if count as f32 * ROW > most {
        width - 12.0
    } else {
        width
    };
    scroll_style(ui, palette, 6.0);
    let shown = ScrollArea::vertical().max_height(most).show(ui, |ui| {
        for page in 0..count {
            let name = page_name(document, page);
            let line = Line::new(Role::MenuItem, &name, own);
            let is_there = || {
                devices
                    .iter()
                    .all(|device| document.place_on(device, page).is_some())
            };
            let note = if page == session.page() {
                Some(texts::HERE)
            } else {
                is_there().then_some(texts::THERE)
            };
            let line = match note {
                Some(note) => line.with(Glyph::Check).note(note).enabled(false),
                None => line.indent(INDENT),
            };
            if line.show(ui, palette).clicked() && note.is_none() {
                picked = Some(Some(page));
            }
        }
    });
    scroll_edge(ui, palette, &shown);
    menu_rule(ui, palette, width);
    let line = Line::new(Role::MenuItem, texts::ONE_MORE, width).with(Glyph::Plus);
    let is_full = count >= MAX_PAGES;
    let line = if is_full {
        line.note(texts::FULL).enabled(false)
    } else {
        line
    };
    if line.show(ui, palette).clicked() && !is_full {
        picked = Some(None);
    }
    picked
}

/// Vrai si l'un de ces équipements est aussi sur une autre page : il peut quitter celle-ci, ou tout le schéma.
pub fn is_elsewhere(session: &Session, target: &[ObjectId]) -> bool {
    let document = session.document();
    let mut devices = target.iter().filter_map(|id| document.device(id));
    devices.any(|device| !device.elsewhere.is_empty())
}
