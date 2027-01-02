//! Poser des zones entières sur une ou plusieurs lignes, pour que le plan ait la forme d'un écran.

use super::GRID;
use kyf_scene::Point;
use std::collections::HashMap;
use std::ops::Range;

/// La forme d'un écran de 16 sur 9, moins les barres de la fenêtre.
const SCREEN: f64 = 2.0;
/// De front, au plus. Au-delà de trente-six, autant que de lignes.
const MOST_ABREAST: usize = 6;
/// Lignes essayées, au plus.
const MOST_ROWS: usize = 40;
/// Ce que coûte une ligne de plus : elle éloigne des zones de ce qui est au-dessus.
const ROW: f64 = 0.04;

/// L'ordre de ces blocs, où les plus reliés se suivent. `cables` : combien de câbles relient chaque paire. Sans câble, l'ordre reste.
pub fn follow(count: usize, cables: &HashMap<(usize, usize), usize>) -> Vec<usize> {
    let mut pairs: Vec<(usize, usize, usize)> =
        cables.iter().map(|((a, b), count)| (*count, *a, *b)).collect();
    pairs.sort_by(|(one, a, b), (other, c, d)| other.cmp(one).then((a, b).cmp(&(c, d))));
    // Des chaînes que l'on réunit par leurs bouts, la paire la plus reliée d'abord.
    let mut chains: Vec<Vec<usize>> = (0..count).map(|at| vec![at]).collect();
    let mut own: Vec<usize> = (0..count).collect();
    for (_, a, b) in pairs {
        let (one, other) = (own[a], own[b]);
        let is_end =
            |chain: usize, at: usize| chains[chain].first() == Some(&at) || chains[chain].last() == Some(&at);
        if one == other || !is_end(one, a) || !is_end(other, b) {
            continue;
        }
        let mut moved = std::mem::take(&mut chains[other]);
        if moved.first() != Some(&b) {
            moved.reverse();
        }
        if chains[one].last() != Some(&a) {
            chains[one].reverse();
        }
        moved.iter().for_each(|at| own[*at] = one);
        chains[one].extend(moved);
    }
    // Chacune dans le sens où l'on les voyait, et la première venue d'abord.
    for chain in &mut chains {
        if chain.first() > chain.last() {
            chain.reverse();
        }
    }
    chains.retain(|chain| !chain.is_empty());
    chains.sort_by_key(|chain| chain.iter().min().copied());
    chains.concat()
}

/// Combien il faut reculer pour voir un plan de cette taille en entier.
pub fn whole(width: f64, height: f64) -> f64 {
    (width / SCREEN).max(height)
}

/// Les lignes où poser ces blocs, dans cet ordre, et combien il faut alors reculer pour tout voir. `above` : ce qui se posera au-dessus.
pub fn rows(sizes: &[(f64, f64)], above: (f64, f64)) -> (f64, Vec<Range<usize>>) {
    let abreast = MOST_ABREAST.max((sizes.len() as f64).sqrt().ceil() as usize);
    let widest = sizes.iter().map(|size| size.0).fold(0.0, f64::max);
    let total: f64 = sizes.iter().map(|size| size.0 + GRID).sum();
    let mut best: Option<(f64, Vec<Range<usize>>)> = None;
    for count in 1..=sizes.len().min(MOST_ROWS) {
        // La plus petite largeur où ces blocs tiennent sur tant de lignes : elles sont alors aussi égales que possible.
        let (mut low, mut high) = (widest, total);
        if cut(sizes, high, abreast).len() > count {
            continue;
        }
        while high - low > 1.0 {
            let middle = f64::midpoint(low, high);
            if cut(sizes, middle, abreast).len() > count {
                low = middle;
            } else {
                high = middle;
            }
        }
        let rows = cut(sizes, high, abreast);
        let widths = rows.iter().map(|row| width(&sizes[row.clone()]));
        let heights = rows.iter().map(|row| height(&sizes[row.clone()]) + GRID);
        let (width, height) = (widths.fold(above.0, f64::max), above.1 + heights.sum::<f64>());
        let cost = whole(width, height) * (1.0 + ROW * (rows.len() - 1) as f64);
        if best.as_ref().is_none_or(|(least, _)| cost < *least) {
            best = Some((cost, rows));
        }
    }
    best.unwrap_or_default()
}

/// Le coin en haut à gauche de chaque bloc posé sur ces lignes, et la largeur de l'ensemble.
pub fn corners(sizes: &[(f64, f64)], rows: &[Range<usize>]) -> (Vec<Point>, f64) {
    let widths = rows.iter().map(|row| width(&sizes[row.clone()]));
    let whole = widths.fold(0.0, f64::max);
    let mut corners = Vec::with_capacity(sizes.len());
    let mut top = 0.0;
    for row in rows {
        let row = &sizes[row.clone()];
        let mut left = (whole - width(row)) / 2.0;
        for (width, _) in row {
            corners.push(Point::new(left, top));
            left += width + GRID;
        }
        top += height(row) + GRID;
    }
    (corners, whole)
}

fn width(row: &[(f64, f64)]) -> f64 {
    row.iter().map(|size| size.0 + GRID).sum::<f64>() - GRID
}

fn height(row: &[(f64, f64)]) -> f64 {
    row.iter().map(|size| size.1).fold(0.0, f64::max)
}

/// Coupe la suite dès qu'une ligne dépasse `most`, ou en a trop.
fn cut(sizes: &[(f64, f64)], most: f64, abreast: usize) -> Vec<Range<usize>> {
    let mut rows = Vec::new();
    let (mut from, mut wide) = (0, 0.0);
    for (rank, (width, _)) in sizes.iter().enumerate() {
        if rank > from && (wide + width > most || rank - from == abreast) {
            rows.push(from..rank);
            (from, wide) = (rank, 0.0);
        }
        wide += width + GRID;
    }
    rows.push(from..sizes.len());
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_zones_les_plus_reliees_se_suivent() {
        let cables = HashMap::from([((0, 3), 9), ((1, 3), 4), ((0, 2), 1), ((1, 2), 1)]);
        assert_eq!(follow(5, &cables), [1, 3, 0, 2, 4]);
        // Sans câble, l'ordre reste.
        assert_eq!(follow(3, &HashMap::new()), [0, 1, 2]);
        // Une boucle se coupe à sa liaison la plus faible.
        let ring = HashMap::from([((0, 1), 3), ((1, 2), 2), ((0, 2), 1)]);
        assert_eq!(follow(3, &ring), [0, 1, 2]);
    }

    #[test]
    fn les_lignes_sont_egales_et_ont_la_forme_d_un_ecran() {
        let count = |sizes: &[(f64, f64)]| {
            rows(sizes, (0.0, 0.0))
                .1
                .iter()
                .map(Range::len)
                .collect::<Vec<_>>()
        };
        assert_eq!(count(&[(600.0, 500.0); 3]), [3]);
        assert_eq!(count(&[(1_700.0, 400.0); 4]), [2, 2]);
        assert_eq!(count(&[(1_500.0, 600.0); 8]), [3, 3, 2]);
        // De front, six au plus, même très étroites.
        assert!(count(&[(100.0, 2_000.0); 14]).iter().all(|row| *row <= 6));
        assert_eq!(count(&[]), []);
        // Ce qui va au-dessus compte dans la hauteur.
        let tall = rows(&[(1_500.0, 600.0); 4], (300.0, 2_000.0)).1;
        assert_eq!(tall.len(), 1);
    }

    #[test]
    fn deux_blocs_ne_se_touchent_pas() {
        let sizes = [(900.0, 300.0), (400.0, 500.0), (1_000.0, 200.0), (200.0, 200.0)];
        let (corners, width) = corners(&sizes, &[0..2, 2..4]);
        assert_eq!(width, 1_324.0);
        assert_eq!(
            (corners[0], corners[1]),
            (Point::new(0.0, 0.0), Point::new(924.0, 0.0))
        );
        // La seconde ligne est au milieu, sous la plus haute de la première.
        assert_eq!(
            (corners[2], corners[3]),
            (Point::new(50.0, 524.0), Point::new(1_074.0, 524.0))
        );
    }
}
