//! Du document à la scène.
//!
//! Chaque sujet a son module : le trait d'un support, la place d'un équipement, le tracé, l'éventail, les faisceaux,
//! les routes, les coins et les ponts, les textes des étiquettes. Les tracés sont ceux de kyfRev au centième près ; `testdata/temoins` le vérifie.

mod body;
mod budget;
mod bundles;
mod cables;
mod comb;
mod corners;
mod fan;
mod grid;
mod groups;
mod labels;
mod number;
mod placement;
mod routes;
mod strokes;
mod trace;

#[cfg(test)]
mod tests;

pub use body::{DEVICE_SIZE, side};
pub use budget::Shortcuts;
pub use bundles::STRAND_STEP;
pub use cables::{Cable, CableGroup, GroupKind};
pub use labels::{
    BOTH_ENDS, CableLabels, DeviceLabel, PortLabel, VlanLabel, cable_labels, device_label, tint,
};
pub use placement::{Labels, Speaker, Texts, Wanted};
pub use trace::{Route, RouteShape};

use kyf_model::Document;
use kyf_scene::{Item, Point, Rect, Scene, Shape, Stroke};
use std::sync::Arc;

/// Épaisseur de l'ellipse d'un agrégat.
const RING_WIDTH: f64 = 1.6;

/// Un document tracé.
#[derive(Clone, Debug)]
pub struct Layout {
    /// Les câbles, dans l'ordre du document.
    pub cables: Vec<Cable>,
    /// Les câbles dessinés côte à côte qui partagent leurs étiquettes.
    pub groups: Vec<CableGroup>,
    /// Ce qui a été simplifié : rien, pour un vrai schéma.
    pub shortcuts: Shortcuts,
}

/// Trace tous les câbles d'un document. Le temps et la mémoire sont bornés, quel que soit le document.
pub fn layout(document: &Document) -> Layout {
    cables::trace(document)
}

/// Construit la scène d'un document. Raccourci de [`layout`] puis [`Layout::into_scene`].
pub fn build_scene(document: &Document) -> Scene {
    layout(document).into_scene(document)
}

/// Un document prêt à se montrer.
pub struct Drawing {
    /// Les câbles, les équipements, puis leurs étiquettes.
    pub scene: Scene,
    /// Ce dont parle chaque étiquette : les derniers éléments de la scène, dans le même ordre.
    pub speakers: Vec<Speaker>,
    /// Les étiquettes, et celles qui attendent le survol.
    pub labels: Labels,
    /// Tout ce qui a été simplifié.
    pub shortcuts: Shortcuts,
}

impl Layout {
    /// La scène, sans autre texte que les noms. `document` est celui qui a été tracé.
    pub fn into_scene(self, document: &Document) -> Scene {
        self.write(document, &Texts::default()).scene
    }

    /// Écrit les étiquettes, et rend tout ce qui se dessine. `document` est celui qui a été tracé.
    pub fn write(self, document: &Document, texts: &Texts) -> Drawing {
        let labels = placement::place(document, &self, texts);
        let shortcuts = Shortcuts {
            labels: labels.is_partial(),
            ..self.shortcuts
        };
        let mut scene = scene(self.cables, document);
        let mut speakers = Vec::new();
        for (speaker, label) in labels.placed() {
            // Une étiquette et ce qu'elle nomme ont le même identifiant.
            let Some(object) = labels.object(speaker, document) else {
                continue;
            };
            scene.items.push(Item::label(Arc::from(object), label.clone()));
            speakers.push(speaker);
        }
        Drawing {
            scene,
            speakers,
            labels,
            shortcuts,
        }
    }
}

fn scene(cables: Vec<Cable>, document: &Document) -> Scene {
    let links = document.links();
    let mut items = Vec::with_capacity(cables.len() + 4 * document.devices().len());
    let mut rings = Vec::new();
    for cable in cables {
        let Some(link) = links.get(cable.link) else {
            continue;
        };
        let object: Arc<str> = Arc::from(link.id.as_str());
        for path in cable.paths {
            items.push(Item::path(Arc::clone(&object), path, cable.stroke));
        }
        if let Some(ellipse) = cable.ring {
            let stroke = Stroke {
                token: cable.stroke.token,
                width: RING_WIDTH,
                dash: None,
            };
            rings.push(Item::ring(object, ellipse, stroke));
        }
    }
    // Une ellipse entoure ses traits : aucun câble tracé après elle ne la coupe.
    items.append(&mut rings);
    for device in document.devices() {
        let center = Point::new(device.position.x, device.position.y);
        let rect = Rect::square(center, side(device.size));
        items.push(Item {
            object: Arc::from(device.id.as_str()),
            bounds: rect,
            shape: Shape::Icon {
                kind: Arc::clone(&device.kind),
                rect,
            },
        });
    }
    Scene { items }
}
