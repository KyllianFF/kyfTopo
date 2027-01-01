//! Ce qui se branche au bout : serveurs, postes, bornes, téléphones. Ils se rangent en bloc sous leur switch.

use super::graph::Graph;
use super::rows::Stem;
use super::{Foot, GRID, Role, Tile, spread, up};
use kyf_scene::Point;
use std::cmp::Reverse;
use std::collections::{BTreeMap, VecDeque};

/// Air entre deux équipements d'un bloc, puis entre deux rangées.
const ASIDE: f64 = 20.0;
const UNDER: f64 = 36.0;
/// Entre un équipement et ceux qui sont derrière lui : un ordinateur sous son téléphone.
const BEHIND: f64 = 64.0;
/// Ceux qui sont derrière un même équipement tiennent sur des rangées de cela, au plus.
const MOST_BEHIND: usize = 6;
/// Équipements par rangée, au plus : au-delà, la rangée n'en finit plus.
const MOST_COLUMNS: usize = 64;
/// Au-delà de ces rangées, des câbles droits se cachent de toute façon.
const MOST_STRAIGHT: usize = 12;

/// Les blocs d'un site.
pub struct Leaves {
    /// Ceux qui sont derrière un seul autre, dans l'ordre : ils le suivent.
    behind: Vec<Vec<usize>>,
    /// Tous, du plus proche des switchs au plus lointain.
    far: Vec<usize>,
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

    /// Range chaque bloc sur `rows` rangées, au plus. `None` : ce groupe n'a rien sous lui.
    pub fn sets(&self, graph: &Graph, stems: &[Stem], rows: usize) -> Vec<Option<Set>> {
        // Du plus lointain au plus proche : chacun avec ceux qui sont derrière lui.
        let mut feet: Vec<Foot> = graph.nodes.iter().map(|node| node.foot).collect();
        let mut at = vec![Point::default(); feet.len()];
        for node in self.far.iter().rev() {
            let behind = &self.behind[*node];
            if behind.is_empty() {
                continue;
            }
            let own: Vec<Foot> = behind.iter().map(|node| feet[*node]).collect();
            let grid = Grid::new(&own, columns(own.len(), rows).min(MOST_BEHIND), graph.is_straight);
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
                    let mut set = front(graph, block, stem, &feet, rows);
                    for nodes in &block.shared {
                        share(graph, &mut set.tile, nodes, &feet, rows);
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

/// Combien mettre par rangée pour ne pas dépasser `rows` rangées. Jamais un seul : ce serait une file.
fn columns(count: usize, rows: usize) -> usize {
    count.div_ceil(rows.max(1)).clamp(count.clamp(1, 2), MOST_COLUMNS)
}

/// Ce qui est branché à un groupe de switchs : chacun au-dessus des siens, et ce qu'ils ont en commun au milieu.
fn front(graph: &Graph, block: &Block, stem: &Stem, feet: &[Foot], rows: usize) -> Set {
    let grid = |nodes: &[usize]| {
        let own: Vec<Foot> = nodes.iter().map(|node| feet[*node]).collect();
        let grid = Grid::new(&own, columns(own.len(), rows), graph.is_straight);
        let tile = Tile {
            places: nodes.iter().copied().zip(grid.places).collect(),
            foot: grid.foot,
        };
        (tile, grid.rows)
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
        let (tile, rows) = grid(&block.direct);
        return Set {
            tile,
            rows,
            heads: Vec::new(),
        };
    }
    let middle = own.len().div_ceil(2);
    let mut set = Set {
        tile: Tile::default(),
        rows: 1,
        heads: Vec::new(),
    };
    let mut right: Option<f64> = None;
    let mut add = |set: &mut Set, nodes: &[usize], head: Option<Foot>| {
        let (tile, rows) = if nodes.is_empty() {
            (Tile::default(), 1)
        } else {
            grid(nodes)
        };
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
    set.tile = tile;
    set
}

/// Ajoute dessous ce que plusieurs se partagent, chacun au milieu des siens.
fn share(graph: &Graph, tile: &mut Tile, nodes: &[usize], feet: &[Foot], rows: usize) {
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
    let most = columns(row.len(), rows).max(MOST_BEHIND);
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
            2.0 * GRID,
        );
        let mut grid = Self {
            places: Vec::with_capacity(feet.len()),
            foot: feet.first().copied().unwrap_or_default(),
            rows,
        };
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
                let hidden = |middle: &f64| hidden(&done, pitch, *middle, row.len(), y);
                let all = [between, 0.0, pitch / 2.0, -pitch / 2.0];
                all.into_iter().min_by_key(hidden).unwrap_or(between)
            } else {
                between
            };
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

/// Combien de câbles droits, partis d'au-dessus vers une rangée de `count`, passeraient derrière un équipement déjà posé.
fn hidden(done: &[(f64, usize, f64)], pitch: f64, middle: f64, count: usize, y: f64) -> usize {
    /// La hauteur du switch, et la demi-largeur d'un équipement avec un peu d'air.
    const ABOVE: f64 = 168.0;
    const HALF: f64 = 32.0;
    let first = |middle: f64, count: usize| middle - (count - 1) as f64 / 2.0 * pitch;
    let hides = |x: f64| {
        done.iter().any(|(center, count, height)| {
            let at = x * (height + ABOVE) / (y + ABOVE);
            let from = first(*center, *count);
            let column = ((at - from) / pitch).round().clamp(0.0, (count - 1) as f64);
            (from + column * pitch - at).abs() < HALF
        })
    };
    (0..count)
        .filter(|column| hides(first(middle, count) + *column as f64 * pitch))
        .count()
}
