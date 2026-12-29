//! Le plan : ce qu'on y voit et les gestes qu'on y fait.
//!
//! La scène est peinte telle quelle à chaque image, à la taille finale en pixels physiques : le texte est mis en
//! page à cette taille, jamais agrandi. Rien n'est repeint tant que rien ne bouge.

use crate::drawings::{Drawings, WHITE, push_quad};
use crate::theme;
use eframe::egui::{
    self, Color32, CursorIcon, Key, PointerButton, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind,
    TextureId, Ui, WidgetInfo, accesskit, epaint::Mesh, pos2, vec2,
};
use kyf_app::device_side;
use kyf_app::model::DeviceSize;
use kyf_app::session::Session;
use kyf_scene::path::{Ellipse, Path, Pen};
use kyf_scene::{Dash, Point, SIMPLE_BELOW, Token, View};

/// Ce qui touche presque l'écran est peint aussi : les places sont arrondies au pixel, et un carré simplifié peut
/// dépasser d'un pixel de son dessin. En pixels logiques.
const MARGIN: f64 = 2.0;
/// Temps sans événement après lequel un geste de pavé tactile est fini, en secondes.
const GESTURE: f64 = 0.3;
/// Temps sans zoom après lequel le plan est rendu à sa taille exacte, en secondes.
const SETTLE: f64 = 0.12;
/// Zoom par pixel de molette. Un cran de 40 pixels fait environ 20 %.
const WHEEL: f64 = 0.0045;
/// Épaisseur, en pixels physiques, à partir de laquelle un bout rond se distingue d'un bout droit.
const ROUND_FROM: f32 = 3.0;
/// Pas du quadrillage dans l'unité du plan.
const GRID: f64 = 24.0;

/// L'état du plan d'une image à l'autre.
#[derive(Default)]
pub struct Canvas {
    zoom: Option<f64>,
    zoomed_at: Option<f64>,
    /// Heure du dernier défilement d'un pavé tactile, tant que son geste dure.
    touchpad: Option<f64>,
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
        self.paint(ui, rect, session, drawings);
        response
    }

    fn gestures(&mut self, ui: &Ui, response: &Response, rect: Rect, session: &mut Session) {
        let local = |pos: Pos2| Point::new(f64::from(pos.x - rect.left()), f64::from(pos.y - rect.top()));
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

    fn paint(&mut self, ui: &Ui, rect: Rect, session: &Session, drawings: &mut Drawings) {
        let ctx = ui.ctx();
        let colors = theme::plan(ctx.theme());
        let color = |token: Token| {
            let [red, green, blue] = colors.color(token);
            Color32::from_rgb(red, green, blue)
        };
        let view = session.view();
        let moving = self.zooming(ui, view.zoom);
        let screen = Screen::new(&view, rect, f64::from(ctx.pixels_per_point()));
        let painter = ui.painter_at(rect);
        painter.add(grid(&screen, rect, color(Token::Grid)));

        let sides = [DeviceSize::Small, DeviceSize::Normal, DeviceSize::Large];
        drawings.begin(sides.map(|size| device_side(size) * screen.scale), moving);

        let mut shapes: Vec<Shape> = Vec::new();
        let mut quads = Mesh::default();
        // Les points du câble en cours : la même liste sert à tous.
        let mut points: Vec<Pos2> = Vec::new();
        let mut painted = 0;
        for item in session.visible(MARGIN) {
            match &item.shape {
                kyf_scene::Shape::Path { path, stroke } => {
                    let pen = screen.pen(&view, stroke.width);
                    let line = Stroke::new(screen.width(&pen), color(stroke.token));
                    screen.flatten(path, &pen, &mut points);
                    let round = pen.width as f32 >= ROUND_FROM;
                    if let Some(dash) = view.dash(stroke) {
                        let tips = match (stroke.flat_dashes(), round) {
                            (true, _) => Tips::Flat,
                            (false, true) => Tips::Round,
                            (false, false) => Tips::Longer,
                        };
                        dashes(&mut shapes, &points, dash, rect.expand(line.width), line, tips);
                    } else {
                        if round {
                            let ends = [points.first(), points.last()];
                            let disc = |end: &Pos2| Shape::circle_filled(*end, line.width / 2.0, line.color);
                            shapes.extend(ends.into_iter().flatten().map(disc));
                        }
                        // Un câble droit n'a pas besoin de sa propre liste.
                        shapes.push(match points[..] {
                            [a, b] => Shape::line_segment([a, b], line),
                            _ => Shape::line(points.clone(), line),
                        });
                    }
                }
                kyf_scene::Shape::Ring { ellipse, stroke } => {
                    let pen = screen.pen(&view, stroke.width);
                    let line = Stroke::new(screen.width(&pen), color(stroke.token));
                    shapes.push(Shape::closed_line(screen.outline(ellipse, &pen), line));
                }
                kyf_scene::Shape::Icon { kind, rect: place } => {
                    let target = screen.drawing(place, !moving);
                    if !target.intersects(rect) {
                        continue;
                    }
                    // Trop petit, ou illisible : un carré de sa couleur.
                    let small = view.square_side(place.width()).map(|side| side / view.zoom);
                    let sprite = if small.is_some() {
                        None
                    } else {
                        drawings.sprite(ctx, kind, place.width() * screen.scale)
                    };
                    let (texture, uv, tint, target) = match sprite {
                        Some(sprite) => (sprite.texture, sprite.uv, Color32::WHITE, target),
                        None => (TextureId::default(), WHITE, drawings.color(kind), {
                            let side = small.unwrap_or(place.width());
                            screen.drawing(&kyf_scene::Rect::square(place.center(), side), true)
                        }),
                    };
                    if quads.texture_id != texture {
                        flush(&mut shapes, &mut quads);
                        quads.texture_id = texture;
                    }
                    push_quad(&mut quads, target, uv, tint);
                }
                kyf_scene::Shape::Label {
                    top,
                    text,
                    width,
                    size,
                    token,
                } => {
                    let Some(name) = view.name(*top, *width, *size) else {
                        continue;
                    };
                    flush(&mut shapes, &mut quads);
                    // Pendant un zoom, la taille avance par pixels entiers : les lettres déjà rendues resservent.
                    let pixels = name.size * screen.density;
                    let pixels = if moving { pixels.round() } else { pixels };
                    let font = theme::strong((pixels / screen.density) as f32);
                    let galley = painter.layout_no_wrap(text.to_string(), font, color(*token));
                    let back = screen.place(&view, &name.place);
                    let line = f64::from(back.top()) + name.baseline - name.place.min.y;
                    let corner = screen.round(pos2(
                        back.center().x - galley.size().x / 2.0,
                        line as f32 - baseline(&galley),
                    ));
                    shapes.push(Shape::rect_filled(screen.snap(back), 0, color(Token::Plan)));
                    shapes.push(Shape::galley(corner, galley, color(*token)));
                }
            }
            painted += 1;
        }
        flush(&mut shapes, &mut quads);
        self.painted = painted;
        painter.extend(shapes);
        if drawings.late() {
            ctx.request_repaint();
        }
        selection(
            ui,
            rect,
            session,
            &screen,
            color(Token::Selection),
            color(Token::Plan),
        );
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

    /// Comment un trait se pose sur les pixels physiques.
    fn pen(&self, view: &View, width: f64) -> Pen {
        Pen {
            scale: self.scale,
            offset: self.offset,
            width: view.stroke_width(width) * self.density,
        }
    }

    /// L'épaisseur d'un trait en pixels logiques.
    fn width(&self, pen: &Pen) -> f32 {
        (pen.width / self.density) as f32
    }

    /// Met un tracé à plat, en pixels logiques. `out` est vidée d'abord.
    fn flatten(&self, path: &Path, pen: &Pen, out: &mut Vec<Pos2>) {
        out.clear();
        out.push(self.corner);
        let mut last: Option<Point> = None;
        let start = path.draw(pen, |step| {
            let from = last.unwrap_or_else(|| step.end());
            step.flatten(from, |point| out.push(self.logical(point.x, point.y)));
            last = Some(step.end());
        });
        if let Some(first) = out.first_mut() {
            *first = self.logical(start.x, start.y);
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

/// Un tracé en tirets, limité à la zone visible. Les tirets restent accrochés au câble quand on se déplace, et se
/// suivent d'un segment à l'autre.
fn dashes(shapes: &mut Vec<Shape>, points: &[Pos2], dash: Dash, visible: Rect, stroke: Stroke, tips: Tips) {
    let dash = dash.map(|length| length as f32);
    let period: f32 = dash.iter().sum();
    // Un disque couvre autant qu'un bout droit de cette longueur.
    let more = if tips == Tips::Longer {
        stroke.width * std::f32::consts::FRAC_PI_8
    } else {
        0.0
    };
    // Où commence le segment, compté depuis le début d'un motif.
    let mut phase = 0.0_f32;
    for ends in points.windows(2) {
        let &[from, to] = ends else { continue };
        let along = to - from;
        let length = along.length();
        if length == 0.0 {
            continue;
        }
        let direction = along / length;
        if let Some((enter, leave)) = clip(from, along, visible) {
            let (enter, leave) = (enter * length, leave * length);
            let mut motif = ((enter + phase) / period).floor() * period - phase;
            while motif < leave {
                for (start, full) in [(motif, dash[0]), (motif + dash[0] + dash[1], dash[2])] {
                    let end = start + full;
                    if end < 0.0 || start > length {
                        continue;
                    }
                    let place = |at: f32| from + direction * at;
                    let (first, last) = ((start - more).max(0.0), (end + more).min(length));
                    if last > first {
                        shapes.push(Shape::line_segment([place(first), place(last)], stroke));
                    }
                    if tips == Tips::Round {
                        // Coupé par un coin ou par le bout du câble, un tiret garde un bout rond.
                        let disc = |tip| Shape::circle_filled(place(tip), stroke.width / 2.0, stroke.color);
                        shapes.extend([first, last].map(disc));
                    }
                }
                motif += period;
            }
        }
        phase = (phase + length) % period;
    }
}

/// La part d'un segment qui passe dans une zone ; `None` s'il n'y passe pas.
fn clip(from: Pos2, along: egui::Vec2, zone: Rect) -> Option<(f32, f32)> {
    let (mut enter, mut leave) = (0.0_f32, 1.0_f32);
    for (start, step, low, high) in [
        (from.x, along.x, zone.left(), zone.right()),
        (from.y, along.y, zone.top(), zone.bottom()),
    ] {
        if step != 0.0 {
            let (t1, t2) = ((low - start) / step, (high - start) / step);
            enter = enter.max(t1.min(t2));
            leave = leave.min(t1.max(t2));
        } else if start < low || start > high {
            return None;
        }
    }
    (enter < leave).then_some((enter, leave))
}

/// Le cadre de l'équipement choisi, et ce qu'en dit le lecteur d'écran.
fn selection(ui: &Ui, rect: Rect, session: &Session, screen: &Screen, color: Color32, plan: Color32) {
    let selected = session.selected();
    let painter = ui.painter_at(rect);
    let mut place = Rect::from_min_size(rect.min, vec2(1.0, 1.0));
    if let Some(device) = selected {
        let center = Point::new(device.position.x, device.position.y);
        let side = device_side(device.size).max(SIMPLE_BELOW / session.view().zoom);
        let mut frame = screen.drawing(&kyf_scene::Rect::square(center, side), true);
        let bottom = frame.bottom() - 1.0;
        frame = frame.expand(6.0);
        if session.view().zoom >= kyf_scene::NAMES_FROM {
            // Le nom est juste dessous : le cadre ne déborde pas de ce côté.
            frame.max.y = bottom;
        }
        // Un double contour et des coins pleins : la sélection se voit aussi sans la couleur.
        painter.rect_stroke(frame, 0, Stroke::new(2.0, color), StrokeKind::Outside);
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
