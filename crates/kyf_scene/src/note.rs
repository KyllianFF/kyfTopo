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
/// Dès ce zoom, tout le texte se lit, sur les mêmes lignes que de près : un peu moins que les « 85 % » de la barre, arrondis.
const READ: f64 = 0.84;
/// De loin, les lignes se serrent jusque-là avant d'en perdre une.
const TIGHT: f64 = 1.25;
/// Une carte de routage est aussi large que son texte, jusque-là : un tableau de cent colonnes y tient.
const WIDEST: f64 = 1200.0;
/// Une adresse a moins de signes que cela, préfixe et plage compris : plus long, c'est autre chose.
const LONGEST: usize = 50;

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
    /// Faux si une partie du texte ne s'y lit pas, ou si un résumé le remplace.
    pub is_whole: bool,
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
    /// Une note de cette largeur, aussi haute que son texte. Un texte vide garde la hauteur d'une ligne. Elle est plus large s'il le faut :
    /// un routage garde ses lignes entières, et toute note ses adresses.
    pub fn new(corner: Point, width: f64, look: NoteLook, text: impl Into<Arc<str>>) -> Self {
        let text = text.into();
        let width = width.max(NARROWEST).max(least_width(&text, look));
        let mut own = Self {
            rect: Rect::from_points(corner, Point::new(corner.x + width, corner.y + SIZE)),
            look,
            text,
        };
        let inside = own.inside(1.0);
        let count = rows(&own.text, look.face(), inside.width / inside.size, 0).count();
        own.rect.max.y = corner.y + height(count, 1.0);
        own
    }

    /// Où va son texte à ce zoom, si la place ne manque pas en hauteur. Dès [`READ`], il a la même largeur pour une taille de 1 : les mots
    /// d'une ligne ne changent pas avec le zoom.
    pub fn inside(&self, zoom: f64) -> Inside {
        let mut inside = self.look.inside(self.rect.width(), zoom);
        if zoom > READ {
            let least = self.look.inside(self.rect.width(), READ);
            inside.width = inside.width.min(least.width / least.size * inside.size);
        }
        inside
    }
}

impl NoteLook {
    /// Voir [`NoteFrame::inside`], pour une note de cette largeur.
    fn inside(self, width: f64, zoom: f64) -> Inside {
        let size = self.text_size(zoom);
        let [top, right, _, left] = MARGINS;
        let (left, right) = match self {
            Self::Text => (BARE, BARE),
            _ => (left, right),
        };
        let [left, right] = [left, right].map(|own| (own * zoom).max(LEAST));
        let sign = match self {
            Self::Text | Self::Plain => 0.0,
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
            width: (width * zoom - left - after - right).max(0.0),
        }
    }
}

/// La largeur sans laquelle une adresse ne tiendrait pas sur une ligne ; pour un routage, celle de tout son texte.
fn least_width(text: &str, look: NoteLook) -> f64 {
    let face = look.face();
    let widest = if look == NoteLook::Routing {
        text.lines()
            .map(|line| font::width(face, line))
            .fold(0.0, f64::max)
    } else {
        let pieces = pieces(text).filter(|(_, is_held)| *is_held);
        pieces
            .map(|(range, _)| font::width(face, &text[range]))
            .fold(0.0, f64::max)
    };
    if widest == 0.0 {
        return 0.0;
    }
    // Ce que laisse un cadre très large.
    let around = look.inside(WIDEST, READ);
    let around = WIDEST * READ - around.width;
    ((around + widest * look.text_size(READ)) / READ + SLACK).min(WIDEST)
}

/// Les morceaux d'un texte : entre deux espaces, virgules ou points-virgules. Vrai pour celui qui ne se coupe pas : une adresse, un
/// masque, un préfixe.
fn pieces(text: &str) -> impl Iterator<Item = (Range<usize>, bool)> {
    let mut next = 0;
    std::iter::from_fn(move || {
        let is_between = |one: char| one.is_whitespace() || matches!(one, ',' | ';');
        let rest = &text[next..];
        let start = next + rest.find(|one| !is_between(one))?;
        let (end, is_held) = piece(&text[start..]);
        next = start + end;
        Some((start..next, is_held))
    })
}

/// Où finit le morceau qui commence ce texte, et s'il ne se coupe pas.
fn piece(text: &str) -> (usize, bool) {
    let end = text.find(|one: char| one.is_whitespace() || matches!(one, ',' | ';'));
    let mut own = &text[..end.unwrap_or(text.len())];
    if own.len() > LONGEST
        && let Some(dash) = own.find('-')
    {
        own = &own[..=dash];
    }
    let has = |sign: char| own.contains(sign);
    let has_digit = own.contains(|one: char| one.is_ascii_digit());
    let is_card = || {
        let count = own.bytes().filter(|one| *one == b'-').count();
        let is_hex = |one: char| one.is_ascii_hexdigit() || one == '-' || one.is_ascii_punctuation();
        count == 5 && own.chars().all(is_hex)
    };
    let is_held = has_digit && (has('.') || has(':') || has('/')) || own.contains("::") || is_card();
    (own.len(), is_held && own.len() <= LONGEST)
}

/// Ce que dit une carte de routage quand ses lignes ne tiennent plus. Une route est une ligne qui commence par un réseau ; à la moindre
/// autre, l'en-tête excepté, ce sont des lignes.
fn summary(text: &str) -> String {
    let lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    let lines: Vec<&str> = lines.collect();
    let is_header = |line: &str| !line.contains(|one: char| one.is_ascii_digit()) && !is_route(line);
    let skipped = usize::from(lines.len() > 1 && is_header(lines[0]));
    let (count, name) = if lines[skipped..].iter().all(|line| is_route(line)) {
        (lines.len() - skipped, "route")
    } else {
        (lines.len(), "ligne")
    };
    format!("{count} {name}{}", if count > 1 { "s" } else { "" })
}

fn is_route(line: &str) -> bool {
    let lower = line.to_lowercase();
    let commands = ["ip route ", "ipv6 route ", "route "];
    let rest = commands.iter().find_map(|own| lower.strip_prefix(own));
    let mut words = rest.unwrap_or(&lower).split_whitespace();
    let Some(first) = words.next() else {
        return false;
    };
    let is_mask = |word: &str| {
        let mask = word.parse::<std::net::Ipv4Addr>().map(u32::from);
        mask.is_ok_and(|bits| bits.leading_ones() + bits.trailing_zeros() >= 32)
    };
    if let Some((address, prefix)) = first.split_once('/') {
        let is_size = prefix.parse::<u8>().is_ok_and(|size| size <= 128) || is_mask(prefix);
        return is_size && address.parse::<std::net::IpAddr>().is_ok();
    }
    matches!(first, "default" | "défaut")
        || first.parse::<std::net::Ipv4Addr>().is_ok() && words.next().is_some_and(is_mask)
}

/// D'une ligne à la suivante, à ce zoom.
pub fn advance(zoom: f64) -> f64 {
    (ADVANCE * SIZE * zoom).max(TIGHT * MIN_TEXT)
}

/// La hauteur d'une note qui a tant de lignes, à l'écran.
pub fn height(lines: usize, zoom: f64) -> f64 {
    (MARGINS[0] + MARGINS[2]) * zoom + lines.max(1) as f64 * advance(zoom)
}

/// Les lignes d'un texte, chacune pas plus large que `most` pour une taille de 1 : par leur place dans le texte. Une ligne se coupe à un
/// espace, sinon après un tiret ou une barre, sinon n'importe où ; jamais dans une adresse. Si l'une est trop large à elle seule, sa ligne
/// est la dernière, et dépasse. `from` : où commence la première.
fn rows(text: &str, face: Face, most: f64, from: usize) -> impl Iterator<Item = Range<usize>> {
    let most = most + SLACK;
    let mut next = Some(from);
    std::iter::from_fn(move || {
        let start = next?;
        let (mut width, mut space, mut mark) = (0.0, None, None);
        // Où finit le morceau que l'on lit, et la fin de celui-ci s'il ne se coupe pas.
        let (mut read, mut held) = (start, start);
        for (at, one) in text[start..].char_indices() {
            let (at, after) = (start + at, start + at + one.len_utf8());
            if at >= read && !matches!(one, ' ' | '\n' | ',' | ';') {
                let (end, is_held) = piece(&text[at..]);
                read = at + end;
                held = if is_held { read } else { at };
            }
            if one == '\n' {
                next = Some(after);
                return Some(start..at);
            }
            width += font::letter(face, one);
            if width > most && at > start && one != ' ' {
                if space.or(mark).is_none() && at < held {
                    next = None;
                    let end = text[at..].find('\n').map_or(text.len(), |end| at + end);
                    return Some(start..end);
                }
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
                ',' | ';' => mark = Some((after, after)),
                '-' | '/' if after >= held => mark = Some((after, after)),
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
        self.note_within(note, f64::NEG_INFINITY..f64::INFINITY)
    }

    /// La même, sans les lignes qui sont hors de `seen`, de haut en bas de l'écran : une longue note ne coûte que ce qui s'en voit.
    pub fn note_within(&self, note: &NoteFrame, seen: Range<f64>) -> PlacedNote {
        let zoom = self.zoom;
        let place = self.rect_to_screen(&note.rect);
        let inside = note.inside(zoom);
        let (face, room) = (note.look.face(), inside.width / inside.size);
        let advance = advance(zoom);
        let free = place.height() - LETTERS * inside.size;
        let most = if zoom < NAMES_FROM || free < 0.0 || inside.width <= 0.0 {
            0
        } else {
            // Un cadre qui a toute la place de son texte ne le coupe jamais d'une ligne, même à un calcul près.
            (free / advance + 0.01) as usize + 1
        };
        // Son cadre est fait pour tout son texte : rien à compter.
        let is_near = zoom >= READ;
        let far = (!is_near).then(|| far_lines(note, room, most));
        let is_whole = far.as_ref().is_none_or(|(_, is_whole)| *is_whole);
        let used = far.as_ref().map(|(lines, _)| lines.len() as f64 * advance);
        let free = used.map_or(zoom, |used| (place.height() - used) / (MARGINS[0] + MARGINS[2]));
        let top = place.min.y + free.min(zoom) * MARGINS[0];
        let first = top + (advance - ADVANCE * inside.size) / 2.0 + BASELINE * inside.size;
        let base = |rank: usize| first + rank as f64 * advance;
        let written = |(rank, line): (usize, Line)| {
            let at = Point::new(place.min.x + inside.corner.x, base(rank));
            let (size, align) = (inside.size, Align::Start);
            (!line.text().is_empty()).then_some((line, Written { size, at, align }))
        };
        let lines = match far {
            Some((lines, _)) => lines.into_iter().enumerate().filter_map(written).collect(),
            None => {
                let ranks = rows(&note.text, face, room, 0).enumerate();
                let ranks = ranks
                    .skip_while(|(rank, _)| base(*rank) + inside.size < seen.start)
                    .take_while(|(rank, _)| base(*rank) - inside.size <= seen.end);
                let line = |range: Range<usize>| Line::exact(&note.text[range], face, SIZE, Token::Text);
                let lines = ranks.map(|(rank, range)| (rank, line(range)));
                lines.filter_map(written).collect()
            }
        };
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
                // Dans le cadre, même quand la ligne le touche.
                let edge = side.max(0.0) / 2.0 + LINE;
                let (high, low) = (place.min.y + edge, place.max.y - edge);
                (top + advance / 2.0).min(low).max(high)
            },
        );
        PlacedNote {
            corner: (CORNER * zoom).min(place.height() / 2.0),
            sign: (side >= SMALLEST).then(|| note.look.sign(center, side)).flatten(),
            lines,
            is_whole,
            place,
        }
    }
}

/// Les lignes d'une note de trop loin pour que tout y tienne à coup sûr : `most` au plus. Faux si elles ne disent pas tout.
fn far_lines(note: &NoteFrame, room: f64, most: usize) -> (Vec<Line>, bool) {
    let (text, face) = (&*note.text, note.look.face());
    if most == 0 || text.is_empty() {
        return (Vec::new(), text.is_empty());
    }
    let exact = |text: &str| Line::exact(text, face, SIZE, Token::Text);
    if note.look == NoteLook::Routing {
        // Ses lignes de près, ou aucune : coupées, elles tromperaient.
        let near = note.inside(1.0);
        let all = rows(text, face, near.width / near.size, 0).take(most + 1);
        let all: Vec<Line> = all.map(|range| exact(&text[range])).collect();
        if all.len() <= most && all.iter().all(|line| line.width() <= room + SLACK) {
            return (all, true);
        }
        let short = exact(&summary(text));
        let fits = short.width() <= room + SLACK;
        return (fits.then_some(short).into_iter().collect(), false);
    }
    let mut all: Vec<Range<usize>> = rows(text, face, room, 0).take(most + 1).collect();
    let mut is_cut = all.len() > most;
    all.truncate(most);
    let last = all.pop().unwrap_or_default();
    let own = &text[last];
    is_cut |= font::width(face, own) > room + SLACK;
    let mut lines: Vec<Line> = all.into_iter().map(|range| exact(&text[range])).collect();
    lines.push(if is_cut {
        unfinished(own, face, room)
    } else {
        exact(own)
    });
    (lines, !is_cut)
}

/// Les lignes d'un texte dans une largeur, pour une taille de 1 : aucune adresse n'est sur deux lignes.
pub fn wrapped(text: &str, face: Face, most: f64) -> Vec<&str> {
    rows(text, face, most, 0).map(|range| &text[range]).collect()
}

/// Où couper ce texte, à `end` au plus : avant l'adresse, le masque ou le préfixe qui y passerait.
pub fn before_address(text: &str, end: usize) -> usize {
    let cut = pieces(text).find(|(range, _)| range.end > end);
    match cut {
        Some((range, true)) => range.start.min(end),
        _ => end,
    }
}

/// Une ligne dont la suite manque : elle finit par « … », et n'a jamais le début d'une adresse.
fn unfinished(text: &str, face: Face, most: f64) -> Line {
    let mut width = font::letter(face, '…');
    let end = text.char_indices().find(|(_, one)| {
        width += font::letter(face, *one);
        width > most
    });
    let end = before_address(text, end.map_or(text.len(), |(at, _)| at));
    Line::exact(&format!("{}…", text[..end].trim_end()), face, SIZE, Token::Text)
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
                    let is_whole = placed.is_whole;
                    let words = |text: &str| text.split_whitespace().collect::<String>();
                    assert!(!is_whole || shown.is_empty() || words(&shown) == words(text));
                    // Une ligne se voit dès 40 %, et tout se lit dès 93 %.
                    assert!(
                        text.is_empty() || zoom < 0.4 || !shown.is_empty(),
                        "{look:?} {zoom}"
                    );
                    assert!(zoom < 0.85 || is_whole, "{look:?} {zoom} {text}");
                    if zoom >= 0.85 && before > 0 {
                        assert_eq!(placed.lines.len(), before, "les mêmes lignes de près");
                    }
                    before = if zoom >= 0.85 { placed.lines.len() } else { 0 };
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

    const ROUTES: &str = "Réseau           Via\n10.20.0.0/16     192.0.2.1\n10.30.0.0/16     192.0.2.9";

    /// Sa carte est aussi large que lui ; de trop loin pour ses lignes, elle dit combien il y en a.
    #[test]
    fn un_routage_se_montre_en_entier_ou_se_resume() {
        for width in [0.0, 120.0, 600.0] {
            let own = note(width, NoteLook::Routing, ROUTES);
            assert!(own.rect.width() >= width && (width > 300.0 || own.rect.width() < 300.0));
            for step in 1..=400 {
                let zoom = f64::from(step) / 100.0;
                let shown = lines(&own, zoom).join("\n");
                assert!(
                    shown == ROUTES || zoom < 0.85 && ["2 routes", ""].contains(&&*shown),
                    "{zoom} {shown}"
                );
                assert!(zoom < 0.5 || !shown.is_empty(), "{zoom}");
            }
        }
    }

    #[test]
    fn un_resume_ne_compte_que_ce_qui_est_sur() {
        assert_eq!(summary(ROUTES), "2 routes");
        assert_eq!(summary("default via 192.0.2.1"), "1 route");
        assert_eq!(
            summary("ip route 10.0.0.0 255.0.0.0 192.0.2.1\n\n2001:db8::/32  fe80::1"),
            "2 routes"
        );
        // Une adresse seule n'est pas une route, ni une ligne de mots au milieu.
        assert_eq!(
            summary("10.20.0.0/16  192.0.2.1\nSecours par 192.0.2.9"),
            "2 lignes"
        );
        assert_eq!(summary("Passerelle 192.0.2.1"), "1 ligne");
    }

    /// Une adresse, un masque ou un préfixe s'écrit en entier, ou pas du tout.
    #[test]
    fn aucune_adresse_ne_se_coupe() {
        let text = "Lien vers 192.0.2.129/255.255.255.192, puis 2001:db8:10:20:30:40:50:60/64 ou 10.20.30.0-10.20.30.250 et 02-00-5e-10-00-01.";
        let bare = |word: &str| word.trim_end_matches(['…', ',']).to_owned();
        let whole = |word: &str| text.split_whitespace().any(|own| bare(own) == word);
        for look in [
            NoteLook::Text,
            NoteLook::Plain,
            NoteLook::Info,
            NoteLook::Warning,
            NoteLook::Routing,
        ] {
            for width in [0.0, 120.0, 250.0, 430.0] {
                let own = note(width, look, text);
                for step in 1..=400 {
                    let zoom = f64::from(step) / 100.0;
                    for line in lines(&own, zoom) {
                        let words = line.split_whitespace().map(bare);
                        for word in words.filter(|word| word.contains(|one: char| one.is_ascii_digit())) {
                            assert!(whole(&word) || word == "1", "{look:?} {width} {zoom} : {line}");
                        }
                    }
                }
            }
        }
    }

    /// À 85 %, tout se lit : les mêmes lignes qu'à 100 %.
    #[test]
    fn une_note_est_entiere_des_quatre_vingt_cinq_pour_cent() {
        let long = TEXT.repeat(8);
        for look in [
            NoteLook::Text,
            NoteLook::Plain,
            NoteLook::Info,
            NoteLook::Warning,
            NoteLook::Routing,
        ] {
            for text in [
                TEXT,
                &long,
                "a\n\nb",
                "Hyper-espacement/largeur-variable;un,deux;trois",
            ] {
                for width in [120.0, 178.0, 250.0, 600.0] {
                    let own = note(width, look, text);
                    let near = lines(&own, 1.0);
                    // La barre écrit « 85 % » dès 0,845.
                    for zoom in [0.845, 0.85, 0.86, 0.9, 0.93, 1.7] {
                        assert_eq!(lines(&own, zoom), near, "{look:?} {width} {zoom}");
                        assert!(view(zoom).note(&own).is_whole);
                    }
                }
            }
        }
    }

    #[test]
    fn une_ligne_se_coupe_a_un_espace_sinon_ou_elle_peut() {
        let cut = |text: &str, most: f64| -> Vec<String> {
            rows(text, Face::Mono, most * font::letter(Face::Mono, '0'), 0)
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
        // Une adresse va à la ligne en entier. Trop large pour la ligne, rien ne la suit.
        assert_eq!(cut("vers 10.0.0.1/24", 14.0), ["vers", "10.0.0.1/24"]);
        assert_eq!(cut("vers 10.0.0.1/24 ou", 8.0), ["vers", "10.0.0.1/24 ou"]);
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
