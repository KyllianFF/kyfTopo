//! Ceux qui ne sont pas à leur place, tels que l'œil les voit : hors de la rangée des leurs, plus haut que ce qui les dessert, ou à un écart
//! qui n'est pas celui des autres.

use super::{Role, role};
use kyf_model::{Document, Position};
use std::collections::BTreeMap;

/// Deux équipements à moins que cela l'un de l'autre sont sur la même ligne.
const LINE: f64 = 1.0;

/// Combien ne sont pas à leur place. Chacun ne compte qu'une fois pour sa rangée, et une fois pour son écart.
pub fn astray(document: &Document) -> usize {
    let devices = document.devices();
    let roles: Vec<Role> = devices.iter().map(|device| role(&device.kind)).collect();
    // Ce qui dessert chacun : le plus haut de ses voisins d'un étage au-dessus. Et s'il dessert lui-même quelqu'un.
    let mut above: Vec<Option<(Role, usize)>> = vec![None; devices.len()];
    let mut feeds = vec![false; devices.len()];
    let mut is_out = vec![false; devices.len()];
    for link in document.links() {
        let ranks = [&link.a.device, &link.b.device].map(|id| document.rank(id));
        let [Some(a), Some(b)] = ranks else {
            continue;
        };
        if roles[a] == roles[b] {
            continue;
        }
        let (top, low) = if roles[a] < roles[b] { (a, b) } else { (b, a) };
        feeds[top] = true;
        let own = (roles[top], top);
        above[low] = Some(above[low].map_or(own, |known| known.min(own)));
        is_out[low] |= devices[low].position.y < devices[top].position.y + LINE;
    }
    // Les siens : ceux du même étage que le même équipement dessert.
    let mut groups: BTreeMap<(usize, Role), Vec<usize>> = BTreeMap::new();
    for (rank, above) in above.iter().enumerate() {
        if let Some((_, top)) = above {
            groups.entry((*top, roles[rank])).or_default().push(rank);
        }
    }
    let mut uneven = 0;
    for group in groups.values_mut().filter(|group| group.len() > 1) {
        let mut in_line = vec![false; group.len()];
        // Une colonne se lit aussi bien qu'une rangée.
        for (along, across) in [(x as fn(&Position) -> f64, y as fn(&Position) -> f64), (y, x)] {
            let place = |rank: &usize| &devices[*rank].position;
            let mut order: Vec<usize> = (0..group.len()).collect();
            order.sort_by(|a, b| {
                let (a, b) = (place(&group[*a]), place(&group[*b]));
                across(a)
                    .total_cmp(&across(b))
                    .then(along(a).total_cmp(&along(b)))
            });
            let lines =
                order.chunk_by(|a, b| (across(place(&group[*b])) - across(place(&group[*a]))).abs() < LINE);
            for line in lines.filter(|line| line.len() > 1) {
                let ends = line.iter().filter(|own| !feeds[group[**own]] && !in_line[**own]);
                uneven += odd(ends.map(|own| along(place(&group[*own]))).collect());
                for own in line {
                    in_line[*own] = true;
                }
            }
        }
        for (rank, is_in_line) in group.iter().zip(in_line) {
            is_out[*rank] |= !is_in_line;
        }
    }
    uneven + is_out.into_iter().filter(|is_out| *is_out).count()
}

fn x(place: &Position) -> f64 {
    place.x
}

fn y(place: &Position) -> f64 {
    place.y
}

/// Les écarts qui ne sont pas l'écart le plus courant de cette ligne. Ce qui dessert d'autres équipements n'y compte pas : il s'écarte
/// d'autant qu'il porte.
fn odd(mut places: Vec<f64>) -> usize {
    places.sort_by(f64::total_cmp);
    let mut gaps: Vec<f64> = places.windows(2).map(|pair| pair[1] - pair[0]).collect();
    gaps.sort_by(f64::total_cmp);
    let same = gaps.chunk_by(|a, b| b - a < LINE).map(<[f64]>::len).max();
    gaps.len() - same.unwrap_or(0)
}
