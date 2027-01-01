//! L'aperçu de « Poser et relier » : l'équipement pâle à sa place, et son câble en tirets (planche 2F).
//!
//! Tout est à l'encre. Le magenta reste à ce qui est choisi, et au clavier.

use crate::drawings::Drawings;
use crate::plug::{self, crosses, leave, reach};
use crate::theme::{self, Palette, SMALL, strong};
use eframe::egui::{
    Color32, Painter, Pos2, Rect, Shape, Stroke, Ui, Vec2, pos2,
    text::{LayoutJob, TextWrapping},
    vec2,
};
use kyf_app::catalog::DeviceKind;
use kyf_app::device_side;
use kyf_app::model::{DeviceSize, ObjectId};
use kyf_app::session::Session;
use kyf_scene::{Point, SIMPLE_BELOW, Token, theme::Theme};

/// Ce que l'équipement garde de ses couleurs.
const PALE: f32 = 0.5;
/// Le câble : son épaisseur, ce que la couleur du plan laisse de chaque côté, ses tirets, et l'arrondi du coude.
const LINE: (f32, f32) = (2.2, 2.0);
const DASH: (f32, f32) = (7.0, 4.0);
const BEND: f32 = 8.0;
/// Entre un équipement et le bord de son cadre.
const FRAME: f32 = 6.0;
/// Entre une icône et le bout du câble.
const AWAY: f32 = 5.0;
/// Le nom d'un port : son écart avec le bout du câble, puis avec le trait, et sa largeur au plus.
const PORT: (f32, f32, f32) = (4.0, 6.0, 120.0);

/// Un équipement que l'on poserait, relié à un autre.
#[derive(Clone, Debug)]
pub struct Ghost {
    pub kind: &'static DeviceKind,
    /// Son centre, dans l'unité du plan.
    pub at: Point,
    pub from: ObjectId,
    /// Le port de l'équipement de départ, puis le sien.
    pub ports: [String; 2],
}

/// Sa place dans la fenêtre. `corner` : le coin du plan.
pub fn place(at: Point, session: &Session, corner: Pos2) -> Rect {
    let view = session.view();
    let center = view.to_screen(at);
    let side = device_side(DeviceSize::default()) * view.zoom;
    let center = corner + vec2(center.x as f32, center.y as f32);
    Rect::from_center_size(center, Vec2::splat(side as f32))
}

impl Ghost {
    /// Le peint sur le plan, sous les barres et les menus.
    pub fn show(&self, ui: &Ui, palette: &Palette, session: &Session, drawings: &mut Drawings) {
        let rect = ui.max_rect();
        let painter = ui.painter_at(rect);
        let icon = place(self.at, session, rect.min);
        let plan = theme::color(palette.scene, Token::Plan);
        let from = plug::places(session, &self.from, rect.min);
        let path = from.map(|(own, text)| route((framed(own, palette), text), icon));
        if let Some(path) = &path {
            let line = Stroke::new(LINE.0, palette.second);
            painter.line(path.clone(), Stroke::new(line.width + 2.0 * LINE.1, plan));
            painter.extend(Shape::dashed_line(path, line, DASH.0, DASH.1));
        }
        let mut pale = painter.clone();
        pale.multiply_opacity(PALE);
        drawings.learn([self.kind.key]);
        let side = device_side(DeviceSize::default());
        match session.view().square_side(side) {
            None => drawings.paint(&pale, self.kind.key, icon.center(), icon.width()),
            // Trop petit pour un dessin : le carré de sa couleur, comme sur le plan.
            Some(side) => {
                let square = Rect::from_center_size(icon.center(), Vec2::splat(side as f32));
                pale.rect_filled(square, 0, drawings.color(self.kind.key));
            }
        }
        if let Some(path) = &path
            && let ([first, second, ..], [.., before, last]) = (&path[..], &path[..])
        {
            let ends = [
                (&self.ports[0], [first, second, last]),
                (&self.ports[1], [last, before, first]),
            ];
            for (port, places) in ends {
                write(&painter, port, places.map(|place| *place), (palette.ink, plan));
            }
        }
        if drawings.late() {
            ui.ctx().request_repaint();
        }
    }
}

/// Le départ, avec le cadre de ce qui est choisi quand il se voit : de loin, et en contraste élevé. Le câble part de son bord.
pub fn framed(icon: Rect, palette: &Palette) -> Rect {
    let least = SIMPLE_BELOW as f32;
    if icon.width() >= least && palette.scene != Theme::Contrast {
        return icon;
    }
    let side = icon.width().max(least) + 2.0 * FRAME;
    Rect::from_center_size(icon.center(), Vec2::splat(side))
}

/// Le chemin du câble, du départ à l'équipement neuf : un seul coude, sans barrer ni les icônes ni le nom du départ. Face à face, il
/// va droit.
pub fn route((icon, text): (Rect, Option<Rect>), new: Rect) -> Vec<Pos2> {
    let (from, to) = (icon.center(), new.center());
    let side = |edge: Rect, axis: Vec2| edge.center() + axis * (edge.size() / 2.0 + Vec2::splat(AWAY));
    let toward = to - from;
    let (across, along) = (vec2(toward.x.signum(), 0.0), vec2(0.0, toward.y.signum()));
    let is_free = |path: &[Pos2]| {
        path.windows(2).all(|ends| {
            let ends = [ends[0], ends[1]];
            !crosses(ends, icon) && !crosses(ends, new) && !text.is_some_and(|text| crosses(ends, text))
        })
    };
    let bent = |first: Vec2, second: Vec2| {
        let (start, end) = (side(icon, first), side(new, -second));
        let corner = if first.x == 0.0 {
            pos2(from.x, to.y)
        } else {
            pos2(to.x, from.y)
        };
        // Un coude trop près d'un bout n'en est pas un.
        let is_open = (corner - start).dot(first) > BEND && (end - corner).dot(second) > BEND;
        (is_open && is_free(&[start, corner, end])).then(|| rounded(start, corner, end))
    };
    // Presque face à face, il n'y a pas la place d'un coude.
    let straight = |axis: Vec2, off: f32, edge: f32| {
        let path = [side(icon, axis), side(new, -axis)];
        let is_open = (path[1] - path[0]).dot(axis) > 0.0 && off.abs() < edge / 2.0 + AWAY + BEND;
        (is_open && is_free(&path)).then(|| path.to_vec())
    };
    bent(across, along)
        .or_else(|| bent(along, across))
        .or_else(|| straight(across, toward.y, new.height()))
        .or_else(|| straight(along, toward.x, new.width()))
        .unwrap_or_else(|| {
            let start = leave(icon, text, to);
            vec![start, reach(new, None, start)]
        })
}

/// Deux traits droits, et l'arrondi qui les joint.
fn rounded(start: Pos2, corner: Pos2, end: Pos2) -> Vec<Pos2> {
    const STEPS: u8 = 6;
    let (from, to) = (
        corner + (start - corner).normalized() * BEND,
        corner + (end - corner).normalized() * BEND,
    );
    let bend = (0..=STEPS).map(|step| {
        let share = f32::from(step) / f32::from(STEPS);
        from.lerp(corner, share).lerp(corner.lerp(to, share), share)
    });
    [start].into_iter().chain(bend).chain([end]).collect()
}

/// Le nom d'un port, près de son bout de câble : au-dessus d'un trait couché, à côté d'un trait debout, vers l'autre équipement. La
/// ligne « / » est de l'autre côté. Les places : ce bout, le point d'après, et l'autre bout.
fn write(painter: &Painter, port: &str, [end, next, other]: [Pos2; 3], (ink, plan): (Color32, Color32)) {
    let mut job = LayoutJob::simple_singleline(port.to_owned(), strong(SMALL), ink);
    job.wrap = TextWrapping::truncate_at_width(PORT.2);
    let galley = painter.layout_job(job);
    let (size, away) = (galley.size(), next - end);
    let at = if away.x.abs() >= away.y.abs() {
        let left = if away.x > 0.0 {
            end.x + PORT.0
        } else {
            end.x - PORT.0 - size.x
        };
        pos2(left, end.y - PORT.1 - size.y)
    } else {
        let top = if away.y > 0.0 {
            end.y + PORT.0
        } else {
            end.y - PORT.0 - size.y
        };
        let left = if other.x < end.x {
            end.x - PORT.1 - size.x
        } else {
            end.x + PORT.1
        };
        pos2(left, top)
    };
    let back = Rect::from_min_size(at, size).expand2(vec2(2.0, 0.0));
    painter.rect_filled(back, 0, plan);
    painter.galley(at, galley, ink);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tout autour, le câble ne barre ni les deux icônes, ni le nom du départ, et il arrive au bord des deux.
    #[test]
    fn le_cable_de_l_apercu_ne_barre_rien() {
        let icon = Rect::from_center_size(pos2(500.0, 400.0), Vec2::splat(52.0));
        let texts = [
            None,
            Some(Rect::from_min_size(pos2(530.0, 385.0), vec2(120.0, 34.0))),
            Some(Rect::from_min_size(pos2(440.0, 430.0), vec2(120.0, 34.0))),
        ];
        for text in texts {
            let own = text.map_or(icon, |text| icon.union(text)).expand(60.0);
            for step in 0..360 {
                for far in [170.0, 300.0, 900.0] {
                    let to = icon.center() + far * Vec2::angled((step as f32).to_radians());
                    if own.contains(to) {
                        continue;
                    }
                    let new = Rect::from_center_size(to, Vec2::splat(52.0));
                    let path = route((icon, text), new);
                    for ends in path.windows(2) {
                        let ends = [ends[0], ends[1]];
                        assert!(!crosses(ends, icon) && !crosses(ends, new), "{text:?} {to:?}");
                        assert!(!text.is_some_and(|text| crosses(ends, text)), "{text:?} {to:?}");
                    }
                    assert!(new.expand(AWAY + 1.0).contains(path[path.len() - 1]));
                }
            }
        }
        // La maquette : à plat depuis le départ, puis debout.
        let new = Rect::from_center_size(pos2(100.0, 300.0), Vec2::splat(52.0));
        let path = route((icon, None), new);
        assert_eq!(
            (path[0], path[path.len() - 1]),
            (pos2(469.0, 400.0), pos2(100.0, 331.0))
        );
        assert_eq!(path.len(), 9);
    }
}
