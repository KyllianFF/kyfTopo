//! La place d'un équipement : son côté, et ce que son dessin occupe vraiment. Un câble s'arrête à ce bord.

use kyf_model::{Device, DeviceSize, Status};
use kyf_scene::sign::{Mark, Sign};
use kyf_scene::{Point, Rect};

/// Côté d'un équipement de taille normale, dans l'unité du plan.
pub const DEVICE_SIZE: f64 = 56.0;
/// Ce qu'un câble laisse entre son bout et le dessin.
const GAP: f64 = 2.0;

/// Côté du carré d'un équipement. Une petite taille vaut 24 au lieu de 38, une grande 52.
pub fn side(size: DeviceSize) -> f64 {
    match size {
        DeviceSize::Small => DEVICE_SIZE * 24.0 / 38.0,
        DeviceSize::Normal => DEVICE_SIZE,
        DeviceSize::Large => DEVICE_SIZE * 52.0 / 38.0,
    }
}

/// Un équipement, vu par ses câbles.
#[derive(Clone, Copy, Debug)]
pub struct Body {
    /// Son centre.
    pub center: Point,
    /// Ce que son dessin occupe.
    pub extent: Rect,
    /// La clé de sa famille dans le catalogue.
    pub category: &'static str,
}

impl Body {
    pub fn new(device: &Device) -> Self {
        let kind = kyf_catalog::find_or_generic(&device.kind);
        let center = Point::new(device.position.x, device.position.y);
        let side = side(device.size);
        let [left, top, right, bottom] = kind.extent.map(|edge| f64::from(edge) * (side / 64.0));
        let (x, y) = (center.x - side / 2.0, center.y - side / 2.0);
        Self {
            center,
            extent: Rect {
                min: Point::new(x + left, y + top),
                max: Point::new(x + right, y + bottom),
            },
            category: kind.category,
        }
    }

    /// Le bord où les câbles s'arrêtent.
    pub fn edge(&self) -> Rect {
        self.extent.expand(GAP)
    }
}

/// Le signe d'un statut. « En service » n'en a pas.
pub fn sign(status: Status) -> Option<Sign> {
    match status {
        Status::Active => None,
        Status::Planned => Some(Sign::Planned),
        Status::Maintenance => Some(Sign::Maintenance),
        Status::Down => Some(Sign::Down),
    }
}

/// Celui de cet équipement.
pub fn mark(device: &Device) -> Option<Mark> {
    Some(Mark {
        sign: sign(device.details.as_ref()?.status)?,
        body: Body::new(device).extent,
    })
}

/// Ce qu'il occupe avec son signe, et ce que le signe prend encore au-dessus : aucun nom n'y va. Les câbles, eux, vont jusqu'au dessin.
pub fn signed(device: &Device) -> (Rect, f64) {
    let extent = Body::new(device).extent;
    let square = Rect::square(
        Point::new(device.position.x, device.position.y),
        side(device.size),
    );
    mark(device).map_or((extent, 0.0), |mark| (mark.room(&square), mark.above()))
}

/// Où le segment de `from` à `to` sort du rectangle ; `from` s'il n'y est pas.
pub fn leave(edge: &Rect, from: Point, to: Point) -> Point {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    if (dx == 0.0 && dy == 0.0) || !edge.contains(from) {
        return from;
    }
    let mut share: f64 = 1.0;
    for (start, step, min, max) in [
        (from.x, dx, edge.min.x, edge.max.x),
        (from.y, dy, edge.min.y, edge.max.y),
    ] {
        if step > 0.0 {
            share = share.min((max - start) / step);
        } else if step < 0.0 {
            share = share.min((min - start) / step);
        }
    }
    Point::new(from.x + dx * share, from.y + dy * share)
}
