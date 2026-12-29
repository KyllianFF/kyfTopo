use super::*;
use kyf_layout::{Route, build_scene};
use kyf_model::{CableShape, Cabling, Device, Link, Medium, ObjectId, Position};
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
fn les_modeles_de_kyfrev_sont_ceux_des_temoins() {
    for (one, name) in Template::ALL.into_iter().zip([
        "petit-bureau",
        "etage-type",
        "site-distant",
        "lab-tp",
        "datacenter",
    ]) {
        let document = template(one).unwrap();
        assert!(
            document.devices().len() >= 8 && document.links().len() >= 7,
            "{name}"
        );
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../testdata/temoins/cables");
        let witness = std::fs::read(format!("{folder}/{name}.json")).unwrap();
        let mut witness: serde_json::Value = serde_json::from_slice(&witness).unwrap();
        let own: serde_json::Value = serde_json::from_slice(one.bytes()).unwrap();
        assert!(
            witness["schema"].take() == own,
            "{name} : à recopier depuis les témoins"
        );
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
fn le_reseau_invente_a_de_quoi_ecrire_ses_etiquettes() {
    for count in [50, 500, 2_000] {
        let document = generated(count).unwrap();
        let mut addresses = HashSet::new();
        for device in document.devices() {
            let address = device.shown_address();
            assert_eq!(address.is_none(), &*device.kind == "internet", "{}", device.name);
            if let Some(address) = address {
                let parts: Vec<&str> = address.trim_end_matches("/24").split('.').collect();
                assert_eq!((parts.len(), parts[0]), (4, "10"), "{address}");
                assert!(
                    parts[1..].iter().all(|part| part.parse::<u8>().is_ok()),
                    "{address}"
                );
                assert!(addresses.insert(address.to_owned()), "{address} deux fois");
            }
            let names: HashSet<&str> = device.interfaces.iter().map(|port| port.name.as_str()).collect();
            assert_eq!(names.len(), device.interfaces.len(), "{}", device.name);
        }
        for link in document.links() {
            assert!(link.a.interface.is_some() && link.b.interface.is_some());
        }
        let labels = kyf_layout::cable_labels(&document, &kyf_layout::layout(&document));
        let written = |find: fn(&kyf_layout::VlanLabel) -> bool| {
            labels
                .iter()
                .filter_map(|one| one.vlan.as_ref())
                .filter(|vlan| find(vlan))
                .count()
        };
        // Des accès de plusieurs couleurs, et des trunks.
        let colors: HashSet<_> = labels.iter().filter_map(|one| one.vlan.as_ref()?.color).collect();
        assert!(colors.len() >= 3, "{count} : {colors:?}");
        assert!(written(|vlan| vlan.text.starts_with("Trunk")) >= 5, "{count}");
        assert!(labels.iter().any(|one| one.group.is_some()), "{count}");
    }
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
                if reached.contains(&link.a.device) || reached.contains(&link.b.device) {
                    reached.insert(link.a.device.clone());
                    reached.insert(link.b.device.clone());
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
        if matches!(item.shape, Shape::Icon { .. } | Shape::Label { .. }) {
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

/// Le tracé de chaque câble, puis celui qu'il aurait par sa route habituelle, sans rien chercher.
fn found_and_usual(document: &Document) -> [Vec<Vec<Point>>; 2] {
    let center = |id: &ObjectId| {
        let place = document.device(id).unwrap().position;
        Point::new(place.x, place.y)
    };
    let usual = document.links().iter().map(|link| {
        let (from, to) = (center(&link.a.device), center(&link.b.device));
        let mut points = Vec::new();
        Route::usual(from, to).points(from, to, &mut points);
        points
    });
    let found = kyf_layout::layout(document).cables;
    [
        found.into_iter().map(|cable| cable.trace).collect(),
        usual.collect(),
    ]
}

/// Combien de fois un câble passe sous le dessin d'un autre équipement que les siens.
fn hidden(document: &Document, traces: &[Vec<Point>]) -> usize {
    // Le dessin seul : un nom a son fond, un câble passe dessous.
    let places: Vec<(&ObjectId, Rect)> = document
        .devices()
        .iter()
        .map(|device| {
            let center = Point::new(device.position.x, device.position.y);
            (&device.id, Rect::square(center, kyf_layout::DEVICE_SIZE - 8.0))
        })
        .collect();
    let under = |(link, trace): (&Link, &Vec<Point>)| {
        let others = places
            .iter()
            .filter(|(id, _)| **id != link.a.device && **id != link.b.device);
        others
            .filter(|(_, place)| trace.windows(2).any(|ends| crosses(ends[0], ends[1], place)))
            .count()
    };
    document.links().iter().zip(traces).map(under).sum()
}

/// Longueur sur laquelle deux câbles se suivent à moins de 9 unités, donc se confondent. Ceux d'une même paire
/// d'équipements se partagent exprès une route.
fn blurred(document: &Document, traces: &[Vec<Point>]) -> f64 {
    let pair = |link: &Link| {
        let (a, b) = (link.a.device.clone(), link.b.device.clone());
        if a < b { (a, b) } else { (b, a) }
    };
    let pairs: Vec<_> = document.links().iter().map(pair).collect();
    let mut length = 0.0;
    for upright in [false, true] {
        // Les segments d'un même sens : leur hauteur, leurs deux bouts et leur câble.
        let mut lines = Vec::new();
        for (cable, trace) in traces.iter().enumerate() {
            for ends in trace.windows(2) {
                let [a, b] = [ends[0], ends[1]].map(|p| if upright { (p.x, p.y) } else { (p.y, p.x) });
                if a.0 == b.0 && a.1 != b.1 {
                    lines.push((a.0, a.1.min(b.1), a.1.max(b.1), cable));
                }
            }
        }
        lines.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (rank, one) in lines.iter().enumerate() {
            let near = lines[rank + 1..].iter().take_while(|other| other.0 - one.0 < 9.0);
            for other in near.filter(|other| pairs[other.3] != pairs[one.3]) {
                length += (one.2.min(other.2) - one.1.max(other.1)).max(0.0);
            }
        }
    }
    length
}

#[test]
fn un_grand_reseau_est_trace_sans_rien_simplifier() {
    for count in [500, 2_000, 5_000] {
        for (shape, combed) in [
            (CableShape::Straight, false),
            (CableShape::Angled, false),
            (CableShape::Angled, true),
            (CableShape::Curved, false),
        ] {
            let document = generated(count).unwrap().with_cabling(Cabling { shape, combed });
            let shortcuts = kyf_layout::layout(&document).shortcuts;
            assert!(
                shortcuts.is_none(),
                "{count}, {shape:?}, peigne {combed} : {shortcuts:?}"
            );
        }
    }
}

#[test]
fn la_recherche_de_route_separe_les_cables() {
    for count in [20, 50, 90, 150, 210, 500, 1_000] {
        let document = generated(count).unwrap().with_cabling(Cabling {
            shape: CableShape::Angled,
            combed: false,
        });
        let traces = found_and_usual(&document);
        let [found, usual] = traces.each_ref().map(|traces| blurred(&document, traces));
        let [under, _] = traces.each_ref().map(|traces| hidden(&document, traces));
        assert!(
            usual > 10_000.0 && found * 6.0 < usual,
            "{count} : {found:.0} au lieu de {usual:.0}"
        );
        // Le prix, comme dans kyfRev : un câble serré préfère passer sous un dessin plutôt que se confondre longuement
        // avec un autre. Cela reste rare.
        let links = document.links().len();
        assert!(
            under * 9 <= links + 9,
            "{count} : {under} sous un dessin, sur {links}"
        );
    }
}

/// Des équipements en quinconce, et des câbles qui enjambent une rangée : la route habituelle passe souvent sous l'un
/// d'eux, alors qu'une autre est libre.
fn staggered() -> Document {
    let id = |column: usize, row: usize| ObjectId::new(format!("d{column}-{row}"));
    let every = || (0..12).flat_map(|column| (0..9).map(move |row| (column, row)));
    let place = |column: usize, row: usize| Position {
        x: column as f64 * 260.0 + (row % 2) as f64 * 130.0,
        y: row as f64 * 200.0 + (column % 3) as f64 * 30.0,
    };
    let devices = every()
        .map(|(column, row)| Device::new(id(column, row), "switch", "", place(column, row)))
        .collect();
    let links = every()
        .filter(|(column, row)| column + 1 < 12 && row + 2 < 9 && (column + row) % 3 == 0)
        .map(|(column, row)| {
            let link = ObjectId::new(format!("l{column}-{row}"));
            Link::new(link, id(column, row), id(column + 1, row + 2), Medium::Copper)
        })
        .collect();
    Document::new("Quinconce", devices, links).unwrap()
}

#[test]
fn la_recherche_de_route_evite_les_equipements() {
    for combed in [false, true] {
        let document = staggered().with_cabling(Cabling {
            shape: CableShape::Angled,
            combed,
        });
        let [found, usual] = found_and_usual(&document).map(|traces| hidden(&document, &traces));
        assert!(usual >= 15, "peigne {combed} : {usual}");
        assert_eq!(found, 0, "peigne {combed}, {usual} par la route habituelle");
    }
    // En peigne, aucun câble d'un réseau inventé ne passe sous un dessin.
    for count in (1..=210).chain([500, 1_000]) {
        let document = generated(count).unwrap().with_cabling(Cabling {
            shape: CableShape::Angled,
            combed: true,
        });
        let [found, _] = found_and_usual(&document);
        assert_eq!(hidden(&document, &found), 0, "{count}");
    }
}

#[test]
fn le_reseau_invente_a_des_cables_paralleles_et_des_agregats() {
    let document = generated(500).unwrap();
    let cables = kyf_layout::layout(&document).cables;
    assert!(cables.iter().filter(|cable| cable.spread != 0.0).count() > 20);
    assert!(cables.iter().filter(|cable| cable.strands.len() == 4).count() > 5);
    assert!(cables.iter().filter(|cable| cable.ring.is_some()).count() > 10);
}
