//! Un plan rangé se lit : aucun câble ne passe sur un équipement qui n'est pas le sien, et chaque nom s'écrit, sans câble dessus.

use super::*;
use crate::{Hints, Route, RouteShape, layout, layout_after, placement};
use kyf_scene::Scene;

/// Une icône sur la pastille de sa voisine compte comme une icône sur une autre.
#[test]
fn une_icone_ne_couvre_pas_le_signe_d_une_autre() {
    let pair = |status| {
        let device =
            |name: &str, x: f64, y: f64| Device::new(ObjectId::new(name), "serveur", name, Position { x, y });
        let mut first = device("A", 0.0, 0.0);
        first.details = (status != Status::Active).then(|| {
            std::sync::Arc::new(DeviceDetails {
                status,
                ..DeviceDetails::default()
            })
        });
        let second = device("B", 4.0, -56.0);
        Document::new("Essai", vec![first, second], Vec::new()).unwrap()
    };
    assert_eq!(before(&pair(Status::Active)).stacked, 0);
    assert_eq!(before(&pair(Status::Maintenance)).stacked, 1);
}

/// Comment un schéma se lit à 100 %, tel qu'il s'ouvre.
fn before(document: &Document) -> Flaws {
    let layout = layout(document);
    let labels = placement::place(document, &layout, &[], &Texts::of(document));
    flaws(document, &layout, Written::new(&labels, &Scene::default()), 1.0)
}

/// Le même rangé, avec ses câbles dans leurs couloirs.
fn after(document: &Document) -> (Document, Flaws) {
    let after = ranged(document, &[]);
    let flaws = laned(&after);
    (after, flaws)
}

/// Comment se lit un plan rangé, une fois ses câbles dans leurs couloirs.
fn laned(after: &Document) -> Flaws {
    let texts = Texts::of(after);
    let moved = after.devices().iter().map(|device| &device.id).collect();
    let lanes = routes(after, &texts, &moved, |_| None, &AtomicBool::new(false)).unwrap();
    let hints = Hints::from_routes(after, |id| lanes.get(id).copied());
    let layout = layout_after(after, &hints);
    let labels = placement::place(after, &layout, &[], &texts);
    flaws(after, &layout, Written::new(&labels, &Scene::default()), 1.0)
}

/// Le même sans les câbles à l'horizontale. Un câble entre deux équipements d'une même rangée va tout droit, quoi qu'il y ait entre eux.
fn without_level(document: &Document) -> Document {
    let is_level = |link: &&Link| at(document, &link.a.device).y == at(document, &link.b.device).y;
    let links = document.links().iter().filter(|link| !is_level(link)).cloned();
    let other = Document::new("Essai", document.devices().to_vec(), links.collect()).unwrap();
    other.with_cabling(document.cabling())
}

fn shaped(net: Net, shape: CableShape) -> Document {
    net.build().with_cabling(Cabling { shape, combed: false })
}

/// Des postes, une borne et deux téléphones sous un switch.
fn floor(net: &mut Net, name: &str, above: &[&ObjectId], hosts: usize) -> ObjectId {
    let switch = net.add("switch", &format!("SW-{name}"));
    for one in above {
        net.link(one, &switch, Medium::MultiModeFiber);
    }
    net.many("pc", &format!("PC-{name}"), hosts, &[&switch]);
    net.many("point-acces", &format!("AP-{name}"), 1, &[&switch]);
    net.many("telephone-ip", &format!("TEL-{name}"), 2, &[&switch]);
    switch
}

fn star() -> Net {
    let mut net = Net::new(40);
    let wall = net.add("pare-feu", "FW-01");
    let switch = net.add("switch", "SW-01");
    net.link(&wall, &switch, Medium::Copper);
    net.many("serveur", "SRV-FICHIERS", 2, &[&switch]);
    net.many("pc", "PC-ACCUEIL", 8, &[&switch]);
    net
}

fn double_core(floors: usize, hosts: usize) -> Net {
    let mut net = Net::new(41);
    let internet = net.add("internet", "Internet");
    let walls = net.many("pare-feu", "FW-SIEGE", 2, &[&internet]);
    net.link(&walls[0], &walls[1], Medium::HighAvailability);
    let cores = net.many("switch-coeur", "COEUR-SIEGE", 2, &[&walls[0], &walls[1]]);
    net.link(&cores[0], &cores[1], Medium::Dac);
    let servers = net.many("serveur", "SRV-SIEGE", 6, &[&cores[0], &cores[1]]);
    net.many("nas", "SAUVEGARDE", 1, &[&servers[0], &servers[1]]);
    for rank in 1..=floors {
        floor(&mut net, &format!("ETAGE-{rank}"), &[&cores[0], &cores[1]], hosts);
    }
    net
}

fn two_sites() -> Net {
    let mut net = Net::new(42);
    let internet = net.add("internet", "Internet");
    for (site, floors) in [("LYON", 3), ("NANTES", 2)] {
        let wall = net.add("pare-feu", &format!("FW-{site}"));
        net.link(&internet, &wall, Medium::Wan);
        let core = net.add("switch-coeur", &format!("COEUR-{site}"));
        net.link(&wall, &core, Medium::Copper);
        net.many("serveur", &format!("SRV-{site}"), 2, &[&core]);
        for rank in 1..=floors {
            floor(&mut net, &format!("{site}-{rank}"), &[&core], 4);
        }
    }
    net
}

/// Des switchs reliés en rond, ou seulement l'un à l'autre, et au cœur par les deux bouts ou par chacun.
fn chained(is_ring: bool) -> Net {
    let mut net = Net::new(43);
    let core = net.add("switch-coeur", "COEUR-01");
    let mut last: Option<ObjectId> = None;
    for rank in 1..=6 {
        let is_end = rank == 1 || rank == 6;
        let above: Vec<&ObjectId> = (!is_ring || is_end).then_some(&core).into_iter().collect();
        let switch = net.many("switch", &format!("SW-{rank}"), 1, &above).remove(0);
        net.many("pc", &format!("PC-{rank}"), 3, &[&switch]);
        if let Some(last) = last {
            net.link(&last, &switch, Medium::Dac);
        }
        last = Some(switch);
    }
    net
}

fn crowd(count: usize) -> Net {
    let mut net = Net::new(44);
    let wall = net.add("pare-feu", "FW-01");
    let switch = net.add("switch", "SW-01");
    net.link(&wall, &switch, Medium::Copper);
    net.many("pc", "POSTE", count, &[&switch]);
    net
}

fn alone() -> Net {
    let mut net = Net::new(45);
    for kind in ["switch", "pc", "telephone-ip", "point-acces", "nas", "imprimante"] {
        net.many(kind, &format!("EQUIPEMENT-{kind}"), 2, &[]);
    }
    net
}

/// Les réseaux que l'on dessine tous les jours.
fn known() -> Vec<(&'static str, Net)> {
    vec![
        ("étoile", star()),
        ("double cœur", double_core(5, 4)),
        ("deux sites", two_sites()),
        ("anneau", chained(true)),
        ("pile", chained(false)),
        ("seuls", alone()),
    ]
}

/// Un réseau comme on en rencontre : des sites, un ou deux cœurs, des étages inégaux, des switchs en cascade, des serveurs.
fn any_site(seed: u64) -> Net {
    let mut net = Net::new(seed);
    let internet = net.add("internet", "Internet");
    for site in 1..=1 + net.dice.next(3) {
        let wall = net.add("pare-feu", &format!("FW-SITE-{site}"));
        net.link(&internet, &wall, Medium::Wan);
        // Parfois deux pare-feu, et un routeur vers un opérateur, branché aux deux.
        let mut walls = vec![wall];
        if net.dice.next(2) == 0 {
            let other = net.add("pare-feu", &format!("FW-SITE-{site}-B"));
            net.link(&internet, &other, Medium::Wan);
            net.link(&walls[0], &other, Medium::HighAvailability);
            let router = net.add("routeur", &format!("RTR-SITE-{site}"));
            let provider = net.add("reseau-operateur", &format!("OPERATEUR-{site}"));
            net.link(&provider, &router, Medium::Wan);
            walls.push(other);
            for wall in &walls {
                net.link(&router, wall, Medium::Copper);
            }
        }
        let walls: Vec<&ObjectId> = walls.iter().collect();
        let count = 1 + net.dice.next(2);
        let cores = net.many("switch-coeur", &format!("COEUR-SITE-{site}"), count, &walls);
        let cores: Vec<&ObjectId> = cores.iter().collect();
        if let [one, other] = cores[..] {
            net.link(one, other, Medium::Dac);
        }
        let servers = net.dice.next(9);
        net.many("serveur", &format!("SRV-{site}"), servers, &cores);
        for rank in 0..1 + net.dice.next(6) {
            let hosts = net.dice.next(14);
            let switch = floor(&mut net, &format!("{site}-{rank}"), &cores, hosts);
            if net.dice.next(4) == 0 {
                let hosts = net.dice.next(6);
                floor(&mut net, &format!("{site}-{rank}-BIS"), &[&switch], hosts);
            }
        }
    }
    net
}

/// Ce qui empêche de lire. Les croisements de redondance restent, et le dernier d'une rangée coupée en deux est seul sur la sienne.
fn unread(flaws: Flaws) -> Flaws {
    Flaws {
        tangled: 0,
        astray: 0,
        ..flaws
    }
}

#[test]
fn tout_se_lit_sur_un_reseau_ordinaire() {
    for shape in [CableShape::Angled, CableShape::Straight] {
        for (name, net) in known() {
            let (_, flaws) = after(&shaped(net, shape));
            // Un câble droit entre deux switchs d'une pile passe là où s'écrirait leur nom : il s'interrompt autour de lui.
            let crossed = if (name, shape) == ("pile", CableShape::Straight) {
                4
            } else {
                0
            };
            assert!(flaws.crossed <= crossed, "{name}, {shape:?} : {flaws:?}");
            assert_eq!(
                Flaws {
                    crossed: 0,
                    ..unread(flaws)
                },
                Flaws::default(),
                "{name}, {shape:?}"
            );
        }
    }
}

#[test]
fn tout_se_lit_jusqu_a_deux_cents_equipements_et_au_dela() {
    for (name, net) in [
        ("200 postes", crowd(200)),
        ("un campus", double_core(10, 16)),
        ("seize étages", double_core(16, 12)),
    ] {
        let (after, flaws) = after(&shaped(net, CableShape::Angled));
        assert!(after.devices().len() > 200);
        assert_eq!(unread(flaws), Flaws::default(), "{name}");
    }
}

#[test]
fn tout_se_lit_sur_un_reseau_tire_au_hasard() {
    for seed in 0..120 {
        let (_, flaws) = after(&shaped(any_site(seed), CableShape::Angled));
        assert_eq!(unread(flaws), Flaws::default(), "tirage {seed}");
    }
}

#[test]
fn jamais_pire_qu_avant() {
    for seed in 0..120 {
        for shape in [CableShape::Angled, CableShape::Straight] {
            let document = shaped(any_site(seed), shape);
            let (before, (_, after)) = (before(&document), after(&document));
            assert!(
                after.covered <= before.covered && after.hidden == 0,
                "tirage {seed}, {shape:?} : {before:?} puis {after:?}"
            );
        }
    }
}

/// Des câbles d'un équipement quelconque à un autre, comme personne n'en tire : c'est l'ensemble qui compte.
#[test]
fn jamais_pire_qu_avant_meme_sans_queue_ni_tete() {
    let (mut angled, mut straight) = ((0, 0), (0, 0));
    for seed in 0..200 {
        let document = any_net(seed);
        let before = before(&document);
        let (ranged, after) = after(&document);
        assert!(
            after.hidden <= before.hidden,
            "tirage {seed} : {before:?} puis {after:?}"
        );
        if document.cabling().shape == CableShape::Angled {
            angled.0 += before.covered;
            angled.1 += laned(&without_level(&ranged)).covered;
        } else {
            straight.0 += before.covered;
            straight.1 += after.covered;
        }
    }
    assert!(10 * angled.1 < angled.0, "{angled:?}");
    assert!(straight.1 < straight.0, "{straight:?}");
}

/// Un câble que rien ne touche garde sa route, sauf si un équipement vient se poser dessus.
#[test]
fn un_cable_que_rien_ne_touche_garde_sa_route() {
    let mut net = Net::new(50);
    let places = [(0.0, 0.0), (400.0, 400.0), (900.0, 0.0), (200.0, 200.0)];
    for (rank, (x, y)) in places.into_iter().enumerate() {
        net.add("switch", &format!("SW {rank}"));
        net.devices[rank].position = Position { x, y };
    }
    let ids: Vec<ObjectId> = net.devices.iter().map(|device| device.id.clone()).collect();
    net.link(&ids[0], &ids[1], Medium::Copper);
    net.link(&ids[2], &ids[1], Medium::Copper);
    let document = shaped(net, CableShape::Angled);
    let own = Route {
        landing: Some(200.0),
        ..Route::plain(RouteShape::VerticalZ)
    };
    let first = document.links()[0].id.clone();
    let lanes = |moved: usize| {
        let moved = HashSet::from([&document.devices()[moved].id]);
        let before = |id: &ObjectId| (*id == first).then_some(own);
        routes(
            &document,
            &Texts::of(&document),
            &moved,
            before,
            &AtomicBool::new(false),
        )
        .unwrap()
    };
    // Le troisième a bougé, loin de ce câble : lui seul prend un couloir.
    let found = lanes(2);
    assert_eq!(found.get(&first), Some(&own));
    assert_eq!(found.len(), 2);
    // Le dernier vient de se poser sur son palier : la route n'est pas rendue, le câble en choisira une.
    assert!(!lanes(3).contains_key(&first));
}

/// Des câbles droits ou courbes n'ont pas de couloir, et s'arrêter ne rend rien.
#[test]
fn seuls_les_cables_a_angle_ont_un_couloir() {
    let lanes = |shape: CableShape, is_stopped: bool| {
        let document = ranged(&shaped(two_sites(), shape), &[]);
        let moved = document.devices().iter().map(|device| &device.id).collect();
        let stop = AtomicBool::new(is_stopped);
        routes(&document, &Texts::of(&document), &moved, |_| None, &stop)
    };
    for shape in [CableShape::Straight, CableShape::Curved] {
        assert_eq!(lanes(shape, false), Some(HashMap::new()));
    }
    assert!(!lanes(CableShape::Angled, false).unwrap().is_empty());
    assert_eq!(lanes(CableShape::Angled, true), None);
}

/// Un switch et ses postes, aux places données : combien ne sont pas à la leur.
fn out_of_place(places: &[(f64, f64)]) -> usize {
    let mut net = Net::new(1);
    let switch = net.add("switch", "SW");
    for rank in 0..places.len() {
        let host = net.add("pc", &format!("PC-{rank}"));
        net.link(&switch, &host, Medium::Copper);
    }
    let all = [(0.0, 0.0)].into_iter().chain(places.iter().copied());
    for (device, (x, y)) in net.devices.iter_mut().zip(all) {
        device.position = Position { x, y };
    }
    let document = Document::new("Étage", net.devices, net.links).unwrap();
    super::super::astray::astray(&document)
}

#[test]
fn qui_n_est_pas_a_sa_place_se_compte() {
    assert_eq!(
        out_of_place(&[(0.0, 90.0), (80.0, 90.0), (160.0, 90.0)]),
        0,
        "une rangée"
    );
    assert_eq!(
        out_of_place(&[(40.0, 90.0), (40.0, 180.0), (40.0, 270.0)]),
        0,
        "une colonne"
    );
    assert_eq!(
        out_of_place(&[(0.0, 90.0), (80.0, 90.0), (160.0, 120.0)]),
        1,
        "hors de la rangée"
    );
    assert_eq!(
        out_of_place(&[(0.0, 90.0), (80.0, 90.0), (190.0, 90.0), (270.0, 90.0)]),
        1,
        "un écart inégal"
    );
    assert_eq!(
        out_of_place(&[(0.0, -90.0), (80.0, -90.0)]),
        2,
        "plus haut que leur switch"
    );
    assert_eq!(out_of_place(&[(35.0, 300.0)]), 0, "seul");
}

#[test]
fn aligner_vaut_quelques_cables_mais_jamais_un_nom() {
    let before = Flaws {
        covered: 2,
        astray: 9,
        ..Flaws::default()
    };
    let after = Flaws {
        covered: 5,
        ..Flaws::default()
    };
    assert!(after.is_worse_than(&before) && after.is_worth(&before) && after.gains_on(&before));
    assert!(!Flaws { hidden: 1, ..after }.is_worth(&before));
    assert!(!Flaws { stacked: 1, ..after }.is_worth(&before));
    assert!(!Flaws { covered: 11, ..after }.is_worth(&before));
    assert!(!Flaws { tangled: 48, ..after }.is_worth(&before));
    assert!(before.is_worth(&before) && !before.gains_on(&before));
}
