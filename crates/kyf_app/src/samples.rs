//! Les schémas d'exemple, tous inventés.

use kyf_model::{Device, Document, Link, Medium, ModelError, ObjectId, Position};

/// Un réseau inventé de `count` équipements : des cœurs, des commutateurs, puis des postes.
///
/// # Errors
/// Jamais en pratique : le document produit est cohérent.
pub fn generated(count: usize) -> Result<Document, ModelError> {
    let columns = (count as f64).sqrt().ceil().max(1.0) as usize;
    let devices = (0..count)
        .map(|rank| Device {
            id: ObjectId::new(format!("d{rank}")),
            kind: if rank % 12 == 0 {
                "switch".into()
            } else {
                "pc".into()
            },
            name: if rank % 12 == 0 {
                format!("SW-{}", rank / 12 + 1)
            } else {
                format!("PC-{rank}")
            },
            position: Position {
                x: (rank % columns) as f64 * 140.0,
                y: (rank / columns) as f64 * 130.0,
            },
        })
        .collect();
    let links = (0..count)
        .filter(|rank| rank % 12 != 0)
        .map(|rank| Link {
            id: ObjectId::new(format!("l{rank}")),
            a: ObjectId::new(format!("d{}", rank - rank % 12)),
            b: ObjectId::new(format!("d{rank}")),
            medium: Medium::Copper,
        })
        .collect();
    Document::new(format!("Réseau de {count} équipements"), devices, links)
}
