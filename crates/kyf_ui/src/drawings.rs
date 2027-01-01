//! Les dessins d'équipement à l'écran.
//!
//! Chaque dessin est rendu en image à la taille exacte où il paraît, puis posé pixel pour pixel. Pendant un
//! zoom, on prend le palier juste au-dessus, réduit d'un cinquième au plus : rien n'est jamais agrandi, et le
//! rendu exact vient à l'arrêt. Les petits paliers tiennent dans une seule texture, donc en un seul appel de dessin.
//!
//! À côté de chaque dessin, son ombre : la même forme, toute blanche, à teindre de la couleur du plan sous un dessin
//! pâli. Les silhouettes élargies ne sont faites que pour ce qui est survolé ou choisi.

use eframe::egui::{
    self, ColorImage, Pos2, Rect, TextureHandle, TextureId, TextureOptions, epaint::Mesh, pos2, vec2,
};
use kyf_catalog::find_or_generic;
use resvg::{tiny_skia, usvg};
use std::collections::HashMap;
use std::time::{Duration, Instant};

mod silhouette;

/// Les paliers, en pixels physiques.
const TIERS: [u32; 16] = [
    16, 20, 25, 32, 40, 50, 64, 80, 100, 128, 160, 200, 256, 320, 400, 512,
];
/// Jusqu'à cette taille, les types partagent des textures, gardées en mémoire. Au-delà, une texture par type.
const SHARED_UP_TO: u32 = 160;
/// Côté, en dessins, d'une texture partagée : assez pour un schéma ordinaire. Un type de plus y a sa place sans déplacer les
/// autres.
const PAGE: u32 = 4;
/// Temps de rendu permis par image. Au-delà, l'ancien palier sert encore un instant.
const BUDGET: Duration = Duration::from_millis(3);
/// Pixels de silhouettes gardés, soit 32 Mo. Au-delà, celles qui ne servent plus sont oubliées.
const MAX_RIMS: usize = 8 << 20;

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
    /// La place de son ombre, de la même taille.
    pub shade: Rect,
}

/// La silhouette d'un dessin, élargie de deux façons. Toute blanche, à teindre.
#[derive(Clone, Copy)]
pub struct Rim {
    /// La texture qui la contient.
    pub texture: TextureId,
    /// La place de chaque forme dans la texture.
    pub uv: [Rect; 2],
    /// Ce dont elle dépasse de chaque côté du dessin, en part de celui-ci.
    pub margin: f32,
}

struct StoredRim {
    kind: usize,
    side: u32,
    radii: [f32; 2],
    texture: TextureHandle,
    /// La dernière image où elle a servi.
    used: u64,
}

/// Les dessins des types présents dans le schéma.
#[derive(Default)]
pub struct Drawings {
    /// Rang de chaque dessin, par sa clé dans le catalogue : tous les types inconnus partagent le même.
    ranks: HashMap<&'static str, usize>,
    kinds: Vec<Kind>,
    tiers: Vec<Tier>,
    rims: Vec<StoredRim>,
    /// Numéro de l'image en cours.
    frame: u64,
    /// Les paliers de l'image en cours, un par taille d'équipement, et ceux d'avant.
    targets: [u32; 3],
    previous: [u32; 3],
    moving: bool,
    started: Option<Instant>,
    late: bool,
    /// Vrai si un dessin ou une silhouette a déjà été rendu pour cette image.
    busy: bool,
}

impl Drawings {
    /// Prépare les types d'un schéma. Rien n'est encore rendu.
    pub fn new<'a>(used: impl IntoIterator<Item = &'a str>) -> Self {
        let mut drawings = Self::default();
        drawings.learn(used);
        drawings
    }

    /// Prépare ceux de ces types qui ne le sont pas encore. Les autres gardent leurs images.
    pub fn learn<'a>(&mut self, used: impl IntoIterator<Item = &'a str>) {
        for kind in used {
            let device = find_or_generic(kind);
            if self.ranks.contains_key(device.key) {
                continue;
            }
            self.ranks.insert(device.key, self.kinds.len());
            let [red, green, blue] = device.color;
            self.kinds.push(Kind {
                tree: usvg::Tree::from_str(
                    device.svg,
                    &usvg::Options::default(),
                    &usvg::Resolvers::default(),
                )
                .ok(),
                color: egui::Color32::from_rgb(red, green, blue),
            });
        }
    }

    /// Commence une image où les dessins font `sides` pixels physiques. `moving` : un zoom est en cours.
    pub fn begin(&mut self, sides: [f64; 3], moving: bool) {
        self.moving = moving;
        self.started = Some(Instant::now());
        self.late = false;
        self.busy = false;
        self.frame += 1;
        let targets = sides.map(|side| self.tier(side));
        if targets != self.targets {
            self.previous = std::mem::replace(&mut self.targets, targets);
            self.tiers.retain(|tier| {
                let shared = tier.side <= SHARED_UP_TO && TIERS.contains(&tier.side);
                shared || targets.contains(&tier.side) || self.previous.contains(&tier.side)
            });
        }
    }

    /// Le palier d'un dessin de ce côté : la taille exacte à l'arrêt, une taille ronde pendant un zoom.
    fn tier(&self, side: f64) -> u32 {
        let exact = side.round().max(1.0) as u32;
        let above = TIERS.into_iter().find(|tier| self.moving && *tier >= exact);
        above.unwrap_or(exact)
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

    /// Vrai si le dessin de ce type se lit.
    pub fn draws(&self, kind: &str) -> bool {
        self.ranks
            .get(find_or_generic(kind).key)
            .and_then(|rank| self.kinds.get(*rank))
            .is_some_and(|kind| kind.tree.is_some())
    }

    /// La silhouette d'un type de `side` pixels physiques, élargie de chacun des deux rayons, en pixels physiques.
    /// `None` si le dessin est illisible, ou si elle n'aura le temps d'être faite qu'à l'image suivante.
    pub fn rim(&mut self, ctx: &egui::Context, kind: &str, side: f64, radii: [f32; 2]) -> Option<Rim> {
        let rank = *self.ranks.get(find_or_generic(kind).key)?;
        let side = self.tier(side);
        let frame = self.frame;
        let known = |rim: &StoredRim| rim.kind == rank && rim.side == side && rim.radii == radii;
        if let Some(rim) = self.rims.iter_mut().find(|rim| known(rim)) {
            rim.used = frame;
            return Some(rim.place());
        }
        if !self.has_time() {
            return None;
        }
        let image = silhouette::widen(self.kinds.get(rank)?.tree.as_ref()?, side, radii)?;
        let rim = StoredRim {
            kind: rank,
            side,
            radii,
            texture: ctx.load_texture(format!("silhouette-{rank}-{side}"), image, TextureOptions::LINEAR),
            used: frame,
        };
        let place = rim.place();
        self.rims.push(rim);
        self.forget();
        Some(place)
    }

    /// Vrai s'il reste du temps pour un rendu. Le premier de chaque image passe toujours : même sur une machine lente,
    /// rien n'attend sans fin.
    fn has_time(&mut self) -> bool {
        if self.busy && self.started.is_none_or(|started| started.elapsed() > BUDGET) {
            self.late = true;
            return false;
        }
        self.busy = true;
        true
    }

    /// Oublie les silhouettes les plus anciennes au-delà de [`MAX_RIMS`], sauf celles de l'image en cours.
    fn forget(&mut self) {
        let mut total: usize = self.rims.iter().map(StoredRim::pixels).sum();
        while total > MAX_RIMS {
            let oldest = (0..self.rims.len())
                .filter(|rank| self.rims[*rank].used < self.frame)
                .min_by_key(|rank| self.rims[*rank].used);
            let Some(oldest) = oldest else { return };
            total -= self.rims.swap_remove(oldest).pixels();
        }
    }

    /// Peint un dessin, posé sur les pixels. `side` : son côté, en pixels logiques.
    pub fn paint(&mut self, painter: &egui::Painter, kind: &str, center: egui::Pos2, side: f32) {
        let density = painter.pixels_per_point();
        let side = (side * density).round() / density;
        let round = |value: f32| (value * density).round() / density;
        let Some(sprite) = self.sprite(painter.ctx(), kind, f64::from(side * density)) else {
            return;
        };
        let corner = pos2(round(center.x - side / 2.0), round(center.y - side / 2.0));
        let place = Rect::from_min_size(corner, vec2(side, side));
        painter.image(sprite.texture, place, sprite.uv, egui::Color32::WHITE);
    }

    /// L'image d'un type de `side` pixels physiques, ou la plus proche déjà prête.
    pub fn sprite(&mut self, ctx: &egui::Context, kind: &str, side: f64) -> Option<Sprite> {
        let rank = *self.ranks.get(find_or_generic(kind).key)?;
        let target = self.tier(side);
        if let Some(sprite) = self.ready(rank, target, |tier| tier.side == target) {
            return Some(sprite);
        }
        let nearest = self.ready(rank, target, |_| true);
        if nearest.is_some() && !self.has_time() {
            return nearest;
        }
        self.render(ctx, rank, target).or(nearest)
    }

    /// Le palier prêt le plus proche de `target`, parmi ceux que `accept` retient.
    fn ready(&self, rank: usize, target: u32, accept: impl Fn(&Tier) -> bool) -> Option<Sprite> {
        let gap = |tier: &Tier| (f64::from(tier.side) / f64::from(target)).ln().abs();
        self.tiers
            .iter()
            .filter(|tier| tier.ready.get(rank) == Some(&true) && accept(tier))
            .min_by(|a, b| gap(a).total_cmp(&gap(b)))
            .and_then(|tier| self.place(tier, rank))
    }

    fn place(&self, tier: &Tier, rank: usize) -> Option<Sprite> {
        let (slot, corners) = Self::slot(tier.side, rank);
        let texture = tier.textures.get(slot)?.as_ref()?;
        let size = texture.resolution_vec2();
        let [uv, shade] = corners.map(|[x, y]| {
            let min = vec2(x as f32, y as f32) / size;
            let max = vec2((x + tier.side) as f32, (y + tier.side) as f32) / size;
            Rect::from_min_max(min.to_pos2(), max.to_pos2())
        });
        Some(Sprite {
            texture: texture.id(),
            uv,
            shade,
        })
    }

    /// La texture d'un type, puis le coin de son dessin et celui de son ombre. Les ombres sont sous tous les dessins, dans le même
    /// ordre, et un pixel vide entoure chacun.
    fn slot(side: u32, rank: usize) -> (usize, [[u32; 2]; 2]) {
        let corner = |column: u32, row: u32| [column, row].map(|place| place * (side + 2) + 1);
        if side <= SHARED_UP_TO {
            let page = (PAGE * PAGE) as usize;
            let place = (rank % page) as u32;
            let (column, row) = (place % PAGE, place / PAGE);
            (rank / page, [corner(column, row), corner(column, row + PAGE)])
        } else {
            (rank, [corner(0, 0), corner(0, 1)])
        }
    }

    fn render(&mut self, ctx: &egui::Context, rank: usize, side: u32) -> Option<Sprite> {
        let (slot, corners) = Self::slot(side, rank);
        let image = rasterize(self.kinds.get(rank)?.tree.as_ref()?, side)?;
        let shade = ColorImage::new(
            image.resolution(),
            image
                .pixels()
                .iter()
                .map(|pixel| egui::Color32::from_white_alpha(pixel.a()))
                .collect(),
        );
        let count = if side <= SHARED_UP_TO { PAGE } else { 1 };
        let size = [count * (side + 2), 2 * count * (side + 2)];
        let place = match self.tiers.iter().position(|tier| tier.side == side) {
            Some(place) => place,
            None => {
                self.tiers.push(Tier {
                    side,
                    textures: Vec::new(),
                    ready: Vec::new(),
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
        for ([x, y], image) in corners.into_iter().zip([image, shade]) {
            texture.set_partial([x as usize, y as usize], image, TextureOptions::LINEAR);
        }
        if tier.ready.len() <= rank {
            tier.ready.resize(rank + 1, false);
        }
        tier.ready[rank] = true;
        self.place(self.tiers.get(place)?, rank)
    }
}

impl StoredRim {
    fn pixels(&self) -> usize {
        self.texture.resolution().iter().product()
    }

    fn place(&self) -> Rim {
        let [width, height] = self.texture.resolution().map(|side| side as f32);
        Rim {
            texture: self.texture.id(),
            // Les deux formes sont l'une sur l'autre.
            uv: [0.0, 0.5].map(|top| Rect::from_min_size(pos2(0.0, top), vec2(1.0, 0.5))),
            margin: (width.min(height) - self.side as f32) / 2.0 / self.side as f32,
        }
    }
}

/// Rend un dessin de `side` pixels, avec `margin` pixels vides tout autour.
fn draw(tree: &usvg::Tree, side: u32, margin: u32) -> Option<tiny_skia::Pixmap> {
    let whole = side.checked_add(2 * margin)?;
    let mut pixels = tiny_skia::Pixmap::new(whole, whole)?;
    let scale = side as f32 / tree.size().width().max(tree.size().height());
    let place = tiny_skia::Transform::from_scale(scale, scale).post_translate(margin as f32, margin as f32);
    resvg::render(tree, place, &mut pixels.as_mut());
    Some(pixels)
}

/// Rend un dessin dans un carré de `side` pixels.
fn rasterize(tree: &usvg::Tree, side: u32) -> Option<ColorImage> {
    let pixels = draw(tree, side, 0)?;
    Some(ColorImage::from_rgba_premultiplied(
        [side as usize; 2],
        pixels.data(),
    ))
}

/// Le dessin d'un type d'équipement, seul, dans un carré de `side` pixels. `None` s'il est illisible.
pub fn device(kind: &str, side: u32) -> Option<ColorImage> {
    picture(find_or_generic(kind).svg, side)
}

/// Un dessin de kyfTopo, écrit en SVG, dans un carré de `side` pixels. `None` s'il est illisible.
pub fn picture(svg: &str, side: u32) -> Option<ColorImage> {
    let (options, resolvers) = (usvg::Options::default(), usvg::Resolvers::default());
    rasterize(&usvg::Tree::from_str(svg, &options, &resolvers).ok()?, side)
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
