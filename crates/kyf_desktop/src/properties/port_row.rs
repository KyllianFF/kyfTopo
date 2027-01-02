//! Une ligne de la liste des ports (planche 2T) : au premier rang, l'équipement d'en face et son port ; au second, le mode et les VLAN.
//! Sans câble, tout tient sur un rang. Un texte trop long passe à la ligne : il ne se coupe pas. Un nom de port trop long pour sa colonne a son
//! propre rang, au-dessus des autres.
//!
//! La liste est virtuelle : elle demande la hauteur de ses milliers de lignes sans les composer. Une ligne dont les textes tiennent à coup
//! sûr a une hauteur connue d'avance ; les autres se composent, une fois.

use super::ports::breadth;
use crate::theme::{self, Palette, RADIUS_TOUCH, SMALL, TEXT, regular, strong, written as letters};
use eframe::egui::{
    Color32, FontId, Galley, Painter, Rect, Shape, Stroke, StrokeKind, TextFormat, Ui, Vec2,
    epaint::text::FontsView, pos2, text::LayoutJob, vec2,
};
use kyf_app::details::{self, DISABLED, PortLine, PortList, WITH_VOICE};
use kyf_app::model::{Color, PortMode, VlanId};
use kyf_scene::font::Face;
use std::sync::Arc;

/// La hauteur d'un rang, et ce que la ligne laisse au-dessus du premier et sous le dernier.
pub const RANK: f32 = 18.0;
pub const PAD: f32 = 5.5;
/// Entre deux morceaux d'un rang, entre un nom et son port, puis de chaque côté d'un texte dans son cadre.
const BETWEEN: f32 = 7.0;
const CLOSE: f32 = 4.0;
const INSIDE: f32 = 4.0;
/// Une liste de VLAN a au plus tant de rangs : toute la liste est dans le port déplié.
const MOST_RANKS: usize = 3;
/// Ce qu'une mesure rapide peut avoir de trop court.
const DOUBT: f32 = 4.0;

/// La police des numéros : ports, VLAN.
pub fn mono(size: f32) -> FontId {
    letters(Face::Mono, size)
}

/// La couleur d'un texte : celle de la ligne, la seconde, ou celle d'une pastille.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ink {
    First,
    Second,
    Pill,
}

/// Ce qui entoure un texte.
enum Edge {
    None,
    /// Le mode.
    Plain,
    /// Un VLAN déclaré, et sa couleur ; puis un VLAN qui ne l'est pas.
    Vlan(Option<Color>),
    Unknown,
}

struct Piece {
    place: Rect,
    galley: Arc<Galley>,
    ink: Ink,
    edge: Edge,
}

/// Une ligne composée, depuis le coin de ses textes.
#[derive(Default)]
pub struct Laid {
    pieces: Vec<Piece>,
    ranks: usize,
    /// Le nom qui mène à l'équipement d'en face.
    pub link: Option<Rect>,
    /// Une liste de VLAN a perdu sa fin.
    pub is_cut: bool,
}

impl Laid {
    pub fn height(&self) -> f32 {
        height(self.ranks)
    }

    /// La dessine, son coin en `at`. `inks` : la couleur de la ligne, puis la seconde.
    pub fn paint(&self, painter: &Painter, palette: &Palette, at: Vec2, inks: [Color32; 2]) {
        for piece in &self.pieces {
            let place = piece.place.translate(at);
            let ink = match piece.ink {
                Ink::First => inks[0],
                Ink::Second => inks[1],
                Ink::Pill => palette.ink,
            };
            let (fill, edge) = match piece.edge {
                Edge::None | Edge::Unknown => (Color32::TRANSPARENT, Color32::TRANSPARENT),
                Edge::Plain => (Color32::TRANSPARENT, ink),
                Edge::Vlan(Some(color)) => {
                    let shade = details::shade(color);
                    (
                        theme::tint(palette.scene, shade),
                        theme::color(palette.scene, shade),
                    )
                }
                Edge::Vlan(None) => (palette.surface, palette.second),
            };
            if edge != Color32::TRANSPARENT {
                let edge = Stroke::new(1.0, edge);
                painter.rect(place, RADIUS_TOUCH, fill, edge, StrokeKind::Inside);
            }
            if matches!(piece.edge, Edge::Unknown) {
                let edge = place.shrink(0.5);
                let corners = [
                    edge.left_top(),
                    edge.right_top(),
                    edge.right_bottom(),
                    edge.left_bottom(),
                    edge.left_top(),
                ];
                painter.extend(Shape::dashed_line(&corners, Stroke::new(1.0, ink), 3.0, 3.0));
            }
            let inside = if matches!(piece.edge, Edge::None) {
                0.0
            } else {
                INSIDE
            };
            let text = place.min + vec2(inside, 0.0);
            painter.galley_with_override_text_color(text, Arc::clone(&piece.galley), ink);
            if piece.ink == Ink::First && Some(piece.place) == self.link {
                for row in &piece.galley.rows {
                    let own = row.rect().translate(text.to_vec2());
                    let under = own.center().y + 7.5;
                    painter.hline(own.x_range(), under, Stroke::new(1.0, ink));
                }
            }
        }
    }
}

fn height(ranks: usize) -> f32 {
    ranks.max(1) as f32 * RANK + 2.0 * PAD
}

/// Ce que dit le second rang d'un port relié, ou la fin du seul rang d'un autre.
struct Setting<'a> {
    mode: &'static str,
    /// En accès : le VLAN, puis la voix.
    access: [Option<VlanId>; 2],
    /// Sinon, la liste telle qu'elle s'écrit sur le plan.
    list: &'a str,
    bundle: Option<String>,
    is_off: bool,
}

impl<'a> Setting<'a> {
    fn of(line: &'a PortLine) -> Self {
        let bundle = line.bundle.as_ref().filter(|_| line.is_wired);
        Self {
            mode: line.mode_name(),
            access: line.access,
            list: if line.mode == Some(PortMode::Access) {
                ""
            } else {
                &line.vlans
            },
            bundle: bundle.map(|name| format!("· {name}")),
            // Sans câble, le premier mot le dit déjà.
            is_off: line.is_disabled && line.is_wired,
        }
    }

    /// Vrai si un port relié n'a rien de plus à dire : un seul rang lui suffit.
    fn is_empty(&self) -> bool {
        self.mode.is_empty() && self.bundle.is_none() && !self.is_off
    }
}

fn off() -> String {
    format!("· {DISABLED}")
}

/// « et 2 autres bouts » d'un port qui a plusieurs câbles.
fn others(line: &PortLine) -> Option<String> {
    let more = line.towards.len().saturating_sub(1);
    (more > 0).then(|| format!("et {more}"))
}

/// Pose des morceaux l'un après l'autre, et passe à la ligne quand il le faut.
struct Flow<'a> {
    ui: &'a Ui,
    width: f32,
    left: f32,
    /// Le rang où l'on écrit, depuis zéro.
    rank: usize,
    laid: Laid,
}

impl Flow<'_> {
    fn next_rank(&mut self) {
        (self.left, self.rank) = (0.0, self.rank + 1);
    }

    fn galley(&self, text: &str, font: &FontId, width: f32) -> Arc<Galley> {
        let mut job = LayoutJob::default();
        job.wrap.max_width = width;
        let format = TextFormat {
            line_height: Some(RANK),
            ..TextFormat::simple(font.clone(), Color32::PLACEHOLDER)
        };
        job.append(text, 0.0, format);
        self.ui.painter().layout_job(job)
    }

    fn put(&mut self, size: Vec2, galley: Arc<Galley>, ink: Ink, edge: Edge) -> Rect {
        let corner = pos2(self.left, PAD + self.rank as f32 * RANK);
        let place = Rect::from_min_size(corner, size);
        self.laid.pieces.push(Piece {
            place,
            galley,
            ink,
            edge,
        });
        self.laid.ranks = self.rank + 1;
        place
    }

    /// Un texte. Il va à la ligne en entier s'il y tient, sinon il se plie.
    fn text(&mut self, text: &str, font: &FontId, ink: Ink, gap: f32) -> Rect {
        let whole = self.galley(text, font, f32::INFINITY);
        let left = if self.left > 0.0 { self.left + gap } else { 0.0 };
        let galley = if left + whole.size().x <= self.width {
            self.left = left;
            whole
        } else {
            if left > 0.0 && (whole.size().x <= self.width || left > self.width / 2.0) {
                self.next_rank();
            } else {
                self.left = left;
            }
            self.galley(text, font, self.width - self.left)
        };
        self.fold(galley, ink)
    }

    /// Pose un texte qui peut avoir plusieurs rangs : la suite vient après le dernier.
    fn fold(&mut self, galley: Arc<Galley>, ink: Ink) -> Rect {
        let ranks = galley.rows.len().max(1);
        let last = galley.rows.last().map_or(0.0, |row| row.rect().width());
        let size = vec2(galley.size().x, ranks as f32 * RANK);
        let place = self.put(size, galley, ink, Edge::None);
        self.rank += ranks - 1;
        self.laid.ranks = self.rank + 1;
        self.left += last;
        place
    }

    /// Un texte dans son cadre.
    fn boxed(&mut self, text: &str, font: &FontId, ink: Ink, edge: Edge) {
        let galley = self.galley(text, font, f32::INFINITY);
        let width = (galley.size().x + 2.0 * INSIDE).ceil();
        let left = if self.left > 0.0 { self.left + BETWEEN } else { 0.0 };
        if left > 0.0 && left + width > self.width {
            self.next_rank();
        } else {
            self.left = left;
        }
        self.put(vec2(width, RANK - 1.0), galley, ink, edge);
        self.left += width;
    }

    fn vlan(&mut self, number: VlanId, list: &PortList, is_named: bool) {
        let own = list.vlans.get(&number);
        let edge = own.map_or(Edge::Unknown, |(_, color)| Edge::Vlan(*color));
        let ink = if own.is_some() { Ink::Pill } else { Ink::First };
        self.boxed(&number.to_string(), &mono(SMALL), ink, edge);
        if let Some((name, _)) = own.filter(|(name, _)| is_named && !name.is_empty()) {
            self.text(name, &regular(SMALL), Ink::First, BETWEEN);
        }
    }

    /// « 10,20,30-40 » : elle se plie après une virgule.
    fn list(&mut self, text: &str) {
        let font = mono(SMALL);
        let each = breadth(self.ui, "0000000000", font.clone()) / 10.0;
        let most = |left: f32| ((self.width - left) / each).floor().max(1.0) as usize;
        let left = if self.left > 0.0 { self.left + BETWEEN } else { 0.0 };
        let first = text.split_inclusive(',').next().unwrap_or_default();
        let fits = first.chars().count() <= most(left);
        let (left, most) = if fits {
            (left, most(left))
        } else {
            (0.0, most(0.0))
        };
        if !fits && self.left > 0.0 {
            // Son début ne se plie pas : il va à la ligne en entier.
            self.next_rank();
        }
        self.left = left;
        let (text, is_cut) = after_commas(text, most, MOST_RANKS);
        self.laid.is_cut |= is_cut;
        let galley = self.galley(&text, &font, f32::INFINITY);
        self.fold(galley, Ink::First);
    }

    fn setting(&mut self, own: &Setting<'_>, list: &PortList) {
        if !own.mode.is_empty() {
            self.boxed(own.mode, &strong(SMALL), Ink::First, Edge::Plain);
        }
        let [vlan, voice] = own.access;
        if let Some(number) = vlan {
            self.vlan(number, list, true);
        }
        if let Some(number) = voice {
            self.text(WITH_VOICE, &regular(SMALL), Ink::First, BETWEEN);
            self.vlan(number, list, false);
        }
        if !own.list.is_empty() {
            self.list(own.list);
        }
        if let Some(bundle) = &own.bundle {
            self.text(bundle, &regular(SMALL), Ink::Second, BETWEEN);
        }
        if own.is_off {
            self.text(&off(), &regular(SMALL), Ink::Second, BETWEEN);
        }
    }
}

/// Plie une liste après ses virgules, ou après le point qui suit le VLAN non tagué : `most` signes par rang, `ranks` rangs au plus. Vrai si la
/// fin n'y est pas.
fn after_commas(text: &str, most: usize, ranks: usize) -> (String, bool) {
    let mut out = String::new();
    let (mut rank, mut length) = (1, 0);
    let parts = text
        .split_inclusive(',')
        .flat_map(|part| part.split_inclusive("· "));
    for part in parts {
        let own = part.trim_end().chars().count();
        // Le dernier rang garde la place des points.
        let room = if rank == ranks {
            most.saturating_sub(1)
        } else {
            most
        };
        if length > 0 && length + own > room {
            if rank == ranks {
                out.push('…');
                return (out, true);
            }
            out.push('\n');
            (rank, length) = (rank + 1, 0);
        }
        out.push_str(part);
        length += part.chars().count();
    }
    (out, false)
}

/// La place des textes qui suivent le nom du port.
#[derive(Clone, Copy)]
pub struct Room {
    pub width: f32,
    /// Le nom du port a son propre rang : où il finit. « Libre » tient encore derrière lui ; un équipement d'en face va dessous.
    pub after: Option<f32>,
}

/// La somme des signes d'un texte. `None` : un signe absent des polices s'y compte pour rien, alors qu'un carré se dessine.
fn summed(fonts: &mut FontsView<'_>, text: &str, font: &FontId) -> Option<f32> {
    let signs = text.chars().map(|sign| Some(fonts.glyph_width(font, sign)));
    signs.map(|wide| wide.filter(|wide| *wide > 0.0)).sum()
}

/// La largeur du nom de chaque port, au pixel du dessus. En chasse fixe, c'est la somme de ses signes.
pub fn names(ui: &Ui, list: &PortList) -> Vec<f32> {
    let font = mono(TEXT);
    let quick: Vec<Option<f32>> = ui.fonts_mut(|fonts| {
        let lines = list.lines.iter();
        lines.map(|line| summed(fonts, &line.name, &font)).collect()
    });
    let lines = list.lines.iter().zip(quick);
    lines
        .map(|(line, quick)| quick.map_or_else(|| breadth(ui, &line.name, font.clone()), f32::ceil))
        .collect()
}

/// Compose la ligne de ce port dans cette place.
pub fn lay(ui: &Ui, line: &PortLine, list: &PortList, room: Room) -> Laid {
    let (left, rank) = match room.after {
        Some(_) if line.is_wired => (0.0, 1),
        after => (after.unwrap_or_default(), 0),
    };
    let mut flow = Flow {
        ui,
        width: room.width,
        left,
        rank,
        laid: Laid::default(),
    };
    let setting = Setting::of(line);
    match line.towards.first() {
        Some(end) => {
            let link = flow.text(&end.name, &strong(TEXT), Ink::First, 0.0);
            flow.laid.link = Some(link);
            if !end.port.is_empty() {
                flow.text(&end.port, &mono(TEXT), Ink::Second, CLOSE);
            }
            if let Some(others) = others(line) {
                flow.text(&others, &regular(SMALL), Ink::Second, BETWEEN);
            }
        }
        None => {
            let text = line.without_cable();
            flow.text(&text, &regular(TEXT), Ink::Second, 0.0);
        }
    }
    if (line.is_wired || room.after.is_some()) && !setting.is_empty() {
        flow.next_rank();
    }
    flow.setting(&setting, list);
    flow.laid
}

/// La hauteur de chaque ligne dans sa place. Seules celles qui pourraient se plier se composent.
pub fn heights(ui: &Ui, list: &PortList, rooms: impl Iterator<Item = Room> + Clone) -> Vec<f32> {
    let quick: Vec<Option<f32>> = ui.fonts_mut(|fonts| {
        let lines = list.lines.iter().zip(rooms.clone());
        lines.map(|(line, room)| known(fonts, line, list, room)).collect()
    });
    let lines = list.lines.iter().zip(rooms).zip(quick);
    lines
        .map(|((line, room), quick)| quick.unwrap_or_else(|| lay(ui, line, list, room).height()))
        .collect()
}

/// Sa hauteur, si ses textes tiennent sans se plier.
fn known(fonts: &mut FontsView<'_>, line: &PortLine, list: &PortList, room: Room) -> Option<f32> {
    let width = room.width - DOUBT;
    let mut wide = |text: &str, font: &FontId, gap: f32| summed(fonts, text, font).map(|own| own + gap);
    let (text, small) = (mono(TEXT), mono(SMALL));
    let mut first = match line.towards.first() {
        Some(end) => {
            let more = match others(line) {
                Some(more) => wide(&more, &regular(SMALL), BETWEEN)?,
                None => 0.0,
            };
            wide(&end.name, &strong(TEXT), 0.0)? + wide(&end.port, &text, CLOSE)? + more
        }
        None if line.is_spare => wide(details::LEGEND[2], &regular(TEXT), 0.0)?,
        None => wide(&line.without_cable(), &regular(TEXT), 0.0)?,
    };
    let own = Setting::of(line);
    let around = BETWEEN + 2.0 * INSIDE + 1.0;
    let mut second = if own.mode.is_empty() {
        0.0
    } else {
        wide(own.mode, &strong(SMALL), around)?
    };
    for (rank, number) in own.access.into_iter().enumerate() {
        let Some(number) = number else { continue };
        second += wide(&number.to_string(), &small, around)?;
        second += match list.vlans.get(&number) {
            _ if rank == 1 => wide(WITH_VOICE, &regular(SMALL), BETWEEN)?,
            Some((name, _)) => wide(name, &regular(SMALL), BETWEEN)?,
            None => 0.0,
        };
    }
    // Une liste de VLAN est en chasse fixe : tous ses signes ont la même largeur, sauf peut-être le point du milieu.
    second += wide(own.list, &small, BETWEEN)?;
    if let Some(bundle) = &own.bundle {
        second += wide(bundle, &regular(SMALL), BETWEEN)?;
    }
    if own.is_off {
        second += wide(&off(), &regular(SMALL), BETWEEN)?;
    }
    let named = usize::from(room.after.is_some() && line.is_wired);
    if !line.is_wired {
        first += room.after.unwrap_or_default();
    }
    let ranks = if line.is_wired || room.after.is_some() {
        let own = if own.is_empty() { 1 } else { 2 };
        (first <= width && second <= width).then_some(named + own)
    } else {
        (first + second <= width).then_some(1)
    };
    ranks.map(height)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une liste se plie après une virgule, jamais dans un nombre ni une plage ; trop longue, elle finit par des points.
    #[test]
    fn une_liste_de_vlan_se_plie_apres_ses_virgules() {
        let fold = |text: &str, most, ranks| after_commas(text, most, ranks);
        assert_eq!(fold("10,20,30", 8, 3), ("10,20,30".to_owned(), false));
        assert_eq!(fold("10,20,30-40", 8, 3), ("10,20,\n30-40".to_owned(), false));
        assert_eq!(fold("10,20,30,40", 6, 2), ("10,20,\n30,40".to_owned(), false));
        assert_eq!(fold("10,20,30,40,50", 6, 2), ("10,20,\n30,…".to_owned(), true));
        assert_eq!(fold("1000-2000", 4, 3), ("1000-2000".to_owned(), false));
        let long = "U 4094 · T 1000-2000,3";
        assert_eq!(fold(long, 21, 3), ("U 4094 · T 1000-2000,\n3".to_owned(), false));
        assert_eq!(fold(long, 15, 3), ("U 4094 · \nT 1000-2000,3".to_owned(), false));
    }
}
