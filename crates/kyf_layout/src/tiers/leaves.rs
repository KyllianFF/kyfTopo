//! Ce qui se branche au bout : serveurs, postes, bornes, téléphones. Ils se rangent en bloc sous leur switch.

use super::graph::Graph;
use super::rows::Stem;
use super::{Foot, GRID, Role, Tile, order, spread, up};
use crate::body::side;
use kyf_model::DeviceSize;
use kyf_scene::Point;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ops::Range;

/// Air entre deux équipements d'un bloc, puis entre deux rangées.
const ASIDE: f64 = 20.0;
const UNDER: f64 = 36.0;
/// Entre un équipement et ceux qui sont derrière lui : un ordinateur sous son téléphone.
const BEHIND: f64 = 64.0;
/// Entre les noms d'une rangée et les équipements de la suivante : un couloir, où passent les câbles de celle-ci.
const CORRIDOR: f64 = 48.0;
/// Demi-largeur du couloir qui descend d'un switch au milieu de ses rangées.
pub const TRUNK: f64 = 32.0;
/// Ce qu'un câble droit laisse au-dessus du voisin de celui où il va.
const OVER: f64 = 40.0;
/// Entre un nom et un câble qui descend à côté, puis entre deux câbles qui arrivent au même équipement.
const CLEAR: f64 = 10.0;
const STRANDS: f64 = 10.0;
/// Une rangée coupée au milieu d'une même sorte d'équipements se lit moins bien ; une longue suite se coupe de toute façon.
const SHORT: usize = 12;
/// Ceux qui sont derrière un même équipement tiennent sur des rangées de cela, au plus.
const MOST_BEHIND: usize = 6;
/// Rangées de ceux que plusieurs switchs se partagent, au plus : il faut à chaque câble sa place entre les noms du dessus, et une
/// troisième rangée n'en ferait pas gagner.
const MOST_SLANTED: usize = 2;
/// Au-delà de ces rangées, des câbles droits se cachent de toute façon.
const MOST_STRAIGHT: usize = 12;

/// Les blocs d'un site.
pub struct Leaves {
    /// Ceux qui sont derrière un seul autre, dans l'ordre : ils le suivent.
    behind: Vec<Vec<usize>>,
    /// Tous, du plus proche des switchs au plus lointain.
    far: Vec<usize>,
    /// Ceux qui en portent un autre avec un voisin, comme deux serveurs leur baie de stockage.
    holds: BTreeSet<usize>,
    /// Le bloc de chaque groupe de switchs.
    blocks: Vec<Block>,
}

/// Ce qui est sous un groupe de switchs.
#[derive(Clone, Default)]
struct Block {
    /// Ceux qui y sont branchés.
    direct: Vec<usize>,
    /// Ceux que plusieurs d'entre eux se partagent, comme une baie de stockage ; puis ceux que ceux-là se partagent.
    shared: Vec<Vec<usize>>,
}

/// Un bloc rangé. Son origine est sous le milieu de ses switchs.
pub struct Set {
    pub tile: Tile,
    /// Rangées de ce qui est branché aux switchs.
    pub rows: usize,
    /// Vrai si une même sorte d'équipements, pourtant peu nombreux, est coupée en deux rangées.
    pub is_broken: bool,
    /// De part et d'autre du milieu, ce que prennent ses câbles au-dessus de lui.
    pub trunk: (f64, f64),
    /// Passages de câbles droits derrière un équipement du bloc ou un nom, et la hauteur qu'il leur faut au-dessus.
    pub hides: usize,
    pub drop: f64,
    /// La place de chaque switch du groupe, au-dessus des siens ; vide, s'ils ont tout en commun.
    pub heads: Vec<f64>,
}

impl Leaves {
    /// `groups` : les groupes de switchs, et `levels` l'étage de chacun, compté du haut.
    pub fn new(graph: &Graph, groups: &[Vec<usize>], levels: &[usize]) -> Self {
        let count = graph.nodes.len();
        let mut home: Vec<Option<usize>> = vec![None; count];
        let mut depth = vec![0usize; count];
        let mut waiting = VecDeque::new();
        for (rank, group) in groups.iter().enumerate() {
            for node in group {
                home[*node] = Some(rank);
                waiting.push_back(*node);
            }
        }
        let mut leaves = Self {
            behind: vec![Vec::new(); count],
            far: Vec::new(),
            holds: BTreeSet::new(),
            blocks: vec![Block::default(); groups.len()],
        };
        let mut seen: Vec<bool> = home.iter().map(Option::is_some).collect();
        while let Some(node) = waiting.pop_front() {
            for tie in &graph.ties[node] {
                if !seen[tie.to] && graph.nodes[tie.to].role == Role::Host {
                    seen[tie.to] = true;
                    depth[tie.to] = depth[node] + 1;
                    waiting.push_back(tie.to);
                    leaves.far.push(tie.to);
                }
            }
        }
        for node in leaves.far.clone() {
            // Ceux qui sont un pas plus près des switchs.
            let near = graph.ties[node]
                .iter()
                .filter(|tie| home[tie.to].is_some() && depth[tie.to] + 1 == depth[node]);
            let near: Vec<_> = near.collect();
            if depth[node] == 1 {
                // Branché à plusieurs switchs, il va sous le plus bas.
                let best = near.iter().filter_map(|tie| Some((home[tie.to]?, *tie)));
                let best = best.max_by_key(|(group, tie)| (levels[*group], tie.cables, Reverse(tie.to)));
                if let Some((group, _)) = best {
                    home[node] = Some(group);
                    leaves.blocks[group].direct.push(node);
                }
            } else if let [only] = near[..] {
                home[node] = home[only.to];
                leaves.behind[only.to].push(node);
            } else if let Some(group) = near.first().and_then(|tie| home[tie.to]) {
                home[node] = Some(group);
                leaves.holds.extend(near.iter().map(|tie| tie.to));
                let shared = &mut leaves.blocks[group].shared;
                let level = depth[node] - 2;
                if shared.len() <= level {
                    shared.resize(level + 1, Vec::new());
                }
                shared[level].push(node);
            }
        }
        leaves.sort();
        leaves
    }

    /// Par rôle, puis par nom.
    fn sort(&mut self) {
        let blocks = self.blocks.iter_mut().flat_map(|block| {
            block.shared.retain(|shared| !shared.is_empty());
            std::iter::once(&mut block.direct).chain(&mut block.shared)
        });
        for nodes in self.behind.iter_mut().chain(blocks) {
            nodes.sort_unstable();
        }
    }

    /// Combien d'équipements sont branchés au groupe qui en a le plus.
    pub fn most(&self) -> usize {
        let counts = self.blocks.iter().map(|block| block.direct.len());
        counts.max().unwrap_or_default()
    }

    /// Range chaque bloc à `most` équipements par rangée, au plus. `None` : ce groupe n'a rien sous lui.
    pub fn sets(&self, graph: &Graph, stems: &[Stem], most: usize) -> Vec<Option<Set>> {
        // Du plus lointain au plus proche : chacun avec ceux qui sont derrière lui.
        let mut feet: Vec<Foot> = graph.nodes.iter().map(|node| node.foot).collect();
        // Un câble descend de celui-là : son nom va à côté.
        let has_under = |node: usize| !self.behind[node].is_empty() || self.holds.contains(&node);
        for node in self.far.iter().copied().filter(|node| has_under(*node)) {
            feet[node] = graph.nodes[node].aside;
        }
        let mut at = vec![Point::default(); feet.len()];
        for node in self.far.iter().rev() {
            let behind = &self.behind[*node];
            if behind.is_empty() {
                continue;
            }
            let own: Vec<Foot> = behind.iter().map(|node| feet[*node]).collect();
            let grid = Grid::new(&own, MOST_BEHIND, graph.is_straight);
            let under = up(feet[*node].bottom + grid.foot.top + BEHIND, GRID);
            for (node, place) in behind.iter().zip(&grid.places) {
                at[*node] = Point::new(place.x, place.y + under);
            }
            feet[*node] = feet[*node].with(grid.foot, 0.0, under);
        }
        let blocks = self.blocks.iter().zip(stems);
        blocks
            .map(|(block, stem)| {
                (!block.direct.is_empty()).then(|| {
                    let mut set = front(graph, block, stem, &feet, most);
                    for nodes in &block.shared {
                        share(graph, &mut set.tile, nodes, &feet, most);
                    }
                    // Ceux de derrière suivent ; la liste grandit pendant qu'on la lit.
                    let mut next = 0;
                    while let Some((node, place)) = set.tile.places.get(next).copied() {
                        next += 1;
                        for node in &self.behind[node] {
                            let own = at[*node];
                            let place = Point::new(place.x + own.x, place.y + own.y);
                            set.tile.places.push((*node, place));
                        }
                    }
                    set
                })
            })
            .collect()
    }
}

/// Coupe une suite en rangées de `most` au plus, presque égales. Chaque sorte d'équipements a les siennes, si cela n'en ajoute
/// aucune ; sinon elles se suivent, et le second résultat dit si l'une d'elles est coupée sans être bien longue.
fn cut(graph: &Graph, nodes: &[usize], most: usize) -> (Vec<Range<usize>>, bool) {
    let kind = |node: &usize| order(graph.nodes[*node].kind);
    let even = |from: usize, count: usize| {
        let rows = count.div_ceil(most.max(1)).max(1);
        let wide = count.div_ceil(rows).max(1);
        (0..rows).map(move |row| from + (row * wide).min(count)..from + ((row + 1) * wide).min(count))
    };
    let plain: Vec<Range<usize>> = even(0, nodes.len()).collect();
    let (mut sorted, mut from) = (Vec::new(), 0);
    let mut is_broken = false;
    for own in nodes.chunk_by(|a, b| kind(a) == kind(b)) {
        sorted.extend(even(from, own.len()));
        let last = from + own.len() - 1;
        is_broken |=
            own.len() <= SHORT && !plain.iter().any(|row| row.contains(&from) && row.contains(&last));
        from += own.len();
    }
    if sorted.len() > plain.len() {
        return (plain, is_broken);
    }
    let is_broken = nodes
        .chunk_by(|a, b| kind(a) == kind(b))
        .any(|own| own.len() > most && own.len() <= SHORT);
    (sorted, is_broken)
}

/// Des rangées l'une sous l'autre, coupées en leur milieu par un couloir où descendent les câbles ; ceux d'une rangée courent
/// juste au-dessus d'elle. Aucun ne passe donc sur un équipement, ni sur un nom.
fn shelves(graph: &Graph, nodes: &[usize], feet: &[Foot], most: usize) -> (Tile, usize, bool) {
    let (rows, is_broken) = cut(graph, nodes, most);
    let widest = |own: fn(&Foot) -> f64| nodes.iter().map(|node| own(&feet[*node])).fold(0.0, f64::max);
    let (left, right) = (widest(|foot| foot.left), widest(|foot| foot.right));
    let pitch = up(left + right + ASIDE, GRID);
    // Du milieu au premier de chaque côté.
    let beside = up(left.max(right) + TRUNK, GRID / 2.0);
    let mut tile = Tile::default();
    let (mut y, mut above) = (0.0, None);
    for (rank, row) in rows.iter().enumerate() {
        let own = &nodes[row.clone()];
        let top = own.iter().map(|node| feet[*node].top).fold(0.0, f64::max);
        if let Some(above) = above {
            y += up(above + CORRIDOR + top, GRID);
        }
        above = Some(own.iter().map(|node| feet[*node].bottom).fold(0.0, f64::max));
        // Rien ne descend plus bas que la dernière : impaire, elle se centre.
        let is_last = rank + 1 == rows.len();
        let is_whole = rows.len() == 1 || (is_last && own.len() % 2 == 1);
        let half = own.len().div_ceil(2);
        for (column, node) in own.iter().enumerate() {
            let x = if is_whole {
                (column as f64 - (own.len() - 1) as f64 / 2.0) * pitch
            } else if column < half {
                -beside - (half - 1 - column) as f64 * pitch
            } else {
                beside + (column - half) as f64 * pitch
            };
            let one = Tile {
                places: vec![(*node, Point::default())],
                foot: feet[*node],
            };
            tile.take(&one, x, y);
        }
    }
    (tile, rows.len(), is_broken)
}

/// Ceux que plusieurs switchs se partagent. Leurs câbles viennent de plusieurs côtés : chacun descend droit sur le sien, entre les
/// noms des rangées du dessus. L'ordre va de gauche à droite.
fn slanted(graph: &Graph, nodes: &[usize], feet: &[Foot], most: usize) -> (Tile, usize, bool) {
    let rows = nodes.len().div_ceil(most.max(1)).clamp(1, MOST_SLANTED);
    let widest = |own: fn(&Foot) -> f64| nodes.iter().map(|node| own(&feet[*node])).fold(0.0, f64::max);
    let (left, right) = (widest(|foot| foot.left), widest(|foot| foot.right));
    let cables = nodes
        .iter()
        .map(|node| graph.ties[*node].len())
        .max()
        .unwrap_or(1);
    let strands = ((cables.max(1) - 1) as f64 * STRANDS).min(40.0);
    // Ce qui sépare une rangée de la précédente, puis un tour complet du suivant.
    let first = right + CLEAR + strands / 2.0;
    let shift = |row: usize| {
        if row == 0 {
            0.0
        } else {
            first + (row - 1) as f64 * (strands + CLEAR)
        }
    };
    let pitch = if rows == 1 {
        up(left + right + ASIDE, GRID)
    } else {
        up(shift(rows - 1) + strands / 2.0 + CLEAR + left, GRID)
    };
    let top = widest(|foot| foot.top);
    let down = up(widest(|foot| foot.bottom) + top + UNDER, GRID);
    let mut tile = Tile::default();
    for (rank, node) in nodes.iter().enumerate() {
        let one = Tile {
            places: vec![(*node, Point::default())],
            foot: feet[*node],
        };
        let row = rank % rows;
        tile.take(&one, (rank / rows) as f64 * pitch + shift(row), row as f64 * down);
    }
    let ends = tile.places.iter().map(|(_, at)| at.x);
    let (low, high) = ends.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), x| {
        (low.min(x), high.max(x))
    });
    let mut centered = Tile::default();
    centered.take(&tile, -up(f64::midpoint(low, high), GRID / 2.0), 0.0);
    (centered, rows, rows > 1 && nodes.len() <= SHORT)
}

/// Ce qui est branché à un groupe de switchs : chacun au-dessus des siens, et ce qu'ils ont en commun au milieu.
fn front(graph: &Graph, block: &Block, stem: &Stem, feet: &[Foot], most: usize) -> Set {
    // `is_common` : plusieurs switchs se les partagent.
    let grid = |nodes: &[usize], is_common: bool| {
        if graph.is_straight {
            let own: Vec<Foot> = nodes.iter().map(|node| feet[*node]).collect();
            let grid = Grid::new(&own, most.max(2), true);
            let tile = Tile {
                places: nodes.iter().copied().zip(grid.places).collect(),
                foot: grid.foot,
            };
            let is_broken = grid.rows > 1 && nodes.len() <= SHORT;
            (tile, grid.rows, is_broken, grid.hides, grid.drop)
        } else {
            let (tile, rows, is_broken) = if is_common {
                slanted(graph, nodes, feet, most)
            } else {
                shelves(graph, nodes, feet, most)
            };
            (tile, rows, is_broken, 0, 0.0)
        }
    };
    let mut own: Vec<Vec<usize>> = vec![Vec::new(); stem.nodes.len()];
    let mut common = Vec::new();
    for node in &block.direct {
        let mut heads = graph.ties[*node]
            .iter()
            .filter_map(|tie| stem.nodes.binary_search(&tie.to).ok());
        match (heads.next(), heads.next()) {
            (Some(head), None) => own[head].push(*node),
            _ => common.push(*node),
        }
    }
    if stem.nodes.len() < 2 || own.iter().all(Vec::is_empty) {
        let is_common = stem.nodes.len() > 1;
        let (tile, rows, is_broken, hides, drop) = grid(&block.direct, is_common);
        let is_narrow = !is_common && !graph.is_straight;
        return Set {
            trunk: if is_narrow {
                (TRUNK, TRUNK)
            } else {
                (tile.foot.left, tile.foot.right)
            },
            tile,
            rows,
            is_broken,
            hides,
            drop,
            heads: Vec::new(),
        };
    }
    let middle = own.len().div_ceil(2);
    let mut set = Set {
        tile: Tile::default(),
        rows: 1,
        is_broken: false,
        trunk: (0.0, 0.0),
        hides: 0,
        drop: 0.0,
        heads: Vec::new(),
    };
    let mut right: Option<f64> = None;
    let mut add = |set: &mut Set, nodes: &[usize], head: Option<Foot>| {
        let (tile, rows, is_broken, hides, drop) = if nodes.is_empty() {
            (Tile::default(), 1, false, 0, 0.0)
        } else {
            grid(nodes, head.is_none())
        };
        set.is_broken |= is_broken;
        set.hides += hides;
        set.drop = set.drop.max(drop);
        let foot = head.map_or(tile.foot, |head| head.with(tile.foot, 0.0, 0.0));
        let x = right.map_or(0.0, |right| up(right + foot.left + 2.0 * ASIDE, GRID));
        right = Some(x + foot.right);
        if !nodes.is_empty() {
            set.tile.take(&tile, x, 0.0);
        }
        set.rows = set.rows.max(rows);
        if head.is_some() {
            set.heads.push(x);
        }
    };
    for (rank, nodes) in own.iter().enumerate() {
        if rank == middle && !common.is_empty() {
            add(&mut set, &common, None);
        }
        add(&mut set, nodes, Some(graph.nodes[stem.nodes[rank]].foot));
    }
    let (first, last) = (set.heads[0], set.heads[set.heads.len() - 1]);
    let center = super::snap(f64::midpoint(first, last));
    for head in &mut set.heads {
        *head -= center;
    }
    let mut tile = Tile::default();
    tile.take(&set.tile, -center, 0.0);
    set.trunk = (tile.foot.left, tile.foot.right);
    set.tile = tile;
    set
}

/// Ajoute dessous ce que plusieurs se partagent, chacun au milieu des siens.
fn share(graph: &Graph, tile: &mut Tile, nodes: &[usize], feet: &[Foot], most: usize) {
    let places: BTreeMap<usize, f64> = tile.places.iter().map(|(node, at)| (*node, at.x)).collect();
    let middle = |node: usize| {
        let near: Vec<f64> = graph.ties[node]
            .iter()
            .filter_map(|tie| places.get(&tie.to).copied())
            .collect();
        near.iter().sum::<f64>() / near.len().max(1) as f64
    };
    let mut row: Vec<(f64, usize)> = nodes.iter().map(|node| (middle(*node), *node)).collect();
    row.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let own: Vec<Foot> = row.iter().map(|(_, node)| feet[*node]).collect();
    let top = own.iter().map(|foot| foot.top).fold(0.0, f64::max);
    let under = up(tile.foot.bottom + top + BEHIND, GRID);
    let most = most.max(MOST_BEHIND);
    if row.len() > most {
        let grid = Grid::new(&own, most, graph.is_straight);
        let grid = Tile {
            places: row.iter().map(|(_, node)| *node).zip(grid.places).collect(),
            foot: grid.foot,
        };
        tile.take(&grid, 0.0, under);
        return;
    }
    let want: Vec<(f64, f64)> = row.iter().map(|(place, _)| (*place, 1.0)).collect();
    let places = spread(&want, |rank| {
        up(own[rank - 1].right + own[rank].left + ASIDE, GRID)
    });
    for (((_, node), foot), x) in row.iter().zip(own).zip(places) {
        let one = Tile {
            places: vec![(*node, Point::default())],
            foot,
        };
        tile.take(&one, x, under);
    }
}

/// Des places en colonnes égales, autour du milieu de la première rangée.
pub struct Grid {
    pub places: Vec<Point>,
    pub foot: Foot,
    pub rows: usize,
    /// Câbles droits, venus du milieu au-dessus, qui passeraient derrière un équipement ou un nom.
    pub hides: usize,
    /// La hauteur qu'il leur faut pour passer au-dessus des voisins de la première rangée.
    pub drop: f64,
}

impl Grid {
    /// Une rangée sur deux est décalée d'un demi-pas : le câble d'un équipement du bas passe entre ceux du haut. Si les câbles vont
    /// tout droit, le décalage est celui qui en laisse passer le plus.
    pub fn new(feet: &[Foot], columns: usize, is_straight: bool) -> Self {
        let rows = feet.len().div_ceil(columns.max(1)).max(1);
        // Des rangées presque égales : 9 se rangent en 5 et 4, et non en 8 et 1.
        let columns = feet.len().div_ceil(rows).max(1);
        let widest = |own: fn(&Foot) -> f64| feet.iter().map(own).fold(0.0, f64::max);
        let pitch = up(
            widest(|foot| foot.left) + widest(|foot| foot.right) + ASIDE,
            // Une rangée sur deux se décale d'un demi-pas.
            if rows > 1 { 2.0 * GRID } else { GRID },
        );
        let name = Name {
            half: widest(|foot| foot.left.max(foot.right)),
            under: widest(|foot| foot.bottom) - 8.0,
        };
        let mut grid = Self {
            places: Vec::with_capacity(feet.len()),
            foot: feet.first().copied().unwrap_or_default(),
            rows,
            hides: 0,
            drop: 0.0,
        };
        let half = (columns.saturating_sub(1)) as f64 / 2.0 * pitch;
        if columns > 2 {
            grid.drop = OVER * half / (pitch - side(DeviceSize::Normal) / 2.0);
        }
        let (mut y, mut above) = (0.0, None);
        // Le milieu et le nombre de chaque rangée déjà posée, et sa hauteur.
        let mut done: Vec<(f64, usize, f64)> = Vec::new();
        for (rank, row) in feet.chunks(columns).enumerate() {
            let top = row.iter().map(|foot| foot.top).fold(0.0, f64::max);
            if let Some(above) = above {
                y += up(above + top + UNDER, GRID);
            }
            above = Some(row.iter().map(|foot| foot.bottom).fold(0.0, f64::max));
            let is_even = (columns - row.len()).is_multiple_of(2);
            let between = if rank.is_multiple_of(2) == is_even {
                0.0
            } else {
                pitch / 2.0
            };
            let middle = if rank == 0 {
                0.0
            } else if is_straight && rows <= MOST_STRAIGHT {
                let hidden = |middle: &f64| hidden(&done, name, pitch, *middle, row.len(), y);
                let all = [between, 0.0, pitch / 2.0, -pitch / 2.0];
                all.into_iter().min_by_key(hidden).unwrap_or(between)
            } else {
                between
            };
            if is_straight && rank > 0 {
                grid.hides += hidden(&done, name, pitch, middle, row.len(), y);
            }
            done.push((middle, row.len(), y));
            for (column, foot) in row.iter().enumerate() {
                let x = middle + (column as f64 - (row.len() - 1) as f64 / 2.0) * pitch;
                grid.places.push(Point::new(x, y));
                grid.foot = grid.foot.with(*foot, x, y);
            }
        }
        grid
    }
}

/// La place d'un nom sous son équipement : sa demi-largeur, et jusqu'où il descend.
#[derive(Clone, Copy)]
struct Name {
    half: f64,
    under: f64,
}

/// Combien de câbles droits, partis d'au-dessus vers une rangée de `count`, passeraient derrière un équipement déjà posé ou son nom.
fn hidden(done: &[(f64, usize, f64)], name: Name, pitch: f64, middle: f64, count: usize, y: f64) -> usize {
    /// La hauteur du switch, et la demi-largeur d'un équipement avec un peu d'air.
    const ABOVE: f64 = 168.0;
    const HALF: f64 = 32.0;
    let first = |middle: f64, count: usize| middle - (count - 1) as f64 / 2.0 * pitch;
    let hides = |x: f64| {
        done.iter().any(|(center, count, height)| {
            let from = first(*center, *count);
            [(0.0, HALF), (name.under, name.half)]
                .iter()
                .any(|(under, half)| {
                    let at = x * (height + under + ABOVE) / (y + ABOVE);
                    let column = ((at - from) / pitch).round().clamp(0.0, (count - 1) as f64);
                    (from + column * pitch - at).abs() < *half
                })
        })
    };
    (0..count)
        .filter(|column| hides(first(middle, count) + *column as f64 * pitch))
        .count()
}
