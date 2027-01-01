//! Les lignes de la page : un nom, une phrase, et ce qui se règle à droite. En colonne étroite, ce qui est large passe sous le nom.

use super::{Ask, See};
use crate::bar::drop_down;
use crate::display::walk;
use crate::home::into_view;
use crate::theme::{Palette, RADIUS_TOUCH, SMALL, TEXT, regular, strong, written};
use crate::widgets::{Button, Glyph, HEIGHT, Line, Look, SMALL_HEIGHT, clip_node, focus_ring};
use eframe::egui::{
    self, Align2, FontId, Frame, Galley, Margin, Rect, Response, Sense, Stroke, StrokeKind, Ui, UiBuilder,
    WidgetInfo, accesskit::Role, pos2, text::LayoutJob, vec2,
};
use kyf_app::display::{Level, SHAPES};
use kyf_app::exporting::mask::Hidden;
use kyf_app::settings::page::{self, KeyLine, Row, words};
use kyf_app::settings::{ALL_KEPT, Change, KEPT_VERSIONS, Motion, TEXT_SIZES, Theme};
use kyf_scene::font::Face;
use kyf_scene::theme::Theme as Scene;
use std::sync::Arc;

/// À gauche et à droite dans un bloc, puis au-dessus et au-dessous d'une ligne.
const PAD: (f32, f32) = (18.0, 11.0);
/// En dessous de cette largeur, ce qui est large passe sous le nom.
const STACKS: f32 = 484.0;
/// Entre le texte et ce qui se règle, à côté puis dessous. Entre deux boutons.
const GAP: (f32, f32, f32) = (20.0, 9.0, 8.0);
/// Sous le nom.
const UNDER: f32 = 2.0;
/// Une bascule, et son carré.
const SWITCH: (egui::Vec2, f32) = (vec2(36.0, 20.0), 12.0);
/// Le côté d'une case, et ce qui la sépare de son nom.
const CHECK: (f32, f32) = (16.0, 8.0);
/// La largeur de la liste des versions gardées.
const LIST: f32 = 170.0;
/// Une touche : sa hauteur, sa marge, et l'écart entre deux.
const CAP: (f32, f32, f32) = (20.0, 6.0, 4.0);

/// Ce que l'on vient de faire sur une ligne.
pub enum Did {
    /// Ce que la page demande.
    Ask(Ask),
    /// Lire les licences.
    Read,
}

/// Un bloc.
pub fn block(ui: &mut Ui, palette: &Palette, content: impl FnOnce(&mut Ui)) {
    let margin = Margin {
        left: PAD.0 as i8,
        right: PAD.0 as i8,
        top: 2,
        bottom: 2,
    };
    Frame::new()
        .fill(palette.surface)
        .stroke(Stroke::new(1.0, palette.outline))
        .corner_radius(RADIUS_TOUCH)
        .inner_margin(margin)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui);
        });
}

/// Le filet entre deux lignes d'un bloc.
pub fn rule(ui: &mut Ui, palette: &Palette) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter()
        .hline(rect.x_range(), rect.center().y, Stroke::new(1.0, palette.rule));
}

/// Ce que dit une ligne.
struct Said<'a> {
    name: &'a str,
    text: &'a str,
    font: FontId,
    /// Devant le texte : ce qui ne va pas.
    warns: bool,
}

/// Met le texte en page, et rend la place de ce qui se règle. `size` : ce qu'il prend ; `stacks` : il passe sous le texte si la colonne est
/// étroite.
fn place(ui: &mut Ui, palette: &Palette, said: &Said<'_>, size: egui::Vec2, stacks: bool) -> Rect {
    let whole = ui.available_width();
    let is_stacked = stacks && whole < STACKS;
    let indent = if said.warns { 24.0 } else { 0.0 };
    let room = if is_stacked || size.x == 0.0 {
        whole
    } else {
        whole - size.x - GAP.0
    } - indent;
    let lay = |text: &str, font: FontId, color, breaks: bool| {
        let mut job = LayoutJob::simple(text.to_owned(), font, color, room);
        job.wrap.break_anywhere = breaks;
        ui.painter().layout_job(job)
    };
    let is_path = said.font.family == written(Face::Mono, 1.0).family;
    let name = (!said.name.is_empty()).then(|| lay(said.name, strong(TEXT), palette.ink, false));
    let color = if said.warns { palette.ink } else { palette.second };
    let text = (!said.text.is_empty()).then(|| lay(said.text, said.font.clone(), color, is_path));
    let tall = |galley: &Option<Arc<Galley>>| galley.as_ref().map_or(0.0, |galley| galley.size().y);
    let between = if name.is_some() && text.is_some() {
        UNDER
    } else {
        0.0
    };
    let words = tall(&name) + between + tall(&text);
    let inner = if is_stacked {
        words + GAP.1 + size.y
    } else {
        words.max(size.y)
    };
    let (rect, _) = ui.allocate_exact_size(vec2(whole, (inner + 2.0 * PAD.1).round()), Sense::hover());
    let top = if is_stacked {
        rect.top() + PAD.1
    } else {
        (rect.center().y - words / 2.0).round()
    };
    let corner = pos2(rect.left() + indent, top);
    let node = Rect::from_min_size(corner, vec2(room, words));
    let node = ui.interact(node, ui.scope_id().with((said.name, said.text)), Sense::hover());
    let spoken = match (said.name, said.text) {
        (name, "") => name.to_owned(),
        ("", text) => text.to_owned(),
        (name, text) => format!("{name}. {text}"),
    };
    node.widget_info(|| WidgetInfo::labeled(Role::Label, true, &spoken));
    clip_node(ui, &node);
    if said.warns {
        let at = pos2(rect.left() + 8.0, corner.y + 8.5);
        Glyph::Warning.paint(ui.painter(), at, palette.warning);
    }
    let below = corner + vec2(0.0, tall(&name) + between);
    for (galley, at) in [(name, corner), (text, below)] {
        if let Some(galley) = galley {
            ui.painter().galley(at, galley, palette.ink);
        }
    }
    if is_stacked {
        let top = rect.bottom() - PAD.1 - size.y;
        Rect::from_min_size(pos2(rect.left(), top), vec2(whole, size.y))
    } else {
        let corner = pos2(rect.right() - size.x, (rect.center().y - size.y / 2.0).round());
        Rect::from_min_size(corner, size)
    }
}

/// Un groupe de choix, pour un lecteur d'écran.
fn group(ui: &mut Ui, rect: Rect, name: &str, role: Role) -> Ui {
    let builder = UiBuilder::new()
        .max_rect(rect)
        .id_salt(name)
        .accessibility_role(role)
        .accessibility_label(name);
    ui.new_child(builder)
}

/// Des boutons joints, un seul retenu. Gauche et droite vont de l'un à l'autre. Rend le rang du choix.
fn choice(
    ui: &mut Ui,
    palette: &Palette,
    said: &Said<'_>,
    names: &[String],
    own: Option<usize>,
) -> Option<usize> {
    let needs = joined_widths(ui, names).iter().sum();
    let rect = place(ui, palette, said, vec2(needs, SMALL_HEIGHT), true);
    joined(ui, palette, rect, said.name, names, own, false)
}

/// La largeur que prend chacun de ces boutons joints.
pub fn joined_widths(ui: &Ui, names: &[String]) -> Vec<f32> {
    let wide = |name: &String| {
        let bold = ui
            .painter()
            .layout_no_wrap(name.clone(), strong(TEXT), egui::Color32::PLACEHOLDER);
        (bold.size().x + 22.0).ceil()
    };
    names.iter().map(wide).collect()
}

/// Les mêmes, à cette place. `is_entered` : celui qui est retenu prend le clavier.
pub fn joined(
    ui: &mut Ui,
    palette: &Palette,
    rect: Rect,
    name: &str,
    names: &[String],
    own: Option<usize>,
    is_entered: bool,
) -> Option<usize> {
    let widths = joined_widths(ui, names);
    // Dessous, ils se partagent la largeur, chacun selon son texte.
    let more = (rect.width() - widths.iter().sum::<f32>()) / names.len() as f32;
    let mut group = group(ui, rect, name, Role::RadioGroup);
    let ui = &mut group;
    let (mut picked, mut all, mut left) = (None, Vec::new(), rect.left());
    for (rank, (name, width)) in names.iter().zip(widths).enumerate() {
        let place = Rect::from_min_size(pos2(left, rect.top()), vec2(width + more, rect.height()));
        left = place.right();
        let response = ui.interact(place, ui.scope_id().with(rank), Sense::click());
        let is_on = own == Some(rank);
        response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, is_on, name));
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_position_in_set(rank);
            node.set_size_of_set(names.len());
        });
        clip_node(ui, &response);
        into_view(&response);
        if response.clicked() && !is_on {
            picked = Some(rank);
        }
        if is_on && is_entered {
            response.request_focus();
        }
        let is_lit = is_on || response.hovered();
        // En contraste élevé, le fond blanc dit ce qui est retenu : le survol se contente d'un tour.
        let is_ringed = is_lit && !is_on && palette.scene == Scene::Contrast;
        let (fill, ink) = if is_lit && !is_ringed {
            (palette.active, palette.on_active)
        } else {
            (palette.field, palette.ink)
        };
        ui.painter().rect_filled(place, 0, fill);
        if is_ringed {
            let line = Stroke::new(1.0, palette.ink);
            ui.painter()
                .rect_stroke(place.shrink(3.0), 0, line, StrokeKind::Inside);
        }
        let font = if is_on { strong(TEXT) } else { regular(TEXT) };
        ui.painter()
            .text(place.center(), Align2::CENTER_CENTER, name, font, ink);
        if is_on {
            let mark = place.with_min_y(place.bottom() - 2.0);
            ui.painter().rect_filled(mark, 0, palette.ink);
        }
        all.push((response, place));
    }
    let line = Stroke::new(1.0, palette.border);
    for (_, place) in all.iter().skip(1) {
        ui.painter()
            .vline(place.left().round() + 0.5, place.y_range(), line);
    }
    ui.painter()
        .rect_stroke(rect, RADIUS_TOUCH, line, StrokeKind::Inside);
    for (response, place) in &all {
        focus_ring(ui, response, *place, palette);
    }
    walk(ui, &all);
    picked
}

/// Une bascule : pleine et à droite, allumée. Rend son nouvel état.
fn switch(ui: &mut Ui, palette: &Palette, said: &Said<'_>, is_on: bool) -> Option<bool> {
    let rect = place(ui, palette, said, SWITCH.0, false);
    let id = ui.scope_id().with((said.name, "bascule"));
    let response = ui.interact(rect.expand2(vec2(6.0, 8.0)), id, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Switch, true, is_on, said.name));
    clip_node(ui, &response);
    into_view(&response);
    let edge = if is_on || response.hovered() {
        palette.ink
    } else {
        palette.border
    };
    let (fill, knob) = if is_on {
        (palette.ink, palette.on_ink)
    } else {
        (palette.field, edge)
    };
    let wide = if response.hovered() && !is_on { 2.0 } else { 1.0 };
    let line = Stroke::new(wide, edge);
    ui.painter()
        .rect(rect, RADIUS_TOUCH, fill, line, StrokeKind::Inside);
    let from = if is_on {
        rect.right() - 4.0 - SWITCH.1
    } else {
        rect.left() + 4.0
    };
    let square = Rect::from_min_size(pos2(from, rect.top() + 4.0), vec2(SWITCH.1, SWITCH.1));
    ui.painter().rect_filled(square, 0, knob);
    focus_ring(ui, &response, rect, palette);
    response.clicked().then_some(!is_on)
}

/// Un état qui ne se change pas ici, dans un cadre.
fn state(ui: &mut Ui, palette: &Palette, said: &Said<'_>, text: &str, is_checked: bool) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), regular(SMALL), palette.ink);
    let mark = if is_checked { 18.0 } else { 0.0 };
    let size = vec2((galley.size().x + mark + 16.0).ceil(), 22.0);
    let rect = place(ui, palette, said, size, false);
    let node = ui.interact(rect, ui.scope_id().with((said.name, "état")), Sense::hover());
    node.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    clip_node(ui, &node);
    let line = Stroke::new(1.0, palette.border);
    ui.painter()
        .rect_stroke(rect, RADIUS_TOUCH, line, StrokeKind::Inside);
    if is_checked {
        let at = pos2(rect.left() + 15.0, rect.center().y);
        Glyph::Check.paint_in(ui.painter(), at, 14.0, palette.ink);
    }
    let at = pos2(rect.left() + 8.0 + mark, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(at, galley, palette.ink);
}

/// Des boutons. Dessous, ils se partagent la largeur. Rend celui que l'on presse.
fn buttons(ui: &mut Ui, palette: &Palette, said: &Said<'_>, all: Vec<Button<'_>>) -> Option<usize> {
    let widths: Vec<f32> = all.iter().map(|button| button.needs(ui)).collect();
    let needs = widths.iter().sum::<f32>() + GAP.2 * (all.len().max(1) - 1) as f32;
    let rect = place(ui, palette, said, vec2(needs, HEIGHT), true);
    let more = (rect.width() - needs) / all.len().max(1) as f32;
    let (mut pressed, mut left) = (None, rect.left());
    for (rank, (button, width)) in all.into_iter().zip(widths).enumerate() {
        let place = Rect::from_min_size(pos2(left, rect.top()), vec2(width + more, HEIGHT));
        left = place.right() + GAP.2;
        let builder = UiBuilder::new().max_rect(place).id_salt((said.name, rank));
        let mut child = ui.new_child(builder);
        let response = button.width(place.width()).show(&mut child, palette);
        clip_node(&child, &response);
        into_view(&response);
        if response.clicked() {
            pressed = Some(rank);
        }
    }
    pressed
}

/// Des cases à cocher, côte à côte. Rend le rang de celle que l'on presse.
fn checks(ui: &mut Ui, palette: &Palette, said: &Said<'_>, all: &[(&str, bool)]) -> Option<usize> {
    let wide = |(name, _): &(&str, bool)| {
        let name = ui
            .painter()
            .layout_no_wrap((*name).to_owned(), regular(TEXT), palette.ink);
        check_width(&name)
    };
    let needs = all.iter().map(wide).sum::<f32>() + GAP.0 * (all.len().max(1) - 1) as f32;
    let rect = place(ui, palette, said, vec2(needs, 24.0), true);
    ticks(ui, palette, rect, said.name, all)
}

/// Une case et son nom.
fn check_width(name: &Galley) -> f32 {
    (CHECK.0 + CHECK.1 + name.size().x).ceil()
}

/// Les mêmes, à cette place.
pub fn ticks(ui: &mut Ui, palette: &Palette, rect: Rect, name: &str, all: &[(&str, bool)]) -> Option<usize> {
    let names: Vec<Arc<Galley>> = all
        .iter()
        .map(|(name, _)| {
            ui.painter()
                .layout_no_wrap((*name).to_owned(), regular(TEXT), palette.ink)
        })
        .collect();
    let mut group = group(ui, rect, name, Role::Group);
    let ui = &mut group;
    let (mut pressed, mut left) = (None, rect.left());
    for (rank, (name, (text, is_on))) in names.into_iter().zip(all).enumerate() {
        let place = Rect::from_min_size(pos2(left, rect.top()), vec2(check_width(&name), rect.height()));
        left = place.right() + GAP.0;
        let response = ui.interact(place, ui.scope_id().with(rank), Sense::click());
        response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, *is_on, *text));
        clip_node(ui, &response);
        into_view(&response);
        if response.clicked() {
            pressed = Some(rank);
        }
        let square = Rect::from_center_size(
            pos2(place.left() + CHECK.0 / 2.0, place.center().y),
            vec2(CHECK.0, CHECK.0),
        );
        let fill = if *is_on { palette.ink } else { palette.field };
        let line = if response.hovered() {
            Stroke::new(2.0, palette.ink)
        } else {
            Stroke::new(1.0, if *is_on { palette.ink } else { palette.border })
        };
        ui.painter()
            .rect(square, RADIUS_TOUCH, fill, line, StrokeKind::Inside);
        if *is_on {
            Glyph::Check.paint_in(ui.painter(), square.center(), CHECK.0 - 2.0, palette.on_ink);
        }
        let at = pos2(square.right() + CHECK.1, place.center().y - name.size().y / 2.0);
        ui.painter().galley(at, name, palette.ink);
        focus_ring(ui, &response, place.expand2(vec2(2.0, 0.0)), palette);
    }
    pressed
}

/// La liste qui s'ouvre pour choisir combien de versions se gardent.
fn kept(ui: &mut Ui, palette: &Palette, said: &Said<'_>, own: usize) -> Option<usize> {
    let rect = place(ui, palette, said, vec2(LIST, HEIGHT), true);
    let text = page::kept(own);
    let name = format!("{}\u{a0}: {text}", said.name);
    let mut child = ui.new_child(UiBuilder::new().max_rect(rect).id_salt(said.name));
    let button = Button::text(&name, Look::Framed).shows(&text).opens_list();
    let button = button.width(rect.width()).show(&mut child, palette);
    clip_node(&child, &button);
    into_view(&button);
    let mut picked = None;
    drop_down(&button, palette, said.name, |ui| {
        for count in KEPT_VERSIONS {
            let text = page::kept(count);
            let line = Line::new(Role::MenuItemRadio, &text, rect.width());
            if line.on(count == own).show(ui, palette).clicked() && count != own {
                picked = Some(count);
            }
        }
    });
    picked
}

/// Une phrase qui dit ce qui ne va pas, sous une ligne.
fn warning(text: &str) -> Said<'_> {
    Said {
        name: "",
        text,
        font: regular(SMALL),
        warns: true,
    }
}

/// Pose cette ligne, et dit ce que l'on vient d'y faire. Dessous, si le disque refuse ce choix.
pub fn show(ui: &mut Ui, palette: &Palette, see: &See<'_>, row: Row) -> Option<Did> {
    let did = line(ui, palette, see, row);
    if see.unsaved.contains(&row) {
        place(ui, palette, &warning(page::UNSAVED), egui::Vec2::ZERO, false);
    }
    did
}

fn line(ui: &mut Ui, palette: &Palette, see: &See<'_>, row: Row) -> Option<Did> {
    let own = see.settings;
    let said = |text| Said {
        name: row.name(),
        text,
        font: regular(SMALL),
        warns: false,
    };
    let usual = said(row.text());
    let owned = |all: &[&str]| all.iter().map(|one| (*one).to_owned()).collect::<Vec<_>>();
    let set = |change| Some(Did::Ask(Ask::Set(change)));
    match row {
        Row::Theme => {
            let all = [Theme::System, Theme::Light, Theme::Dark];
            let at = all.iter().position(|one| *one == own.theme);
            let picked = choice(ui, palette, &usual, &owned(&words::THEMES), at)?;
            set(Change::Theme(all[picked]))
        }
        Row::Contrast => {
            let text = words::CONTRAST[usize::from(see.has_contrast)];
            state(ui, palette, &usual, text, false);
            None
        }
        Row::TextSize => {
            let names = TEXT_SIZES.map(page::text_size);
            let at = TEXT_SIZES.iter().position(|one| *one == own.text_size);
            let small = page::smaller(own.text_size, see.fitting);
            let text = if see.fitting == own.text_size {
                row.text()
            } else {
                &small
            };
            let picked = choice(ui, palette, &said(text), &names, at)?;
            set(Change::TextSize(TEXT_SIZES[picked]))
        }
        Row::Motion => {
            let all = [Motion::All, Motion::Essential, Motion::Still];
            let at = all.iter().position(|one| *one == own.motion);
            let picked = choice(ui, palette, &usual, &owned(&words::MOTIONS), at)?;
            set(Change::Motion(all[picked]))
        }
        Row::Grid => set(Change::Grid(switch(ui, palette, &usual, own.has_grid)?)),
        Row::Snap => set(Change::Snap(switch(ui, palette, &usual, own.snaps)?)),
        Row::Shape => {
            let at = SHAPES.iter().position(|(one, _)| *one == own.look.shape);
            let names = SHAPES.map(|(_, name)| name.to_owned());
            let picked = choice(ui, palette, &usual, &names, at)?;
            set(Change::Shape(SHAPES[picked].0))
        }
        Row::Level => {
            let at = Level::ALL.iter().position(|one| *one == own.look.level);
            let names = Level::ALL.map(|one| one.name().to_owned());
            let picked = choice(ui, palette, &usual, &names, at)?;
            set(Change::Level(Level::ALL[picked]))
        }
        Row::Folder => {
            let folder = own.folder.as_ref().map(|folder| folder.display().to_string());
            let said = Said {
                text: folder.as_deref().unwrap_or(words::USUAL_FOLDER),
                font: written(Face::Mono, SMALL),
                ..usual
            };
            let mut all = vec![Button::text(words::CHANGE, Look::Framed)];
            if folder.is_some() {
                all.insert(0, Button::text(words::USUAL, Look::Framed).tip(words::USUAL_TIP));
            }
            let is_last = buttons(ui, palette, &said, all)? == usize::from(folder.is_some());
            if is_last {
                Some(Did::Ask(Ask::Folder))
            } else {
                set(Change::Folder(None))
            }
        }
        Row::Kept => {
            let picked = kept(ui, palette, &usual, own.kept_versions);
            if own.kept_versions == ALL_KEPT {
                let lost = warning(page::KEPT_LOST);
                place(ui, palette, &lost, egui::Vec2::ZERO, false);
            }
            set(Change::KeptVersions(picked?))
        }
        Row::Draft => {
            state(ui, palette, &usual, words::ACTIVE, true);
            None
        }
        Row::Room => {
            let text = page::room(see.weight);
            let button = Button::text(words::ERASE, Look::Framed);
            let button = match see.weight {
                Some(weight) if weight.spare > 0 => button,
                Some(_) => button.because(ui, words::NO_SPARE),
                None => button.enabled(false),
            };
            buttons(ui, palette, &said(&text), vec![button])?;
            see.weight
                .filter(|weight| weight.spare > 0)
                .map(|weight| Did::Ask(Ask::Erase(weight)))
        }
        Row::Hidden => {
            let all = [
                (words::HIDDEN[0], own.hidden.addresses),
                (words::HIDDEN[1], own.hidden.names),
            ];
            let picked = checks(ui, palette, &usual, &all);
            let Hidden { names, addresses } = own.hidden;
            if !own.is_hidden_lost {
                // Rien que la case pressée : une autre fenêtre a pu changer l'autre.
                return set(match picked? {
                    0 => Change::Addresses(!addresses),
                    _ => Change::Names(!names),
                });
            }
            let keep = Button::text(words::KEEP_SO, Look::Framed);
            let keeps = buttons(ui, palette, &warning(page::LOST), vec![keep]).is_some();
            let hidden = match picked {
                Some(0) => Hidden {
                    addresses: !addresses,
                    names,
                },
                Some(_) => Hidden {
                    names: !names,
                    addresses,
                },
                None if keeps => own.hidden,
                None => return None,
            };
            set(Change::Hidden(hidden))
        }
        Row::Version => {
            let text = page::version();
            let button = Button::text(words::COPY, Look::Framed).with(Glyph::Copy);
            buttons(ui, palette, &said(&text), vec![button])?;
            Some(Did::Ask(Ask::Copy))
        }
        Row::Licences => {
            buttons(ui, palette, &usual, vec![Button::text(words::READ, Look::Framed)])?;
            Some(Did::Read)
        }
        Row::Network => {
            place(ui, palette, &usual, egui::Vec2::ZERO, false);
            None
        }
    }
}

/// Les raccourcis, chacun avec ses touches.
pub fn keys(ui: &mut Ui, palette: &Palette, lines: &[KeyLine]) {
    block(ui, palette, |ui| {
        for (rank, line) in lines.iter().enumerate() {
            if rank > 0 {
                rule(ui, palette);
            }
            key_line(ui, palette, line);
        }
    });
}

/// Un morceau de ce qui s'écrit à droite d'un raccourci.
enum Part {
    Cap(Arc<Galley>),
    Arrow(Glyph),
    Or(Arc<Galley>),
}

impl Part {
    fn width(&self) -> f32 {
        match self {
            Self::Cap(galley) => (galley.size().x + 2.0 * CAP.1).ceil().max(CAP.0),
            Self::Arrow(_) => CAP.0,
            Self::Or(galley) => galley.size().x + 4.0,
        }
    }
}

fn key_line(ui: &mut Ui, palette: &Palette, line: &KeyLine) -> Response {
    let lay = |text: &str, color| {
        ui.painter()
            .layout_no_wrap(text.to_owned(), regular(SMALL), color)
    };
    let mut parts = Vec::new();
    for (rank, chord) in line.chords.iter().enumerate() {
        if rank > 0 {
            parts.push(Part::Or(lay(words::OR, palette.second)));
        }
        for cap in chord {
            // La police n'a pas toutes les flèches.
            parts.push(match cap.as_str() {
                "←" => Part::Arrow(Glyph::Left),
                "→" => Part::Arrow(Glyph::Right),
                "↑" => Part::Arrow(Glyph::Up),
                "↓" => Part::Arrow(Glyph::ArrowDown),
                text => Part::Cap(lay(text, palette.ink)),
            });
        }
    }
    let needs = parts.iter().map(|part| part.width() + CAP.2).sum::<f32>() - CAP.2;
    let whole = ui.available_width();
    // Trop de touches pour la place : elles passent dessous.
    let is_stacked = whole - needs - GAP.0 < 130.0;
    let room = if is_stacked { whole } else { whole - needs - GAP.0 };
    let name = ui
        .painter()
        .layout(line.name.to_owned(), regular(TEXT), palette.ink, room);
    let words = name.size().y;
    let inner = if is_stacked {
        words + 5.0 + CAP.0
    } else {
        words.max(CAP.0)
    };
    let (rect, node) = ui.allocate_exact_size(vec2(whole, (inner + 15.0).round()), Sense::hover());
    node.widget_info(|| WidgetInfo::labeled(Role::Label, true, format!("{}. {}", line.name, line.spoken())));
    clip_node(ui, &node);
    let top = if is_stacked {
        rect.top() + 7.5
    } else {
        rect.center().y - words / 2.0
    };
    ui.painter()
        .galley(pos2(rect.left(), top.round()), name, palette.ink);
    let (mut left, middle) = if is_stacked {
        (rect.left(), rect.bottom() - 7.5 - CAP.0 / 2.0)
    } else {
        (rect.right() - needs, rect.center().y)
    };
    let painter = ui.painter();
    for part in parts {
        let place = Rect::from_min_size(
            pos2(left, (middle - CAP.0 / 2.0).round()),
            vec2(part.width(), CAP.0),
        );
        left = place.right() + CAP.2;
        if !matches!(part, Part::Or(_)) {
            let edge = Stroke::new(1.0, palette.border);
            painter.rect(place, RADIUS_TOUCH, palette.field, edge, StrokeKind::Inside);
        }
        match part {
            Part::Arrow(glyph) => glyph.paint_in(painter, place.center(), 12.0, palette.ink),
            Part::Cap(galley) | Part::Or(galley) => {
                let at = place.center() - galley.size() / 2.0;
                painter.galley(at, galley, palette.ink);
            }
        }
    }
    node
}
