//! Le plan : ce qu'on y voit et les gestes qu'on y fait.
//!
//! La scène est peinte telle quelle à chaque image, à la taille finale en pixels physiques : le texte est mis en
//! page à cette taille, jamais agrandi. Rien n'est repeint tant que rien ne bouge.

use crate::drawings::{Drawings, WHITE, push_quad};
use crate::relief::{self, FRAME, Raised, Relief, kept};
use crate::theme::{self, Palette};
use eframe::egui::{
    self, Color32, CursorIcon, Key, PointerButton, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind,
    TextureId, Ui, Vec2, WidgetInfo, accesskit, epaint::Mesh, pos2, text::LayoutJob, vec2,
};
use kyf_app::device_side;
use kyf_app::focus::{Mark, Target};
use kyf_app::model::DeviceSize;
use kyf_app::session::{Session, Shown};
use kyf_scene::label::{Align, FRAME_CORNER, FRAME_LINE as LABEL_LINE, Label, Side, TEXT_SIZE};
use kyf_scene::path::{Ellipse, Pen, Step};
use kyf_scene::{Point, SIMPLE_BELOW, Token, View};

/// Ce qui touche presque l'écran est peint aussi : les places sont arrondies au pixel, et un carré simplifié peut
/// dépasser d'un pixel de son dessin. En pixels logiques.
const MARGIN: f64 = 2.0;
/// Ce dont un relief dépasse de son dessin, au plus : liseré, forme décalée et soulèvement. En pixels logiques.
const RELIEF: f32 = 12.0;
/// Temps sans événement après lequel un geste de pavé tactile est fini, en secondes.
const GESTURE: f64 = 0.3;
/// Temps sans zoom après lequel le plan est rendu à sa taille exacte, en secondes.
const SETTLE: f64 = 0.12;
/// Zoom par pixel de molette. Un cran de 40 pixels fait environ 20 %.
const WHEEL: f64 = 0.0045;
/// Épaisseur, en pixels physiques, à partir de laquelle un bout rond se distingue d'un bout droit.
const ROUND_FROM: f32 = 3.0;
/// Cosinus de l'angle au-delà duquel un point d'un trait est un angle vif.
const SHARP: f32 = 0.7;
/// Entre un équipement de couleur et le cadre de ce qui est choisi, en pixels.
const FRAME_AWAY: f32 = 6.0;
/// Épaisseur de ce cadre au-dehors.
const FRAME_LINE: f32 = 2.0;
/// Largeur et hauteur d'une bulle, au plus : signes par ligne en pixels, puis lignes.
const BUBBLE: (f32, usize) = (360.0, 14);
/// Marges dans une bulle, puis entre elle et son étiquette.
const BUBBLE_PAD: (Vec2, f32) = (vec2(8.0, 6.0), 5.0);
/// Pas du quadrillage dans l'unité du plan.
const GRID: f64 = 24.0;

/// L'état du plan d'une image à l'autre.
#[derive(Default)]
pub struct Canvas {
    zoom: Option<f64>,
    zoomed_at: Option<f64>,
    /// Heure du dernier défilement d'un pavé tactile, tant que son geste dure.
    touchpad: Option<f64>,
    relief: Relief,
    /// Où est le pointeur, s'il survole quelque chose.
    pointer: Option<Point>,
    /// Nombre d'éléments peints à la dernière image.
    pub painted: usize,
}

impl Canvas {
    /// Pose le plan sur toute la place. `locked` : les gestes sont ignorés, un essai est en cours.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        session: &mut Session,
        drawings: &mut Drawings,
        locked: bool,
    ) -> Response {
        // Pas d'arrêt du clavier ici : la recherche mène aux équipements.
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::CLICK | Sense::DRAG);
        response.widget_info(|| {
            let document = session.document();
            WidgetInfo::labeled(
                accesskit::Role::Canvas,
                true,
                format!(
                    "Plan : {}, {} équipements, {} câbles",
                    document.title(),
                    document.devices().len(),
                    document.links().len()
                ),
            )
        });
        if !locked {
            self.gestures(ui, &response, rect, session);
        }
        let moving = self.zooming(ui, session.view().zoom);
        self.hover(&response, rect, session, moving || locked);
        self.paint(ui, rect, session, drawings, moving);
        response
    }

    fn gestures(&mut self, ui: &Ui, response: &Response, rect: Rect, session: &mut Session) {
        let local = |pos| local(rect, pos);
        let hand = !ui.ctx().egui_wants_keyboard_input() && ui.input(|input| input.key_down(Key::Space));

        if response.dragged_by(PointerButton::Primary) || response.dragged_by(PointerButton::Middle) {
            let delta = response.drag_delta();
            session.pan_by(f64::from(delta.x), f64::from(delta.y));
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        } else if hand && response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }
        if response.clicked()
            && !hand
            && let Some(pos) = response.interact_pointer_pos()
        {
            session.select_at(local(pos));
        }

        let Some(pointer) = response.hover_pos() else {
            return;
        };
        self.wheel(ui);
        let (scroll, pinch) = ui.input(|input| (input.smooth_scroll_delta(), input.zoom_delta()));
        // Pincer, ou Ctrl et la molette. egui met alors le défilement à zéro.
        if pinch != 1.0 {
            session.zoom_by(f64::from(pinch), local(pointer));
        }
        if self.touchpad.is_some() {
            session.pan_by(f64::from(scroll.x), f64::from(scroll.y));
        } else {
            session.pan_by(f64::from(scroll.x), 0.0);
            if scroll.y != 0.0 {
                session.zoom_by((f64::from(scroll.y) * WHEEL).exp(), local(pointer));
            }
        }
    }

    /// Reconnaît un pavé tactile à ses événements.
    ///
    /// Windows compte tout en crans : une molette ordinaire en envoie des entiers, un pavé des fractions. Un geste de
    /// pavé peut tomber juste sur un cran entier : d'où la mémoire de quelques dixièmes de seconde. Certaines souris
    /// à défilement fin envoient aussi des fractions : leur molette déplace le plan, et Ctrl la fait zoomer.
    fn wheel(&mut self, ui: &Ui) {
        let (now, scrolled, fine) = ui.input(|input| {
            let (mut scrolled, mut fine) = (false, false);
            for event in &input.events {
                if let egui::Event::MouseWheel { unit, delta, .. } = event {
                    scrolled = true;
                    fine |= match unit {
                        egui::MouseWheelUnit::Point => true,
                        egui::MouseWheelUnit::Line => (*delta - delta.round()).length() > 1e-3,
                        egui::MouseWheelUnit::Page => false,
                    };
                }
            }
            (input.time, scrolled, fine)
        });
        if scrolled {
            let going = self.touchpad.is_some_and(|at| now - at < GESTURE);
            self.touchpad = (fine || going).then_some(now);
        }
    }

    /// Vrai pendant un zoom et juste après. Demande une dernière image pour le rendu exact.
    fn zooming(&mut self, ui: &Ui, zoom: f64) -> bool {
        let now = ui.input(|input| input.time);
        if self.zoom.replace(zoom).is_some_and(|before| before != zoom) {
            self.zoomed_at = Some(now);
        }
        let left = self.zoomed_at.map_or(0.0, |at| at + SETTLE - now);
        if left > 0.0 {
            ui.ctx().request_repaint_after_secs(left as f32);
            true
        } else {
            self.zoomed_at = None;
            false
        }
    }

    /// Ce qui est sous le pointeur, sauf pendant un geste ou un zoom, et hors du plan.
    fn hover(&mut self, response: &Response, rect: Rect, session: &mut Session, busy: bool) {
        let now = response.ctx.input(|input| input.time);
        // Un pavé ne dit pas quand ses doigts se lèvent : le survol revient après un court silence.
        let gesture = self.touchpad.map_or(0.0, |at| GESTURE - (now - at));
        if gesture > 0.0 {
            response.ctx.request_repaint_after_secs(gesture as f32);
        }
        let still = !busy && !response.dragged() && gesture <= 0.0;
        let pointer = response.hover_pos().filter(|_| still);
        self.pointer = pointer.map(|pos| local(rect, pos));
        session.hover_at(self.pointer);
    }

    fn paint(&mut self, ui: &Ui, rect: Rect, session: &Session, drawings: &mut Drawings, moving: bool) {
        let ctx = ui.ctx();
        let view = session.view();
        // Zéro : l'utilisateur ne veut pas d'animations. `native` le lit dans Windows.
        let still = ui.style().animation_time == 0.0;
        self.relief.update(
            session.plan(),
            session.focus(),
            ui.input(|input| input.time),
            still,
        );
        let entire = session.entire(self.pointer);
        let bubble = session.hovered().filter(|_| entire.is_some());
        self.relief
            .reveal(session.revealed().map(|(_, target)| target), bubble, still);
        let screen = Screen::new(&view, rect, f64::from(ctx.pixels_per_point()));
        let sides = [DeviceSize::Small, DeviceSize::Normal, DeviceSize::Large];
        drawings.begin(sides.map(|size| device_side(size) * screen.scale), moving);

        let mut brush = Brush {
            ctx,
            rect,
            view,
            screen,
            colors: theme::plan(ctx.theme()),
            relief: &self.relief,
            drawings,
            moving,
            still,
            shapes: Vec::new(),
            quads: Mesh::default(),
            points: Vec::new(),
            steps: Vec::new(),
        };
        let painter = ui.painter_at(rect);
        painter.add(grid(&brush.screen, rect, brush.color(Token::Grid)));
        let mut painted = 0;
        // Les câbles qui ressortent passent devant les autres : aucun câble pâli ne les coupe.
        let mut raised = Vec::new();
        let relief = &self.relief;
        let shown = session.shown(MARGIN, f64::from(RELIEF), |target| {
            relief.raised(target).is_some()
        });
        let uncovered = relief.uncovered();
        for shown in shown {
            let Shown {
                item,
                target,
                covered,
            } = shown;
            if covered && uncovered <= 0.0 {
                continue;
            }
            painted += 1;
            let cable = matches!(
                item.shape,
                kyf_scene::Shape::Path { .. } | kyf_scene::Shape::Ring { .. }
            );
            if cable && self.relief.extra(target) > 0.0 {
                raised.push((item, target));
                continue;
            }
            if !cable {
                for (item, target) in raised.drain(..) {
                    brush.item(item, target, 1.0);
                }
            }
            brush.item(item, target, if covered { uncovered } else { 1.0 });
        }
        for (item, target) in raised {
            brush.item(item, target, 1.0);
        }
        // Par-dessus tout : ce que le survol révèle.
        for (item, target) in session.revealed() {
            painted += 1;
            brush.item(item, Some(target), relief.arrived(target));
        }
        brush.flush();
        painter.extend(brush.shapes);
        let (screen, selection_color, plan) = (
            brush.screen,
            color(brush.colors, Token::Selection),
            color(brush.colors, Token::Plan),
        );
        if let Some((place, text)) = entire {
            let place = screen.place(&view, &place);
            bubble_over(&painter, rect, place, text, self.relief.bubble());
        }
        self.painted = painted;
        if drawings.late() {
            ctx.request_repaint();
        }
        match self.relief.next() {
            Some(left) if left > 0.0 => ctx.request_repaint_after_secs(left as f32),
            Some(_) => ctx.request_repaint(),
            None => {}
        }
        selection(ui, rect, session, drawings, &screen, selection_color, plan);
    }
}

fn color(colors: kyf_scene::theme::Theme, token: Token) -> Color32 {
    rgb(colors.color(token))
}

fn rgb([red, green, blue]: kyf_scene::theme::Rgb) -> Color32 {
    Color32::from_rgb(red, green, blue)
}

/// Une position de la fenêtre, depuis le coin du plan.
fn local(rect: Rect, pos: Pos2) -> Point {
    Point::new(f64::from(pos.x - rect.left()), f64::from(pos.y - rect.top()))
}

/// De quoi peindre une image du plan.
struct Brush<'a> {
    ctx: &'a egui::Context,
    rect: Rect,
    view: View,
    screen: Screen,
    colors: kyf_scene::theme::Theme,
    relief: &'a Relief,
    drawings: &'a mut Drawings,
    /// Un zoom est en cours.
    moving: bool,
    /// Aucune animation : les icônes ne se soulèvent pas.
    still: bool,
    shapes: Vec<Shape>,
    quads: Mesh,
    /// Les points et les étapes du câble en cours : les mêmes listes servent à tous.
    points: Vec<Pos2>,
    steps: Vec<Step>,
}

impl Brush<'_> {
    fn color(&self, token: Token) -> Color32 {
        color(self.colors, token)
    }

    /// Une couleur pâlie : mêlée à celle du plan, donc opaque. `kept` : ce qu'elle garde d'elle-même au plus pâle.
    fn faded(&self, color: Color32, target: Option<Target>, kept: f32) -> Color32 {
        let away = self.relief.paleness(target) * (1.0 - kept);
        if away > 0.0 {
            color.lerp_to_gamma(self.color(Token::Plan), away)
        } else {
            color
        }
    }

    fn flush(&mut self) {
        flush(&mut self.shapes, &mut self.quads);
    }

    /// Pose un rectangle de cette texture, à la suite des précédents.
    fn quad(&mut self, texture: TextureId, place: Rect, uv: Rect, tint: Color32) {
        if self.quads.texture_id != texture {
            self.flush();
            self.quads.texture_id = texture;
        }
        push_quad(&mut self.quads, place, uv, tint);
    }

    /// `share` : la part visible d'une étiquette ; tout le reste se dessine en entier.
    fn item(&mut self, item: &kyf_scene::Item, target: Option<Target>, share: f32) {
        match &item.shape {
            kyf_scene::Shape::Path { path, stroke } => self.cable(path, stroke, target),
            kyf_scene::Shape::Ring { ellipse, stroke } => {
                let pen = self
                    .screen
                    .pen(&self.view, stroke.width, self.relief.extra(target));
                let color = self.faded(self.color(stroke.token), target, kept::DRAWING);
                let line = Stroke::new(self.screen.width(&pen), color);
                let outline = self.screen.outline(ellipse, &pen);
                self.shapes.push(Shape::closed_line(outline, line));
            }
            kyf_scene::Shape::Icon { kind, rect } => self.icon(kind, rect, target),
            kyf_scene::Shape::Label(label) => self.label(label, target, share),
        }
    }

    fn cable(&mut self, path: &kyf_scene::path::Path, stroke: &kyf_scene::Stroke, target: Option<Target>) {
        let screen = &self.screen;
        let pen = screen.pen(&self.view, stroke.width, self.relief.extra(target));
        let color = self.faded(self.color(stroke.token), target, kept::DRAWING);
        let line = Stroke::new(screen.width(&pen), color);
        let round = (pen.width + pen.extra) as f32 >= ROUND_FROM;
        let fringe = 0.5 / screen.density as f32;
        let (shapes, points, steps) = (&mut self.shapes, &mut self.points, &mut self.steps);
        if let Some(dash) = self.view.dash(stroke) {
            let tips = match (dash.flat, round) {
                (true, _) => Tips::Flat,
                (false, true) => Tips::Round,
                (false, false) => Tips::Longer,
            };
            path.dashes(
                &pen,
                &dash.scaled(screen.density),
                &screen.zone(self.rect),
                |start, steps| {
                    screen.flatten(start, steps, points);
                    trace(shapes, points, line, tips, round, fringe);
                },
            );
        } else {
            steps.clear();
            let start = path.draw(&pen, |step| steps.push(step));
            screen.flatten(start, steps, points);
            let tips = if round { Tips::Round } else { Tips::Flat };
            trace(shapes, points, line, tips, round, fringe);
        }
    }

    fn icon(&mut self, kind: &str, rect: &kyf_scene::Rect, target: Option<Target>) {
        let place = self.screen.drawing(rect, !self.moving);
        let raised = self.relief.raised(target);
        // Un relief dépasse de son dessin.
        let reach = if raised.is_some() { RELIEF } else { 0.0 };
        if !place.expand(reach).intersects(self.rect) {
            return;
        }
        // Trop petit, ou illisible : un carré de sa couleur.
        let small = self.view.square_side(rect.width());
        let side = rect.width() * self.screen.scale;
        let sprite = if small.is_some() {
            None
        } else {
            self.drawings.sprite(self.ctx, kind, side)
        };
        let Some(sprite) = sprite else {
            let side = small.map_or(rect.width(), |side| side / self.view.zoom);
            let square = kyf_scene::Rect::square(rect.center(), side);
            let square = self.screen.drawing(&square, true);
            let color = self.faded(self.drawings.color(kind), target, kept::SQUARE);
            self.quad(TextureId::default(), square, WHITE, color);
            if let Some([_, hovered, _]) = raised.map(|raised| raised.shares)
                && hovered > 0.0
            {
                let (away, width) = FRAME;
                let line = Stroke::new(width, self.color(Token::Text).gamma_multiply(hovered));
                self.flush();
                let frame = Shape::rect_stroke(square.expand(away), 0, line, StrokeKind::Middle);
                self.shapes.push(frame);
            }
            return;
        };
        let place = match raised {
            Some(raised) => self.relief(kind, place, side, raised),
            None => place,
        };
        let paleness = self.relief.paleness(target);
        let share = 1.0 - paleness * (1.0 - kept::DRAWING);
        if share < 1.0 {
            // Un fond de la couleur du plan et de la même forme : rien ne se voit au travers d'une icône pâlie.
            self.quad(sprite.texture, place, sprite.shade, self.color(Token::Plan));
        }
        self.quad(
            sprite.texture,
            place,
            sprite.uv,
            Color32::WHITE.gamma_multiply(share),
        );
    }

    /// Peint le relief d'une icône, et rend la place où la poser.
    fn relief(&mut self, kind: &str, place: Rect, side: f64, raised: Raised) -> Rect {
        let density = self.screen.density as f32;
        let mut lift = Vec2::ZERO;
        if !self.still {
            for (mark, share) in Mark::ALL.into_iter().zip(raised.shares) {
                lift += relief::style(mark).lift * share;
            }
            if raised.settled {
                // L'icône reste posée pixel pour pixel.
                lift = (lift * density).round() / density;
            }
        }
        let place = place.translate(lift);
        for (mark, share) in Mark::ALL.into_iter().zip(raised.shares) {
            if share <= 0.0 {
                continue;
            }
            let style = relief::style(mark);
            let radii = [style.gap, style.gap + style.line].map(|radius| radius * density);
            let Some(rim) = self.drawings.rim(self.ctx, kind, side, radii) else {
                continue;
            };
            let whole = place.expand(place.width() * rim.margin);
            let [inside, outside] = rim.uv;
            let (line, plan) = (self.color(style.token), self.color(Token::Plan));
            if let Some((away, part)) = style.shadow {
                let color = plan.lerp_to_gamma(line, part);
                let away = if self.still { away } else { away * share };
                self.quad(
                    rim.texture,
                    whole.translate(away),
                    outside,
                    color.gamma_multiply(share),
                );
            }
            self.quad(rim.texture, whole, outside, line.gamma_multiply(share));
            self.quad(rim.texture, whole, inside, plan.gamma_multiply(share));
        }
        place
    }

    fn label(&mut self, label: &Label, target: Option<Target>, share: f32) {
        let Some(placed) = self.view.label(label) else {
            return;
        };
        self.flush();
        let back = self.screen.place(&self.view, &placed.place);
        let shift = back.min.to_vec2() - vec2(placed.place.min.x as f32, placed.place.min.y as f32);
        let plan = self.color(Token::Plan).gamma_multiply(share);
        if let Some(stack) = &placed.stack {
            let stack = self.screen.snap(self.screen.place(&self.view, stack));
            self.shapes.push(Shape::rect_filled(stack, 0, plan));
        }
        let back = self.screen.snap(back);
        if let Some(frame) = label.frame {
            let faded = |color| self.faded(color, target, kept::NAME).gamma_multiply(share);
            let fill = if frame.tinted {
                faded(rgb(self.colors.tint(frame.token)))
            } else {
                plan
            };
            let line = Stroke::new(LABEL_LINE as f32, faded(self.color(frame.token)));
            self.shapes.push(Shape::Rect(egui::epaint::RectShape::new(
                back,
                FRAME_CORNER as f32,
                fill,
                line,
                StrokeKind::Inside,
            )));
        } else {
            self.shapes.push(Shape::rect_filled(back, 0, plan));
        }
        for (line, written) in placed.lines(label) {
            // Pendant un zoom, la taille avance par pixels entiers : les lettres déjà rendues resservent. Elle est
            // arrondie en dessous : un texte ne sort jamais de sa place.
            let pixels = written.size * self.screen.density;
            let pixels = if self.moving { pixels.floor() } else { pixels };
            let font = theme::written(line.face(), (pixels / self.screen.density) as f32);
            // Mis en page sans couleur : un nom qui pâlit n'est pas remis en page.
            let galley = self
                .ctx
                .fonts_mut(|fonts| fonts.layout_no_wrap(line.text().to_owned(), font, Color32::PLACEHOLDER));
            let before = match written.align {
                Align::Start => 0.0,
                Align::Middle => galley.size().x / 2.0,
                Align::End => galley.size().x,
            };
            let at = pos2(
                written.at.x as f32 - before,
                written.at.y as f32 - baseline(&galley),
            );
            let corner = self.screen.round(at + shift);
            let color = self.faded(self.color(line.token()), target, kept::NAME);
            let color = color.gamma_multiply(share);
            self.shapes.push(Shape::galley(corner, galley, color));
        }
    }
}

/// Le passage du plan aux pixels physiques. Le décalage est entier : au déplacement, tout glisse ensemble.
struct Screen {
    corner: Pos2,
    /// Pixels physiques par pixel logique.
    density: f64,
    /// Pixels physiques par unité du plan.
    scale: f64,
    offset: Point,
}

impl Screen {
    fn new(view: &View, rect: Rect, density: f64) -> Self {
        let scale = view.zoom * density;
        Self {
            corner: rect.min,
            density,
            scale,
            offset: Point::new((view.origin.x * scale).round(), (view.origin.y * scale).round()),
        }
    }

    fn logical(&self, x: f64, y: f64) -> Pos2 {
        self.corner + vec2((x / self.density) as f32, (y / self.density) as f32)
    }

    /// Comment un trait se pose sur les pixels physiques. `extra` : ce que le survol lui ajoute, en pixels logiques.
    fn pen(&self, view: &View, width: f64, extra: f64) -> Pen {
        Pen {
            scale: self.scale,
            offset: self.offset,
            width: view.stroke_width(width) * self.density,
            extra: extra * self.density,
        }
    }

    /// L'épaisseur d'un trait en pixels logiques.
    fn width(&self, pen: &Pen) -> f32 {
        ((pen.width + pen.extra) / self.density) as f32
    }

    /// Une zone de la fenêtre, en pixels physiques depuis son coin.
    fn zone(&self, rect: Rect) -> kyf_scene::Rect {
        let place = |point: Pos2| {
            let from = point - self.corner;
            Point::new(f64::from(from.x) * self.density, f64::from(from.y) * self.density)
        };
        kyf_scene::Rect::from_points(place(rect.min), place(rect.max))
    }

    /// Met des étapes à plat, en pixels logiques. `out` est vidée d'abord.
    fn flatten(&self, start: Point, steps: &[Step], out: &mut Vec<Pos2>) {
        out.clear();
        out.push(self.logical(start.x, start.y));
        let mut last = start;
        for step in steps {
            step.flatten(last, |point| out.push(self.logical(point.x, point.y)));
            last = step.end();
        }
    }

    fn outline(&self, ellipse: &Ellipse, pen: &Pen) -> Vec<Pos2> {
        let ellipse = ellipse.on_pixels(pen.scale, pen.offset);
        ellipse
            .outline()
            .map(|point| self.logical(point.x, point.y))
            .collect()
    }

    /// Amène un point sur un pixel physique.
    fn round(&self, pos: Pos2) -> Pos2 {
        let snap =
            |value: f32, origin: f32| (f64::from(value - origin) * self.density).round() / self.density;
        self.corner
            + vec2(
                snap(pos.x, self.corner.x) as f32,
                snap(pos.y, self.corner.y) as f32,
            )
    }

    /// La place d'un dessin. `exact` : un carré entier, pour poser l'image pixel pour pixel.
    fn drawing(&self, rect: &kyf_scene::Rect, exact: bool) -> Rect {
        let side = rect.width() * self.scale;
        let center = rect.center();
        let (x, y) = (
            center.x * self.scale - self.offset.x,
            center.y * self.scale - self.offset.y,
        );
        if exact {
            let side = side.round();
            let (left, top) = ((x - side / 2.0).round(), (y - side / 2.0).round());
            Rect::from_min_max(self.logical(left, top), self.logical(left + side, top + side))
        } else {
            let half = side / 2.0;
            Rect::from_min_max(self.logical(x - half, y - half), self.logical(x + half, y + half))
        }
    }

    /// Un rectangle donné par `view` en pixels logiques, avec le même décalage entier que le reste.
    fn place(&self, view: &View, rect: &kyf_scene::Rect) -> Rect {
        let shift = |origin: f64, offset: f64| origin * view.zoom - offset / self.density;
        let (x, y) = (
            shift(view.origin.x, self.offset.x),
            shift(view.origin.y, self.offset.y),
        );
        let pos = |point: Point| self.corner + vec2((point.x + x) as f32, (point.y + y) as f32);
        Rect::from_min_max(pos(rect.min), pos(rect.max))
    }

    /// Amène les bords d'un rectangle sur des pixels physiques.
    fn snap(&self, rect: Rect) -> Rect {
        Rect::from_min_max(self.round(rect.min), self.round(rect.max))
    }
}

/// Le texte entier d'une étiquette coupée, à l'encre, sous elle ; au-dessus s'il n'y a pas la place. `share` : sa part
/// visible.
fn bubble_over(painter: &egui::Painter, rect: Rect, label: Rect, text: &str, share: f32) {
    if share <= 0.0 {
        return;
    }
    let palette = Palette::of(painter.ctx().theme());
    let (pad, gap) = BUBBLE_PAD;
    let font = theme::regular(TEXT_SIZE as f32);
    let width = BUBBLE.0.min(rect.width() - 2.0 * (pad.x + gap)).max(1.0);
    let mut job = LayoutJob::simple(text.to_owned(), font, Color32::PLACEHOLDER, width);
    job.wrap.max_rows = BUBBLE.1;
    let galley = painter.layout_job(job);
    let size = galley.size() + 2.0 * pad;
    let below = label.bottom() + gap;
    let top = if below + size.y <= rect.bottom() - gap {
        below
    } else {
        label.top() - gap - size.y
    };
    let inside = |value: f32, low: f32, high: f32| value.min(high).max(low);
    let corner = pos2(
        inside(
            label.center().x - size.x / 2.0,
            rect.left() + gap,
            rect.right() - gap - size.x,
        ),
        inside(top, rect.top() + gap, rect.bottom() - gap - size.y),
    );
    let place = Rect::from_min_size(corner, size);
    painter.rect_filled(place, theme::RADIUS_TOUCH, palette.ink.gamma_multiply(share));
    painter.galley(corner + pad, galley, palette.on_ink.gamma_multiply(share));
}

/// Hauteur de la ligne d'écriture dans un texte mis en page.
fn baseline(galley: &egui::Galley) -> f32 {
    galley
        .rows
        .first()
        .and_then(|row| row.glyphs.first().map(|glyph| row.pos.y + glyph.pos.y))
        .unwrap_or_default()
}

fn flush(shapes: &mut Vec<Shape>, quads: &mut Mesh) {
    if !quads.is_empty() {
        let texture_id = quads.texture_id;
        shapes.push(Shape::mesh(std::mem::replace(
            quads,
            Mesh::with_texture(texture_id),
        )));
    }
}

/// Le quadrillage : des traits d'un pixel physique, dont le pas double quand on s'éloigne.
fn grid(screen: &Screen, rect: Rect, color: Color32) -> Shape {
    let mut step = GRID;
    while step * screen.scale / screen.density < GRID {
        step *= 2.0;
    }
    let step = step * screen.scale;
    let pixel = 1.0 / screen.density as f32;
    let mut mesh = Mesh::default();
    let lines = |offset: f64, length: f32| {
        let end = f64::from(length) * screen.density;
        let first = (offset / step).ceil();
        (0..)
            .map(move |rank| (((first + f64::from(rank)) * step) - offset).round())
            .take_while(move |place| *place < end)
            .map(|place| (place / screen.density) as f32)
    };
    for x in lines(screen.offset.x, rect.width()) {
        let line = Rect::from_min_size(rect.min + vec2(x, 0.0), vec2(pixel, rect.height()));
        push_quad(&mut mesh, line, WHITE, color);
    }
    for y in lines(screen.offset.y, rect.height()) {
        let line = Rect::from_min_size(rect.min + vec2(0.0, y), vec2(rect.width(), pixel));
        push_quad(&mut mesh, line, WHITE, color);
    }
    Shape::mesh(mesh)
}

/// Les bouts d'un tiret.
#[derive(Clone, Copy, PartialEq)]
enum Tips {
    /// Droits, à la longueur exacte.
    Flat,
    /// Un disque à chaque bout.
    Round,
    /// Trop fins pour un disque : le tiret est allongé d'autant.
    Longer,
}

/// Dessine un trait plein. `round` : il est assez épais pour que ses angles vifs se voient. Ils sont alors ronds, comme
/// dans les images : egui en ferait des pointes, ou des entailles au pied des ponts. `fringe` : un demi-pixel, dont egui
/// allonge chaque bout pour l'adoucir ; il est retiré, sinon les vides des tirets se resserreraient.
fn trace(shapes: &mut Vec<Shape>, points: &mut [Pos2], line: Stroke, tips: Tips, round: bool, fringe: f32) {
    // Un disque couvre autant qu'un bout droit de cette longueur.
    let more = match tips {
        Tips::Flat => 0.0,
        Tips::Round => fringe,
        Tips::Longer => line.width * std::f32::consts::FRAC_PI_8,
    } - fringe;
    if more != 0.0 {
        let tip = |end: Pos2, next: Pos2| {
            let along = end - next;
            along.normalized() * more.max(-along.length() / 2.0)
        };
        if let [first, second, ..] = points {
            *first += tip(*first, *second);
        }
        if let [.., second, last] = points {
            *last += tip(*last, *second);
        }
    }
    let disc = |place: &Pos2| Shape::circle_filled(*place, line.width / 2.0, line.color);
    if tips == Tips::Round {
        shapes.extend([points.first(), points.last()].into_iter().flatten().map(disc));
    }
    // `Shape::line` même pour deux points : egui déplacerait un segment seul d'un demi-pixel, à côté des autres.
    let mut start = 0;
    if round {
        for (rank, ends) in points.windows(3).enumerate() {
            let (before, after) = ((ends[1] - ends[0]).normalized(), (ends[2] - ends[1]).normalized());
            if before.dot(after) < SHARP {
                shapes.push(Shape::line(points[start..=rank + 1].to_vec(), line));
                shapes.push(disc(&ends[1]));
                start = rank + 1;
            }
        }
    }
    shapes.push(Shape::line(points[start..].to_vec(), line));
}

/// Ce que dit le lecteur d'écran de l'équipement choisi, et son cadre quand il est trop petit pour avoir un relief.
fn selection(
    ui: &Ui,
    rect: Rect,
    session: &Session,
    drawings: &Drawings,
    screen: &Screen,
    color: Color32,
    plan: Color32,
) {
    let selected = session.selected();
    let painter = ui.painter_at(rect);
    let mut place = Rect::from_min_size(rect.min, vec2(1.0, 1.0));
    if let Some(device) = selected {
        let center = Point::new(device.position.x, device.position.y);
        let side = device_side(device.size).max(SIMPLE_BELOW / session.view().zoom);
        let mut frame = screen.drawing(&kyf_scene::Rect::square(center, side), true);
        let bare = frame;
        frame = frame.expand(FRAME_AWAY);
        // Le cadre ne déborde pas du côté où est le nom.
        if let Some((side, back)) = session.name_place() {
            let back = screen.place(&session.view(), &back).expand(FRAME_LINE);
            match side {
                Side::Right => frame.max.x = frame.max.x.min(back.min.x.max(bare.max.x - 1.0)),
                Side::Left => frame.min.x = frame.min.x.max(back.max.x.min(bare.min.x + 1.0)),
                Side::Below => frame.max.y = frame.max.y.min(back.min.y.max(bare.max.y - 1.0)),
                Side::Above => frame.min.y = frame.min.y.max(back.max.y.min(bare.min.y + 1.0)),
                Side::Center => {}
            }
        }
        let square = session.view().square_side(device_side(device.size)).is_some();
        if square || !drawings.draws(&device.kind) {
            // Un double contour et des coins pleins : la sélection se voit aussi sans la couleur.
            painter.rect_stroke(frame, 0, Stroke::new(FRAME_LINE, color), StrokeKind::Outside);
            painter.rect_stroke(frame, 0, Stroke::new(2.0, plan), StrokeKind::Inside);
            painter.rect_stroke(frame.shrink(2.0), 0, Stroke::new(1.0, color), StrokeKind::Inside);
            for corner in [
                frame.left_top(),
                frame.right_top(),
                frame.left_bottom(),
                frame.right_bottom(),
            ] {
                painter.rect_filled(Rect::from_center_size(corner, vec2(7.0, 7.0)), 0, color);
            }
        }
        place = frame.intersect(rect);
    }
    // Un seul nœud pour l'équipement choisi, pas un par équipement. Il existe toujours, pour que son
    // changement soit annoncé.
    let node = ui.interact(place, ui.scope_id().with("selection"), Sense::hover());
    let label = selected.map_or_else(
        || "Aucun équipement choisi".to_owned(),
        |device| format!("Équipement choisi : {}", device.name),
    );
    node.widget_info(|| WidgetInfo::labeled(accesskit::Role::Status, true, &label));
    ui.ctx().accesskit_node_builder(node.id, |node| {
        node.set_live(accesskit::Live::Polite);
    });
}
