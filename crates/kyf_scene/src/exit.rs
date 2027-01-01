//! Un renvoi : le câble qui quitte la page s'arrête près de son équipement, et un cadre dit où il continue.
//!
//! Il tient au plan, mais son cadre et ses textes gardent leur taille à l'écran. De loin il en dit moins : deux lignes, puis le nom, puis
//! la flèche seule, puis le trait seul. L'écran, les images, le clic et le survol lisent la même règle, [`View::exit`].

use crate::font::{Face, letter};
use crate::label::{Align, Frame, Label, Line, Row, Written};
use crate::path::Path;
use crate::{Point, Rect, Stroke, View};

/// Taille de la première ligne, puis de la page, en pixels d'écran.
pub const SIZES: (f64, f64) = (12.5, 12.0);
/// Zoom à partir duquel les deux lignes se lisent ; puis le nom seul ; puis la flèche seule.
pub const FULL_FROM: f64 = 0.55;
/// Voir [`FULL_FROM`].
pub const SHORT_FROM: f64 = crate::NAMES_FROM;
/// Voir [`FULL_FROM`]. Plus loin, le cadre serait plus grand que les équipements.
pub const ARROW_FROM: f64 = 0.15;
/// Vide gardé entre deux cadres, en pixels d'écran.
pub const BETWEEN: f64 = 8.0;
/// Rayon des coins du cadre, en pixels d'écran.
pub const CORNER: f64 = 2.0;
/// Marges du cadre, à gauche et à droite, puis en haut et en bas.
const PAD: (f64, f64) = (8.0, 3.0);
/// Côté de la flèche.
const ARROW: f64 = 14.0;
/// Hauteur de la première ligne, puis de la seconde.
const LINES: (f64, f64) = (16.5, 15.5);
/// Du haut d'une ligne à sa ligne d'écriture, pour chacune.
const BASELINES: (f64, f64) = (12.5, 11.5);
/// Rayon des coins du trait, dans l'unité du plan.
const TURN: f64 = 8.0;

/// Ce que montre un renvoi à un zoom donné.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// La flèche seule.
    Arrow,
    /// Le nom et la flèche.
    Short,
    /// « vers » et le nom, et la page dessous.
    Full,
}

impl Form {
    /// Toutes, de la plus petite à la plus grande.
    pub const ALL: [Self; 3] = [Self::Arrow, Self::Short, Self::Full];
}

/// L'étiquette de VLAN d'un câble seul.
#[derive(Clone, Debug, PartialEq)]
pub struct Tag {
    /// Son texte, de [`FULL_FROM`] à `whole_from`.
    pub short: Line,
    /// Son texte entier.
    pub whole: Line,
    /// Le zoom à partir duquel il s'écrit.
    pub whole_from: f64,
    /// Son cadre.
    pub frame: Frame,
}

/// Un renvoi, dans l'unité du plan sauf mention contraire.
#[derive(Clone, Debug, PartialEq)]
pub struct Exit {
    /// Le centre de son équipement.
    pub from: Point,
    /// Vrai s'il est au-dessus.
    pub up: bool,
    /// Du centre de l'équipement à son bord, où part le trait.
    pub near: f64,
    /// Du centre au cadre.
    pub length: f64,
    /// Où le trait part, à côté du centre.
    pub start: f64,
    /// À quelle distance du centre il tourne, s'il doit tourner.
    pub turn: f64,
    /// De combien tout le peigne est décalé.
    pub shift: f64,
    /// La place du cadre dans le peigne, pour chaque forme, en pixels d'écran : voir [`Form::ALL`].
    pub aside: [f64; 3],
    /// Le zoom à partir duquel chaque forme a la place de s'écrire. Croissants.
    pub from_zoom: [f64; 3],
    /// Le trait : celui de son câble.
    pub stroke: Stroke,
    /// « vers ».
    pub verb: Line,
    /// L'autre bout, ou combien ils sont.
    pub name: Line,
    /// La page.
    pub page: Line,
    /// Pour un câble seul.
    pub tag: Option<Tag>,
}

/// Un renvoi à l'écran.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedExit {
    /// Le trait, dans le plan, de l'équipement au cadre.
    pub path: Path,
    /// Le cadre. `None` de trop loin, ou sans la place : il ne reste que le trait.
    pub frame: Option<Rect>,
    /// Ce que montre le cadre.
    pub form: Form,
    /// L'étiquette de VLAN, posée sur le trait.
    pub tag: Option<Label>,
    /// La place de la flèche.
    pub arrow: Option<Rect>,
}

impl Exit {
    /// La taille du cadre, en pixels d'écran. `arrow` : avec sa flèche.
    pub fn size(&self, form: Form, arrow: bool) -> Point {
        let (name, page) = (self.name.width() * SIZES.0, self.page.width() * SIZES.1);
        let (text, height) = match form {
            Form::Arrow => (0.0, LINES.0),
            Form::Short => (name, LINES.0),
            Form::Full => ((self.before_name() + name).max(page), LINES.0 + LINES.1),
        };
        let after = match (arrow, form) {
            (false, _) => 0.0,
            (true, Form::Arrow) => ARROW,
            (true, _) => PAD.0 + ARROW,
        };
        Point::new(text + after + 2.0 * PAD.0, height + 2.0 * PAD.1)
    }

    /// Du début de la première ligne à celui du nom.
    fn before_name(&self) -> f64 {
        (self.verb.width() + letter(Face::Regular, ' ')) * SIZES.0
    }

    /// Ce qu'il montre à ce zoom. `None` : le trait seul.
    pub fn form(&self, zoom: f64) -> Option<Form> {
        let forms = Form::ALL.into_iter().zip(self.from_zoom).rev();
        forms
            .filter(|(_, from)| zoom >= *from)
            .map(|(form, _)| form)
            .next()
    }

    /// Le milieu du bord du cadre qui touche le trait, dans le plan.
    fn anchor(&self, form: Form, zoom: f64) -> Point {
        // Sous 100 %, les cadres ne rétrécissent plus : leurs écarts non plus.
        let aside = self.aside[form as usize] / zoom.clamp(ARROW_FROM, 1.0);
        Point::new(self.from.x + self.shift + aside, self.down(self.length))
    }

    /// À cette distance du centre, de son côté.
    fn down(&self, length: f64) -> f64 {
        self.from.y + if self.up { -length } else { length }
    }

    /// Le cadre de cette forme, dans le plan.
    pub fn area(&self, form: Form, zoom: f64) -> Rect {
        let (anchor, size) = (self.anchor(form, zoom), self.size(form, true));
        let (width, height) = (size.x / zoom, size.y / zoom);
        let far = anchor.y + if self.up { -height } else { height };
        Rect::from_points(
            Point::new(anchor.x - width / 2.0, anchor.y),
            Point::new(anchor.x + width / 2.0, far),
        )
    }

    /// Par où passe le trait jusqu'au cadre de cette forme.
    pub fn trace(&self, form: Form, zoom: f64) -> Vec<Point> {
        let (end, start) = (self.anchor(form, zoom), self.from.x + self.start);
        let edge = self.down(self.near);
        if (end.x - start).abs() < 0.5 {
            return vec![Point::new(end.x, edge), end];
        }
        let turn = self.down(self.turn);
        vec![
            Point::new(start, edge),
            Point::new(start, turn),
            Point::new(end.x, turn),
            end,
        ]
    }

    /// La plus grande place qu'il prend dans le plan à partir de ce zoom, trait compris.
    pub fn reach(&self, zoom: f64) -> Rect {
        let mut all: Option<Rect> = None;
        let mut add = |form: Form, zoom: f64| {
            let trace = self.trace(form, zoom);
            let points = trace.iter().map(|point| Rect::from_points(*point, *point));
            for one in points.chain([self.area(form, zoom)]) {
                all = Some(all.map_or(one, |all| all.union(&one)));
            }
        };
        for (form, from) in Form::ALL.into_iter().zip(self.from_zoom) {
            if from.is_finite() {
                add(form, from.max(zoom));
            }
        }
        add(Form::Arrow, zoom.max(ARROW_FROM));
        all.unwrap_or(Rect::from_points(self.from, self.from))
    }

    /// Le trait, coins arrondis.
    fn path(points: &[Point]) -> Path {
        let mut path = Path::new(points.first().copied().unwrap_or_default());
        let gap = |a: Point, b: Point| (b.x - a.x).hypot(b.y - a.y);
        let towards = |a: Point, b: Point, by: f64| {
            let share = by / gap(a, b).max(f64::EPSILON);
            Point::new(a.x + (b.x - a.x) * share, a.y + (b.y - a.y) * share)
        };
        for around in points.windows(3) {
            let &[before, corner, after] = around else {
                continue;
            };
            let radius = TURN.min(gap(before, corner) / 2.0).min(gap(corner, after) / 2.0);
            path.corner(
                towards(corner, before, radius),
                corner,
                towards(corner, after, radius),
            );
        }
        if let Some(end) = points.last().filter(|_| points.len() > 1) {
            path.line_to(*end);
        }
        path
    }

    /// La place de son étiquette de VLAN dans le plan, s'il en a une à ce zoom.
    pub fn tag_area(&self, zoom: f64) -> Option<Rect> {
        self.tag.as_ref()?;
        let form = self.form(zoom).unwrap_or(Form::Arrow);
        Some(self.tag(&self.trace(form, zoom), zoom)?.area(zoom))
    }

    fn tag(&self, trace: &[Point], zoom: f64) -> Option<Label> {
        let tag = self.tag.as_ref().filter(|_| zoom >= FULL_FROM)?;
        let end = trace.last()?;
        let line = if zoom < tag.whole_from {
            &tag.short
        } else {
            &tag.whole
        };
        // Au milieu de ce qui se voit du trait : du bord de l'équipement, ou du coude, au cadre.
        let middle = Point::new(end.x, self.down(f64::midpoint(self.turn, self.length)));
        Some(Label::framed(
            middle,
            line.clone(),
            tag.frame,
            Row::ALONE,
            FULL_FROM,
        ))
    }
}

impl View {
    /// Un renvoi à l'écran. `arrow` : avec sa flèche ; une image n'en a pas.
    pub fn exit(&self, exit: &Exit, arrow: bool) -> PlacedExit {
        let zoom = self.zoom;
        let form = exit.form(zoom).filter(|form| arrow || *form != Form::Arrow);
        let trace = exit.trace(form.unwrap_or(Form::Arrow), zoom);
        let frame = form.map(|form| {
            let (anchor, size) = (self.to_screen(exit.anchor(form, zoom)), exit.size(form, arrow));
            let top = anchor.y - if exit.up { size.y } else { 0.0 };
            let corner = Point::new(anchor.x - size.x / 2.0, top);
            Rect::from_points(corner, Point::new(corner.x + size.x, corner.y + size.y))
        });
        PlacedExit {
            path: Exit::path(&trace),
            form: form.unwrap_or(Form::Arrow),
            tag: exit.tag(&trace, zoom),
            arrow: frame.filter(|_| arrow).map(|frame| {
                let middle = frame.center().y;
                let right = frame.max.x - PAD.0;
                Rect::from_points(
                    Point::new(right - ARROW, middle - ARROW / 2.0),
                    Point::new(right, middle + ARROW / 2.0),
                )
            }),
            frame,
        }
    }
}

impl PlacedExit {
    /// Ses textes, de gauche à droite puis de haut en bas. Le nom est le premier, ou celui qui suit « vers ».
    pub fn lines<'a>(&self, exit: &'a Exit) -> Vec<(&'a Line, Written)> {
        let Some(frame) = self.frame else {
            return Vec::new();
        };
        let (left, top) = (frame.min.x + PAD.0, frame.min.y + PAD.1);
        let written = |x: f64, y: f64, size: f64| Written {
            size,
            at: Point::new(x, y),
            align: Align::Start,
        };
        let first = top + BASELINES.0;
        match self.form {
            Form::Arrow => Vec::new(),
            Form::Short => vec![(&exit.name, written(left, first, SIZES.0))],
            Form::Full => vec![
                (&exit.name, written(left + exit.before_name(), first, SIZES.0)),
                (&exit.verb, written(left, first, SIZES.0)),
                (&exit.page, written(left, top + LINES.0 + BASELINES.1, SIZES.1)),
            ],
        }
    }

    /// Tout ce qu'il prend à l'écran.
    pub fn bounds(&self, view: &View) -> Rect {
        let path = view.rect_to_screen(&self.path.bounds()).expand(crate::MIN_STROKE);
        let tag = self.tag.as_ref().and_then(|tag| view.label(tag));
        let tag = tag.map(|tag| tag.place);
        self.frame
            .into_iter()
            .chain(tag)
            .fold(path, |all, one| all.union(&one))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Token;

    fn exit(up: bool, aside: f64) -> Exit {
        let line = |text, face, size| Line::new(text, face, size, Token::Text);
        Exit {
            from: Point::new(100.0, 50.0),
            up,
            near: 24.0,
            length: 66.0,
            start: 0.0,
            turn: 40.0,
            shift: 0.0,
            aside: [aside / 3.0, aside / 2.0, aside],
            from_zoom: [ARROW_FROM, SHORT_FROM, FULL_FROM],
            stroke: Stroke {
                token: Token::Copper,
                width: 2.0,
                dash: None,
            },
            verb: line("vers", Face::Regular, SIZES.0),
            name: line("SW-Core", Face::Strong, SIZES.0),
            page: line("Vue d'ensemble", Face::Regular, SIZES.1),
            tag: None,
        }
    }

    fn view(zoom: f64) -> View {
        View {
            zoom,
            origin: Point::default(),
        }
    }

    #[test]
    fn de_loin_il_en_dit_moins_et_son_cadre_garde_sa_taille() {
        let exit = exit(false, 0.0);
        let size = |zoom| {
            let frame = view(zoom).exit(&exit, true).frame?;
            Some((frame.width().round(), frame.height().round()))
        };
        assert_eq!(size(0.55), size(1.0));
        assert_eq!(size(4.0), size(1.0));
        assert_eq!(size(0.54), size(0.34));
        assert_ne!(size(0.54), size(0.55));
        assert_eq!(size(0.33), Some((30.0, 23.0)));
        assert_eq!(size(0.14), None);
        let said = |zoom| {
            let placed = view(zoom).exit(&exit, true);
            placed
                .lines(&exit)
                .iter()
                .map(|(line, _)| line.text().to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(said(1.0), ["SW-Core", "vers", "Vue d'ensemble"]);
        assert_eq!(said(0.5), ["SW-Core"]);
        assert!(said(0.3).is_empty());
    }

    /// Le trait touche le cadre à tous les zooms, et tous deux restent dans la place annoncée.
    #[test]
    fn le_trait_finit_au_cadre() {
        for (up, aside) in [(true, 0.0), (false, 90.0), (true, -70.0)] {
            let exit = exit(up, aside);
            for zoom in [0.15, 0.3, 0.34, 0.5, 0.55, 0.8, 1.0, 2.0, 4.0] {
                let view = view(zoom);
                let placed = view.exit(&exit, true);
                let frame = placed.frame.unwrap();
                let end = view.to_screen(placed.path.points().last().unwrap());
                let edge = if up { frame.max.y } else { frame.min.y };
                assert!((end.y - edge).abs() < 1e-6 && (end.x - frame.center().x).abs() < 1e-6);
                let reach = view.rect_to_screen(&exit.reach(ARROW_FROM)).expand(1.01);
                let all = placed.bounds(&view);
                assert!(
                    reach.contains(all.min) && reach.contains(all.max),
                    "{zoom} {up} {aside}"
                );
                for (line, written) in placed.lines(&exit) {
                    let end = Point::new(written.at.x + line.width() * written.size, written.at.y);
                    assert!(frame.contains(written.at) && frame.contains(end));
                }
            }
        }
    }

    #[test]
    fn une_image_n_a_pas_la_fleche() {
        let exit = exit(false, 0.0);
        let [with, without] = [true, false].map(|arrow| view(1.0).exit(&exit, arrow));
        assert!(with.arrow.is_some() && without.arrow.is_none());
        assert!(without.frame.unwrap().width() < with.frame.unwrap().width());
        assert_eq!(view(0.2).exit(&exit, false).frame, None);
    }
}
