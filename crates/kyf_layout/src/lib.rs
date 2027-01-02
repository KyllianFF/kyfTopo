//! Du document à la scène.
//!
//! Chaque sujet a son module : le trait d'un support, la place d'un équipement, le tracé, l'éventail, les faisceaux,
//! les routes, les coins et les ponts, les textes des étiquettes. Les tracés sont ceux de kyfRev au centième près ; `testdata/temoins` le vérifie.

mod areas;
mod body;
mod budget;
mod bundles;
mod cables;
mod comb;
mod corners;
mod exits;
mod fan;
mod grid;
mod groups;
mod hints;
mod labels;
mod live;
mod notes;
mod number;
mod placement;
pub mod relations;
mod routes;
mod strokes;
pub mod tiers;
mod trace;

#[cfg(test)]
mod tests;

pub use areas::{area_frame, area_token, kind_token};
pub use body::{DEVICE_SIZE, mark, side, sign};
#[cfg(test)]
pub(crate) fn signed_body(device: &Device) -> Rect {
    body::signed(device).0
}
pub use budget::Shortcuts;
pub use bundles::STRAND_STEP;
pub use cables::{Cable, CableGroup, GroupKind};
pub use exits::{Away, related};
pub use hints::{Hints, Lost};
pub use labels::{
    BOTH_ENDS, CableLabels, CableVlans, DeviceLabel, PortLabel, Sign, Signs, VlanLabel, cable_labels,
    cable_labels_of, cable_vlans, cut_vlans, device_label, tint,
};
pub use live::{Frame, Gesture};
pub use notes::{is_drawn, note_frame, note_look};
pub use placement::{Labels, Speaker, Texts, Wanted};
pub use strokes::medium_stroke;
pub use trace::{Route, RouteShape};

use kyf_model::{Device, Document, ObjectId};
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
    cables::trace(document, None)
}

/// Trace un document modifié, en changeant le moins possible le dessin retenu par `hints` : ce que rien n'a touché garde
/// sa route. Sans modification, le résultat est celui d'avant.
pub fn layout_after(document: &Document, hints: &Hints) -> Layout {
    cables::trace(document, Some(hints))
}

/// Construit la scène d'un document. Raccourci de [`layout`] puis [`Layout::into_scene`].
pub fn build_scene(document: &Document) -> Scene {
    layout(document).into_scene(document)
}

/// Un document prêt à se montrer.
pub struct Drawing {
    /// Les cadres des zones, les câbles, les titres des zones, les notes, les équipements, les renvois dans l'ordre de ceux du document, puis les
    /// étiquettes.
    pub scene: Scene,
    /// Ce dont parle chaque étiquette : les derniers éléments de la scène, dans le même ordre.
    pub speakers: Vec<Speaker>,
    /// Les étiquettes, et celles qui attendent le survol.
    pub labels: Labels,
    /// Tout ce qui a été simplifié.
    pub shortcuts: Shortcuts,
}

impl Drawing {
    /// Les étiquettes de la scène, et ce dont parle chacune. Leur fond est celui des zones où elles sont.
    pub fn written(&self) -> impl Iterator<Item = (Speaker, &kyf_scene::label::Label)> {
        let first = self.scene.items.len().saturating_sub(self.speakers.len());
        let items = self.scene.items.iter().skip(first).zip(&self.speakers);
        items.filter_map(|(item, speaker)| match &item.shape {
            Shape::Label(label) => Some((*speaker, label)),
            _ => None,
        })
    }
}

impl Layout {
    /// La scène, sans autre texte que les noms. `document` est celui qui a été tracé.
    pub fn into_scene(self, document: &Document) -> Scene {
        self.write(document, &Texts::default()).scene
    }

    /// Écrit les étiquettes, et rend tout ce qui se dessine. `document` est celui qui a été tracé.
    pub fn write(self, document: &Document, texts: &Texts) -> Drawing {
        let exits = exits::place(document, &self.cables, texts);
        let mut labels = placement::place(document, &self, &exits, texts);
        let (mut areas, mut titles) = areas::draw(document, &mut labels);
        let mut notes = notes::draw(document);
        // Un mot de relation s'écrit par-dessus tout : il laisse lire les titres et les notes.
        let taken = titles.iter().chain(&notes).filter_map(|item| match &item.shape {
            Shape::Title(title) => Some(title.reach()),
            Shape::Note(note) => Some(note.rect),
            _ => None,
        });
        let relations = relations::place(document, &mut labels, texts, taken.collect());
        let shortcuts = Shortcuts {
            labels: labels.is_partial(),
            ..self.shortcuts
        };
        let link = |rank: usize| Some(&document.links().get(rank)?.id);
        let mut scene = scene(self.cables, link, document.devices().iter());
        scene.relations = relations;
        if !areas.is_empty() || !notes.is_empty() {
            // Les câbles passent sous les titres et les notes, et ceux-ci sous les équipements.
            let is_icon = |item: &Item| matches!(item.shape, Shape::Icon { .. });
            let icons = scene.items.iter().position(is_icon).unwrap_or(scene.items.len());
            let mut icons = scene.items.split_off(icons);
            areas.append(&mut scene.items);
            areas.append(&mut titles);
            areas.append(&mut notes);
            areas.append(&mut icons);
            scene.items = areas;
        }
        let leads = document.beyond().map_or(&[][..], |beyond| &beyond.leads);
        for (lead, exit) in leads.iter().zip(exits) {
            scene
                .items
                .push(Item::exit(Arc::from(lead.device.as_str()), exit));
        }
        let mut speakers = Vec::new();
        for (speaker, label) in labels.placed() {
            // Une étiquette et ce qu'elle nomme ont le même identifiant.
            let Some(object) = labels.object(speaker, document) else {
                continue;
            };
            scene.items.push(Item::label(Arc::from(object), label.clone()));
            speakers.push(speaker);
        }
        if !document.areas().is_empty() {
            for item in &mut scene.items {
                if let Shape::Label(label) = &mut item.shape {
                    label.ground = labels.under(label);
                }
            }
        }
        Drawing {
            scene,
            speakers,
            labels,
            shortcuts,
        }
    }
}

/// Des câbles et des équipements, sans étiquette. `link` donne l'identifiant d'un lien par son rang.
fn scene<'a>(
    cables: Vec<Cable>,
    link: impl Fn(usize) -> Option<&'a ObjectId>,
    devices: impl Iterator<Item = &'a Device>,
) -> Scene {
    let mut items = Vec::with_capacity(cables.len() + 4 * devices.size_hint().0);
    let mut rings = Vec::new();
    for cable in cables {
        let Some(link) = link(cable.link) else {
            continue;
        };
        let object: Arc<str> = Arc::from(link.as_str());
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
    for device in devices {
        let center = Point::new(device.position.x, device.position.y);
        let rect = Rect::square(center, side(device.size));
        let mark = mark(device);
        items.push(Item {
            object: Arc::from(device.id.as_str()),
            bounds: rect,
            shape: Shape::Icon {
                kind: Arc::clone(&device.kind),
                rect,
                mark,
            },
        });
    }
    Scene {
        items,
        relations: Vec::new(),
    }
}
