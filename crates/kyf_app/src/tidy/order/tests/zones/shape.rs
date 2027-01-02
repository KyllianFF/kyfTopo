//! La forme d'un plan rangé avec ses zones : à peine plus grand que sans elles, et visible en entier d'aussi près ou presque.

use super::*;

/// Un réseau de bureau : deux pare-feu et deux cœurs hors de toute zone, puis la salle des serveurs et les étages, chacun autour de ses
/// switchs. `zones` : combien de ces groupes ont la leur. `is_nested` : deux bâtiments les réunissent. `is_wordy` : des noms longs, et des adresses montrées.
fn office(count: usize, zones: usize, shape: CableShape, [is_wordy, is_nested]: [bool; 2]) -> Document {
    const MIDDLE: [(&str, &str, f64, f64); 5] = [
        ("Internet", "internet", 900.0, -900.0),
        ("FW-1", "pare-feu", 700.0, -720.0),
        ("FW-2", "pare-feu", 1_100.0, -720.0),
        ("COEUR-1", "switch-coeur", 700.0, -540.0),
        ("COEUR-2", "switch-coeur", 1_100.0, -540.0),
    ];
    let mut dice = Dice::new((count * 31 + zones) as u64);
    let mut ties = vec![(0, 1), (0, 2), (1, 2), (1, 3), (2, 4), (3, 4), (1, 4), (2, 3)];
    let (groups, left) = (zones.max(3), count - MIDDLE.len());
    let wide = (left / groups).max(1).isqrt().max(3);
    let step = (
        wide as f64 * 170.0 + 260.0,
        (left / groups).div_ceil(wide) as f64 * 150.0 + 300.0,
    );
    let mut devices = MIDDLE
        .map(|(name, kind, x, y)| (None, name.to_owned(), kind, at(x, y)))
        .to_vec();
    for group in 0..groups {
        let mut switch = 0;
        for rank in 0..left / groups + usize::from(group < left % groups) {
            let own = devices.len();
            let (mut name, kind) = if rank % 13 == 0 {
                switch = own;
                ties.extend([(3, own), (4, own)]);
                (format!("SW-{group}-{}", rank / 13 + 1), "switch")
            } else {
                ties.push((switch, own));
                match (group, rank % 6) {
                    (0, _) => (format!("SRV-APP-{rank:02}"), "serveur"),
                    (_, 1) => (format!("AP-{group}-{rank:02}"), "point-acces"),
                    (_, 2) => (format!("TEL-{group}-{rank:02}"), "telephone-ip"),
                    (_, 3) => (format!("IMP-{group}-{rank:02}"), "imprimante"),
                    _ => (format!("PC-{group}-{rank:02}"), "pc"),
                }
            };
            if is_wordy && kind != "switch" {
                name += "-BUREAU-NORD";
            }
            let by = dice.place(40, 30);
            let place = at(
                (group % 4) as f64 * step.0 + (rank % wide) as f64 * 170.0 + by.x,
                (group / 4) as f64 * step.1 + (rank / wide) as f64 * 150.0 + by.y,
            );
            devices.push((Some(group), name, kind, place));
        }
    }
    let group_of: HashMap<ObjectId, Option<usize>> = devices
        .iter()
        .enumerate()
        .map(|(rank, own)| (id(format!("d{rank}")), own.0))
        .collect();
    let devices = devices
        .into_iter()
        .enumerate()
        .map(|(rank, (_, name, kind, place))| Device {
            address: is_wordy.then(|| format!("192.0.2.{}/24", rank % 250 + 1)),
            ..Device::new(id(format!("d{rank}")), kind, name, place)
        });
    let links = ties.iter().enumerate().map(|(rank, (a, b))| {
        Link::new(
            id(format!("l{rank}")),
            id(format!("d{a}")),
            id(format!("d{b}")),
            Medium::Copper,
        )
    });
    let document = Document::new("Bureau", devices.collect(), links.collect()).unwrap();
    let areas = (0..zones).filter_map(|zone| {
        let name = if zone == 0 {
            "Salle serveurs".to_owned()
        } else {
            format!("Étage {zone}")
        };
        around(&document, &name, |device| group_of[&device.id] == Some(zone), 0.0)
    });
    let mut areas: Vec<Area> = areas.collect();
    for side in 0..if is_nested { 2 } else { 0 } {
        let is_in = |device: &Device| group_of[&device.id].is_some_and(|group| group % 4 / 2 == side);
        areas.extend(around(&document, &format!("Bâtiment {side}"), is_in, 60.0));
    }
    let labels = kyf_model::LabelSettings {
        addresses: is_wordy,
        ..document.labels()
    };
    document
        .with_cabling(Cabling { shape, combed: false })
        .with_labels(labels)
        .with_areas(areas)
        .unwrap()
}

/// Ce que « Tout voir » montre : les équipements, leurs noms de près, et les zones.
fn extent(plan: &Plan) -> Rect {
    let document = plan.document();
    let devices = document.devices().iter();
    let devices = devices.map(|own| Rect::square(Point::new(own.position.x, own.position.y), 60.0));
    let all = devices.chain(document.areas().iter().map(rect));
    all.reduce(|all, one| all.union(&one)).unwrap()
}

/// Le zoom de « Tout voir » dans une fenêtre de 1920 × 1080, barres ôtées.
fn whole_zoom(extent: &Rect) -> f64 {
    (1_880.0 / extent.width()).min(880.0 / extent.height()).min(1.0)
}

/// Une ligne de la mesure : ce plan avec ses zones, comparé au même sans elles.
struct Measure {
    name: String,
    surface: f64,
    zoom: f64,
}

fn measure(name: String, own: Document) -> Measure {
    let bare = own.clone().with_areas(Vec::new()).unwrap();
    let nested = own.areas().len();
    let mut session = Session::new(own);
    let with = go(&session, Tidy::ByRole);
    let without = go(&Session::new(bare), Tidy::ByRole);
    let found = ZOOMS.map(|zoom| spilled(&with.after, zoom)).concat();
    assert!(found.is_empty(), "{name} : {found:?}");
    assert_eq!((with.still, with.areas), (None, 0), "{name}");
    assert_eq!(with.after.document().areas().len(), nested);
    let sizes = [&with.after, &without.after].map(|plan| extent(plan));
    let [with_zones, bare] = sizes.map(|own| own.width() * own.height());
    let zooms = sizes.map(|own| whole_zoom(&own));
    // Rangé une seconde fois, il garde ses lignes.
    with.keep(&mut session).unwrap().unwrap();
    let again = go(&session, Tidy::ByRole);
    let far = again
        .moves()
        .iter()
        .map(|own| (own.from.x - own.to.x).abs().max((own.from.y - own.to.y).abs()));
    let far = far.fold(0.0, f64::max);
    // Des câbles droits peuvent encore passer à angle, et le plan avec eux.
    let is_angled = session.document().cabling().shape == CableShape::Angled;
    assert!(far < 100.0 || !is_angled, "{name} : {far}");
    Measure {
        surface: with_zones / bare,
        zoom: zooms[0] / zooms[1],
        name: format!(
            "{name} : {:.0} × {:.0}, {:.0} × {:.0} sans zone",
            sizes[0].width(),
            sizes[0].height(),
            sizes[1].width(),
            sizes[1].height()
        ),
    }
}

/// « Tout voir » garde au moins cette part `least` de son zoom, et tous les plans, sauf un sur `among`, au plus deux fois leur surface.
fn check_shape(all: &[Measure], among: usize, least: f64) {
    let large = all.iter().filter(|own| own.surface > 2.0);
    let large: Vec<String> = large
        .map(|own| format!("{}, surface {:.2}", own.name, own.surface))
        .collect();
    let small = all.iter().filter(|own| own.zoom < least);
    let small: Vec<String> = small
        .map(|own| format!("{}, zoom {:.2}", own.name, own.zoom))
        .collect();
    assert!(large.len() * among <= all.len(), "{large:#?}");
    assert!(small.is_empty(), "{small:#?}");
}

fn grid(zones: &[usize], is_nested: bool) -> Vec<Measure> {
    let mut all = Vec::new();
    for count in [20, 60, 200] {
        for zones in zones {
            for shape in [CableShape::Straight, CableShape::Angled] {
                for is_wordy in [false, true] {
                    let name =
                        format!("{count} équipements, {zones} zones, {shape:?}, noms longs {is_wordy}");
                    all.push(measure(name, office(count, *zones, shape, [is_wordy, is_nested])));
                }
            }
        }
    }
    all
}

/// Des étages mêlés sous deux cœurs : leurs zones passent à la ligne au lieu de s'aligner sans fin.
#[test]
fn un_plan_avec_des_zones_garde_la_forme_d_un_ecran() {
    let all = grid(&[1, 3, 4, 5, 8], false);
    assert_eq!(all.len(), 60);
    check_shape(&all, 20, 0.6);
}

/// De même dans une zone qui en contient d'autres. Deux cadres autour de peu d'équipements prennent plus de place, et la mesure est moins
/// bonne : sur 48 plans, 6 dépassent le double et un seul tombe sous six dixièmes, à 0,58.
#[test]
fn des_zones_dans_une_zone_passent_a_la_ligne_aussi() {
    check_shape(&grid(&[3, 4, 5, 8], true), 8, 0.55);
}
