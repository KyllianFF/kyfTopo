use super::*;
use kyf_layout::build_scene;
use kyf_scene::{Point, Rect, Shape};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Des tailles autour de chaque changement de forme, puis de plus en plus grandes.
fn sizes() -> impl Iterator<Item = usize> {
    (1..=210).chain([500, 501, 1_000, 2_000, 3_333, 5_000])
}

#[test]
fn le_siege_est_livre_entier() {
    let siege = siege().unwrap();
    assert_eq!((siege.devices().len(), siege.links().len()), (13, 14));
    // Chaque type de l'exemple a son dessin.
    for device in siege.devices() {
        assert!(kyf_catalog::find(&device.kind).is_some(), "{}", device.kind);
    }
}

#[test]
fn le_nombre_demande_est_exact() {
    for count in std::iter::once(0).chain(sizes()) {
        assert_eq!(generated(count).unwrap().devices().len(), count);
    }
}

#[test]
fn le_meme_nombre_donne_le_meme_reseau() {
    assert_eq!(generated(500).unwrap(), generated(500).unwrap());
}

#[test]
fn les_types_sont_varies_et_connus() {
    let document = generated(500).unwrap();
    let kinds: HashSet<&str> = document.devices().iter().map(|device| &*device.kind).collect();
    assert!(kinds.len() >= 20, "{} types", kinds.len());
    for kind in kinds {
        assert!(kyf_catalog::find(kind).is_some(), "{kind}");
    }
    let names: HashSet<&str> = document
        .devices()
        .iter()
        .map(|device| device.name.as_str())
        .collect();
    assert_eq!(names.len(), 500);
}

#[test]
fn il_y_a_environ_un_cable_et_demi_par_equipement() {
    for count in [200, 500, 2_000, 5_000] {
        let ratio = generated(count).unwrap().links().len() as f64 / count as f64;
        assert!((1.4..=1.65).contains(&ratio), "{count} : {ratio:.2}");
    }
}

#[test]
fn tout_est_relie() {
    for count in sizes() {
        let document = generated(count).unwrap();
        let mut reached = HashSet::from([document.devices()[0].id.clone()]);
        // Les câbles vont du haut vers le bas, sauf entre sites : quelques passages suffisent.
        loop {
            let before = reached.len();
            for link in document.links() {
                if reached.contains(&link.a) || reached.contains(&link.b) {
                    reached.insert(link.a.clone());
                    reached.insert(link.b.clone());
                }
            }
            if reached.len() == before {
                break;
            }
        }
        assert_eq!(reached.len(), count, "{count}");
    }
}

/// La place de chaque équipement avec son nom, au plus petit zoom où le nom s'écrit : c'est là qu'il en prend le plus.
fn footprints(document: &Document) -> Vec<Rect> {
    let mut places: HashMap<Arc<str>, Rect> = HashMap::new();
    for item in build_scene(document).items {
        if !matches!(item.shape, Shape::Line { .. }) {
            let reach = item.reach();
            places
                .entry(item.object)
                .and_modify(|place| *place = place.union(&reach))
                .or_insert(reach);
        }
    }
    places.into_values().collect()
}

#[test]
fn aucun_equipement_n_est_sur_un_autre_ni_sur_un_nom() {
    for count in sizes() {
        let document = generated(count).unwrap();
        let mut places = footprints(&document);
        places.sort_by(|a, b| a.min.x.total_cmp(&b.min.x));
        for (rank, place) in places.iter().enumerate() {
            for other in places[rank + 1..]
                .iter()
                .take_while(|other| other.min.x <= place.max.x)
            {
                assert!(!place.intersects(other), "{count} : {place:?} et {other:?}");
            }
        }
    }
}

/// Vrai si le segment passe dans le rectangle.
fn crosses(a: Point, b: Point, rect: &Rect) -> bool {
    let (mut first, mut last) = (0.0_f64, 1.0_f64);
    for (from, to, min, max) in [
        (a.x, b.x, rect.min.x, rect.max.x),
        (a.y, b.y, rect.min.y, rect.max.y),
    ] {
        let step = to - from;
        if step == 0.0 {
            if from < min || from > max {
                return false;
            }
            continue;
        }
        let (enter, leave) = ((min - from) / step, (max - from) / step);
        first = first.max(enter.min(leave));
        last = last.min(enter.max(leave));
    }
    first <= last
}

#[test]
fn aucun_cable_ne_passe_sur_un_autre_equipement_ni_sur_son_nom() {
    for count in (1..=210).chain([500, 1_000]) {
        let scene = build_scene(&generated(count).unwrap());
        let document = generated(count).unwrap();
        let places: Vec<(&str, Rect)> = scene
            .items
            .iter()
            .filter(|item| !matches!(item.shape, Shape::Line { .. }))
            .map(|item| (&*item.object, item.bounds))
            .collect();
        for link in document.links() {
            let [a, b] = [&link.a, &link.b].map(|id| {
                let position = document.device(id).unwrap().position;
                Point::new(position.x, position.y)
            });
            for (object, place) in &places {
                if *object != link.a.as_str() && *object != link.b.as_str() {
                    assert!(!crosses(a, b, place), "{count} : {} sur {object}", link.id);
                }
            }
        }
    }
}
