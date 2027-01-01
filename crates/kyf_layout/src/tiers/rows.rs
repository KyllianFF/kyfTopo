//! Un site, rangée par rangée : le dehors, les pare-feu, le cœur, les switchs, puis ce qui s'y branche, en blocs.
//!
//! L'ordre d'une rangée se cherche par balayages : chacun va vers le milieu de ses voisins du dessus, puis du dessous, et le meilleur
//! ordre vu est gardé. Les places viennent ensuite, au plus près de ce milieu sans que deux se touchent.

use super::graph::Graph;
use super::leaves::{Leaves, Set, TRUNK};
use super::{Foot, GRID, Role, Tile, glance, is_stopped, order, snap, spread, up};
use kyf_scene::Point;
use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;

/// Balayages pour trouver l'ordre, puis pour trouver les places.
const SWEEPS: usize = 10;
const SETTLES: usize = 8;
const PULLS: usize = 24;
/// D'une rangée à la suivante, au moins ; et l'air sous le plus haut.
const ROW: f64 = 168.0;
const UNDER: f64 = 84.0;
/// Entre deux câbles qui courent entre deux rangées, et ce qu'ils laissent au-dessus et au-dessous d'eux.
const TRACK: f64 = 12.0;
const MARGINS: f64 = 40.0;
/// Câbles l'un sous l'autre entre deux rangées, au plus : au-delà, le plan s'étirerait.
const MOST_TRACKS: usize = 40;
/// Un câble droit passe au-dessus du voisin de celui où il va, d'au moins cela. Il lui faut de la hauteur s'il va loin, jusque-là.
const OVER: f64 = 40.0;
const MOST_SLOPE: f64 = 480.0;
/// Air entre deux équipements d'une rangée, puis entre deux blocs.
const ASIDE: f64 = 40.0;
const BETWEEN: f64 = 56.0;
/// Entre deux jumeaux : la place d'un câble et de son étiquette.
const TWINS: f64 = 192.0;
/// Ce que pèse un croisement, en unités du plan.
const CROSSING: f64 = 240.0;
/// Ce que coûtent une rangée de postes de plus, une sorte d'équipements coupée en deux, et un câble droit qui passe sur un équipement.
const EXTRA_ROW: f64 = 150.0;
const BROKEN: f64 = 500.0;
const HIDES: f64 = 90.0;
/// Les premiers coûtent plus : un petit plan n'en a aucun, quitte à s'élargir. Une foule en aura de toute façon.
const FIRST_HIDES: usize = 16;
const FIRST_HIDE: f64 = 210.0;
/// Un switch reste au-dessus de son bloc, avant toute autre envie.
const ATTACHED: f64 = 12.0;
/// Passages réservés aux câbles qui sautent une rangée, au plus.
const MOST_PASSES: usize = 4_000;
/// La moitié d'un passage, puis ce qu'il gagne à chaque câble de plus, jusqu'à celle d'un couloir.
const PASS: f64 = GRID / 2.0;
const STRAND: f64 = 5.0;
/// Équipements par rangée d'un bloc, puis largeurs d'un site coupé.
const COLUMNS: [usize; 18] = [64, 48, 36, 28, 24, 20, 18, 16, 14, 12, 10, 8, 7, 6, 5, 4, 3, 2];
const WIDTHS: [f64; 5] = [3_800.0, 5_600.0, 8_000.0, 12_000.0, 18_000.0];
/// Un étage ne se coupe en plusieurs que s'il est plus large que cela, et si le plan y gagne nettement : les postes d'un morceau
/// passent alors au-dessus des switchs du suivant.
const LONG: f64 = 4_800.0;
const CUT: f64 = 1.25;
/// Et bien plus si les câbles vont tout droit : ils passent alors sur les postes.
const CUT_STRAIGHT: f64 = 2.2;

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
    let first = most.min(COLUMNS[0]);
    let columns = COLUMNS.into_iter().filter(|columns| *columns < first);
    for columns in std::iter::once(first).chain(columns) {
        if is_stopped(stop) {
            return None;
        }
        let sets = site.leaves.sets(graph, &site.stems, columns);
        // Chaque switch d'une paire se place au-dessus des siens.
        let site = site.over(graph, &sets);
        let all = || sets.iter().flatten();
        let rows = all().map(|set| set.rows).max().unwrap_or(1);
        let hides: usize = all().map(|set| set.hides).sum();
        let extra = EXTRA_ROW * (rows - 1) as f64
            + if all().any(|set| set.is_broken) {
                BROKEN
            } else {
                0.0
            }
            + HIDES * hides as f64
            + FIRST_HIDE * hides.min(FIRST_HIDES) as f64;
        let mut web = site.web(&sets);
        web.order();
        web.align();
        let tile = site.tile(&web, &sets);
        let width = tile.width();
        keep(glance(beside * width, tile.height()) + extra, tile);
        for most in WIDTHS.into_iter().filter(|most| width > LONG && *most < width) {
            let tile = site.cut(&web, &sets, most);
            let cut = if graph.is_straight { CUT_STRAIGHT } else { CUT };
            keep(cut * glance(beside * tile.width(), tile.height()) + extra, tile);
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

    /// Du milieu au plus loin d'entre eux.
    fn half(&self) -> f64 {
        self.at.iter().fold(0.0, |far, x| f64::max(far, x.abs()))
    }

    /// Le plus petit écart entre deux d'entre eux ; infini pour un seul.
    fn twins(&self) -> f64 {
        let apart = self.at.windows(2).map(|pair| (pair[1] - pair[0]).abs());
        apart.fold(f64::INFINITY, f64::min)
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
    /// Les groupes reliés au dehors que plusieurs sites se partagent.
    rising: Vec<usize>,
}

/// Le même, une fois ses blocs rangés.
struct Dressed<'a> {
    stems: Vec<Stem>,
    levels: usize,
    ties: &'a [(usize, usize, f64)],
    /// Les groupes reliés au dehors que plusieurs sites se partagent : il est au-dessus de celui-ci.
    rising: &'a [usize],
    is_straight: bool,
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
        let is_shared = |node: usize| graph.nodes[node].role == Role::Outside && own[node].is_none();
        let rising = groups.iter().enumerate();
        let rising = rising.filter(|(_, group)| {
            let mut ties = group.iter().flat_map(|node| &graph.ties[*node]);
            ties.any(|tie| is_shared(tie.to))
        });
        let rising = rising.map(|(rank, _)| rank).collect();
        let leaves = Leaves::new(graph, &groups, &levels);
        Self {
            stems: groups
                .into_iter()
                .zip(levels)
                .map(|(nodes, level)| Stem::new(graph, nodes, level))
                .collect(),
            leaves,
            ties,
            rising,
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
            rising: &self.rising,
            is_straight: graph.is_straight,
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
                    // Des câbles droits s'écartent peu à peu : le passage aussi.
                    let share = if self.is_straight {
                        step as f64 / steps as f64
                    } else {
                        1.0
                    };
                    web.add(from + step, set.trunk.0 * share, set.trunk.1 * share, GRID)
                };
                // Un bloc et ses passages restent droit sous leur switch.
                web.column[item] = rank;
                web.passes.insert((rank, from + step), item);
                web.middle[item] = true;
                web.tie(above, item, ATTACHED);
                above = item;
            }
        }
        let row: Vec<usize> = self.stems.iter().map(|stem| stem.level).collect();
        self.pass(&mut web, &row);
        web
    }

    /// Relie les groupes, et réserve un passage dans les rangées que leurs câbles sautent : droit sous celui du haut, ou droit
    /// au-dessus de celui du bas.
    fn pass(&self, web: &mut Web, row: &[usize]) {
        let sorted = |a: usize, b: usize| if row[a] <= row[b] { (a, b) } else { (b, a) };
        let mut skips = vec![0usize; self.stems.len()];
        for (a, b, _) in self.ties {
            if row[*a].abs_diff(row[*b]) > 1 {
                skips[*a] += 1;
                skips[*b] += 1;
            }
        }
        // Un câble qui vient d'au-dessus du site descend droit sur le sien.
        for stem in self.rising {
            let half = self.stems[*stem].half() + PASS;
            for level in 0..row[*stem] {
                let item = web.add(level, half, half, 0.0);
                web.column[item] = *stem;
                web.passes.insert((*stem, level), item);
                web.tie(*stem, item, 2.0);
            }
        }
        let mut passes = 0;
        for (a, b, count) in self.ties {
            let (top, bottom) = sorted(*a, *b);
            let (from, to) = (row[top], row[bottom]);
            let is_under = skips[top] > skips[bottom];
            web.ties.push(Cord {
                top,
                bottom,
                near: if is_under && to > from + 1 { to - 1 } else { from },
                lines: self.stems[top].nodes.len(),
                half: self.stems[top].half() + self.stems[bottom].half(),
                twins: self.stems[top].twins().min(self.stems[bottom].twins()),
            });
            let mut above = top;
            if to > from + 1 && passes + to - from <= MOST_PASSES {
                passes += to - from;
                let column = if is_under { top } else { bottom };
                for level in from + 1..to {
                    let item = match web.passes.get(&(column, level)).copied() {
                        Some(item) if !self.is_straight => {
                            web.items[item].widen();
                            item
                        }
                        _ => {
                            // Sous une paire, chacun des deux a le sien.
                            let far = if is_under { self.stems[top].half() } else { 0.0 };
                            let item = web.add(level, far + PASS, far + PASS, 0.0);
                            if !self.is_straight {
                                web.column[item] = column;
                                web.passes.insert((column, level), item);
                            }
                            item
                        }
                    };
                    if above != item {
                        web.tie(above, item, 2.0);
                    }
                    above = item;
                }
            }
            web.tie(above, bottom, *count);
        }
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
        let mut airs = self.airs(web);
        if let Some(air) = airs.get_mut(self.levels.saturating_sub(1)) {
            let drops = sets.iter().flatten().map(|set| set.drop.min(MOST_SLOPE));
            *air = drops.fold(*air, f64::max);
        }
        let mut heights = vec![0.0; web.rows.len()];
        for row in 1..heights.len() {
            let air = feet[row - 1].bottom + feet[row].top + UNDER.max(airs[row - 1]);
            heights[row] = heights[row - 1] + up(air.max(ROW), GRID);
        }
        let mut tile = Tile::default();
        for (rank, stem) in self.stems.iter().enumerate() {
            tile.take(&stem.tile(), web.x[rank], heights[stem.level]);
        }
        for (rank, set) in sets.iter().enumerate() {
            if let Some(set) = set {
                tile.take(&set.tile, web.x[rank], heights[self.levels]);
            }
        }
        tile
    }

    /// Ce qu'il faut d'air sous chaque rangée pour les câbles qui y courent.
    fn airs(&self, web: &Web) -> Vec<f64> {
        let mut airs = vec![0.0; web.rows.len()];
        if self.is_straight {
            for cord in &web.ties {
                let (from, to) = (web.items[cord.top].row, web.items[cord.bottom].row);
                if to == from + 1 {
                    airs[from] = f64::max(airs[from], web.slope(cord));
                }
            }
            return airs;
        }
        // Ce que couvrent les câbles de chaque équipement, de gauche à droite : deux qui se recouvrent vont l'un sous l'autre.
        let mut spans: BTreeMap<(usize, usize), (f64, f64, usize)> = BTreeMap::new();
        for cord in &web.ties {
            let (a, b) = (web.x[cord.top], web.x[cord.bottom]);
            let all = spans.entry((cord.near, cord.top)).or_insert((a, a, cord.lines));
            (all.0, all.1) = (all.0.min(b), all.1.max(b));
        }
        let mut edges: Vec<Vec<(f64, isize)>> = vec![Vec::new(); airs.len()];
        for ((near, _), (low, high, lines)) in spans {
            edges[near].push((low - ASIDE, lines as isize));
            edges[near].push((high + ASIDE, -(lines as isize)));
        }
        for (air, edges) in airs.iter_mut().zip(&mut edges) {
            edges.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            let (mut now, mut most) = (0isize, 0isize);
            for (_, lines) in edges {
                now += *lines;
                most = most.max(now);
            }
            if most > 0 {
                *air = MARGINS + most.unsigned_abs().min(MOST_TRACKS) as f64 * TRACK;
            }
        }
        airs
    }

    /// Les blocs d'un site coupé. Là où des câbles descendent plus bas que lui, un bloc s'ouvre en son milieu pour les laisser passer.
    fn opened(&self, sets: &[Option<Set>]) -> Vec<Option<Tile>> {
        let mut has_under = vec![false; self.stems.len()];
        for (a, b, _) in self.ties {
            let is_first = self.stems[*a].level <= self.stems[*b].level;
            has_under[if is_first { *a } else { *b }] = true;
        }
        let open = |(rank, set): (usize, &Option<Set>)| {
            let tile = &set.as_ref()?.tile;
            if self.is_straight || !has_under[rank] {
                return Some(tile.clone());
            }
            let aside = up(self.stems[rank].half() + TRUNK, GRID);
            let side = |x: f64| if x < 0.0 { -aside } else { aside };
            let places = tile.places.iter();
            Some(Tile {
                places: places
                    .map(|(node, at)| (*node, Point::new(at.x + side(at.x), at.y)))
                    .collect(),
                foot: Foot {
                    left: tile.foot.left + aside,
                    right: tile.foot.right + aside,
                    ..tile.foot
                },
            })
        };
        sets.iter().enumerate().map(open).collect()
    }

    /// Le même site, où chaque bloc est sous son switch, et où un étage plus large que `most` continue dessous.
    fn cut(&self, web: &Web, sets: &[Option<Set>], most: f64) -> Tile {
        let tiles: Vec<Option<Tile>> = self.opened(sets);
        let foot = |rank: usize| {
            let own = self.stems[rank].foot;
            tiles[rank]
                .as_ref()
                .map_or(own, |tile| own.with(tile.foot, 0.0, 0.0))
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
        self.pass(&mut cut, &row);
        // Les passages se mettent au milieu, et chaque rangée garde son ordre.
        for (row, shelf) in cut.rows.iter_mut().zip(shelves) {
            let passes = row.iter().copied().filter(|item| *item >= self.stems.len());
            let passes: Vec<usize> = passes.collect();
            let (before, after) = shelf.split_at(shelf.len() / 2);
            *row = before.iter().chain(&passes).chain(after).copied().collect();
        }
        cut.start();
        cut.settle();
        cut.align();

        let airs = self.airs(&cut);
        let mut tile = Tile::default();
        let mut bottom: Option<f64> = None;
        for (rank, shelf) in cut.rows.iter().enumerate() {
            let shelf = || shelf.iter().copied().filter(|item| *item < self.stems.len());
            let top = shelf().map(|rank| self.stems[rank].foot.top).fold(0.0, f64::max);
            let air = rank.checked_sub(1).map_or(0.0, |above| airs[above]);
            let y = bottom.map_or(0.0, |bottom| up(bottom + top + UNDER.max(air), GRID));
            for rank in shelf() {
                tile.take(&self.stems[rank].tile(), cut.x[rank], y);
                if let (Some(own), Some(set)) = (&tiles[rank], &sets[rank]) {
                    let down = up(ROW.max(set.drop.min(MOST_SLOPE)), GRID);
                    tile.take(own, cut.x[rank], y + down);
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
    // Un routeur et la paire de pare-feu où il est branché tiennent chacun le dehors : le routeur est au-dessus. Côte à côte, le câble
    // de l'un des deux passerait sur l'autre.
    let kind = |group: usize| order(graph.nodes[groups[group][0]].kind);
    let is_under = |group: usize| {
        let beside = near[group]
            .iter()
            .filter(|other| role(**other) == Role::Edge && depth[**other] == depth[group]);
        role(group) == Role::Edge && beside.clone().any(|other| kind(*other) < kind(group))
    };
    let keys: Vec<(Role, usize, bool)> = depth
        .iter()
        .enumerate()
        .map(|(group, depth)| (role(group), depth.unwrap_or_default(), is_under(group)))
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

impl Item {
    /// De la place pour un câble de plus.
    fn widen(&mut self) {
        self.left = self.left.max((self.left + STRAND).min(TRUNK));
        self.right = self.right.max((self.right + STRAND).min(TRUNK));
    }
}

/// Les câbles d'un groupe vers un autre, plus bas.
struct Cord {
    top: usize,
    bottom: usize,
    /// La rangée sous laquelle ils courent de côté.
    near: usize,
    /// Combien d'équipements du haut ont les leurs.
    lines: usize,
    /// Du plus loin au milieu de chaque groupe, en tout ; puis le plus petit écart entre deux équipements d'un même groupe.
    half: f64,
    twins: f64,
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
    /// Ceux qui ont le même premier objet sont l'un sous l'autre : un switch, son bloc et leurs passages.
    column: Vec<usize>,
    /// Le passage d'une colonne dans une rangée.
    passes: BTreeMap<(usize, usize), usize>,
    ties: Vec<Cord>,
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
            column: Vec::new(),
            passes: BTreeMap::new(),
            ties: Vec::new(),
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
        self.column.push(item);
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

    /// L'air qu'il faut à un câble droit pour passer au-dessus des voisins de ses deux bouts.
    fn slope(&self, cord: &Cord) -> f64 {
        let (a, b) = (self.x[cord.top], self.x[cord.bottom]);
        let far = (a - b).abs() + cord.half;
        // Le voisin du côté où il va, et ce qui le sépare de ce bout.
        let free = |item: usize, toward: f64| {
            let row = &self.rows[self.items[item].row];
            let at = row.iter().position(|other| *other == item)?;
            let is_right = toward > self.x[item];
            let other = if is_right {
                row.get(at + 1)
            } else {
                at.checked_sub(1).and_then(|at| row.get(at))
            };
            let other = *other?;
            let own = self.items[other];
            let edge = if is_right {
                self.x[other] - own.left
            } else {
                self.x[other] + own.right
            };
            Some((edge - self.x[item]).abs())
        };
        let free = [free(cord.top, b), free(cord.bottom, a)];
        // Un jumeau est aussi sur son chemin.
        let least = free
            .into_iter()
            .flatten()
            .chain([cord.twins - GRID])
            .filter(|free| *free < far)
            .fold(f64::INFINITY, f64::min);
        (OVER * far / least.max(GRID)).min(MOST_SLOPE)
    }

    /// Met droit l'un sous l'autre ce qui est d'une même colonne, puis chacun au plus près de ses voisins. L'ordre vient d'être choisi.
    fn align(&mut self) {
        let count = self.items.len();
        let key: Vec<f64> = (0..count).map(|item| self.x[self.column[item]]).collect();
        let before = |a: &usize, b: &usize| {
            let (a, b) = (self.column[*a], self.column[*b]);
            key[a].total_cmp(&key[b]).then(a.cmp(&b))
        };
        let mut rows = std::mem::take(&mut self.rows);
        for row in &mut rows {
            row.sort_by(before);
        }
        self.rows = rows;
        // Ce que chaque colonne garde avec celles d'avant et d'après, dans toutes ses rangées.
        let mut left: Vec<Vec<(usize, f64)>> = vec![Vec::new(); count];
        let mut right = left.clone();
        for row in &self.rows {
            for pair in row.windows(2) {
                let (a, b, apart) = (
                    self.column[pair[0]],
                    self.column[pair[1]],
                    self.apart(pair[0], pair[1]),
                );
                right[a].push((b, apart));
                left[b].push((a, apart));
            }
        }
        let mut near: Vec<Vec<(usize, f64)>> = vec![Vec::new(); count];
        for (item, own) in self.near.iter().enumerate() {
            let column = self.column[item];
            let others = own.iter().map(|(other, weight)| (self.column[*other], *weight));
            near[column].extend(others.filter(|(other, _)| *other != column));
        }
        let mut order: Vec<usize> = (0..count).filter(|item| self.column[*item] == *item).collect();
        order.sort_by(before);

        let low = |x: &[f64], column: usize| {
            let all = left[column].iter().map(|(other, apart)| x[*other] + apart);
            all.fold(f64::NEG_INFINITY, f64::max)
        };
        let high = |x: &[f64], column: usize| {
            let all = right[column].iter().map(|(other, apart)| x[*other] - apart);
            all.fold(f64::INFINITY, f64::min)
        };
        // Tout pousser à droite, tout pousser à gauche : entre les deux, chacun a sa place aussi.
        let (mut one, mut other) = (key.clone(), key.clone());
        for column in &order {
            one[*column] = key[*column].max(low(&one, *column));
        }
        for column in order.iter().rev() {
            other[*column] = key[*column].min(high(&other, *column));
        }
        let mut x: Vec<f64> = one
            .iter()
            .zip(&other)
            .map(|(a, b)| f64::midpoint(*a, *b))
            .collect();
        let pull = |x: &mut Vec<f64>, column: usize, step: fn(f64) -> f64| {
            let weight: f64 = near[column].iter().map(|(_, weight)| weight).sum();
            if weight > 0.0 {
                let sum: f64 = near[column]
                    .iter()
                    .map(|(other, weight)| x[*other] * weight)
                    .sum();
                let (least, most) = (low(x, column), high(x, column));
                x[column] = step(sum / weight).min(most).max(least);
            }
        };
        for _ in 0..PULLS {
            order
                .iter()
                .for_each(|column| pull(&mut x, *column, |place| place));
            order
                .iter()
                .rev()
                .for_each(|column| pull(&mut x, *column, |place| place));
        }
        // Les écarts sont des multiples du pas : arrondir n'en serre aucun.
        for column in &order {
            x[*column] = snap(x[*column]);
        }
        for _ in 0..3 {
            order.iter().for_each(|column| pull(&mut x, *column, snap));
            order.iter().rev().for_each(|column| pull(&mut x, *column, snap));
        }
        for item in 0..count {
            self.x[item] = x[self.column[item]];
        }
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
