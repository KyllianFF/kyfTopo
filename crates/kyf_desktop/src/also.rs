//! « Montrer aussi sur… » (planche 2K) : les pages où ce qui est choisi peut aussi se voir. À côté du menu d'où il vient, ou à sa place
//! dans une petite fenêtre.

use crate::bar::{EDGE, MEDIUM};
use crate::theme::Palette;
use crate::widgets::{Glyph, Line, menu_rule, scroll_edge, scroll_style};
use eframe::egui::{
    AreaState, Context, Id, PopupCloseBehavior, Pos2, ScrollArea, Style, Ui, UiKind,
    accesskit::Role,
    containers::menu::{MenuConfig, MenuState, SubMenu},
    pos2,
};
use kyf_app::model::{MAX_PAGES, ObjectId};
use kyf_app::page_name;
use kyf_app::page_texts as texts;
use kyf_app::session::Session;
use kyf_ui::echo;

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

/// Où se retient que la liste a pris la place de ce menu, et sa hauteur : à l'image près, pour qu'un menu rouvert montre ses lignes.
fn inside_id(menu: Id) -> Id {
    menu.with("Montrer aussi sur")
}

/// La dernière hauteur de la liste, si elle a pris la place de ce menu.
fn inside_height(ctx: &Context, menu: Id) -> Option<f32> {
    let last: Option<(u64, f32)> = ctx.data(|data| data.get_temp(inside_id(menu)));
    let last = last.filter(|(last, _)| last + 1 >= ctx.cumulative_pass_nr());
    last.map(|(_, height)| height)
}

/// Retient que la liste est à la place de ce menu.
fn stay_inside(ctx: &Context, menu: Id, height: f32) {
    let now = (ctx.cumulative_pass_nr(), height);
    ctx.data_mut(|data| data.insert_temp(inside_id(menu), now));
}

/// Où poser ce menu, ouvert en `at`. La liste qui prend sa place n'a pas sa hauteur : elle remonte, sans toucher le bas de la fenêtre.
pub fn held(ctx: &Context, menu: Id, at: Pos2) -> Pos2 {
    let size = AreaState::load(ctx, menu).and_then(|area| area.size);
    let Some(size) = size.filter(|_| inside_height(ctx, menu).is_some()) else {
        return at;
    };
    let (all, room) = (ctx.content_rect(), ctx.content_rect().shrink(EDGE));
    let low = at.y + size.y;
    // Trop bas, egui le pose au-dessus s'il y tient.
    let is_above = low > all.bottom() && at.y - size.y >= room.top();
    if low <= room.bottom() || is_above {
        at
    } else {
        pos2(at.x, (room.bottom() - size.y).max(room.top()))
    }
}

/// La liste à la place du menu. `None` : c'est au menu de se montrer.
pub fn inside(
    ui: &mut Ui,
    palette: &Palette,
    session: &Session,
    target: &[ObjectId],
    width: f32,
) -> Option<Option<Page>> {
    let menu = ui.layer_id().id;
    let before = inside_height(ui.ctx(), menu);
    // Le menu et la liste sont la même couche : le second clic d'un double sur sa ligne n'ajoute pas de page.
    echo::shows(ui.ctx(), menu, before.map(|_| inside_id(menu)));
    let before = before?;
    let back = Line::new(Role::MenuItem, texts::ALSO, width)
        .with(Glyph::Back)
        .stays();
    let leaves = back.show(ui, palette).clicked();
    menu_rule(ui, palette, width);
    let picked = pages(ui, palette, session, target, width);
    let height = ui.min_rect().height();
    if leaves {
        ui.data_mut(|data| data.remove::<(u64, f32)>(inside_id(menu)));
    } else {
        stay_inside(ui.ctx(), menu, height);
        if (height - before).abs() > 0.5 {
            // Sa place dépend de sa hauteur : voir [`held`].
            ui.ctx().request_discard("la liste des pages change de hauteur");
            ui.ctx().request_repaint();
        }
    }
    Some(picked)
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
            stay_inside(ui.ctx(), ui.layer_id().id, 0.0);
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
    let shown = SubMenu::new().config(config).show(ui, &response, |ui| {
        // egui ne lui donne pas de nom : c'est celui de sa ligne.
        let menu = ui.stack().iter().find(|above| above.kind() == Some(UiKind::Menu));
        if let Some(menu) = menu {
            ui.ctx()
                .accesskit_node_builder(menu.unique_id, |node| node.set_label(texts::ALSO));
        }
        pages(ui, palette, session, target, WIDTH)
    });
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
