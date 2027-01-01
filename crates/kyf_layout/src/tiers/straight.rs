//! Redresser : mettre en ligne ce qui l'est presque.
//!
//! Les équipements dont les hauteurs se suivent à moins de [`NEAR`] prennent la même, celle du milieu d'entre eux ; de même pour les
//! colonnes. Deux lignes restent ensuite à cette distance au moins : le même plan, redressé encore, ne bouge plus.

use super::place::{Boxes, area, point};
use super::zones::Zones;
use super::{Foot, Held, Places, Scope, is_stopped};
use crate::Texts;
use crate::body::side;
use kyf_model::{Document, ObjectId};
use kyf_scene::Point;
use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::AtomicBool;

/// Un peu plus que la moitié d'un équipement : en dessous, l'écart se voit comme un défaut.
const NEAR: f64 = 32.0;
/// De quoi ne pas confondre un écart juste égal avec un plus petit.
const HAIR: f64 = 1e-3;
/// Écarter deux équipements peut en rapprocher d'autres : on recommence, quelques fois.
const ROUNDS: usize = 64;
/// Air entre deux dessins, puis le pas et la portée de la recherche d'une place.
const AIR: f64 = 2.0;
const STEP: f64 = 84.0;
const REACH: i32 = 24;

/// Ce qui se met en ligne.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Along {
    /// Les rangées et les colonnes.
    Both,
    /// Les rangées seules.
    Rows,
    /// Les colonnes seules.
    Columns,
}

/// Redresse un schéma, et rend la nouvelle place de ce qui bouge. Chacun va au plus près : l'ordre et la forme restent. Sans rien de
/// choisi, tout se redresse. Un équipement verrouillé garde sa place, et les autres s'alignent sur lui. `held` : ce que l'on laisse en
/// place aussi.
///
/// L'ordre du fichier ne compte pas : à la même place, c'est le nom puis l'identifiant qui départagent.
///
/// `document` n'a qu'une page : voir [`Document::on_page`]. `None` : `stop` est passé à vrai avant la fin.
pub fn straighten(
    document: &Document,
    chosen: &[ObjectId],
    held: &Held,
    along: Along,
    stop: &AtomicBool,
) -> Option<Places> {
    let scope = Scope::new(document, &Texts::default(), chosen, held);
    let mut places: Vec<Point> = document
        .devices()
        .iter()
        .map(|device| point(device.position))
        .collect();
    for _ in 0..ROUNDS {
        if is_stopped(stop) {
            return None;
        }
        let before = places.clone();
        if along != Along::Columns {
            align(&scope, &mut places, |at| at.y, |at, y| at.y = y);
        }
        if along != Along::Rows {
            align(&scope, &mut places, |at| at.x, |at, x| at.x = x);
        }
        part(&scope, &mut places, stop)?;
        if places == before {
            break;
        }
    }
    let mut places: Vec<Option<Point>> = places.into_iter().map(Some).collect();
    if !document.areas().is_empty() {
        Zones::new(&scope).part(&mut places, |rank| !scope.yields[rank], false, stop)?;
    }
    Some(scope.placed(&places))
}

/// Au millionième, comme à la lecture d'un fichier.
fn exact(place: f64) -> f64 {
    (place * 1e6).round() / 1e6
}

/// Met en ligne, dans un sens.
fn align(scope: &Scope, places: &mut [Point], own: fn(&Point) -> f64, set: fn(&mut Point, f64)) {
    let chosen = (0..places.len()).filter(|rank| scope.chosen[*rank]);
    let (moving, held): (Vec<usize>, Vec<usize>) = chosen.partition(|rank| scope.moves(*rank));
    let mut fixed: Vec<f64> = held.iter().map(|rank| own(&places[*rank])).collect();
    fixed.sort_by(f64::total_cmp);
    let mut free: Vec<(f64, usize)> = Vec::new();
    for rank in moving {
        let place = own(&places[rank]);
        // Le verrouillé le plus proche l'emporte.
        let after = fixed.partition_point(|fixed| *fixed < place);
        let around = [after.checked_sub(1), Some(after)];
        let around = around.into_iter().filter_map(|at| fixed.get(at?).copied());
        let nearest = around.min_by(|a, b| (a - place).abs().total_cmp(&(b - place).abs()));
        match nearest.filter(|fixed| (fixed - place).abs() < NEAR - HAIR) {
            Some(fixed) => set(&mut places[rank], fixed),
            None => free.push((place, rank)),
        }
    }
    free.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut lines: Vec<&[(f64, usize)]> = Vec::new();
    let mut from = 0;
    for at in 1..=free.len() {
        if free.get(at).is_none_or(|one| one.0 - free[from].0 >= NEAR - HAIR) {
            lines.push(&free[from..at]);
            from = at;
        }
    }
    // Entre deux verrouillés, les lignes s'écartent sans se croiser.
    let between = |line: &[(f64, usize)]| fixed.partition_point(|fixed| *fixed < line[0].0);
    let mut first = 0;
    for run in lines.chunk_by(|a, b| between(a) == between(b)) {
        let after = between(run[0]);
        let low = after.checked_sub(1).and_then(|at| fixed.get(at));
        let low = low.map_or(f64::NEG_INFINITY, |fixed| fixed + NEAR);
        let high = fixed.get(after).map_or(f64::INFINITY, |fixed| fixed - NEAR);
        for (line, place) in run.iter().zip(spread(run, low, high)) {
            for (_, rank) in *line {
                set(&mut places[*rank], exact(place));
            }
        }
        first += run.len();
    }
    debug_assert_eq!(first, lines.len());
}

/// La place de chaque ligne : celle de son équipement du milieu, sauf s'il faut l'écarter d'une voisine.
fn spread(lines: &[&[(f64, usize)]], low: f64, high: f64) -> Vec<f64> {
    let mut blocks: Vec<(f64, f64, usize)> = Vec::new();
    for (rank, line) in lines.iter().enumerate() {
        let want = line[(line.len() - 1) / 2].0 - rank as f64 * NEAR;
        let weight = line.len() as f64;
        let mut block = (want * weight, weight, 1);
        while let Some((sum, weight, count)) = blocks.last().copied() {
            if sum / weight <= block.0 / block.1 {
                break;
            }
            block = (sum + block.0, weight + block.1, count + block.2);
            blocks.pop();
        }
        blocks.push(block);
    }
    let last = (lines.len() - 1) as f64 * NEAR;
    let places = blocks
        .into_iter()
        .flat_map(|(sum, weight, count)| std::iter::repeat_n(sum / weight, count));
    places
        .enumerate()
        .map(|(rank, place)| place.min(high - last).max(low) + rank as f64 * NEAR)
        .collect()
}

/// Écarte les équipements posés l'un sur l'autre : le plus haut, puis le plus à gauche, reste, et les autres vont à la place libre la plus
/// proche. `None` : `stop` est passé à vrai.
fn part(scope: &Scope, places: &mut [Point], stop: &AtomicBool) -> Option<()> {
    let foot = |rank: usize| {
        let half = side(scope.device(rank).size) / 2.0;
        Foot {
            left: half,
            right: half,
            top: half,
            bottom: half,
        }
    };
    let mut taken = Boxes::default();
    for rank in (0..places.len()).filter(|rank| !scope.moves(*rank)) {
        taken.add(area(foot(rank), places[rank], 0.0));
    }
    let mut moving: Vec<usize> = (0..places.len()).filter(|rank| scope.moves(*rank)).collect();
    moving.sort_by(|a, b| {
        let (one, other) = (&places[*a], &places[*b]);
        let named = |rank: usize| (&scope.device(rank).name, &scope.device(rank).id);
        let by_place = one.y.total_cmp(&other.y).then(one.x.total_cmp(&other.x));
        by_place.then_with(|| named(*a).cmp(&named(*b)))
    });
    let mut waiting = Vec::new();
    for rank in moving {
        if taken.touches(&area(foot(rank), places[rank], AIR)) {
            waiting.push(rank);
        } else {
            taken.add(area(foot(rank), places[rank], 0.0));
        }
    }
    if waiting.is_empty() {
        return Some(());
    }
    let key = |place: f64| (place * 1e3).round() as i64;
    let chosen = || (0..places.len()).filter(|rank| scope.chosen[*rank]);
    let mut columns: BTreeSet<i64> = chosen().map(|rank| key(places[rank].x)).collect();
    let mut rows: BTreeSet<i64> = chosen().map(|rank| key(places[rank].y)).collect();
    // Sur une ligne déjà là, ou assez loin de toutes : sinon, l'alignement suivant l'y ramènerait.
    let is_clear = |lines: &BTreeSet<i64>, place: f64| {
        let (own, near) = (key(place), key(NEAR));
        lines.contains(&own) || lines.range(own - near + 1..own + near).next().is_none()
    };
    // Assez loin pour que tous y trouvent une place, même partis du même endroit : chacun en prend quatre, au plus.
    let reach = REACH + (places.len() as f64 * 4.0 / 3.0).sqrt().ceil() as i32;
    let mut steps: Vec<(i32, i32)> = (-reach..=reach)
        .flat_map(|x| (-reach..=reach).map(move |y| (x, y)))
        .filter(|(x, y)| x * x + y * y <= reach * reach)
        .collect();
    steps.sort_by_key(|(x, y)| (x * x + y * y, y.abs(), -x, -y));
    // Ce qui était pris le reste : ceux d'une même pile reprennent où le précédent s'est arrêté.
    let mut tried: HashMap<(i64, i64, i64), [usize; 2]> = HashMap::new();
    for rank in waiting {
        if is_stopped(stop) {
            return None;
        }
        let from = places[rank];
        let line = |from: f64, step: i32| exact(from + f64::from(step) * STEP);
        let clear = |lines: &BTreeSet<i64>, from: f64| -> Vec<bool> {
            (-reach..=reach)
                .map(|step| is_clear(lines, line(from, step)))
                .collect()
        };
        let (own_columns, own_rows) = (clear(&columns, from.x), clear(&rows, from.y));
        let at = |step: i32| (step + reach) as usize;
        let stack = (key(from.x), key(from.y), key(side(scope.device(rank).size)));
        let tried = tried.entry(stack).or_default();
        let spot = |since: usize, is_strict: bool| {
            (since..steps.len()).find(|step| {
                let (x, y) = steps[*step];
                (!is_strict || (own_columns[at(x)] && own_rows[at(y)]))
                    && !taken.touches(&area(
                        foot(rank),
                        Point::new(line(from.x, x), line(from.y, y)),
                        AIR,
                    ))
            })
        };
        let [clear, free] = tried;
        let mut found = spot(*clear, true);
        *clear = found.unwrap_or(steps.len());
        if found.is_none() {
            found = spot(*free, false);
            *free = found.unwrap_or(steps.len());
        }
        let Some(step) = found else {
            continue;
        };
        let (x, y) = steps[step];
        let at = Point::new(line(from.x, x), line(from.y, y));
        places[rank] = at;
        columns.insert(key(at.x));
        rows.insert(key(at.y));
        taken.add(area(foot(rank), at, 0.0));
    }
    Some(())
}
