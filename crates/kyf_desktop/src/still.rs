//! Ce qui ne bouge pas pendant un déplacement, gardé tout prêt : seul le reste se redessine à chaque image.

use eframe::egui::epaint::{Mesh, Tessellator};
use eframe::egui::{Context, Rect, Shape};
use kyf_app::focus::Focus;
use kyf_app::model::VlanId;
use kyf_app::plan::Version;
use kyf_scene::View;
use kyf_scene::theme::Theme;
use std::sync::Arc;

/// Tout ce dont dépend le dessin. Le même : le dessin ressert.
#[derive(Clone)]
pub struct Key {
    /// Ce qui est montré.
    pub stamp: Version,
    /// D'où on le regarde.
    pub view: View,
    /// Où, dans la fenêtre.
    pub rect: Rect,
    /// Les pixels physiques par pixel logique.
    pub density: f32,
    /// Les couleurs.
    pub theme: Theme,
    /// Le VLAN suivi : le même état du schéma s'y dessine autrement.
    pub following: Option<VlanId>,
    /// Ce qui ressort.
    pub focus: Arc<Focus>,
}

impl PartialEq for Key {
    fn eq(&self, other: &Self) -> bool {
        self.stamp == other.stamp
            && self.view == other.view
            && self.rect == other.rect
            && self.density == other.density
            && self.theme == other.theme
            && self.following == other.following
            && Arc::ptr_eq(&self.focus, &other.focus)
    }
}

/// Le dernier dessin, en triangles.
#[derive(Default)]
pub struct Still {
    /// De quoi il dépend, combien d'éléments il montre, et ses triangles.
    kept: Option<(Key, usize, Vec<Arc<Mesh>>)>,
}

impl Still {
    /// Le dessin gardé et son nombre d'éléments, s'il vaut encore.
    pub fn get(&self, key: &Key) -> Option<(usize, Vec<Shape>)> {
        let (own, count, meshes) = self.kept.as_ref()?;
        (own == key).then(|| (*count, shapes(meshes)))
    }

    /// Garde un dessin de `count` éléments : des traits, des disques et des images, sans aucun texte. Le rend tel qu'il ressortira.
    pub fn keep(&mut self, ctx: &Context, key: Key, count: usize, drawn: Vec<Shape>) -> Vec<Shape> {
        let options = ctx.tessellation_options(|options| *options);
        // La taille de la texture des lettres et les disques tout prêts ne servent pas ici.
        let mut tessellator = Tessellator::new(key.density, options, [1, 1], Vec::new());
        tessellator.set_clip_rect(key.rect);
        let mut meshes: Vec<Mesh> = Vec::new();
        for shape in drawn {
            match shape {
                Shape::Mesh(mesh) => meshes.push(Arc::unwrap_or_clone(mesh)),
                shape => {
                    let mut lines = match meshes.pop() {
                        Some(mesh) if mesh.texture_id == Default::default() => mesh,
                        other => {
                            meshes.extend(other);
                            Mesh::default()
                        }
                    };
                    tessellator.tessellate_shape(shape, &mut lines);
                    meshes.push(lines);
                }
            }
        }
        let meshes: Vec<Arc<Mesh>> = meshes.into_iter().map(Arc::new).collect();
        let kept = shapes(&meshes);
        self.kept = Some((key, count, meshes));
        kept
    }

    /// Oublie le dessin gardé.
    pub fn forget(&mut self) {
        self.kept = None;
    }
}

fn shapes(meshes: &[Arc<Mesh>]) -> Vec<Shape> {
    meshes.iter().cloned().map(Shape::Mesh).collect()
}
