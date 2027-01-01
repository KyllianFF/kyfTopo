//! Un texte posé sur le plan : sa taille, sa place et les zooms où il s'écrit.
//!
//! Une étiquette tient à un point fixe du plan, son ancre. Quand on s'approche, sa place *dans le plan* ne fait que
//! rétrécir vers cette ancre : deux étiquettes qui ne se touchent pas à un zoom ne se touchent à aucun zoom plus proche.
//! C'est ce qui permet de tout placer une seule fois, à l'ouverture. L'écran, les images, le clic et le survol lisent la
//! même règle, [`View::label`].

use crate::font::{self, Face};
use crate::{NAMES_FROM, Point, Rect, Token, View};
use std::sync::Arc;

/// Taille du nom d'un équipement à 100 %.
pub const NAME_SIZE: f64 = 13.0;
/// Taille des autres textes à 100 %.
pub const TEXT_SIZE: f64 = 12.0;
/// Plus petite taille d'un texte du plan, en pixels d'écran.
pub const MIN_TEXT: f64 = 12.0;
/// Entre l'ancre et le fond d'une étiquette posée à côté, en pixels d'écran : un relief dépasse de 5,25.
pub const GAP: f64 = 6.0;
/// Marge du fond de chaque côté du texte, en pixels d'écran.
const PAD: f64 = 2.0;
/// Marge d'un cadre de chaque côté du texte, pour une taille de 1.
const FRAME_PAD: f64 = 5.0 / 12.0;
/// Hauteur d'un cadre, pour une taille de 1.
const FRAME_HEIGHT: f64 = 17.0 / 12.0;
/// Entre deux cadres empilés, pour une taille de 1.
const FRAME_GAP: f64 = 2.0 / 12.0;
/// Du milieu d'un cadre à sa ligne d'écriture, pour une taille de 1.
const FRAME_BASELINE: f64 = 0.35;
/// Rayon des coins d'un cadre, en pixels d'écran.
pub const FRAME_CORNER: f64 = 2.0;
/// Épaisseur du bord d'un cadre, en pixels d'écran. Il est au-dedans.
pub const FRAME_LINE: f64 = 1.0;
/// La même, si l'étiquette demande que l'on s'y arrête.
const ALERT_LINE: f64 = 1.5;
/// Côté du triangle devant le texte d'une telle étiquette, puis ce qui les écarte, pour une taille de 1.
const ALERT_MARK: f64 = 1.0;
const ALERT_GAP: f64 = 4.0 / 12.0;
/// Du haut du fond à la première ligne d'écriture, pour une taille de 1 : un « É » y tient.
const ASCENT: f64 = 0.92;
/// Sous la dernière ligne d'écriture, pour une taille de 1 : un « g » y tient.
const DESCENT: f64 = 0.24;
/// Au-delà de cette largeur, pour une taille de 1, un texte est coupé. Une adresse IPv6 entière y tient.
const MAX_WIDTH: f64 = 28.0;

/// Taille d'un texte à l'écran : jamais moins de [`MIN_TEXT`] ; au-delà de 100 %, il grandit deux fois moins vite que
/// le plan.
pub fn text_size(size: f64, zoom: f64) -> f64 {
    if zoom <= 1.0 {
        (size * zoom).max(MIN_TEXT)
    } else {
        size * (1.0 + (zoom - 1.0) / 2.0)
    }
}

/// Où est l'étiquette, vue de son ancre.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    /// Centrée sur l'ancre.
    Center,
    /// À droite.
    Right,
    /// À gauche.
    Left,
    /// Dessous.
    Below,
    /// Dessus.
    Above,
}

/// De quel côté du point donné un texte s'écrit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    /// Le texte commence là.
    Start,
    /// Il y est centré.
    Middle,
    /// Il finit là.
    End,
}

/// Ce que nomme une étiquette. [`crate::Item::object`] en donne l'identifiant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Owner {
    /// Un équipement.
    Device,
    /// Un câble.
    Cable,
}

/// Une ligne de texte.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    text: Arc<str>,
    face: Face,
    size: f64,
    token: Token,
    width: f64,
    cut: bool,
}

impl Line {
    /// Mesure un texte. Trop long, il est coupé et finit par « … » ; un retour à la ligne devient un espace.
    pub fn new(text: &str, face: Face, size: f64, token: Token) -> Self {
        Self::within(text, face, size, token, MAX_WIDTH)
    }

    /// La même, en coupant le texte à `most` pour une taille de 1.
    pub(crate) fn within(text: &str, face: Face, size: f64, token: Token, most: f64) -> Self {
        let mut clean = clean(text);
        let mut width = font::width(face, &clean);
        let cut = width > most;
        if cut {
            let room = most - font::letter(face, '…');
            width = 0.0;
            let end = clean.char_indices().find_map(|(at, one)| {
                width += font::letter(face, one);
                (width > room).then_some(at)
            });
            clean.truncate(end.unwrap_or(clean.len()));
            clean.truncate(clean.trim_end().len());
            clean.push('…');
            width = font::width(face, &clean);
        }
        Self {
            text: clean.into(),
            face,
            size,
            token,
            width,
            cut,
        }
    }

    /// Un texte déjà prêt, espaces compris.
    pub(crate) fn exact(text: &str, face: Face, size: f64, token: Token) -> Self {
        Self {
            text: text.into(),
            face,
            size,
            token,
            width: font::width(face, text),
            cut: false,
        }
    }

    /// Un texte déjà prêt dont la suite manque : il finit par « … », dans `most` pour une taille de 1.
    pub(crate) fn unfinished(text: &str, face: Face, size: f64, token: Token, most: f64) -> Self {
        let mut text = text.trim_end();
        let dots = font::letter(face, '…');
        while !text.is_empty() && font::width(face, text) + dots > most {
            let last = text.char_indices().next_back().map_or(0, |(at, _)| at);
            text = text[..last].trim_end();
        }
        Self {
            cut: true,
            ..Self::exact(&format!("{text}…"), face, size, token)
        }
    }

    /// Un nom, coupé au milieu s'il dépasse `most` pour une taille de 1 : « Switch du…, étage 2 ». Les noms d'un réseau
    /// diffèrent souvent par leur fin, qui reste donc lisible.
    pub fn shortened(text: &str, face: Face, size: f64, token: Token, most: f64) -> Self {
        let most = most.min(MAX_WIDTH);
        let mut text = clean(text);
        let mut width = font::width(face, &text);
        let cut = width > most;
        if cut {
            text = middle(&text, face, most - font::letter(face, '…'));
            width = font::width(face, &text);
        }
        Self {
            text: text.into(),
            face,
            size,
            token,
            width,
            cut,
        }
    }

    /// Cette ligne, coupée si elle est plus large que `most` pour une taille de 1.
    pub(crate) fn cut_to(&self, most: f64) -> Self {
        if self.width <= most {
            return self.clone();
        }
        Self::within(&self.text, self.face, self.size, self.token, most)
    }

    /// Le texte, prêt à s'écrire.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Sa police.
    pub fn face(&self) -> Face {
        self.face
    }

    /// Sa couleur.
    pub fn token(&self) -> Token {
        self.token
    }

    /// Sa largeur pour une taille de 1.
    pub fn width(&self) -> f64 {
        self.width
    }

    /// Vrai si le texte a été coupé.
    pub fn is_cut(&self) -> bool {
        self.cut
    }

    /// De la ligne d'écriture précédente à celle-ci, pour une taille de 1. Un nom coupé en deux reste serré.
    fn advance(&self) -> f64 {
        match self.face {
            Face::Strong => 1.0,
            Face::Regular | Face::Mono => 1.25,
        }
    }
}

/// Le texte sur une seule ligne, sans vide autour.
fn clean(text: &str) -> String {
    let one_line = |one: char| if one.is_control() { ' ' } else { one };
    text.trim().chars().map(one_line).collect()
}

/// Il unit deux images en une seule : « 👩 » et « 💻 » en font une troisième.
const JOINER: char = '\u{200d}';

/// Le début et la fin de ce texte, aussi larges l'un que l'autre, avec « … » entre eux. `room` : leur largeur à eux deux.
fn middle(text: &str, face: Face, room: f64) -> String {
    let (mut start, mut end) = (text.chars(), text.chars());
    let (mut head, mut tail) = ((0, 0.0), (text.len(), 0.0));
    loop {
        // Le côté le plus court prend la lettre suivante.
        let is_head = head.1 <= tail.1;
        let next = if is_head { start.next() } else { end.next_back() };
        let Some(one) = next else { break };
        let width = font::letter(face, one);
        if head.1 + tail.1 + width > room {
            break;
        }
        if is_head {
            head = (head.0 + one.len_utf8(), head.1 + width);
        } else {
            tail = (tail.0 - one.len_utf8(), tail.1 + width);
        }
    }
    // Un accent séparé de sa lettre s'écrirait sur le « … », et une image coupée en deux en montrerait une autre.
    let follows =
        |one: char| matches!(one, '\u{300}'..='\u{36f}' | JOINER | '\u{fe0f}' | '\u{1f3fb}'..='\u{1f3ff}');
    let splits = |(start, end): (&str, &str)| end.starts_with(follows) || start.ends_with(JOINER);
    let before = |at: usize| text[..at].char_indices().next_back().map(|(at, _)| at);
    let after = |at: usize| text[at..].chars().next().map(|one| at + one.len_utf8());
    let own = |at: &usize| splits(text.split_at(*at));
    let (mut head, mut tail) = (head.0, tail.0.max(head.0));
    while let Some(at) = before(head).filter(|_| own(&head)) {
        head = at;
    }
    while let Some(at) = after(tail).filter(|_| own(&tail)) {
        tail = at;
    }
    format!("{}…{}", text[..head].trim_end(), text[tail..].trim_start())
}

/// Le cadre d'une étiquette posée sur un câble.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Frame {
    /// La couleur du bord.
    pub token: Token,
    /// Vrai si le fond en a une teinte légère ; sinon il est de la couleur du plan.
    pub tinted: bool,
    /// Vrai si elle demande que l'on s'y arrête : un bord plus épais, et un triangle devant le texte.
    pub alert: bool,
}

impl Frame {
    /// L'épaisseur du bord, en pixels d'écran. Il est au-dedans.
    pub fn line(self) -> f64 {
        if self.alert { ALERT_LINE } else { FRAME_LINE }
    }

    /// Ce que prend le triangle devant le texte, pour une taille de 1.
    pub fn before(self) -> f64 {
        if self.alert { ALERT_MARK + ALERT_GAP } else { 0.0 }
    }
}

/// La place d'un cadre dans une pile. Tous ont la même largeur.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    /// Son rang, de haut en bas.
    pub rank: usize,
    /// Combien ils sont.
    pub of: usize,
    /// La largeur du texte le plus long de la pile, pour une taille de 1.
    pub width: f64,
}

impl Row {
    /// Un cadre seul.
    pub const ALONE: Self = Self {
        rank: 0,
        of: 1,
        width: 0.0,
    };

    /// La hauteur de toute la pile, pour une taille de 1.
    fn height(self) -> f64 {
        self.of.max(1) as f64 * (FRAME_HEIGHT + FRAME_GAP) - FRAME_GAP
    }
}

/// Une étiquette : quelques lignes sur un fond de la couleur du plan, ou une seule dans un cadre, à une place fixe.
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    /// Ce qu'elle nomme.
    pub owner: Owner,
    /// Le point du plan auquel elle tient.
    pub anchor: Point,
    /// De quel côté de l'ancre elle est.
    pub side: Side,
    /// Son décalage le long de ce côté, en demi-longueurs : 0 centrée sur l'ancre, -1 tout entière avant, 1 après.
    pub shift: f64,
    /// Ses lignes, de haut en bas.
    pub lines: Arc<[Line]>,
    /// La ligne qui viendra dessous, de plus près : sa place est gardée, et rien ne bougera quand elle arrivera.
    pub waiting: Option<Line>,
    /// Son cadre. Elle n'a alors qu'une ligne.
    pub frame: Option<Frame>,
    /// Sa place parmi les cadres empilés sur la même ancre.
    pub row: Row,
    /// Ce qu'une pile de cadres couvre au moins de part et d'autre de l'ancre, dans l'unité du plan : posée sur plusieurs
    /// câbles, elle les coupe tous. Zéro : elle a la taille de ses textes.
    pub cover: Point,
    /// Le texte entier, si ses lignes l'abrègent : il se lit au survol.
    pub full: Option<Arc<str>>,
    /// Les couleurs des zones qui sont sous elle, de la plus grande à la plus petite : son fond est le leur.
    pub ground: Arc<[Token]>,
    /// Le zoom à partir duquel elle s'écrit.
    pub from: f64,
    /// Le zoom à partir duquel elle ne s'écrit plus, remplacée par un texte plus complet.
    pub until: f64,
}

/// La hauteur du fond de ces lignes, et de celle qui les suit, à ce zoom.
fn height(lines: &[Line], next: Option<&Line>, zoom: f64) -> f64 {
    let (mut height, mut last) = (0.0, 0.0);
    for (rank, line) in lines.iter().chain(next).enumerate() {
        let size = text_size(line.size, zoom);
        height += size * if rank == 0 { ASCENT } else { line.advance() };
        last = size;
    }
    height + DESCENT * last
}

/// Une étiquette à l'écran.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    /// Le fond, marges comprises.
    pub place: Rect,
    /// Toute la pile, pour son premier cadre : la couleur du plan y cache les câbles qui passent entre deux cadres.
    pub stack: Option<Rect>,
    zoom: f64,
}

/// Une ligne à l'écran.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Written {
    /// Taille du texte.
    pub size: f64,
    /// Le point d'où il s'écrit, sur la ligne d'écriture.
    pub at: Point,
    /// De quel côté de ce point.
    pub align: Align,
}

impl Label {
    /// Un texte à côté de son ancre, sur la couleur du plan.
    pub fn beside(
        owner: Owner,
        anchor: Point,
        side: Side,
        shift: f64,
        lines: Arc<[Line]>,
        from: f64,
    ) -> Self {
        Self {
            owner,
            anchor,
            side,
            shift,
            lines,
            waiting: None,
            frame: None,
            row: Row::ALONE,
            cover: Point::default(),
            full: None,
            ground: Arc::default(),
            from,
            until: f64::INFINITY,
        }
    }

    /// Le texte d'un câble dans son cadre, centré sur l'ancre.
    pub fn framed(anchor: Point, line: Line, frame: Frame, row: Row, from: f64) -> Self {
        Self {
            frame: Some(frame),
            row,
            ..Self::beside(Owner::Cable, anchor, Side::Center, 0.0, Arc::from([line]), from)
        }
    }

    /// Vrai si elle s'écrit à ce zoom.
    pub fn shows(&self, zoom: f64) -> bool {
        zoom >= self.from.max(NAMES_FROM) && zoom < self.until
    }

    /// La taille du texte de son cadre.
    fn framed_size(&self, zoom: f64) -> f64 {
        text_size(self.lines.first().map_or(TEXT_SIZE, |line| line.size), zoom)
    }

    /// Sa largeur et sa hauteur, en pixels d'écran. La hauteur est celle de toute la pile.
    fn size(&self, zoom: f64) -> (f64, f64) {
        if self.frame.is_some() {
            let size = self.framed_size(zoom);
            let width = self.lines.first().map_or(0.0, |line| line.width);
            let width = width + self.frame.map_or(0.0, Frame::before);
            let width = (width.max(self.row.width) + 2.0 * FRAME_PAD) * size;
            return (
                width.max(2.0 * self.cover.x * zoom),
                (self.row.height() * size).max(2.0 * self.cover.y * zoom),
            );
        }
        let width = |line: &Line| line.width * text_size(line.size, zoom);
        let width = self.lines.iter().map(width).fold(0.0, f64::max);
        (width + 2.0 * PAD, height(&self.lines, None, zoom))
    }

    /// Le fond de toute la pile, l'ancre étant à cette place de l'écran.
    fn back(&self, anchor: Point, zoom: f64) -> Rect {
        let (width, height) = self.size(zoom);
        let whole = match &self.waiting {
            Some(_) => self::height(&self.lines, self.waiting.as_ref(), zoom),
            None => height,
        };
        let along = |middle: f64, length: f64| middle + (self.shift - 1.0) / 2.0 * length;
        let (left, top) = match self.side {
            Side::Center => (along(anchor.x, width), anchor.y - whole / 2.0),
            Side::Below => (along(anchor.x, width), anchor.y + GAP),
            Side::Above => (along(anchor.x, width), anchor.y - GAP - whole),
            Side::Right => (anchor.x + GAP, along(anchor.y, whole)),
            Side::Left => (anchor.x - GAP - width, along(anchor.y, whole)),
        };
        Rect::from_points(Point::new(left, top), Point::new(left + width, top + height))
    }

    /// Le fond de celle-ci dans la pile.
    fn own_back(&self, anchor: Point, zoom: f64) -> Rect {
        let mut back = self.back(anchor, zoom);
        if self.frame.is_some() {
            let gap = FRAME_GAP * self.framed_size(zoom);
            let height = (back.height() + gap) / self.row.of.max(1) as f64;
            back.min.y += self.row.rank as f64 * height;
            back.max.y = back.min.y + height - gap;
        }
        back
    }

    /// Son fond seul, dans le plan.
    pub fn area(&self, zoom: f64) -> Rect {
        let back = self.own_back(Point::default(), zoom);
        let place = |point: Point| Point::new(self.anchor.x + point.x / zoom, self.anchor.y + point.y / zoom);
        Rect::from_points(place(back.min), place(back.max))
    }

    /// Ce qu'elle prend dans le plan à ce zoom, jusqu'à son ancre ; toute la hauteur de sa pile, si elle en a une. Plus
    /// on s'approche, plus cette zone est petite, et chacune contient les suivantes.
    pub fn zone(&self, zoom: f64) -> Rect {
        let back = self.back(Point::default(), zoom);
        let place = |point: Point| Point::new(self.anchor.x + point.x / zoom, self.anchor.y + point.y / zoom);
        let mut zone = Rect::from_points(place(back.min), place(back.max));
        // L'écart à l'ancre se compte en pixels : de près, le fond avance dans l'écart d'avant.
        match self.side {
            Side::Center => {}
            Side::Below => zone.min.y = self.anchor.y,
            Side::Above => zone.max.y = self.anchor.y,
            Side::Right => zone.min.x = self.anchor.x,
            Side::Left => zone.max.x = self.anchor.x,
        }
        // Le bord d'un nom qui garde une place dessous peut être de l'autre côté de l'ancre : il s'en approche aussi.
        if self.waiting.is_some() {
            zone.min.y = zone.min.y.min(self.anchor.y);
            zone.max.y = zone.max.y.max(self.anchor.y);
            // Vers 100 %, le nom grandit avant l'adresse, et descend d'un cheveu.
            if zoom < 1.0 {
                zone = zone.union(&self.zone(1.0));
            }
        }
        zone
    }

    fn align(&self) -> Align {
        match self.side {
            Side::Center | Side::Below | Side::Above => Align::Middle,
            Side::Right => Align::Start,
            Side::Left => Align::End,
        }
    }
}

impl View {
    /// La place d'une étiquette à l'écran, ou `None` si elle ne s'écrit pas à ce zoom.
    pub fn label(&self, label: &Label) -> Option<Placed> {
        label.shows(self.zoom).then(|| Placed {
            stack: (label.row.of > 1 && label.row.rank == 0)
                .then(|| label.back(self.to_screen(label.anchor), self.zoom)),
            place: label.own_back(self.to_screen(label.anchor), self.zoom),
            zoom: self.zoom,
        })
    }

    /// La place du triangle seul, tant que l'on est trop loin pour écrire une étiquette où l'on s'arrête.
    pub fn lone_mark(&self, label: &Label) -> Option<Rect> {
        let is_far = self.zoom < label.from.max(NAMES_FROM);
        let halts = label.frame.is_some_and(|frame| frame.alert);
        (is_far && halts).then(|| Rect::square(self.to_screen(label.anchor), ALERT_MARK * MIN_TEXT))
    }
}

impl Placed {
    /// La place du triangle, si l'étiquette en a un.
    pub fn mark(&self, label: &Label) -> Option<Rect> {
        let before = label.frame.filter(|frame| frame.alert)?.before();
        let size = label.framed_size(self.zoom);
        let width = label.lines.first().map_or(0.0, |line| line.width);
        let center = self.place.center();
        let left = center.x - (before + width) / 2.0 * size;
        let middle = Point::new(left + ALERT_MARK / 2.0 * size, center.y);
        Some(Rect::square(middle, ALERT_MARK * size))
    }

    /// Ses lignes, de haut en bas. `label` : celle qui a été placée.
    pub fn lines<'a>(&self, label: &'a Label) -> impl Iterator<Item = (&'a Line, Written)> {
        let (place, zoom, align) = (self.place, self.zoom, label.align());
        let x = match align {
            Align::Start => place.min.x + PAD,
            Align::Middle => place.center().x,
            Align::End => place.max.x - PAD,
        };
        let framed = label.frame.is_some();
        // Le triangle et le texte sont centrés ensemble.
        let x = x + label.frame.map_or(0.0, Frame::before) / 2.0 * label.framed_size(zoom);
        let mut y = if framed { place.center().y } else { place.min.y };
        label.lines.iter().enumerate().map(move |(rank, line)| {
            let size = text_size(line.size, zoom);
            y += size
                * match rank {
                    0 if framed => FRAME_BASELINE,
                    0 => ASCENT,
                    _ => line.advance(),
                };
            let at = Point::new(x, y);
            (line, Written { size, at, align })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MAX_ZOOM, Token};
    use skrifa::instance::{LocationRef, Size};
    use skrifa::{FontRef, MetadataProvider};

    const SIDES: [Side; 5] = [Side::Center, Side::Right, Side::Left, Side::Below, Side::Above];

    fn block(side: Side, shift: f64) -> Label {
        let lines = [
            Line::new("SW-Étage-1", Face::Strong, NAME_SIZE, Token::Text),
            Line::new("10.0.99.12/24", Face::Mono, TEXT_SIZE, Token::Second),
        ];
        Label::beside(
            Owner::Device,
            Point::new(40.0, -25.0),
            side,
            shift,
            lines.into(),
            0.55,
        )
    }

    /// Le nom de ce bloc, qui garde la place de son adresse.
    fn alone(side: Side, shift: f64) -> Label {
        let block = block(side, shift);
        Label {
            lines: block.lines[..1].into(),
            waiting: Some(block.lines[1].clone()),
            ..block
        }
    }

    /// Un nom sur deux lignes, qui garde aussi cette place.
    fn two(side: Side, shift: f64) -> Label {
        let block = block(side, shift);
        let lines = ["Commutateur du", "bâtiment A"];
        Label {
            lines: lines
                .map(|text| Line::new(text, Face::Strong, NAME_SIZE, Token::Text))
                .into(),
            waiting: Some(block.lines[1].clone()),
            ..block
        }
    }

    /// Tous les zooms, serrés.
    fn zooms() -> impl Iterator<Item = f64> {
        (0..=400).map(|step| NAMES_FROM * (MAX_ZOOM / NAMES_FROM).powf(f64::from(step) / 400.0))
    }

    #[test]
    fn un_texte_a_la_taille_des_planches_et_jamais_moins_de_douze_pixels() {
        for (zoom, name, address) in [
            (0.34, 12.0, 12.0),
            (0.9, 12.0, 12.0),
            (1.0, 13.0, 12.0),
            (2.0, 19.5, 18.0),
            (4.0, 32.5, 30.0),
        ] {
            assert_eq!(text_size(NAME_SIZE, zoom), name);
            assert_eq!(text_size(TEXT_SIZE, zoom), address);
        }
        let mut before = f64::INFINITY;
        for zoom in zooms() {
            let size = text_size(NAME_SIZE, zoom);
            assert!(size >= MIN_TEXT);
            assert!(size / zoom <= before, "à {zoom}");
            before = size / zoom;
        }
    }

    #[test]
    fn un_nom_qui_attend_son_adresse_est_deja_a_sa_place() {
        for side in SIDES {
            for shift in [-1.0, 0.0, 1.0] {
                let (block, alone) = (block(side, shift), alone(side, shift));
                for zoom in zooms() {
                    let view = View {
                        zoom,
                        origin: Point::default(),
                    };
                    let first = |label: &Label| {
                        let placed = view.label(label)?;
                        Some((placed.lines(label).next()?.1, placed.place))
                    };
                    let (Some((whole, all)), Some((name, own))) = (first(&block), first(&alone)) else {
                        assert!(zoom < 0.55);
                        continue;
                    };
                    assert!((whole.at.y - name.at.y).abs() < 1e-9, "{side:?} {shift} {zoom}");
                    // Son fond ne cache rien sous lui.
                    assert!(own.height() < 0.7 * all.height() && all.expand(1e-9).contains(own.min));
                }
            }
        }
    }

    #[test]
    fn de_plus_pres_une_etiquette_reste_dans_sa_place() {
        for side in SIDES {
            for shift in [-1.0, 0.0, 1.0] {
                for label in [block(side, shift), alone(side, shift), two(side, shift)] {
                    let mut before = label.zone(NAMES_FROM).expand(1e-9);
                    for zoom in zooms() {
                        let zone = label.zone(zoom);
                        assert!(
                            before.contains(zone.min) && before.contains(zone.max),
                            "{side:?} {shift} {zoom}"
                        );
                        let view = View {
                            zoom,
                            origin: Point::new(-300.0, 120.0),
                        };
                        if let Some(placed) = view.label(&label) {
                            let zone = zone.expand(1e-9);
                            assert!(zone.contains(view.to_plan(placed.place.min)));
                            assert!(zone.contains(view.to_plan(placed.place.max)));
                        }
                        before = zone.expand(1e-9);
                    }
                }
            }
        }
    }

    /// Une pile de cadres sur une même ancre.
    fn stack(of: usize) -> Vec<Label> {
        let frame = Frame {
            token: Token::VlanBlue,
            tinted: true,
            alert: false,
        };
        (0..of)
            .map(|rank| {
                let line = Line::new(&"Access".repeat(rank + 1), Face::Strong, TEXT_SIZE, Token::Text);
                Label::framed(
                    Point::new(40.0, -25.0),
                    line,
                    frame,
                    Row { rank, of, width: 0.0 },
                    0.55,
                )
            })
            .collect()
    }

    #[test]
    fn un_cadre_a_les_mesures_des_planches_et_une_pile_ne_se_touche_pas() {
        for zoom in zooms().filter(|zoom| *zoom >= 0.55) {
            let view = View {
                zoom,
                origin: Point::new(-60.0, -90.0),
            };
            let anchor = view.to_screen(Point::new(40.0, -25.0));
            for of in [1, 2, 5] {
                let labels = stack(of);
                let placed: Vec<Placed> = labels.iter().map(|label| view.label(label).unwrap()).collect();
                let k = text_size(TEXT_SIZE, zoom) / 12.0;
                for (label, placed) in labels.iter().zip(&placed) {
                    let width = label.lines[0].width() * 12.0;
                    assert!((placed.place.width() - (width + 10.0) * k).abs() < 1e-9);
                    assert!((placed.place.height() - 17.0 * k).abs() < 1e-9);
                    assert!((placed.place.center().x - anchor.x).abs() < 1e-9);
                    let zone = label.zone(zoom).expand(1e-9);
                    assert!(zone.contains(view.to_plan(placed.place.min)));
                    assert!(zone.contains(view.to_plan(placed.place.max)));
                }
                for pair in placed.windows(2) {
                    assert!((pair[1].place.min.y - pair[0].place.max.y - 2.0 * k).abs() < 1e-9);
                }
                let middle = f64::midpoint(placed[0].place.min.y, placed[of - 1].place.max.y);
                assert!((middle - anchor.y).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn une_etiquette_garde_son_ecart_et_son_cote_a_l_ecran() {
        for zoom in [0.6, 1.0, 3.0] {
            let view = View {
                zoom,
                origin: Point::new(-60.0, -90.0),
            };
            let anchor = view.to_screen(Point::new(40.0, -25.0));
            for side in SIDES {
                let label = block(side, 0.0);
                let placed = view.label(&label).unwrap();
                let Rect { min, max } = placed.place;
                let gap = match side {
                    Side::Center => GAP,
                    Side::Right => min.x - anchor.x,
                    Side::Left => anchor.x - max.x,
                    Side::Below => min.y - anchor.y,
                    Side::Above => anchor.y - max.y,
                };
                assert!((gap - GAP).abs() < 1e-9, "{side:?}");
                let written: Vec<Written> = placed.lines(&label).map(|(_, written)| written).collect();
                assert!(written[0].at.y < written[1].at.y);
                for ((line, _), written) in placed.lines(&label).zip(&written) {
                    let width = line.width() * written.size;
                    let left = match written.align {
                        Align::Start => written.at.x,
                        Align::Middle => written.at.x - width / 2.0,
                        Align::End => written.at.x - width,
                    };
                    assert!(left >= min.x + PAD - 1e-9 && left + width <= max.x - PAD + 1e-9);
                }
            }
        }
    }

    #[test]
    fn hors_de_sa_plage_une_etiquette_ne_s_ecrit_pas() {
        let mut label = block(Side::Right, 0.0);
        label.until = 0.85;
        let shown = |label: &Label, zoom| {
            let view = View {
                zoom,
                origin: Point::default(),
            };
            view.label(label).is_some()
        };
        assert_eq!(
            [0.54, 0.55, 0.84, 0.85].map(|zoom| shown(&label, zoom)),
            [false, true, true, false]
        );
        // Sous le premier niveau, aucun texte, même demandé.
        label.from = 0.0;
        assert!(!shown(&label, 0.33) && shown(&label, NAMES_FROM));
    }

    #[test]
    fn les_accents_et_les_jambages_tiennent_dans_le_fond() {
        for face in Face::ALL {
            let font = FontRef::new(face.bytes()).unwrap();
            let metrics = font.glyph_metrics(Size::new(1.0), LocationRef::default());
            let bounds = |letter| {
                let glyph = font.charmap().map(letter).unwrap();
                metrics.bounds(glyph).unwrap()
            };
            for letter in ['É', 'Ê', 'À', 'l', '('] {
                assert!(f64::from(bounds(letter).y_max) <= ASCENT, "{face:?} {letter}");
            }
            for letter in ['g', 'j', 'p', 'ç', ')', '/'] {
                assert!(f64::from(-bounds(letter).y_min) <= DESCENT, "{face:?} {letter}");
            }
        }
    }

    #[test]
    fn un_nom_se_coupe_au_milieu_et_garde_ses_deux_bouts() {
        let line = |text: &str, most: f64| Line::shortened(text, Face::Strong, NAME_SIZE, Token::Text, most);
        let floors = [1, 2].map(|floor| format!("Switch du bâtiment A, étage {floor}"));
        for most in [6.0, 7.0, 9.5, 13.0] {
            let [one, two] = [&floors[0], &floors[1]].map(|name| line(name, most));
            assert!(
                one.is_cut() && one.width() <= most && one.width() > most - 1.5,
                "{one:?}"
            );
            assert!(
                one.text().starts_with("Swi") && one.text().ends_with("e 1"),
                "{one:?}"
            );
            assert_ne!(one.text(), two.text());
            // Autant de place au début qu'à la fin, sans vide autour du « … ».
            let (head, tail) = one.text().split_once('…').unwrap();
            let [head, tail] = [head, tail].map(|part| {
                assert_eq!(part, part.trim());
                font::width(Face::Strong, part)
            });
            assert!((head - tail).abs() < 1.5, "{one:?}");
        }
        // Celui qui tient reste entier ; sans largeur donnée, il a celle de tout texte.
        assert_eq!(line(" SW-1\n(haut) ", 7.0).text(), "SW-1 (haut)");
        assert!(!line("SW-1", 7.0).is_cut());
        let long = line(&"Commutateur du bâtiment principal ".repeat(3), f64::INFINITY);
        assert!(long.is_cut() && long.width() <= MAX_WIDTH && long.text().ends_with("principal"));
        // Une image faite de plusieurs signes reste entière ou s'en va : ni teinte seule, ni moitié d'image.
        for whole in [
            "👩\u{200d}💻",
            "👍\u{1f3fd}",
            "❤\u{fe0f}",
            "👩\u{1f3ff}\u{200d}💻",
        ] {
            for most in 4..60 {
                let made = line(&whole.repeat(20), f64::from(most) / 4.0);
                let (head, tail) = made.text().split_once('…').unwrap();
                for side in [head, tail] {
                    assert_eq!(side.replace(whole, ""), "", "{made:?}");
                }
            }
        }
        // Un accent à part suit sa lettre ou s'en va, et rien ne s'arrête au milieu d'un signe.
        for most in 0..60 {
            let accents = line(&"e\u{301}🖧".repeat(20), f64::from(most) / 4.0);
            let (_, tail) = accents.text().split_once('…').unwrap();
            assert!(!tail.starts_with('\u{301}'), "{accents:?}");
        }
    }

    #[test]
    fn un_texte_trop_long_est_coupe_et_reste_sur_une_ligne() {
        let line = |text: &str| Line::new(text, Face::Strong, NAME_SIZE, Token::Text);
        let long = line(&"Commutateur du bâtiment principal ".repeat(4));
        assert!(long.width() <= MAX_WIDTH && long.width() > MAX_WIDTH - 1.5);
        assert!(long.text().ends_with('…') && long.text().starts_with("Commutateur du bâtiment"));
        assert_eq!(line(" SW-1\n(haut) ").text(), "SW-1 (haut)");
        let address = "2001:0db8:85a3:0000:0000:8a2e:0370:7334/64";
        assert_eq!(
            Line::new(address, Face::Mono, TEXT_SIZE, Token::Second).text(),
            address
        );
    }

    #[test]
    fn un_triangle_tient_devant_son_texte_dans_le_cadre() {
        let frame = Frame {
            token: Token::Warning,
            tinted: true,
            alert: true,
        };
        let line = Line::new(
            "T 30, côté SW-Core seulement",
            Face::Strong,
            TEXT_SIZE,
            Token::Text,
        );
        let label = Label::framed(Point::new(40.0, -25.0), line, frame, Row::ALONE, 0.55);
        let plain = Label {
            frame: Some(Frame {
                alert: false,
                ..frame
            }),
            ..label.clone()
        };
        for zoom in zooms().filter(|zoom| *zoom >= 0.55) {
            let view = View {
                zoom,
                origin: Point::default(),
            };
            assert!(view.lone_mark(&label).is_none());
            let (placed, without) = (view.label(&label).unwrap(), view.label(&plain).unwrap());
            assert!(without.mark(&plain).is_none());
            let mark = placed.mark(&label).unwrap();
            let (line, written) = placed.lines(&label).next().unwrap();
            let k = written.size / 12.0;
            assert!((placed.place.width() - without.place.width() - 16.0 * k).abs() < 1e-9);
            let half = line.width() * written.size / 2.0;
            assert!(
                (written.at.x - half - mark.max.x - 4.0 * k).abs() < 1e-9,
                "à {zoom}"
            );
            assert!((mark.min.x - placed.place.min.x - 5.0 * k).abs() < 1e-9);
            assert!((placed.place.max.x - written.at.x - half - 5.0 * k).abs() < 1e-9);
            assert!((mark.width() - 12.0 * k).abs() < 1e-9);
        }
        let plain = Frame {
            alert: false,
            ..frame
        };
        assert_eq!((frame.line(), plain.line()), (1.5, 1.0));
        // De plus loin, il reste seul, là où l'étiquette viendra.
        let far = View {
            zoom: 0.3,
            origin: Point::default(),
        };
        let mark = far.lone_mark(&label).unwrap();
        assert!(far.label(&label).is_none() && mark.width() == MIN_TEXT);
        assert_eq!(mark.center(), far.to_screen(label.anchor));
        let silent = Label {
            frame: Some(plain),
            ..label
        };
        assert!(far.lone_mark(&silent).is_none());
    }
}
