//! Le nom d'un équipement, puis son adresse dessous.
//!
//! Son côté se choisit une fois, à 85 %, avec l'adresse entière : le nom ne saute donc jamais d'un côté à l'autre. À partir
//! de 55 %, il est à la place qu'il a avec son adresse, même si elle attend encore ; plus loin, il est seul et centré.
//!
//! Un nom sans place en entier s'écrit sur deux lignes, sinon coupé au milieu. En s'approchant, il ne fait que se compléter.
//! Il ne se raccourcit jamais pour une adresse : les noms passent tous avant elles.

use super::board::{Board, touch};
use super::{ADDRESSES_FROM, DETAILS_FROM, STEPS, Texts};
use kyf_model::{Device, Document};
use kyf_scene::font::Face;
use kyf_scene::label::{Label, Line, NAME_SIZE, Owner, Side, TEXT_SIZE};
use kyf_scene::{Point, Rect, Token};
use std::cmp::Reverse;
use std::ops::Range;
use std::sync::{Arc, OnceLock};

/// De quoi passer au-dessus ou au-dessous d'un câble qui part du milieu d'un équipement, dans l'unité du plan.
const ASIDE: f64 = 4.0;

/// Largeurs d'un nom coupé, pour une taille de 1, de la plus grande à la plus petite : une dizaine de lettres. Quelques-unes
/// seulement : des voisins sont coupés pareil, et le texte ne change pas à chaque palier.
const CUTS: [f64; 4] = [18.0, 13.0, 9.5, 7.0];
/// Celle d'un nom coupé dont le début et la fin sont l'un sous l'autre, comme s'il était sur une ligne : deux voisins à 180
/// unités l'un de l'autre y tiennent côte à côte dès 34 %.
const STACKED: f64 = 8.5;
/// Un nom ne se coupe que s'il y gagne au moins un cinquième de sa largeur.
const WORTH: f64 = 0.8;

/// Une place possible autour d'un équipement.
#[derive(Clone, Copy)]
struct Seat {
    side: Side,
    shift: f64,
}

/// À droite et à gauche, trois hauteurs : centrée, haute, basse.
const fn beside(side: Side) -> [Seat; 3] {
    [
        Seat { side, shift: 0.0 },
        Seat { side, shift: -1.0 },
        Seat { side, shift: 1.0 },
    ]
}
const BELOW: Seat = Seat {
    side: Side::Below,
    shift: 0.0,
};
const ABOVE: Seat = Seat {
    side: Side::Above,
    shift: 0.0,
};
const RIGHT: [Seat; 3] = beside(Side::Right);
const LEFT: [Seat; 3] = beside(Side::Left);
/// Réseau et contexte : le nom à côté, les câbles arrivent dessus et dessous.
const BESIDE_FIRST: [Seat; 8] = [
    RIGHT[0], LEFT[0], RIGHT[1], RIGHT[2], LEFT[1], LEFT[2], BELOW, ABOVE,
];
/// Les autres : au bout d'un câble qui vient d'en haut.
const BELOW_FIRST: [Seat; 8] = [
    BELOW, RIGHT[0], LEFT[0], RIGHT[1], RIGHT[2], LEFT[1], LEFT[2], ABOVE,
];

fn seats(device: &Device) -> &'static [Seat; 8] {
    let kind = kyf_catalog::find_or_generic(&device.kind);
    if matches!(kind.category, "reseau" | "contexte") && !kind.name_below {
        &BESIDE_FIRST
    } else {
        &BELOW_FIRST
    }
}

/// Une façon d'écrire un nom, seul ou avec son adresse dessous.
struct Form {
    /// Le nom seul ; vide, si l'équipement n'en a pas.
    alone: Arc<[Line]>,
    /// Avec l'adresse sans son masque.
    short: Option<Arc<[Line]>>,
    /// Avec l'adresse entière.
    full: Option<Arc<[Line]>>,
    /// Le nom entier, s'il a été coupé.
    entire: Option<Arc<str>>,
}

impl Form {
    fn new(alone: Vec<Line>, short: Option<&Line>, full: Option<&Line>, entire: Option<Arc<str>>) -> Self {
        let with = |address: &Line| alone.iter().chain([address]).cloned().collect();
        Self {
            short: short.map(with),
            full: full.map(with),
            alone: alone.into(),
            entire,
        }
    }

    /// Avec l'adresse que montre ce zoom ; `None` s'il n'y en a pas.
    fn addressed(&self, zoom: f64) -> Option<&Arc<[Line]>> {
        if zoom < DETAILS_FROM {
            self.short.as_ref()
        } else {
            self.full.as_ref()
        }
    }

    /// Le texte le plus complet à ce zoom.
    fn whole(&self, zoom: f64) -> &Arc<[Line]> {
        self.addressed(zoom).unwrap_or(&self.alone)
    }
}

/// Une étiquette posée : son numéro, et le rang de sa façon d'écrire le nom.
#[derive(Clone, Copy)]
struct Placed {
    number: usize,
    form: usize,
}

/// Ce qu'un équipement écrit.
pub struct Name {
    device: usize,
    /// Son centre.
    center: Point,
    /// Ce que son signe prend au-dessus de lui.
    above: f64,
    /// Ses places, dans l'ordre où elles s'essaient.
    seats: &'static [Seat; 8],
    /// Le nom entier, sur une ligne.
    form: Form,
    /// Sur deux lignes, puis de plus en plus coupé. Peu de noms en ont besoin : à la demande.
    shorter: OnceLock<Vec<Form>>,
    /// L'adresse, si elle vient sous un nom : il lui garde sa place.
    address: Option<Line>,
    /// Sa place, une fois choisie.
    seat: Option<Seat>,
    /// Aucune place n'est libre de câbles : son fond en cache.
    covers: bool,
    /// Ses étiquettes posées, de la plus lointaine à la plus proche.
    placed: Vec<Placed>,
}

impl Name {
    fn new(rank: usize, device: &Device, texts: &Texts) -> Option<Self> {
        let name = Some(device.name.trim()).filter(|name| !name.is_empty());
        let address = texts.addresses.get(rank).and_then(Option::as_deref);
        let address = address.map(str::trim).filter(|address| !address.is_empty());
        if name.is_none() && address.is_none() {
            return None;
        }
        let line = |address: &str| Line::new(address, Face::Mono, TEXT_SIZE, Token::Second);
        let short = address.map(|address| line(address.split_once('/').map_or(address, |(short, _)| short)));
        let full = address.map(line);
        let entire = name.map(|name| written(name, f64::INFINITY));
        let cut = entire.as_ref().is_some_and(Line::is_cut);
        Some(Self {
            device: rank,
            center: Point::new(device.position.x, device.position.y),
            above: crate::body::signed(device).1,
            seats: seats(device),
            form: Form::new(
                entire.into_iter().collect(),
                short.as_ref(),
                full.as_ref(),
                name.filter(|_| cut).map(Arc::from),
            ),
            shorter: OnceLock::new(),
            address: full.filter(|_| name.is_some()),
            seat: None,
            covers: false,
            placed: Vec::new(),
        })
    }

    /// Les façons plus courtes d'écrire ce nom, de la plus complète à la plus courte.
    fn shorter(&self) -> &[Form] {
        self.shorter.get_or_init(|| {
            let Some(line) = self.form.alone.first() else {
                return Vec::new();
            };
            let last = |lines: &Option<Arc<[Line]>>| lines.as_ref().and_then(|lines| lines.last().cloned());
            let (short, full) = (last(&self.form.short), last(&self.form.full));
            let form = |lines, entire| Form::new(lines, short.as_ref(), full.as_ref(), entire);
            let whole = self.form.entire.clone().unwrap_or_else(|| line.text().into());
            let two = split(line).map(|lines| form(lines.into(), self.form.entire.clone()));
            let cuts = CUTS.into_iter().filter(|most| *most <= WORTH * line.width());
            let mut all: Vec<Form> = two.into_iter().collect();
            for most in cuts {
                // Plus étroit que le dernier, et il en dit plus.
                if most < STACKED {
                    let lines = stacked(&written(&whole, STACKED));
                    all.extend(lines.map(|lines| form(lines.into(), Some(Arc::clone(&whole)))));
                }
                all.push(form(vec![written(&whole, most)], Some(Arc::clone(&whole))));
            }
            all
        })
    }

    /// Une façon d'écrire ce nom : 0 est la plus complète.
    fn form(&self, rank: usize) -> Option<&Form> {
        match rank.checked_sub(1) {
            None => Some(&self.form),
            Some(rank) => self.shorter().get(rank),
        }
    }

    /// Vrai si le nom est assez long pour se couper.
    fn is_long(&self) -> bool {
        let [.., least] = CUTS;
        self.form.alone.iter().any(|line| least <= WORTH * line.width())
    }

    /// Vrai si l'équipement n'a qu'une adresse.
    fn is_empty(&self) -> bool {
        self.form.alone.is_empty()
    }

    /// L'équipement.
    pub fn device(&self) -> usize {
        self.device
    }

    /// Ses étiquettes posées, de la plus lointaine à la plus proche.
    pub fn placed(&self) -> impl Iterator<Item = usize> + '_ {
        self.placed.iter().map(|placed| placed.number)
    }

    /// Ce qu'il écrit à ce zoom s'il a la place, du plus complet au plus court, avec le rang de sa façon. `is_cut` : les noms
    /// coupés, ou les autres.
    fn wanted(&self, zoom: f64, is_cut: bool) -> impl Iterator<Item = (usize, &Form, &Arc<[Line]>)> {
        let forms = (0..).map_while(|rank| Some((rank, self.form(rank)?)));
        let forms = forms.filter(move |(rank, form)| (*rank > 0 && form.entire.is_some()) == is_cut);
        forms.flat_map(move |(rank, form)| {
            let address = form.addressed(zoom).filter(|_| zoom >= ADDRESSES_FROM);
            let alone = Some(&form.alone).filter(|alone| !alone.is_empty());
            let lines = address.into_iter().chain(alone);
            lines.map(move |lines| (rank, form, lines))
        })
    }

    /// Son texte, s'il ne s'écrit pas en entier à ce zoom, à une place qui ne touche ni équipement ni nom. `touches` :
    /// ce qui est déjà révélé ; `kept` : les étiquettes de câble qui restent. `always` : là où il gêne le moins, s'il n'y
    /// a de place nulle part. `held` : la place où il est déjà révélé ; il n'en change pas sans raison.
    pub fn reveal(
        &self,
        board: &mut Board,
        zoom: f64,
        always: bool,
        held: Option<(Side, f64)>,
        touches: impl Fn(&Rect) -> bool,
        kept: &[usize],
    ) -> Option<Label> {
        let body = board.body(self.device);
        let shown = self
            .placed()
            .map(|number| board.label(number))
            .find(|label| label.shows(zoom))
            .map(|label| Arc::clone(&label.lines));
        // À sa place habituelle d'abord.
        let held = held.filter(|_| shown.is_none());
        let is_held = held.is_some();
        let held = held.map(|(side, shift)| Seat { side, shift });
        let places: Vec<Seat> = held
            .into_iter()
            .chain(self.seat)
            .chain(self.seats.iter().copied())
            .collect();
        // Là où il est déjà, même en moins complet, avant d'aller ailleurs : un nom écrit ne change pas de côté.
        let (first, others) = places.split_at(usize::from(!places.is_empty()));
        let others = if shown.is_some() { &[] } else { others };
        // Ailleurs en entier plutôt que coupé ici, sauf s'il y est déjà.
        let tries = if is_held {
            [(first, false), (first, true), (others, false), (others, true)]
        } else {
            [(first, false), (others, false), (first, true), (others, true)]
        };
        // Une adresse déjà écrite ne s'en va pas.
        let is_addressed = shown.as_deref().is_some_and(says_address);
        for (places, is_cut) in tries {
            for (_, form, lines) in self.wanted(zoom, is_cut) {
                if shown.as_ref() == Some(lines) {
                    return None;
                }
                if is_addressed && !says_address(lines) {
                    continue;
                }
                for seat in places {
                    let label = self.label(&body, *seat, form, lines, zoom);
                    let (zone, back) = (label.zone(zoom), label.area(zoom));
                    let free = !board.on_device(&zone, zoom, self.device)
                        && !touches(&back)
                        && !board.on_written(&back, zoom, |number, other| match other.owner {
                            Owner::Device => self.placed().all(|own| own != number),
                            Owner::Cable => kept.binary_search(&number).is_ok(),
                        });
                    if free {
                        return Some(label);
                    }
                }
            }
        }
        // Nulle part : en entier, sur deux lignes de loin.
        let (_, form, lines) = self
            .wanted(zoom, false)
            .filter(|(rank, ..)| zoom < ADDRESSES_FROM || *rank == 0)
            .last()
            .filter(|_| always && shown.is_none())?;
        let seat = places.first()?;
        Some(self.label(&body, *seat, form, lines, zoom))
    }

    /// Une étiquette à cette place, à partir de ce zoom. Le nom seul y garde celle de son adresse, s'il en montre une.
    fn label(&self, body: &Rect, seat: Seat, form: &Form, lines: &Arc<[Line]>, from: f64) -> Label {
        let waits = from >= ADDRESSES_FROM && Arc::ptr_eq(lines, &form.alone);
        let middle = f64::midpoint(body.min.y, body.max.y) + ASIDE * seat.shift;
        let anchor = match seat.side {
            Side::Right => Point::new(body.max.x, middle),
            Side::Left => Point::new(body.min.x, middle),
            Side::Below => Point::new(self.center.x, body.max.y),
            Side::Above => Point::new(self.center.x, body.min.y - self.above),
            Side::Center => self.center,
        };
        Label {
            full: form.entire.clone(),
            waiting: self.address.clone().filter(|_| waits),
            ..Label::beside(
                Owner::Device,
                anchor,
                seat.side,
                seat.shift,
                Arc::clone(lines),
                from,
            )
        }
    }

    /// Pose le nom seul à ce zoom, de la première de ces façons qui ne touche rien. Faux si aucune ne va.
    fn put_alone(&mut self, board: &mut Board, forms: Range<usize>, zoom: f64) -> bool {
        let Some(seat) = self.seat.filter(|_| !self.is_empty()) else {
            return false;
        };
        let body = board.body(self.device);
        for rank in forms {
            let Some(form) = self.form(rank).filter(|_| board.has_time()) else {
                break;
            };
            let label = self.label(&body, seat, form, &form.alone, zoom);
            if fits(board, &label, self) {
                put(board, self, self.placed.len(), rank, label);
                return true;
            }
        }
        false
    }

    /// Pose l'adresse à ce zoom, sous le nom et sous ce qui le complétera de plus près : elle ne s'en va jamais.
    fn put_address(&mut self, board: &mut Board, zoom: f64) {
        let Some(seat) = self.seat.filter(|_| self.form.short.is_some()) else {
            return;
        };
        let body = board.body(self.device);
        if self.is_empty() {
            let lines = self.form.whole(zoom);
            let last = self.placed.last().map(|placed| board.label(placed.number));
            if last.is_none_or(|last| last.lines != *lines) && board.has_time() {
                let label = self.label(&body, seat, &self.form, lines, zoom);
                if fits(board, &label, self) {
                    put(board, self, self.placed.len(), 0, label);
                }
            }
            return;
        }
        let mut found = Vec::new();
        for (rank, placed) in self.placed.iter().enumerate() {
            let written = board.label(placed.number);
            let (from, until) = (written.from.max(zoom), written.until);
            let Some(form) = self.form(placed.form).filter(|_| from < until) else {
                continue;
            };
            let Some(lines) = form.addressed(zoom).filter(|lines| written.lines != **lines) else {
                continue;
            };
            let label = Label {
                until,
                ..self.label(&body, seat, form, lines, from)
            };
            found.push((rank, placed.form, label));
        }
        // Elle est déjà là, ou son nom attend encore.
        let is_now = found.first().is_some_and(|(.., label)| label.from == zoom);
        if !is_now || !board.has_time() || !found.iter().all(|(.., label)| fits(board, label, self)) {
            return;
        }
        for (rank, form, label) in found.into_iter().rev() {
            put(board, self, rank + 1, form, label);
        }
    }
}

/// Un nom sur une ligne, coupé au milieu au-delà de cette largeur.
fn written(name: &str, most: f64) -> Line {
    Line::shortened(name, Face::Strong, NAME_SIZE, Token::Text, most)
}

/// Le début et la fin d'un nom coupé, l'un sous l'autre.
fn stacked(name: &Line) -> Option<[Line; 2]> {
    let at = name.text().find('…').filter(|_| name.is_cut())?;
    let (head, tail) = name.text().split_at(at);
    Some([head, tail].map(|part| written(part, f64::INFINITY)))
}

/// Coupe un nom en deux lignes, après un tiret ou un espace, là où la plus longue est la plus courte.
fn split(name: &Line) -> Option<[Line; 2]> {
    let text = name.text();
    let line = |text: &str| written(text, f64::INFINITY);
    text.char_indices()
        .filter(|(_, letter)| matches!(letter, '-' | ' '))
        .map(|(at, _)| text.split_at(at + 1))
        .filter(|(first, second)| !first.trim().is_empty() && !second.trim().is_empty())
        .map(|(first, second)| [line(first), line(second)])
        .min_by(|a, b| {
            let widest = |lines: &[Line; 2]| lines[0].width().max(lines[1].width());
            widest(a).total_cmp(&widest(b))
        })
}

/// Place les noms et les adresses. Le résultat suit l'ordre des équipements ; `None` : il n'a rien à écrire.
pub fn place(document: &Document, texts: &Texts, board: &mut Board) -> Vec<Option<Name>> {
    let devices = document.devices();
    let mut names: Vec<Name> = devices
        .iter()
        .enumerate()
        .filter_map(|(rank, device)| Name::new(rank, device, texts))
        .collect();
    choose(document, &mut names, board);
    board.clear();

    // Le rang de chaque équipement parmi les noms.
    let mut ranks = vec![0; devices.len()];
    for (rank, name) in names.iter().enumerate() {
        ranks[name.device] = rank;
    }

    // Les noms d'abord, à la place qu'ils ont avec leur adresse : en entier, puis plus courts pour ceux qui n'ont pas pu, qui
    // se complètent aux paliers suivants.
    for zoom in STEPS.into_iter().filter(|zoom| *zoom >= ADDRESSES_FROM) {
        for name in names.iter_mut().filter(|name| name.placed.is_empty()) {
            name.put_alone(board, 0..1, zoom);
        }
        for name in names.iter_mut().filter(|name| name.placed.is_empty()) {
            name.put_alone(board, 1..usize::MAX, zoom);
        }
        for rank in 0..names.len() {
            if names[rank].placed.is_empty() {
                make_room(&mut names, &ranks, rank, 0, board, (zoom, f64::INFINITY));
            }
        }
        // Un nom qui repasse sur une ligne peut en laisser grandir un autre.
        let mut has_grown = true;
        while has_grown {
            has_grown = false;
            for name in &mut names {
                let last = name.placed.last().map_or(0, |placed| placed.form);
                has_grown |= name.put_alone(board, 0..last, zoom);
            }
        }
    }
    // De plus loin, seuls, au même côté. Un nom vu de loin ne disparaît jamais de plus près : il faut qu'il soit là dès
    // 55 %. Il n'y est pas non plus plus court.
    for zoom in STEPS.into_iter().filter(|zoom| *zoom < ADDRESSES_FROM) {
        for forms in [0..2, 2..usize::MAX] {
            for name in &mut names {
                put_far(board, name, &forms, zoom);
            }
        }
        let mut is_made = false;
        for rank in 0..names.len() {
            let first = names[rank].placed.first().copied();
            if let Some(near) = first.filter(|near| board.label(near.number).from == ADDRESSES_FROM) {
                is_made |= make_room(&mut names, &ranks, rank, near.form, board, (zoom, ADDRESSES_FROM));
            }
        }
        // Ce qui a été raccourci reprend ce qui reste de place.
        for name in names.iter_mut().filter(|_| is_made) {
            put_far(board, name, &(0..usize::MAX), zoom);
        }
    }
    // Puis les adresses, qui évitent tous les noms.
    for zoom in STEPS.into_iter().filter(|zoom| *zoom >= ADDRESSES_FROM) {
        for name in &mut names {
            name.put_address(board, zoom);
        }
    }

    let mut found: Vec<Option<Name>> = std::iter::repeat_with(|| None).take(devices.len()).collect();
    for name in names {
        let rank = name.device;
        found[rank] = Some(name);
    }
    found
}

/// Pose un nom vu de loin, de la première de ces façons qui ne touche rien.
fn put_far(board: &mut Board, name: &mut Name, forms: &Range<usize>, zoom: f64) {
    let is_near = |placed: &Placed| board.label(placed.number).from >= ADDRESSES_FROM;
    let Some(rank) = name.placed.iter().position(is_near) else {
        return;
    };
    let near = name.placed[rank];
    let far = rank.checked_sub(1).map(|rank| name.placed[rank].form);
    let Some(seat) = name
        .seat
        .filter(|_| board.label(near.number).from == ADDRESSES_FROM)
    else {
        return;
    };
    let body = board.body(name.device);
    for form in forms.start.max(near.form)..forms.end.min(far.unwrap_or(usize::MAX)) {
        let Some(own) = name.form(form) else { return };
        if !board.has_time() {
            return;
        }
        let mut label = Label {
            until: ADDRESSES_FROM,
            ..name.label(&body, seat, own, &own.alone, zoom)
        };
        if fits(board, &label, name) {
            // Un nom sans adresse ne change pas à 55 % : une seule étiquette suffit.
            if name.address.is_none() && form == near.form {
                label.until = board.label(near.number).until;
                board.end(near.number, ADDRESSES_FROM);
                name.placed.remove(rank);
            }
            put(board, name, rank, form, label);
            return;
        }
    }
}

/// Écrit un nom qui ne tient nulle part en raccourcissant ceux qui le gênent, s'ils apparaissent à ce palier eux aussi : un
/// nom pour chaque équipement passe avant un nom entier. `ranks` : le rang de chaque équipement parmi les noms ; `least` : sa
/// première façon permise ; `until` : le palier où il laisse sa place. Faux si rien n'y fait.
fn make_room(
    names: &mut [Name],
    ranks: &[usize],
    rank: usize,
    least: usize,
    board: &mut Board,
    (zoom, until): (f64, f64),
) -> bool {
    let name = &names[rank];
    let Some(seat) = name.seat.filter(|_| !name.is_empty()) else {
        return false;
    };
    let body = board.body(name.device);
    // De la plus courte à la plus complète : il grandira ensuite s'il peut.
    for own in (least..=name.shorter().len()).rev() {
        let Some(form) = name.form(own).filter(|_| board.has_time()) else {
            return false;
        };
        let label = Label {
            until,
            ..name.label(&body, seat, form, &form.alone, zoom)
        };
        let zone = label.zone(zoom);
        if board.on_device(&zone, zoom, name.device) || (!name.covers && board.on_cable(&zone, zoom)) {
            continue;
        }
        let mut made: Vec<(usize, usize, Label)> = Vec::new();
        let hits = board.hits(&label, name.device);
        let all = hits.iter().all(|number| {
            let other = &names[ranks[board.owner(*number)]];
            // Ce qui se voit déjà de plus loin ne raccourcit pas en s'approchant.
            if board.label(*number).from < zoom {
                return false;
            }
            let shorter = shorter_than(board, other, *number, |new| {
                !touch(new, &label) && made.iter().all(|(.., made)| !touch(new, made))
            });
            made.extend(shorter.map(|(form, label)| (*number, form, label)));
            made.last().is_some_and(|(made, ..)| made == number)
        });
        if !all {
            continue;
        }
        for (number, form, label) in made {
            let other = &mut names[ranks[board.owner(number)]];
            replace(board, other, number, form, label);
        }
        let name = &mut names[rank];
        put(board, name, 0, own, label);
        return true;
    }
    false
}

/// La première façon plus courte d'écrire cette étiquette qui convient et ne touche rien. Un nom déjà court ne cède pas.
fn shorter_than(
    board: &mut Board,
    name: &Name,
    number: usize,
    suits: impl Fn(&Label) -> bool,
) -> Option<(usize, Label)> {
    let seat = name.seat.filter(|_| name.is_long())?;
    let old = board.label(number).clone();
    let at = name.placed.iter().position(|placed| placed.number == number)?;
    // Jamais plus court que vu de plus loin.
    let before = at.checked_sub(1).map(|before| name.placed[before].form);
    let body = board.body(name.device);
    for rank in name.placed[at].form + 1..=before.unwrap_or(usize::MAX - 1) {
        let form = name.form(rank)?;
        let label = Label {
            until: old.until,
            ..name.label(&body, seat, form, &form.alone, old.from)
        };
        if suits(&label) && fits(board, &label, name) {
            return Some((rank, label));
        }
    }
    None
}

/// Remplace une étiquette posée par une plus courte.
fn replace(board: &mut Board, name: &mut Name, number: usize, form: usize, mut label: Label) {
    let Some(rank) = name.placed.iter().position(|placed| placed.number == number) else {
        return;
    };
    let old = board.label(number).clone();
    board.end(number, old.from);
    let was = name.placed.remove(rank);
    // Vue de loin, elle valait aussi pour la suite : elle reprend à 55 %.
    if label.from < ADDRESSES_FROM && old.until > ADDRESSES_FROM {
        label.until = ADDRESSES_FROM;
        let near = Label {
            from: ADDRESSES_FROM,
            ..old
        };
        put(board, name, rank, was.form, near);
    }
    put(board, name, rank, form, label);
}

/// Vrai si une étiquette ne touche rien. Celle qui n'a aucune place libre de câbles en cache.
fn fits(board: &mut Board, label: &Label, name: &Name) -> bool {
    let zone = label.zone(label.from);
    !board.on_device(&zone, label.from, name.device)
        && !board.on_label(label, name.device)
        && (name.covers || !board.on_cable(&zone, label.from))
}

/// Pose une étiquette de cet équipement à ce rang parmi les siennes : celle d'avant s'arrête là où elle commence, et s'en va si
/// elles commencent ensemble.
fn put(board: &mut Board, name: &mut Name, rank: usize, form: usize, label: Label) {
    let mut at = rank;
    if let Some(before) = rank.checked_sub(1).and_then(|before| name.placed.get(before)) {
        board.end(before.number, label.from);
        if board.label(before.number).from >= label.from {
            at -= 1;
            name.placed.remove(at);
        }
    }
    let number = board.put(label, name.device);
    name.placed.insert(at, Placed { number, form });
}

/// Choisit la place de chaque nom, à 85 %. Les noms qui ont le moins de choix passent les premiers.
fn choose(document: &Document, names: &mut [Name], board: &mut Board) {
    let devices = document.devices();
    let mut cables = vec![0_usize; devices.len()];
    for link in document.links() {
        for end in [&link.a, &link.b] {
            if let Some(rank) = document.rank(&end.device) {
                cables[rank] += 1;
            }
        }
    }
    // Pour chaque nom, ce que chaque place toucherait : un équipement, ou tant de câbles.
    let mut free = Vec::with_capacity(names.len());
    let mut costs = Vec::with_capacity(names.len());
    for name in names.iter() {
        let cost = costs_at(
            board,
            name,
            &name.form,
            name.form.whole(DETAILS_FROM),
            DETAILS_FROM,
        );
        free.push(cost.iter().filter(|cost| **cost == Some(0)).count());
        costs.push(cost);
    }
    let mut order: Vec<usize> = (0..names.len()).collect();
    order.sort_by_key(|rank| (free[*rank], Reverse(cables[names[*rank].device]), *rank));

    let mut bare = vec![false; names.len()];
    // De plus en plus près, pour ceux qui ne tiennent nulle part à 85 %.
    for zoom in STEPS.into_iter().filter(|zoom| *zoom >= DETAILS_FROM) {
        for rank in &order {
            let name = &mut names[*rank];
            if name.seat.is_some() || !board.has_time() {
                continue;
            }
            let body = board.body(name.device);
            let known = if zoom == DETAILS_FROM {
                costs[*rank]
            } else {
                costs_at(board, name, &name.form, name.form.whole(zoom), zoom)
            };
            // À égalité, une place libre aussi à 55 % : le nom et l'adresse s'y écrivent dès leur niveau.
            let early = costs_at(
                board,
                name,
                &name.form,
                name.form.whole(ADDRESSES_FROM),
                ADDRESSES_FROM,
            );
            let mut choices: Vec<(usize, bool, Seat)> = known
                .into_iter()
                .zip(early)
                .zip(name.seats)
                .filter_map(|((cost, early), seat)| Some((cost?, early != Some(0), *seat)))
                .collect();
            // Le tri garde l'ordre des places quand elles se valent.
            choices.sort_by_key(|(cost, late, _)| (*cost, *late));
            let choice = choices.into_iter().find_map(|(cost, _, seat)| {
                let label = name.label(&body, seat, &name.form, name.form.whole(zoom), zoom);
                (!board.on_label(&label, name.device)).then_some((cost, seat, label))
            });
            if let Some((cost, seat, label)) = choice {
                board.put(label, name.device);
                name.seat = Some(seat);
                name.covers = cost > 0;
            }
        }
        shorten(names, &order, &mut bare, board, zoom);
    }
}

/// Choisit la place, à ce zoom, des noms qui n'en ont pas avec leur adresse : seuls, sur deux lignes, sinon coupés. Cacher un
/// câble vient en dernier. `bare` : les noms posés aussi sans leur adresse, car aucun ne se coupe pour celle d'un voisin.
fn shorten(names: &mut [Name], order: &[usize], bare: &mut [bool], board: &mut Board, zoom: f64) {
    let waits = |name: &Name| name.seat.is_none() && !name.is_empty();
    if !names.iter().any(waits) {
        return;
    }
    for (name, is_bare) in names.iter().zip(bare.iter_mut()) {
        if let Some(seat) = name.seat.filter(|_| !*is_bare && !name.is_empty()) {
            let body = board.body(name.device);
            board.put(
                name.label(&body, seat, &name.form, &name.form.alone, zoom),
                name.device,
            );
            *is_bare = true;
        }
    }
    for rank in order {
        let name = &names[*rank];
        if !waits(name) || !board.has_time() {
            continue;
        }
        if let Some((form, seat, covers)) = short_seat(board, name, zoom) {
            let body = board.body(name.device);
            let form = name.form(form).unwrap_or(&name.form);
            board.put(name.label(&body, seat, form, &form.alone, zoom), name.device);
            let name = &mut names[*rank];
            (name.seat, name.covers) = (Some(seat), covers);
            bare[*rank] = true;
        }
    }
}

/// La façon la plus complète d'écrire ce nom sans toucher à rien, sa place, et si elle cache un câble.
fn short_seat(board: &mut Board, name: &Name, zoom: f64) -> Option<(usize, Seat, bool)> {
    let body = board.body(name.device);
    for covers in [false, true] {
        for rank in 0.. {
            let Some(form) = name.form(rank) else { break };
            let costs = costs_at(board, name, form, &form.alone, zoom);
            let mut best: Option<((bool, usize, usize), Seat)> = None;
            for (cost, seat) in costs.into_iter().zip(name.seats) {
                let Some(cost) = cost.filter(|cost| covers || *cost == 0) else {
                    continue;
                };
                let label = name.label(&body, *seat, form, &form.alone, zoom);
                // La même étiquette est aussi là sans son adresse, si elle a un nom.
                let is_doubled = |other: &Label| other.lines.len() > 1 && says_address(&other.lines);
                if board.on_label_but(&label, name.device, is_doubled) {
                    continue;
                }
                // De la place pour son adresse, sans prendre celle d'un voisin ; puis de quoi se compléter au plus tôt.
                let mut has_room = |form: &Form, zoom: f64| {
                    let label = name.label(&body, *seat, form, form.whole(zoom), zoom);
                    let zone = label.zone(zoom);
                    !board.on_device(&zone, zoom, name.device)
                        && (covers || !board.on_cable(&zone, zoom))
                        && !board.on_label(&label, name.device)
                };
                let is_tight = !has_room(form, zoom);
                let mut steps = STEPS.into_iter().filter(|step| *step > zoom);
                let later = steps.position(|step| has_room(&name.form, step));
                let key = (is_tight, cost, later.unwrap_or(STEPS.len()));
                if best.is_none_or(|(other, _)| key < other) {
                    best = Some((key, *seat));
                }
            }
            if let Some((_, seat)) = best {
                return Some((rank, seat, covers));
            }
        }
    }
    None
}

/// Vrai si ces lignes finissent par une adresse.
fn says_address(lines: &[Line]) -> bool {
    lines.last().is_some_and(|line| line.face() == Face::Mono)
}

/// Pour chaque place, combien de câbles ces lignes cacheraient ; `None` si elles toucheraient un équipement.
fn costs_at(
    board: &mut Board,
    name: &Name,
    form: &Form,
    lines: &Arc<[Line]>,
    zoom: f64,
) -> [Option<usize>; 8] {
    let body = board.body(name.device);
    let zones = name
        .seats
        .map(|seat| name.label(&body, seat, form, lines, zoom).zone(zoom));
    let all = zones.iter().fold(body, |all, zone| all.union(zone));
    let around = board.around(&all, zoom, name.device);
    zones.map(|zone| around.cables(&zone))
}
