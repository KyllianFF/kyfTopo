//! Des réseaux inventés, tirés au hasard : jamais pire qu'avant, et aucune zone n'englobe quelqu'un de plus.

use super::*;
use kyf_model::{
    Area, Device, DeviceDetails, DeviceSize, Extent, Landing, Link, Medium, Page, Presence, Status,
};
use kyf_scene::exit::{Exit, Form};
use kyf_scene::{Rect, Shape, View};

mod notes;
mod zones;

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
        newer: Arc::default(),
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
    // Presque toutes suivent ; quelques-unes restent encore.
    assert!(told > 10, "{told}");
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

/// Ce qu'aucun rangement n'excuse : un nom de moins, ou un équipement de plus sur un autre.
fn is_forbidden(before: &Flaws, after: &Flaws) -> bool {
    after.hidden > before.hidden || after.stacked > before.stacked
}

/// Un plan rangé et gardé, puis l'étage SW-0-0 dérangé et choisi. `None` : il n'y a presque personne sur cet étage.
fn shaken(seed: u64, shape: CableShape) -> Option<Session> {
    let mut session = Session::new(site(seed, shape, false));
    go(&session, Tidy::ByRole).keep(&mut session).unwrap();
    let floor: Vec<(ObjectId, Position)> = session
        .document()
        .devices()
        .iter()
        .filter(|device| device.name == "SW-0-0" || device.name.starts_with("PC-0-0-"))
        .map(|device| (device.id.clone(), device.position))
        .collect();
    if floor.len() < 4 {
        return None;
    }
    let mut dice = Dice::new(seed + 11);
    let places = floor[1..].iter().map(|(id, from)| {
        let by = dice.place(120, 120);
        (id.clone(), at(from.x + by.x - 60.0, from.y + by.y - 60.0))
    });
    let places = places.collect();
    session
        .play(&Command::Place {
            page: None,
            places,
            areas: Vec::new(),
            notes: Vec::new(),
            shape: None,
        })
        .unwrap();
    if let Some(draft) = session.draft() {
        assert!(session.receive(draft.compute()));
    }
    session.select_only(floor.into_iter().map(|(id, _)| id));
    Some(session)
}

/// Un étage en désordre, remis en rangée : quelques câbles de plus près d'une icône ne suffisent pas à le refuser, le bandeau les compte.
#[test]
fn un_etage_derange_se_remet_en_rangee() {
    let (mut shown, mut dearer) = (0, 0);
    for seed in 0..40 {
        for shape in SHAPES {
            let Some(session) = shaken(seed, shape) else {
                continue;
            };
            let before = flaws(session.plan());
            let made = go(&session, Tidy::ByRole);
            assert!(made.still.is_none(), "tirage {seed}, {shape:?}");
            assert_eq!(made.shape, None, "tirage {seed}, {shape:?}");
            let after = flaws(&made.after);
            assert!(!is_forbidden(&before, &after), "tirage {seed}, {shape:?}");
            assert!(
                after.astray < before.astray,
                "tirage {seed}, {shape:?} : {before:?} puis {after:?}"
            );
            shown += 1;
            dearer += usize::from(after.covered > before.covered);
        }
    }
    assert!(shown > 60 && dearer > 5, "{shown} {dearer}");
}

/// Ce qui ne va pas avec ces câbles, mais irait à angle : le bandeau le dit, et rien n'est écrit avant « Garder ».
#[test]
fn a_defaut_le_rangement_se_propose_avec_des_cables_a_angle() {
    let mut shown = 0;
    for seed in 0..40 {
        for shape in [CableShape::Straight, CableShape::Curved] {
            let document = site(seed, shape, true);
            let mut session = Session::new(document.clone());
            let mut dice = Dice::new(seed + 3);
            let devices = document.devices().iter().filter(|_| dice.next(3) == 0);
            session.select_only(devices.map(|device| device.id.clone()));
            let before = flaws(session.plan());
            let made = go(&session, Tidy::ByRole);
            if made.still.is_some() || made.shape.is_none() {
                continue;
            }
            shown += 1;
            assert_eq!(made.shape, Some(CableShape::Angled));
            assert!(made.angled().is_none(), "il l'est déjà");
            assert!(made.said(false).1.contains("Les câbles passent à angle."));
            assert!(
                !is_forbidden(&before, &flaws(&made.after)),
                "tirage {seed}, {shape:?}"
            );
            assert_eq!(*session.document(), document, "rien avant « Garder »");
            made.keep(&mut session).unwrap().unwrap();
            assert_eq!(session.document().cabling().shape, CableShape::Angled);
            assert!(session.undo().unwrap());
            assert_eq!(*session.document(), document);
            assert!(!session.can_undo());
        }
    }
    assert!(shown > 5, "{shown}");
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
                        let is_worse = match how {
                            Tidy::Straighten => after.is_worse_than(&before),
                            Tidy::ByRole => !after.is_worth(&before),
                        };
                        assert!(
                            !is_worse && !is_forbidden(&before, &after),
                            "tirage {seed}, {shape:?}, {how:?} : {before:?} puis {after:?}"
                        );
                        assert_eq!(one.covering, after.covering);
                    }
                    if let Some(angled) = made.angled() {
                        offered += 1;
                        assert_eq!((angled.covering, angled.shape), (0, Some(CableShape::Angled)));
                    }
                    if made.still == Some(Still::Unfound) {
                        refused += 1;
                        assert_eq!(made.nothing().unwrap().to_string(), "Rien de mieux trouvé.");
                    }
                }
            }
        }
    }
    assert!(
        shown > 60 && refused > 2 && offered > 10,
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
                chosen: Vec::new(),
                page: session.page_mark(),
            }
        )
        .is_err()
    );
}

/// Le même réseau sur deux pages : les étages impairs sur la seconde, avec les cœurs, qui sont sur les deux. Les câbles des autres mènent
/// d'une page à l'autre. Un équipement sur cinq a un statut qui se voit, et un sur neuf est verrouillé.
fn paged(seed: u64, shape: CableShape) -> Document {
    let whole = site(seed, shape, false);
    let mut dice = Dice::new(seed + 29);
    let (first, second) = (id("p1"), id("p2"));
    let mut devices = whole.devices().to_vec();
    for device in &mut devices {
        let floor = device.name.rsplit('-').next_back().and_then(|_| {
            let mut parts = device.name.split('-').skip(2);
            parts.next().and_then(|floor| floor.parse::<usize>().ok())
        });
        let is_floor = device.name.starts_with("SW-") || device.name.starts_with("PC-");
        let is_second = is_floor && floor.is_some_and(|floor| floor % 2 == 1);
        device.page = Some(if is_second { &second } else { &first }.clone());
        if device.name.starts_with("COEUR-") {
            device.elsewhere = vec![Presence {
                page: second.clone(),
                position: dice.place(1_600, 900),
            }];
        }
        device.locked = dice.next(9) == 0;
        let status = [Status::Planned, Status::Maintenance, Status::Down].get(dice.next(6));
        device.details = status.map(|status| {
            Arc::new(DeviceDetails {
                status: *status,
                ..DeviceDetails::default()
            })
        });
    }
    let mut links = whole.links().to_vec();
    // Des postes branchés aussi sur un équipement de l'autre page : leurs renvois partent d'une rangée serrée.
    for (rank, host) in devices
        .iter()
        .enumerate()
        .filter(|(_, own)| own.kind.as_ref() == "pc")
    {
        let others = devices
            .iter()
            .filter(|other| other.page != host.page && other.elsewhere.is_empty());
        let others: Vec<&Device> = others.collect();
        if dice.next(3) == 0 && !others.is_empty() {
            let other = others[dice.next(others.len())].id.clone();
            links.push(Link::new(
                id(format!("x{rank}")),
                host.id.clone(),
                other,
                Medium::Copper,
            ));
        }
    }
    for link in &mut links {
        link.page = Some(first.clone());
    }
    let pages = [(first, "Sièges"), (second, "Étages")].map(|(id, name)| Page {
        id,
        name: name.to_owned(),
    });
    let document = Document::paged("Deux pages", pages.to_vec(), devices, links).unwrap();
    document.with_cabling(whole.cabling())
}

/// Ce document, à cette page, son plan calculé.
fn looking(document: Document, page: usize) -> Session {
    let mut session = Session::new(document);
    session.go_to_page(page);
    if let Some(draft) = session.draft() {
        assert!(session.receive(draft.compute()));
    }
    session
}

/// Les renvois de ce plan.
fn exits(plan: &Plan) -> Vec<&Exit> {
    let items = plan.scene().items.iter();
    items
        .filter_map(|item| match &item.shape {
            Shape::Exit(exit) => Some(&**exit),
            _ => None,
        })
        .collect()
}

/// Ranger ou redresser une page ne touche qu'elle, et le même équipement reste où il était sur l'autre. Annuler depuis l'autre ramène à
/// celle-ci.
#[test]
fn seule_la_page_montree_bouge_et_annuler_y_ramene() {
    let (mut shown, mut shared) = (0, 0);
    for seed in 0..12 {
        for shape in SHAPES {
            for (page, other) in [(0, 1), (1, 0)] {
                for how in [Tidy::ByRole, Tidy::Straighten] {
                    let mut session = looking(paged(seed, shape), page);
                    let before = Arc::clone(session.shared());
                    let made = go(&session, how);
                    assert!(
                        made.angled().is_none() && made.shape.is_none(),
                        "l'autre page changerait"
                    );
                    if made.still.is_some() {
                        continue;
                    }
                    let name = format!("tirage {seed}, {shape:?}, page {page}, {how:?}");
                    for own in made.moves() {
                        let device = session.sheet().device(&own.id).unwrap();
                        assert!(!device.locked && device.position == own.from, "{name}");
                        shared += usize::from(!before.device(&own.id).unwrap().elsewhere.is_empty());
                    }
                    made.keep(&mut session).unwrap().unwrap();
                    shown += 1;
                    assert_eq!(session.page(), page, "{name}");
                    // Le plan de l'aperçu est déjà là.
                    assert!(session.draft().is_none(), "{name}");
                    assert!(Arc::ptr_eq(session.plan(), &made.after), "{name}");
                    assert_ne!(session.shared().on_page(page), before.on_page(page), "{name}");
                    assert_eq!(session.shared().on_page(other), before.on_page(other), "{name}");
                    assert!(session.go_to_page(other));
                    assert!(session.undo().unwrap());
                    assert_eq!(session.page(), page, "{name}");
                    assert_eq!(*session.shared(), before, "{name}");
                    assert!(!session.can_undo());
                }
            }
        }
    }
    assert!(shown > 30 && shared > 10, "{shown} {shared}");
}

/// À plusieurs pages, l'angle n'est pas essayé : la phrase le laisse comprendre, sans dire qu'il serait mieux.
#[test]
fn a_plusieurs_pages_la_phrase_dit_que_la_forme_des_cables_reste() {
    let (mut kept, mut others) = (0, 0);
    for seed in 0..60 {
        for shape in SHAPES {
            // Un tiers d'un réseau en grille, sur la première de deux pages.
            let whole = site(seed, shape, true);
            let pages = ["p1", "p2"].map(|name| Page {
                id: id(name),
                name: name.to_owned(),
            });
            let devices = whole.devices().iter().map(|device| Device {
                page: Some(id("p1")),
                ..device.clone()
            });
            let links = whole.links().iter().map(|link| Link {
                page: Some(id("p1")),
                ..link.clone()
            });
            let document = Document::paged("Grille", pages.to_vec(), devices.collect(), links.collect());
            let mut session = looking(document.unwrap().with_cabling(whole.cabling()), 0);
            let mut dice = Dice::new(seed + 3);
            let chosen = whole.devices().iter().filter(|_| dice.next(3) == 0);
            let chosen: Vec<ObjectId> = chosen.map(|device| device.id.clone()).collect();
            session.select_only(chosen);
            for how in [Tidy::ByRole, Tidy::Straighten] {
                let said = go(&session, how).nothing().map(|said| said.to_string());
                let Some(said) = said.filter(|said| said.starts_with("Rien de mieux")) else {
                    continue;
                };
                // Déjà à angle, ou pour redresser, l'angle ne s'essaie pas non plus sur une seule page.
                let expected = if how == Tidy::ByRole && shape != CableShape::Angled {
                    kept += 1;
                    "Rien de mieux trouvé avec cette forme de câbles."
                } else {
                    others += 1;
                    "Rien de mieux trouvé."
                };
                assert_eq!(said, expected, "tirage {seed}, {shape:?}, {how:?}");
            }
        }
    }
    assert!(kept > 5 && others > 1, "{kept} {others}");
}

/// Un renvoi n'est pas un équipement : il ne se compte pas, et ne se range pas. Une fois la page rangée, il a la place de dire où il mène.
#[test]
fn les_renvois_se_lisent_et_ne_comptent_pas() {
    let (mut shown, mut all) = (0, 0);
    for seed in 0..25 {
        for shape in SHAPES {
            for page in [0, 1] {
                let session = looking(paged(seed, shape), page);
                let before = flaws(session.plan());
                let made = go(&session, Tidy::ByRole);
                let devices = session.sheet().devices().len();
                assert!(made.moves().len() + made.locked().len() <= devices);
                if made.still.is_some() {
                    continue;
                }
                shown += 1;
                let exits = exits(&made.after);
                let leads = made
                    .after
                    .document()
                    .beyond()
                    .map_or(0, |beyond| beyond.leads.len());
                assert_eq!(exits.len(), leads);
                all += leads;
                for exit in &exits {
                    assert_eq!(
                        exit.form(1.0),
                        Some(Form::Full),
                        "tirage {seed}, {shape:?}, page {page}"
                    );
                }
                assert!(
                    !is_forbidden(&before, &flaws(&made.after)),
                    "tirage {seed}, {shape:?}"
                );
            }
        }
    }
    assert!(shown > 60 && all > 100, "{shown} {all}");
}

/// Le signe d'un statut se lit : ni une autre icône, ni son signe, ni un nom ne le couvrent une fois la page rangée.
#[test]
fn les_signes_des_statuts_ne_se_couvrent_pas() {
    let view = View::default();
    let mut seen = 0;
    for seed in 0..25 {
        for page in [0, 1] {
            let session = looking(paged(seed, CableShape::Angled), page);
            let made = go(&session, Tidy::ByRole);
            if made.still.is_some() {
                continue;
            }
            let items = &made.after.scene().items;
            let mut signs: Vec<(usize, Rect)> = Vec::new();
            let mut others: Vec<(usize, Rect)> = Vec::new();
            for (rank, item) in items.iter().enumerate() {
                match &item.shape {
                    Shape::Icon { rect, mark, .. } => {
                        others.push((rank, *rect));
                        let drawn = mark.and_then(|mark| view.mark(&mark, rect)?.bounds());
                        signs.extend(drawn.map(|place| (rank, place)));
                    }
                    Shape::Label(label) if label.shows(1.0) => others.push((rank, label.area(1.0))),
                    Shape::Exit(exit) => others.push((rank, exit.area(Form::Full, 1.0))),
                    _ => {}
                }
            }
            for (rank, sign) in &signs {
                let sign = sign.expand(-1.0);
                let mut all = others.iter().chain(&signs);
                // Deux verrouillés posés l'un sur l'autre à la main y restent.
                let stays = |rank: &usize| made.of_device(&id(&*items[*rank].object)).is_none();
                let over = all.find(|(other, place)| {
                    other != rank && place.intersects(&sign) && !(stays(rank) && stays(other))
                });
                let over = over.map(|(other, _)| &items[*other].object);
                assert_eq!(over, None, "tirage {seed}, page {page} : {}", items[*rank].object);
            }
            seen += signs.len();
        }
    }
    assert!(seen > 50, "{seen}");
}
