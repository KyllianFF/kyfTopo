//! Les renvois : le câble qui quitte la page, et le cadre qui dit où il continue.

use super::{Brush, CABLE_OUTLINE, Tips, kept, trace};
use eframe::egui::{
    Color32, CornerRadius, Rect, Shape, Stroke, StrokeKind, Vec2, epaint::RectShape, pos2, vec2,
};
use kyf_app::focus::Target;
use kyf_scene::exit::{CORNER, Exit, Form, PlacedExit};
use kyf_scene::{Point, Token, pale};

/// Le tour du cadre, puis sous le pointeur.
const LINES: (f32, f32) = (1.0, 2.0);
/// Le trait qui souligne le nom : sous sa ligne d'écriture, puis son épaisseur.
const UNDER: (f32, f32) = (2.5, 1.0);

impl Brush<'_> {
    /// Un renvoi.
    pub(super) fn exit(&mut self, exit: &Exit, target: Option<Target>) {
        let placed = self.view.exit(exit, true);
        if matches!(target, Some(Target::Exit(rank)) if self.focus.is_chosen_exit(rank)) {
            for (more, token) in CABLE_OUTLINE {
                let color = self.color(token);
                self.exit_outline(exit, target, more, color);
            }
        }
        self.cable(&placed.path, &exit.stroke, target);
        if let Some(tag) = &placed.tag {
            self.label(tag, target, 1.0, Point::default());
        }
        self.flush();
        self.exit_frame(exit, &placed, target);
    }

    /// Celui d'un équipement qui bouge, décalé de ce vecteur du plan.
    pub(super) fn carried_exit(&mut self, exit: &Exit, target: Target, by: Point) {
        let moved = Exit {
            from: Point::new(exit.from.x + by.x, exit.from.y + by.y),
            ..exit.clone()
        };
        self.exit(&moved, Some(target));
    }

    /// Son trait, plein et plus large de `more`.
    pub(super) fn exit_outline(&mut self, exit: &Exit, target: Option<Target>, more: f32, color: Color32) {
        let placed = self.view.exit(exit, true);
        let pen = self
            .screen
            .pen(&self.view, exit.stroke.width, self.relief.extra(target));
        let line = Stroke::new(self.screen.width(&pen) + more, color);
        self.steps.clear();
        let steps = &mut self.steps;
        let start = placed.path.draw(&pen, |step| steps.push(step));
        self.screen.flatten(start, &self.steps, &mut self.points);
        trace(&mut self.shapes, &mut self.points, line, Tips::Flat, true, 0.0);
    }

    pub(super) fn exit_frame(&mut self, exit: &Exit, placed: &PlacedExit, target: Option<Target>) {
        let Some(frame) = &placed.frame else { return };
        let is_lit = matches!(target, Some(Target::Exit(rank)) if self.exit == Some(rank));
        let place = self.screen.place(&self.view, frame);
        let shift = place.min.to_vec2() - vec2(frame.min.x as f32, frame.min.y as f32);
        let place = self.screen.snap(place);
        let (token, width) = if is_lit {
            (Token::Text, LINES.1)
        } else {
            (Token::Second, LINES.0)
        };
        // Les mêmes parts que dans une image : voir `kyf_render`.
        let edge = (kept::NAME, pale::cable(self.colors));
        let line = Stroke::new(width, self.faded(self.color(token), target, edge));
        let plan = self.color(Token::Plan);
        let corner = CornerRadius::same(CORNER as u8);
        self.shapes.push(Shape::Rect(RectShape::new(
            place,
            corner,
            plan,
            line,
            StrokeKind::Inside,
        )));
        let lines = placed.lines(exit);
        let ink = self.faded(
            self.color(Token::Text),
            target,
            (kept::NAME, pale::name(self.colors)),
        );
        if let Some((name, written)) = lines.first().filter(|_| is_lit) {
            let at = pos2(written.at.x as f32, written.at.y as f32 + UNDER.0) + shift;
            let width = (name.width() * written.size) as f32;
            let under = Rect::from_min_size(self.screen.round(at), vec2(width, UNDER.1));
            self.shapes.push(Shape::rect_filled(under, 0, ink));
        }
        self.lines(lines, shift, target, 1.0);
        if let Some(arrow) = &placed.arrow {
            self.arrow(self.screen.place(&self.view, arrow).center(), placed.form, ink);
        }
    }

    /// La flèche, dessinée : un trait et ses deux ailes.
    fn arrow(&mut self, center: eframe::egui::Pos2, form: Form, ink: Color32) {
        let center = if form == Form::Arrow {
            self.screen.round(center - Vec2::splat(0.5)) + Vec2::splat(0.5)
        } else {
            center
        };
        let (half, wing) = (4.5, 3.5);
        let line = Stroke::new(1.5, ink);
        let tip = center + vec2(half, 0.0);
        self.shapes
            .push(Shape::line_segment([center - vec2(half, 0.0), tip], line));
        let wings = [tip + vec2(-wing, -wing), tip, tip + vec2(-wing, wing)];
        self.shapes.push(Shape::line(wings.to_vec(), line));
    }
}
