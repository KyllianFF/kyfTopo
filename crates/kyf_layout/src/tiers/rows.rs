//! Un site, rangée par rangée : le dehors, les pare-feu, le cœur, les switchs, puis ce qui s'y branche, en blocs.
//!
//! L'ordre d'une rangée se cherche par balayages : chacun va vers le milieu de ses voisins du dessus, puis du dessous, et le meilleur
//! ordre vu est gardé. Les places viennent ensuite, au plus près de ce milieu sans que deux se touchent.

use super::graph::Graph;
use super::leaves::{Leaves, Set};
use super::{Foot, GRID, Role, Tile, glance, is_stopped, spread, up};
use kyf_scene::Point;
use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;

/// Balayages pour trouver l'ordre, puis pour trouver les places.
const SWEEPS: usize = 10;
const SETTLES: usize = 8;
/// D'une rangée à la suivante, au moins ; et l'air sous le plus haut.
const ROW: f64 = 168.0;
const UNDER: f64 = 84.0;
/// Un câble qui va loin sur le côté demande de la hauteur : sans elle, il raserait ses voisins.
const SLOPE: f64 = 0.16;
const MOST_SLOPE: f64 = 336.0;
/// Air entre deux équipements d'une rangée, puis entre deux blocs.
const ASIDE: f64 = 40.0;
const BETWEEN: f64 = 56.0;
/// Entre deux jumeaux : la place d'un câble et de son étiquette.
const TWINS: f64 = 192.0;
/// Ce que pèsent un croisement et une rangée de postes de plus, en unités du plan.
const CROSSING: f64 = 240.0;
const EXTRA_ROW: f64 = 150.0;
/// Un switch reste au-dessus de son bloc, avant toute autre envie.
const ATTACHED: f64 = 12.0;
/// Passages réservés aux câbles qui sautent une rangée, au plus.
const MOST_PASSES: usize = 4_000;
/// Rangées d'un bloc de postes, puis largeurs d'un site coupé.
const ROWS: [usize; 15] = [1, 2, 3, 4, 5, 6, 8, 10, 12, 16, 24, 36, 60, 100, 200];
const WIDTHS: [f64; 5] = [3_800.0, 5_600.0, 8_000.0, 12_000.0, 18_000.0];
/// Un étage ne se coupe en plusieurs que s'il est plus large que cela, et si le plan y gagne nettement : les postes d'un morceau
/// passent alors au-dessus des switchs du suivant.
const LONG: f64 = 4_800.0;
const CUT: f64 = 1.25;

/// Range un site autour de son origine. `beside` : de combien de fois sa largeur le plan s'étendra, avec ses voisins. `None` : il faut
/// s'arrêter.
pub fn site(graph: &Graph, nodes: &[usize], beside: f64, stop: &AtomicBool) -> Option<Tile> {
    let site = Site::new(graph, nodes);
    let most = site.leaves.most().max(1);
    let mut best: Option<(f64, Tile)> = None;
    let mut keep = |cost: f64, tile: Tile| {
        if best.as_ref().is_none_or(|(least, _)| cost < *least) {
            best = Some((cost, tile));
        }
    };
    for rows in ROWS.into_iter().filter(|rows| *rows <= most.div_ceil(2)) {
        if is_stopped(stop) {
            return None;
        }
        let sets = site.leaves.sets(graph, &site.stems, rows);
        // Chaque switch d'une paire se place au-dessus des siens.
        let site = site.over(graph, &sets);
        let rows = sets.iter().flatten().map(|set| set.rows).max().unwrap_or(1);
        let extra = EXTRA_ROW * (rows - 1) as f64;
        let mut web = site.web(&sets);
        web.order();
        let tile = site.tile(&web, &sets);
        let width = tile.width();
        keep(glance(beside * width, tile.height()) + extra, tile);
        for most in WIDTHS.into_iter().filter(|most| width > LONG && *most < width) {
            let tile = site.cut(&web, &sets, most);
            keep(CUT * glance(beside * tile.width(), tile.height()) + extra, tile);
        }
    }
    best.map(|(_, tile)| tile)
}

/// Des jumeaux, ou un équipement seul.
#[derive(Clone)]
pub struct Stem {
    pub nodes: Vec<usize>,
    /// La place de chacun, autour de leur milieu.
    at: Vec<f64>,
    foot: Foot,
    level: usize,
}

impl Stem {
    fn new(graph: &Graph, nodes: Vec<usize>, level: usize) -> Self {
        let feet: Vec<Foot> = nodes.iter().map(|node| graph.nodes[*node].foot).collect();
        let most = |own: fn(&Foot) -> f64| feet.iter().map(own).fold(0.0, f64::max);
        let (left, right) = (most(|foot| foot.left), most(|foot| foot.right));
        let wide = up(left + right + ASIDE, 2.0 * GRID);
        // Le nom du premier d'une paire a aussi sa place à gauche : voir `at`. Il laisse alors le lien libre.
        let pitch = if nodes.len() == 2 { wide.max(TWINS) } else { wide };
        let half = (nodes.len() - 1) as f64 / 2.0;
        let at = (0..nodes.len())
            .map(|rank| (rank as f64 - half) * pitch)
            .collect();
        Self::at(graph, nodes, level, at)
    }

    fn at(graph: &Graph, nodes: Vec<usize>, level: usize, at: Vec<f64>) -> Self {
        let mut tile = Tile::default();
        for (rank, (node, x)) in nodes.iter().zip(&at).enumerate() {
            let mut foot = graph.nodes[*node].foot;
            if nodes.len() == 2 && rank == 0 {
                foot.left = foot.left.max(foot.right);
            }
            let places = vec![(*node, Point::default())];
            tile.take(&Tile { places, foot }, *x, 0.0);
        }
        Self {
            foot: tile.foot,
            nodes,
            at,
            level,
        }
    }

    fn tile(&self) -> Tile {
        let places = self.nodes.iter().zip(&self.at);
        Tile {
            places: places.map(|(node, x)| (*node, Point::new(*x, 0.0))).collect(),
            foot: self.foot,
        }
    }
}

struct Site {
    stems: Vec<Stem>,
    leaves: Leaves,
    /// Les groupes reliés entre eux, et par combien de câbles.
    ties: Vec<(usize, usize, f64)>,
}

/// Le même, une fois ses blocs rangés.
struct Dressed<'a> {
    stems: Vec<Stem>,
    levels: usize,
    ties: &'a [(usize, usize, f64)],
}

impl Site {
    fn new(graph: &Graph, nodes: &[usize]) -> Self {
        let mut stems: Vec<usize> = nodes
            .iter()
            .copied()
            .filter(|node| graph.nodes[*node].role != Role::Host)
            .collect();
        if stems.is_empty() {
            // Que des équipements du bout : celui qui a le plus de voisins tient les autres.
            let best = nodes.iter().copied();
            let best = best.max_by_key(|node| (graph.ties[*node].len(), std::cmp::Reverse(*node)));
            stems.extend(best);
        }
        let groups = graph.twins(&stems);
        let mut own: Vec<Option<usize>> = vec![None; graph.nodes.len()];
        for (rank, group) in groups.iter().enumerate() {
            for node in group {
                own[*node] = Some(rank);
            }
        }
        let mut ties: BTreeMap<(usize, usize), f64> = BTreeMap::new();
        for (rank, group) in groups.iter().enumerate() {
            for tie in group.iter().flat_map(|node| &graph.ties[*node]) {
                if let Some(other) = own[tie.to].filter(|other| *other > rank) {
                    *ties.entry((rank, other)).or_default() += 1.0;
                }
            }
        }
        let ties: Vec<(usize, usize, f64)> = ties.into_iter().map(|((a, b), count)| (a, b, count)).collect();
        let levels = levels(graph, nodes, &groups, &ties);
        let leaves = Leaves::new(graph, &groups, &levels);
        Self {
            stems: groups
                .into_iter()
                .zip(levels)
                .map(|(nodes, level)| Stem::new(graph, nodes, level))
                .collect(),
            leaves,
            ties,
        }
    }

    fn over(&self, graph: &Graph, sets: &[Option<Set>]) -> Dressed<'_> {
        let stem = |(stem, set): (&Stem, &Option<Set>)| match set {
            Some(set) if !set.heads.is_empty() => {
                Stem::at(graph, stem.nodes.clone(), stem.level, set.heads.clone())
            }
            _ => stem.clone(),
        };
        Dressed {
            stems: self.stems.iter().zip(sets).map(stem).collect(),
            levels: self.stems.iter().map(|stem| stem.level + 1).max().unwrap_or(0),
            ties: &self.ties,
        }
    }
}

impl Dressed<'_> {
    /// Chaque groupe à son étage, les blocs tout en bas, et un passage là où un câble saute une rangée.
    fn web(&self, sets: &[Option<Set>]) -> Web {
        let mut web = Web::new(self.levels + 1);
        for stem in &self.stems {
            web.add(stem.level, stem.foot.left, stem.foot.right, ASIDE);
        }
        for (rank, set) in sets.iter().enumerate() {
            let Some(set) = set else { continue };
            let (from, foot) = (self.stems[rank].level, set.tile.foot);
            let steps = self.levels - from;
            let mut above = rank;
            for step in 1..=steps {
                let item = if step == steps {
                    web.add(self.levels, foot.left, foot.right, BETWEEN)
                } else {
                    // Les câbles s'écartent peu à peu : le passage aussi.
                    let share = step as f64 / steps as f64;
                    web.add(from + step, foot.left * share, foot.right * share, GRID)
                };
                web.middle[item] = true;
                web.tie(above, item, ATTACHED);
                above = item;
            }
        }
        let mut passes = 0;
        for (a, b, count) in self.ties {
            let (top, bottom) = if self.stems[*a].level <= self.stems[*b].level {
                (*a, *b)
            } else {
                (*b, *a)
            };
            let (from, to) = (self.stems[top].level, self.stems[bottom].level);
            let mut above = top;
            if to > from + 1 && passes + to - from <= MOST_PASSES {
                passes += to - from;
                for level in from + 1..to {
                    let item = web.add(level, GRID / 2.0, GRID / 2.0, 0.0);
                    web.tie(above, item, 2.0);
                    above = item;
                }
            }
            web.tie(above, bottom, *count);
        }
        web
    }

    fn tile(&self, web: &Web, sets: &[Option<Set>]) -> Tile {
        let mut feet = vec![Foot::default(); web.rows.len()];
        for (stem, item) in self.stems.iter().zip(&web.items) {
            feet[item.row] = feet[item.row].with(stem.foot, 0.0, 0.0);
        }
        for set in sets.iter().flatten() {
            let last = feet.len() - 1;
            feet[last] = feet[last].with(set.tile.foot, 0.0, 0.0);
        }
        let heights = web.heights(&feet);
        let mut tile = Tile::default();
        for (rank, stem) in self.stems.iter().enumerate() {
            tile.take(&stem.tile(), web.x[rank], heights[stem.level]);
        }
        // Les blocs sont les seuls de la dernière rangée, dans l'ordre de leurs groupes.
        let mut blocks: Vec<usize> = web.rows[self.levels].clone();
        blocks.sort_unstable();
        for (set, item) in sets.iter().flatten().zip(blocks) {
            tile.take(&set.tile, web.x[item], heights[self.levels]);
        }
        tile
    }

    /// Le même site, où chaque bloc est sous son switch, et où un étage plus large que `most` continue dessous.
    fn cut(&self, web: &Web, sets: &[Option<Set>], most: f64) -> Tile {
        let foot = |rank: usize| {
            let own = self.stems[rank].foot;
            sets[rank]
                .as_ref()
                .map_or(own, |set| own.with(set.tile.foot, 0.0, 0.0))
        };
        let mut shelves: Vec<Vec<usize>> = Vec::new();
        for row in web.rows.iter().take(self.levels) {
            let row = row.iter().copied();
            let row: Vec<usize> = row.filter(|item| *item < self.stems.len()).collect();
            let wide = |rank: usize| {
                let foot = foot(rank);
                foot.left + foot.right + BETWEEN
            };
            let total: f64 = row.iter().map(|rank| wide(*rank)).sum();
            let widest = row.iter().map(|rank| wide(*rank)).fold(0.0, f64::max);
            let most = (total / (total / most).ceil()).max(widest) + GRID;
            let (mut shelf, mut used) = (Vec::new(), 0.0);
            for rank in row {
                if !shelf.is_empty() && used + wide(rank) > most {
                    shelves.push(std::mem::take(&mut shelf));
                    used = 0.0;
                }
                used += wide(rank);
                shelf.push(rank);
            }
            if !shelf.is_empty() {
                shelves.push(shelf);
            }
        }
        let mut row = vec![0; self.stems.len()];
        for (rank, shelf) in shelves.iter().enumerate() {
            for stem in shelf {
                row[*stem] = rank;
            }
        }
        let mut cut = Web::new(shelves.len());
        for (rank, row) in row.iter().enumerate() {
            let foot = foot(rank);
            cut.add(*row, foot.left, foot.right, BETWEEN);
        }
        for (a, b, count) in self.ties {
            let (a, b) = if row[*a] <= row[*b] { (*a, *b) } else { (*b, *a) };
            cut.tie(a, b, *count);
        }
        cut.rows = shelves;
        cut.start();
        cut.settle();

        let mut tile = Tile::default();
        let mut bottom: Option<f64> = None;
        for shelf in &cut.rows {
            let top = shelf
                .iter()
                .map(|rank| self.stems[*rank].foot.top)
                .fold(0.0, f64::max);
            let y = bottom.map_or(0.0, |bottom| up(bottom + top + UNDER, GRID));
            for rank in shelf {
                tile.take(&self.stems[*rank].tile(), cut.x[*rank], y);
                if let Some(set) = &sets[*rank] {
                    tile.take(&set.tile, cut.x[*rank], y + ROW);
                }
            }
            bottom = Some(tile.foot.bottom);
        }
        tile
    }
}

/// La rangée de chaque groupe, comptée du haut. Un étage a plusieurs rangées si ses équipements se suivent : un switch derrière un autre.
fn levels(graph: &Graph, nodes: &[usize], groups: &[Vec<usize>], ties: &[(usize, usize, f64)]) -> Vec<usize> {
    let mut inside = vec![false; graph.nodes.len()];
    for node in nodes {
        inside[*node] = true;
    }
    let role = |group: usize| graph.nodes[groups[group][0]].role;
    let mut near: Vec<Vec<usize>> = vec![Vec::new(); groups.len()];
    for (a, b, _) in ties {
        near[*a].push(*b);
        near[*b].push(*a);
    }
    // Relié plus haut, ou à un autre site : il est en haut de son étage.
    let is_first = |group: usize| {
        let ties = groups[group].iter().flat_map(|node| &graph.ties[*node]);
        role(group) == Role::Outside
            || ties
                .clone()
                .any(|tie| !inside[tie.to] || graph.nodes[tie.to].role < role(group))
    };
    let mut depth: Vec<Option<usize>> = (0..groups.len())
        .map(|group| is_first(group).then_some(0))
        .collect();
    let walk = |depth: &mut Vec<Option<usize>>, mut row: Vec<usize>| {
        let mut step = 0;
        while !row.is_empty() {
            step += 1;
            let mut next = Vec::new();
            for group in row {
                for other in &near[group] {
                    if depth[*other].is_none() && role(*other) == role(group) {
                        depth[*other] = Some(step);
                        next.push(*other);
                    }
                }
            }
            row = next;
        }
    };
    let first = (0..groups.len())
        .filter(|group| depth[*group].is_some())
        .collect();
    walk(&mut depth, first);
    // Un étage que rien ne tient d'en haut part de celui qui a le plus de voisins.
    let mut left: Vec<usize> = (0..groups.len()).collect();
    left.sort_by_key(|group| {
        let count: usize = groups[*group].iter().map(|node| graph.ties[*node].len()).sum();
        (role(*group), std::cmp::Reverse(count), *group)
    });
    for group in left {
        if depth[group].is_none() {
            depth[group] = Some(0);
            walk(&mut depth, vec![group]);
        }
    }
    let keys: Vec<(Role, usize)> = depth
        .iter()
        .enumerate()
        .map(|(group, depth)| (role(group), depth.unwrap_or_default()))
        .collect();
    let mut rows = keys.clone();
    rows.sort_unstable();
    rows.dedup();
    keys.iter()
        .map(|key| rows.partition_point(|row| row < key))
        .collect()
}

#[derive(Clone, Copy)]
struct Item {
    row: usize,
    left: f64,
    right: f64,
    air: f64,
}

/// Des rangées, et ce qui relie leurs objets.
struct Web {
    items: Vec<Item>,
    /// Les objets de chaque rangée, de gauche à droite.
    rows: Vec<Vec<usize>>,
    /// Les voisins de chacun, et ce que pèse leur lien.
    near: Vec<Vec<(usize, f64)>>,
    /// Vrai pour un bloc et son passage : il va au milieu des autres, sous son switch.
    middle: Vec<bool>,
    /// Le milieu de chacun.
    x: Vec<f64>,
}

impl Web {
    fn new(rows: usize) -> Self {
        Self {
            items: Vec::new(),
            rows: vec![Vec::new(); rows],
            near: Vec::new(),
            middle: Vec::new(),
            x: Vec::new(),
        }
    }

    fn add(&mut self, row: usize, left: f64, right: f64, air: f64) -> usize {
        let item = self.items.len();
        self.items.push(Item {
            row,
            left,
            right,
            air,
        });
        self.rows[row].push(item);
        self.near.push(Vec::new());
        self.middle.push(false);
        self.x.push(0.0);
        item
    }

    fn tie(&mut self, a: usize, b: usize, weight: f64) {
        self.near[a].push((b, weight));
        self.near[b].push((a, weight));
    }

    /// Cherche l'ordre de chaque rangée, puis les places.
    fn order(&mut self) {
        self.lay();
        self.start();
        let mut best = (self.score(), self.rows.clone());
        for _ in 0..SWEEPS {
            for row in 1..self.rows.len() {
                self.sweep(row, |own, other| other < own, true);
            }
            self.keep(&mut best);
            for row in (0..self.rows.len().saturating_sub(1)).rev() {
                self.sweep(row, |own, other| other > own, true);
            }
            self.keep(&mut best);
        }
        self.rows = best.1;
        self.start();
        self.settle();
    }

    fn keep(&self, best: &mut (f64, Vec<Vec<usize>>)) {
        let score = self.score();
        if score < best.0 - 1e-6 {
            *best = (score, self.rows.clone());
        }
    }

    /// Le premier ordre : chacun sous celui dont il dépend, dans l'ordre des noms.
    fn lay(&mut self) {
        let mut at = vec![usize::MAX; self.items.len()];
        for row in 0..self.rows.len() {
            let mut under: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
            let mut items = std::mem::take(&mut self.rows[row]);
            items.sort_unstable();
            for item in items {
                let above = self.near[item]
                    .iter()
                    .filter(|(other, _)| self.items[*other].row < row);
                let above =
                    above.max_by(|(a, one), (b, other)| one.total_cmp(other).then(at[*b].cmp(&at[*a])));
                let above = above.map_or(usize::MAX, |(other, _)| at[*other]);
                under.entry(above).or_default().push(item);
            }
            let mut all = Vec::new();
            for items in under.into_values() {
                let (middle, sides): (Vec<_>, Vec<_>) =
                    items.into_iter().partition(|item| self.middle[*item]);
                let (before, after) = sides.split_at(sides.len() / 2);
                all.extend(before.iter().chain(&middle).chain(after));
            }
            for (place, item) in all.iter().enumerate() {
                at[*item] = place;
            }
            self.rows[row] = all;
        }
    }

    /// Des places serrées, autour de zéro.
    fn start(&mut self) {
        for row in 0..self.rows.len() {
            let want = vec![(0.0, 1.0); self.rows[row].len()];
            self.spread(row, &want);
        }
    }

    /// Le milieu des voisins d'une rangée, du côté que `side` garde.
    fn sweep(&mut self, row: usize, side: impl Fn(usize, usize) -> bool, sorts: bool) {
        let wish = |item: usize| {
            let (mut sum, mut weight) = (0.0, 0.0);
            for (other, own) in &self.near[item] {
                if side(row, self.items[*other].row) {
                    sum += self.x[*other] * own;
                    weight += own;
                }
            }
            (weight > 0.0).then_some((sum / weight, weight))
        };
        let mut items: Vec<(usize, (f64, f64))> = self.rows[row]
            .iter()
            .map(|item| (*item, wish(*item).unwrap_or((self.x[*item], 0.1))))
            .collect();
        if sorts {
            // Au centième : deux milieux égaux le restent, et l'ordre des noms avec eux.
            items.sort_by_key(|(_, (place, _))| (place * 100.0).round() as i64);
        }
        self.rows[row] = items.iter().map(|(item, _)| *item).collect();
        let want: Vec<(f64, f64)> = items.into_iter().map(|(_, want)| want).collect();
        self.spread(row, &want);
    }

    /// Ce que deux voisins d'une rangée gardent entre leurs milieux.
    fn apart(&self, one: usize, other: usize) -> f64 {
        let (a, b) = (self.items[one], self.items[other]);
        up(a.right + b.left + a.air.max(b.air), GRID)
    }

    /// Pose une rangée au plus près de ce que chacun veut, sans changer l'ordre ni serrer deux voisins.
    fn spread(&mut self, row: usize, want: &[(f64, f64)]) {
        let items = &self.rows[row];
        let places = spread(want, |rank| self.apart(items[rank - 1], items[rank]));
        for (item, place) in items.iter().zip(places) {
            self.x[*item] = place;
        }
    }

    /// Les places, une fois l'ordre choisi. Le dernier passage va vers le haut : un cœur finit au milieu de ses switchs, et un switch
    /// juste au-dessus de son bloc.
    fn settle(&mut self) {
        for _ in 0..SETTLES {
            for row in 1..self.rows.len() {
                self.sweep(row, |own, other| other < own, false);
            }
            for row in (0..self.rows.len().saturating_sub(1)).rev() {
                self.sweep(row, |own, other| other > own, false);
            }
        }
    }

    /// Ce qui gêne la lecture : les croisements, puis la longueur des câbles.
    fn score(&self) -> f64 {
        let mut at = vec![0usize; self.items.len()];
        for row in &self.rows {
            for (place, item) in row.iter().enumerate() {
                at[*item] = place;
            }
        }
        let mut between: BTreeMap<(usize, usize), Vec<(usize, usize)>> = BTreeMap::new();
        let (mut length, mut crossings) = (0.0, 0usize);
        for (item, near) in self.near.iter().enumerate() {
            for (other, _) in near {
                let (one, two) = (self.items[item].row, self.items[*other].row);
                if one < two {
                    between
                        .entry((one, two))
                        .or_default()
                        .push((at[item], at[*other]));
                    length += (self.x[item] - self.x[*other]).abs();
                } else if one == two && item < *other {
                    // Un câble le long de sa rangée passe sur ceux qu'il enjambe.
                    crossings += 2 * at[item].abs_diff(at[*other]).saturating_sub(1);
                    length += (self.x[item] - self.x[*other]).abs();
                }
            }
        }
        for ties in between.values_mut() {
            ties.sort_unstable();
            crossings += inversions(ties.iter().map(|(_, bottom)| *bottom).collect());
        }
        crossings as f64 * CROSSING + length
    }

    /// La hauteur de chaque rangée.
    fn heights(&self, feet: &[Foot]) -> Vec<f64> {
        let mut slopes = vec![0f64; self.rows.len()];
        for (item, near) in self.near.iter().enumerate() {
            let row = self.items[item].row;
            for (other, _) in near.iter().filter(|(other, _)| self.items[*other].row == row + 1) {
                slopes[row] = slopes[row].max((self.x[item] - self.x[*other]).abs());
            }
        }
        let mut heights = vec![0.0; self.rows.len()];
        for row in 1..heights.len() {
            let air = feet[row - 1].bottom + feet[row].top + UNDER;
            let slope = (SLOPE * slopes[row - 1]).min(MOST_SLOPE);
            heights[row] = heights[row - 1] + up(air.max(slope).max(ROW), GRID);
        }
        heights
    }
}

/// Combien de paires sont dans le désordre, par un tri par fusion.
fn inversions(mut values: Vec<usize>) -> usize {
    let mut count = 0;
    let mut width = 1;
    while width < values.len() {
        let mut merged = Vec::with_capacity(values.len());
        for pair in values.chunks(2 * width) {
            let (left, right) = pair.split_at(width.min(pair.len()));
            let (mut a, mut b) = (0, 0);
            while a < left.len() || b < right.len() {
                if b == right.len() || (a < left.len() && left[a] <= right[b]) {
                    merged.push(left[a]);
                    a += 1;
                } else {
                    merged.push(right[b]);
                    count += left.len() - a;
                    b += 1;
                }
            }
        }
        values = merged;
        width *= 2;
    }
    count
}

#[cfg(test)]
mod tests {
    use super::inversions;

    #[test]
    fn les_croisements_se_comptent_une_fois() {
        assert_eq!(inversions(vec![]), 0);
        assert_eq!(inversions(vec![1, 2, 2, 3]), 0);
        assert_eq!(inversions(vec![3, 1, 2]), 2);
        assert_eq!(inversions(vec![5, 4, 3, 2, 1]), 10);
    }
}
