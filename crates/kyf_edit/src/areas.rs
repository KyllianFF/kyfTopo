//! Les zones : en poser, les régler, et ce qu'elles emportent.

use crate::arrange::Arrange;
use crate::{Counted, Ids, Refusal, Report, Transaction, add, shift};
use kyf_model::{
    Area, AreaKind, AreaShape, Change, Color, Document, Extent, MAX_AREA_NAME, MAX_SIDE, NOTE_WIDTH, Note,
    ObjectId, Patch, Position, one_line,
};
use std::collections::HashSet;

/// Plus petit côté d'une zone que l'on trace. Un fichier peut en avoir de plus petites : elles restent telles quelles.
pub const SMALLEST_AREA: f64 = 40.0;

/// Ce qui est voulu d'une zone. La déplacer, la copier et la retirer se demandent comme pour un équipement.
#[derive(Clone, Debug, PartialEq)]
pub enum AreaCommand {
    /// Pose une zone, au-dessus des autres.
    Add {
        /// Ce qu'elle est.
        kind: AreaKind,
        /// Sa forme.
        shape: AreaShape,
        /// Son nom, qui peut être vide.
        name: String,
        /// Son centre. Hors du plan, il est ramené au bord.
        at: Position,
        /// Sa taille. Trop petite ou trop grande, elle est ramenée à ses bornes : voir [`SMALLEST_AREA`].
        size: Extent,
    },
    /// Change la taille d'une zone, et sa place avec. Rien de ce qu'elle contient ne bouge. Verrouillée, elle ne change pas.
    Place {
        /// La zone.
        area: ObjectId,
        /// Son centre.
        at: Position,
        /// Sa taille.
        size: Extent,
    },
    /// Règle des zones, même verrouillées : le verrou ne tient que leur place.
    Set {
        /// Les objets choisis. Ce qui n'est pas une zone ne change pas.
        objects: Vec<ObjectId>,
        /// Le réglage.
        setting: AreaSetting,
    },
    /// Change le nom d'une zone. Il est mis sur une ligne ; vide, elle n'a plus de titre.
    Rename {
        /// La zone.
        area: ObjectId,
        /// Le nom voulu.
        name: String,
    },
}

/// Un réglage d'une zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AreaSetting {
    /// Ce qu'elle est. Son nom et la couleur qu'on lui a donnée restent.
    Kind(AreaKind),
    /// Sa forme.
    Shape(AreaShape),
    /// Sa couleur ; `None` : celle de sa sorte.
    Color(Option<Color>),
    /// Vrai : elle ne se déplace ni ne se supprime plus.
    Locked(bool),
}

/// Ce que contiennent ces zones : tout ce dont le centre est dedans, verrouillé ou non, sans elles. Une zone n'en contient pas une plus
/// grande, même de même centre : une salle n'emporte pas son site. Un objet qui n'est pas une zone ne contient rien. À demander à la page regardée : voir [`Document::on_page`].
pub fn inside(document: &Document, objects: &[ObjectId]) -> Vec<ObjectId> {
    let own: HashSet<&ObjectId> = objects.iter().collect();
    let areas = document.areas().iter();
    let areas: Vec<&Area> = areas.filter(|area| own.contains(&area.id)).collect();
    if areas.is_empty() {
        return Vec::new();
    }
    let devices = document.devices().iter().map(|one| (&one.id, one.position, 0.0));
    let others = document.areas().iter();
    let others = others.map(|one| (&one.id, one.position, surface(one)));
    let notes = document.notes().iter().map(|one| (&one.id, middle(one), 0.0));
    let all = devices.chain(others).chain(notes);
    let held = all.filter(|(id, place, own_surface)| {
        let holds = |area: &&Area| surface(area) > *own_surface && area.holds(*place);
        !own.contains(id) && areas.iter().any(holds)
    });
    held.map(|(id, ..)| id.clone()).collect()
}

/// Combien d'équipements contient chaque zone, dans l'ordre du document : le même compte que [`inside`], pour toutes d'un coup, sans
/// parcourir les équipements à chaque zone.
pub fn held(document: &Document) -> Vec<usize> {
    let areas = document.areas();
    if areas.is_empty() {
        return Vec::new();
    }
    let mut devices: Vec<Position> = document.devices().iter().map(|one| one.position).collect();
    devices.sort_by(|one, other| one.x.total_cmp(&other.x));
    let mut heights: Vec<f64> = devices.iter().map(|one| one.y).collect();
    heights.sort_by(f64::total_cmp);
    // Ce qui est avant la gauche d'une zone se retire de ce qui est avant sa droite.
    let mut edges = Vec::with_capacity(2 * areas.len());
    let mut rows = Vec::with_capacity(areas.len());
    for (rank, area) in areas.iter().enumerate() {
        let (at, half) = (area.position, area.size.width / 2.0);
        edges.push((devices.partition_point(|one| one.x - at.x < -half), rank, false));
        edges.push((devices.partition_point(|one| one.x - at.x <= half), rank, true));
        let half = area.size.height / 2.0;
        let above = heights.partition_point(|y| y - at.y < -half);
        rows.push((above, heights.partition_point(|y| y - at.y <= half)));
    }
    edges.sort_unstable();
    // Les équipements déjà passés, comptés par hauteur : un arbre de Fenwick.
    let mut tree = vec![0_usize; heights.len() + 1];
    let before = |tree: &[usize], mut row: usize| {
        let mut sum = 0;
        while row > 0 {
            sum += tree[row];
            row &= row - 1;
        }
        sum
    };
    let (mut passed, mut counts) = (0, vec![0; areas.len()]);
    for (edge, rank, is_right) in edges {
        while passed < edge {
            let mut row = heights.partition_point(|y| *y < devices[passed].y) + 1;
            while row < tree.len() {
                tree[row] += 1;
                row += row.isolate_lowest_one();
            }
            passed += 1;
        }
        let (above, below) = rows[rank];
        let found = before(&tree, below) - before(&tree, above);
        // La gauche d'une zone passe toujours avant sa droite.
        counts[rank] = if is_right { found - counts[rank] } else { found };
    }
    counts
}

/// La taille d'une note qui n'en dit pas, à peu près : une ligne.
const NOTE: Extent = Extent {
    width: NOTE_WIDTH,
    height: 34.0,
};

/// Le centre d'une note ; le milieu d'une flèche.
pub(crate) fn middle(note: &Note) -> Position {
    let size = note.size.unwrap_or(NOTE);
    let end = note.tip.unwrap_or(Position {
        x: note.position.x + size.width,
        y: note.position.y + size.height,
    });
    Position {
        x: f64::midpoint(note.position.x, end.x),
        y: f64::midpoint(note.position.y, end.y),
    }
}

pub(crate) fn plan(
    document: &Document,
    command: &AreaCommand,
    ids: &mut Ids,
) -> Result<Transaction, Refusal> {
    match command {
        AreaCommand::Add {
            kind,
            shape,
            name,
            at,
            size,
        } => {
            shift::readable(*at)?;
            let least = Extent {
                width: SMALLEST_AREA,
                height: SMALLEST_AREA,
            };
            let (name, size) = (named(name)?, bounded(*size, least)?);
            add::room(document, &[(Counted::Areas, 1)])?;
            let area = Area {
                kind: *kind,
                shape: *shape,
                name,
                ..Area::new(
                    ids.draw("z", &mut Ids::taken(document)),
                    shift::place(Position::default(), *at),
                    size,
                )
            };
            Ok(Transaction {
                report: Report {
                    drawn: vec![area.id.clone()],
                    ..Report::default()
                },
                patch: Patch {
                    areas: add::after(document.areas().len(), vec![area]),
                    ..Patch::default()
                },
            })
        }
        AreaCommand::Place { area, at, size } => {
            shift::readable(*at)?;
            let (rank, before) = find(document, area)?;
            let size = bounded(*size, before.size)?;
            if before.locked {
                return Ok(Transaction::default());
            }
            let after = Area {
                position: shift::place(Position::default(), *at),
                size,
                ..before.clone()
            };
            Ok(changed(rank, before, after))
        }
        AreaCommand::Rename { area, name } => {
            let (rank, before) = find(document, area)?;
            let name = named(name)?;
            if name == one_line(&before.name) {
                return Ok(Transaction::default());
            }
            let mut done = changed(
                rank,
                before,
                Area {
                    name: name.clone(),
                    ..before.clone()
                },
            );
            done.report.renamed = Some(name);
            Ok(done)
        }
        AreaCommand::Set { objects, setting } => {
            let chosen = crate::chosen(document, objects)?;
            let areas = document.areas().iter().enumerate();
            let areas = areas.filter(|(_, area)| chosen.contains(&area.id));
            let areas = areas.filter_map(|(rank, before)| {
                let mut after = before.clone();
                match setting {
                    AreaSetting::Kind(kind) => after.kind = *kind,
                    AreaSetting::Shape(shape) => after.shape = *shape,
                    AreaSetting::Color(color) => after.color = *color,
                    AreaSetting::Locked(is_locked) => after.locked = *is_locked,
                }
                (after != *before).then(|| Change::replaced(rank, before.clone(), after))
            });
            Ok(only(areas.collect()))
        }
    }
}

fn only(areas: Vec<Change<Area>>) -> Transaction {
    Transaction {
        patch: Patch {
            areas,
            ..Patch::default()
        },
        ..Transaction::default()
    }
}

fn changed(rank: usize, before: &Area, after: Area) -> Transaction {
    if after == *before {
        return Transaction::default();
    }
    only(vec![Change::replaced(rank, before.clone(), after)])
}

fn named(name: &str) -> Result<String, Refusal> {
    let name = one_line(name);
    if name.chars().nth(MAX_AREA_NAME).is_some() {
        return Err(Refusal::AreaNameTooLong);
    }
    Ok(name)
}

/// La taille ramenée à ses bornes, au millionième, comme une place. Un côté de `before` reste tel quel s'il ne change pas, et garde le droit
/// d'être aussi petit qu'il est.
fn bounded(size: Extent, before: Extent) -> Result<Extent, Refusal> {
    if !(size.width.is_finite() && size.height.is_finite()) {
        return Err(Refusal::InvalidShift);
    }
    let side = |side: f64, before: f64| {
        let least = SMALLEST_AREA.min(before);
        let rounded = (side.clamp(least, MAX_SIDE) * 1e6).round() / 1e6;
        if (rounded - before).abs() < 1e-6 {
            before
        } else {
            rounded
        }
    };
    Ok(Extent {
        width: side(size.width, before.width),
        height: side(size.height, before.height),
    })
}

fn find<'a>(document: &'a Document, id: &ObjectId) -> Result<(usize, &'a Area), Refusal> {
    let mut areas = document.areas().iter().enumerate();
    let found = areas.find(|(_, area)| area.id == *id);
    found.ok_or_else(|| Refusal::UnknownObject(id.clone()))
}

/// Les deux bords d'une zone, et son milieu, dans un sens.
#[derive(Clone, Copy)]
struct Span {
    middle: f64,
    half: f64,
}

/// Un rectangle par ses deux sens.
type Spans = [Span; 2];

fn spans(area: &Area) -> Spans {
    [
        Span {
            middle: area.position.x,
            half: area.size.width / 2.0,
        },
        Span {
            middle: area.position.y,
            half: area.size.height / 2.0,
        },
    ]
}

/// Aligne des zones par leur milieu, ou les espace à vides égaux. Chacune emporte son contenu. `None` s'il n'y a pas que des zones et des
/// câbles : ce sont alors les équipements qui se rangent.
pub(crate) fn arrange(
    document: &Document,
    chosen: &HashSet<&ObjectId>,
    how: Arrange,
) -> Result<Option<Transaction>, Refusal> {
    if chosen.iter().any(|id| document.rank(id).is_some()) {
        return Ok(None);
    }
    let areas = document.areas().iter();
    let mut areas: Vec<&Area> = areas.filter(|area| chosen.contains(&area.id)).collect();
    if areas.len() < how.least() {
        return Ok(None);
    }
    let extent = |axis: usize| {
        let (low, high) = areas
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), area| {
                let at = spans(area)[axis].middle;
                (low.min(at), high.max(at))
            });
        high - low
    };
    let axis = match how {
        Arrange::Column => 0,
        Arrange::Row => 1,
        Arrange::Spread => usize::from(extent(0) < extent(1)),
    };
    areas.sort_by(|one, other| {
        let by = |axis: usize| spans(one)[axis].middle.total_cmp(&spans(other)[axis].middle);
        by(axis).then(by(1 - axis))
    });
    let to = if how == Arrange::Spread {
        spread(&areas, axis)?
    } else {
        aligned(&areas, axis, how)?
    };
    let before: Vec<Spans> = areas.iter().map(|area| spans(area)).collect();
    let after: Vec<Spans> = before
        .iter()
        .zip(&to)
        .map(|(own, to)| moved(*own, axis, *to))
        .collect();
    for (rank, one) in after.iter().enumerate() {
        for (other, next) in after.iter().enumerate().skip(rank + 1) {
            if touch(one, next) && !touch(&before[rank], &before[other]) {
                return Err(Refusal::Touching {
                    devices: [areas[rank].name.clone(), areas[other].name.clone()],
                });
            }
        }
    }
    Ok(Some(carried(document, &areas, axis, &to)))
}

fn moved(mut own: Spans, axis: usize, to: f64) -> Spans {
    own[axis].middle = to;
    own
}

fn touch(one: &Spans, other: &Spans) -> bool {
    let near = |(one, other): (&Span, &Span)| (one.middle - other.middle).abs() < one.half + other.half;
    one.iter().zip(other).all(near)
}

/// Toutes sur la même ligne : celle du milieu, ou celle qui est verrouillée.
fn aligned(areas: &[&Area], axis: usize, how: Arrange) -> Result<Vec<f64>, Refusal> {
    let locked: Vec<&&Area> = areas.iter().filter(|area| area.locked).collect();
    let of = |area: &Area| spans(area)[axis].middle;
    let to = match locked.first() {
        Some(first) if locked.iter().any(|one| of(one) != of(first)) => {
            return Err(Refusal::LockedApart {
                how,
                devices: locked.iter().map(|one| one.name.clone()).collect(),
            });
        }
        Some(first) => of(first),
        None => areas.get((areas.len() - 1) / 2).map_or(0.0, |area| of(area)),
    };
    Ok(vec![to; areas.len()])
}

/// Autant de vide entre deux voisines. Les deux du bout ne bougent pas.
fn spread(areas: &[&Area], axis: usize) -> Result<Vec<f64>, Refusal> {
    let all: Vec<Span> = areas.iter().map(|area| spans(area)[axis]).collect();
    let mut to: Vec<f64> = all.iter().map(|own| own.middle).collect();
    let [first, inner @ .., last] = &*all else {
        return Ok(to);
    };
    let free = (last.middle - last.half) - (first.middle + first.half);
    let taken: f64 = inner.iter().map(|own| 2.0 * own.half).sum();
    let gap = (free - taken) / (inner.len() + 1) as f64;
    let mut edge = first.middle + first.half;
    for (own, to) in inner.iter().zip(to.iter_mut().skip(1)) {
        edge += gap;
        *to = ((edge + own.half) * 1e6).round() / 1e6 + 0.0;
        edge += 2.0 * own.half;
    }
    let held = areas.iter().zip(&to).zip(&all);
    let held = held.filter(|((area, to), own)| area.locked && own.middle != **to);
    let held: Vec<String> = held.map(|((area, _), _)| area.name.clone()).collect();
    if held.is_empty() {
        Ok(to)
    } else {
        Err(Refusal::LockedBetween { devices: held })
    }
}

/// Chaque zone à sa nouvelle place dans ce sens, avec ce qu'elle contient. Dans deux à la fois, un objet suit la plus petite.
fn carried(document: &Document, areas: &[&Area], axis: usize, to: &[f64]) -> Transaction {
    let mut all: Vec<(&Area, f64)> = areas
        .iter()
        .zip(to)
        .map(|(area, to)| (*area, to - spans(area)[axis].middle))
        .collect();
    all.sort_by(|(one, _), (other, _)| surface(one).total_cmp(&surface(other)));
    let chosen: HashSet<&ObjectId> = all.iter().map(|(area, _)| &area.id).collect();
    let mut seen: HashSet<ObjectId> = HashSet::new();
    let mut patch = Patch::default();
    for (area, by) in all {
        let held = inside(document, std::slice::from_ref(&area.id));
        let held = held.into_iter().filter(|id| !chosen.contains(id));
        let own: Vec<ObjectId> = held
            .chain([area.id.clone()])
            .filter(|id| seen.insert(id.clone()))
            .collect();
        if by == 0.0 {
            continue;
        }
        let by = match axis {
            0 => Position { x: by, y: 0.0 },
            _ => Position { x: 0.0, y: by },
        };
        let own: HashSet<&ObjectId> = own.iter().collect();
        // Un décalage lisible : il vient de deux places du plan.
        if let Ok(done) = shift::plan(document, &own, by) {
            patch.devices.extend(done.patch.devices);
            patch.links.extend(done.patch.links);
            patch.areas.extend(done.patch.areas);
            patch.notes.extend(done.patch.notes);
        }
    }
    Transaction {
        patch,
        ..Transaction::default()
    }
}

/// La surface d'une zone : la plus petite se prend d'abord, et se dessine au-dessus.
pub fn surface(area: &Area) -> f64 {
    area.size.width * area.size.height
}
