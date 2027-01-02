//! Les adresses d'une plage avec ses trous, ce qui est hors de sa plage, et ce que trouve la recherche.

use super::rows::{About, BAR, Spot, ring, touch};
use super::table::{PAD, badge, breadth, mono, under};
use super::{Ask, Enter, Panel, What, beside, detail_id, part};
use crate::review::panel::wrapped;
use crate::theme::{Palette, SMALL, TEXT, regular, strong};
use crate::widgets::{Button, Glyph, Look, SMALL_HEIGHT, clip_node, written};
use eframe::egui::{Color32, Galley, Id, Rect, Sense, Ui, WidgetInfo, accesskit::Role, pos2, vec2};
use kyf_app::addressing::{Addressing, Kind, Line, Opened, Told, texts};
use std::sync::Arc;

/// Hauteur d'une ligne, d'un titre qui en suit une autre, et de celle qui a un bouton.
const ROW: f32 = 29.0;
const TITLE: f32 = 46.0;
const TALL: f32 = 41.0;
/// Une alerte : sa hauteur de ligne, et ce qu'elle laisse dessous.
const WARNING: (f32, f32) = (17.0, 9.0);
/// La colonne des adresses : en IPv4, puis au plus la part de la place.
const ADDRESS: (f32, f32) = (122.0, 0.56);
/// Après elle.
const AFTER: f32 = 14.0;
/// Entre un nom et ce qui le suit.
const GAP: f32 = 10.0;
/// Combien d'adresses se mesurent pour la largeur de leur colonne.
const MEASURED: usize = 2000;
/// Ce que tient la colonne en IPv4.
const USUAL: usize = 15;

/// Le nombre de signes de la plus longue adresse de ces lignes, si une adresse IPv6 en demande plus que d'habitude.
pub fn longest(own: &Addressing, all: &[Line]) -> usize {
    let shown = all.iter().take(MEASURED);
    let addresses = shown.filter(|line| !matches!(line, Line::Gap { .. }));
    let addresses = addresses.filter_map(|line| own.spot(*line).address);
    let sizes = addresses.filter(|address| address.is_ipv6());
    sizes
        .map(|address| address.to_string().len())
        .max()
        .unwrap_or(USUAL)
}

/// La largeur de la colonne des adresses.
fn column(ui: &Ui, longest: usize, width: f32) -> f32 {
    if longest <= USUAL {
        return ADDRESS.0;
    }
    let digit = breadth(ui, "0000000000", mono()) / 10.0;
    let wanted = longest as f32 * digit + AFTER;
    wanted.max(ADDRESS.0).min(width * ADDRESS.1).round()
}

/// Une alerte, à la ligne s'il le faut.
fn lay(ui: &Ui, text: &str, width: f32, color: Color32) -> Arc<Galley> {
    wrapped(ui, &[(text, regular(SMALL + 0.5), color)], WARNING.0, width)
}

impl Panel {
    /// La tête de la plage ouverte à côté du tableau : sa pastille, son nom, et combien d'adresses elle a.
    pub(super) fn opened(&self, ui: &mut Ui, palette: &Palette, rect: Rect) {
        let Some(own) = &self.shown else { return };
        let middle = rect.center().y - 0.5;
        let mut left = rect.left() + PAD;
        let (name, note) = match own.ranges.get(self.row) {
            Some(range) => {
                badge(ui, palette, pos2(left, middle), range, palette.ink);
                left += range
                    .vlan
                    .as_ref()
                    .map_or(36.0, |vlan| crate::band::pill_width(ui, vlan))
                    + 8.0;
                (texts::name(range), texts::room(range))
            }
            None => match texts::outside(own) {
                Some((name, text, _)) => (name.to_owned(), text),
                None => return,
            },
        };
        let end = rect.right() - PAD;
        let width = breadth(ui, &name, strong(TEXT)).min(end - left);
        let at = pos2(left, middle - 10.0);
        written(ui, &name, strong(TEXT), palette.ink, at, vec2(width + 1.0, 20.0));
        let after = left + width + 8.0;
        let room = vec2((end - after).max(0.0), 20.0);
        written(
            ui,
            &note,
            regular(SMALL),
            palette.second,
            pos2(after, middle - 10.0),
            room,
        );
        let node = ui.interact(rect, ui.scope_id().with("plage ouverte"), Sense::hover());
        node.widget_info(|| WidgetInfo::labeled(Role::Heading, true, format!("{name}, {note}")));
        under(ui, palette, rect, true);
    }

    /// Ses lignes.
    pub(super) fn detail(&mut self, ui: &mut Ui, palette: &Palette, rect: Rect, asks: &mut Vec<Ask>) {
        let waits = eframe::egui::Popup::is_any_open(ui.ctx());
        let enters = self
            .enters
            .take_if(|enter| *enter == Enter::Detail && !waits)
            .is_some();
        let Some(lines) = &self.lines else { return };
        let (own, all) = (&lines.of, &lines.all);
        let asked = match &lines.what {
            What::Found(text) => text.as_str(),
            What::Opened(_) => "",
        };
        let width = rect.width() - BAR;
        let address = column(ui, lines.longest, width);
        let start = PAD + address;
        let guess = |rank: usize| match all[rank] {
            Line::Uncounted if rank > 0 => TITLE,
            Line::Asked(asked) if is_free(own, asked) => TALL,
            line if line.is_warning() => WARNING.0 + WARNING.1,
            _ => ROW,
        };
        let measure = |rank: usize| {
            let line = all[rank];
            if !line.is_warning() {
                return None;
            }
            let told = own.tell(line, asked)?;
            let galley = lay(ui, &told.name, width - start - PAD, Color32::PLACEHOLDER);
            Some((galley.size().y + WARNING.1).round())
        };
        // Une largeur de plus ou de moins ne change que les alertes : les autres lignes gardent leur hauteur.
        self.detail
            .suit(ui, (lines.stamp, width, all.len()), guess, measure);
        let name = match &lines.what {
            What::Opened(Opened::Range(rank)) => own.ranges.get(*rank).map_or_else(String::new, |range| {
                format!("{}, {}", texts::name(range), texts::room(range))
            }),
            What::Opened(Opened::Outside) => {
                texts::outside(own).map_or_else(String::new, |own| own.0.to_owned())
            }
            What::Found(text) => format!("{} : {text}", texts::SEARCH),
        };
        let about = About {
            id: detail_id(),
            name: &name,
            current: self.line,
            enters,
        };
        let (chosen, mut pressed, mut copies) = (self.line, None, None);
        let mut buttons = Vec::new();
        // Arrivé au clavier sans rien de choisi, la liste entière a le cadre : on sait où l'on est.
        self.detail
            .show(ui, palette, rect, &about, &mut self.rings, |ui, spot| {
                let line = all[spot.rank];
                let Some(told) = own.tell(line, asked) else { return };
                let is_last = all.get(spot.rank + 1).is_none_or(|next| !next.is_warning());
                let columns = (start, width);
                if !line.is_stop() {
                    return said(ui, palette, spot, &told, columns, is_last);
                }
                let is_held = chosen == Some(spot.rank);
                let count = (detail_id(), all.len());
                let (response, inks) = touch(ui, palette, count, spot, is_held, &told.spoken());
                let free = told.copied.filter(|_| matches!(line, Line::Asked(_)));
                let mut end = spot.rect.left() + width - PAD + BAR - PAD;
                if let Some(address) = free {
                    let button = Button::text(texts::COPY, Look::Framed).small().with(Glyph::Copy);
                    let size = vec2(button.needs(ui), SMALL_HEIGHT);
                    let center = pos2(end + PAD - size.x / 2.0 - 2.0, spot.rect.center().y - 0.5);
                    let mut child = part(
                        ui,
                        Rect::from_center_size(center, size),
                        "Copier l'adresse cherchée",
                    );
                    let button = button.show(&mut child, palette);
                    clip_node(ui, &button);
                    buttons.push(button.id);
                    if button.clicked() {
                        copies = Some(address);
                    }
                    end = center.x - size.x / 2.0 - 8.0;
                }
                row(ui, palette, spot, &told, (start, end), inks);
                if is_last {
                    under(ui, palette, spot.rect, false);
                }
                ring(ui, palette, spot);
                if response.clicked() {
                    pressed = Some(spot.rank);
                }
            });
        self.own.extend(buttons);
        asks.extend(copies.map(Ask::Copy));
        if let Some(rank) = pressed {
            self.rings = false;
            self.enters = Some(Enter::Detail);
            asks.extend(self.choose(rank));
        }
    }
}

fn is_free(own: &Addressing, address: std::net::IpAddr) -> bool {
    let line = own.tell(Line::Asked(address), "");
    line.is_some_and(|told| told.copied.is_some())
}

/// Une adresse, qui l'a, et sa page.
fn row(
    ui: &Ui,
    palette: &Palette,
    spot: Spot,
    told: &Told,
    (start, end): (f32, f32),
    [ink, second]: [Color32; 2],
) {
    let _ = palette;
    let (left, middle) = (spot.rect.left(), spot.rect.center().y - 0.5);
    let put = |text: &str, font, color, from: f32, to: f32| {
        let at = pos2(from, middle - 10.0);
        written(ui, text, font, color, at, vec2((to - from).max(0.0), 20.0));
    };
    let mut end = end;
    if !told.end.is_empty() {
        let most = (end - left) * 0.4;
        let width = breadth(ui, &told.end, regular(TEXT));
        if width <= most {
            beside(ui, &told.end, regular(TEXT), second, pos2(end, middle));
            end -= width + GAP;
        } else {
            put(&told.end, regular(TEXT), second, end - most, end);
            end -= most + GAP;
        }
    }
    let font = if told.is_address { mono() } else { regular(TEXT) };
    if told.name.is_empty() {
        let color = if told.kind == Kind::Pale { second } else { ink };
        return put(&told.address, font, color, left + PAD, end);
    }
    let color = if told.kind == Kind::Pale { second } else { ink };
    put(&told.address, font, color, left + PAD, left + start - 6.0);
    let at = left + start;
    let width = breadth(ui, &told.name, strong(TEXT)).min(end - at);
    put(&told.name, strong(TEXT), ink, at, at + width + 1.0);
    put(&told.note, regular(TEXT), second, at + width + GAP, end);
}

/// Ce qui ne se choisit pas : un titre, une alerte, une plage dans une autre.
fn said(ui: &Ui, palette: &Palette, spot: Spot, told: &Told, (start, width): (f32, f32), is_last: bool) {
    let rect = spot.rect;
    let node = ui.interact(
        rect,
        Id::unique(("Dit par l'adressage", spot.rank)),
        Sense::hover(),
    );
    let role = if told.kind == Kind::Title {
        Role::Heading
    } else {
        Role::Label
    };
    node.widget_info(|| WidgetInfo::labeled(role, true, told.spoken()));
    clip_node(ui, &node);
    let left = rect.left();
    match told.kind {
        Kind::Title => {
            let middle = rect.bottom() - ROW / 2.0 - 0.5;
            let end = left + width;
            let wide = breadth(ui, &told.name, strong(TEXT)).min(end - left - PAD);
            let at = pos2(left + PAD, middle - 10.0);
            written(
                ui,
                &told.name,
                strong(TEXT),
                palette.ink,
                at,
                vec2(wide + 1.0, 20.0),
            );
            let at = pos2(at.x + wide + 8.0, at.y);
            let room = vec2((end - at.x).max(0.0), 20.0);
            written(ui, &told.note, regular(TEXT), palette.second, at, room);
            under(ui, palette, rect, true);
        }
        Kind::Warning => {
            let galley = lay(ui, &told.name, width - start - PAD, palette.warning);
            let at = pos2(left + start, rect.top() + 1.0);
            ui.painter().galley(at, galley, palette.warning);
            if is_last {
                under(ui, palette, rect, false);
            }
        }
        Kind::Pale | Kind::Address => {
            let inks = [palette.ink, palette.second];
            let told = Told {
                name: String::new(),
                note: String::new(),
                end: told.name.clone(),
                ..told.clone()
            };
            row(ui, palette, spot, &told, (start, left + width), inks);
            under(ui, palette, rect, false);
        }
    }
}
