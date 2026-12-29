//! Les dessins d'équipement à l'écran.
//!
//! Chaque dessin est rendu en image à la taille exacte où il paraît, puis posé pixel pour pixel. Pendant un
//! zoom, on prend le palier juste au-dessus, réduit d'un cinquième au plus : rien n'est jamais agrandi, et le
//! rendu exact vient à l'arrêt. Les petits paliers tiennent dans une seule texture, donc en un seul appel de dessin.

use eframe::egui::{
    self, ColorImage, Pos2, Rect, TextureHandle, TextureId, TextureOptions, epaint::Mesh, pos2, vec2,
};
use kyf_app::catalog::find_or_generic;
use resvg::{tiny_skia, usvg};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Les paliers, en pixels physiques.
const TIERS: [u32; 16] = [
    16, 20, 25, 32, 40, 50, 64, 80, 100, 128, 160, 200, 256, 320, 400, 512,
];
/// Jusqu'à cette taille, tous les types partagent une texture, gardée en mémoire. Au-delà, une texture par type.
const SHARED_UP_TO: u32 = 160;
/// Temps de rendu permis par image. Au-delà, l'ancien palier sert encore un instant.
const BUDGET: Duration = Duration::from_millis(3);

/// Un type d'équipement prêt à être rendu.
struct Kind {
    /// `None` si le dessin est illisible : le carré de couleur le remplace.
    tree: Option<usvg::Tree>,
    color: egui::Color32,
}

/// Les dessins d'une taille.
struct Tier {
    side: u32,
    textures: Vec<Option<TextureHandle>>,
    ready: Vec<bool>,
}

/// Une image prête à poser.
#[derive(Clone, Copy)]
pub struct Sprite {
    /// La texture qui la contient.
    pub texture: TextureId,
    /// Sa place dans la texture.
    pub uv: Rect,
}

/// Les dessins des types présents dans le schéma.
pub struct Drawings {
    /// Rang de chaque dessin, par sa clé dans le catalogue : tous les types inconnus partagent le même.
    ranks: HashMap<&'static str, usize>,
    kinds: Vec<Kind>,
    columns: u32,
    tiers: Vec<Tier>,
    target: u32,
    started: Instant,
    late: bool,
}

impl Drawings {
    /// Prépare les types d'un schéma. Rien n'est encore rendu.
    pub fn new<'a>(used: impl IntoIterator<Item = &'a Arc<str>>) -> Self {
        let mut ranks = HashMap::new();
        let mut kinds = Vec::new();
        for kind in used {
            let device = find_or_generic(kind);
            if ranks.contains_key(device.key) {
                continue;
            }
            ranks.insert(device.key, kinds.len());
            let [red, green, blue] = device.color;
            kinds.push(Kind {
                tree: usvg::Tree::from_str(
                    device.svg,
                    &usvg::Options::default(),
                    &usvg::Resolvers::default(),
                )
                .ok(),
                color: egui::Color32::from_rgb(red, green, blue),
            });
        }
        let columns = (kinds.len() as f64).sqrt().ceil().max(1.0) as u32;
        Self {
            ranks,
            kinds,
            columns,
            tiers: Vec::new(),
            target: 0,
            started: Instant::now(),
            late: false,
        }
    }

    /// Commence une image où les dessins font `side` pixels physiques. `moving` : un zoom est en cours.
    pub fn begin(&mut self, side: f64, moving: bool) {
        let exact = side.round().max(1.0) as u32;
        let target = if moving {
            TIERS.into_iter().find(|tier| *tier >= exact).unwrap_or(exact)
        } else {
            exact
        };
        self.started = Instant::now();
        self.late = false;
        if target != self.target {
            let previous = std::mem::replace(&mut self.target, target);
            self.tiers.retain(|tier| {
                let shared = tier.side <= SHARED_UP_TO && TIERS.contains(&tier.side);
                shared || tier.side == target || tier.side == previous
            });
        }
    }

    /// Vrai si un dessin attend encore sa bonne taille : il faut une image de plus.
    pub fn late(&self) -> bool {
        self.late
    }

    /// La couleur d'un type quand il est trop petit pour être dessiné.
    pub fn color(&self, kind: &str) -> egui::Color32 {
        self.ranks
            .get(find_or_generic(kind).key)
            .and_then(|rank| self.kinds.get(*rank))
            .map_or(egui::Color32::GRAY, |kind| kind.color)
    }

    /// L'image d'un type, à la taille voulue ou à la plus proche déjà prête.
    pub fn sprite(&mut self, ctx: &egui::Context, kind: &str) -> Option<Sprite> {
        let rank = *self.ranks.get(find_or_generic(kind).key)?;
        if let Some(sprite) = self.ready(rank, |tier| tier.side == self.target) {
            return Some(sprite);
        }
        let nearest = self.ready(rank, |_| true);
        if nearest.is_some() && self.started.elapsed() > BUDGET {
            self.late = true;
            return nearest;
        }
        self.render(ctx, rank).or(nearest)
    }

    /// Le palier prêt le plus proche de la taille voulue, parmi ceux que `accept` retient.
    fn ready(&self, rank: usize, accept: impl Fn(&Tier) -> bool) -> Option<Sprite> {
        let gap = |tier: &Tier| (f64::from(tier.side) / f64::from(self.target)).ln().abs();
        self.tiers
            .iter()
            .filter(|tier| tier.ready.get(rank) == Some(&true) && accept(tier))
            .min_by(|a, b| gap(a).total_cmp(&gap(b)))
            .and_then(|tier| self.place(tier, rank))
    }

    fn place(&self, tier: &Tier, rank: usize) -> Option<Sprite> {
        let (slot, [x, y]) = self.slot(tier.side, rank);
        let texture = tier.textures.get(slot)?.as_ref()?;
        let size = texture.resolution_vec2();
        let min = vec2(x as f32, y as f32) / size;
        let max = vec2((x + tier.side) as f32, (y + tier.side) as f32) / size;
        Some(Sprite {
            texture: texture.id(),
            uv: Rect::from_min_max(min.to_pos2(), max.to_pos2()),
        })
    }

    /// La texture d'un type et le coin de son dessin. Un pixel vide entoure chaque dessin.
    fn slot(&self, side: u32, rank: usize) -> (usize, [u32; 2]) {
        if side <= SHARED_UP_TO {
            let rank = rank as u32;
            let corner = |place: u32| place * (side + 2) + 1;
            (0, [corner(rank % self.columns), corner(rank / self.columns)])
        } else {
            (rank, [1, 1])
        }
    }

    fn render(&mut self, ctx: &egui::Context, rank: usize) -> Option<Sprite> {
        let side = self.target;
        let (slot, [x, y]) = self.slot(side, rank);
        let image = rasterize(self.kinds.get(rank)?.tree.as_ref()?, side)?;
        let count = self.kinds.len() as u32;
        let size = if side <= SHARED_UP_TO {
            [
                self.columns * (side + 2),
                count.div_ceil(self.columns) * (side + 2),
            ]
        } else {
            [side + 2, side + 2]
        };
        let place = match self.tiers.iter().position(|tier| tier.side == side) {
            Some(place) => place,
            None => {
                self.tiers.push(Tier {
                    side,
                    textures: Vec::new(),
                    ready: vec![false; self.kinds.len()],
                });
                self.tiers.len() - 1
            }
        };
        let tier = self.tiers.get_mut(place)?;
        if tier.textures.len() <= slot {
            tier.textures.resize(slot + 1, None);
        }
        let texture = tier.textures.get_mut(slot)?.get_or_insert_with(|| {
            let blank = ColorImage::filled(size.map(|side| side as usize), egui::Color32::TRANSPARENT);
            ctx.load_texture(format!("dessins-{side}-{slot}"), blank, TextureOptions::LINEAR)
        });
        texture.set_partial([x as usize, y as usize], image, TextureOptions::LINEAR);
        if let Some(ready) = tier.ready.get_mut(rank) {
            *ready = true;
        }
        self.place(self.tiers.get(place)?, rank)
    }
}

/// Rend un dessin dans un carré de `side` pixels.
fn rasterize(tree: &usvg::Tree, side: u32) -> Option<ColorImage> {
    let mut pixels = tiny_skia::Pixmap::new(side, side)?;
    let scale = side as f32 / tree.size().width().max(tree.size().height());
    resvg::render(
        tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixels.as_mut(),
    );
    Some(ColorImage::from_rgba_premultiplied(
        [side as usize; 2],
        pixels.data(),
    ))
}

/// Pose un rectangle d'image ou de couleur dans un maillage.
pub fn push_quad(mesh: &mut Mesh, rect: Rect, uv: Rect, color: egui::Color32) {
    let first = mesh.vertices.len() as u32;
    let corner = |pos: Pos2, uv: Pos2| egui::epaint::Vertex { pos, uv, color };
    mesh.vertices.extend([
        corner(rect.left_top(), uv.left_top()),
        corner(rect.right_top(), uv.right_top()),
        corner(rect.left_bottom(), uv.left_bottom()),
        corner(rect.right_bottom(), uv.right_bottom()),
    ]);
    mesh.indices
        .extend([0, 1, 2, 2, 1, 3].map(|offset| first + offset));
}

/// Le point blanc de la texture d'egui, pour les aplats.
pub const WHITE: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(0.0, 0.0),
};
