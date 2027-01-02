//! Des réseaux connus, puis des réseaux tirés au hasard : ce qui doit être vrai de tous.

use super::place::{Boxes, area, point};
use super::*;
use crate::tests::Dice;
use kyf_model::{CableShape, Cabling, DeviceDetails, DeviceSize, Link, Medium, Status};
use std::collections::HashMap;
use std::time::{Duration, Instant};

mod reading;

/// Un réseau qui se décrit en quelques lignes, posé n'importe comment.
struct Net {
    devices: Vec<Device>,
    links: Vec<Link>,
    dice: Dice,
}

impl Net {
    fn new(seed: u64) -> Self {
        Self {
            devices: Vec::new(),
            links: Vec::new(),
            dice: Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1),
        }
    }

    fn add(&mut self, kind: &str, name: &str) -> ObjectId {
        let id = ObjectId::new(format!("d{}", self.devices.len()));
        let place = Position {
            x: self.dice.next(1_600) as f64,
            y: self.dice.next(900) as f64,
        };
        self.devices.push(Device::new(id.clone(), kind, name, place));
        id
    }

    fn link(&mut self, a: &ObjectId, b: &ObjectId, medium: Medium) {
        let id = ObjectId::new(format!("l{}", self.links.len()));
        self.links.push(Link::new(id, a.clone(), b.clone(), medium));
    }

    fn many(&mut self, kind: &str, name: &str, count: usize, above: &[&ObjectId]) -> Vec<ObjectId> {
        (1..=count)
            .map(|rank| {
                let device = self.add(kind, &format!("{name} {rank}"));
                for one in above {
                    self.link(one, &device, Medium::Copper);
                }
                device
            })
            .collect()
    }

    fn build(self) -> Document {
        Document::new("Essai", self.devices, self.links).unwrap()
    }
}

fn ranged(document: &Document, chosen: &[ObjectId]) -> Document {
    let places = by_role(
        document,
        &Texts::of(document),
        chosen,
        &Held::default(),
        &AtomicBool::new(false),
    )
    .unwrap();
    with(document, places.devices)
}

fn straight(document: &Document, chosen: &[ObjectId]) -> Document {
    with(
        document,
        straighten(
            document,
            chosen,
            &Held::default(),
            Along::Both,
            &AtomicBool::new(false),
        )
        .unwrap()
        .devices,
    )
}

fn with(document: &Document, places: Vec<(ObjectId, Position)>) -> Document {
    let places: HashMap<ObjectId, Position> = places.into_iter().collect();
    let devices = document.devices().iter().map(|device| Device {
        position: places.get(&device.id).copied().unwrap_or(device.position),
        ..device.clone()
    });
    let moved = Document::new(document.title(), devices.collect(), document.links().to_vec()).unwrap();
    moved.with_cabling(document.cabling())
}

fn at(document: &Document, id: &ObjectId) -> Point {
    point(document.device(id).unwrap().position)
}

/// Le premier équipement qui en touche un autre, noms compris. Un nom a deux places possibles : la sienne, ou à côté de
/// l'équipement quand un câble descend de lui.
fn overlap(document: &Document, moved: impl Fn(&Device) -> bool) -> Option<String> {
    let scope = Scope::new(document, &Texts::of(document), &[], &Held::default());
    let devices = document.devices();
    let mut feet = scope.feet.clone();
    let place = |rank: usize, foot: Foot| area(foot, point(devices[rank].position), 0.0);
    let touched = |rank: usize, own: Foot, feet: &[Foot]| {
        let own = place(rank, own);
        (0..devices.len()).find(|other| {
            let one = place(*other, feet[*other]);
            let is_beside = one.max.x <= own.min.x || own.max.x <= one.min.x;
            *other != rank && !is_beside && one.min.y < own.max.y && own.min.y < one.max.y
        })
    };
    let movable = || (0..devices.len()).filter(|rank| moved(&devices[*rank]));
    for rank in movable() {
        if touched(rank, feet[rank], &feet).is_some() && touched(rank, scope.aside[rank], &feet).is_none() {
            feet[rank] = scope.aside[rank];
        }
    }
    movable().find_map(|rank| {
        let other = touched(rank, feet[rank], &feet)?;
        let [own, other] = [rank, other].map(|rank| &devices[rank]);
        Some(format!(
            "{} {} {:?}, {} {} {:?}",
            own.kind, own.name, own.position, other.kind, other.name, other.position
        ))
    })
}

/// Le premier équipement qui est au-dessus d'un autre d'un étage plus haut.
fn inverted(document: &Document) -> Option<String> {
    let mut devices: Vec<(Role, f64, &str)> = document
        .devices()
        .iter()
        .map(|device| (role(&device.kind), device.position.y, device.name.as_str()))
        .collect();
    devices.sort_by_key(|own| own.0);
    let mut lowest = [f64::NEG_INFINITY; 5];
    for (role, y, name) in devices {
        if lowest[..role as usize].iter().any(|above| *above >= y) {
            return Some(name.to_owned());
        }
        lowest[role as usize] = lowest[role as usize].max(y);
    }
    None
}

fn check(document: &Document) -> Document {
    let after = ranged(document, &[]);
    assert_eq!(overlap(&after, |_| true), None);
    assert_eq!(inverted(&after), None);
    assert_eq!(ranged(&after, &[]), after, "rangé encore, rien ne bouge");
    after
}

fn size(document: &Document) -> (f64, f64) {
    let extent = |own: fn(&Device) -> f64| {
        let places = || document.devices().iter().map(own);
        places().fold(f64::MIN, f64::max) - places().fold(f64::MAX, f64::min)
    };
    (
        extent(|device| device.position.x),
        extent(|device| device.position.y),
    )
}

#[test]
fn une_etoile_a_son_switch_au_milieu() {
    let mut net = Net::new(1);
    let internet = net.add("internet", "Internet");
    let wall = net.add("pare-feu", "FW");
    let switch = net.add("switch", "SW");
    net.link(&internet, &wall, Medium::Wan);
    net.link(&wall, &switch, Medium::Copper);
    let desks = net.many("pc", "PC", 8, &[&switch]);
    let after = check(&net.build());
    let x = at(&after, &switch).x;
    assert_eq!([at(&after, &internet).x, at(&after, &wall).x], [x, x]);
    // Une seule rangée, dans l'ordre des noms, centrée sous le switch.
    let places: Vec<Point> = desks.iter().map(|desk| at(&after, desk)).collect();
    assert!(
        places
            .windows(2)
            .all(|pair| pair[0].y == pair[1].y && pair[0].x < pair[1].x)
    );
    assert!((f64::midpoint(places[0].x, places[7].x) - x).abs() <= GRID);
}

#[test]
fn deux_coeurs_sont_cote_a_cote() {
    let mut net = Net::new(2);
    let walls = net.many("pare-feu", "FW", 2, &[]);
    net.link(&walls[0], &walls[1], Medium::HighAvailability);
    let cores = net.many("switch-coeur", "COEUR", 2, &[&walls[0], &walls[1]]);
    net.link(&cores[0], &cores[1], Medium::Dac);
    for rank in 1..=4 {
        let switch = net.many("switch", &format!("SW {rank}"), 1, &[&cores[0], &cores[1]]);
        net.many("pc", &format!("PC {rank}"), 3, &[&switch[0]]);
    }
    let after = check(&net.build());
    for pair in [&walls, &cores] {
        let [one, other] = [at(&after, &pair[0]), at(&after, &pair[1])];
        assert_eq!(one.y, other.y);
        assert_eq!(other.x - one.x, 192.0, "personne entre les deux");
    }
    // Les croisements de la redondance restent : les deux paires sont l'une sous l'autre.
    assert_eq!(at(&after, &walls[0]).x, at(&after, &cores[0]).x);
}

#[test]
fn un_anneau_descend_des_deux_cotes() {
    let mut net = Net::new(3);
    let core = net.add("switch-coeur", "COEUR");
    let mut ring = vec![core];
    for rank in 1..=6 {
        let switch = net.add("switch", &format!("SW {rank}"));
        net.link(&ring[rank - 1], &switch, Medium::SingleModeFiber);
        ring.push(switch);
    }
    net.link(&ring[6], &ring[0], Medium::SingleModeFiber);
    let after = check(&net.build());
    let height = |rank: usize| at(&after, &ring[rank]).y;
    for (left, right) in [(1, 6), (2, 5), (3, 4)] {
        assert_eq!(height(left), height(right));
    }
    assert!(height(1) < height(2) && height(2) < height(3));
}

#[test]
fn une_pile_reste_ensemble_au_dessus_des_siens() {
    let mut net = Net::new(4);
    let core = net.add("switch-coeur", "COEUR");
    let stack = net.many("switch", "PILE", 4, &[&core]);
    for pair in stack.windows(2) {
        net.link(&pair[0], &pair[1], Medium::Dac);
    }
    let desks: Vec<Vec<ObjectId>> = stack
        .iter()
        .enumerate()
        .map(|(rank, switch)| net.many("pc", &format!("PC {rank}"), 3, &[switch]))
        .collect();
    let after = check(&net.build());
    for (switch, desks) in stack.iter().zip(&desks) {
        assert_eq!(at(&after, switch).y, at(&after, &stack[0]).y);
        assert_eq!(
            at(&after, switch).x,
            at(&after, &desks[1]).x,
            "au-dessus du milieu des siens"
        );
    }
}

#[test]
fn deux_sites_sont_cote_a_cote_sous_internet() {
    let mut net = Net::new(5);
    let internet = net.add("internet", "Internet");
    let mut sites = Vec::new();
    for name in ["LYON", "NANTES"] {
        let first = net.devices.len();
        let wall = net.many("pare-feu", &format!("FW {name}"), 1, &[&internet]);
        let core = net.many("switch-coeur", &format!("COEUR {name}"), 1, &[&wall[0]]);
        let switches = net.many("switch", &format!("SW {name}"), 2, &[&core[0]]);
        for switch in &switches {
            net.many("pc", &format!("PC {name}"), 4, &[switch]);
        }
        sites.push(first..net.devices.len());
    }
    let after = check(&net.build());
    let extent = |site: &std::ops::Range<usize>| {
        let places = || {
            after.devices()[site.clone()]
                .iter()
                .map(|device| device.position.x)
        };
        (
            places().fold(f64::MAX, f64::min),
            places().fold(f64::MIN, f64::max),
        )
    };
    let (lyon, nantes) = (extent(&sites[0]), extent(&sites[1]));
    assert!(lyon.1 < nantes.0, "{lyon:?} {nantes:?}");
    let x = at(&after, &internet).x;
    assert!(lyon.0 < x && x < nantes.1);
}

#[test]
fn une_rangee_trop_longue_se_coupe() {
    // Des câbles droits s'écartent en éventail : il leur faut des rangées plus longues, pour se cacher le moins possible.
    for (shape, most) in [(CableShape::Angled, 3_000.0), (CableShape::Straight, 7_500.0)] {
        let mut net = Net::new(6);
        let switch = net.add("switch", "SW");
        net.many("pc", "POSTE", 200, &[&switch]);
        let document = net.build().with_cabling(Cabling { shape, combed: false });
        let (width, height) = size(&check(&document));
        assert!(width < most && height < 2_000.0, "{shape:?} : {width} × {height}");
    }
}

#[test]
fn un_etage_trop_long_se_coupe_aussi() {
    let mut net = Net::new(7);
    let core = net.add("switch-coeur", "COEUR");
    for rank in 1..=60 {
        let switch = net.many("switch", &format!("SW {rank}"), 1, &[&core]);
        net.many("pc", &format!("PC {rank}"), 6, &[&switch[0]]);
    }
    let document = net.build();
    for (shape, most) in [(CableShape::Angled, 7_000.0), (CableShape::Straight, 8_500.0)] {
        let after = ranged(
            &document.clone().with_cabling(Cabling { shape, combed: false }),
            &[],
        );
        assert_eq!(overlap(&after, |_| true), None);
        let (width, height) = size(&after);
        assert!(width < most && height < 4_500.0, "{shape:?} : {width} × {height}");
        // Chacun reste sous le sien, même si un étage continue plus bas.
        for link in after.links() {
            assert!(at(&after, &link.a.device).y < at(&after, &link.b.device).y);
        }
    }
}

#[test]
fn un_equipement_seul_ne_bouge_presque_pas() {
    let mut net = Net::new(8);
    let only = net.add("switch", "SW");
    let document = net.build();
    let (before, after) = (at(&document, &only), at(&check(&document), &only));
    assert!((before.x - after.x).abs() <= GRID && (before.y - after.y).abs() <= GRID);
    assert_eq!(straight(&document, &[]), document);
    let empty = Net::new(8).build();
    assert_eq!(ranged(&empty, &[]), empty);
    assert_eq!(straight(&empty, &[]), empty);
}

#[test]
fn une_boucle_ou_une_longue_file_se_rangent() {
    // Trois switchs reliés en rond, sans rien au-dessus.
    let mut net = Net::new(9);
    let switches = net.many("switch", "SW", 3, &[]);
    for (a, b) in [(0, 1), (1, 2), (2, 0)] {
        net.link(&switches[a], &switches[b], Medium::Copper);
    }
    check(&net.build());
    // Une file aussi longue que le permet un fichier : elle ne déborde ni du plan, ni de la pile d'appels.
    let mut net = Net::new(10);
    let mut last = net.add("pc", "PC 0");
    for rank in 1..3_000 {
        let next = net.add("pc", &format!("PC {rank}"));
        net.link(&last, &next, Medium::Copper);
        last = next;
    }
    let after = ranged(&net.build(), &[]);
    assert_eq!(overlap(&after, |_| true), None);
}

#[test]
fn les_ilots_sont_cote_a_cote() {
    let mut net = Net::new(11);
    for rank in 1..=2 {
        let switch = net.add("switch", &format!("SW {rank}"));
        net.many("pc", &format!("PC {rank}"), 4, &[&switch]);
    }
    net.add("serveur", "SRV");
    // Chaque îlot a ses propres étages : le serveur seul est en haut du sien.
    let after = ranged(&net.build(), &[]);
    assert_eq!(overlap(&after, |_| true), None);
    let (first, second) = (after.devices()[0].position, after.devices()[5].position);
    assert_eq!(first.y, second.y);
    assert!(second.x - first.x > 400.0);
}

#[test]
fn un_equipement_verrouille_garde_sa_place_et_son_air() {
    let mut net = Net::new(12);
    let core = net.add("switch-coeur", "COEUR");
    let switches = net.many("switch", "SW", 3, &[&core]);
    for switch in &switches {
        net.many("pc", "PC", 4, &[switch]);
    }
    for rank in [0, 2, 6] {
        net.devices[rank].locked = true;
    }
    let document = net.build();
    let after = ranged(&document, &[]);
    for rank in [0, 2, 6] {
        assert_eq!(after.devices()[rank], document.devices()[rank]);
    }
    assert_eq!(overlap(&after, |device| !device.locked), None);
    assert_eq!(ranged(&after, &[]), after);
    // Le plan se range autour de celui qui a le plus de voisins : les autres switchs sont sur sa rangée.
    assert_eq!(after.devices()[1].position.y, after.devices()[2].position.y);
    assert_eq!(after.devices()[3].position.y, after.devices()[2].position.y);
}

#[test]
fn seuls_les_choisis_bougent() {
    let mut net = Net::new(13);
    let core = net.add("switch-coeur", "COEUR");
    let switches = net.many("switch", "SW", 4, &[&core]);
    net.many("pc", "PC", 12, &[&switches[0]]);
    let document = net.build();
    let chosen = &switches[..3];
    for after in [ranged(&document, chosen), straight(&document, chosen)] {
        for (before, after) in document.devices().iter().zip(after.devices()) {
            assert!(before == after || chosen.contains(&before.id));
        }
    }
    let after = ranged(&document, chosen);
    assert_eq!(overlap(&after, |device| chosen.contains(&device.id)), None);
    assert_eq!(ranged(&after, chosen), after);
}

#[test]
fn redresser_met_en_ligne_sans_changer_la_forme() {
    let mut net = Net::new(14);
    let places = [
        (0.0, 0.0),
        (210.0, 14.0),
        (395.0, -9.0),
        (12.0, 200.0),
        (203.0, 190.0),
        (400.0, 420.0),
    ];
    for (rank, (x, y)) in places.into_iter().enumerate() {
        net.add("switch", &format!("SW {rank}"));
        net.devices[rank].position = Position { x, y };
    }
    let document = net.build();
    let after = straight(&document, &[]);
    let places: Vec<(f64, f64)> = after
        .devices()
        .iter()
        .map(|device| (device.position.x, device.position.y))
        .collect();
    let expected = [
        (0.0, 0.0),
        (203.0, 0.0),
        (395.0, 0.0),
        (0.0, 190.0),
        (203.0, 190.0),
        (395.0, 420.0),
    ];
    assert_eq!(places, expected);
    assert_eq!(straight(&after, &[]), after);
}

#[test]
fn redresser_suit_un_equipement_verrouille() {
    let mut net = Net::new(15);
    for (rank, y) in [0.0, 20.0, 25.0].into_iter().enumerate() {
        net.add("switch", &format!("SW {rank}"));
        net.devices[rank].position = Position {
            x: 200.0 * rank as f64,
            y,
        };
    }
    net.devices[0].locked = true;
    let after = straight(&net.build(), &[]);
    assert!(after.devices().iter().all(|device| device.position.y == 0.0));
}

#[test]
fn redresser_ecarte_deux_equipements_poses_l_un_sur_l_autre() {
    let mut net = Net::new(16);
    for rank in 0..3 {
        net.add("switch", &format!("SW {rank}"));
        net.devices[rank].position = Position {
            x: 10.0 * rank as f64,
            y: 0.0,
        };
    }
    let after = straight(&net.build(), &[]);
    assert_eq!(touching(&after), None);
    assert!(size(&after).0 <= 200.0);
}

/// Le premier dessin qui en touche un autre, sans compter les noms.
fn touching(document: &Document) -> Option<String> {
    let mut taken = Boxes::default();
    for device in document.devices() {
        let half = side(device.size) / 2.0;
        let foot = Foot {
            left: half,
            right: half,
            top: half,
            bottom: half,
        };
        let own = area(foot, point(device.position), 0.0);
        if taken.touches(&own) {
            return Some(device.name.clone());
        }
        taken.add(own);
    }
    None
}

/// Un réseau quelconque : îlots, boucles, jumeaux, liaisons à rebours, noms longs, tailles et verrous.
fn any_net(seed: u64) -> Document {
    let mut net = Net::new(seed);
    let kinds = [
        "internet",
        "reseau-operateur",
        "cpe",
        "routeur",
        "pare-feu",
        "switch-coeur",
        "switch-distribution",
        "switch",
        "switch",
        "serveur",
        "nas",
        "pc",
        "pc",
        "pc",
        "telephone-ip",
        "point-acces",
        "inconnu",
    ];
    let count = 1 + net.dice.next(60);
    for rank in 0..count {
        let kind = net.dice.pick(&kinds);
        let name = net.dice.pick(&[
            "",
            "A",
            "SW",
            "Un nom vraiment très long pour un équipement",
            "PC",
        ]);
        net.add(kind, format!("{name} {rank}").trim());
        net.devices[rank].size = net.dice.pick(&[
            DeviceSize::Small,
            DeviceSize::Normal,
            DeviceSize::Normal,
            DeviceSize::Large,
        ]);
        if net.dice.next(3) == 0 {
            net.devices[rank].address = Some(format!("10.0.{rank}.1/24"));
        }
    }
    let links = net.dice.next(2 * count + 1);
    for _ in 0..links {
        let (a, b) = (net.dice.next(count), net.dice.next(count));
        let (a, b) = (net.devices[a].id.clone(), net.devices[b].id.clone());
        let medium = net
            .dice
            .pick(&[Medium::Copper, Medium::Wan, Medium::HighAvailability]);
        net.link(&a, &b, medium);
    }
    let shape = net.dice.pick(&[CableShape::Straight, CableShape::Angled]);
    net.build().with_cabling(Cabling { shape, combed: false })
}

fn locked(document: &Document, dice: &mut Dice, one_in: usize) -> Document {
    let devices = document.devices().iter().map(|device| Device {
        locked: dice.next(one_in) == 0,
        ..device.clone()
    });
    let locked = Document::new("Essai", devices.collect(), document.links().to_vec()).unwrap();
    locked.with_cabling(document.cabling())
}

#[test]
fn tout_reseau_se_range_sans_rien_superposer() {
    for seed in 0..400 {
        let document = any_net(seed);
        let after = ranged(&document, &[]);
        assert_eq!(overlap(&after, |_| true), None, "tirage {seed}");
        assert_eq!(ranged(&after, &[]), after, "tirage {seed} : rangé encore");
        // L'ordre du fichier ne change rien à la forme.
        for link in after.links().iter().filter(|link| link.a.device != link.b.device) {
            let [a, b] = [&link.a, &link.b].map(|end| after.device(&end.device).unwrap());
            let (high, low) = if role(&a.kind) < role(&b.kind) {
                (a, b)
            } else {
                (b, a)
            };
            if role(&high.kind) < role(&low.kind) {
                assert!(
                    high.position.y < low.position.y,
                    "tirage {seed} : {} sous {}",
                    high.name,
                    low.name
                );
            }
        }
    }
}

#[test]
fn les_etages_se_suivent_dans_tout_reseau_d_un_seul_tenant() {
    for seed in 0..400 {
        let document = any_net(seed);
        // Un seul morceau : tous tiennent au premier.
        let mut devices = document.devices().to_vec();
        devices[0].kind = "switch".into();
        // Des noms courts : un étage trop long se couperait, et ses postes passeraient au-dessus des switchs qui suivent.
        for (rank, device) in devices.iter_mut().enumerate() {
            (device.name, device.address) = (rank.to_string(), None);
        }
        let mut links = document.links().to_vec();
        for (rank, device) in devices.iter().enumerate().skip(1) {
            let id = ObjectId::new(format!("m{rank}"));
            links.push(Link::new(
                id,
                devices[0].id.clone(),
                device.id.clone(),
                Medium::Copper,
            ));
        }
        let document = Document::new("Essai", devices, links).unwrap();
        let after = ranged(&document, &[]);
        assert_eq!(inverted(&after), None, "tirage {seed}");
    }
}

#[test]
fn un_verrouille_ne_bouge_dans_aucun_reseau() {
    for seed in 0..300 {
        let mut dice = Dice(seed + 1);
        let document = locked(&any_net(seed), &mut dice, 5);
        for (is_role, after) in [(true, ranged(&document, &[])), (false, straight(&document, &[]))] {
            for (before, after) in document.devices().iter().zip(after.devices()) {
                assert!(!before.locked || before == after, "tirage {seed}");
            }
            if is_role {
                assert_eq!(overlap(&after, |device| !device.locked), None, "tirage {seed}");
                assert_eq!(ranged(&after, &[]), after, "tirage {seed} : rangé encore");
            }
        }
    }
}

#[test]
fn les_autres_ne_bougent_dans_aucun_reseau() {
    for seed in 0..150 {
        let document = any_net(seed);
        let mut dice = Dice(seed + 1);
        let chosen: Vec<ObjectId> = document
            .devices()
            .iter()
            .filter(|_| dice.next(3) == 0)
            .map(|device| device.id.clone())
            .collect();
        if chosen.is_empty() {
            continue;
        }
        let after = ranged(&document, &chosen);
        for (before, after) in document.devices().iter().zip(after.devices()) {
            assert!(chosen.contains(&before.id) || before == after, "tirage {seed}");
        }
        assert_eq!(
            overlap(&after, |device| chosen.contains(&device.id)),
            None,
            "tirage {seed}"
        );
        assert_eq!(ranged(&after, &chosen), after, "tirage {seed} : rangé encore");
    }
}

#[test]
fn tout_reseau_se_redresse_une_fois_pour_toutes() {
    for seed in 0..400 {
        let document = any_net(seed);
        let after = straight(&document, &[]);
        assert_eq!(touching(&after), None, "tirage {seed}");
        assert_eq!(straight(&after, &[]), after, "tirage {seed} : redressé encore");
    }
}

/// Le même document, écrit dans un autre ordre.
fn shuffled(document: &Document, seed: u64) -> Document {
    let mut dice = Net::new(seed).dice;
    let (mut devices, mut links) = (document.devices().to_vec(), document.links().to_vec());
    for rank in (1..devices.len()).rev() {
        devices.swap(rank, dice.next(rank + 1));
    }
    for rank in (1..links.len()).rev() {
        links.swap(rank, dice.next(rank + 1));
    }
    let other = Document::new(document.title(), devices, links).unwrap();
    other.with_cabling(document.cabling())
}

/// Ce réseau, ses équipements posés en quelques piles.
fn stacked(document: &Document, piles: usize) -> Document {
    let places = document.devices().iter().enumerate().map(|(rank, device)| {
        let x = 70.0 * (rank % piles) as f64;
        (device.id.clone(), Position { x, y: 0.0 })
    });
    with(document, places.collect())
}

#[test]
fn des_equipements_empiles_s_ecartent_d_un_seul_coup_dans_n_importe_quel_ordre() {
    for seed in 0..200 {
        let document = any_net(seed);
        for document in [stacked(&document, 1), stacked(&document, 3), document] {
            let after = straight(&document, &[]);
            assert_eq!(touching(&after), None, "tirage {seed}");
            assert_eq!(straight(&after, &[]), after, "tirage {seed} : redressé encore");
            let other = straight(&shuffled(&document, seed), &[]);
            for device in after.devices() {
                assert_eq!(at(&other, &device.id), at(&after, &device.id), "tirage {seed}");
            }
        }
    }
}

#[test]
fn cinq_mille_equipements_empiles_s_ecartent_vite() {
    let mut net = Net::new(3);
    for rank in 0..5_000 {
        net.add("pc", &format!("PC {rank}"));
    }
    let document = stacked(&net.build(), 1);
    let start = Instant::now();
    let after = straight(&document, &[]);
    let time = start.elapsed();
    assert_eq!(touching(&after), None);
    assert_eq!(straight(&after, &[]), after);
    println!("5 000 empilés : {time:?}");
    // Large : ce poste et celui de la CI sont lents, et rien n'est optimisé ici.
    assert!(time.as_secs() < 20, "{time:?}");
}

#[test]
fn un_equipement_bien_pose_va_au_plus_pres() {
    for seed in 0..200 {
        // Posés en quinconce, tous assez loin les uns des autres, puis un peu dérangés.
        let mut net = Net::new(seed);
        for rank in 0..40 {
            net.add("switch", &format!("SW {rank}"));
            let mut shake = || net.dice.next(25) as f64 - 12.0;
            let (x, y) = (shake(), shake());
            net.devices[rank].position = Position {
                x: (rank % 8) as f64 * 180.0 + x,
                y: (rank / 8) as f64 * 160.0 + y,
            };
        }
        let document = net.build();
        let after = straight(&document, &[]);
        for (rank, (before, after)) in document.devices().iter().zip(after.devices()).enumerate() {
            let (before, after) = (before.position, after.position);
            assert!((before.x - after.x).abs() <= 24.0 && (before.y - after.y).abs() <= 24.0);
            // La même ligne et la même colonne que les siens.
            let first = straight(&document, &[]).devices()[rank % 8].position;
            assert_eq!(after.x, first.x, "tirage {seed}");
        }
    }
}

#[test]
fn le_resultat_ne_depend_pas_des_places_de_depart() {
    let net = |seed| {
        let mut net = Net::new(seed);
        let core = net.add("switch-coeur", "COEUR");
        let switches = net.many("switch", "SW", 3, &[&core]);
        net.many("pc", "PC", 7, &[&switches[1]]);
        ranged(&net.build(), &[])
    };
    let (one, other) = (net(20), net(21));
    let from = |document: &Document, rank: usize| {
        let (first, own) = (document.devices()[0].position, document.devices()[rank].position);
        (own.x - first.x, own.y - first.y)
    };
    for rank in 0..one.devices().len() {
        assert_eq!(from(&one, rank), from(&other, rank));
    }
}

#[test]
fn arreter_ne_rend_rien() {
    let document = any_net(3);
    let stop = AtomicBool::new(true);
    assert_eq!(
        by_role(&document, &Texts::default(), &[], &Held::default(), &stop),
        None
    );
    assert_eq!(
        straighten(&document, &[], &Held::default(), Along::Both, &stop),
        None
    );
}

#[test]
fn un_plan_immense_reste_dans_ses_bornes() {
    let mut net = Net::new(22);
    let core = net.add("switch-coeur", "COEUR");
    let mut last = core;
    for rank in 0..20 {
        let switch = net.add("switch", &format!("SW {rank}"));
        net.link(&last, &switch, Medium::Copper);
        net.many("pc", &format!("PC {rank}"), 40, &[&switch]);
        last = switch;
    }
    for device in &mut net.devices {
        device.position = Position {
            x: MAX_COORDINATE,
            y: -MAX_COORDINATE,
        };
    }
    let after = ranged(&net.build(), &[]);
    assert_eq!(overlap(&after, |_| true), None);
    // `with` refait le document : une place hors du plan y serait refusée.
}

#[test]
fn deux_mille_equipements_se_rangent_vite() {
    let mut net = Net::new(23);
    let cores = net.many("switch-coeur", "COEUR", 2, &[]);
    for rank in 0..80 {
        let switch = net.many("switch", &format!("SW {rank}"), 1, &[&cores[0], &cores[1]]);
        net.many("pc", &format!("PC {rank}"), 24, &[&switch[0]]);
    }
    let document = net.build();
    let start = Instant::now();
    let after = ranged(&document, &[]);
    let time = start.elapsed();
    assert_eq!(overlap(&after, |_| true), None);
    // Large : la machine d'essai est souvent occupée, et rien n'est optimisé ici.
    assert!(time < Duration::from_secs(10), "{time:?}");
}
