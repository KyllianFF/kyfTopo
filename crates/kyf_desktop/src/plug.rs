//! Le câble en main, tel qu'il se voit (planche 2E) : son trait, l'étiquette de son départ, et les coins du contraste élevé.
//!
//! Tout est à l'encre : le magenta reste à ce qui est choisi, et au clavier.

use crate::cables;
use crate::canvas::relations;
use crate::rename::place_on;
use crate::theme::{self, Palette, RADIUS_TOUCH, SMALL, strong};
use crate::widgets::Glyph;
use eframe::egui::{
    Color32, Id, Painter, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo,
    accesskit::Role,
    pos2,
    text::{LayoutJob, TextWrapping},
    vec2,
};
use kyf_app::focus::Mark;
use kyf_app::medium_stroke;
use kyf_app::model::ObjectId;
use kyf_app::session::Session;
use kyf_app::tools::{Tip, Tools};
use kyf_scene::{SIMPLE_BELOW, Shape, Token, theme::Theme};

/// Entre un équipement, ou son texte, et le bout du câble en main.
const AWAY: f32 = 5.0;
/// Épaisseur du trait, au moins, et ce que la couleur du plan laisse de chaque côté : il se lit aussi par-dessus un câble.
const LINE: f32 = 2.5;
const EDGE: f32 = 2.0;
/// Le rond à chaque bout : son rayon, et son trait.
const DOT: (f32, f32) = (3.5, 2.0);
/// Du pointeur au petit dessin d'un câble qui n'est encore branché nulle part.
const CARRIED: Vec2 = vec2(18.0, 20.0);
/// L'étiquette du départ : ses marges, sa hauteur, sa largeur au plus, et l'écart avec le nom ou l'icône.
const TAG: (f32, f32, f32, f32) = (6.0, 19.0, 190.0, 3.0);
/// Entre l'icône et l'étiquette posée à côté d'elle : le relief est entre les deux.
const TAG_AWAY: f32 = 12.0;
/// Entre l'étiquette et les coins du contraste élevé.
const CORNER_AWAY: f32 = 4.0;
/// Entre l'étiquette et le bord de la fenêtre.
const TAG_EDGE: f32 = 4.0;
/// Les quatre coins du contraste élevé : leur écart avec l'icône, leur épaisseur, et la longueur d'une branche, au plus.
const CORNERS: (f32, f32, f32) = (5.0, 3.5, 12.0);

/// La place d'un équipement dans la fenêtre : son icône, puis ce qui s'écrit à côté.
pub fn places(session: &Session, id: &ObjectId, corner: Pos2) -> Option<(Rect, Option<Rect>)> {
    let icon = place_on(corner, &session.place(id)?);
    let text = session.text_place(id).map(|text| place_on(corner, &text));
    Some((icon, text))
}

/// Vrai si ce segment touche ce rectangle.
pub fn crosses(ends: [Pos2; 2], place: Rect) -> bool {
    let (from, along) = (ends[0], ends[1] - ends[0]);
    let (mut start, mut end) = (0.0_f32, 1.0_f32);
    for (from, along, low, high) in [
        (from.x, along.x, place.left(), place.right()),
        (from.y, along.y, place.top(), place.bottom()),
    ] {
        if along == 0.0 {
            if from < low || from > high {
                return false;
            }
            continue;
        }
        let (near, far) = ((low - from) / along, (high - from) / along);
        start = start.max(near.min(far));
        end = end.min(near.max(far));
    }
    start <= end
}

/// Les points d'où un câble peut quitter un équipement pour aller vers `to`, sans dire lequel convient : au bas de l'icône et sous le
/// texte d'abord, puis à côté, puis au-dessus.
fn exits(icon: Rect, text: Option<Rect>, to: Pos2) -> [Pos2; 7] {
    let (edge, center) = (icon.expand(AWAY), icon.center());
    let away = to - center;
    let side = away.x.signum();
    // Le bas de l'icône : du côté où il va, d'autant plus loin qu'il part à plat.
    let slope = if away.y > 0.0 {
        away.x / away.y
    } else {
        side * f32::INFINITY
    };
    let reach = (slope * edge.height() / 2.0).clamp(-edge.width() / 2.0, edge.width() / 2.0);
    let reach = if reach.is_nan() { 0.0 } else { reach };
    let below = |x: f32| {
        // Un texte plus bas que l'icône, au-dessus de ce point ou à côté de lui.
        let text = text.filter(|text| (text.left() - AWAY..=text.right() + AWAY).contains(&x));
        let bottom = text.map_or(icon.bottom(), |text| text.bottom().max(icon.bottom()));
        pos2(x, bottom + AWAY)
    };
    let at = |side: f32, y: f32| pos2(center.x + side * edge.width() / 2.0, y);
    [
        below(center.x + reach),
        below(at(side, 0.0).x),
        at(side, center.y),
        at(-side, edge.bottom()),
        at(-side, center.y),
        at(side, edge.top()),
        at(-side, edge.top()),
    ]
}

/// D'où part le câble en main : le premier point d'où il va droit à `to` sans barrer l'icône ni son texte.
pub fn leave(icon: Rect, text: Option<Rect>, to: Pos2) -> Pos2 {
    let exits = exits(icon, text, to);
    let is_clear = |from: &Pos2| {
        let ends = [*from, to];
        !crosses(ends, icon) && !text.is_some_and(|text| crosses(ends, text))
    };
    // Un nom plus large que l'icône, du côté où il va : le câble part d'un coin de l'ensemble.
    let all = text.map_or(icon, |text| icon.union(text)).expand(AWAY);
    let corners = [
        all.left_bottom(),
        all.right_bottom(),
        all.left_top(),
        all.right_top(),
    ];
    let corners = corners.into_iter().filter(is_clear);
    let nearest = || corners.min_by(|a, b| a.distance(to).total_cmp(&b.distance(to)));
    exits
        .into_iter()
        .find(is_clear)
        .or_else(nearest)
        .unwrap_or(exits[0])
}

/// Où le câble arrive : là où un trait vers le milieu de l'icône la touche, sinon par où il ne barre pas le texte.
pub fn reach(icon: Rect, text: Option<Rect>, from: Pos2) -> Pos2 {
    let (center, away) = (icon.center(), from - icon.center());
    let half = icon.size() / 2.0 + Vec2::splat(AWAY);
    let share = (half.x / away.x.abs()).min(half.y / away.y.abs());
    let straight = if share.is_finite() && share < 1.0 {
        center + away * share
    } else {
        from
    };
    if text.is_some_and(|text| crosses([from, straight], text)) {
        leave(icon, text, from)
    } else {
        straight
    }
}

/// Le trait du câble en main, avec un rond à chaque bout branché ou visé.
pub fn cable(painter: &Painter, rect: Rect, session: &Session, tools: &Tools, palette: &Palette) {
    let Some(held) = tools.cable() else { return };
    let Some((from, tip)) = tools.cable_line(session) else {
        return;
    };
    let at = |point: kyf_scene::Point| rect.min + vec2(point.x as f32, point.y as f32);
    let Some(from) = from.and_then(|id| places(session, &id, rect.min)) else {
        // Branché nulle part : un petit dessin suit le pointeur, à côté de sa pointe.
        if let Tip::At(point) = tip {
            let center = at(point) + CARRIED;
            painter.rect(
                Rect::from_center_size(center, Vec2::splat(22.0)),
                RADIUS_TOUCH,
                palette.surface,
                Stroke::new(1.0, palette.border),
                StrokeKind::Inside,
            );
            Glyph::Cable.paint(painter, center, palette.ink);
        }
        return;
    };
    let (end, stop) = match &tip {
        Tip::At(point) => (at(*point), None),
        Tip::On(there) => match places(session, there, rect.min) {
            Some(there) => (there.0.center(), Some(there)),
            None => return,
        },
    };
    let start = leave(from.0, from.1, end);
    let end = stop.map_or(end, |(icon, text)| reach(icon, text, start));
    // Le pointeur est encore sur l'équipement d'où il part.
    if from.0.expand(AWAY).contains(end) {
        return;
    }
    let own = medium_stroke(held.medium());
    let dashes = cables::dashes(&own);
    // Tant qu'il est en main, un trait plein a des tirets lui aussi. Sans type choisi, il n'en a pas encore à lui.
    let dashes = if held.medium().is_none() || dashes.is_empty() {
        &[7.0, 4.0]
    } else {
        &*dashes
    };
    let line = Stroke::new((own.width as f32).max(LINE), palette.ink);
    let plan = theme::color(palette.scene, Token::Plan);
    painter.line_segment([start, end], Stroke::new(line.width + 2.0 * EDGE, plan));
    cables::dashed(painter, &[start, end], line, dashes);
    let (radius, width) = DOT;
    for end in [Some(start), stop.map(|_| end)].into_iter().flatten() {
        painter.circle(end, radius, plan, Stroke::new(width, palette.ink));
    }
}

/// Le trait de la relation en main : des tirets courts, et sa flèche, de son premier équipement à ce que vise le pointeur.
pub fn relation(painter: &Painter, rect: Rect, session: &Session, tools: &Tools, palette: &Palette) {
    let Some((from, tip)) = tools.relation_line(session) else {
        return;
    };
    let Some(from) = places(session, &from, rect.min) else {
        return;
    };
    let (end, stop) = match &tip {
        Tip::At(point) => (rect.min + vec2(point.x as f32, point.y as f32), None),
        Tip::On(there) => match places(session, there, rect.min) {
            Some(there) => (there.0.center(), Some(there)),
            None => return,
        },
    };
    let start = leave(from.0, from.1, end);
    let end = stop.map_or(end, |(icon, text)| reach(icon, text, start));
    if from.0.expand(AWAY).contains(end) {
        return;
    }
    let word = tools.relating().map(|own| own.word());
    let is_mutual = word.is_some_and(|word| word.kind.is_mutual());
    let plan = theme::color(palette.scene, Token::Plan);
    painter.line_segment([start, end], Stroke::new(2.0 + 2.0 * EDGE, plan));
    relations::held(painter, palette, [start, end], is_mutual);
}

/// En contraste élevé, quatre coins épais autour de l'icône de chaque équipement que l'on branche. Ils restent hors de son texte.
pub fn corners(painter: &Painter, rect: Rect, session: &Session, palette: &Palette) {
    if palette.scene != Theme::Contrast {
        return;
    }
    let shown = session.plan().document();
    let ranks = session.focus().devices();
    for (rank, _) in ranks.filter(|(_, mark)| *mark == Mark::Plugged) {
        let id = shown.devices().get(rank).map(|device| &device.id);
        let Some((icon, text)) = id.and_then(|id| places(session, id, rect.min)) else {
            continue;
        };
        let frame = framed(icon, text);
        let arm = CORNERS.2.min(frame.width().min(frame.height()) * 0.3);
        for (corner, x, y) in [
            (frame.left_top(), 1.0, 1.0),
            (frame.right_top(), -1.0, 1.0),
            (frame.right_bottom(), -1.0, -1.0),
            (frame.left_bottom(), 1.0, -1.0),
        ] {
            // Vers le dehors : l'icône n'est jamais couverte.
            let branch = |size: Vec2| {
                let to = corner + vec2(size.x * x, size.y * y);
                Rect::from_two_pos(corner - vec2(x, y) * CORNERS.1, to)
            };
            let branches = [branch(vec2(arm, 0.0)), branch(vec2(0.0, arm))];
            for part in branches {
                painter.rect_filled(part.expand(1.0), 0, theme::color(palette.scene, Token::Plan));
            }
            for part in branches {
                painter.rect_filled(part, 0, palette.ink);
            }
        }
    }
}

/// Le dedans des quatre coins, même autour d'une icône toute petite.
fn framed(icon: Rect, text: Option<Rect>) -> Rect {
    let side = icon.width().max(SIMPLE_BELOW as f32);
    around(Rect::from_center_size(icon.center(), Vec2::splat(side)), text)
}

/// Le dedans des quatre coins : l'icône et un peu d'air, sans aller jusqu'au texte.
fn around(icon: Rect, text: Option<Rect>) -> Rect {
    let Some(text) = text.map(|text| text.expand(CORNERS.1 + 2.0)) else {
        return icon.expand(CORNERS.0);
    };
    // Autant de chaque côté : l'équipement reste au milieu de ses coins.
    let center = icon.center();
    let half = |away: f32, side: f32| away.min(side / 2.0 + CORNERS.0).max(side / 2.0 - 1.0);
    let mut size = icon.size() / 2.0 + Vec2::splat(CORNERS.0);
    if text.left() >= center.x {
        size.x = half(text.left() - center.x, icon.width());
    } else if text.right() <= center.x {
        size.x = half(center.x - text.right(), icon.width());
    } else if text.top() >= center.y {
        size.y = half(text.top() - center.y, icon.height());
    } else {
        size.y = half(center.y - text.bottom(), icon.height());
    }
    Rect::from_center_size(center, 2.0 * size)
}

/// L'étiquette « Départ 1/5 », près de l'équipement d'où part le câble en main.
pub struct Tag {
    pub device: ObjectId,
    pub place: Rect,
    text: String,
}

impl Tag {
    /// Où elle se pose. `free` : le plan, sans les barres du haut.
    pub fn of(ui: &Ui, free: Rect, session: &Session, tools: &Tools) -> Option<Self> {
        let (device, text) = tools.cable_start(session)?;
        let (icon, mut name) = places(session, &device, ui.max_rect().min)?;
        if Palette::now(ui.ctx()).scene == Theme::Contrast {
            // Un peu d'air entre l'étiquette et le coin blanc.
            let corners = framed(icon, name).expand(CORNERS.1 + CORNER_AWAY);
            name = name.map(|name| {
                let by = if name.left() >= icon.center().x {
                    (corners.right() - name.left()).max(0.0)
                } else if name.right() <= icon.center().x {
                    (corners.left() - name.right()).min(0.0)
                } else {
                    0.0
                };
                name.translate(vec2(by, 0.0))
            });
        }
        let (pad, height, most, _) = TAG;
        let width = lay(ui.painter(), &text, most - 2.0 * pad).size().x + 2.0 * pad;
        let size = vec2(width.ceil(), height);
        let place = clear(icon, name, size, free, &framed_labels(session, ui.max_rect().min));
        Some(Self { device, place, text })
    }

    pub fn show(&self, ui: &Ui, painter: &Painter, palette: &Palette) {
        let node = ui.interact(self.place, Id::unique("Départ"), Sense::hover());
        node.widget_info(|| WidgetInfo::labeled(Role::Label, true, &self.text));
        painter.rect_filled(self.place, RADIUS_TOUCH, palette.ink);
        let (pad, _, most, _) = TAG;
        let galley = lay(painter, &self.text, most - 2.0 * pad);
        let at = pos2(
            self.place.left() + pad,
            self.place.center().y - galley.size().y / 2.0,
        );
        painter.galley(at, galley, palette.on_ink);
    }
}

/// Une ligne ; trop longue, elle finit par des points.
fn lay(painter: &Painter, text: &str, width: f32) -> std::sync::Arc<eframe::egui::Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), strong(SMALL), Color32::PLACEHOLDER);
    job.wrap = TextWrapping::truncate_at_width(width);
    painter.layout_job(job)
}

/// Les étiquettes encadrées du plan, à l'écran : les VLAN des câbles.
fn framed_labels(session: &Session, corner: Pos2) -> Vec<Rect> {
    let view = session.view();
    let framed = session.visible(0.0).filter_map(|item| match &item.shape {
        Shape::Label(label) if label.frame.is_some() => view.label(label),
        _ => None,
    });
    framed.map(|label| place_on(corner, &label.place)).collect()
}

/// Comme [`beside`], sans couvrir une étiquette encadrée : sinon sous le nom, puis de l'autre côté de l'icône. Si rien n'est libre, elle
/// garde sa place.
fn clear(icon: Rect, text: Option<Rect>, size: Vec2, free: Rect, labels: &[Rect]) -> Rect {
    let usual = beside(icon, text, size, free);
    let covers = |place: &Rect| labels.iter().any(|label| label.intersects(*place));
    if !covers(&usual) {
        return usual;
    }
    let middle = icon.center().y - size.y / 2.0;
    let sides = [icon.right() + TAG_AWAY, icon.left() - TAG_AWAY - size.x];
    let under = text.map(|text| pos2(usual.left(), text.bottom() + TAG.3));
    let others = under.into_iter().chain(sides.map(|x| pos2(x, middle)));
    let free = free.shrink(TAG_EDGE);
    others
        .map(|at| Rect::from_min_size(at.round(), size))
        .filter(|place| free.contains_rect(*place) && !place.intersects(icon))
        .filter(|place| !text.is_some_and(|text| text.intersects(*place)))
        .find(|place| !covers(place))
        .unwrap_or(usual)
}

/// La place de l'étiquette : au-dessus du nom s'il est à côté de l'icône, ou dessous si `free` ne laisse pas la place ; sinon à côté de
/// l'icône. Elle reste entière dans `free` tant que l'icône s'y voit.
fn beside(icon: Rect, text: Option<Rect>, size: Vec2, free: Rect) -> Rect {
    let away = TAG.3;
    // La place du cadre du clavier.
    let free = free.shrink(TAG_EDGE);
    let is_across = |x: f32| x >= free.left() && x + size.x <= free.right();
    let next = [icon.right() + TAG_AWAY, icon.left() - TAG_AWAY - size.x];
    let next = next.into_iter().find(|x| is_across(*x)).unwrap_or(next[0]);
    let next = pos2(next, icon.center().y - size.y / 2.0);
    // Un nom peut toucher la place de l'icône, plus large que son dessin.
    let center = icon.center().x;
    let at = match text {
        Some(text) if text.left() >= center || text.right() <= center => {
            let x = if text.left() >= center {
                text.left()
            } else {
                text.right() - size.x
            };
            let above = text.top() - away - size.y;
            let y = if above >= free.top() {
                above
            } else {
                text.bottom() + away
            };
            if is_across(x) { pos2(x, y) } else { next }
        }
        _ => next,
    };
    let at = if free.intersects(icon) {
        let last = (free.max - size).max(free.min);
        at.clamp(free.min, last)
    } else {
        at
    };
    Rect::from_min_size(at.round(), size)
}

/// L'autre bout du câble, quand un équipement montre ses ports : son icône, puis tout ce qu'il occupe, étiquette comprise.
pub fn facing(ui: &Ui, top: f32, session: &Session, tools: &Tools) -> Option<(Rect, Rect)> {
    let id = tools.facing(session)?;
    let (icon, text) = places(session, id, ui.max_rect().min)?;
    let tag = Tag::of(ui, ui.max_rect().with_min_y(top), session, tools);
    let tag = tag.filter(|tag| tag.device == *id).map(|tag| tag.place);
    let all = [text, tag].into_iter().flatten().fold(icon, Rect::union);
    Some((icon, all))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Où que soit la pointe, le trait ne barre ni l'icône, ni son nom, d'où qu'il parte.
    #[test]
    fn le_cable_en_main_ne_barre_ni_l_icone_ni_son_nom() {
        let icon = Rect::from_center_size(pos2(500.0, 400.0), Vec2::splat(52.0));
        let texts = [
            None,
            Some(Rect::from_min_size(pos2(530.0, 385.0), vec2(120.0, 34.0))),
            Some(Rect::from_min_size(pos2(350.0, 385.0), vec2(120.0, 34.0))),
            Some(Rect::from_min_size(pos2(440.0, 430.0), vec2(120.0, 34.0))),
            Some(Rect::from_min_size(pos2(440.0, 336.0), vec2(120.0, 34.0))),
        ];
        for text in texts {
            let own = text.map_or(icon, |text| icon.union(text));
            for step in 0..360 {
                for far in [170.0, 300.0, 900.0] {
                    let to = icon.center() + far * Vec2::angled((step as f32).to_radians());
                    if own.expand(20.0).contains(to) {
                        continue;
                    }
                    for ends in [[leave(icon, text, to), to], [reach(icon, text, to), to]] {
                        assert!(!crosses(ends, icon), "{text:?} {ends:?}");
                        assert!(!text.is_some_and(|text| crosses(ends, text)), "{text:?} {ends:?}");
                    }
                }
            }
        }
        // Vers le bas, il part du coin de l'icône, sous le nom.
        let from = leave(icon, texts[1], pos2(900.0, 600.0));
        assert_eq!(from, pos2(531.0, 431.0));
    }

    #[test]
    fn l_etiquette_du_depart_est_au_dessus_du_nom() {
        let icon = Rect::from_center_size(pos2(500.0, 400.0), Vec2::splat(52.0));
        let size = vec2(74.0, TAG.1);
        let right = Rect::from_min_size(pos2(530.0, 385.0), vec2(120.0, 34.0));
        let left = Rect::from_min_size(pos2(350.0, 385.0), vec2(120.0, 34.0));
        let below = Rect::from_min_size(pos2(440.0, 430.0), vec2(120.0, 34.0));
        let free = Rect::from_min_max(Pos2::ZERO, pos2(1000.0, 800.0));
        assert_eq!(
            beside(icon, Some(right), size, free).left_bottom(),
            pos2(530.0, 382.0)
        );
        assert_eq!(
            beside(icon, Some(left), size, free).right_bottom(),
            pos2(470.0, 382.0)
        );
        // Les barres sont trop près : dessous.
        let under = beside(icon, Some(right), size, free.with_min_y(376.0));
        assert_eq!(under.top(), 422.0);
        for text in [None, Some(below)] {
            let place = beside(icon, text, size, free);
            assert!(place.left() > icon.right() && !text.is_some_and(|text| place.intersects(text)));
        }
    }

    /// Tant que l'icône se voit, l'étiquette est entière et ne cache pas l'icône, même quand le bord coupe le nom.
    #[test]
    fn l_etiquette_du_depart_reste_dans_la_fenetre() {
        let size = vec2(74.0, TAG.1);
        for width in [470.0, 620.0, 1280.0, 3440.0] {
            let free = Rect::from_min_max(pos2(0.0, 156.0), pos2(width, 540.0));
            let across = [-10.0, 0.0, 26.0, 60.0, 90.0];
            let across = across.into_iter().flat_map(|x| [x, width - x]);
            for x in across.chain([width / 2.0]) {
                for y in [170.0, 200.0, 350.0, 500.0, 530.0] {
                    let icon = Rect::from_center_size(pos2(x, y), Vec2::splat(52.0));
                    let place = |x: f32, y: f32| {
                        Rect::from_center_size(icon.center() + vec2(x, y), vec2(150.0, 34.0))
                    };
                    let names = [
                        place(105.0, 0.0),
                        place(-105.0, 0.0),
                        place(0.0, 47.0),
                        place(0.0, -47.0),
                    ];
                    for name in names.into_iter().map(Some).chain([None]) {
                        let tag = beside(icon, name, size, free);
                        assert!(
                            free.shrink(TAG_EDGE - 1.0).contains_rect(tag),
                            "{icon:?} {name:?} {tag:?}"
                        );
                        assert!(!tag.intersects(icon), "{icon:?} {name:?} {tag:?}");
                    }
                }
            }
        }
        // Le nom à gauche est coupé par le bord : l'étiquette passe de l'autre côté de l'icône.
        let free = Rect::from_min_max(pos2(0.0, 156.0), pos2(470.0, 540.0));
        let icon = Rect::from_center_size(pos2(60.0, 300.0), Vec2::splat(52.0));
        let name = Rect::from_min_max(pos2(-90.0, 283.0), pos2(32.0, 317.0));
        assert_eq!(
            beside(icon, Some(name), size, free).left(),
            icon.right() + TAG_AWAY
        );
        // Un départ parti hors de l'écran garde la sienne près de lui.
        let away = icon.translate(vec2(-300.0, 0.0));
        assert!(!free.intersects(beside(away, None, size, free)));
    }

    #[test]
    fn les_coins_laissent_le_nom_et_restent_centres() {
        let icon = Rect::from_center_size(pos2(500.0, 400.0), Vec2::splat(52.0));
        for text in [
            Rect::from_min_size(pos2(531.0, 385.0), vec2(120.0, 34.0)),
            Rect::from_min_size(pos2(349.0, 385.0), vec2(120.0, 34.0)),
            Rect::from_min_size(pos2(440.0, 431.0), vec2(120.0, 34.0)),
            Rect::from_min_size(pos2(440.0, 335.0), vec2(120.0, 34.0)),
        ] {
            let frame = around(icon, Some(text));
            assert_eq!(frame.center(), icon.center());
            assert!(!frame.expand(CORNERS.1).intersects(text), "{frame:?} {text:?}");
        }
        assert_eq!(around(icon, None), icon.expand(CORNERS.0));
    }
}
