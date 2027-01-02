//! Le plan de la planche 5A : neuf câbles, et dix équipements qui prennent leurs couleurs quand le leur arrive.

use super::pictures::{Picture, Pictures};
use crate::sheet::Plan;
use eframe::egui::{
    Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, pos2, vec2,
};
use kyf_scene::{Token, theme::Theme as Scene};
use kyf_ui::theme::{self, Palette, regular, strong};
use std::path::Path;

/// La planche.
const SIZE: Vec2 = vec2(336.0, 458.0);
/// Le même plan, en bandeau.
const BAND: f32 = 468.0;
const DEVICE: f32 = 48.0;
const SMALL_DEVICE: f32 = 46.0;
const STEP: f32 = 24.0;
const CABLES: f32 = 9.0;

/// Un équipement : son dessin, son nom, son coin, le câble qui l'alimente, et si son nom est dessous.
struct Device(&'static str, &'static str, [f32; 2], Feed, bool);

/// D'où un équipement tient ses couleurs.
#[derive(Clone, Copy)]
enum Feed {
    /// Il les a dès que le travail commence.
    Source,
    /// Quand ce câble est posé, compté à partir de un.
    Cable(f32),
    /// Toujours : c'est le PC de l'utilisateur.
    Always,
}

const DEVICES: [Device; 10] = [
    Device("internet", "Internet", [144.0, 22.0], Feed::Source, false),
    Device("pare-feu", "FW-1", [144.0, 106.0], Feed::Cable(1.0), false),
    Device("switch-coeur", "SW-Core", [144.0, 190.0], Feed::Cable(2.0), false),
    Device("serveur", "SRV-1", [32.0, 284.0], Feed::Cable(3.0), false),
    Device("switch", "SW-1", [144.0, 284.0], Feed::Cable(5.0), false),
    Device("switch", "SW-2", [238.0, 284.0], Feed::Cable(6.0), false),
    Device("nas", "NAS-1", [32.0, 380.0], Feed::Cable(4.0), true),
    Device("pc", "Ce PC", [144.0, 380.0], Feed::Always, true),
    Device("telephone-ip", "Tel-1", [206.0, 380.0], Feed::Cable(7.0), true),
    Device("point-acces", "Borne-1", [270.0, 380.0], Feed::Cable(8.0), true),
];

const STRONG: f32 = 4.0;
const THIN: f32 = 2.5;

/// Les câbles, dans l'ordre où ils se posent : leurs coudes, et leur épaisseur. Celui du PC arrive en dernier.
const WIRES: [(&[[f32; 2]], f32); 9] = [
    (&[[168.0, 69.0], [168.0, 110.0]], STRONG),
    (&[[168.0, 150.0], [168.0, 193.0]], STRONG),
    (
        &[[157.0, 236.0], [157.0, 262.0], [56.0, 262.0], [56.0, 285.0]],
        STRONG,
    ),
    (&[[56.0, 332.0], [56.0, 383.0]], THIN),
    (&[[168.0, 236.0], [168.0, 297.0]], STRONG),
    (
        &[[179.0, 236.0], [179.0, 262.0], [262.0, 262.0], [262.0, 297.0]],
        STRONG,
    ),
    (
        &[[253.0, 325.0], [253.0, 358.0], [230.0, 358.0], [230.0, 387.0]],
        THIN,
    ),
    (
        &[[271.0, 325.0], [271.0, 358.0], [294.0, 358.0], [294.0, 383.0]],
        THIN,
    ),
    (&[[168.0, 325.0], [168.0, 384.0]], THIN),
];

/// Le bandeau : cinq équipements, quatre câbles, et le rang de celui du plan entier qui finit chacun.
const ROW: [(&str, &str); 5] = [
    ("internet", "Internet"),
    ("pare-feu", "FW-1"),
    ("switch-coeur", "SW-Core"),
    ("switch", "SW-1"),
    ("pc", "Ce PC"),
];

/// La hauteur du bandeau. Avec un très grand texte, les noms n'y tiennent plus.
pub fn band_height(scale: f32) -> f32 {
    if has_names(scale) { 84.0 } else { 64.0 / scale }
}

fn has_names(scale: f32) -> bool {
    scale < 1.3
}

/// Combien de câbles sont posés. `None` si le plan n'en est pas là.
pub fn count(plan: &Plan) -> Option<u32> {
    match plan {
        Plan::Wired(part) => Some((part * CABLES + 0.001) as u32),
        _ => None,
    }
}

/// Le plan, en mots.
pub fn said(plan: &Plan) -> String {
    match plan {
        Plan::Wired(_) => format!("Câbles {} sur 9", count(plan).unwrap_or_default()),
        Plan::InPlace => "En place".to_owned(),
        Plan::Files(..) => "Retiré".to_owned(),
    }
}

/// De quoi dessiner.
pub struct Drawing<'a> {
    pub painter: &'a Painter,
    pub palette: &'a Palette,
    pub pictures: &'a mut Pictures,
    pub is_still: bool,
}

/// Un câble, prêt à se tracer.
struct Wire {
    points: Vec<Pos2>,
    width: f32,
}

impl Drawing<'_> {
    /// Dessine le plan à cette place.
    pub fn show(&mut self, plan: &Plan, place: Rect, is_band: bool) {
        self.painter.rect_filled(place, 0, self.color(Token::Plan));
        let wired = match plan {
            Plan::Wired(part) => part * CABLES,
            Plan::InPlace => CABLES,
            Plan::Files(names, folder) => {
                self.grid(place, place.min, 1.0);
                return self.files(names, folder, place, is_band);
            }
        };
        // Un câble avance d'un point au suivant, au lieu de sauter ; sans animation, il arrive d'un coup.
        let wired = if self.is_still {
            wired.floor()
        } else {
            let id = eframe::egui::Id::unique("avancée du plan");
            self.painter.ctx().animate_value_with_time(id, wired, 0.18)
        };
        if is_band {
            self.band(wired, place);
        } else {
            self.whole(wired, place);
        }
    }

    fn color(&self, token: Token) -> Color32 {
        theme::color(self.palette.scene, token)
    }

    fn grid(&self, place: Rect, origin: Pos2, scale: f32) {
        // Un quadrillage n'aide personne en contraste élevé : il y est de la couleur du fond.
        let line = Stroke::new(1.0, self.color(Token::Grid));
        let step = STEP * scale;
        let first = |start: f32, from: f32| start + ((from - start) / step).ceil() * step;
        let mut x = first(origin.x, place.left());
        while x < place.right() {
            self.painter.vline(x.round() + 0.5, place.y_range(), line);
            x += step;
        }
        let mut y = first(origin.y, place.top());
        while y < place.bottom() {
            self.painter.hline(place.x_range(), y.round() + 0.5, line);
            y += step;
        }
    }

    fn whole(&mut self, wired: f32, place: Rect) {
        let scale = (place.width() / SIZE.x).min(place.height() / SIZE.y).min(1.6);
        let origin = place.center() - SIZE * scale / 2.0;
        self.grid(place, origin, scale);
        let at = |[x, y]: [f32; 2]| origin + vec2(x, y) * scale;
        for (rank, (corners, width)) in WIRES.iter().enumerate() {
            let corners: Vec<Pos2> = corners.iter().map(|corner| at(*corner)).collect();
            let wire = Wire {
                points: rounded(&corners, 5.0 * scale),
                width: width * scale,
            };
            self.wire(&wire, (wired - rank as f32).clamp(0.0, 1.0), scale);
        }
        for Device(kind, name, corner, feed, is_under) in DEVICES {
            let side = Rect::from_min_size(at(corner), Vec2::splat(DEVICE * scale));
            self.device(kind, side, is_fed(feed, wired));
            let font = strong(13.0 * scale);
            if is_under {
                let at = pos2(side.center().x, at([0.0, 440.0]).y);
                self.name(at, Align2::CENTER_CENTER, name, font);
            } else {
                let at = side.right_center() + vec2(4.0 * scale, 0.0);
                self.name(at, Align2::LEFT_CENTER, name, font);
            }
        }
    }

    fn band(&mut self, wired: f32, place: Rect) {
        let zoom = self.painter.ctx().zoom_factor();
        // Tout le bandeau tient dans la largeur : ce qui est donné en pixels de Windows ne grandit pas avec le texte.
        let scale = (place.width() / BAND).min(1.0);
        let left = place.center().x - BAND * scale / 2.0;
        let has_names = has_names(zoom);
        self.grid(place, pos2(left, place.top()), scale);
        let top = if has_names {
            place.top() + 9.0
        } else {
            place.center().y - SMALL_DEVICE * scale / 2.0
        };
        let middle = top + SMALL_DEVICE * scale / 2.0;
        let share = wired / CABLES * 4.0;
        for rank in 0..4 {
            let start = left + (73.0 + 94.0 * rank as f32) * scale;
            let wire = Wire {
                points: vec![pos2(start, middle), pos2(start + 40.0 * scale, middle)],
                width: STRONG * scale,
            };
            self.wire(&wire, (share - rank as f32).clamp(0.0, 1.0), scale);
        }
        for (rank, (kind, name)) in ROW.into_iter().enumerate() {
            let corner = pos2(left + (23.0 + 94.0 * rank as f32) * scale, top);
            let side = Rect::from_min_size(corner, Vec2::splat(SMALL_DEVICE * scale));
            let feed = match rank {
                0 => Feed::Source,
                4 => Feed::Always,
                rank => Feed::Cable(rank as f32),
            };
            self.device(kind, side, is_fed(feed, share));
            if has_names {
                let at = pos2(side.center().x, place.top() + 70.0);
                self.name(at, Align2::CENTER_CENTER, name, strong(12.5));
            }
        }
    }

    fn device(&mut self, kind: &'static str, place: Rect, is_fed: bool) {
        // En contraste élevé, un dessin pâle ne se verrait plus : les pointillés disent seuls ce qui reste à faire.
        let is_pale = !is_fed && self.palette.scene != Scene::Contrast;
        let opacity = if is_pale { 0.42 } else { 1.0 };
        self.pictures
            .paint(self.painter, Picture::Device(kind), place, is_pale, opacity);
    }

    /// Un nom, cerné de la couleur du plan : un câble peut passer derrière.
    fn name(&self, at: Pos2, align: Align2, text: &str, font: FontId) {
        let galley = self
            .painter
            .layout_no_wrap(text.to_owned(), font, self.palette.ink);
        let corner = align.anchor_size(at, galley.size()).min;
        let around = self.color(Token::Plan);
        for (x, y) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
            let shifted = corner + vec2(x, y) * 1.5;
            self.painter
                .galley_with_override_text_color(shifted, galley.clone(), around);
        }
        self.painter.galley(corner, galley, self.palette.ink);
    }

    /// Un câble posé jusqu'à cette part. Le reste est au crayon.
    fn wire(&self, wire: &Wire, part: f32, scale: f32) {
        let ink = self.palette.ink;
        if part < 1.0 {
            let pencil = Stroke::new(1.5, self.palette.border);
            self.painter
                .extend(Shape::dashed_line(&wire.points, pencil, 3.0, 5.0));
        }
        if part <= 0.0 {
            return;
        }
        let (points, heading) = cut(&wire.points, part);
        let (Some(first), Some(last)) = (points.first().copied(), points.last().copied()) else {
            return;
        };
        self.painter
            .add(Shape::line(points, Stroke::new(wire.width, ink)));
        let end = |at: Pos2| {
            let square = Rect::from_center_size(at, Vec2::splat(8.0 * scale));
            let around = Stroke::new(1.5, self.color(Token::Plan));
            self.painter.rect(square, 0, ink, around, StrokeKind::Outside);
        };
        end(first);
        if part >= 1.0 {
            end(last);
        } else {
            self.plug(last, heading, scale);
        }
    }

    /// La fiche qui voyage au bout du câble.
    fn plug(&self, at: Pos2, heading: Vec2, scale: f32) {
        let side = heading.rot90();
        let place = |x: f32, y: f32| at + (heading * x + side * y) * scale;
        let block = |from: f32, to: f32, half: f32| {
            let corners = [(from, -half), (to, -half), (to, half), (from, half)];
            corners.map(|(x, y)| place(x, y)).to_vec()
        };
        let ink = self.palette.ink;
        let around = Stroke::new(1.5, self.color(Token::Plan));
        for part in [block(-10.0, 1.5, 5.5), block(1.5, 5.0, 3.0)] {
            self.painter.add(Shape::convex_polygon(part, ink, Stroke::NONE));
        }
        for x in [-6.5, -3.0] {
            self.painter.line_segment([place(x, -3.0), place(x, 3.0)], around);
        }
    }

    /// Ce qui reste : les schémas de l'utilisateur.
    fn files(&mut self, names: &[String], folder: &str, place: Rect, is_band: bool) {
        let count = names.len().max(1) as f32;
        let side = if is_band { place.height() * 0.5 } else { 74.0 };
        let wide = (place.width() / 3.0).min(128.0);
        let left = place.center().x - wide * count / 2.0;
        let top = if is_band {
            place.top() + 6.0
        } else {
            place.top() + place.height() * 0.33
        };
        let has_names = !is_band || has_names(self.painter.ctx().zoom_factor());
        for (rank, name) in names.iter().enumerate() {
            let center = left + wide * (rank as f32 + 0.5);
            let icon = Rect::from_center_size(pos2(center, top + side / 2.0), Vec2::splat(side));
            self.pictures
                .paint(self.painter, Picture::Schema, icon, false, 1.0);
            if !has_names {
                continue;
            }
            let path = Path::new(name);
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            let extension = path.extension().unwrap_or_default().to_string_lossy();
            let mut lines = vec![stem.into_owned()];
            if !is_band {
                lines.push(format!(".{extension}"));
            }
            let mut below = icon.bottom() + 8.0;
            for line in lines {
                let mut job =
                    eframe::egui::text::LayoutJob::simple_singleline(line, regular(12.5), self.palette.ink);
                job.wrap = eframe::egui::text::TextWrapping::truncate_at_width(wide - 8.0);
                let galley = self.painter.layout_job(job);
                let height = galley.size().y;
                let corner = pos2(center - galley.size().x / 2.0, below);
                self.painter.galley(corner, galley, self.palette.ink);
                below += height + 1.0;
            }
        }
        if !is_band && !names.is_empty() {
            let mut job = eframe::egui::text::LayoutJob::simple_singleline(
                folder.to_owned(),
                theme::written(kyf_scene::font::Face::Mono, 12.5),
                self.palette.ink,
            );
            job.wrap = eframe::egui::text::TextWrapping::truncate_at_width(place.width() - 32.0);
            let galley = self.painter.layout_job(job);
            let corner = pos2(place.center().x - galley.size().x / 2.0, top + side + 66.0);
            self.painter.galley(corner, galley, self.palette.ink);
        }
    }
}

/// Vrai si cet équipement a ses couleurs.
fn is_fed(feed: Feed, wired: f32) -> bool {
    match feed {
        Feed::Source => wired > 0.0,
        Feed::Cable(rank) => wired >= rank,
        Feed::Always => true,
    }
}

/// Arrondit chaque coude.
fn rounded(corners: &[Pos2], radius: f32) -> Vec<Pos2> {
    let mut points = Vec::new();
    points.extend(corners.first());
    for around in corners.windows(3) {
        let [before, corner, after] = [around[0], around[1], around[2]];
        let (start, end) = (
            corner + (before - corner).normalized() * radius,
            corner + (after - corner).normalized() * radius,
        );
        for step in 0..=6 {
            let t = step as f32 / 6.0;
            points.push(start.lerp(corner, t).lerp(corner.lerp(end, t), t));
        }
    }
    if corners.len() > 1 {
        points.extend(corners.last());
    }
    points
}

/// Le début d'un tracé, jusqu'à cette part de sa longueur, et la direction au bout.
fn cut(points: &[Pos2], part: f32) -> (Vec<Pos2>, Vec2) {
    let length = |pair: &[Pos2]| (pair[1] - pair[0]).length();
    let mut left = points.windows(2).map(length).sum::<f32>() * part;
    let mut kept: Vec<Pos2> = points.first().copied().into_iter().collect();
    let mut heading = vec2(0.0, 1.0);
    for pair in points.windows(2) {
        let long = length(pair);
        if long <= 0.0 {
            continue;
        }
        heading = (pair[1] - pair[0]) / long;
        if left < long {
            kept.push(pair[0] + heading * left);
            return (kept, heading);
        }
        kept.push(pair[1]);
        left -= long;
    }
    (kept, heading)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_plan_compte_ses_cables() {
        for (percent, count) in [(0, 0), (15, 1), (40, 3), (62, 5), (85, 7), (99, 8), (100, 9)] {
            let plan = Plan::Wired(percent as f32 / 100.0);
            assert_eq!(super::count(&plan), Some(count), "{percent}");
        }
        assert_eq!(super::count(&Plan::InPlace), None);
    }

    #[test]
    fn un_equipement_prend_ses_couleurs_quand_son_cable_arrive() {
        let fed = |wired: f32| {
            let names = DEVICES.iter().filter(|device| is_fed(device.3, wired));
            names.map(|device| device.1).collect::<Vec<_>>()
        };
        assert_eq!(fed(0.0), ["Ce PC"]);
        assert_eq!(fed(0.1), ["Internet", "Ce PC"]);
        assert_eq!(
            fed(5.58),
            ["Internet", "FW-1", "SW-Core", "SRV-1", "SW-1", "NAS-1", "Ce PC"]
        );
        assert_eq!(fed(9.0).len(), DEVICES.len());
    }

    #[test]
    fn un_trace_se_coupe_a_sa_longueur() {
        let points = [pos2(0.0, 0.0), pos2(10.0, 0.0), pos2(10.0, 30.0)];
        let (kept, heading) = cut(&points, 0.5);
        assert_eq!(kept, [points[0], points[1], pos2(10.0, 10.0)]);
        assert_eq!(heading, vec2(0.0, 1.0));
        assert_eq!(cut(&points, 1.0).0, points);
    }

    /// Chaque clé du catalogue existe : sinon, un dessin neutre prendrait sa place sans rien dire.
    #[test]
    fn chaque_equipement_a_son_dessin() {
        let generic = kyf_ui::drawings::device("", 32).unwrap();
        for Device(kind, ..) in DEVICES {
            let drawn = kyf_ui::drawings::device(kind, 32).unwrap();
            assert_ne!(drawn.pixels(), generic.pixels(), "{kind}");
        }
    }
}
