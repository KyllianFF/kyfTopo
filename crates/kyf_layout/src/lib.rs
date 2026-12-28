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
        // Largeur estimée au nombre de caractères, comme dans kyfRev : assez pour savoir si le nom est à l'écran.
        let half = device.name.chars().count() as f64 * NAME_SIZE * 0.3 + 4.0;
        items.push(Item {
            object: Arc::from(device.id.as_str()),
            bounds: Rect::from_points(
                Point::new(top.x - half, top.y),
                Point::new(top.x + half, top.y + NAME_SIZE * 1.4),
            ),
            shape: Shape::Label {
                top,
                text: Arc::from(device.name.as_str()),
                size: NAME_SIZE,
                token: Token::Text,
            },
        });
    }
    Scene { items }
}
