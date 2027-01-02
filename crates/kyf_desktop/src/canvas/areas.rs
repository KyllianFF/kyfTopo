//! Les zones sur le plan : leur cadre et leur titre, ce qui se voit d'une zone choisie, et le cadre que l'on trace.

use super::{BUBBLE_PAD, Brush, Screen, baseline, bubble, notes, on_window, paint_bubble, rgb};
use crate::theme::{self, Palette};

use eframe::egui::epaint::RectShape;
use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, pos2, vec2};
use kyf_app::area_frame;
use kyf_app::session::Session;
use kyf_app::tools::Tools;
use kyf_scene::Token;
use kyf_scene::area::{AreaFrame, AreaTitle, LINE};
use kyf_scene::theme::{Theme, WASH};

/// Le trait d'une zone choisie.
const CHOSEN: f32 = 2.25;
/// Le côté d'une poignée, et son trait.
const HANDLE: (f32, f32) = (10.0, 2.0);
/// Les tirets du cadre que l'on trace : trait, vide.
const DASHES: (f32, f32) = (6.0, 4.0);
/// Entre le pointeur et le texte qui le suit.
const AWAY: f32 = 18.0;

impl Brush<'_> {
    /// Une zone est un fond : elle ne pâlit jamais. En contraste élevé, elle n'a que son trait.
    pub(super) fn area(&mut self, frame: &AreaFrame) {
        let (place, corner) = self.view.area(frame);
        let place = self.screen.snap(self.screen.place(&self.view, &place));
        if !place.intersects(self.rect) {
            return;
        }
        self.flush();
        let color = self.color(frame.token);
        let fill = if self.colors == Theme::Contrast {
            Color32::TRANSPARENT
        } else {
            color.gamma_multiply(WASH as f32)
        };
        let line = Stroke::new(LINE as f32, color);
        self.shapes.push(Shape::Rect(RectShape::new(
            place,
            corner as f32,
            fill,
            line,
            StrokeKind::Inside,
        )));
    }

    /// Le titre, sur un fond de la couleur de ce qui est dessous : les câbles s'arrêtent à ses bords.
    pub(super) fn title(&mut self, title: &AreaTitle, share: f32) {
        let Some(placed) = self.view.title(title, true) else {
            return;
        };
        self.flush();
        let back = self.screen.place(&self.view, &placed.place);
        let shift = back.min.to_vec2() - vec2(placed.place.min.x as f32, placed.place.min.y as f32);
        let under = if placed.is_inside {
            &title.inside
        } else {
            &title.above
        };
        let ground = rgb(self.colors.washed(under)).gamma_multiply(share);
        self.shapes
            .push(Shape::rect_filled(self.screen.snap(back), 0, ground));
        let color = rgb(self.colors.title(placed.name.token())).gamma_multiply(share);
        if let Some(lock) = &placed.lock {
            let center = lock.center();
            let center = pos2(center.x as f32, center.y as f32) + shift;
            self.shapes.extend(padlock(center, lock.width() as f32, color));
        }
        let (line, written) = (&placed.name, placed.written);
        let pixels = written.size * self.screen.density;
        let pixels = if self.moving { pixels.floor() } else { pixels };
        let font = theme::written(line.face(), (pixels / self.screen.density) as f32);
        let galley = self
            .ctx
            .fonts_mut(|fonts| fonts.layout_no_wrap(line.text().to_owned(), font, Color32::PLACEHOLDER));
        let at = pos2(written.at.x as f32, written.at.y as f32 - baseline(&galley));
        let corner = self.screen.round(at + shift);
        self.shapes.push(Shape::galley(corner, galley, color));
    }
}

/// Le même cadenas que dans les boutons, à la suite de ce qui est déjà dessiné : il reste sous ce qui vient après.
fn padlock(center: Pos2, side: f32, color: Color32) -> [Shape; 2] {
    let at = |x: f32, y: f32| center + vec2(x - 12.0, y - 12.0) * side / 24.0;
    let line = Stroke::new(1.4, color);
    let body = Rect::from_min_max(at(4.5, 11.0), at(19.5, 21.0));
    let bow = (0..=12).map(|step| {
        let angle = (180.0 + 15.0 * step as f32).to_radians();
        at(12.0 + 4.5 * angle.cos(), 7.5 + 4.5 * angle.sin())
    });
    let bow = [at(7.5, 11.0)].into_iter().chain(bow).chain([at(16.5, 11.0)]);
    [
        Shape::rect_stroke(body, 0, line, StrokeKind::Middle),
        Shape::line(bow.collect(), line),
    ]
}

/// Les zones choisies : un trait plus fort, et les poignées de celle qui est seule.
pub(super) fn chosen(painter: &Painter, rect: Rect, session: &Session, screen: &Screen, colors: Theme) {
    let [ink, plan] = [Token::Selection, Token::Plan].map(|token| theme::color(colors, token));
    for area in session.selected_areas() {
        let place = screen.snap(on_window(rect, &session.place_of_area(area)));
        if !place.expand(CHOSEN).intersects(rect) {
            continue;
        }
        let corner = session.view().area(&area_frame(area)).1 as f32;
        let line = Stroke::new(CHOSEN, ink);
        painter.rect_stroke(place, corner, line, StrokeKind::Middle);
    }
    let is_note = session.selected_note().is_some();
    for (_, at) in session.handles() {
        let at = rect.min + vec2(at.x as f32, at.y as f32);
        let (place, line) = if is_note {
            notes::handle(screen, at)
        } else {
            (
                screen.snap(Rect::from_center_size(at, Vec2::splat(HANDLE.0))),
                HANDLE.1,
            )
        };
        painter.rect_filled(place, 0, plan);
        painter.rect_stroke(place, 0, Stroke::new(line, ink), StrokeKind::Inside);
    }
}

/// Le cadre que l'on trace, et ce qui suit la zone que l'on déplace.
pub(super) fn going(painter: &Painter, rect: Rect, session: &Session, tools: &Tools) {
    let palette = Palette::now(painter.ctx());
    if let Some(frame) = tools.traced() {
        let place = on_window(rect, &session.view().rect_to_screen(&frame));
        let corners = [
            place.left_top(),
            place.right_top(),
            place.right_bottom(),
            place.left_bottom(),
            place.left_top(),
        ];
        let line = Stroke::new(1.5, palette.ink);
        painter.extend(Shape::dashed_line(&corners, line, DASHES.0, DASHES.1));
    }
    if let Some((at, text)) = tools.following(session) {
        let at = rect.min + vec2(at.x as f32, at.y as f32);
        let free = on_window(rect, &session.free_place());
        let galley = bubble(painter, free, &text);
        let size = galley.size() + 2.0 * super::BUBBLE_PAD.0;
        let chosen = session.selected_areas();
        let view = session.view();
        let titles = session.late_titles().iter();
        let titles = titles.filter(|title| chosen.iter().any(|area| *title.object == *area.id.as_str()));
        let places = titles.filter_map(|title| title.on_screen(&view));
        let places = places.chain(chosen.iter().map(|area| session.place_of_area(area)));
        let notes = session.selected_notes();
        let places = places.chain(notes.iter().filter_map(|note| session.place_of_note(note)));
        let area = places.map(|place| on_window(rect, &place)).reduce(Rect::union);
        let corner = beside(free, (at, area), size, |place| {
            let point = |pos: Pos2| {
                let pos = pos - rect.min;
                kyf_scene::Point::new(f64::from(pos.x), f64::from(pos.y))
            };
            let place = kyf_scene::Rect::from_points(point(place.min), point(place.max));
            session.hidden_in_motion(&place)
        });
        paint_bubble(painter, corner, galley, 1.0);
    }
}

/// Le coin d'une bulle de cette taille : près du pointeur, sinon le long de la zone, à la première place où elle ne cache ni nom ni
/// dessin. Sans elle, là où elle cache le moins de noms. `hides` : ce qu'elle cacherait, des dessins puis des noms.
fn beside(
    free: Rect,
    (at, area): (Pos2, Option<Rect>),
    size: Vec2,
    hides: impl Fn(Rect) -> (f64, f64),
) -> Pos2 {
    let gap = BUBBLE_PAD.1;
    let room = free.shrink(gap);
    let around = |own: Rect| {
        let middle = own.center() - size / 2.0;
        let (left, right) = (own.left() - gap - size.x, own.right() + gap);
        let (above, below) = (own.top() - gap - size.y, own.bottom() + gap);
        [
            pos2(middle.x, below),
            pos2(middle.x, above),
            pos2(right, middle.y),
            pos2(left, middle.y),
            pos2(right, below),
            pos2(left, below),
            pos2(right, above),
            pos2(left, above),
        ]
    };
    let hand = Rect::from_center_size(at, Vec2::splat(AWAY));
    let most = (room.max - size).max(room.min);
    let places = around(hand);
    let places = places.into_iter().chain(area.into_iter().flat_map(around));
    let mut best: Option<(Pos2, (f64, f64))> = None;
    for corner in places {
        let corner = corner.clamp(room.min, most);
        let place = Rect::from_min_size(corner, size);
        // Ramenée dans la fenêtre, elle ne va pas sous le pointeur.
        if place.intersects(hand) {
            continue;
        }
        let (drawings, names) = hides(place);
        if best.is_none_or(|(_, known)| (names, drawings) < known) {
            best = Some((corner, (names, drawings)));
        }
        if names + drawings <= 0.0 {
            break;
        }
    }
    best.map_or_else(
        || {
            let corner = pos2(at.x - size.x / 2.0, at.y + AWAY / 2.0 + gap);
            corner.clamp(room.min, most)
        },
        |(corner, _)| corner,
    )
}
