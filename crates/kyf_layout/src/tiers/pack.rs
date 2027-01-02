//! Poser des morceaux côte à côte : des sites, ou des îlots que rien ne relie.

use super::{GRID, Tile, glance, up};

/// Air entre deux morceaux.
const BETWEEN: f64 = 96.0;
/// Rangées de morceaux essayées, au plus.
const MOST_SHELVES: usize = 24;
/// Morceaux par rangée, en moyenne, au moins.
const FEWEST: usize = 3;
/// Ce que coûte une rangée de plus : on n'en ajoute que si le plan y gagne vraiment.
const SHELF: f64 = 0.06;

/// Réunit des morceaux, dans l'ordre, sur une ou plusieurs rangées : la forme qui se voit le mieux en entier.
pub fn pack(tiles: &[Tile], is_centered: bool) -> Tile {
    if let [only] = tiles {
        return only.clone();
    }
    let total: f64 = tiles.iter().map(|tile| tile.width() + BETWEEN).sum();
    let widest = tiles.iter().map(Tile::width).fold(0.0, f64::max);
    let mut best: Option<(f64, Vec<std::ops::Range<usize>>)> = None;
    // Deux sites se comparent côte à côte : jamais moins de trois par rangée.
    for count in 1..=tiles.len().div_ceil(FEWEST).min(MOST_SHELVES) {
        let shelves = shelves(tiles, (total / count as f64).max(widest));
        let width = shelves.iter().map(|shelf| width(&tiles[shelf.clone()]));
        let heights = shelves
            .iter()
            .map(|shelf| height(&tiles[shelf.clone()]) + BETWEEN);
        let cost = glance(width.fold(0.0, f64::max), heights.sum::<f64>() - BETWEEN);
        let cost = cost * (1.0 + SHELF * (shelves.len() - 1) as f64);
        if best.as_ref().is_none_or(|(least, _)| cost < *least) {
            best = Some((cost, shelves));
        }
    }
    let Some((_, shelves)) = best else {
        return Tile::default();
    };
    let widest = shelves.iter().map(|shelf| width(&tiles[shelf.clone()]));
    let widest = widest.fold(0.0, f64::max);
    let mut all = Tile::default();
    let mut top = 0.0;
    for shelf in shelves {
        let tiles = &tiles[shelf];
        let mut x = if is_centered {
            (widest - width(tiles)) / 2.0
        } else {
            0.0
        };
        // Les premières rangées des morceaux sont à la même hauteur.
        let head = tiles.iter().map(|tile| tile.foot.top).fold(0.0, f64::max);
        let y = up(top + head, GRID);
        let mut bottom = y;
        for tile in tiles {
            let at = up(x + tile.foot.left, GRID);
            all.take(tile, at, y);
            x = at + tile.foot.right + BETWEEN;
            bottom = f64::max(bottom, y + tile.foot.bottom);
        }
        top = bottom + BETWEEN;
    }
    all
}

fn width(tiles: &[Tile]) -> f64 {
    tiles.iter().map(|tile| tile.width() + BETWEEN).sum::<f64>() - BETWEEN
}

fn height(tiles: &[Tile]) -> f64 {
    let most = |own: fn(&Tile) -> f64| tiles.iter().map(own).fold(0.0, f64::max);
    most(|tile| tile.foot.top) + most(|tile| tile.foot.bottom)
}

/// Coupe la suite dès qu'une rangée dépasse `most`.
fn shelves(tiles: &[Tile], most: f64) -> Vec<std::ops::Range<usize>> {
    let mut shelves = Vec::new();
    let (mut from, mut wide) = (0, 0.0);
    for (rank, tile) in tiles.iter().enumerate() {
        let own = tile.width() + BETWEEN;
        if rank > from && wide + own > most + BETWEEN {
            shelves.push(from..rank);
            (from, wide) = (rank, 0.0);
        }
        wide += own;
    }
    shelves.push(from..tiles.len());
    shelves
}
