//! Du document à la scène.

use kyf_model::{Document, Medium, Position};
use kyf_scene::{Item, Point, Rect, Scene, Shape, Stroke, Token};
use std::sync::Arc;

/// Côté du dessin d'un équipement, dans l'unité du plan.
pub const DEVICE_SIZE: f64 = 64.0;
/// Taille du nom d'un équipement.
pub const NAME_SIZE: f64 = 14.0;

const fn point(position: Position) -> Point {
    Point::new(position.x, position.y)
}

/// Construit la scène d'un document : les câbles, puis les équipements, puis leurs noms.
pub fn build_scene(document: &Document) -> Scene {
    let mut items = Vec::with_capacity(document.links().len() + 2 * document.devices().len());
    for link in document.links() {
        let (Some(a), Some(b)) = (document.device(&link.a), document.device(&link.b)) else {
            continue;
        };
        let stroke = match link.medium {
            Medium::Copper | Medium::Other => Stroke {
                token: Token::Cable,
                width: 2.0,
                dash: None,
            },
            Medium::Fiber => Stroke {
                token: Token::Fiber,
                width: 3.0,
                dash: None,
            },
            Medium::Wan => Stroke {
                token: Token::Wan,
                width: 2.0,
                dash: Some((10.0, 6.0)),
            },
        };
        let points = vec![point(a.position), point(b.position)];
        items.push(Item {
            object: Arc::from(link.id.as_str()),
            bounds: Rect::from_points(points[0], points[1]).expand(stroke.width / 2.0),
            shape: Shape::Line { points, stroke },
        });
    }
    for device in document.devices() {
        let rect = Rect::square(point(device.position), DEVICE_SIZE);
        items.push(Item {
            object: Arc::from(device.id.as_str()),
            bounds: rect,
            shape: Shape::Icon {
                kind: Arc::clone(&device.kind),
                rect,
            },
        });
    }
    for device in document
        .devices()
        .iter()
        .filter(|device| !device.name.trim().is_empty())
    {
        let top = Point::new(device.position.x, device.position.y + DEVICE_SIZE / 2.0 + 2.0);
        items.push(Item::name(
            Arc::from(device.id.as_str()),
            top,
            Arc::from(device.name.as_str()),
            NAME_SIZE,
            Token::Text,
        ));
    }
    Scene { items }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kyf_model::{Device, Link, ObjectId};

    fn device(id: &str, name: &str, x: f64, y: f64) -> Device {
        Device {
            id: ObjectId::new(id),
            kind: "switch".into(),
            name: name.to_owned(),
            position: Position { x, y },
        }
    }

    fn scene(medium: Medium) -> Scene {
        let devices = vec![
            device("a", "SW-1", 0.0, 0.0),
            device("b", "SW-2", 0.0, 200.0),
            device("c", "  ", 200.0, 0.0),
        ];
        let link = |id: &str, a: &str, b: &str| Link {
            id: ObjectId::new(id),
            a: ObjectId::new(a),
            b: ObjectId::new(b),
            medium,
        };
        build_scene(
            &Document::new("Essai", devices, vec![link("l1", "a", "b"), link("l2", "a", "c")]).unwrap(),
        )
    }

    /// Un nom est posé après tous les câbles, sur son propre fond : aucun ne le traverse, même celui qui part vers le bas.
    #[test]
    fn les_noms_sont_par_dessus_les_cables_et_les_dessins() {
        let layers: Vec<u8> = scene(Medium::Copper)
            .items
            .iter()
            .map(|item| match item.shape {
                Shape::Line { .. } => 0,
                Shape::Icon { .. } => 1,
                Shape::Label { .. } => 2,
            })
            .collect();
        // Le troisième équipement n'a pas de nom : rien n'est écrit pour lui.
        assert_eq!(layers, [0, 0, 1, 1, 1, 2, 2]);
    }

    #[test]
    fn un_nom_est_sous_son_equipement_sans_le_toucher() {
        let scene = scene(Medium::Copper);
        let bounds = |label: bool| {
            scene
                .items
                .iter()
                .filter(|item| matches!(item.shape, Shape::Label { .. }) == label)
                .find(|item| &*item.object == "a")
                .map(|item| item.bounds)
                .unwrap()
        };
        assert!(bounds(true).min.y > bounds(false).max.y);
        assert_eq!(bounds(true).center().x, bounds(false).center().x);
    }

    #[test]
    fn chaque_support_a_son_trait() {
        for (medium, token, dashed) in [
            (Medium::Copper, Token::Cable, false),
            (Medium::Other, Token::Cable, false),
            (Medium::Fiber, Token::Fiber, false),
            (Medium::Wan, Token::Wan, true),
        ] {
            let scene = scene(medium);
            let Shape::Line { points, stroke } = &scene.items[0].shape else {
                panic!("le premier élément est un câble");
            };
            assert_eq!((stroke.token, stroke.dash.is_some()), (token, dashed));
            // Un câble droit, d'un centre à l'autre.
            assert_eq!(points[..], [Point::new(0.0, 0.0), Point::new(0.0, 200.0)]);
        }
    }
}
