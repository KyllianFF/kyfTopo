//! Découper un plan : d'abord ses îlots, que rien ne relie, puis les sites de chacun.
//!
//! Deux sites ne se touchent que par le dehors (Internet, un opérateur) ou par un câble entre leurs routeurs. Chacun se range seul, et
//! ce qu'ils partagent va au-dessus.

use super::graph::Graph;
use super::leaves::Grid;
use super::pack::pack;
use super::{Foot, GRID, Role, Tile, glance, is_stopped, rows, up};
use kyf_scene::Point;
use std::cmp::Reverse;
use std::sync::atomic::AtomicBool;

/// Un site a au moins cela d'équipements. Moins, il reste avec son voisin.
const SMALL: usize = 3;
/// La moitié de la largeur du plan.
const HUGE: f64 = 100_000.0;
/// Du dehors partagé au premier étage des sites.
const ABOVE: f64 = 192.0;

/// Tout le plan, autour d'une origine quelconque. `beside` : combien de fois sa largeur le plan s'étendra, s'il a des voisins. `None` : il
/// faut s'arrêter.
pub fn page(graph: &Graph, beside: f64, stop: &AtomicBool) -> Option<Tile> {
    let all: Vec<usize> = (0..graph.nodes.len()).collect();
    let mut islands = graph.pieces(&all, |_| true, |_, _| true);
    // Le plus grand d'abord ; à égalité, l'ordre des rôles et des noms.
    islands.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    let (islands, alone): (Vec<_>, Vec<_>) = islands.into_iter().partition(|island| island.len() > 1);
    let tile = |nodes: &Vec<usize>| {
        let tile = island(graph, nodes, beside, stop)?;
        // Une file de milliers d'équipements sortirait du plan : elle se range par étages, comme ceux que rien ne relie.
        let is_huge = tile.width().max(tile.height()) > HUGE;
        Some(if is_huge { shelf(graph, nodes) } else { tile })
    };
    let tiles: Option<Vec<Tile>> = islands.iter().map(tile).collect();
    let mut tiles = tiles?;
    let alone: Vec<usize> = alone.into_iter().flatten().collect();
    if !alone.is_empty() {
        tiles.push(shelf(graph, &alone));
    }
    Some(pack(&tiles, false))
}

/// Ceux que rien ne relie, étage par étage.
fn shelf(graph: &Graph, alone: &[usize]) -> Tile {
    let build = |columns: usize| {
        let mut all = Tile::default();
        for nodes in alone.chunk_by(|a, b| graph.nodes[*a].role == graph.nodes[*b].role) {
            let feet: Vec<Foot> = nodes.iter().map(|node| graph.nodes[*node].foot).collect();
            let grid = Grid::new(&feet, columns, false);
            let y = if all.places.is_empty() {
                0.0
            } else {
                up(all.foot.bottom + grid.foot.top + 48.0, GRID)
            };
            let tile = Tile {
                places: nodes.iter().copied().zip(grid.places).collect(),
                foot: grid.foot,
            };
            all.take(&tile, 0.0, y);
        }
        all
    };
    // Aussi large que haut, à peu près, sans rangée d'un seul tant qu'il n'y en a que quelques-uns.
    let columns = ((alone.len() as f64 * 1.6).sqrt().ceil() as usize).max(4);
    build(columns)
}

/// Un îlot : un site, ou plusieurs sous ce qu'ils partagent.
fn island(graph: &Graph, nodes: &[usize], around: f64, stop: &AtomicBool) -> Option<Tile> {
    let Split { sites, shared } = split(graph, nodes);
    if shared.is_empty() && sites.len() < 2 {
        return rows::site(graph, nodes, around, stop);
    }
    // Côte à côte, chacun a moins de largeur pour lui.
    let beside = match sites.len() {
        2 | 3 => sites.len() as f64,
        4..=8 => 2.0,
        _ => 1.0,
    } * around;
    let tiles: Option<Vec<Tile>> = sites
        .iter()
        .map(|site| rows::site(graph, site, beside, stop))
        .collect();
    let tiles = tiles?;
    if is_stopped(stop) {
        return None;
    }
    let mut all = pack(&tiles, true);
    if shared.is_empty() {
        return Some(all);
    }
    // Au-dessus, chacun vers le milieu de ce qu'il relie.
    let mut at = vec![None; graph.nodes.len()];
    for (node, place) in &all.places {
        at[*node] = Some(place.x);
    }
    let middle = |node: usize| {
        let places: Vec<f64> = graph.ties[node].iter().filter_map(|tie| at[tie.to]).collect();
        let sum: f64 = places.iter().sum();
        (!places.is_empty()).then_some(sum / places.len() as f64)
    };
    let center = (all.foot.right - all.foot.left) / 2.0;
    let mut row: Vec<(i64, usize)> = shared
        .iter()
        .map(|node| ((middle(*node).unwrap_or(center) / GRID).round() as i64, *node))
        .collect();
    row.sort_unstable();
    let feet: Vec<Foot> = row.iter().map(|(_, node)| graph.nodes[*node].foot).collect();
    let most = (glance(all.width(), all.height()) * 1.6 / ABOVE) as usize;
    let grid = Grid::new(&feet, most.max(4), false);
    let tile = Tile {
        places: row.iter().map(|(_, node)| *node).zip(grid.places).collect(),
        foot: grid.foot,
    };
    let y = -up(all.foot.top + tile.foot.bottom + ABOVE - 2.0 * GRID, GRID);
    all.take(&tile, (center / GRID).round() * GRID, y);
    Some(all)
}

struct Split {
    sites: Vec<Vec<usize>>,
    /// Le dehors que plusieurs sites se partagent.
    shared: Vec<usize>,
}

fn split(graph: &Graph, nodes: &[usize]) -> Split {
    let role = |node: usize| graph.nodes[node].role;
    let is_inside = |node: usize| role(node) != Role::Outside;
    let cuts = bridges(graph, nodes);
    let is_cut = |a: usize, b: usize| cuts.binary_search(&(a.min(b), a.max(b))).is_ok();
    let mut pieces = graph.pieces(nodes, is_inside, |a, b| is_inside(b) && !is_cut(a, b));
    let mut piece: Vec<Option<usize>> = vec![None; graph.nodes.len()];
    for (rank, nodes) in pieces.iter().enumerate() {
        for node in nodes {
            piece[*node] = Some(rank);
        }
    }
    // Un routeur seul entre deux sites reste avec le sien : le plus grand de ses voisins, avant toute réunion.
    let sizes: Vec<usize> = pieces.iter().map(Vec::len).collect();
    let mut joins: Vec<(bool, Reverse<usize>, usize, usize)> = Vec::new();
    for (a, b) in &cuts {
        for (small, other) in [(*a, *b), (*b, *a)] {
            if let (Some(small), Some(other)) = (piece[small], piece[other])
                && sizes[small] < SMALL
            {
                joins.push((sizes[other] < SMALL, Reverse(sizes[other]), small, other));
            }
        }
    }
    joins.sort_unstable();
    let mut joined = vec![false; pieces.len()];
    for (is_small, _, small, other) in joins {
        // Entre deux petits, on ne réunit que ceux qui n'ont trouvé personne.
        if joined[small] || (is_small && joined[other]) {
            continue;
        }
        joined[small] = true;
        let (Some(from), Some(into)) = (
            pieces[small].first().and_then(|node| piece[*node]),
            pieces[other].first().and_then(|node| piece[*node]),
        ) else {
            continue;
        };
        if from != into {
            let moved = std::mem::take(&mut pieces[from]);
            for node in &moved {
                piece[*node] = Some(into);
            }
            pieces[into].extend(moved);
        }
    }
    let is_site =
        |nodes: &[usize]| nodes.len() >= SMALL && nodes.iter().any(|node| role(*node) != Role::Host);
    if pieces.iter().filter(|nodes| is_site(nodes)).count() < 2 {
        return Split {
            sites: vec![nodes.to_vec()],
            shared: Vec::new(),
        };
    }
    let mut shared = Vec::new();
    for node in nodes.iter().copied().filter(|node| !is_inside(*node)) {
        let mut around: Vec<usize> = graph.ties[node].iter().filter_map(|tie| piece[tie.to]).collect();
        around.sort_unstable();
        around.dedup();
        match around[..] {
            // Il n'est relié qu'à un site : il reste au-dessus de lui.
            [only] => pieces[only].push(node),
            _ => shared.push(node),
        }
    }
    pieces.retain(|nodes| !nodes.is_empty());
    for nodes in &mut pieces {
        nodes.sort_unstable();
    }
    Split {
        sites: follow(graph, pieces),
        shared,
    }
}

/// Les sites, chacun après celui auquel il est relié.
fn follow(graph: &Graph, mut sites: Vec<Vec<usize>>) -> Vec<Vec<usize>> {
    sites.sort();
    let mut own = vec![None; graph.nodes.len()];
    for (rank, nodes) in sites.iter().enumerate() {
        for node in nodes {
            own[*node] = Some(rank);
        }
    }
    let mut seen = vec![false; sites.len()];
    let mut order = Vec::with_capacity(sites.len());
    for first in 0..sites.len() {
        let mut waiting = vec![first];
        while let Some(site) = waiting.pop() {
            if std::mem::replace(&mut seen[site], true) {
                continue;
            }
            order.push(site);
            let ties = sites[site].iter().flat_map(|node| &graph.ties[*node]);
            let mut next: Vec<usize> = ties
                .filter_map(|tie| own[tie.to])
                .filter(|next| !seen[*next])
                .collect();
            next.sort_unstable();
            next.dedup();
            waiting.extend(next.into_iter().rev());
        }
    }
    order
        .into_iter()
        .map(|site| std::mem::take(&mut sites[site]))
        .collect()
}

/// Les câbles entre deux routeurs dont dépend toute liaison entre ce qu'il y a de part et d'autre, dans l'ordre. Le dehors ne compte
/// pas : deux sites reliés aussi par Internet restent deux sites.
fn bridges(graph: &Graph, nodes: &[usize]) -> Vec<(usize, usize)> {
    let role = |node: usize| graph.nodes[node].role;
    let mut entered = vec![0usize; graph.nodes.len()];
    let mut low = vec![0usize; graph.nodes.len()];
    let mut time = 0;
    let mut found = Vec::new();
    // Sans récursion : un plan peut être une très longue chaîne.
    let mut path: Vec<(usize, Option<usize>, usize)> = Vec::new();
    for first in nodes.iter().copied().filter(|node| role(*node) != Role::Outside) {
        if entered[first] > 0 {
            continue;
        }
        time += 1;
        (entered[first], low[first]) = (time, time);
        path.push((first, None, 0));
        while let Some((node, from, next)) = path.last_mut() {
            let (node, from) = (*node, *from);
            let Some(tie) = graph.ties[node].get(*next) else {
                path.pop();
                if let Some(from) = from {
                    low[from] = low[from].min(low[node]);
                    if low[node] > entered[from] && role(node) == Role::Edge && role(from) == Role::Edge {
                        found.push((node.min(from), node.max(from)));
                    }
                }
                continue;
            };
            *next += 1;
            if Some(tie.to) == from || role(tie.to) == Role::Outside {
                continue;
            }
            if entered[tie.to] > 0 {
                low[node] = low[node].min(entered[tie.to]);
            } else {
                time += 1;
                (entered[tie.to], low[tie.to]) = (time, time);
                path.push((tie.to, Some(node), 0));
            }
        }
    }
    found.sort_unstable();
    found
}

/// Le centre d'un morceau, pour le poser où il était.
pub fn middle(tile: &Tile) -> Point {
    let (mut low, mut high) = (
        Point::new(f64::INFINITY, f64::INFINITY),
        Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY),
    );
    for (_, place) in &tile.places {
        low = Point::new(low.x.min(place.x), low.y.min(place.y));
        high = Point::new(high.x.max(place.x), high.y.max(place.y));
    }
    if tile.places.is_empty() {
        return Point::default();
    }
    Point::new(f64::midpoint(low.x, high.x), f64::midpoint(low.y, high.y))
}
