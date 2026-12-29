//! Les câbles parallèles et les agrégats : quels câbles vont ensemble, combien de traits chacun montre, et leur écart.

use crate::groups::Groups;
use crate::number::distance;
use kyf_model::{CableShape, Document, End, Landing, Link, ObjectId};
use kyf_scene::Point;
use kyf_scene::path::Ellipse;
use std::collections::HashMap;

/// Écart entre deux câbles.
const CABLE_STEP: f64 = 16.0;
/// Écart entre deux traits d'un même agrégat.
pub const STRAND_STEP: f64 = 8.0;
/// Traits d'un câble, au plus : un agrégat de nombreux ports reste lisible.
const MAX_STRANDS: usize = 8;

/// Ce qui fait que deux câbles partagent une ellipse : les mêmes agrégats, et le même tracé.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct BundleKey {
    /// Rangs des agrégats des deux bouts, le plus petit d'abord : le sens du câble ne compte pas.
    ends: [Option<usize>; 2],
    angled: bool,
    /// Le palier placé à la main : son sens et sa place.
    landing: Option<(bool, u64)>,
    /// Un câble qui a ses points de passage est seul.
    own: Option<usize>,
}

/// La place d'un câble dans un agrégat.
#[derive(Clone, Copy)]
pub struct Bundle {
    pub key: BundleKey,
    /// Ses traits : un par interface de l'agrégat, si ce câble est le seul à le représenter.
    pub strands: usize,
}

impl Bundle {
    /// Demi-largeur de ses traits.
    pub fn half(&self) -> f64 {
        (self.strands - 1) as f64 * STRAND_STEP / 2.0
    }
}

/// L'agrégat de chaque câble, dans l'ordre du document. `None` pour un câble ordinaire.
pub fn bundles(document: &Document, shape: impl Fn(&Link) -> CableShape) -> Vec<Option<Bundle>> {
    let aggregates = document.aggregates();
    let mut owner: HashMap<(&ObjectId, &ObjectId), usize> = HashMap::new();
    for (rank, aggregate) in aggregates.iter().enumerate() {
        for member in &aggregate.members {
            owner.entry((&aggregate.device, member)).or_insert(rank);
        }
    }
    let find = |end: &End| owner.get(&(&end.device, end.interface.as_ref()?)).copied();
    let ends = |link: &Link| {
        let mut found = [find(&link.a), find(&link.b)];
        found.sort_unstable();
        (found != [None, None]).then_some(found)
    };
    let mut cables: HashMap<_, usize> = HashMap::new();
    for pair in document.links().iter().filter_map(ends) {
        *cables.entry(pair).or_default() += 1;
    }
    let bundle = |(rank, link): (usize, &Link)| {
        let ends = ends(link)?;
        let members = ends.iter().flatten().filter_map(|rank| aggregates.get(*rank));
        let ports = members
            .map(|aggregate| aggregate.members.len())
            .max()
            .unwrap_or(1);
        Some(Bundle {
            key: BundleKey {
                ends,
                angled: shape(link) == CableShape::Angled,
                // Ajouter zéro réunit les deux zéros.
                landing: link.landing.map(|landing| match landing {
                    Landing::Horizontal(place) => (true, (place + 0.0).to_bits()),
                    Landing::Vertical(place) => (false, (place + 0.0).to_bits()),
                }),
                own: (!link.waypoints.is_empty()).then_some(rank),
            },
            strands: if cables.get(&ends) == Some(&1) {
                ports.clamp(1, MAX_STRANDS)
            } else {
                1
            },
        })
    };
    document.links().iter().enumerate().map(bundle).collect()
}

/// L'écart de chaque câble à l'axe de sa paire. Un agrégat est réuni à la place de son premier câble.
///
/// `pair` : les deux équipements d'un câble, toujours dans le même ordre ; `None` pour un câble qui a ses points de
/// passage. `way` : 1 si le câble va du premier au second, −1 sinon.
pub fn spreads(
    bundles: &[Option<Bundle>],
    pair: impl Fn(usize) -> Option<(usize, usize)>,
    way: impl Fn(usize) -> f64,
) -> Vec<f64> {
    let mut spreads = vec![0.0; bundles.len()];
    let pairs = Groups::new((0..bundles.len()).filter_map(|rank| Some((pair(rank)?, rank))));
    for group in pairs.iter().filter(|group| group.len() > 1) {
        // Un câble ordinaire est un groupe à lui seul.
        let ordered = Groups::new(group.iter().map(|rank| {
            let key = bundles[*rank].map(|bundle| bundle.key);
            ((key, key.is_none().then_some(*rank)), *rank)
        }));
        let mut cursor = 0.0;
        for (place, bundle) in ordered.iter().enumerate() {
            for (rank_in, rank) in bundle.iter().enumerate() {
                if rank_in > 0 {
                    cursor += STRAND_STEP;
                } else if place > 0 {
                    cursor += CABLE_STEP;
                }
                let half = bundles[*rank].map_or(0.0, |bundle| bundle.half());
                spreads[*rank] = cursor + half;
                cursor += half * 2.0;
            }
        }
        for rank in group {
            // Le même côté pour tous : la gauche d'un câble dépend du bout dont il part.
            spreads[*rank] = (spreads[*rank] - cursor / 2.0) * way(*rank) + 0.0;
        }
    }
    spreads
}

/// Demi-axe de l'ellipse le long du câble.
const RING_DEPTH: f64 = 5.0;
/// Ce qu'il faut entre le centre de l'ellipse et un coin.
const RING_ROOM: f64 = RING_DEPTH + 9.0;

/// L'ellipse d'un agrégat, sur l'axe de ses câbles. `width` : l'écart entre ses deux traits extrêmes.
///
/// Elle est au milieu du tracé si c'est sur un segment, loin d'un coin ; sinon au milieu du plus long segment.
pub fn ring(axis: &[Point], width: f64) -> Ellipse {
    let radii = (12f64.max(width / 2.0 + 8.0), RING_DEPTH);
    let segments = || {
        axis.windows(2).map(|ends| {
            let (a, b) = (ends[0], ends[1]);
            (a, b, distance(a, b))
        })
    };
    let place = |(a, b, length): (Point, Point, f64), at: f64| {
        let share = if length > 0.0 { at / length } else { 0.0 };
        Ellipse {
            center: Point::new(a.x + (b.x - a.x) * share, a.y + (b.y - a.y) * share),
            radii,
            // En travers du câble.
            angle: if length > 0.0 {
                (b.x - a.x).atan2(-(b.y - a.y)).to_degrees()
            } else {
                -90.0
            },
        }
    };
    let mut rest = segments().map(|(_, _, length)| length).sum::<f64>() / 2.0;
    for segment in segments() {
        if rest <= segment.2 {
            if axis.len() == 2 || (rest >= RING_ROOM && segment.2 - rest >= RING_ROOM) {
                return place(segment, rest);
            }
            break;
        }
        rest -= segment.2;
    }
    let origin = axis.first().copied().unwrap_or_default();
    let longest = segments().fold(
        (origin, origin, 0.0),
        |best, one| if one.2 > best.2 { one } else { best },
    );
    place(longest, longest.2 / 2.0)
}
