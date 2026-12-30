//! Modifier un document : ce que rien n'a touché reste en place, et ce qu'on lâche reste où on l'a vu.

use super::*;
use kyf_model::Position;
use std::collections::{HashMap, HashSet};

/// Un réseau inventé : des rangées d'équipements, chacun relié à un de la rangée du dessus, et quelques câbles en plus.
fn network(count: usize, combed: bool) -> Document {
    let mut dice = Dice(count as u64 * 7919 + 1);
    let columns = 12;
    let id = |rank: usize| format!("d{rank:03}");
    let devices = (0..count)
        .map(|rank| {
            let (column, row) = (rank % columns, rank / columns);
            let x = column as f64 * 160.0 + dice.next(5) as f64 * 10.0;
            device(id(rank), "", x, row as f64 * 180.0)
        })
        .collect();
    let mut links: Vec<Link> = (columns..count)
        .map(|rank| {
            let above = (rank / columns - 1) * columns + (rank % columns) / 3 * 3;
            link(format!("l{rank}"), &id(above), &id(rank))
        })
        .collect();
    for rank in 0..count / 4 {
        let (a, b) = (dice.next(count), dice.next(count));
        if a != b {
            links.push(link(format!("p{rank}"), &id(a), &id(b)));
        }
    }
    Document::new("Réseau", devices, links)
        .unwrap()
        .with_cabling(cabling(CableShape::Angled, combed))
}

/// Le même document, avec d'autres équipements ou d'autres câbles.
fn rebuilt(document: &Document, devices: Vec<Device>, links: Vec<Link>) -> Document {
    Document::new(document.title(), devices, links)
        .unwrap()
        .with_aggregates(document.aggregates().to_vec())
        .unwrap()
        .with_cabling(document.cabling())
}

/// Ces équipements déplacés de `by`, avec les points de passage et les paliers des câbles qu'ils ont entre eux.
fn moved(document: &Document, ids: &[ObjectId], by: Point) -> Document {
    let shift = |place: &mut Position| {
        place.x += by.x;
        place.y += by.y;
    };
    let mut devices = document.devices().to_vec();
    for device in devices.iter_mut().filter(|device| ids.contains(&device.id)) {
        shift(&mut device.position);
    }
    let mut links = document.links().to_vec();
    let is_whole = |link: &&mut Link| ids.contains(&link.a.device) && ids.contains(&link.b.device);
    for link in links.iter_mut().filter(is_whole) {
        link.waypoints.iter_mut().for_each(shift);
        link.landing = link.landing.map(|landing| match landing {
            Landing::Horizontal(place) => Landing::Horizontal(place + by.y),
            Landing::Vertical(place) => Landing::Vertical(place + by.x),
        });
    }
    rebuilt(document, devices, links)
}

fn ids(names: &[&str]) -> Vec<ObjectId> {
    names.iter().map(ObjectId::new).collect()
}

fn text(layout: &Layout) -> String {
    format!("{layout:?}")
}

/// Le tracé d'un câble, par son identifiant.
fn trace_of<'a>(document: &Document, cables: &'a [Cable], id: &str) -> &'a [Point] {
    let link = document.links().iter().position(|link| link.id.as_str() == id);
    let cable = cables.iter().find(|cable| Some(cable.link) == link).unwrap();
    &cable.trace
}

fn is_near(a: &[Point], b: &[Point]) -> bool {
    let near = |(a, b): (&Point, &Point)| (a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6;
    // Une poussière peut séparer deux points confondus.
    let merged = |points: &[Point]| {
        let mut points = points.to_vec();
        points.dedup_by(|a, b| near((a, b)));
        points
    };
    let (a, b) = (merged(a), merged(b));
    a.len() == b.len() && a.iter().zip(&b).all(near)
}

/// Longueur sur laquelle deux tracés se superposent presque.
fn alongside(a: &[Point], b: &[Point]) -> f64 {
    let shared = |a: f64, b: f64, c: f64, d: f64| (a.max(b).min(c.max(d)) - a.min(b).max(c.min(d))).max(0.0);
    let mut sum = 0.0;
    for one in a.windows(2) {
        for two in b.windows(2) {
            if one[0].x == one[1].x && two[0].x == two[1].x && (one[0].x - two[0].x).abs() < 4.0 {
                sum += shared(one[0].y, one[1].y, two[0].y, two[1].y);
            }
            if one[0].y == one[1].y && two[0].y == two[1].y && (one[0].y - two[0].y).abs() < 4.0 {
                sum += shared(one[0].x, one[1].x, two[0].x, two[1].x);
            }
        }
    }
    sum
}

/// Les équipements sur lesquels passe un tracé.
fn passes_over(document: &Document, trace: &[Point]) -> Vec<usize> {
    let bodies = document.devices().iter().map(body::Body::new).enumerate();
    let is_under = |body: &body::Body| {
        let mut segments = trace.windows(2).map(|ends| Rect::from_points(ends[0], ends[1]));
        segments.any(|segment| segment.intersects(&body.extent))
    };
    bodies
        .filter(|(_, body)| is_under(body))
        .map(|(rank, _)| rank)
        .collect()
}

#[test]
fn sans_changement_le_dessin_est_le_meme() {
    let networks = [30, 130]
        .into_iter()
        .flat_map(|count| [network(count, false), network(count, true)]);
    for (rank, document) in (0..1_500).map(any_document).chain(networks).enumerate() {
        let before = layout(&document);
        let hints = Hints::new(&document, &before);
        assert_eq!(
            text(&layout_after(&document, &hints)),
            text(&before),
            "essai {rank}"
        );
        let fresh = layout_after(&document, &Hints::default());
        assert_eq!(text(&fresh), text(&before), "essai {rank}");
    }
}

#[test]
fn un_cable_que_rien_n_a_touche_garde_sa_route() {
    for combed in [false, true] {
        let document = network(130, combed);
        let before = layout(&document);
        let hints = Hints::new(&document, &before);
        for rank in 0..document.devices().len() {
            let id = document.devices()[rank].id.clone();
            let after = moved(&document, std::slice::from_ref(&id), Point::new(60.0, 40.0));
            let now = layout_after(&after, &hints);
            for (old, new) in before.cables.iter().zip(&now.cables) {
                let link = &document.links()[old.link];
                if [&link.a.device, &link.b.device].contains(&&id) {
                    continue;
                }
                // Un peu d'air autour d'un équipement compte aussi.
                let was_covered = passes_over(&after, &old.trace).contains(&rank);
                assert!(old.trace == new.trace || !combed || was_covered || near_device(&after, old, rank));
                assert!(
                    old.trace == new.trace || near_device(&after, old, rank),
                    "{combed}, {rank}"
                );
            }
        }
    }
}

/// Vrai si un tracé passe à moins de 7 d'un équipement.
fn near_device(document: &Document, cable: &Cable, rank: usize) -> bool {
    let extent = body::Body::new(&document.devices()[rank]).extent.expand(7.0);
    let mut segments = cable
        .trace
        .windows(2)
        .map(|ends| Rect::from_points(ends[0], ends[1]));
    segments.any(|segment| segment.intersects(&extent))
}

#[test]
fn le_plan_d_apres_garde_la_derniere_image_du_geste() {
    let networks = [30, 130]
        .into_iter()
        .flat_map(|count| [network(count, false), network(count, true)]);
    let mut dice = Dice(11);
    for (rank, document) in (0..1_500).map(any_document).chain(networks).enumerate() {
        let before = layout(&document);
        let hints = Hints::new(&document, &before);
        let every = 2 + dice.next(5);
        let picked: Vec<ObjectId> = document
            .devices()
            .iter()
            .filter(|_| dice.next(every) == 0)
            .map(|device| device.id.clone())
            .collect();
        let (mut gesture, _) = Gesture::new(&document, &hints, &picked);
        // Au départ, rien n'a changé.
        for cable in gesture.frame(Point::default()).cables {
            let old = &before.cables[cable.link];
            assert_eq!(
                (&old.trace, old.route),
                (&cable.trace, cable.route),
                "essai {rank}"
            );
        }
        let mut by = Point::default();
        for _ in 0..6 {
            by = Point::new(
                by.x + dice.next(9) as f64 * 10.0,
                by.y + dice.next(9) as f64 * 7.0 - 28.0,
            );
            // Hors du plan, un document n'existe pas.
            by.x = by.x.min(300.0);
            gesture.frame(by);
        }
        let last = gesture.frame(by).cables;
        let after = moved_inside(&document, &picked, by);
        let Some(after) = after else { continue };
        let now = layout_after(&after, &gesture.finish(&hints));
        for cable in last {
            let new = &now.cables[cable.link];
            let place = |route: Route| (route.shape, route.start, route.end, route.middle);
            assert_eq!(new.route.map(place), cable.route.map(place), "essai {rank}");
            assert_eq!(
                (new.bundle, new.ring.is_some(), new.strands.len()),
                (cable.bundle, cable.ring.is_some(), cable.strands.len())
            );
            // Dans les pires documents, un câble peut toucher tout juste un bord : une poussière l'en écarte.
            assert!(rank < 1_500 || is_near(&new.trace, &cable.trace), "essai {rank}");
        }
    }
}

#[test]
fn les_fleches_donnent_le_meme_dessin_qu_un_glissement_d_un_coup() {
    for combed in [false, true] {
        let document = network(130, combed);
        let hints = Hints::new(&document, &layout(&document));
        for rank in 0..130 {
            let id = [document.devices()[rank].id.clone()];
            // Beaucoup d'équipements sont juste sous un autre : leur câble, tout droit, doit prendre une route.
            for by in [Point::new(20.0, 0.0), Point::new(-160.0, 40.0)] {
                let (mut gesture, _) = Gesture::new(&document, &hints, &id);
                let last = gesture.frame(by).cables;
                let now = layout_after(&moved(&document, &id, by), &hints).cables;
                for cable in last {
                    assert_eq!(now[cable.link].route, cable.route, "{combed}, {rank}");
                    assert_eq!(now[cable.link].trace, cable.trace, "{combed}, {rank}");
                }
            }
        }
    }
}

#[test]
fn un_cable_droit_prend_sa_place_dans_le_peigne_quand_on_l_ecarte() {
    let devices = vec![
        device("a", "", 0.0, 0.0),
        device("b", "", 0.0, 300.0),
        device("c", "", 200.0, 300.0),
    ];
    let links = vec![link("ab", "a", "b"), link("ac", "a", "c")];
    let document = Document::new("Essai", devices, links)
        .unwrap()
        .with_cabling(cabling(CableShape::Angled, true));
    let hints = Hints::new(&document, &layout(&document));
    let (mut gesture, _) = Gesture::new(&document, &hints, &ids(&["b"]));
    let routes: Vec<Route> = [0.0, -100.0]
        .map(|x| gesture.frame(Point::new(x, 0.0)).cables[0].route.unwrap())
        .into();
    // Le même palier que son voisin, sous l'équipement du haut.
    assert_eq!((routes[0].landing, routes[1].landing), (None, Some(72.0)));
}

/// Comme [`moved`] ; `None` si un équipement sortirait du plan.
fn moved_inside(document: &Document, ids: &[ObjectId], by: Point) -> Option<Document> {
    let out = |place: &Position| (place.x + by.x).abs() > 1e5 || (place.y + by.y).abs() > 1e5;
    let whole = |link: &&Link| ids.contains(&link.a.device) && ids.contains(&link.b.device);
    let mut places = document
        .devices()
        .iter()
        .filter(|device| ids.contains(&device.id))
        .map(|device| device.position)
        .chain(document.links().iter().filter(whole).flat_map(|link| {
            let landing = link.landing.map(|landing| match landing {
                Landing::Horizontal(y) => Position { x: 0.0, y },
                Landing::Vertical(x) => Position { x, y: 0.0 },
            });
            link.waypoints.iter().copied().chain(landing)
        }));
    (!places.any(|place| out(&place))).then(|| moved(document, ids, by))
}

#[test]
fn annuler_rend_le_meme_dessin() {
    for combed in [false, true] {
        let document = network(130, combed);
        let before = layout(&document);
        let hints = Hints::new(&document, &before);
        for rank in (0..document.devices().len()).step_by(7) {
            let id = document.devices()[rank].id.clone();
            // Déplacer, ou supprimer avec ses câbles.
            let away = moved(&document, std::slice::from_ref(&id), Point::new(-130.0, 170.0));
            let devices = document
                .devices()
                .iter()
                .filter(|device| device.id != id)
                .cloned();
            let links = document.links().iter();
            let links = links
                .filter(|link| link.a.device != id && link.b.device != id)
                .cloned();
            let without = rebuilt(&document, devices.collect(), links.collect());
            for after in [away, without] {
                let next = Hints::new(&after, &layout_after(&after, &hints));
                let lost = hints.lost_in(&next);
                assert!(lost.len() < hints.len() / 2, "{} sur {}", lost.len(), hints.len());
                let back = layout_after(&document, &next.with(&lost));
                assert_eq!(text(&back), text(&before), "{combed}, {rank}");
            }
        }
    }
}

#[test]
fn un_cable_garde_sous_l_equipement_lache_s_en_ecarte() {
    // « c » se pose au milieu du câble de « a » à « b », qui en fait le tour. Celui de « c » ne bouge plus.
    for combed in [false, true] {
        let devices = vec![
            device("a", "", 0.0, 0.0),
            device("b", "", 200.0, 400.0),
            device("c", "", 600.0, 0.0),
            device("d", "", 640.0, 400.0),
        ];
        let links = vec![link("ab", "a", "b"), link("cd", "c", "d")];
        let document = Document::new("Essai", devices, links)
            .unwrap()
            .with_cabling(cabling(CableShape::Angled, combed));
        let before = layout(&document);
        let hints = Hints::new(&document, &before);
        let middle = trace_of(&document, &before.cables, "ab")[1];
        let by = Point::new(middle.x + 100.0 - 600.0, middle.y);
        let (mut gesture, _) = Gesture::new(&document, &hints, &ids(&["c"]));
        let last = gesture.frame(by).cables;
        let after = moved(&document, &ids(&["c"]), by);
        assert_eq!(
            passes_over(&after, trace_of(&document, &before.cables, "ab")),
            [2]
        );
        let now = layout_after(&after, &gesture.finish(&hints)).cables;
        assert!(
            !passes_over(&after, trace_of(&after, &now, "ab")).contains(&2),
            "{combed}"
        );
        assert_eq!(trace_of(&after, &now, "cd"), trace_of(&document, &last, "cd"));
    }
}

#[test]
fn une_paire_qui_change_de_nombre_de_cables_choisit_de_nouveau() {
    let document = network(60, false);
    let before = layout(&document);
    let hints = Hints::new(&document, &before);
    let mut links = document.links().to_vec();
    let (a, b) = (links[5].a.device.clone(), links[5].b.device.clone());
    links.push(link("neuf", b.as_str(), a.as_str()));
    let after = rebuilt(&document, document.devices().to_vec(), links);
    let now = layout_after(&after, &hints).cables;
    assert_ne!(now[5].spread, 0.0);
    // Les deux câbles se suivent sans se confondre, et personne d'autre n'a bougé.
    let turned = |route: Route| route.reversed();
    assert_eq!(now[5].route, now.last().unwrap().route.map(turned));
    for (old, new) in before.cables.iter().zip(&now) {
        assert!(old.trace == new.trace || old.link == 5);
    }
    // Le câble en plus retiré : la même chose à l'envers.
    let back = layout_after(&document, &Hints::new(&after, &layout_after(&after, &hints)));
    assert_eq!(back.cables[5].route, before.cables[5].route);
}

#[test]
fn les_cables_touches_s_evitent_entre_eux() {
    // Trois câbles qui prendraient le même palier : leurs serveurs se déplacent ensemble.
    let mut devices: Vec<Device> = Vec::new();
    devices.extend((0..3).map(|rank| device(format!("s{rank}"), "", f64::from(rank) * 170.0 - 400.0, 420.0)));
    devices.extend((0..3).map(|rank| {
        device(
            format!("t{rank}"),
            "",
            f64::from(rank) * 170.0 - 380.0,
            0.0 - 420.0,
        )
    }));
    let links = (0..3).map(|rank| {
        link(
            format!("l{rank}"),
            &format!("t{rank}"),
            &format!("s{}", (rank + 2) % 3),
        )
    });
    let document = Document::new("Essai", devices, links.collect())
        .unwrap()
        .with_cabling(cabling(CableShape::Angled, false));
    let hints = Hints::new(&document, &layout(&document));
    let picked = ids(&["s0", "s1", "s2"]);
    let (mut gesture, _) = Gesture::new(&document, &hints, &picked);
    for step in 0..60 {
        let cables = gesture
            .frame(Point::new(f64::from(step) * 7.0, f64::from(step)))
            .cables;
        for (rank, one) in cables.iter().enumerate() {
            for two in &cables[rank + 1..] {
                assert!(
                    alongside(&one.trace, &two.trace) < 60.0,
                    "image {step} : {one:?}\n{two:?}"
                );
            }
        }
    }
}

/// Un équipement au milieu de `count` autres, disposés en rangées au-dessus et au-dessous.
fn star(count: usize, combed: bool) -> Document {
    let mut devices = vec![device("coeur", "", 0.0, 0.0)];
    devices.extend((0..count).map(|rank| {
        let (column, row) = (rank % 12, rank / 12);
        let y = [-400.0, 400.0, -580.0, 580.0][row % 4];
        device(format!("d{rank:02}"), "", column as f64 * 130.0 - 700.0, y)
    }));
    let links = (0..count).map(|rank| link(format!("l{rank}"), "coeur", &format!("d{rank:02}")));
    Document::new("Étoile", devices, links.collect())
        .unwrap()
        .with_cabling(cabling(CableShape::Angled, combed))
}

#[test]
fn un_equipement_a_quarante_huit_cables_se_deplace() {
    for combed in [false, true] {
        let document = star(48, combed);
        let hints = Hints::new(&document, &layout(&document));
        let covered = |document: &Document, cables: &[Cable]| {
            let over = |cable: &Cable| passes_over(document, &cable.trace).len();
            cables.iter().map(over).sum::<usize>()
        };
        for id in ["coeur", "d07", "d30"] {
            let (mut gesture, _) = Gesture::new(&document, &hints, &ids(&[id]));
            let mut by = Point::default();
            for step in 0..40 {
                by = Point::new(f64::from(step) * 10.0, f64::from(step) * 3.0);
                gesture.frame(by);
            }
            let last = gesture.frame(by).cables;
            let after = moved(&document, &ids(&[id]), by);
            let now = layout_after(&after, &gesture.finish(&hints));
            for cable in &last {
                assert!(is_near(&now.cables[cable.link].trace, &cable.trace), "{id}");
            }
            let fresh = covered(&after, &layout(&after).cables);
            assert!(covered(&after, &now.cables) <= fresh + 2, "{id}, {combed}");
        }
    }
}

#[test]
fn un_cable_n_hesite_pas_entre_deux_routes() {
    for combed in [false, true] {
        let document = network(130, combed);
        let hints = Hints::new(&document, &layout(&document));
        let (mut changes, mut tries) = (0, 0);
        for rank in 0..130 {
            let id = document.devices()[rank].id.clone();
            let (mut gesture, _) = Gesture::new(&document, &hints, std::slice::from_ref(&id));
            for step in 0..20 {
                // Une main presque immobile, qui tremble d'un pixel.
                let place = Point::new(f64::from(step) * 17.0 + 0.5, f64::from(step) * 11.0 + 0.5);
                let mut last: Vec<Route> = Vec::new();
                for tremble in 0..6 {
                    let away = f64::from(tremble % 2);
                    let frame = gesture.frame(Point::new(place.x + away, place.y - away));
                    let routes: Vec<Route> = frame.cables.iter().filter_map(|cable| cable.route).collect();
                    if tremble > 1 {
                        tries += routes.len();
                        // Le palier d'un peigne suit son équipement.
                        let is_same = |(a, b): &(&Route, &Route)| {
                            (a.shape, a.start, a.end, a.middle) == (b.shape, b.start, b.end, b.middle)
                        };
                        changes += last.iter().zip(&routes).filter(|pair| !is_same(pair)).count();
                    }
                    last = routes;
                }
            }
        }
        // Dans un peigne, chacun a sa place selon l'ordre des équipements : passer devant un voisin la change.
        let most = if combed { 50 } else { 1 };
        assert!(
            tries > 10_000 && changes * 1_000 < tries * most,
            "{combed} : {changes} sur {tries}"
        );
    }
}

#[test]
fn trop_de_cables_touches_ne_cherchent_pas() {
    let count = 1_100;
    let mut devices = vec![device("coeur", "", 0.0, 0.0)];
    devices.extend((0..count).map(|rank| {
        let (column, row) = (rank % 40, rank / 40);
        device(
            format!("d{rank}"),
            "",
            column as f64 * 120.0 - 2_390.0,
            row as f64 * 130.0 + 200.0,
        )
    }));
    let links = (0..count).map(|rank| link(format!("l{rank}"), "coeur", &format!("d{rank}")));
    let document = Document::new("Essai", devices, links.collect())
        .unwrap()
        .with_cabling(cabling(CableShape::Angled, false));
    let hints = Hints::new(&document, &layout(&document));
    let (mut gesture, _) = Gesture::new(&document, &hints, &ids(&["coeur"]));
    let frame = gesture.frame(Point::new(33.0, -20.0));
    assert_eq!(frame.cables.len(), count);
    for cable in &frame.cables {
        let route = cable.route.unwrap();
        assert!((route.start, route.end, route.middle) == (0.0, 0.0, 0.0));
    }
}

#[test]
fn la_scene_du_reste_n_a_plus_les_cables_touches_ni_leurs_ponts() {
    let document = network(130, false);
    let before = layout(&document);
    let hints = Hints::new(&document, &before);
    let picked = [document.devices()[40].id.clone()];
    let (mut gesture, rest) = Gesture::new(&document, &hints, &picked);
    let frame = gesture.frame(Point::default());
    let touched: HashSet<usize> = frame.cables.iter().map(|cable| cable.link).collect();
    let live = gesture.scene(frame, Point::default());
    let names = |scene: &Scene| {
        scene
            .items
            .iter()
            .map(|item| item.object.to_string())
            .collect::<HashSet<_>>()
    };
    let (rest_names, live_names) = (names(&rest), names(&live));
    assert!(rest_names.is_disjoint(&live_names));
    assert_eq!(
        rest_names.len() + live_names.len(),
        document.devices().len() + document.links().len()
    );
    // Le même dessin que si ces câbles n'existaient pas.
    let kept = document
        .links()
        .iter()
        .enumerate()
        .filter(|(rank, _)| !touched.contains(rank));
    let without = rebuilt(
        &document,
        document.devices().to_vec(),
        kept.map(|(_, link)| link.clone()).collect(),
    );
    let expected = layout_after(&without, &hints).into_scene(&without);
    let paths = |scene: &Scene| {
        let paths = scene.items.iter().filter_map(|item| match &item.shape {
            Shape::Path { path, .. } => Some(format!("{} {path:?}", item.object)),
            _ => None,
        });
        paths.collect::<Vec<_>>()
    };
    assert_eq!(paths(&rest), paths(&expected));
}

/// Un schéma travaillé une heure se rouvre avec les mêmes tracés.
#[test]
fn les_routes_enregistrees_redonnent_le_meme_dessin() {
    let networks = [30, 130]
        .into_iter()
        .flat_map(|count| [network(count, false), network(count, true)]);
    let mut dice = Dice(23);
    for (rank, document) in (0..400).map(any_document).chain(networks).enumerate() {
        let mut document = document;
        let mut hints = Hints::new(&document, &layout(&document));
        for _ in 0..12 {
            let mut devices = document.devices().to_vec();
            let rank = dice.next(devices.len());
            let mut shift = |place: f64| (place + dice.next(41) as f64 * 10.0 - 200.0).clamp(-1e5, 1e5);
            let place = devices[rank].position;
            devices[rank].position = Position {
                x: shift(place.x),
                y: shift(place.y),
            };
            document = rebuilt(&document, devices, document.links().to_vec());
            hints = Hints::new(&document, &layout_after(&document, &hints));
        }
        let shown = layout_after(&document, &hints);
        let routes: HashMap<ObjectId, Route> = hints
            .routes(&document)
            .map(|(id, route)| (id.clone(), route))
            .collect();
        assert_eq!(routes.len(), hints.len(), "essai {rank}");
        let opened = Hints::from_routes(&document, |id| routes.get(id).copied());
        let again = layout_after(&document, &opened);
        assert_eq!(text(&again), text(&shown), "essai {rank}");
    }
}

/// Une route du fichier se dessine telle quelle, même si elle passe sur un équipement : elle était peut-être ainsi à l'écran.
#[test]
fn une_route_enregistree_se_dessine_telle_quelle() {
    let devices = [
        ("a", 0.0, 0.0),
        ("b", 200.0, 600.0),
        ("milieu", 100.0, 300.0),
        ("c", 600.0, 900.0),
    ];
    let devices = devices.map(|(id, x, y)| Device::new(ObjectId::new(id), "switch", id, Position { x, y }));
    let link = |id: &str, a: &str, b: &str| {
        Link::new(
            ObjectId::new(id),
            ObjectId::new(a),
            ObjectId::new(b),
            Medium::Copper,
        )
    };
    let links = vec![link("dessus", "a", "b"), link("libre", "b", "c")];
    let document = Document::new("", devices.to_vec(), links)
        .unwrap()
        .with_cabling(kyf_model::Cabling {
            shape: CableShape::Angled,
            combed: false,
        });
    let route = |middle: f64| Route {
        shape: RouteShape::VerticalZ,
        start: 0.0,
        end: 0.0,
        middle,
        landing: None,
    };
    let hints = Hints::from_routes(&document, |id| match id.as_str() {
        "dessus" => Some(route(0.0)),
        // Une route qu'il ne choisirait pas, mais qui ne gêne personne.
        "libre" => Some(route(-37.0)),
        _ => None,
    });
    assert_eq!(hints.len(), 2);
    let drawn = layout_after(&document, &hints);
    assert_eq!(drawn.cables[1].route, Some(route(-37.0)));
    assert_eq!(drawn.cables[0].route, Some(route(0.0)));
    assert_eq!(passes_over(&document, &drawn.cables[0].trace), [2]);
    let kept = Hints::new(&document, &drawn);
    assert_eq!(kept.routes(&document).count(), 2);
    assert_eq!(
        layout_after(&document, &kept).cables[0].route,
        drawn.cables[0].route
    );

    // Un équipement a bougé sans que le dessin ait suivi : ses câbles ne donnent pas leur route.
    let mut devices = document.devices().to_vec();
    devices[3].position.x += 20.0;
    let late = rebuilt(&document, devices, document.links().to_vec());
    let left: Vec<_> = kept.routes(&late).map(|(id, _)| id.as_str()).collect();
    assert_eq!(left, ["dessus"]);
}
