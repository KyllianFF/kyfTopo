//! Des réseaux inventés, tirés au hasard : jamais pire qu'avant, et aucune zone n'englobe quelqu'un de plus.

use super::*;
use kyf_model::{Area, Device, DeviceSize, Extent, Landing, Link, Medium};

/// Un hasard qui se refait.
struct Dice(u64);

impl Dice {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    fn next(&mut self, count: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % count as u64) as usize
    }

    fn place(&mut self, width: usize, height: usize) -> Position {
        at(self.next(width) as f64, self.next(height) as f64)
    }
}

fn at(x: f64, y: f64) -> Position {
    Position { x, y }
}

fn id(text: impl Into<String>) -> ObjectId {
    ObjectId::new(text.into())
}

/// Un à trois sites : pare-feu, cœurs, serveurs, étages et leurs postes. `in_rows` : déjà en grille, sinon posés au hasard.
fn site(seed: u64, shape: CableShape, in_rows: bool) -> Document {
    let mut dice = Dice::new(seed);
    let mut devices = vec![("internet", "Internet".to_owned())];
    let mut ties: Vec<(usize, usize, Medium)> = Vec::new();
    for site in 0..=dice.next(3) {
        let (wall, walls) = (devices.len(), 1 + dice.next(2));
        for rank in 0..walls {
            devices.push(("pare-feu", format!("FW-{site}-{rank}")));
            ties.push((0, wall + rank, Medium::Wan));
        }
        if walls == 2 {
            ties.push((wall, wall + 1, Medium::HighAvailability));
        }
        let (core, cores) = (devices.len(), 1 + dice.next(2));
        for rank in 0..cores {
            devices.push(("switch-coeur", format!("COEUR-{site}-{rank}")));
            ties.extend((0..walls).map(|wall_rank| (wall + wall_rank, core + rank, Medium::Copper)));
        }
        if cores == 2 {
            ties.extend([(core, core + 1, Medium::Dac); 2]);
        }
        for rank in 0..dice.next(7) {
            ties.extend((0..cores).map(|own| (core + own, devices.len(), Medium::Copper)));
            devices.push(("serveur", format!("SRV-{site}-{rank}")));
        }
        for floor in 0..=dice.next(5) {
            let switch = devices.len();
            devices.push(("switch", format!("SW-{site}-{floor}")));
            ties.extend((0..cores).map(|own| (core + own, switch, Medium::MultiModeFiber)));
            for rank in 0..dice.next(12) {
                ties.push((switch, devices.len(), Medium::Copper));
                let kind = if rank % 4 == 3 { "telephone-ip" } else { "pc" };
                devices.push((kind, format!("PC-{site}-{floor}-{rank}")));
            }
        }
    }
    let wide = (devices.len() as f64).sqrt().ceil() as usize;
    let devices = devices.into_iter().enumerate().map(|(rank, (kind, name))| {
        let place = if in_rows {
            at((rank % wide) as f64 * 200.0, (rank / wide) as f64 * 170.0)
        } else {
            dice.place(1_600, 900)
        };
        Device::new(id(format!("d{rank}")), kind, name, place)
    });
    let devices = devices.collect();
    let links = ties.iter().enumerate().map(|(rank, (a, b, medium))| {
        let [a, b] = [a, b].map(|own| id(format!("d{own}")));
        Link::new(id(format!("l{rank}")), a, b, *medium)
    });
    let document = Document::new("Site", devices, links.collect()).unwrap();
    document.with_cabling(Cabling { shape, combed: false })
}

/// Un réseau sans queue ni tête : boucles, doubles, verrous, coudes, et des zones posées au hasard.
fn wild(seed: u64, shape: CableShape) -> Document {
    const KINDS: [&str; 10] = [
        "internet",
        "routeur",
        "pare-feu",
        "switch-coeur",
        "switch",
        "switch",
        "serveur",
        "pc",
        "pc",
        "inconnu",
    ];
    let mut dice = Dice::new(seed);
    let count = 1 + dice.next(40);
    let devices = (0..count).map(|rank| Device {
        locked: dice.next(7) == 0,
        size: [DeviceSize::Small, DeviceSize::Normal, DeviceSize::Large][dice.next(3)],
        ..Device::new(
            id(format!("d{rank}")),
            KINDS[dice.next(KINDS.len())],
            format!("EQ-{rank}"),
            dice.place(1_600, 900),
        )
    });
    let devices = devices.collect();
    let links = (0..dice.next(2 * count + 1)).map(|rank| {
        let [a, b] = [(); 2].map(|()| id(format!("d{}", dice.next(count))));
        let mut link = Link::new(id(format!("l{rank}")), a, b, Medium::Copper);
        match dice.next(8) {
            0 => link.waypoints = vec![dice.place(900, 900)],
            1 => link.landing = Some(Landing::Horizontal(dice.next(900) as f64)),
            _ => {}
        }
        link
    });
    let links = links.collect();
    let areas = (0..dice.next(4)).map(|rank| {
        let size = Extent {
            width: 200.0 + dice.next(500) as f64,
            height: 200.0 + dice.next(300) as f64,
        };
        Area {
            locked: dice.next(4) == 0,
            ..Area::new(id(format!("z{rank}")), dice.place(1_600, 900), size)
        }
    });
    let areas = areas.collect();
    let document = Document::new("Sauvage", devices, links).unwrap();
    let document = document.with_cabling(Cabling { shape, combed: false });
    document.with_areas(areas).unwrap()
}

/// Ce document rangé, puis ceux-là réunis loin de là dans une zone.
fn zoned(document: Document, is_in: impl Fn(&Device) -> bool) -> Document {
    let mut count = 0.0;
    let mut devices = document.devices().to_vec();
    for device in devices.iter_mut().filter(|device| is_in(device)) {
        device.position = at(
            -3_000.0 + f64::from(count as u32 % 3) * 150.0,
            (count / 3.0_f64).floor() * 150.0,
        );
        count += 1.0;
    }
    let size = Extent {
        width: 500.0,
        height: 1_900.0,
    };
    let area = Area::new(id("z"), at(-2_850.0, 800.0), size);
    let other = Document::new("Zone", devices, document.links().to_vec()).unwrap();
    other
        .with_cabling(document.cabling())
        .with_areas(vec![area])
        .unwrap()
}

fn go(session: &Session, how: Tidy) -> Preview {
    let order = Order::new(session, how).unwrap();
    order.compute(&AtomicBool::new(false)).unwrap().unwrap()
}

fn flaws(plan: &Plan) -> Flaws {
    let draft = Draft {
        version: Version::next(),
        document: Arc::clone(plan.document()),
        memory: Arc::clone(&plan.memory),
        following: None,
    };
    draft.measure().1
}

const SHAPES: [CableShape; 3] = [CableShape::Angled, CableShape::Straight, CableShape::Curved];

/// Qui est dans quelle zone.
fn inside(document: &Document) -> HashSet<(ObjectId, ObjectId)> {
    let areas = document.areas().iter();
    let all = areas.flat_map(|area| {
        let devices = document
            .devices()
            .iter()
            .filter(|device| area.holds(device.position));
        devices.map(|device| (area.id.clone(), device.id.clone()))
    });
    all.collect()
}

/// Un plan rangé, dont une zone réunit la sécurité et les serveurs, un étage, ou les serveurs ; puis n'importe quoi.
#[test]
fn une_zone_n_englobe_jamais_quelqu_un_de_plus() {
    let is_in: [fn(&Device) -> bool; 3] = [
        |device| device.name.starts_with("SRV-0") || device.name.starts_with("FW-0"),
        |device| device.name.starts_with("SW-0-0") || device.name.starts_with("PC-0-0-"),
        |device| device.name.starts_with("SRV-0"),
    ];
    let mut told = 0;
    for seed in 0..20 {
        let mut session = Session::new(site(seed, CableShape::Angled, false));
        go(&session, Tidy::ByRole).keep(&mut session).unwrap();
        let ranged = session.document().clone();
        let zoned = is_in.map(|is_in| zoned(ranged.clone(), is_in));
        for document in zoned.into_iter().chain([wild(seed, CableShape::Angled)]) {
            let before = inside(&document);
            let session = Session::new(document);
            for how in [Tidy::ByRole, Tidy::Straighten] {
                let made = go(&session, how);
                let after = inside(made.after.document());
                let more: Vec<_> = after.difference(&before).collect();
                assert!(more.is_empty(), "tirage {seed}, {how:?} : {more:?}");
                if made.still.is_none() && made.areas > 0 {
                    told += 1;
                    assert!(
                        made.said(false).1.contains("en place avec"),
                        "{}",
                        made.said(false).1
                    );
                }
            }
        }
    }
    assert!(told > 20, "{told}");
}

#[test]
fn redresser_ne_change_rien_a_un_plan_range() {
    for seed in 0..30 {
        for shape in SHAPES {
            let mut session = Session::new(site(seed, shape, false));
            let made = go(&session, Tidy::ByRole);
            if made.still.is_some() {
                continue;
            }
            made.keep(&mut session).unwrap();
            let again = go(&session, Tidy::Straighten);
            assert!(again.moves.is_empty(), "tirage {seed}, {shape:?}");
            assert_eq!(again.nothing().unwrap().to_string(), "Tout est déjà en ligne.");
        }
    }
}

/// Redressé une fois, tout de suite redressé encore : plus rien ne bouge, et le message le dit.
#[test]
fn redresser_une_fois_suffit() {
    let mut shown = 0;
    for seed in 0..30 {
        for shape in SHAPES {
            let mut session = Session::new(site(seed, shape, false));
            let made = go(&session, Tidy::Straighten);
            if made.still.is_some() {
                continue;
            }
            shown += 1;
            made.keep(&mut session).unwrap();
            let again = go(&session, Tidy::Straighten);
            assert!(
                again.moves.is_empty(),
                "tirage {seed}, {shape:?} : {:?}",
                again.moves
            );
        }
    }
    assert!(shown > 80, "{shown}");
}

/// Tout le schéma ou un tiers de celui-ci, dans les trois formes de câbles.
#[test]
fn l_apercu_n_est_jamais_pire_que_le_schema() {
    let (mut shown, mut refused, mut offered) = (0, 0, 0);
    for seed in 0..12 {
        for shape in SHAPES {
            for (document, is_part) in [
                (site(seed, shape, false), false),
                (site(seed, shape, true), true),
                (wild(seed, shape), false),
            ] {
                let mut session = Session::new(document);
                if is_part {
                    let mut dice = Dice::new(seed + 3);
                    let devices = session.document().devices().iter();
                    let chosen = devices
                        .filter(|_| dice.next(3) == 0)
                        .map(|device| device.id.clone());
                    let chosen: Vec<ObjectId> = chosen.collect();
                    session.select_only(chosen);
                }
                let before = flaws(session.plan());
                for how in [Tidy::ByRole, Tidy::Straighten] {
                    let made = go(&session, how);
                    let all = [Some(&made), made.angled()];
                    for one in all.into_iter().flatten().filter(|one| one.still.is_none()) {
                        shown += 1;
                        let after = flaws(&one.after);
                        assert!(
                            !after.is_worse_than(&before),
                            "tirage {seed}, {shape:?}, {how:?} : {before:?} puis {after:?}"
                        );
                        assert_eq!(one.covering, after.covering);
                    }
                    if let Some(angled) = made.angled() {
                        offered += 1;
                        assert_eq!((angled.covering, angled.shape), (0, Some(CableShape::Angled)));
                    }
                    if made.still == Some(Still::Best) {
                        refused += 1;
                        assert_eq!(made.nothing().unwrap().to_string(), "C'est déjà au mieux.");
                    }
                }
            }
        }
    }
    assert!(
        shown > 60 && refused > 10 && offered > 10,
        "{shown} {refused} {offered}"
    );
}

/// Ranger, et des câbles à angle : un seul pas à annuler.
#[test]
fn passer_aux_cables_a_angle_s_annule_avec_le_reste() {
    let before = site(1, CableShape::Curved, false);
    let mut session = Session::new(before.clone());
    let made = go(&session, Tidy::ByRole);
    assert!(
        made.said(false).1.contains("sur des icônes."),
        "{}",
        made.said(false).1
    );
    let angled = made.into_angled().unwrap();
    assert!(
        angled.said(false).1.contains("Les câbles passent à angle."),
        "{}",
        angled.said(false).1
    );
    angled.keep(&mut session).unwrap().unwrap();
    assert_eq!(session.document().cabling().shape, CableShape::Angled);
    assert_eq!(flaws(session.plan()).covered, 0);
    assert!(session.undo().unwrap());
    assert_eq!(*session.document(), before);
    assert!(!session.can_undo());
}

/// La même demande, une fois le schéma changé : toujours ceux que l'on avait choisis, jamais tout le schéma à leur place.
#[test]
fn une_demande_se_refait_sur_le_schema_change() {
    let mut session = Session::new(site(2, CableShape::Angled, true));
    let chosen = [id("d1"), id("d2"), id("d3")];
    session.select_only(chosen.clone());
    let wish = Order::new(&session, Tidy::ByRole).unwrap().wish().clone();
    session.select_only([]);
    let delete = |session: &mut Session, objects: &[ObjectId]| {
        let objects = objects.to_vec();
        session.play(&Command::Delete { objects }).unwrap().unwrap();
    };
    delete(&mut session, &chosen[..1]);
    let again = Order::again(&session, &wish).unwrap().unwrap();
    assert_eq!(again.version(), session.version());
    assert_eq!(again.wish().chosen, chosen[1..]);
    delete(&mut session, &chosen[1..]);
    assert!(Order::again(&session, &wish).unwrap().is_none());
    session.freeze(true);
    assert!(
        Order::again(
            &session,
            &Wish {
                how: Tidy::ByRole,
                chosen: Vec::new()
            }
        )
        .is_err()
    );
}
