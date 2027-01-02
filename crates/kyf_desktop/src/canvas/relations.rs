//! Les relations : un arc fin en tirets courts sous tout le reste, et leurs mots par-dessus les câbles.
//!
//! Le trait, les tirets et la flèche ont une taille d'écran : ils ne grossissent pas avec le zoom.

use super::{Brush, kept};
use crate::theme::{self, Palette};
use eframe::egui::{Color32, Mesh, Painter, Pos2, Shape, Stroke, pos2, vec2};
use kyf_app::session::Session;
use kyf_app::session::relations::{Leading, Seen, Strength};
use kyf_scene::exit::Exit;
use kyf_scene::relation::{DASH, Ink, Relation, dashes};
use kyf_scene::{Point, Rect, Token, pale};

/// Tirets dessinés un par un, au plus. Au-delà, ils se dessinent d'un seul bloc, sans bords adoucis.
const MOST_SMOOTH: usize = 6_000;
/// Tirets dessinés en tout, au plus : au-delà, ils s'allongent.
const MOST: usize = 60_000;
/// Autour de la fenêtre, ce qui se dessine encore.
const AROUND: f64 = 4.0;

/// Le trait d'une relation de cette force.
fn ink(strength: Strength) -> Ink {
    match strength {
        Strength::Strong => Ink::STRONG,
        Strength::Plain | Strength::Pale => Ink::PLAIN,
    }
}

impl Brush<'_> {
    /// La part de sa couleur que garde cette relation. Au survol d'un équipement, celles des autres pâlissent avec le reste du plan.
    fn relation_share(&self, own: &Seen<'_>, kept: f32) -> f32 {
        let is_near = own
            .relation
            .ends
            .iter()
            .any(|end| self.focus.mark(*end).is_some());
        let share = if is_near || !self.focus.fades() {
            1.0
        } else {
            1.0 - self.relief.paleness(None) * (1.0 - kept)
        };
        match own.strength {
            Strength::Pale => share.min(pale::RELATION as f32),
            Strength::Plain | Strength::Strong => share,
        }
    }

    /// Les arcs et leurs flèches. Rend leur nombre.
    pub(super) fn relations(&mut self, all: &[Seen<'_>]) -> usize {
        let screen = Rect::from_points(
            Point::default(),
            Point::new(f64::from(self.rect.width()), f64::from(self.rect.height())),
        );
        let screen = screen.expand(AROUND);
        let placed = all.iter().filter_map(|own| {
            let placed = self.view.relation(&own.relation)?;
            placed.bounds().intersects(&screen).then_some((own, placed))
        });
        let placed: Vec<_> = placed.collect();
        let period = DASH.0 + DASH.1;
        // Un arc ne montre pas plus de tirets que la diagonale de la fenêtre n'en porte, à peu près.
        let widest = screen.width() + screen.height();
        let length = |placed: &kyf_scene::relation::PlacedRelation| {
            let [a, bend, b] = placed.curve;
            let length = (a.x - bend.x).hypot(a.y - bend.y) + (bend.x - b.x).hypot(bend.y - b.y);
            length.min(widest)
        };
        let count = placed.iter().map(|(_, placed)| length(placed)).sum::<f64>() / period;
        let longer = (count / MOST as f64).max(1.0);
        let dash = (DASH.0 * longer, DASH.1 * longer);
        let mut mesh =
            (count > MOST_SMOOTH as f64).then(|| Mesh::with_texture(eframe::egui::TextureId::default()));
        for (own, placed) in &placed {
            let ink = ink(own.strength);
            let color = self.pale(self.color(ink.token), self.relation_share(own, kept::DRAWING));
            let line = Stroke::new(ink.line as f32, color);
            let (corner, shapes) = (self.on_screen(), &mut self.shapes);
            dashes(placed.line(), dash, &screen, |piece| match &mut mesh {
                Some(mesh) => {
                    if let (Some(a), Some(b)) = (piece.first(), piece.last()) {
                        bar(mesh, corner(*a), corner(*b), line);
                    }
                }
                None => shapes.push(Shape::line(piece.iter().map(|at| corner(*at)).collect(), line)),
            });
            for arrow in placed.arrows.iter().flatten() {
                let points = arrow.iter().map(|at| corner(*at));
                let line = Stroke::new(ink.arrow as f32, color);
                match &mut mesh {
                    Some(mesh) => {
                        let points: Vec<Pos2> = points.collect();
                        for ends in points.windows(2) {
                            bar(mesh, ends[0], ends[1], line);
                        }
                    }
                    None => shapes.push(Shape::line(points.collect(), line)),
                }
            }
        }
        self.shapes.extend(mesh.map(Shape::from));
        placed.len()
    }

    /// Leurs mots, sur la couleur du plan, sans cadre.
    pub(super) fn relation_words(&mut self, all: &[Seen<'_>]) {
        self.flush();
        for own in all {
            let Some(word) = &own.relation.word else { continue };
            let Some(placed) = self.view.label(word) else {
                continue;
            };
            let share = self.relation_share(own, kept::NAME);
            let back = self.screen.place(&self.view, &placed.place);
            let shift = back.min.to_vec2() - vec2(placed.place.min.x as f32, placed.place.min.y as f32);
            let back = self.screen.snap(back);
            if !back.intersects(self.rect) {
                continue;
            }
            let plan = self.color(Token::Plan);
            self.shapes.push(Shape::rect_filled(back, 0, plan));
            // La cible de personne : rien d'autre ne la pâlit.
            self.texts(placed.lines(word), shift, |color: Color32| {
                color.lerp_to_gamma(plan, 1.0 - share)
            });
        }
    }

    /// Les renvois des relations de l'équipement choisi vers d'autres pages : ceux d'un câble, avec le trait d'une relation.
    pub(super) fn leading(&mut self, all: &[Leading]) {
        for own in all {
            let zoom = self.view.zoom;
            let mut exit: Exit = own.exit.clone();
            // Son trait et ses tirets gardent leur taille à l'écran.
            exit.stroke.width = Ink::STRONG.line / zoom;
            exit.stroke.dash = Some([DASH.0, DASH.1, DASH.0, DASH.1].map(|part| part / zoom));
            let placed = self.view.exit(&exit, true);
            self.cable(&placed.path, &exit.stroke, None);
            self.flush();
            self.exit_frame(&exit, &placed, None);
        }
    }

    /// De la place d'un point donnée par `view` à celle de la fenêtre, avec le même décalage entier que le reste.
    fn on_screen(&self) -> impl Fn(Point) -> Pos2 + use<> {
        let origin = self
            .screen
            .place(&self.view, &Rect::from_points(Point::default(), Point::default()))
            .min;
        move |at: Point| origin + vec2(at.x as f32, at.y as f32)
    }
}

/// Une relation toute droite, pour la légende, aussi longue que le trait d'un support.
pub fn sample(painter: &Painter, palette: &Palette, from: Pos2, is_mutual: bool) {
    let at = |at: Pos2| Point::new(f64::from(at.x), f64::from(at.y));
    let ends = [at(from), at(from + vec2(crate::cables::SAMPLE.1, 0.0))];
    let Some(placed) = Relation::sample(ends, is_mutual) else {
        return;
    };
    let (ink, back) = (Ink::PLAIN, |at: Point| pos2(at.x as f32, at.y as f32));
    let color = theme::color(palette.scene, ink.token);
    let zone = placed.bounds().expand(AROUND);
    dashes(placed.line(), DASH, &zone, |piece| {
        let line = piece.iter().map(|at| back(*at)).collect();
        painter.add(Shape::line(line, Stroke::new(ink.line as f32, color)));
    });
    for arrow in placed.arrows.iter().flatten() {
        let line = arrow.iter().map(|at| back(*at)).collect();
        painter.add(Shape::line(line, Stroke::new(ink.arrow as f32, color)));
    }
}

/// Un tiret droit, sans bord adouci.
fn bar(mesh: &mut Mesh, a: Pos2, b: Pos2, line: Stroke) {
    let along = (b - a).normalized() * line.width / 2.0;
    let side = vec2(-along.y, along.x);
    let first = mesh.vertices.len() as u32;
    for pos in [a - side, b - side, b + side, a + side] {
        mesh.colored_vertex(pos, line.color);
    }
    mesh.add_triangle(first, first + 1, first + 2);
    mesh.add_triangle(first, first + 2, first + 3);
}

/// Ce que montre un plan de ses relations.
pub(super) struct Related<'a> {
    pub all: Vec<Seen<'a>>,
    pub leading: &'a [Leading],
}

impl<'a> Related<'a> {
    pub fn of(session: &'a Session) -> Self {
        Self {
            all: session.seen_relations(),
            leading: session.leading_relations(),
        }
    }
}
