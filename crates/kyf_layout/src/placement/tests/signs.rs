//! Un nom laisse sa place au signe d'un statut.

use super::*;
use crate::body::{self, side};
use kyf_model::{DeviceDetails, Status, noted};

const ALL: [Status; 4] = [Status::Planned, Status::Maintenance, Status::Down, Status::Active];

/// Le même plan, chacun avec un de ces statuts.
fn signed(document: &Document, all: &[Status], seed: usize) -> Document {
    let devices = document
        .devices()
        .iter()
        .enumerate()
        .map(|(rank, device)| Device {
            details: noted(DeviceDetails {
                status: all[(rank + seed) % all.len()],
                ..DeviceDetails::default()
            }),
            ..device.clone()
        });
    super::document(devices.collect(), document.links().to_vec())
}

#[test]
fn un_nom_ne_touche_pas_le_signe_de_son_equipement() {
    let mut count = 0;
    for seed in 0..120 {
        let document = signed(&crowd(seed), &ALL, seed as usize);
        let labels = placed(&document, &addresses(&document));
        for (rank, own) in series(&labels) {
            let Some(device) = rank.map(|rank| &document.devices()[rank]) else {
                continue;
            };
            let Some(mark) = body::mark(device) else {
                continue;
            };
            let rect = Rect::square(
                Point::new(device.position.x, device.position.y),
                side(device.size),
            );
            for zoom in zooms() {
                let view = View {
                    zoom,
                    origin: Point::default(),
                };
                let sign = view.mark(&mark, &rect).unwrap().bounds().unwrap();
                for label in own.iter().filter_map(|label| view.label(label)) {
                    count += 1;
                    assert!(
                        !label.place.intersects(&sign.expand(-0.01)),
                        "essai {seed} à {zoom} : {:?} {sign:?} {:?} {:?}",
                        mark.sign,
                        label.place,
                        own[0].side
                    );
                }
            }
        }
    }
    assert!(count > 1_000, "{count}");
}

/// Le statut ne déplace ni l'équipement ni ses câbles.
#[test]
fn un_signe_ne_change_aucun_cable() {
    for seed in 0..40 {
        let before = signed(&any_document(seed), &[Status::Active], 0);
        let after = signed(&before, &ALL, 1);
        let paths = |document: &Document| -> Vec<_> {
            let cables = crate::layout(document).cables;
            cables
                .into_iter()
                .map(|cable| (cable.paths, cable.ring))
                .collect()
        };
        assert!(paths(&before) == paths(&after), "essai {seed}");
    }
}
