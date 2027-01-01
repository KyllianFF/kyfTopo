//! Les zones et les notes d'un schéma de kyfRev.
//!
//! Une zone ou un texte n'est repris qu'avec sa place. Les flèches, les formes et les images n'ont pas encore d'écran : elles restent dans le
//! fichier de kyfRev, et [`super::unread`] les compte.

use super::details::{self, Words};
use super::labels::Losses;
use super::pages::{Plan, is_named};
use super::raw::{List, Loose, Raw, RawDrawn, RawWaypoint};
use super::{Omission, Report, bounded, interface_id, round};
use kyf_model::{
    Area, AreaKind, AreaShape, Color, Extent, MAX_ANGLE, MAX_AREA_NAME, MAX_COORDINATE, MAX_NOTE, Note,
    NoteKind, ObjectId, Position,
};
use std::collections::HashSet;

/// Les zones et les notes reprises, dans l'ordre du fichier.
#[derive(Default)]
pub struct Drawn {
    pub areas: Vec<bool>,
    pub notes: Vec<bool>,
}

type Listed = Loose<List<Loose<RawDrawn>>>;

/// Combien d'objets a cette liste. Illisible, elle compte pour un.
pub fn count(list: &Listed) -> usize {
    match list {
        Loose::Missing => 0,
        Loose::Wrong => 1,
        Loose::Read(list) => list.total,
    }
}

/// Lit les zones et les notes, avec le rang de leur page. `ids` : les identifiants déjà pris ; celui qui s'y trouve est remplacé, car rien ne
/// cite une zone ni une note.
pub fn read(
    raw: &mut Raw,
    plan: &Plan,
    ids: &mut HashSet<ObjectId>,
    reports: &mut [Report],
    apart: &mut Report,
    areas: &mut Vec<(usize, Area)>,
    notes: &mut Vec<(usize, Note)>,
) -> Drawn {
    let mut reader = Reader {
        plan,
        ids,
        reports,
        next: 0,
    };
    let mut wrong = false;
    let list = std::mem::take(&mut raw.groupes).take(&mut wrong);
    let mut drawn = Drawn::default();
    for raw in list.unwrap_or_default().items {
        let area = reader.place(raw, "zone-", area);
        drawn.areas.push(area.is_some());
        areas.extend(area);
    }
    apart.add(Omission::LabelDetails, usize::from(wrong));
    let mut wrong = false;
    let list = std::mem::take(&mut raw.annotations).take(&mut wrong);
    for raw in list.unwrap_or_default().items {
        let note = reader.place(raw, "note-", note);
        drawn.notes.push(note.is_some());
        notes.extend(note);
    }
    apart.add(Omission::LabelDetails, usize::from(wrong));
    drawn
}

struct Reader<'r> {
    plan: &'r Plan,
    ids: &'r mut HashSet<ObjectId>,
    reports: &'r mut [Report],
    next: usize,
}

impl Reader<'_> {
    /// Lit un objet et lui donne un identifiant. Rien ne s'en dit s'il est laissé.
    fn place<T>(
        &mut self,
        raw: Loose<RawDrawn>,
        start: &str,
        read: impl FnOnce(RawDrawn, &mut Losses) -> Option<(T, fn(&mut T) -> &mut ObjectId)>,
    ) -> Option<(usize, T)> {
        let Loose::Read(mut raw) = raw else { return None };
        let page = std::mem::take(&mut raw.page).take(&mut false);
        let id = std::mem::take(&mut raw.id).take(&mut false);
        let mut losses = Losses::default();
        let (mut made, slot) = read(raw, &mut losses)?;
        let id = id
            .and_then(|id| interface_id(&id))
            .filter(|id| !self.ids.contains(id));
        let id = id.unwrap_or_else(|| details::fresh(start, self.ids, &mut self.next));
        self.ids.insert(id.clone());
        *slot(&mut made) = id;
        // Comme dans kyfRev, ce qui n'a pas de page connue est sur la première.
        let rank = page.as_deref().and_then(|page| self.plan.page(page));
        let is_stray = rank.is_none() && is_named(page.as_deref());
        let rank = rank.unwrap_or(0);
        let report = self.reports.get_mut(rank)?;
        report.add_losses(losses);
        report.add(Omission::StrayObjects, usize::from(is_stray));
        Some((rank, made))
    }
}

/// Un point entier, dans le plan.
fn corner(position: Loose<RawWaypoint>) -> Option<Position> {
    let Loose::Read(RawWaypoint {
        x: Loose::Read(x),
        y: Loose::Read(y),
    }) = position
    else {
        return None;
    };
    let is_within = [x, y].iter().all(|value| value.abs() <= MAX_COORDINATE);
    is_within.then(|| Position {
        x: round(x, 1e6),
        y: round(y, 1e6),
    })
}

/// Une taille entière. `wrong` passe à vrai si elle est là sans convenir.
fn extent(raw: &RawDrawn, wrong: &mut bool) -> Option<Extent> {
    let sides = [raw.largeur, raw.hauteur].map(|side| side.take(wrong));
    let [Some(width), Some(height)] = sides else {
        *wrong |= sides.iter().any(Option::is_some);
        return None;
    };
    let size = Extent {
        width: round(width, 1e6),
        height: round(height, 1e6),
    };
    *wrong |= !size.is_valid();
    size.is_valid().then_some(size)
}

fn color(text: Loose<Box<str>>, losses: &mut Losses) -> Option<Color> {
    let text = text.take(&mut losses.wrong)?;
    let color = Color::parse(&text);
    losses.wrong |= color.is_none() && !text.is_empty();
    color
}

type Slot<T> = fn(&mut T) -> &mut ObjectId;

/// Une zone : il lui faut sa place et sa taille.
fn area(raw: RawDrawn, losses: &mut Losses) -> Option<(Area, Slot<Area>)> {
    let size = extent(&raw, &mut losses.wrong)?;
    let corner = corner(raw.position)?;
    let center = Position {
        x: corner.x + size.width / 2.0,
        y: corner.y + size.height / 2.0,
    };
    if center.x.abs().max(center.y.abs()) > MAX_COORDINATE {
        return None;
    }
    let kinds = [
        ("zone", AreaKind::Zone),
        ("site", AreaKind::Site),
        ("batiment", AreaKind::Building),
        ("salle", AreaKind::Room),
        ("groupe", AreaKind::Group),
    ];
    let shapes = [
        ("rectangle", AreaShape::Rectangle),
        ("arrondi", AreaShape::Rounded),
        ("arrondie", AreaShape::Rounded),
    ];
    let Words(name) = raw.nom.take(&mut losses.wrong).unwrap_or(Words("".into()));
    let made = Area {
        kind: losses.read_word(raw.genre, &kinds).unwrap_or_default(),
        shape: losses.read_word(raw.forme, &shapes).unwrap_or_default(),
        name: losses.line(&name, MAX_AREA_NAME),
        color: color(raw.couleur, losses),
        locked: raw.verrou.take(&mut losses.wrong) == Some(true),
        ..Area::new(ObjectId::new("zone"), center, size)
    };
    Some((made, |area| &mut area.id))
}

/// Un texte ou une note : il lui faut sa place et des mots.
fn note(raw: RawDrawn, losses: &mut Losses) -> Option<(Note, Slot<Note>)> {
    // Une note de kyfRev ne dit pas toujours sa forme.
    let form = raw.forme.as_ref().take(&mut losses.wrong);
    let kind = match form.map_or("", |form| form.trim()) {
        "texte" => NoteKind::Text,
        "" | "note" => NoteKind::Note,
        "info" => NoteKind::Info,
        "attention" => NoteKind::Warning,
        "routage" => NoteKind::Routing,
        _ => return None,
    };
    let corner = corner(raw.position)?;
    let size = extent(&raw, &mut losses.wrong);
    let text = losses.long(raw.texte, MAX_NOTE);
    if text.is_empty() {
        return None;
    }
    let angle = raw.angle.take(&mut losses.wrong);
    let made = Note {
        size,
        angle: round(bounded(angle.unwrap_or(0.0), MAX_ANGLE, &mut losses.wrong), 100.0),
        color: color(raw.couleur, losses),
        ..Note::new(ObjectId::new("note"), kind, text, corner)
    };
    Some((made, |note| &mut note.id))
}
