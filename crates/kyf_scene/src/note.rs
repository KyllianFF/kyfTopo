//! Un texte ou une note : son cadre, son signe et ses lignes.
//!
//! Le cadre tient au plan. Son texte suit le zoom sans descendre sous [`MIN_TEXT`] : de loin, moins de mots tiennent sur une ligne et
//! moins de lignes dans le cadre ; la dernière finit alors par « … ». Rien ne sort jamais du cadre. L'écran, les images, le clic et le
//! champ où l'on écrit lisent la même règle, [`View::note`].

use crate::font::{self, Face};
use crate::label::{Align, Line, MIN_TEXT, Written};
use crate::sign::Drawn;
use crate::{NAMES_FROM, Point, Rect, Token, View};
use std::ops::Range;
use std::sync::Arc;

/// Taille du texte à 100 %.
pub const SIZE: f64 = 13.0;
/// De plus loin, le texte ne rapetisse plus.
pub const MIN_SCALE: f64 = MIN_TEXT / SIZE;
/// Ce qu'en garde la chasse fixe, qui paraît plus grande.
const MONO: f64 = 0.96;
/// D'une ligne d'écriture à la suivante, pour une taille de 1.
pub const ADVANCE: f64 = 1.38;
/// Épaisseur du trait, en pixels d'écran, à tous les zooms. Il est au-dedans.
pub const LINE: f64 = 1.0;
/// Rayon des coins, dans l'unité du plan.
pub const CORNER: f64 = 2.0;
/// Du bord au contenu, trait compris : en haut, à droite, en bas, à gauche.
const MARGINS: [f64; 4] = [8.0, 11.0, 9.0, 10.0];
/// À gauche et à droite d'un texte sans cadre.
const BARE: f64 = 6.0;
/// De loin, ce qui reste à côté du texte, en pixels d'écran.
const LEAST: f64 = 4.0;
/// Côté du signe, et ce qui le sépare du texte.
const SIGN: (f64, f64) = (15.0, 8.0);
/// Plus petit, il ne se reconnaît plus.
const SMALLEST: f64 = 6.0;
/// Du haut d'une ligne à sa ligne d'écriture, et toute la hauteur de ses lettres, pour une taille de 1.
const BASELINE: f64 = 1.03;
const LETTERS: f64 = 1.16;
/// Un fichier peut dire une note plus étroite : elle se montre à cette largeur, où un mot se lit encore.
const NARROWEST: f64 = 60.0;
/// Un écart de calcul ne change pas les mots d'une ligne.
const SLACK: f64 = 1e-6;

/// Ce que dit le dessin d'une note. Sa couleur n'est jamais seule à le dire.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NoteLook {
    /// Un texte, sans cadre.
    Text,
    /// Un cadre, sans signe : une note dont un fichier ne dit pas la sorte.
    Plain,
    /// Un « i » dans un cercle.
    Info,
    /// Un triangle.
    Warning,
    /// Deux points et leur chemin ; en chasse fixe, ses colonnes s'alignent.
    Routing,
}

impl NoteLook {
    /// Son fond.
    pub const fn ground(self) -> Option<Token> {
        match self {
            Self::Text => None,
            Self::Plain | Self::Info => Some(Token::Surface),
            Self::Warning => Some(Token::Notice),
            Self::Routing => Some(Token::Plan),
        }
    }

    /// Son trait.
    pub const fn line(self) -> Option<Token> {
        match self {
            Self::Text => None,
            Self::Plain | Self::Info => Some(Token::Border),
            Self::Warning => Some(Token::Warning),
            Self::Routing => Some(Token::Second),
        }
    }

    /// Sa police.
    pub const fn face(self) -> Face {
        match self {
            Self::Routing => Face::Mono,
            _ => Face::Regular,
        }
    }

    /// La taille de son texte à ce zoom.
    pub fn text_size(self, zoom: f64) -> f64 {
        let size = (SIZE * zoom).max(MIN_TEXT);
        match self {
            Self::Routing => (size * MONO).max(MIN_TEXT),
            _ => size,
        }
    }

    /// La couleur de son signe.
    const fn ink(self) -> Token {
        match self {
            Self::Warning => Token::Warning,
            _ => Token::Text,
        }
    }

    /// Ses traits, dans un carré de 24.
    fn strokes(self) -> Vec<Vec<Point>> {
        match self {
            Self::Text | Self::Plain => Vec::new(),
            Self::Info => vec![
                arc((12.0, 12.0), 10.0, 0.0, 360.0),
                line(&[(12.0, 11.5), (12.0, 17.0)]),
                line(&[(12.0, 7.0), (12.0, 9.0)]),
            ],
            Self::Warning => {
                let corners = [
                    arc((20.0, 19.0), 2.0, 90.0, -30.0),
                    arc((11.99, 5.0), 2.0, -30.0, -150.0),
                    arc((4.0, 19.0), 2.0, 210.0, 90.0),
                ];
                let mut around: Vec<Point> = corners.into_iter().flatten().collect();
                around.extend(line(&[(20.0, 21.0), (19.5, 21.0)]));
                vec![
                    around,
                    line(&[(12.0, 8.5), (12.0, 13.5)]),
                    line(&[(12.0, 16.0), (12.0, 18.0)]),
                ]
            }
            Self::Routing => {
                let mut way = line(&[(9.0, 19.0)]);
                way.extend(arc((17.5, 15.5), 3.5, 90.0, -90.0));
                way.extend(arc((6.5, 8.5), 3.5, 90.0, 270.0));
                way.extend(line(&[(15.0, 5.0)]));
                vec![
                    arc((6.0, 19.0), 3.0, 0.0, 360.0),
                    way,
                    arc((18.0, 5.0), 3.0, 0.0, 360.0),
                ]
            }
        }
    }

    /// Le signe seul, pour un menu. `None` : elle n'en a pas.
    pub fn sign(self, center: Point, side: f64) -> Option<Drawn> {
        let scale = side / 24.0;
        let at = |point: Point| {
            Point::new(
                center.x + (point.x - 12.0) * scale,
                center.y + (point.y - 12.0) * scale,
            )
        };
        let strokes = self.strokes().into_iter();
        let strokes: Vec<Vec<Point>> = strokes.map(|own| own.into_iter().map(at).collect()).collect();
        (!strokes.is_empty()).then(|| Drawn {
            disc: None,
            strokes,
            token: self.ink(),
            width: 2.0 * scale,
        })
    }
}

fn line(points: &[(f64, f64)]) -> Vec<Point> {
    points.iter().map(|(x, y)| Point::new(*x, *y)).collect()
}

/// Un arc en segments courts, d'un angle à l'autre, en degrés dans le sens des aiguilles d'une montre.
fn arc(center: (f64, f64), radius: f64, from: f64, to: f64) -> Vec<Point> {
    let steps = ((to - from).abs() / 15.0).ceil();
    let at = |step: f64| {
        let angle = (from + (to - from) * step / steps).to_radians();
        Point::new(center.0 + radius * angle.cos(), center.1 + radius * angle.sin())
    };
    (0..=steps as usize).map(|step| at(step as f64)).collect()
}

/// Une note dans le plan.
#[derive(Clone, Debug, PartialEq)]
pub struct NoteFrame {
    /// Sa place. Sa hauteur est celle de tout son texte à 100 %.
    pub rect: Rect,
    /// Son dessin.
    pub look: NoteLook,
    /// Son texte, ligne par ligne, prêt à s'écrire.
    pub text: Arc<str>,
}

/// Une note à l'écran.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedNote {
    /// Son cadre.
    pub place: Rect,
    /// Le rayon de ses coins.
    pub corner: f64,
    /// Son signe.
    pub sign: Option<Drawn>,
    /// Ses lignes, et où elles s'écrivent.
    pub lines: Vec<(Line, Written)>,
}

/// Où va le texte dans un cadre à l'écran.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inside {
    /// La taille du texte.
    pub size: f64,
    /// Le côté du signe.
    pub sign: f64,
    /// Le centre du signe, depuis le coin du cadre.
    pub center: Point,
    /// Du coin du cadre au texte.
    pub corner: Point,
    /// La largeur qu'il a.
    pub width: f64,
}

impl NoteFrame {
    /// Une note de cette largeur, aussi haute que son texte. Un texte vide garde la hauteur d'une ligne.
    pub fn new(corner: Point, width: f64, look: NoteLook, text: impl Into<Arc<str>>) -> Self {
        let text = text.into();
        let mut own = Self {
            rect: Rect::from_points(
                corner,
                Point::new(corner.x + width.max(NARROWEST), corner.y + SIZE),
            ),
            look,
            text,
        };
        let inside = own.inside(1.0);
        let count = rows(&own.text, look.face(), inside.width / inside.size).count();
        own.rect.max.y = corner.y + height(count, 1.0);
        own
    }

    /// Où va son texte à ce zoom, si la place ne manque pas en hauteur.
    pub fn inside(&self, zoom: f64) -> Inside {
        let size = self.look.text_size(zoom);
        let [top, right, _, left] = MARGINS;
        let (left, right) = match self.look {
            NoteLook::Text => (BARE, BARE),
            _ => (left, right),
        };
        let [left, right] = [left, right].map(|own| (own * zoom).max(LEAST));
        let sign = match self.look {
            NoteLook::Text | NoteLook::Plain => 0.0,
            _ => SIGN.0 * zoom.max(MIN_SCALE),
        };
        let after = if sign > 0.0 {
            sign + (SIGN.1 * zoom).max(LEAST)
        } else {
            0.0
        };
        let advance = advance(zoom);
        Inside {
            size,
            sign,
            center: Point::new(left + sign / 2.0, top * zoom + advance / 2.0),
            corner: Point::new(left + after, top * zoom),
            width: (self.rect.width() * zoom - left - after - right).max(0.0),
        }
    }
}

/// D'une ligne à la suivante, à ce zoom.
pub fn advance(zoom: f64) -> f64 {
    ADVANCE * (SIZE * zoom).max(MIN_TEXT)
}

/// La hauteur d'une note qui a tant de lignes, à l'écran.
pub fn height(lines: usize, zoom: f64) -> f64 {
    (MARGINS[0] + MARGINS[2]) * zoom + lines.max(1) as f64 * advance(zoom)
}

/// Les lignes d'un texte, chacune pas plus large que `most` pour une taille de 1 : par leur place dans le texte. Une ligne se coupe à un
/// espace, sinon après un tiret ou une barre, sinon n'importe où.
fn rows(text: &str, face: Face, most: f64) -> impl Iterator<Item = Range<usize>> {
    let most = most + SLACK;
    let mut next = Some(0);
    std::iter::from_fn(move || {
        let start = next?;
        let (mut width, mut space, mut mark) = (0.0, None, None);
        for (at, one) in text[start..].char_indices() {
            let (at, after) = (start + at, start + at + one.len_utf8());
            if one == '\n' {
                next = Some(after);
                return Some(start..at);
            }
            width += font::letter(face, one);
            if width > most && at > start && one != ' ' {
                let (end, then) = space.or(mark).unwrap_or((at, at));
                next = Some(then);
                return Some(start..end);
            }
            match one {
                // Les espaces d'une coupure ne s'écrivent pas.
                ' ' => {
                    let end = space.filter(|(_, then)| *then == at).map_or(at, |(end, _)| end);
                    space = Some((end, after));
                }
                '-' | '/' | ',' | ';' => mark = Some((after, after)),
                _ => {}
            }
        }
        next = None;
        Some(start..text.len())
    })
}

impl View {
    /// Une note à l'écran. Sous [`NAMES_FROM`], son cadre et son signe seuls.
    pub fn note(&self, note: &NoteFrame) -> PlacedNote {
        let zoom = self.zoom;
        let place = self.rect_to_screen(&note.rect);
        let inside = note.inside(zoom);
        let advance = advance(zoom);
        let free = place.height() - LETTERS * inside.size;
        let most = if zoom < NAMES_FROM || free < 0.0 || inside.width <= 0.0 {
            0
        } else {
            // Un cadre qui a toute la place de son texte ne le coupe jamais d'une ligne, même à un calcul près.
            (free / advance + 0.01) as usize + 1
        };
        let (face, room) = (note.look.face(), inside.width / inside.size);
        // Un tableau garde ses lignes de près : celle qui ne tient plus se coupe au bout, et les colonnes restent.
        let has_columns = note.look == NoteLook::Routing;
        let wide = if has_columns {
            let near = note.inside(1.0);
            room.max(near.width / near.size)
        } else {
            room
        };
        let mut ranges: Vec<Range<usize>> = rows(&note.text, face, wide).take(most + 1).collect();
        let is_cut = ranges.len() > most;
        ranges.truncate(most);
        let free = (place.height() - ranges.len() as f64 * advance) / (MARGINS[0] + MARGINS[2]);
        let top = place.min.y + free.min(zoom) * MARGINS[0];
        let left = place.min.x + inside.corner.x;
        let last = ranges.len().saturating_sub(1);
        let lines = ranges.into_iter().enumerate().filter_map(|(rank, range)| {
            let own = note.text.get(range)?;
            let is_long = has_columns && font::width(face, own) > room + SLACK;
            let line = if is_cut && rank == last || is_long {
                Line::unfinished(own, face, SIZE, Token::Text, room)
            } else {
                Line::exact(own, face, SIZE, Token::Text)
            };
            let base = top + rank as f64 * advance + (advance - ADVANCE * inside.size) / 2.0;
            let at = Point::new(left, base + BASELINE * inside.size);
            let (size, align) = (inside.size, Align::Start);
            (!line.text().is_empty()).then_some((line, Written { size, at, align }))
        });
        let lines = lines.collect();
        // Sans texte, le signe est au milieu de la hauteur, et n'est jamais plus grand que son cadre.
        let side = inside
            .sign
            .min(place.height() - 4.0 * LINE)
            .min(place.width() - 4.0 * LINE);
        let center = Point::new(
            place.min.x + inside.center.x.min(place.width() / 2.0),
            if most == 0 {
                place.center().y
            } else {
                top + advance / 2.0
            },
        );
        PlacedNote {
            corner: (CORNER * zoom).min(place.height() / 2.0),
            sign: (side >= SMALLEST).then(|| note.look.sign(center, side)).flatten(),
            lines,
            place,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MAX_ZOOM, MIN_ZOOM};

    const TEXT: &str = "Accès à la salle par badge. Le demander au poste de garde.";

    fn note(width: f64, look: NoteLook, text: &str) -> NoteFrame {
        NoteFrame::new(Point::new(40.0, 20.0), width, look, text)
    }

    fn view(zoom: f64) -> View {
        View {
            zoom,
            origin: Point::default(),
        }
    }

    fn lines(note: &NoteFrame, zoom: f64) -> Vec<String> {
        let placed = view(zoom).note(note);
        let lines = placed.lines.iter();
        lines.map(|(line, _)| line.text().to_owned()).collect()
    }

    #[test]
    fn une_note_a_les_mesures_de_la_planche() {
        let own = note(238.0, NoteLook::Info, TEXT);
        assert_eq!(
            lines(&own, 1.0),
            ["Accès à la salle par badge. Le", "demander au poste de garde."]
        );
        assert!((own.rect.height() - (17.0 + 2.0 * 17.94)).abs() < 1e-9);
        let placed = view(1.0).note(&own);
        let (_, first) = placed.lines[0];
        // Neuf de marge et un de trait, le signe de quinze, puis huit.
        assert_eq!((first.at.x, first.size), (40.0 + 10.0 + 15.0 + 8.0, 13.0));
        assert!(placed.sign.is_some());
        let bare = note(250.0, NoteLook::Text, "Site de Lumont");
        let placed = view(1.0).note(&bare);
        assert!(placed.sign.is_none() && NoteLook::Text.line().is_none());
        assert_eq!(placed.lines[0].1.at.x, 46.0);
    }

    /// À aucun zoom le texte ne sort de son cadre, ni ne descend sous douze pixels ; et une ligne perdue se dit par « … ».
    #[test]
    fn le_texte_reste_dans_son_cadre_et_se_lit_de_loin() {
        for look in [
            NoteLook::Text,
            NoteLook::Plain,
            NoteLook::Info,
            NoteLook::Warning,
            NoteLook::Routing,
        ] {
            for text in [TEXT, "Un\nDeux\n\nQuatre", "10.0.10.0/24  SW-Core", "é", ""] {
                let own = note(250.0, look, text);
                let mut before = 0;
                for step in 1..=400 {
                    let zoom = f64::from(step) / 100.0;
                    let placed = view(zoom).note(&own);
                    for (line, written) in &placed.lines {
                        assert!(written.size >= 12.0 && zoom >= NAMES_FROM);
                        let right = written.at.x + line.width() * written.size;
                        assert!(right <= placed.place.max.x - LINE, "{look:?} {zoom} {text}");
                        assert!(written.at.y - 0.92 * written.size >= placed.place.min.y - 0.5);
                        assert!(written.at.y + 0.24 * written.size <= placed.place.max.y + 0.5);
                    }
                    if let Some(sign) = placed.sign.and_then(|sign| sign.bounds()) {
                        assert!(placed.place.contains(sign.min) && placed.place.contains(sign.max));
                    }
                    let shown = lines(&own, zoom).join(" ");
                    let is_whole = !shown.contains('…');
                    let words = |text: &str| text.split_whitespace().collect::<String>();
                    assert!(!is_whole || shown.is_empty() || words(&shown) == words(text));
                    // Une ligne se voit dès 40 %, et tout se lit dès 93 %.
                    assert!(
                        text.is_empty() || zoom < 0.4 || !shown.is_empty(),
                        "{look:?} {zoom}"
                    );
                    assert!(zoom < 0.93 || is_whole, "{look:?} {zoom} {text}");
                    if zoom >= 0.93 && before > 0 {
                        assert_eq!(placed.lines.len(), before, "les mêmes lignes de près");
                    }
                    before = if zoom >= 0.93 { placed.lines.len() } else { 0 };
                }
            }
        }
    }

    #[test]
    fn sous_trente_quatre_pour_cent_il_n_y_a_que_le_cadre_et_son_signe() {
        let own = note(250.0, NoteLook::Warning, TEXT);
        let far = view(0.33).note(&own);
        assert!(far.lines.is_empty() && far.sign.is_some());
        let farther = view(MIN_ZOOM).note(&own);
        assert!(farther.lines.is_empty() && farther.sign.is_none());
    }

    #[test]
    fn les_colonnes_d_un_routage_s_alignent() {
        let own = note(
            250.0,
            NoteLook::Routing,
            "10.0.10.0/24  SW-Core\n0.0.0.0/0     10.0.99.2",
        );
        let placed = view(1.0).note(&own);
        let start = |rank: usize, word: &str| {
            let text = placed.lines[rank].0.text();
            font::width(Face::Mono, &text[..text.find(word).unwrap()])
        };
        assert!((start(0, "SW-Core") - start(1, "10.0.99.2")).abs() < 1e-9);
        assert_eq!(placed.lines[0].0.face(), Face::Mono);
    }

    /// De loin, les lettres ne rapetissent plus avec le cadre : chaque ligne se coupe au bout, aucune ne passe à la suivante.
    #[test]
    fn de_loin_un_routage_garde_ses_lignes_et_ses_colonnes() {
        let text = "Réseau           Via\n10.20.0.0/16     192.0.2.1\n10.30.0.0/16     192.0.2.9";
        let own = note(270.0, NoteLook::Routing, text);
        assert_eq!(lines(&own, 1.0).join("\n"), text);
        let far = lines(&own, 0.85);
        assert_eq!(far.len(), 3, "{far:?}");
        assert!(far[1].starts_with("10.20.0.0/16     19") && far[1].ends_with('…'));
        assert!(far[2].starts_with("10.30.0.0/16     19"));
    }

    #[test]
    fn une_ligne_se_coupe_a_un_espace_sinon_ou_elle_peut() {
        let cut = |text: &str, most: f64| -> Vec<String> {
            rows(text, Face::Mono, most * font::letter(Face::Mono, '0'))
                .map(|range| text[range].to_owned())
                .collect()
        };
        assert_eq!(cut("un deux  trois", 8.0), ["un deux", "trois"]);
        assert_eq!(cut("SRV-Fichiers", 6.0), ["SRV-", "Fichie", "rs"]);
        assert_eq!(cut("ééé", 1.0), ["é", "é", "é"]);
        assert_eq!(cut("  a\n\nb\n", 9.0), ["  a", "", "b", ""]);
        assert_eq!(cut("", 9.0), [""]);
        // Une largeur absurde finit toujours.
        assert_eq!(cut("abc", 0.0), ["a", "b", "c"]);
        assert_eq!(cut("abc", -5.0).len(), 3);
    }

    /// Une largeur de fichier absurde, et quatre mille signes ou retours à la ligne.
    #[test]
    fn une_note_absurde_ne_fait_rien_de_mal() {
        for text in ["é".repeat(4_000), "\n".repeat(4_000), "a ".repeat(2_000)] {
            for width in [0.0, 1.0, 200_000.0] {
                let own = note(width, NoteLook::Info, &text);
                assert!(own.rect.height().is_finite() && own.rect.height() < 200_000.0);
                for zoom in [MIN_ZOOM, 0.35, 1.0, MAX_ZOOM] {
                    view(zoom).note(&own);
                }
            }
        }
    }
}
