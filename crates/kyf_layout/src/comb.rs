//! Les routes en peigne : entre deux rangées, le palier d'un câble est juste sous l'équipement du haut. Ceux d'une
//! rangée sont étagés, et les câbles qui arrivent au même endroit s'y posent côte à côte.

use crate::body::Body;
use crate::groups::Groups;
use crate::number::{compare, compare_words, round, sign};
use crate::trace::{Route, RouteShape};
use std::cmp::Ordering;
use std::collections::HashMap;

/// Sous un équipement, la place de son nom avant le premier palier ; puis l'écart entre deux paliers.
const UNDER_NAME: f64 = 72.0;
const LANDING_STEP: f64 = 14.0;
/// Hauteur que prennent les paliers d'une rangée, au plus.
const LANDINGS: f64 = 28.0;
/// Entre deux rangées plus proches que cela, un palier n'aurait pas sa place.
const CLOSE_ROWS: f64 = 110.0;
/// Un équipement est à côté du cœur, et non au-dessus, à partir de cette distance.
const ASIDE: f64 = 150.0;

/// Une paire d'équipements reliés.
struct Tie {
    /// Son rang dans la liste reçue.
    rank: usize,
    top: usize,
    bottom: usize,
    /// Vrai si le premier équipement de la paire est celui du haut.
    top_first: bool,
}

/// La route en peigne de chaque paire, du premier équipement au second ; `None` si elle n'a pas lieu d'être.
pub fn routes(pairs: &[(usize, usize)], bodies: &[Body], id: impl Fn(usize) -> String) -> Vec<Option<Route>> {
    let at = |device: usize| bodies[device].center;
    let mut aside = Vec::new();
    let mut stacked = Vec::new();
    for (rank, &(p, q)) in pairs.iter().enumerate() {
        let top_first = at(p).y < at(q).y;
        let (top, bottom) = if top_first { (p, q) } else { (q, p) };
        let tie = Tie {
            rank,
            top,
            bottom,
            top_first,
        };
        // Un serveur posé à côté du cœur, un peu au-dessus : son câble part à l'horizontale et descend sur lui.
        if bodies[bottom].category == "reseau"
            && !["reseau", "contexte"].contains(&bodies[top].category)
            && (at(top).x - at(bottom).x).abs() >= ASIDE
        {
            aside.push(tie);
        } else if (at(p).y - at(q).y).abs() >= CLOSE_ROWS {
            stacked.push(tie);
        }
    }
    let by_id = |a: usize, b: usize| compare_words(&id(a), &id(b));
    let by_x = |a: usize, b: usize| compare(at(a).x, at(b).x).then_with(|| by_id(a, b));
    let mut routes = vec![None; pairs.len()];

    // De côté. Au départ, le câble du cœur le plus lointain passe au-dessus. À l'arrivée, celui de l'équipement le
    // plus haut se pose le plus près du milieu du cœur, pour n'en couper aucun autre.
    let reach = |tie: &Tie| (at(tie.bottom).x - at(tie.top).x).abs();
    let starts = places(&aside, |tie| tie.top, |a, b| compare(reach(b), reach(a)));
    let side = |tie: &Tie| sign(at(tie.bottom).x - at(tie.top).x);
    let ends = places(
        &aside,
        |tie| (tie.bottom, side(tie) as i64),
        |a, b| compare(at(a.top).y, at(b.top).y).then_with(|| by_id(a.top, b.top)),
    );
    for (tie, ((start, count), (end, _))) in aside.iter().zip(starts.into_iter().zip(ends)) {
        let route = Route {
            start: round((start - (count - 1.0) / 2.0) * 10.0),
            end: -side(tie) * (8.0 + 7.0 * end),
            ..Route::plain(RouteShape::HorizontalL)
        };
        routes[tie.rank] = Some(if tie.top_first { route } else { route.reversed() });
    }

    // Les paliers : un par équipement du haut, étagés dans sa rangée. Zéro et moins zéro sont la même rangée.
    let mut landings: HashMap<usize, f64> = HashMap::new();
    let mut tops: Vec<usize> = stacked.iter().map(|tie| tie.top).collect();
    tops.sort_unstable();
    tops.dedup();
    let rows = Groups::new(tops.into_iter().map(|top| (round(at(top).y) as i64, top)));
    for row in rows.iter() {
        let mut row = row.to_vec();
        row.sort_by(|a, b| by_x(*a, *b));
        let step = if row.len() > 1 {
            LANDING_STEP.min(LANDINGS / (row.len() - 1) as f64)
        } else {
            0.0
        };
        for (place, top) in row.iter().enumerate() {
            landings.insert(*top, round(at(*top).y + UNDER_NAME + place as f64 * step));
        }
    }
    let ends = places(&stacked, |tie| tie.bottom, |a, b| by_x(a.top, b.top));
    for (tie, (end, count)) in stacked.iter().zip(ends) {
        let width = bodies[tie.bottom].extent.width();
        let step = if count > 1.0 {
            10f64.min((width - 8.0) / (count - 1.0))
        } else {
            0.0
        };
        let route = Route {
            end: round((end - (count - 1.0) / 2.0) * step),
            landing: landings.get(&tie.top).copied(),
            ..Route::plain(RouteShape::VerticalZ)
        };
        routes[tie.rank] = Some(if tie.top_first { route } else { route.reversed() });
    }
    routes
}

/// Les places possibles d'une paire dans un peigne déjà rangé, la meilleure d'abord : la sienne, puis avec son bout ou son
/// palier d'avant, puis tout à côté. `top_first` : vrai si le premier équipement est celui du haut.
pub fn slots(
    comb: Route,
    before: Option<Route>,
    top_first: bool,
    steps: &[f64],
) -> impl Iterator<Item = Route> {
    let turned = move |route: Route| if top_first { route } else { route.reversed() };
    let new = turned(comb);
    let old = before.map(turned).filter(|old| old.shape == new.shape);
    let mixed = old.into_iter().flat_map(move |old| {
        let landing = old.landing.filter(|_| new.landing.is_some()).or(new.landing);
        [
            Route { end: old.end, ..new },
            Route {
                start: old.start,
                landing,
                ..new
            },
            Route { landing, ..old },
        ]
    });
    let beside = steps.iter().map(move |step| Route {
        end: new.end + step,
        ..new
    });
    std::iter::once(new).chain(mixed).chain(beside).map(turned)
}

/// La place de chaque paire parmi celles de même clé, dans cet ordre, et leur nombre.
fn places<K: std::hash::Hash + Eq>(
    ties: &[Tie],
    key: impl Fn(&Tie) -> K,
    order: impl Fn(&Tie, &Tie) -> Ordering,
) -> Vec<(f64, f64)> {
    let mut places = vec![(0.0, 1.0); ties.len()];
    let groups = Groups::new(ties.iter().enumerate().map(|(rank, tie)| (key(tie), rank)));
    for group in groups.iter() {
        let mut group = group.to_vec();
        group.sort_by(|a, b| order(&ties[*a], &ties[*b]));
        for (place, rank) in group.iter().enumerate() {
            places[*rank] = (place as f64, group.len() as f64);
        }
    }
    places
}
