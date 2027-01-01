//! Où se pose le menu des ports (planche 2E) : du côté de l'équipement où rien n'est écrit, sinon après son texte, sinon dessous, puis
//! dessus. S'il ne tient nulle part, le plan glisse, juste assez. Dans une fenêtre étroite, il se pose en bas, sur toute la largeur.
//!
//! Rien ici ne dessine ni ne connaît la fenêtre : des rectangles entrent, un rectangle sort.

use crate::plug::crosses;
use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};

/// La longueur du trait entre l'équipement et le menu.
const TIE: f32 = 24.0;
/// Ce que le menu laisse autour de l'icône, pour son relief, puis autour de son texte.
const AROUND: (f32, f32) = (10.0, 4.0);
/// Le trait touche le menu à cette distance de ses coins, au moins.
const HOLD: f32 = 14.0;
/// Entre le menu et l'autre bout du câble ; entre l'équipement et le menu posé en bas.
const GAP: f32 = 8.0;
/// Dans une fenêtre moins large, un menu qui n'a de place d'aucun côté se pose en bas lui aussi.
const WIDE: f32 = 900.0;
/// Un écart que l'arrondi peut laisser.
const SLACK: f32 = 0.6;

/// Le côté de l'équipement où est le menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Right,
    Left,
    Below,
    Above,
}

/// Ce que le menu évite en plus de son équipement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Avoids {
    /// L'autre bout du câble, et le câble.
    Cable,
    /// L'autre bout.
    Other,
    Nothing,
}

/// Tout ce qui compte, en pixels de la fenêtre.
#[derive(Clone, Debug)]
pub struct Scene {
    /// L'icône de l'équipement, puis la place de ce qui s'écrit à côté.
    pub icon: Rect,
    pub text: Option<Rect>,
    /// L'autre bout du câble : son icône, puis tout ce qu'il occupe.
    pub other: Option<(Rect, Rect)>,
    /// La barre du câble, s'il est branché. Le menu la laisse voir s'il a une autre bonne place.
    pub bar: Option<Rect>,
    /// Ce que les barres laissent du plan.
    pub free: Rect,
    /// La largeur du menu, puis sa hauteur : au moins, au plus.
    pub width: f32,
    pub heights: (f32, f32),
    /// La fenêtre est étroite : le menu se pose en bas, d'un bord à l'autre.
    pub is_narrow: bool,
    /// Posé en bas : où il finit, sa hauteur au moins, et celle du message au-dessus de lui.
    pub low: (f32, f32, f32),
}

/// La place du menu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub menu: Rect,
    /// Le trait qui le relie à l'équipement. `None` s'il n'est pas contre lui, ou s'il est en bas.
    pub tie: Option<[Pos2; 2]>,
    /// De combien le plan doit glisser pour que cette place soit la bonne.
    pub slide: Vec2,
    /// Il est posé en bas, d'un bord à l'autre.
    pub is_low: bool,
}

/// Trouve la place du menu. `slides` : le plan peut glisser, et l'équipement doit se voir en entier avec son texte. Une fois qu'il a
/// glissé, la même question sans `slides` rend la même place.
pub fn find(scene: &Scene, slides: bool) -> Spot {
    let by = if slides { scene.needs() } else { Vec2::ZERO };
    Spot {
        slide: by,
        ..scene.shifted(by).settled()
    }
}

/// Le plus petit décalage qui amène `low..high` dans `start..end`. Trop grand, il garde le bord que désigne `keeps_high`.
fn fit((low, high): (f32, f32), (start, end): (f32, f32), keeps_high: bool) -> f32 {
    let (up, down) = ((start - low).max(0.0), (end - high).min(0.0));
    if keeps_high {
        if down < 0.0 { down } else { up.min(end - high) }
    } else if up > 0.0 {
        up
    } else {
        down.max(start - low)
    }
}

fn inside(value: f32, low: f32, high: f32) -> f32 {
    value.min(high).max(low)
}

impl Scene {
    /// La même, plan glissé de `by`.
    fn shifted(&self, by: Vec2) -> Self {
        Self {
            icon: self.icon.translate(by),
            text: self.text.map(|text| text.translate(by)),
            other: self
                .other
                .map(|(icon, all)| (icon.translate(by), all.translate(by))),
            bar: self.bar.map(|bar| bar.translate(by)),
            ..self.clone()
        }
    }

    /// L'équipement et son texte, avec ce qu'il faut d'air.
    fn ring(&self) -> Rect {
        let icon = self.icon.expand(AROUND.0);
        self.text.map_or(icon, |text| icon.union(text.expand(AROUND.1)))
    }

    /// Vrai si le menu se pose en bas : la fenêtre est étroite, ou trop petite pour lui, l'équipement et son nom côte à côte. Cela ne
    /// dépend pas de la place de l'équipement : le menu ne change pas de forme quand le plan bouge.
    fn is_low(&self) -> bool {
        let (ring, free) = (self.ring().size(), self.free.size() + Vec2::splat(SLACK));
        let beside = ring.x + TIE + self.width <= free.x && ring.y <= free.y;
        let under = ring.x <= free.x && ring.y + TIE + self.heights.0 <= free.y;
        self.is_narrow || !(beside || under) && self.free.width() < WIDE
    }

    /// Les côtés, du meilleur au dernier.
    fn sides(&self) -> [Side; 4] {
        let is_right = self.text.is_some_and(|text| text.left() >= self.icon.center().x);
        let (first, second) = if is_right {
            (Side::Left, Side::Right)
        } else {
            (Side::Right, Side::Left)
        };
        [first, second, Side::Below, Side::Above]
    }

    /// Ce qui se voit au-dessus d'un menu posé en bas : l'équipement et l'autre bout du câble, ou lui seul si les deux n'y tiennent pas.
    fn kept(&self) -> Rect {
        let (bottom, least, message) = self.low;
        let ring = self.ring();
        let both = self
            .other
            .map_or(ring, |(_, all)| ring.union(all.expand(AROUND.1)));
        let room = bottom - least - message - GAP - self.free.top();
        if both.width() <= self.free.width() && both.height() <= room {
            both
        } else {
            ring
        }
    }

    /// Où finit ce qui se voit de l'équipement au-dessus d'un menu posé en bas, et ce menu.
    fn at_bottom(&self) -> (f32, Rect) {
        let ((bottom, least, message), most) = (self.low, self.heights.1);
        let room = bottom - self.free.top();
        let above = self.kept().height() + GAP + message;
        let height = inside(room - above, least, most).min(room).round();
        let corner = pos2(self.free.left(), bottom - height);
        let menu = Rect::from_min_size(corner, vec2(self.free.width(), height));
        (menu.top() - GAP - message, menu)
    }

    /// Les places de ce côté où le menu est entier et ne touche pas l'équipement : au milieu, puis à côté de l'autre bout, puis de la barre du câble.
    fn on(&self, side: Side) -> impl Iterator<Item = Spot> + use<> {
        let (ring, free, middle) = (self.ring(), self.free, self.icon.center());
        let (width, (least, most)) = (self.width, self.heights);
        let others = [self.other.map(|(_, all)| all), self.bar].map(|place| Some(place?.expand(GAP)));
        let others = others.into_iter().flatten();
        let mut found = Vec::new();
        let mut add = |menu: Rect, tie: [Pos2; 2]| {
            let is_held = match side {
                Side::Right | Side::Left => (menu.top() + HOLD..=menu.bottom() - HOLD).contains(&middle.y),
                Side::Below | Side::Above => (menu.left() + HOLD..=menu.right() - HOLD).contains(&middle.x),
            };
            let is_whole = free.expand(SLACK).contains_rect(menu);
            if is_held && is_whole && menu.height() >= least - SLACK {
                found.push(Spot {
                    menu,
                    tie: Some(tie),
                    slide: Vec2::ZERO,
                    is_low: false,
                });
            }
        };
        match side {
            Side::Right | Side::Left => {
                let (from, left) = if side == Side::Right {
                    (ring.right(), ring.right() + TIE)
                } else {
                    (ring.left(), ring.left() - TIE - width)
                };
                let edge = if side == Side::Right { left } else { left + width };
                let tie = [pos2(from, middle.y), pos2(edge, middle.y)];
                let tall = most.min(free.height());
                let top = inside(middle.y - tall / 2.0, free.top(), free.bottom() - tall);
                let mut put = |top: f32, tall: f32| {
                    add(Rect::from_min_size(pos2(left, top), vec2(width, tall)), tie);
                };
                put(top, tall);
                for other in others {
                    let tall = most.min(other.top() - free.top());
                    put(other.top() - tall, tall);
                    put(other.bottom(), most.min(free.bottom() - other.bottom()));
                }
            }
            Side::Below | Side::Above => {
                let (from, edge) = if side == Side::Below {
                    (ring.bottom(), ring.bottom() + TIE)
                } else {
                    (ring.top(), ring.top() - TIE)
                };
                let tie = [pos2(middle.x, from), pos2(middle.x, edge)];
                let (top, tall) = if side == Side::Below {
                    (edge, most.min(free.bottom() - edge))
                } else {
                    let tall = most.min(edge - free.top());
                    (edge - tall, tall)
                };
                let left = inside(middle.x - width / 2.0, free.left(), free.right() - width);
                let beside = others.flat_map(|other| [other.left() - width, other.right()]);
                for left in [left].into_iter().chain(beside) {
                    add(Rect::from_min_size(pos2(left, top), vec2(width, tall)), tie);
                }
            }
        }
        found.into_iter()
    }

    fn is_clear(&self, spot: &Spot, avoids: Avoids) -> bool {
        let Some((icon, all)) = self.other.filter(|_| avoids != Avoids::Nothing) else {
            return true;
        };
        let cable = [icon.center(), self.icon.center()];
        let is_seen = !spot.menu.intersects(all) && !spot.tie.is_some_and(|tie| crosses(tie, all));
        is_seen && (avoids == Avoids::Other || !crosses(cable, spot.menu))
    }

    /// La première bonne place contre l'équipement.
    fn beside(&self, avoids: Avoids) -> Option<Spot> {
        let mut all = self.sides().into_iter().flat_map(|side| self.on(side));
        all.find(|spot| self.is_clear(spot, avoids))
    }

    /// La place du menu sans que rien ne glisse.
    fn settled(&self) -> Spot {
        if self.is_low() {
            return Spot {
                menu: self.at_bottom().1,
                tie: None,
                slide: Vec2::ZERO,
                is_low: true,
            };
        }
        let shows_bar = |spot: &Spot| self.bar.is_none_or(|bar| !spot.menu.intersects(bar));
        for avoids in [Avoids::Cable, Avoids::Other] {
            let mut all = self.sides().into_iter().flat_map(|side| self.on(side));
            if let Some(spot) = all.find(|spot| shows_bar(spot) && self.is_clear(spot, avoids)) {
                return spot;
            }
        }
        let mut beside = [Avoids::Cable, Avoids::Other, Avoids::Nothing].into_iter();
        beside
            .find_map(|avoids| self.beside(avoids))
            .unwrap_or_else(|| self.in_a_corner())
    }

    /// Le plan a été déplacé sous le menu ouvert : le coin où il cache le moins l'équipement, puis l'autre bout.
    fn in_a_corner(&self) -> Spot {
        let (free, ring) = (self.free, self.ring());
        let size = vec2(self.width, self.heights.1.min(free.height()));
        let hidden = |menu: Rect| {
            let area = |place: Rect| {
                let common = menu.intersect(place);
                common.width().max(0.0) * common.height().max(0.0)
            };
            10.0 * area(ring) + self.other.map_or(0.0, |(_, all)| area(all))
        };
        let (right, bottom) = (free.right() - size.x, free.bottom() - size.y);
        let corners = [
            free.min,
            pos2(right, free.top()),
            pos2(free.left(), bottom),
            pos2(right, bottom),
        ];
        let corners = corners.map(|corner| Rect::from_min_size(corner, size));
        let best = corners
            .into_iter()
            .min_by(|a, b| hidden(*a).total_cmp(&hidden(*b)));
        Spot {
            menu: best.unwrap_or(corners[0]),
            tie: None,
            slide: Vec2::ZERO,
            is_low: false,
        }
    }

    /// De combien glisse le plan : assez pour que l'équipement et son texte se voient, et que le menu ait une place contre eux.
    fn needs(&self) -> Vec2 {
        let (free, ring) = (self.free, self.ring());
        if self.is_low() {
            let (end, ring) = (self.at_bottom().0, self.kept());
            // Trop haut pour ce qui reste, il passe sous les barres du haut, jamais sous le menu.
            let down = fit((ring.top(), ring.bottom()), (free.top(), end), true);
            return vec2(self.across(ring, 0.0), down);
        }
        let is_seen = free.expand(SLACK).contains_rect(ring);
        if is_seen && (self.beside(Avoids::Cable).is_some() || self.beside(Avoids::Other).is_some()) {
            return Vec2::ZERO;
        }
        let ways = self.sides().map(|side| self.way(side));
        let cost = |by: &Vec2| {
            let ring = ring.translate(*by);
            let out =
                |low: f32, high: f32, start: f32, end: f32| (start - low).max(0.0) + (high - end).max(0.0);
            let out = out(ring.left(), ring.right(), free.left(), free.right())
                + out(ring.top(), ring.bottom(), free.top(), free.bottom());
            by.length() + 100.0 * out
        };
        for avoids in [Avoids::Other, Avoids::Nothing] {
            let good = ways
                .iter()
                .filter(|by| self.shifted(**by).beside(avoids).is_some());
            if let Some(by) = good.min_by(|a, b| cost(a).total_cmp(&cost(b))) {
                return *by;
            }
        }
        Vec2::ZERO
    }

    /// Le glissement de côté qui montre l'équipement ; s'il est trop large avec son texte, son icône d'abord.
    fn across(&self, ring: Rect, by: f32) -> f32 {
        let free = (self.free.left(), self.free.right());
        let first = by + fit((ring.left() + by, ring.right() + by), free, false);
        let icon = self.icon.expand(AROUND.0);
        first + fit((icon.left() + first, icon.right() + first), free, false)
    }

    /// Le plus petit glissement qui fait une place de ce côté.
    fn way(&self, side: Side) -> Vec2 {
        let (free, ring) = (self.free, self.ring());
        let along = (free.left(), free.right());
        let down = (free.top(), free.bottom());
        let (wide, tall) = (TIE + self.width, TIE + self.heights.0);
        let icon = self.icon.expand(AROUND.0);
        let level = || {
            let first = fit((ring.top(), ring.bottom()), down, false);
            first + fit((icon.top() + first, icon.bottom() + first), down, false)
        };
        match side {
            Side::Right => vec2(fit((ring.left(), ring.right() + wide), along, true), level()),
            Side::Left => vec2(fit((ring.left() - wide, ring.right()), along, false), level()),
            Side::Below => vec2(
                self.across(ring, 0.0),
                fit((ring.top(), ring.bottom() + tall), down, true),
            ),
            Side::Above => vec2(
                self.across(ring, 0.0),
                fit((ring.top() - tall, ring.bottom()), down, false),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDTHS: [f32; 13] = [
        470.0, 540.0, 619.0, 620.0, 700.0, 800.0, 980.0, 1280.0, 1440.0, 1920.0, 2200.0, 2560.0, 3440.0,
    ];
    const HEIGHTS: [f32; 5] = [540.0, 640.0, 800.0, 1080.0, 1440.0];

    /// Une fenêtre de cette taille, telle que la laissent les barres.
    fn free(width: f32, height: f32) -> Rect {
        let top = if width < 700.0 { 154.0 } else { 102.0 };
        Rect::from_min_max(pos2(12.0, top), pos2(width - 12.0, height - 105.0))
    }

    /// Le côté de l'icône, et la largeur de son texte, au plus : ceux d'un plan de loin, à 100 % et de près.
    const SCALES: [(f32, f32); 4] = [(12.0, 60.0), (26.0, 110.0), (52.0, 190.0), (78.0, 250.0)];

    /// Le texte de chaque côté de l'icône, ou aucun.
    fn texts(icon: Rect, wide: f32) -> [Option<Rect>; 5] {
        let (center, size) = (icon.center(), vec2(wide, icon.height() * 0.7));
        let away = icon.width() / 2.0 + 6.0;
        let at = |x: f32, y: f32| Some(Rect::from_center_size(center + vec2(x, y), size));
        [
            None,
            at(away + size.x / 2.0, 0.0),
            at(-away - size.x / 2.0, 0.0),
            at(0.0, away + size.y / 2.0),
            at(0.0, -away - size.y / 2.0),
        ]
    }

    /// Le milieu, chaque bord et chaque coin, en dedans, dessus et en dehors.
    fn centers(free: Rect) -> Vec<Pos2> {
        let along = |low: f32, high: f32| {
            let near = [-20.0, 0.0, 15.0, 60.0, 140.0];
            let mut all: Vec<f32> = near.iter().flat_map(|by| [low + by, high - by]).collect();
            all.extend([0.35, 0.5, 0.7].map(|share| low + share * (high - low)));
            all
        };
        let (across, down) = (along(free.left(), free.right()), along(free.top(), free.bottom()));
        let down = &down;
        across
            .into_iter()
            .flat_map(|x| down.iter().map(move |y| pos2(x, *y)))
            .collect()
    }

    fn scene(width: f32, height: f32, center: Pos2, side: f32) -> Scene {
        let free = free(width, height);
        Scene {
            icon: Rect::from_center_size(center, Vec2::splat(side)),
            text: None,
            other: None,
            bar: None,
            free,
            width: 332.0_f32.min(free.width()),
            heights: (236.0, 434.0),
            is_narrow: width < 620.0,
            low: (height - 12.0, 214.0, 0.0),
        }
    }

    /// Dans la plus petite fenêtre, de près, l'équipement et son nom ne tiennent pas entre les barres et le menu : leur haut est caché.
    fn is_tight(scene: &Scene) -> bool {
        let (bottom, least, _) = scene.low;
        scene.is_low() && scene.ring().height() + GAP + least > bottom - scene.free.top()
    }

    /// Ce que toute place doit tenir, une fois le plan glissé.
    fn check(before: &Scene, spot: Spot) {
        let scene = before.shifted(spot.slide);
        let menu = spot.menu;
        let what = || format!("{before:?}\n{spot:?}");
        let (left, right) = (scene.free.left() - SLACK, scene.free.right() + SLACK);
        assert!(menu.left() >= left && menu.right() <= right, "{}", what());
        let (bottom, least) = if spot.is_low {
            (scene.low.0, scene.low.1)
        } else {
            (scene.free.bottom(), scene.heights.0)
        };
        let is_whole = menu.top() >= scene.free.top() - SLACK && menu.bottom() <= bottom + SLACK;
        assert!(is_whole, "{}", what());
        assert!(menu.height() >= least - SLACK, "{}", what());
        for place in [Some(scene.icon), scene.text].into_iter().flatten() {
            assert!(!menu.intersects(place), "{}", what());
        }
        let tight = is_tight(&scene);
        assert!(
            tight || scene.free.expand(SLACK).contains_rect(scene.icon),
            "{}",
            what()
        );
        assert!(!tight || scene.icon.width() > 60.0, "{}", what());
        // La même question, une fois le plan glissé : la même réponse.
        let again = find(&scene, false);
        let same = (again.menu.min - menu.min).length() + (again.menu.max - menu.max).length();
        assert!(same < 1.0, "{}\n{again:?}", what());
        match spot.tie {
            None => assert!(spot.is_low, "{}", what()),
            Some([from, to]) => {
                assert!((from.distance(to) - TIE).abs() < 0.01);
                assert!(menu.expand(0.1).contains(to), "{}", what());
                let texts = scene.text.is_some_and(|text| crosses([from, to], text));
                assert!(!texts && !crosses([from, to], scene.icon), "{}", what());
            }
        }
    }

    #[test]
    fn le_menu_est_entier_et_ne_cache_ni_l_equipement_ni_son_nom() {
        for width in WIDTHS {
            for height in HEIGHTS {
                for center in centers(free(width, height)) {
                    for (side, wide) in SCALES {
                        for text in texts(Rect::from_center_size(center, Vec2::splat(side)), wide) {
                            let scene = Scene {
                                text,
                                ..scene(width, height, center, side)
                            };
                            let spot = find(&scene, true);
                            check(&scene, spot);
                            // Un nom qui tient dans la fenêtre s'y voit en entier.
                            let text = scene.shifted(spot.slide).text;
                            let room = scene.free.expand(SLACK);
                            let is_seen = text.is_none_or(|text| room.contains_rect(text));
                            assert!(is_seen || is_tight(&scene), "{scene:?} {spot:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn le_menu_laisse_voir_l_autre_bout() {
        for width in WIDTHS.into_iter().filter(|width| *width >= 980.0) {
            for height in HEIGHTS.into_iter().filter(|height| *height >= 800.0) {
                for center in centers(free(width, height)) {
                    let icon = Rect::from_center_size(center, Vec2::splat(52.0));
                    for text in [None, texts(icon, 150.0)[1]] {
                        for (x, y) in [
                            (300.0, 0.0),
                            (-300.0, 20.0),
                            (0.0, 180.0),
                            (40.0, -180.0),
                            (260.0, 200.0),
                        ] {
                            let other = Rect::from_center_size(center + vec2(x, y), Vec2::splat(52.0));
                            let all = other.union(other.translate(vec2(90.0, 0.0)));
                            let scene = Scene {
                                text,
                                other: Some((other, all)),
                                ..scene(width, height, center, 52.0)
                            };
                            let spot = find(&scene, true);
                            check(&scene, spot);
                            let all = all.translate(spot.slide);
                            assert!(!spot.menu.intersects(all), "{scene:?} {spot:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn il_va_du_cote_sans_texte_puis_apres_puis_dessous_puis_dessus() {
        let side = |center: Pos2, text: usize, size: [f32; 2]| {
            let mut scene = scene(size[0], size[1], center, 52.0);
            scene.text = texts(scene.icon, 150.0)[text];
            let spot = find(&scene, true);
            assert_eq!(spot.slide, Vec2::ZERO, "{scene:?}");
            let ring = scene.ring();
            if spot.menu.left() >= ring.right() {
                Side::Right
            } else if spot.menu.right() <= ring.left() {
                Side::Left
            } else if spot.menu.top() >= ring.bottom() {
                Side::Below
            } else {
                Side::Above
            }
        };
        let wide = [1280.0, 1080.0];
        for (text, expected) in [
            (0, Side::Right),
            (1, Side::Left),
            (2, Side::Right),
            (3, Side::Right),
            (4, Side::Right),
        ] {
            assert_eq!(side(pos2(640.0, 500.0), text, wide), expected, "{text}");
        }
        // Trop près du bord : après le texte.
        assert_eq!(side(pos2(300.0, 500.0), 1, wide), Side::Right);
        // Ni à gauche, ni à droite : dessous, puis dessus.
        assert_eq!(side(pos2(300.0, 300.0), 1, [700.0, 1080.0]), Side::Below);
        assert_eq!(side(pos2(300.0, 900.0), 1, [700.0, 1080.0]), Side::Above);
    }

    #[test]
    fn le_plan_ne_glisse_que_s_il_le_faut() {
        for center in centers(free(1280.0, 800.0)) {
            let mut scene = scene(1280.0, 800.0, center, 52.0);
            scene.text = texts(scene.icon, 150.0)[1];
            let fits = scene.free.contains_rect(scene.ring()) && scene.beside(Avoids::Nothing).is_some();
            let slide = find(&scene, true).slide;
            assert_eq!(slide == Vec2::ZERO, fits, "{scene:?} {slide:?}");
            // Jamais quand c'est la main qui déplace le plan.
            assert_eq!(find(&scene, false).slide, Vec2::ZERO);
        }
    }

    #[test]
    fn en_bas_il_prend_la_largeur_et_laisse_la_place_d_un_message() {
        let mut scene = scene(470.0, 540.0, pos2(235.0, 420.0), 52.0);
        let spot = find(&scene, true);
        assert_eq!((spot.menu.left(), spot.menu.right()), (12.0, 458.0));
        assert_eq!((spot.menu.bottom(), spot.tie), (528.0, None));
        assert!(spot.slide.x == 0.0 && spot.slide.y < 0.0);
        // Juste assez : l'équipement arrive au bord du menu.
        let gap = spot.menu.top() - scene.ring().translate(spot.slide).bottom();
        assert!((gap - GAP).abs() < 1.0, "{gap}");
        scene.low.2 = 46.0;
        let message = find(&scene, true);
        let gap = message.menu.top() - scene.ring().translate(message.slide).bottom();
        assert!((gap - GAP - 46.0).abs() < 1.0, "{gap}");
        // Plus près, l'équipement ne tient plus au-dessus : il passe sous les barres du haut, jamais sous le menu.
        scene.icon = Rect::from_center_size(scene.icon.center(), Vec2::splat(208.0));
        let spot = find(&scene, true);
        assert!(!spot.menu.intersects(scene.icon.translate(spot.slide)));
    }

    #[test]
    fn en_bas_les_deux_bouts_se_voient_s_ils_tiennent() {
        let icon = |x: f32, y: f32| Rect::from_center_size(pos2(x, y), Vec2::splat(26.0));
        let scene = |other: Rect| Scene {
            icon: icon(235.0, 420.0),
            other: Some((other, other)),
            ..scene(470.0, 540.0, pos2(235.0, 420.0), 26.0)
        };
        for (other, both) in [(icon(200.0, 350.0), true), (icon(235.0, 200.0), false)] {
            let before = scene(other);
            let spot = find(&before, true);
            check(&before, spot);
            let other = other.translate(spot.slide);
            let is_seen = before.free.contains_rect(other) && !spot.menu.intersects(other);
            assert_eq!(is_seen, both, "{spot:?}");
        }
    }

    #[test]
    fn sans_place_a_cote_il_se_pose_en_bas_d_une_petite_fenetre_seulement() {
        let is_low = |size: [f32; 2], wide: f32| {
            let mut scene = scene(size[0], size[1], pos2(300.0, 300.0), 52.0);
            scene.text = texts(scene.icon, wide)[1];
            find(&scene, true).is_low
        };
        assert!(is_low([470.0, 1440.0], 60.0) && is_low([619.0, 800.0], 60.0));
        assert!(is_low([620.0, 540.0], 190.0));
        assert!(!is_low([620.0, 540.0], 100.0) && !is_low([620.0, 800.0], 190.0));
        assert!(!is_low([1280.0, 540.0], 1200.0));
    }

    #[test]
    fn de_tres_pres_le_menu_reste_entier() {
        for width in [980.0, 1280.0, 3440.0] {
            let mut scene = scene(width, 800.0, pos2(300.0, 400.0), 700.0);
            scene.text = texts(scene.icon, 900.0)[1];
            let spot = find(&scene, true);
            assert!(scene.free.expand(SLACK).contains_rect(spot.menu), "{spot:?}");
        }
    }
}
