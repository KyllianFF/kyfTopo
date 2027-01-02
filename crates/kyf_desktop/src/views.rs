//! Le menu des vues (planche 2P) : tout le plan, ou un VLAN que l'on suit. Choisir une vue ne change ni le schéma ni son fichier.

use crate::band::pill;
use crate::bar::{Ask, EDGE, FOOTER};
use crate::sheet::{Sheet, said};
use crate::strip::HEIGHT as TABS;
use crate::theme::{Palette, RADIUS_TOUCH, SMALL, TEXT, regular, strong};
use crate::widgets::{
    Field, Glyph, HEIGHT, Line, MOST_SEARCHED, clip_node, faint, focus_ring, menu_rule, menu_title,
    scroll_edge, scroll_style, written,
};
use eframe::egui::{
    Align2, Context, Id, Rect, Response, ScrollArea, Sense, Ui, WidgetInfo, accesskit::Role, pos2, vec2,
};
use kyf_app::details::OPEN_VLANS;
use kyf_app::following::{Known, beside, texts};
use kyf_app::model::VlanId;
use kyf_app::plan::Version;
use kyf_app::session::Session;
use std::sync::Arc;

/// Hauteur d'une ligne.
const ROW: f32 = 30.0;
/// Avant la coche, la place qu'elle a, et sa taille.
const MARK: (f32, f32, f32) = (8.0, 24.0, 16.0);
/// Entre la pastille, le nom et le compte.
const GAP: f32 = 10.0;
/// Le nom commence au même endroit sous une pastille de quatre chiffres.
const PILL: f32 = 42.0;
/// Autour du champ : le cadre du clavier y tient en entier.
const RING: f32 = 4.0;
/// À partir de tant de VLAN, on les cherche.
const SEARCHED: usize = 13;

/// Sous la liste : un filet et la dernière ligne.
const BELOW: f32 = 7.0 + ROW;

fn sheet() -> Sheet {
    Sheet {
        id: Id::unique("Vue du plan"),
        name: texts::VIEW,
        // Avec son cadre, 290.
        width: 280.0,
    }
}

/// Vrai si le menu est ouvert.
pub fn is_open(ctx: &Context) -> bool {
    sheet().is_open(ctx)
}

/// Les VLAN du schéma, comptés sur la page que l'on regarde. Ils ne se relisent que s'il a changé, ou que l'on va à une autre page.
pub fn known(ctx: &Context, session: &Session) -> Arc<Vec<Known>> {
    let id = Id::unique("VLAN du schéma");
    let version = (session.version(), session.page_mark());
    type Kept = ((Version, u32), Arc<Vec<Known>>);
    let kept = ctx.data(|data| data.get_temp::<Kept>(id));
    if let Some((_, known)) = kept.filter(|(own, _)| *own == version) {
        return known;
    }
    let known = Arc::new(session.vlans());
    ctx.data_mut(|data| data.insert_temp(id, (version, Arc::clone(&known))));
    known
}

/// Le menu, sur son bouton. `steps` : « VLAN précédent » et « VLAN suivant » y sont, faute de place dans le pied. Rend la vue choisie.
pub fn menu(button: &Response, palette: &Palette, session: &Session, steps: bool) -> Option<Ask> {
    sheet().on(button, palette, |ui, width| {
        content(ui, palette, session, steps, width)
    })?
}

fn content(ui: &mut Ui, palette: &Palette, session: &Session, steps: bool, width: f32) -> Option<Ask> {
    let (takes, arrives) = (sheet().takes(ui), arrives(ui));
    let (known, own) = (known(ui.ctx(), session), session.followed());
    let all = Row::physical(own.is_none()).show(ui, palette, width);
    let mut picked = all.clicked().then_some(Ask::Follow(None));
    if takes && own.is_none() {
        all.request_focus();
    }
    menu_rule(ui, palette, width);
    // Sous les noms : une ligne de menu laisse déjà 10 devant son texte.
    let indent = MARK.0 + MARK.1 - 10.0;
    if let Some(own) = own.filter(|_| steps) {
        for (name, is_back) in [(texts::PREVIOUS, true), (texts::NEXT, false)] {
            let other = beside(&known, own, is_back);
            let line = Line::new(Role::MenuItem, name, width).indent(indent);
            let line = if other.is_some() {
                line
            } else {
                line.because(texts::ALONE)
            };
            if line.show(ui, palette).clicked() && other.is_some() {
                picked = Some(Ask::Follow(other));
            }
        }
        menu_rule(ui, palette, width);
    }
    menu_title(ui, palette, texts::FOLLOW, width);
    if known.is_empty() {
        said(ui, palette, texts::NO_VLAN, width, None);
    } else {
        let text = search(ui, palette, known.len(), arrives, width);
        let found: Vec<&Known> = known.iter().filter(|vlan| vlan.is_found(&text)).collect();
        if found.is_empty() {
            said(ui, palette, texts::NOT_FOUND, width, None);
        }
        if let Some(vlan) = list(ui, palette, &found, own, (takes, arrives), width) {
            picked = Some(Ask::Follow(Some(vlan)));
        }
    }
    menu_rule(ui, palette, width);
    let line = Line::new(Role::MenuItem, OPEN_VLANS, width).indent(indent);
    if line.show(ui, palette).clicked() {
        picked = Some(Ask::Vlans);
    }
    if picked.is_some() {
        ui.close();
    }
    picked
}

/// Vrai à la première image du menu : egui vient de le mesurer, et il a sa place.
fn arrives(ui: &Ui) -> bool {
    if ui.is_sizing_pass() {
        return false;
    }
    let (id, pass) = (sheet().id.with("image"), ui.ctx().cumulative_pass_nr());
    let last = ui.data_mut(|data| std::mem::replace(data.get_temp_mut_or::<u64>(id, 0), pass));
    last + 1 < pass
}

/// Le champ, s'il y a beaucoup de VLAN. Rend ce qui s'y cherche. `arrives` : le menu s'ouvre, et rien n'y est tapé.
fn search(ui: &mut Ui, palette: &Palette, count: usize, arrives: bool, width: f32) -> String {
    let id = sheet().id.with("recherche");
    if count < SEARCHED {
        return String::new();
    }
    let typed = || ui.data(|data| data.get_temp::<String>(id)).unwrap_or_default();
    let mut text = if arrives || ui.is_sizing_pass() {
        String::new()
    } else {
        typed()
    };
    let (rect, _) = ui.allocate_exact_size(vec2(width, HEIGHT + 2.0 * RING), Sense::hover());
    let place = Rect::from_min_size(rect.min + vec2(RING, RING), vec2(width - 2.0 * RING, HEIGHT));
    Field::new(id, texts::SEARCH)
        .hint(texts::SEARCH)
        .most(MOST_SEARCHED)
        .room(32.0, 8.0)
        .arrives(arrives)
        .show(ui, palette, place, &mut text);
    // Le champ ramène le curseur à son bord : la liste part sous le cadre du clavier.
    ui.advance_cursor_after_rect(rect);
    if arrives {
        ui.memory_mut(|memory| memory.request_focus(id));
    }
    let glyph = pos2(place.left() + 18.0, place.center().y);
    Glyph::Search.paint(ui.painter(), glyph, palette.second);
    ui.data_mut(|data| data.insert_temp(id, text.clone()));
    text
}

/// Une ligne par VLAN. Rend celui que l'on choisit.
fn list(
    ui: &mut Ui,
    palette: &Palette,
    found: &[&Known],
    own: Option<VlanId>,
    (takes, arrives): (bool, bool),
    width: f32,
) -> Option<VlanId> {
    // Ce que laissent l'en-tête, le pied, et le reste du menu.
    let taken = TABS + FOOTER + 2.0 * EDGE + ui.min_rect().height() + BELOW;
    let most = (ui.ctx().content_rect().height() - taken).min((SEARCHED - 1) as f32 * ROW);
    let most = most.max(3.0 * ROW);
    let mut picked = None;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let tall = found.len() as f32 * ROW > most;
        let width = if tall { width - 12.0 } else { width };
        scroll_style(ui, palette, 6.0);
        let area = ScrollArea::vertical().max_height(most).min_scrolled_height(most);
        let shown = area.show(ui, |ui| {
            for (rank, vlan) in found.iter().enumerate() {
                let is_on = own == Some(vlan.number);
                let row = Row::of(vlan, is_on, (rank, found.len()));
                let response = row.show(ui, palette, width);
                if response.clicked() {
                    picked = Some(vlan.number);
                }
                if is_on && arrives {
                    response.scroll_to_me(Some(eframe::egui::Align::Center));
                }
                if takes && is_on {
                    response.request_focus();
                }
            }
        });
        if tall {
            scroll_edge(ui, palette, &shown);
        }
    });
    picked
}

/// Une vue.
struct Row<'a> {
    vlan: Option<&'a Known>,
    is_on: bool,
    /// Son rang, et combien il y en a. `None` : elle est seule.
    place: Option<(usize, usize)>,
}

impl<'a> Row<'a> {
    fn physical(is_on: bool) -> Self {
        Self {
            vlan: None,
            is_on,
            place: None,
        }
    }

    fn of(vlan: &'a Known, is_on: bool, place: (usize, usize)) -> Self {
        Self {
            vlan: Some(vlan),
            is_on,
            place: Some(place),
        }
    }

    fn show(self, ui: &mut Ui, palette: &Palette, width: f32) -> Response {
        // Un VLAN sans câble n'a rien à montrer.
        let is_enabled = self.vlan.is_none_or(Known::is_shown);
        let sense = if is_enabled {
            Sense::click()
        } else {
            Sense::focusable_noninteractive()
        };
        let (rect, response) = ui.allocate_exact_size(vec2(width, ROW), sense);
        let spoken = self.vlan.map_or_else(|| texts::PHYSICAL.to_owned(), Known::line);
        response.widget_info(|| WidgetInfo::selected(Role::MenuItemRadio, is_enabled, self.is_on, &spoken));
        if let Some((rank, count)) = self.place {
            ui.ctx().accesskit_node_builder(response.id, |node| {
                node.set_position_in_set(rank);
                node.set_size_of_set(count);
            });
        }
        clip_node(ui, &response);
        if response.gained_focus() {
            response.scroll_to_me(None);
        }
        if !ui.is_rect_visible(rect) {
            return response;
        }
        let is_lit = self.is_on || is_enabled && (response.hovered() || response.has_focus());
        let (ink, second) = match (is_lit, is_enabled) {
            (true, _) => (palette.on_active, palette.on_active),
            (false, true) => (palette.ink, palette.second),
            (false, false) => (faint(palette).0, faint(palette).0),
        };
        let painter = ui.painter();
        if is_lit {
            painter.rect_filled(rect, RADIUS_TOUCH, palette.active);
        }
        let left = rect.left() + MARK.0;
        if self.is_on {
            let at = pos2(left + MARK.2 / 2.0, rect.center().y);
            Glyph::Check.paint_in(painter, at, MARK.2, ink);
        }
        let font = if self.is_on { strong(TEXT) } else { regular(TEXT) };
        let mut left = left + MARK.1;
        let mut right = rect.right() - MARK.0;
        let mut name = texts::PHYSICAL;
        if let Some(vlan) = self.vlan {
            pill(ui, palette, pos2(left, rect.center().y), vlan);
            left += PILL + GAP;
            let note = vlan.note();
            let note = painter.text(
                pos2(right, rect.center().y),
                Align2::RIGHT_CENTER,
                note,
                regular(SMALL),
                second,
            );
            right = note.left() - GAP;
            name = vlan.shown_name();
        }
        let room = vec2(right - left, ROW);
        written(ui, name, font, ink, pos2(left, rect.top()), room);
        focus_ring(ui, &response, rect.shrink(1.0), palette);
        response
    }
}
