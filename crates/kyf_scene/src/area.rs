//! Une zone : un cadre derrière tout le reste, et son titre.
//!
//! Le cadre tient au plan. Le titre est dans son coin du haut à gauche et garde sa taille à l'écran ; s'il y cachait un nom ou un
//! équipement, il est au-dessus du cadre. Comme une étiquette, sa place *dans le plan* ne fait que rétrécir quand on s'approche.
//! L'écran, les images, le clic et le survol lisent la même règle, [`View::title`].

use crate::font::Face;
use crate::label::{Align, Line, NAME_SIZE, Written, text_size};
use crate::{NAMES_FROM, Point, Rect, Token, View};
use std::sync::Arc;

/// Épaisseur de son trait, en pixels d'écran, à tous les zooms.
pub const LINE: f64 = 1.0;
/// Rayon de ses coins, dans l'unité du plan.
pub const CORNER: f64 = 2.0;
/// Le même, pour une zone arrondie. Jamais plus de la moitié du petit côté.
pub const ROUND: f64 = 28.0;
/// Du bord du cadre au titre, en pixels d'écran : à gauche, puis en haut.
const INSET: (f64, f64) = (8.0, 6.0);
/// Ce qu'un coin rond y ajoute, en parts de son rayon.
const ROUNDED: (f64, f64) = (0.3, 0.22);
/// Entre le titre et le cadre, quand il est au-dessus.
const ABOVE: f64 = 4.0;
/// Marge de son fond de chaque côté.
const PAD: f64 = 2.0;
/// Du haut de son fond à la ligne d'écriture, puis de celle-ci au bas, pour une taille de 1.
const LINES: (f64, f64) = (0.92, 0.24);
/// Côté du cadenas d'une zone verrouillée, et ce qui le sépare du titre.
const LOCK: (f64, f64) = (12.0, 4.0);

/// Le cadre d'une zone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AreaFrame {
    /// Sa place.
    pub rect: Rect,
    /// Vrai si ses coins sont ronds.
    pub rounded: bool,
    /// La couleur du trait ; le fond en a une teinte très légère.
    pub token: Token,
}

impl AreaFrame {
    /// Le rayon de ses coins, dans l'unité du plan.
    pub fn corner(&self) -> f64 {
        let most = self.rect.width().min(self.rect.height()) / 2.0;
        if self.rounded { ROUND } else { CORNER }.min(most)
    }

    /// Vrai si ce point est à `reach` au plus de son bord.
    pub fn is_edge(&self, point: Point, reach: f64) -> bool {
        // La distance à un rectangle aux coins ronds.
        let (center, corner) = (self.rect.center(), self.corner());
        let x = (point.x - center.x).abs() - (self.rect.width() / 2.0 - corner);
        let y = (point.y - center.y).abs() - (self.rect.height() / 2.0 - corner);
        let gap = x.max(0.0).hypot(y.max(0.0)) + x.max(y).min(0.0) - corner;
        gap.abs() <= reach
    }
}

/// Le titre d'une zone.
#[derive(Clone, Debug, PartialEq)]
pub struct AreaTitle {
    /// Le cadre qu'il nomme.
    pub frame: Rect,
    /// Le nom entier. Vide : seul le cadenas se montre, s'il y en a un.
    pub name: Line,
    /// Vrai si un cadenas est devant.
    pub locked: bool,
    /// Les couleurs des zones qui sont sous lui, de la plus grande à la sienne : son fond est le leur, et cache les câbles.
    pub inside: Arc<[Token]>,
    /// Les mêmes, quand il est au-dessus du cadre.
    pub above: Arc<[Token]>,
    /// Le zoom à partir duquel il s'écrit.
    pub from: f64,
    /// Celui à partir duquel il est dans le cadre. De plus loin, il est au-dessus.
    pub inside_from: f64,
    /// Celui à partir duquel il n'y est plus : de tout près, un texte de câble y prend sa place.
    pub inside_until: f64,
    /// Le rayon des coins du cadre, dans l'unité du plan : il s'en écarte.
    pub corner: f64,
}

/// Un titre à l'écran.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedTitle {
    /// Son fond, marges comprises.
    pub place: Rect,
    /// Vrai s'il est dans le cadre.
    pub is_inside: bool,
    /// Le cadenas.
    pub lock: Option<Rect>,
    /// Le texte, coupé s'il est plus large que le cadre.
    pub name: Line,
    /// Où il s'écrit.
    pub written: Written,
}

impl AreaTitle {
    /// Un titre dont les places restent à choisir : dans le cadre, à tous les zooms où un texte s'écrit.
    pub fn new(frame: Rect, name: &str, token: Token, locked: bool) -> Self {
        let inside = Arc::from([token]);
        Self {
            frame,
            name: Line::within(name, Face::Strong, NAME_SIZE, token, f64::INFINITY),
            locked,
            inside,
            above: Arc::from([]),
            from: NAMES_FROM,
            inside_from: NAMES_FROM,
            inside_until: f64::INFINITY,
            corner: CORNER,
        }
    }

    /// Vrai si, à ce zoom, il est dans le cadre et non au-dessus.
    pub fn is_inside(&self, zoom: f64) -> bool {
        zoom >= self.inside_from && zoom < self.inside_until
    }

    /// Du bord du cadre au titre, en pixels d'écran. Un coin rond l'écarte juste assez pour ne pas le toucher.
    fn inset(&self, zoom: f64) -> (f64, f64) {
        let round = (self.corner - CORNER).max(0.0) * zoom;
        (INSET.0 + ROUNDED.0 * round, INSET.1 + ROUNDED.1 * round)
    }

    /// Ce que prend le cadenas devant le texte.
    fn before(&self, marks: bool) -> f64 {
        let text = if self.name.text().is_empty() { 0.0 } else { LOCK.1 };
        if self.locked && marks { LOCK.0 + text } else { 0.0 }
    }

    /// Ce qu'il prend à l'écran, le coin du cadre étant à cette place.
    fn back(&self, corner: Point, zoom: f64, inside: bool, marks: bool) -> Rect {
        let (size, inset) = (text_size(NAME_SIZE, zoom), self.inset(zoom));
        let room = self.frame.width() * zoom - 2.0 * inset.0;
        let width = (self.before(marks) + self.name.width() * size).min(room.max(0.0));
        let height = (LINES.0 + LINES.1) * size;
        let left = corner.x + inset.0 - PAD;
        let top = corner.y + if inside { inset.1 } else { -ABOVE - height };
        Rect {
            min: Point::new(left, top),
            max: Point::new(left + width + 2.0 * PAD, top + height),
        }
    }

    /// La place qu'il prend dans le plan à ce zoom, jusqu'au coin du cadre. Plus on s'approche, plus elle est petite, et chacune
    /// contient les suivantes.
    pub fn zone(&self, zoom: f64, inside: bool) -> Rect {
        let corner = self.frame.min;
        let back = self.back(Point::default(), zoom, inside, true);
        // Coupé, le titre s'allonge quand on s'approche : on compte toute la largeur du cadre.
        let whole =
            self.inset(zoom).0 + self.before(true) + self.name.width() * text_size(NAME_SIZE, zoom) + PAD;
        let place = |x: f64, y: f64| Point::new(corner.x + x / zoom, corner.y + y / zoom);
        let right = self.frame.width().min(whole / zoom) * zoom;
        Rect::from_points(place(0.0, back.min.y.min(0.0)), place(right, back.max.y.max(0.0)))
    }

    /// Ce qu'il couvre du plan, sans le vide jusqu'au coin du cadre, entre ces deux zooms.
    pub fn span(&self, from: f64, until: f64, inside: bool) -> Rect {
        let at = |zoom: f64| {
            let back = self.back(Point::default(), zoom, inside, true);
            let corner = self.frame.min;
            let place = |point: Point| Point::new(corner.x + point.x / zoom, corner.y + point.y / zoom);
            Rect::from_points(place(back.min), place(back.max))
        };
        at(from).union(&at(until))
    }

    /// La plus grande place qu'il prend dans le plan, à tous les zooms où il s'écrit.
    pub fn reach(&self) -> Rect {
        let from = self.from.max(NAMES_FROM);
        let inside = self.zone(from.max(self.inside_from.min(crate::MAX_ZOOM)), true);
        let above = if self.is_inside(from) {
            self.inside_until
        } else {
            from
        };
        if above.is_finite() {
            inside.union(&self.zone(above, false))
        } else {
            inside
        }
    }
}

impl View {
    /// Un cadre à l'écran, et le rayon de ses coins. Son trait de [`LINE`] est à cheval sur son bord.
    pub fn area(&self, frame: &AreaFrame) -> (Rect, f64) {
        (self.rect_to_screen(&frame.rect), frame.corner() * self.zoom)
    }

    /// Un titre à l'écran ; `None` s'il ne s'écrit pas à ce zoom, ou si le cadre n'a pas la place d'une lettre. `marks` : avec son
    /// cadenas ; une image n'en a pas.
    pub fn title(&self, title: &AreaTitle, marks: bool) -> Option<PlacedTitle> {
        let zoom = self.zoom;
        let has_lock = marks && title.locked;
        if zoom < title.from.max(NAMES_FROM) || (title.name.text().is_empty() && !has_lock) {
            return None;
        }
        let size = text_size(NAME_SIZE, zoom);
        let is_inside = title.is_inside(zoom);
        let before = title.before(marks);
        let room = title.frame.width() * zoom - 2.0 * title.inset(zoom).0 - before;
        let name = title.name.cut_to(room / size);
        if name.text() == "…" || (room < 0.0 && has_lock) {
            return None;
        }
        let corner = self.to_screen(title.frame.min);
        let mut place = title.back(corner, zoom, is_inside, marks);
        let left = place.min.x + PAD;
        place.max.x = left + before + name.width() * size + PAD;
        let middle = Point::new(left + LOCK.0 / 2.0, place.center().y);
        Some(PlacedTitle {
            lock: has_lock.then(|| Rect::square(middle, LOCK.0)),
            written: Written {
                size,
                at: Point::new(left + before, place.min.y + LINES.0 * size),
                align: Align::Start,
            },
            place,
            is_inside,
            name,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect::from_points(Point::new(x, y), Point::new(x + width, y + height))
    }

    fn view(zoom: f64) -> View {
        View {
            zoom,
            origin: Point::default(),
        }
    }

    #[test]
    fn le_titre_est_dans_le_coin_et_reste_lisible() {
        let title = AreaTitle::new(
            rect(100.0, 40.0, 288.0, 192.0),
            "Salle serveurs",
            Token::VlanViolet,
            false,
        );
        let placed = view(1.0).title(&title, true).unwrap();
        assert_eq!((placed.written.at.x, placed.place.min.y), (108.0, 46.0));
        assert_eq!(placed.written.size, 13.0);
        assert_eq!(view(0.5).title(&title, true).unwrap().written.size, 12.0);
        assert_eq!(view(0.33).title(&title, true), None);
        // Au-dessus, son fond s'arrête à quatre pixels du cadre.
        let above = AreaTitle {
            inside_from: 2.0,
            ..title
        };
        let placed = view(1.0).title(&above, true).unwrap();
        assert!(!placed.is_inside && (placed.place.max.y - 36.0).abs() < 1e-9);
        assert!(view(2.0).title(&above, true).unwrap().is_inside);
    }

    #[test]
    fn un_titre_trop_long_est_coupe_a_la_largeur_du_cadre() {
        let name = "Salle serveurs du troisième étage, côté cour";
        let title = AreaTitle::new(rect(0.0, 0.0, 160.0, 100.0), name, Token::VlanGray, true);
        for zoom in [0.34, 0.6, 1.0, 1.7] {
            let placed = view(zoom).title(&title, true).unwrap();
            assert!(
                placed.name.text().ends_with('…') && placed.name.is_cut(),
                "{zoom}"
            );
            assert!(placed.place.max.x <= 160.0 * zoom - 8.0 + PAD + 1e-9, "{zoom}");
        }
        let wide = AreaTitle::new(rect(0.0, 0.0, 900.0, 100.0), name, Token::VlanGray, false);
        assert_eq!(view(1.0).title(&wide, true).unwrap().name.text(), name);
        // Sans place pour une lettre, rien.
        let small = AreaTitle::new(rect(0.0, 0.0, 40.0, 40.0), name, Token::VlanGray, false);
        assert_eq!(view(0.4).title(&small, true), None);
    }

    #[test]
    fn sans_nom_seul_le_cadenas_se_montre_et_jamais_dans_une_image() {
        let title =
            |name, locked| AreaTitle::new(rect(0.0, 0.0, 200.0, 100.0), name, Token::VlanGray, locked);
        assert_eq!(view(1.0).title(&title("", false), true), None);
        assert!(view(1.0).title(&title("", true), true).unwrap().lock.is_some());
        assert_eq!(view(1.0).title(&title("", true), false), None);
        let [with, without] = [true, false].map(|marks| view(1.0).title(&title("DMZ", true), marks).unwrap());
        assert_eq!(with.written.at.x - without.written.at.x, 16.0);
        assert_eq!(without.lock, None);
    }

    /// De plus près, sa place dans le plan reste dans celle d'avant : il suffit d'un zoom pour savoir ce qu'il touche ensuite.
    #[test]
    fn sa_place_dans_le_plan_ne_fait_que_retrecir() {
        let title = AreaTitle::new(
            rect(-50.0, 7.0, 260.0, 90.0),
            "Bâtiment B, rez-de-chaussée",
            Token::VlanBlue,
            true,
        );
        let round = AreaTitle {
            corner: ROUND,
            ..title.clone()
        };
        for (title, inside) in [(&title, true), (&title, false), (&round, true), (&round, false)] {
            let mut before = title.zone(NAMES_FROM, inside);
            for step in 35..400 {
                let now = title.zone(f64::from(step) / 100.0, inside);
                let wide = before.expand(1e-9);
                assert!(
                    wide.contains(now.min) && wide.contains(now.max),
                    "{step} {inside}"
                );
                before = now;
            }
        }
    }

    /// Ni de loin ni de près, le coin d'une zone arrondie ne passe sur la première lettre.
    #[test]
    fn un_coin_rond_ne_touche_pas_le_titre() {
        let frame = AreaFrame {
            rect: rect(0.0, 0.0, 300.0, 200.0),
            rounded: true,
            token: Token::VlanGray,
        };
        let title = AreaTitle {
            corner: frame.corner(),
            ..AreaTitle::new(frame.rect, "Salle", frame.token, false)
        };
        for zoom in [0.34, 0.5, 1.0, 2.0, 4.0] {
            let written = view(zoom).title(&title, true).unwrap().written;
            // Le haut à gauche de la majuscule.
            let x = written.at.x / zoom;
            let y = (written.at.y - 0.75 * written.size) / zoom;
            let corner = frame.corner();
            let away = (corner - x).max(0.0).hypot((corner - y).max(0.0));
            assert!(away < corner, "{zoom} {x} {y}");
        }
    }

    #[test]
    fn le_bord_suit_les_coins_ronds() {
        let mut frame = AreaFrame {
            rect: rect(0.0, 0.0, 200.0, 100.0),
            rounded: false,
            token: Token::VlanGray,
        };
        for point in [(0.0, 50.0), (5.0, 50.0), (-5.0, 50.0), (100.0, 95.0), (3.0, 3.0)] {
            assert!(frame.is_edge(Point::new(point.0, point.1), 6.0), "{point:?}");
        }
        for point in [(100.0, 50.0), (20.0, 20.0), (-7.0, 50.0), (210.0, 50.0)] {
            assert!(!frame.is_edge(Point::new(point.0, point.1), 6.0), "{point:?}");
        }
        frame.rounded = true;
        // Le coin n'est plus là : le trait passe plus loin.
        assert!(!frame.is_edge(Point::new(0.0, 0.0), 6.0));
        let on = 28.0 * (1.0 - std::f64::consts::FRAC_1_SQRT_2);
        assert!(frame.is_edge(Point::new(on, on), 0.01));
        // Jamais plus de la moitié du petit côté.
        frame.rect = rect(0.0, 0.0, 200.0, 40.0);
        assert_eq!(frame.corner(), 20.0);
    }
}
