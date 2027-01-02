//! Une feuille à imprimer : le plan, et dessous une bande qui porte la légende et le cartouche.
//!
//! C'est un SVG, comme une image : l'aperçu le dessine, et le PDF s'écrit d'après lui. Les mesures sont des pixels logiques, 96 par pouce.
//! Une feuille est blanche et en couleurs claires, quel que soit le thème : elle s'imprime.

use crate::svg::{self, Color, Escaped, Look, Number};
use crate::{Ink, Picture, RenderError, mark, picture, relation};
use kyf_scene::font::{Face, letter, width};
use kyf_scene::label::{Frame, Label, Line, NAME_SIZE, Row, TEXT_SIZE};
use kyf_scene::path::Path;
use kyf_scene::sign::Sign;
use kyf_scene::theme::Theme;
use kyf_scene::{Item, Point, Scene, Stroke, Token, View};
use resvg::usvg::Tree;
use std::fmt::Write as _;
use std::ops::Range;

/// Points d'imprimeur dans un pixel logique.
pub const POINT: f64 = 0.75;
/// Pixels logiques dans un millimètre.
const MILLIMETER: f64 = 96.0 / 25.4;
/// Le bord que les imprimantes ne savent pas toutes couvrir.
const MARGIN: f64 = 10.0 * MILLIMETER;
/// Hauteur de la bande du bas.
const BAND: f64 = 27.5 * MILLIMETER;
/// Largeur du cartouche, en paysage puis en portrait.
const BLOCK: [f64; 2] = [116.0 * MILLIMETER, 94.0 * MILLIMETER];
/// Ses deux dernières colonnes, et la marge de ses cases.
const CELLS: [(f64, f64, f64); 2] = [(110.0, 120.0, 10.0), (84.0, 104.0, 8.0)];
/// Ce que garde une case qui cède sa place à une date, marges comprises : de quoi lire son nom.
const LEFT: f64 = 52.0;
/// La plus petite taille d'une date trop longue même ainsi : 6 points.
const SMALL: f64 = 6.0 / POINT;
/// Entre le plan et la bande.
const ABOVE: f64 = 8.0;
/// Le plan n'est jamais plus grand que cela.
const MOST: f64 = 1.5;
/// Traits de la bande, puis entre les cases du cartouche.
const EDGE: f64 = 1.5;
const RULE: f64 = 1.0;
/// Tailles des textes : 8, 10, 12 et 9 points.
const TAG: f64 = 8.0 / POINT;
const VALUE: f64 = 10.0 / POINT;
const TITLE: f64 = 12.0 / POINT;
const ENTRY: f64 = 9.0 / POINT;
/// Lignes d'une colonne de la légende, hauteur d'une ligne, et ce qui est au-dessus de la première.
const COLUMN: usize = 5;
const ROW: f64 = 19.0;
const TOP: f64 = 4.0;
/// Entre un signe et son texte, puis entre deux colonnes.
const BESIDE: f64 = 8.0;
const BETWEEN: f64 = 26.0;
/// Longueur d'un trait de la légende, largeur d'une étiquette au moins, et d'un texte au plus.
const SAMPLE: f64 = 36.0;
const LEAST: f64 = 32.0;
const LONGEST: f64 = 230.0;
/// Côté du signe d'un statut.
const SIDE: f64 = 15.0;

/// Le papier.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Paper {
    /// 210 sur 297 mm.
    #[default]
    A4,
    /// 297 sur 420 mm.
    A3,
}

/// Une feuille vide : son papier et son sens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Blank {
    /// Son papier.
    pub paper: Paper,
    /// Vrai en paysage.
    pub is_wide: bool,
}

impl Blank {
    /// En paysage si le plan est au moins aussi large que haut, ou s'il n'y a pas de plan.
    pub fn of(paper: Paper, plan: Option<&Picture<'_>>) -> Self {
        let is_wide = plan.is_none_or(|plan| {
            let (width, height) = plan.size();
            width >= height
        });
        Self { paper, is_wide }
    }

    /// Largeur et hauteur.
    fn size(self) -> (f64, f64) {
        let (short, long) = match self.paper {
            Paper::A4 => (210.0 * MILLIMETER, 297.0 * MILLIMETER),
            Paper::A3 => (297.0 * MILLIMETER, 420.0 * MILLIMETER),
        };
        if self.is_wide {
            (long, short)
        } else {
            (short, long)
        }
    }

    fn block(self) -> f64 {
        BLOCK[usize::from(!self.is_wide)]
    }

    /// Vrai si cette légende tient dans la bande, à côté du cartouche s'il y en a un.
    pub fn holds(self, legend: &[Vec<Entry>], has_block: bool) -> bool {
        self.beside(legend, has_block).is_some()
    }

    /// Cette légende à côté du cartouche : chaque sorte dans ses colonnes, ou à la suite si la place manque. `None` : trop large.
    fn beside(self, legend: &[Vec<Entry>], has_block: bool) -> Option<Vec<Column<'_>>> {
        let block = if has_block {
            self.block() + BETWEEN / 2.0
        } else {
            0.0
        };
        let room = self.size().0 - 2.0 * MARGIN - block;
        let apart = legend.iter().flat_map(|sort| sort.chunks(COLUMN));
        let apart: Vec<Column<'_>> = apart.map(|own| Column::new(own.iter().collect())).collect();
        if across(&apart) <= room {
            return Some(apart);
        }
        let all: Vec<&Entry> = legend.iter().flatten().collect();
        let close: Vec<Column<'_>> = all.chunks(COLUMN).map(|own| Column::new(own.to_vec())).collect();
        (across(&close) <= room).then_some(close)
    }
}

/// Ce que dit le cartouche. Une valeur vide laisse sa case vide, sauf l'auteur : sans lui, la date prend sa place.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Block {
    /// Le nom du schéma.
    pub title: String,
    /// « 1 / 4 ».
    pub rank: String,
    /// La page du schéma.
    pub page: String,
    /// Le jour.
    pub date: String,
    /// Qui l'a fait.
    pub author: String,
}

/// Le signe d'une ligne de la légende.
#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    /// Un bout de câble.
    Cable(Stroke),
    /// Le même, pâli comme sur le plan.
    Pale(Stroke),
    /// Une étiquette, et sa couleur si le plan la montre.
    Label(String, Option<Token>),
    /// Une lettre des étiquettes, seule.
    Letter(String),
    /// Le signe d'un statut.
    Status(Sign),
    /// Une relation, et vrai si elle va dans les deux sens.
    Relation(bool),
}

/// Une ligne de la légende.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// Son signe.
    pub mark: Mark,
    /// Ce qu'il veut dire.
    pub text: String,
}

/// Une colonne de la légende : ses lignes, la largeur de leurs signes et celle de leurs textes.
struct Column<'a> {
    entries: Vec<&'a Entry>,
    signs: f64,
    texts: f64,
}

impl<'a> Column<'a> {
    fn new(entries: Vec<&'a Entry>) -> Self {
        let sign = |entry: &&Entry| match &entry.mark {
            Mark::Cable(_) | Mark::Pale(_) | Mark::Relation(_) => SAMPLE,
            Mark::Letter(text) => width(Face::Strong, text) * ENTRY,
            Mark::Status(_) => SIDE,
            Mark::Label(text, _) => label(text, None, 0.0).area(1.0).width().max(LEAST),
        };
        let text = |entry: &&Entry| (width(Face::Regular, &entry.text) * ENTRY).min(LONGEST);
        Self {
            signs: entries.iter().map(sign).fold(0.0, f64::max),
            texts: entries.iter().map(text).fold(0.0, f64::max),
            entries,
        }
    }
}

/// Range chaque sorte dans ses colonnes, de `most` lignes au plus.
fn columns(legend: &[Vec<Entry>], most: usize) -> Vec<Column<'_>> {
    let all = legend.iter().flat_map(|sort| sort.chunks(most.max(1)));
    all.map(|own| Column::new(own.iter().collect())).collect()
}

/// La largeur de toutes ces colonnes.
fn across(columns: &[Column<'_>]) -> f64 {
    let own = columns.iter().map(|own| own.signs + BESIDE + own.texts);
    own.sum::<f64>() + BETWEEN * columns.len().saturating_sub(1) as f64
}

/// L'étiquette d'un VLAN, comme le plan la dessine. `least` : sa largeur au moins.
fn label(text: &str, tint: Option<Token>, least: f64) -> Label {
    let frame = Frame {
        token: tint.unwrap_or(Token::Second),
        tinted: tint.is_some(),
        alert: false,
    };
    let line = Line::new(text, Face::Strong, TEXT_SIZE, Token::Text);
    let mut own = Label::framed(Point::default(), line, frame, Row::ALONE, 0.0);
    own.cover = Point::new(least / 2.0, 0.0);
    own
}

/// Une feuille prête à se dessiner.
#[derive(Clone, Debug)]
pub struct Sheet {
    svg: String,
    size: (f64, f64),
    /// Combien d'un pixel du plan à 100 % en vaut un de la feuille.
    scale: Option<f64>,
    /// Où sont les lignes du plan, dessins du catalogue à part. Un objet n'est jamais à cheval sur deux lignes.
    plan: Range<usize>,
}

impl Sheet {
    /// Le plan, sa légende et son cartouche. Sans plan, sa place reste blanche. `legend` : `None` si l'on n'en veut pas ; trop large pour
    /// la bande, elle n'y est pas : voir [`Blank::holds`].
    pub fn plan(
        blank: Blank,
        plan: Option<&Picture<'_>>,
        block: Option<&Block>,
        legend: Option<&[Vec<Entry>]>,
    ) -> Self {
        let mut own = Self::blank(blank);
        let (wide, tall) = own.size;
        let has_band = block.is_some() || legend.is_some();
        let band = if has_band { BAND + ABOVE } else { 0.0 };
        let (width, height) = (wide - 2.0 * MARGIN, tall - 2.0 * MARGIN - band);
        if let Some(plan) = plan {
            // L'image a sa propre marge : la feuille en a déjà une.
            let around = picture::MARGIN;
            let side = |side: u32| (f64::from(side) - 2.0 * around).max(1.0);
            let (across, down) = (side(plan.size().0), side(plan.size().1));
            let scale = (width / across).min(height / down).min(MOST);
            let corner =
                |from: f64, room: f64, side: f64| from + (room - side * scale) / 2.0 - around * scale;
            let _ = write!(
                own.svg,
                "<g transform=\"translate({} {}) scale({scale})\">",
                corner(MARGIN, width, across),
                corner(MARGIN, height, down),
            );
            let body = plan.body();
            let from = own.svg.len() + body.find(svg::DRAWN).map_or(0, |at| at + svg::DRAWN.len());
            own.svg.push_str(&body);
            own.plan = from..own.svg.len();
            own.svg.push_str("</g>\n");
            own.scale = Some(scale);
        }
        if has_band {
            own.band(blank, block);
            let legend = legend.and_then(|legend| blank.beside(legend, block.is_some()));
            own.columns(&legend.unwrap_or_default(), tall - MARGIN - BAND + EDGE + TOP);
        }
        own.close()
    }

    /// Les légendes trop longues pour une bande, sur leurs propres feuilles : autant qu'il en faut, en paysage. Chacune est une liste de
    /// sortes, à donner à [`Self::legend`].
    pub fn legends(paper: Paper, legend: &[Vec<Entry>], has_block: bool) -> Vec<Vec<Vec<Entry>>> {
        let blank = Blank { paper, is_wide: true };
        let (width, rows) = (blank.size().0 - 2.0 * MARGIN, blank.rows(has_block));
        let mut all: Vec<Vec<Vec<Entry>>> = Vec::new();
        let mut taken = f64::INFINITY;
        for column in columns(legend, rows) {
            let own = column.signs + BESIDE + column.texts;
            taken += BETWEEN + own;
            if taken > width {
                all.push(Vec::new());
                taken = own;
            }
            if let Some(last) = all.last_mut() {
                last.push(column.entries.into_iter().cloned().collect());
            }
        }
        all
    }

    /// L'une des feuilles de [`Self::legends`].
    pub fn legend(paper: Paper, legend: &[Vec<Entry>], block: Option<&Block>) -> Self {
        let blank = Blank { paper, is_wide: true };
        let mut own = Self::blank(blank);
        if block.is_some() {
            own.band(blank, block);
        }
        own.columns(&columns(legend, blank.rows(block.is_some())), MARGIN);
        own.close()
    }

    fn blank(blank: Blank) -> Self {
        let size = blank.size();
        let (width, height) = size;
        let svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{width}\" \
             height=\"{height}\" viewBox=\"0 0 {width} {height}\">\n"
        );
        Self {
            svg,
            size,
            scale: None,
            plan: 0..0,
        }
    }

    fn close(mut self) -> Self {
        self.svg.push_str("</svg>\n");
        self
    }

    /// Les traits de la bande, et le cartouche.
    fn band(&mut self, blank: Blank, block: Option<&Block>) {
        let (wide, tall) = self.size;
        let (left, right) = (MARGIN, wide - MARGIN);
        let (top, bottom) = (tall - MARGIN - BAND, tall - MARGIN);
        for y in [top, bottom] {
            let y = if y == top { y + EDGE / 2.0 } else { y - EDGE / 2.0 };
            self.rule((left, y), (right, y), EDGE, Token::Text);
        }
        let Some(block) = block else { return };
        let start = right - blank.block();
        for x in [start + EDGE / 2.0, right - EDGE / 2.0] {
            self.rule((x, top), (x, bottom), EDGE, Token::Text);
        }
        let (from, to) = (start + EDGE, right - EDGE);
        let (date, last, pad) = CELLS[usize::from(!blank.is_wide)];
        let has_author = !block.author.trim().is_empty();
        // Une date ne se coupe pas. L'auteur cède sa place le premier, puis la page.
        let day = width(Face::Regular, block.date.trim());
        let missing = day * VALUE + 2.0 * pad + 1.0 - if has_author { date } else { date + last };
        let rank = width(Face::Strong, block.rank.trim()) * VALUE + 2.0 * pad + 1.0;
        let given = missing.clamp(0.0, (last - rank.max(LEFT)).max(0.0));
        let given = if has_author { given } else { 0.0 };
        let (date, last) = (date + given, last - given);
        let date = date + (missing - given).clamp(0.0, (to - from - last - date - LEFT).max(0.0));
        let room = if has_author { date } else { date + last } - 2.0 * pad;
        // Un demi-pixel de moins : un arrondi ne doit pas la couper.
        let day_size = ((room - 0.5) / day).clamp(SMALL, VALUE);
        let (date, last) = (to - last - date, to - last);
        let titles = wrapped(&block.title, Face::Strong, TITLE, last - from - 2.0 * pad);
        // Un titre sur deux lignes prend un peu de la seconde rangée.
        let middle = top + EDGE + if titles.len() > 1 { 59.0 } else { 54.0 };
        self.rule((from, middle), (to, middle), RULE, Token::Second);
        self.rule((last, top + EDGE), (last, middle), RULE, Token::Second);
        for x in [date].into_iter().chain(has_author.then_some(last)) {
            self.rule((x, middle), (x, bottom - EDGE), RULE, Token::Second);
        }
        let first = top + EDGE;
        let cells = [
            ("Feuille", &block.rank, Face::Strong, (last, to), first),
            ("Page", &block.page, Face::Regular, (from, date), middle),
            (
                "Date",
                &block.date,
                Face::Regular,
                (date, if has_author { last } else { to }),
                middle,
            ),
        ];
        let author = ("Auteur", &block.author, Face::Regular, (last, to), middle);
        self.text(
            "Schéma",
            (from + pad, first + 14.0),
            Face::Regular,
            TAG,
            Token::Second,
        );
        for (rank, title) in titles.iter().enumerate() {
            let y = first + if titles.len() > 1 { 32.0 } else { 34.0 } + 18.0 * rank as f64;
            self.text(title, (from + pad, y), Face::Strong, TITLE, Token::Text);
        }
        for (name, value, face, (from, to), top) in cells.into_iter().chain(has_author.then_some(author)) {
            self.text(name, (from + pad, top + 14.0), Face::Regular, TAG, Token::Second);
            let size = if name == "Date" { day_size } else { VALUE };
            let value = shortened(value, face, size, to - from - 2.0 * pad);
            self.text(&value, (from + pad, top + 31.0), face, size, Token::Text);
        }
    }

    /// Les colonnes de la légende, à partir de cette hauteur. Ses signes sont ceux du plan, dessinés comme lui.
    fn columns(&mut self, columns: &[Column<'_>], top: f64) {
        let mut left = MARGIN;
        let (mut signs, mut pale) = (Scene::default(), Vec::new());
        for column in columns {
            for (rank, entry) in column.entries.iter().enumerate() {
                let middle = top + (rank as f64 + 0.5) * ROW;
                let base = middle + 0.35 * ENTRY;
                signs.items.extend(match &entry.mark {
                    Mark::Cable(stroke) | Mark::Pale(stroke) => {
                        let ends = [Point::new(left, middle), Point::new(left + SAMPLE, middle)];
                        Path::line(&ends).map(|path| Item::path("".into(), path, *stroke))
                    }
                    Mark::Letter(text) => {
                        self.text(text, (left, base), Face::Strong, ENTRY, Token::Text);
                        None
                    }
                    Mark::Status(sign) => {
                        // Au milieu des traits ou des étiquettes de sa colonne, s'il y en a.
                        let drawn = sign.alone(Point::new(left + column.signs / 2.0, middle), SIDE);
                        // Écrire dans une chaîne n'échoue jamais.
                        let _ = mark::write(&mut self.svg, &drawn, (Theme::Light, false));
                        None
                    }
                    Mark::Relation(is_mutual) => {
                        let ends = [Point::new(left, middle), Point::new(left + SAMPLE, middle)];
                        // Écrire dans une chaîne n'échoue jamais.
                        let _ = relation::sample(&mut self.svg, ends, *is_mutual, Theme::Light);
                        None
                    }
                    Mark::Label(text, tint) => {
                        let mut own = label(text, *tint, column.signs);
                        own.anchor = Point::new(left + column.signs / 2.0, middle);
                        Some(Item::label("".into(), own))
                    }
                });
                pale.resize(signs.items.len(), matches!(entry.mark, Mark::Pale(_)));
                let text = shortened(&entry.text, Face::Regular, ENTRY, LONGEST);
                let at = (left + column.signs + BESIDE, base);
                self.text(&text, at, Face::Regular, ENTRY, Token::Text);
            }
            left += column.signs + BESIDE + column.texts + BETWEEN;
        }
        if !signs.items.is_empty() {
            let size = (self.size.0.ceil() as u32, self.size.1.ceil() as u32);
            let look = Look {
                has_ground: false,
                ..Look::of(Theme::Light, false)
            };
            let svg = svg::write(&signs, &View::default(), size, look, &pale);
            let _ = writeln!(self.svg, "<g>{}</g>", svg::inside(&svg));
        }
    }

    fn rule(&mut self, from: (f64, f64), to: (f64, f64), width: f64, token: Token) {
        let _ = writeln!(
            self.svg,
            "<path fill=\"none\" stroke=\"{}\" stroke-width=\"{width}\" d=\"M{} {}L{} {}\"/>",
            Color(Theme::Light.color(token)),
            Number(from.0),
            Number(from.1),
            Number(to.0),
            Number(to.1)
        );
    }

    fn text(&mut self, text: &str, at: (f64, f64), face: Face, size: f64, token: Token) {
        if text.trim().is_empty() {
            return;
        }
        let _ = writeln!(
            self.svg,
            "<text x=\"{}\" y=\"{}\" font-family=\"'{}'\" font-weight=\"{}\" font-size=\"{}\" fill=\"{}\">{}</text>",
            Number(at.0),
            Number(at.1),
            face.family(),
            face.weight(),
            Number(size),
            Color(Theme::Light.color(token)),
            Escaped(text)
        );
    }

    /// Largeur et hauteur, en pixels logiques.
    pub fn size(&self) -> (f64, f64) {
        self.size
    }

    /// La taille d'un nom d'équipement une fois imprimé, en points. `None` : la feuille n'a pas de plan.
    pub fn name_size(&self) -> Option<f64> {
        self.scale.map(|scale| NAME_SIZE * scale * POINT)
    }

    /// Le dessin lu, textes et traits. Lire ne s'arrête pas en chemin : un grand plan se lit en plusieurs morceaux, à poser l'un sur
    /// l'autre, et `stops` est demandé entre deux.
    pub(crate) fn trees(&self, stops: &dyn Fn() -> bool) -> Result<Vec<Tree>, RenderError> {
        self.cut(svg::LINES, stops)
    }

    /// Pareil, en morceaux de tant de lignes.
    fn cut(&self, most: usize, stops: &dyn Fn() -> bool) -> Result<Vec<Tree>, RenderError> {
        svg::read(&self.svg, self.plan.clone(), "</g></svg>", most, stops)
    }

    /// Prête à donner des pixels, sur du blanc : l'aperçu est la feuille elle-même. `stops` : vrai arrête tout.
    ///
    /// # Errors
    /// [`RenderError::Stopped`] ; le reste serait un défaut du programme.
    pub fn ink(&self, stops: &dyn Fn() -> bool) -> Result<Ink, RenderError> {
        let side = |side: f64| side.round().max(1.0) as u32;
        Ok(Ink::on_paper(
            self.trees(stops)?,
            (side(self.size.0), side(self.size.1)),
        ))
    }
}

impl Blank {
    /// Combien de lignes de légende tiennent de haut en bas.
    fn rows(self, has_block: bool) -> usize {
        let band = if has_block { BAND + ABOVE } else { 0.0 };
        ((self.size().1 - 2.0 * MARGIN - band) / ROW).floor().max(1.0) as usize
    }
}

/// Ce texte, coupé par « … » s'il dépasse cette largeur.
fn shortened(text: &str, face: Face, size: f64, room: f64) -> String {
    let text = text.trim();
    if width(face, text) * size <= room {
        return text.to_owned();
    }
    let most = room / size - letter(face, '…');
    format!("{}…", text[..reached(text, face, most)].trim_end())
}

/// Où s'arrête ce qui tient dans cette largeur, pour une taille de 1.
fn reached(text: &str, face: Face, most: f64) -> usize {
    let mut taken = 0.0;
    let end = text.char_indices().find_map(|(at, one)| {
        taken += letter(face, one);
        (taken > most).then_some(at)
    });
    end.unwrap_or(text.len())
}

/// Ce texte sur deux lignes au plus, coupé entre deux mots s'il le peut, puis par « … ».
fn wrapped(text: &str, face: Face, size: f64, room: f64) -> Vec<String> {
    let text = text.trim();
    if width(face, text) * size <= room {
        return vec![text.to_owned()];
    }
    let end = reached(text, face, room / size);
    let (head, rest) = text.split_at(end);
    let is_between = head.ends_with(char::is_whitespace) || rest.starts_with(char::is_whitespace);
    let cut = head.trim_end().rfind(char::is_whitespace).filter(|_| !is_between);
    let (first, second) = text.split_at(cut.unwrap_or(end));
    vec![first.trim_end().to_owned(), shortened(second, face, size, room)]
}

#[cfg(test)]
mod tests;
