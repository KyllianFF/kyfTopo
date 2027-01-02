//! Le tableau des plages : une ligne par plage, ou deux en fenêtre étroite.

use super::rows::{About, BAR, Spot, ring, touch};
use super::{Ask, Enter, Panel, beside, part, rows_of, table_id};
use crate::band::{pill, pill_width};
use crate::theme::{Palette, SMALL, TEXT, regular, written as letters};
use crate::widgets::{Button, Glyph, written};
use eframe::egui::{
    self, Align2, Color32, FontId, Id, Rect, Sense, Shape, Stroke, Ui, WidgetInfo, accesskit::Role, pos2,
    vec2,
};
use kyf_app::addressing::{Addressing, Range, texts};
use kyf_scene::font::Face;
use std::sync::Arc;

/// Hauteur des titres des colonnes, filet compris, puis d'une ligne : sur une ligne, ou deux.
pub const HEAD: f32 = 30.0;
const ROW: (f32, f32) = (31.0, 48.0);
/// À gauche et à droite.
pub const PAD: f32 = 12.0;
/// Entre deux colonnes : au plus étroit, puis à l'aise.
const APART: (f32, f32) = (14.0, 24.0);
/// Le même, au moins, quand la place manque.
const TIGHT: f32 = 10.0;
/// Le nom : au moins, et ce qu'il peut prendre de plus.
const NAME: (f32, f32) = (96.0, 130.0);
/// Une plage ou une prochaine libre, au moins, quand la place manque.
const LEAST: f32 = 112.0;
/// Le bouton qui copie, et ce qu'il prend après l'adresse.
const COPY: (f32, f32) = (24.0, 28.0);
/// Le signe devant une alerte, et sa place.
const SIGN: (f32, f32) = (14.0, 19.0);
/// La pastille « ? ».
const UNKNOWN: egui::Vec2 = vec2(36.0, 20.0);

/// Où sont les colonnes, depuis le bord gauche. Les nombres sont alignés à droite : c'est leur bord droit.
#[derive(Clone, Copy)]
pub struct Columns {
    name: f32,
    range: f32,
    /// Elle s'en va la première quand la place manque : elle est aussi dans la plage ouverte.
    gateway: Option<f32>,
    taken: f32,
    free: f32,
    next: f32,
    check: f32,
    end: f32,
}

/// Les colonnes de ce tableau, à cette largeur et à cette densité.
pub type Kept = Option<(Arc<Addressing>, f32, f32, Columns)>;

pub fn mono() -> FontId {
    letters(Face::Mono, TEXT)
}

/// La largeur d'un texte d'une ligne.
pub fn breadth(ui: &Ui, text: &str, font: FontId) -> f32 {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER);
    galley.size().x
}

impl Columns {
    fn new(ui: &Ui, own: &Addressing, width: f32) -> Self {
        let digit = breadth(ui, "0000000000", mono()) / 10.0;
        let digits = |text: &str| text.chars().count() as f32 * digit;
        let mut widths = texts::COLUMNS.map(|name| breadth(ui, name, regular(SMALL)).ceil());
        let [pills, range, gateway, taken, free, next, check] = &mut widths;
        *pills = UNKNOWN.x;
        let mut told: Vec<String> = Vec::new();
        for one in &own.ranges {
            let is_six = one.subnet.is_six();
            let most = |width: &mut f32, text: &str| *width = width.max(digits(text).ceil());
            most(range, &one.subnet.to_string());
            most(gateway, &texts::gateway(one).0);
            most(taken, &texts::amount(one.content.taken.len() as u128, false));
            most(free, &texts::amount(one.content.free, is_six));
            let own_next = one
                .content
                .next()
                .map_or_else(|| texts::FULL.to_owned(), |next| next.to_string());
            most(next, &own_next);
            if let Some(vlan) = &one.vlan {
                *pills = pills.max(pill_width(ui, vlan));
            }
            told.extend(Some(texts::warnings(own, one).join(", ")).filter(|text| !text.is_empty()));
        }
        told.extend(texts::outside(own).map(|(_, text, _)| text));
        told.sort_unstable();
        told.dedup();
        for text in &told {
            *check = check.max((SIGN.1 + breadth(ui, text, regular(TEXT))).ceil());
        }
        *next += COPY.1;
        let [pills, mut range, gateway, taken, free, mut next, mut check] = widths;
        let name = PAD + pills + 8.0;
        // La barre de défilement ne touche pas le dernier mot.
        let end = width - PAD - BAR;
        let room = end - name - NAME.0;
        let needs = |gateway: Option<f32>, apart: f32| {
            let count = if gateway.is_some() { 6.0 } else { 5.0 };
            range + gateway.unwrap_or(0.0) + taken + free + next + check + count * apart
        };
        let gateway = Some(gateway).filter(|own| needs(Some(*own), APART.0) <= room);
        // Sans « Passerelle », les colonnes se serrent encore un peu plutôt que de couper une adresse.
        let least = if gateway.is_some() { APART.0 } else { TIGHT };
        let lacks = needs(gateway, least) - room;
        if lacks > 0.0 {
            // Deux adresses IPv6 dans une fenêtre étroite : elles se coupent, et la plage ouverte les dit en entier.
            // « À vérifier » ne se coupe qu'en dernier : rien d'autre n'y dit ce qui ne va pas.
            let mut lacks = lacks;
            for group in [vec![&mut range, &mut next], vec![&mut check]] {
                let spare: f32 = group.iter().map(|own| (**own - LEAST).max(0.0)).sum();
                let share = (lacks / spare.max(1.0)).clamp(0.0, 1.0);
                lacks -= spare * share;
                for own in group {
                    *own -= (*own - LEAST).max(0.0) * share;
                }
            }
        }
        let count = if gateway.is_some() { 6.0 } else { 5.0 };
        let needs = range + gateway.unwrap_or(0.0) + taken + free + next + check;
        let spare = (room - needs - count * least).max(0.0);
        // D'abord l'écart à l'aise, puis le nom, puis tout le monde.
        let apart = least + (spare / count).min(APART.1 - least);
        let spare = (spare - count * (apart - least)).max(0.0);
        let more = (spare * 0.6).min(NAME.1);
        let apart = apart + (spare - more) / count;
        let mut at = name + NAME.0 + more + apart;
        let mut place = |width: f32| {
            let left = at;
            at += width + apart;
            left.round()
        };
        Self {
            name,
            range: place(range),
            gateway: gateway.map(&mut place),
            taken: place(taken) + taken,
            free: place(free) + free,
            next: place(next),
            check: place(check),
            end,
        }
    }
}

/// Ce que font les lignes, une fois dessinées.
#[derive(Default)]
struct Done {
    opens: Option<usize>,
    copies: Option<std::net::IpAddr>,
    buttons: Vec<Id>,
}

impl Panel {
    /// Le tableau, à cette place : ses titres, puis ses lignes.
    pub(super) fn table(&mut self, ui: &mut Ui, palette: &Palette, rect: Rect, asks: &mut Vec<Ask>) {
        let (Some(own), Some(place)) = (self.shown.clone(), self.place) else {
            return;
        };
        let count = rows_of(&own);
        let density = ui.ctx().pixels_per_point();
        let is_kept = self.columns.as_ref().is_some_and(|(of, width, scale, _)| {
            Arc::ptr_eq(of, &own) && (*width, *scale) == (rect.width(), density)
        });
        if !is_kept {
            let columns = Columns::new(ui, &own, rect.width());
            self.columns = Some((Arc::clone(&own), rect.width(), density, columns));
        }
        let Some(columns) = self.columns.as_ref().map(|(.., columns)| *columns) else {
            return;
        };
        let body = if place.is_narrow {
            rect
        } else {
            titles(ui, palette, rect.with_max_y(rect.top() + HEAD), &columns);
            rect.with_min_y(rect.top() + HEAD)
        };
        let height = if place.is_narrow { ROW.1 } else { ROW.0 };
        let stamp = Arc::as_ptr(&own) as u64;
        self.table.suit(ui, (stamp, height, count), |_| height, |_| None);
        // Un menu ouvert pendant le calcul garde le clavier, jusqu'à ce qu'il se ferme.
        let waits = egui::Popup::is_any_open(ui.ctx());
        let enters = self
            .enters
            .take_if(|enter| *enter == Enter::Table && !waits)
            .is_some();
        let name = format!("{}, {}", texts::TITLE, texts::summary(&own));
        let about = About {
            id: table_id(),
            name: &name,
            current: Some(self.row),
            enters,
        };
        let (row, mut done) = (self.row, Done::default());
        // À côté de ses adresses, la ligne ouverte est retenue. Seule, rien ne l'est : le cadre du clavier suffit.
        let holds = place.has_side || ui.memory(|memory| memory.has_focus(table_id()));
        self.table
            .show(ui, palette, body, &about, &mut self.rings, |ui, spot| {
                let is_held = holds && spot.rank == row;
                if place.is_narrow {
                    narrow(ui, palette, (&own, count), spot, is_held, &mut done);
                } else {
                    wide(ui, palette, (&own, count), (spot, &columns), is_held, &mut done);
                }
                ring(ui, palette, spot);
            });
        self.own.extend(done.buttons);
        asks.extend(done.copies.map(Ask::Copy));
        if let Some(row) = done.opens {
            self.rings = false;
            self.enter(row);
            if place.has_side {
                // Ses adresses sont déjà là : le clavier reste au tableau.
                (self.enters, self.is_inside) = (Some(Enter::Table), false);
            }
        }
    }
}

/// Les titres des colonnes.
fn titles(ui: &mut Ui, palette: &Palette, rect: Rect, columns: &Columns) {
    let [vlan, range, gateway, taken, free, next, check] = texts::COLUMNS;
    let middle = rect.center().y - 0.5;
    let lefts = [
        (vlan, Some(PAD)),
        (range, Some(columns.range)),
        (gateway, columns.gateway),
        (next, Some(columns.next)),
        (check, Some(columns.check)),
    ];
    let (font, color) = (regular(SMALL), palette.second);
    for (name, at) in lefts {
        if let Some(at) = at {
            let at = pos2(rect.left() + at, middle);
            ui.painter()
                .text(at, Align2::LEFT_CENTER, name, font.clone(), color);
        }
    }
    for (name, at) in [(taken, columns.taken), (free, columns.free)] {
        beside(ui, name, font.clone(), color, pos2(rect.left() + at, middle));
    }
    let node = ui.interact(rect, ui.scope_id().with("colonnes"), Sense::hover());
    let spoken = format!("Colonnes : {}", texts::COLUMNS.join(", "));
    node.widget_info(|| WidgetInfo::labeled(Role::Label, true, &spoken));
    under(ui, palette, rect, true);
}

/// Le filet sous une ligne, plus net sous un titre.
pub fn under(ui: &Ui, palette: &Palette, rect: Rect, is_title: bool) {
    let color = if is_title { palette.outline } else { palette.rule };
    let line = Stroke::new(1.0, color);
    ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, line);
}

/// La pastille d'une plage : son VLAN, ou « ? » dans un cadre en tirets. `at` : le milieu de son bord gauche.
pub fn badge(ui: &Ui, palette: &Palette, at: egui::Pos2, range: &Range, color: Color32) {
    if let Some(vlan) = &range.vlan {
        pill(ui, palette, at, vlan);
        return;
    }
    let place = Rect::from_min_size(pos2(at.x, (at.y - UNKNOWN.y / 2.0).round()), UNKNOWN);
    let place = place.shrink(0.5);
    let corners = [
        place.left_top(),
        place.right_top(),
        place.right_bottom(),
        place.left_bottom(),
        place.left_top(),
    ];
    ui.painter().add(Shape::Vec(Shape::dashed_line(
        &corners,
        Stroke::new(1.0, color),
        3.0,
        2.0,
    )));
    ui.painter().text(
        place.center(),
        Align2::CENTER_CENTER,
        texts::UNKNOWN,
        crate::theme::strong(SMALL),
        color,
    );
}

/// Ce qui est à vérifier : son signe, puis ses mots. `at` : le milieu de son bord gauche.
fn warning(ui: &Ui, palette: &Palette, text: &str, at: egui::Pos2, room: f32, is_held: bool) {
    // Sur un fond retenu en contraste élevé, seule l'encre se lit.
    let color = if is_held && palette.scene == kyf_scene::theme::Theme::Contrast {
        palette.on_active
    } else {
        palette.warning
    };
    let center = at + vec2(SIGN.0 / 2.0, 0.0);
    Glyph::Warning.paint_in(ui.painter(), center, SIGN.0, color);
    let corner = pos2(at.x + SIGN.1, at.y - 10.0);
    written(ui, text, regular(TEXT), color, corner, vec2(room - SIGN.1, 20.0));
}

/// Une plage sur une ligne.
fn wide(
    ui: &mut Ui,
    palette: &Palette,
    (own, count): (&Addressing, usize),
    (spot, columns): (Spot, &Columns),
    is_held: bool,
    done: &mut Done,
) {
    let (left, middle) = (spot.rect.left(), spot.rect.center().y - 0.5);
    let put = |ui: &Ui, text: &str, font, color, from: f32, to: f32| {
        let corner = pos2(left + from, middle - 10.0);
        written(ui, text, font, color, corner, vec2((to - from).max(0.0), 20.0));
    };
    let Some(range) = own.ranges.get(spot.rank) else {
        let Some((name, text, is_warning)) = texts::outside(own) else {
            return;
        };
        let spoken = format!("{name}, {text}");
        let (response, [ink, second]) = touch(ui, palette, (table_id(), count), spot, is_held, &spoken);
        put(ui, name, regular(TEXT), ink, PAD, columns.check - 8.0);
        let room = columns.end - columns.check;
        if is_warning {
            warning(
                ui,
                palette,
                &text,
                pos2(left + columns.check, middle),
                room,
                is_held,
            );
        } else {
            put(ui, &text, regular(TEXT), second, columns.check, columns.end);
        }
        under(ui, palette, spot.rect, false);
        if response.clicked() {
            done.opens = Some(spot.rank);
        }
        return;
    };
    let spoken = texts::spoken(own, range);
    let (response, [ink, second]) = touch(ui, palette, (table_id(), count), spot, is_held, &spoken);
    let is_six = range.subnet.is_six();
    let quiet = if range.vlan.is_some() { ink } else { second };
    badge(ui, palette, pos2(left + PAD, middle), range, quiet);
    put(
        ui,
        &texts::name(range),
        regular(TEXT),
        quiet,
        columns.name,
        columns.range - 8.0,
    );
    let after = columns.gateway.unwrap_or(columns.taken - 50.0);
    put(
        ui,
        &range.subnet.to_string(),
        mono(),
        ink,
        columns.range,
        after - 6.0,
    );
    if let Some(at) = columns.gateway {
        let (text, is_address) = texts::gateway(range);
        let (font, color) = if is_address {
            (mono(), ink)
        } else {
            (regular(TEXT), second)
        };
        put(ui, &text, font, color, at, columns.taken - 34.0);
    }
    let taken = texts::amount(range.content.taken.len() as u128, false);
    beside(ui, &taken, mono(), ink, pos2(left + columns.taken, middle));
    let (free, is_many) = (
        texts::amount(range.content.free, is_six),
        is_six && range.content.free > 1_000_000,
    );
    let font = if is_many { regular(TEXT) } else { mono() };
    beside(ui, &free, font, ink, pos2(left + columns.free, middle));
    under(ui, palette, spot.rect, false);
    let warnings = texts::warnings(own, range).join(", ");
    if !warnings.is_empty() {
        let room = columns.end - columns.check;
        warning(
            ui,
            palette,
            &warnings,
            pos2(left + columns.check, middle),
            room,
            is_held,
        );
    }
    if response.clicked() {
        done.opens = Some(spot.rank);
    }
    let Some(next) = range.content.next() else {
        return put(
            ui,
            texts::FULL,
            regular(TEXT),
            second,
            columns.next,
            columns.check - 8.0,
        );
    };
    let text = next.to_string();
    let room = columns.check - columns.next - COPY.1 - 2.0;
    put(ui, &text, mono(), ink, columns.next, columns.next + room);
    // La ligne reste survolée sous son bouton.
    if is_held || response.contains_pointer() {
        let width = breadth(ui, &text, mono()).min(room);
        let center = pos2(left + columns.next + width + 3.0 + COPY.0 / 2.0, middle);
        let place = Rect::from_center_size(center, egui::Vec2::splat(COPY.0));
        let mut child = part(ui, place, ("Copier la prochaine libre", spot.rank));
        let name = format!("{} {text}", texts::COPY);
        let button = Button::glyph(&name, Glyph::Copy).height(COPY.0).width(COPY.0);
        // Sur une ligne pleine, en contraste élevé, il a l'encre de la ligne.
        let own = Palette { ink, ..*palette };
        let button = button.show(&mut child, &own);
        crate::widgets::clip_node(ui, &button);
        done.buttons.push(button.id);
        if button.clicked() {
            (done.copies, done.opens) = (Some(next), None);
        }
    }
}

/// Une plage sur deux lignes, en fenêtre étroite.
fn narrow(
    ui: &Ui,
    palette: &Palette,
    (own, count): (&Addressing, usize),
    spot: Spot,
    is_held: bool,
    done: &mut Done,
) {
    let rect = spot.rect;
    let (left, middle) = (rect.left() + PAD, rect.center().y - 0.5);
    // Le chevron garde sa place que la liste défile ou non.
    let right = ui.clip_rect().right().min(rect.right() + BAR) - BAR;
    let (chevron, right) = (pos2(right - 4.0, middle), right - 18.0);
    let Some(range) = own.ranges.get(spot.rank) else {
        let Some((name, text, is_warning)) = texts::outside(own) else {
            return;
        };
        let spoken = format!("{name}, {text}");
        let (response, [ink, second]) = touch(ui, palette, (table_id(), count), spot, is_held, &spoken);
        let width = breadth(ui, &text, regular(TEXT));
        if is_warning {
            let at = pos2(right - width - SIGN.1, middle);
            warning(ui, palette, &text, at, width + SIGN.1 + 1.0, is_held);
        } else {
            beside(ui, &text, regular(TEXT), second, pos2(right, middle));
        }
        let room = vec2(right - width - SIGN.1 - 8.0 - left, 20.0);
        written(ui, name, regular(TEXT), ink, pos2(left, middle - 10.0), room);
        Glyph::Next.paint_in(ui.painter(), chevron, 14.0, second);
        under(ui, palette, rect, false);
        if response.clicked() {
            done.opens = Some(spot.rank);
        }
        return;
    };
    let spoken = texts::spoken(own, range);
    let (response, [ink, second]) = touch(ui, palette, (table_id(), count), spot, is_held, &spoken);
    let quiet = if range.vlan.is_some() { ink } else { second };
    badge(ui, palette, pos2(left, middle), range, quiet);
    let pill = range.vlan.as_ref().map_or(UNKNOWN.x, |vlan| pill_width(ui, vlan));
    let start = left + pill.max(UNKNOWN.x) + 8.0;
    let (high, low) = (rect.top() + 5.0, rect.top() + 24.0);
    let subnet = range.subnet.to_string();
    // Une longue adresse IPv6 laisse au nom de quoi se lire.
    let most = (right - start) * 0.62;
    let width = breadth(ui, &subnet, mono()).min(most);
    let at = pos2(right - width, high);
    written(ui, &subnet, mono(), ink, at, vec2(width + 1.0, 18.0));
    let room = vec2(right - width - 8.0 - start, 18.0);
    written(
        ui,
        &texts::name(range),
        regular(TEXT),
        quiet,
        pos2(start, high),
        room,
    );
    let warnings = texts::warnings(own, range).join(", ");
    let mut room = right - start;
    if !warnings.is_empty() {
        let width = (SIGN.1 + breadth(ui, &warnings, regular(TEXT))).min(room * 0.55);
        let at = pos2(right - width, low + 9.0);
        warning(ui, palette, &warnings, at, width + 1.0, is_held);
        room -= width + 8.0;
    }
    written(
        ui,
        &texts::short(range),
        regular(SMALL),
        second,
        pos2(start, low),
        vec2(room, 18.0),
    );
    Glyph::Next.paint_in(ui.painter(), chevron, 14.0, second);
    under(ui, palette, rect, false);
    if response.clicked() {
        done.opens = Some(spot.rank);
    }
}
