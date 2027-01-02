//! Le rangement avec de vraies zones : des salles autour de leurs équipements, parfois dans un site, et parfois verrouillées.

use super::*;
use kyf_scene::Point;
use kyf_scene::area::AreaTitle;

mod shape;

/// Entre les équipements du bord d'une zone et son cadre : à gauche et à droite, puis en haut et en bas.
const AIR: (f64, f64) = (80.0, 90.0);

/// Une zone autour de ceux-là.
fn around(document: &Document, name: &str, is_in: impl Fn(&Device) -> bool, more: f64) -> Option<Area> {
    let places = document.devices().iter().filter(|device| is_in(device));
    let places = places.map(|device| Rect::square(Point::new(device.position.x, device.position.y), 0.0));
    let all = places.reduce(|all, one| all.union(&one))?;
    let size = Extent {
        width: all.width() + 2.0 * (AIR.0 + more),
        height: all.height() + 2.0 * (AIR.1 + more),
    };
    let center = all.center();
    Some(Area {
        name: name.to_owned(),
        ..Area::new(id(name), at(center.x, center.y), size)
    })
}

/// Des sites de quelques salles : les équipements de chacune sont ensemble, en désordre, et les salles côte à côte.
pub(super) fn rooms(seed: u64, shape: CableShape) -> Document {
    let whole = site(seed, shape, false);
    let mut dice = Dice::new(seed + 101);
    let room = |device: &Device| -> String {
        let name: Vec<&str> = device.name.split('-').collect();
        match name[..] {
            ["SW" | "PC", site, floor, ..] => format!("Étage {site}-{floor}"),
            [_, site, _] => format!("Salle {site}"),
            _ => String::new(),
        }
    };
    let mut names: Vec<String> = whole.devices().iter().map(room).collect();
    // Un site après l'autre : deux zones se contiennent, ou ne se touchent pas.
    let site = |name: &String| name.chars().find(char::is_ascii_digit);
    names.sort_by_key(|name| (site(name), name.clone()));
    names.dedup();
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut devices = whole.devices().to_vec();
    for device in &mut devices {
        let own = room(device);
        let rank = names.iter().position(|name| *name == own).unwrap_or(0);
        let count = counts.entry(own).or_default();
        let (column, row) = (*count % 3, *count / 3);
        *count += 1;
        let by = dice.place(50, 40);
        device.position = at(
            rank as f64 * 800.0 + column as f64 * 170.0 + by.x,
            row as f64 * 170.0 + by.y,
        );
    }
    let document = Document::new("Salles", devices, whole.links().to_vec()).unwrap();
    let mut areas: Vec<Area> = Vec::new();
    for name in names.iter().filter(|name| !name.is_empty() && dice.next(4) > 0) {
        areas.extend(around(&document, name, |device| room(device) == *name, 0.0));
    }
    for site in 0..3 {
        let is_in = |device: &Device| {
            room(device).ends_with(&format!(" {site}")) || room(device).contains(&format!(" {site}-"))
        };
        if dice.next(3) == 0 {
            areas.extend(around(&document, &format!("Site {site}"), is_in, 60.0));
        }
    }
    for area in &mut areas {
        area.locked = dice.next(5) == 0;
    }
    document
        .with_cabling(Cabling { shape, combed: false })
        .with_areas(areas)
        .unwrap()
}

fn rect(area: &Area) -> Rect {
    kyf_layout::area_frame(area).rect
}

fn holds(outer: &Rect, inner: &Rect) -> bool {
    outer.contains(inner.min) && outer.contains(inner.max)
}

/// Les titres qui ne se lisent pas à 100 %, ou qui touchent un équipement ou un nom.
fn bad_titles(plan: &Plan) -> HashSet<String> {
    let view = View::default();
    let items = &plan.scene().items;
    let over: Vec<Rect> = items
        .iter()
        .filter_map(|item| match &item.shape {
            Shape::Icon { rect, .. } => Some(*rect),
            Shape::Label(label) if label.shows(1.0) => Some(label.area(1.0)),
            _ => None,
        })
        .collect();
    let titles = items.iter().filter_map(|item| match &item.shape {
        Shape::Title(title) => Some((item, &**title)),
        _ => None,
    });
    let is_bad = |title: &AreaTitle| {
        view.title(title, true).is_none_or(|placed| {
            over.iter()
                .any(|over| over.expand(-1.0).intersects(&placed.place))
        })
    };
    let drawn: HashSet<String> = titles.clone().map(|(item, _)| item.object.to_string()).collect();
    let bad = titles
        .filter(|(_, title)| is_bad(title))
        .map(|(item, _)| item.object.to_string());
    let missing = plan
        .document()
        .areas()
        .iter()
        .map(|area| area.id.as_str().to_owned());
    bad.chain(missing.filter(|id| !drawn.contains(id))).collect()
}

/// Les mêmes salles, avec des noms courts ou longs, et des adresses montrées une fois sur deux. Le contenu des zones ne change pas.
fn written_rooms(seed: u64, shape: CableShape, has_locks: bool) -> Document {
    const LONG: [&str; 4] = [
        "",
        " du bâtiment principal",
        "-réserve",
        " (ancien modèle, étage)",
    ];
    let document = rooms(seed, shape);
    let mut dice = Dice::new(seed + 303);
    let devices = document.devices().iter().enumerate().map(|(rank, device)| {
        let long = LONG[if dice.next(3) == 0 { dice.next(4) } else { 0 }];
        Device {
            name: format!("{}{long}", device.name),
            address: (dice.next(3) > 0).then(|| format!("192.0.2.{}/24", rank % 250 + 1)),
            ..device.clone()
        }
    });
    let areas = document.areas().iter().map(|area| Area {
        locked: has_locks && area.locked,
        ..area.clone()
    });
    let labels = kyf_model::LabelSettings {
        addresses: seed % 2 == 0,
        ..document.labels()
    };
    Document::new("Salles", devices.collect(), document.links().to_vec())
        .unwrap()
        .with_cabling(document.cabling())
        .with_labels(labels)
        .with_areas(areas.collect())
        .unwrap()
}

/// Ce qui déborde à ce zoom : un nom ou une adresse qui sort de sa zone, qui entre dans celle d'un autre, ou qui touche un titre.
/// Une zone verrouillée ne grandit pas : les noms des siens peuvent en sortir.
fn spilled(plan: &Plan, zoom: f64) -> Vec<String> {
    let view = View {
        zoom,
        ..View::default()
    };
    let document = plan.document();
    let items = &plan.scene().items;
    let titles: Vec<Rect> = items
        .iter()
        .filter_map(|item| match &item.shape {
            Shape::Title(title) => Some(view.title(title, true)?.place),
            _ => None,
        })
        .collect();
    let mut found = Vec::new();
    for item in items {
        let place = match &item.shape {
            Shape::Label(label) if label.shows(zoom) => label.area(zoom),
            Shape::Icon { rect, .. } => *rect,
            _ => continue,
        };
        let Some(device) = document.device(&id(&*item.object)) else {
            continue;
        };
        for area in document.areas() {
            let frame = rect(area);
            let is_out = if area.holds(device.position) {
                !area.locked && !holds(&frame.expand(1e-3), &place)
            } else {
                frame.intersects(&place)
            };
            if is_out {
                found.push(format!("{} / {}", device.name, area.name));
            }
        }
        let on_screen = view.rect_to_screen(&place);
        if titles.iter().any(|title| title.intersects(&on_screen)) {
            found.push(format!("{} sur un titre", device.name));
        }
    }
    found
}

/// Les zooms où tout doit tenir.
const ZOOMS: [f64; 7] = [tiers::TIDY_FROM, 0.64, 0.74, 0.8, 1.0, 1.5, 2.5];

/// Range puis redresse ces tirages, et compte ce qui déborde à tous ces zooms : avant, et après.
fn count_spills(seeds: std::ops::Range<u64>, has_locks: bool) -> [usize; 2] {
    let mut all = [0, 0];
    for (seed, shape) in seeds.flat_map(|seed| SHAPES.map(|shape| (seed, shape))) {
        let session = Session::new(written_rooms(seed, shape, has_locks));
        for how in [Tidy::ByRole, Tidy::Straighten] {
            let made = go(&session, how);
            let found =
                [&made.before, &made.after].map(|plan| ZOOMS.map(|zoom| spilled(plan, zoom)).concat());
            let [before, after] = [0, 1].map(|at| found[at].len());
            assert!(
                after == 0 || has_locks && after <= before,
                "tirage {seed}, {shape:?}, {how:?}, {:?} : {before} avant, {:?}",
                made.still,
                found[1]
            );
            all = [all[0] + before, all[1] + after];
        }
    }
    all
}

/// Des noms courts ou longs, des adresses, des zones voisines et des zones imbriquées : une fois rangés ou redressés, aucun nom ne sort de
/// sa zone, n'entre dans celle d'un autre ni ne touche un titre.
#[test]
fn aucun_nom_ne_deborde_d_une_zone() {
    let [before, _] = count_spills(0..20, false);
    assert!(before > 2_000, "{before}");
}

/// Le réseau de la planche 2I, avec ses deux zones : « SW-Etage2 » mordait sur la salle, d'où « SW-Serveurs » sortait, et un câble longeait
/// le titre de l'étage.
fn atelier() -> Document {
    let devices = [
        ("Internet", "internet", -420.0, -330.0),
        ("FW-1", "pare-feu", -130.0, -250.0),
        ("FW-2", "pare-feu", 250.0, -290.0),
        ("SW-Core", "switch-coeur", 20.0, -110.0),
        ("SW-Etage1", "switch", -340.0, -40.0),
        ("SW-Etage2", "switch", 190.0, 130.0),
        ("SW-Serveurs", "switch", 330.0, -10.0),
        ("PC-101", "pc", -560.0, 70.0),
        ("Borne-Etage1", "point-acces", -190.0, 100.0),
        ("SRV-Web", "serveur", 530.0, -150.0),
        ("Tel-201", "telephone-ip", 20.0, 280.0),
        ("PC-201", "pc", 320.0, 270.0),
    ];
    let devices = devices.map(|(name, kind, x, y)| Device {
        locked: name == "PC-201",
        ..Device::new(id(name), kind, name, at(x, y))
    });
    let ends = [
        ("Internet", "FW-1"),
        ("Internet", "FW-2"),
        ("FW-1", "FW-2"),
        ("FW-1", "SW-Core"),
        ("FW-2", "SW-Core"),
        ("SW-Core", "SW-Etage1"),
        ("SW-Core", "SW-Etage2"),
        ("SW-Core", "SW-Serveurs"),
        ("SW-Etage1", "PC-101"),
        ("SW-Etage1", "Borne-Etage1"),
        ("SW-Serveurs", "SRV-Web"),
        ("SW-Etage2", "Tel-201"),
        ("SW-Etage2", "PC-201"),
    ];
    let links = ends.iter().enumerate();
    let links = links.map(|(rank, (a, b))| Link::new(id(format!("c{rank}")), id(*a), id(*b), Medium::Copper));
    let area = |name: &str, place: Position, width: f64| Area {
        name: name.to_owned(),
        ..Area::new(id(name), place, Extent { width, height: 300.0 })
    };
    let areas = vec![
        area("Étage 1", at(-375.0, 30.0), 560.0),
        area("Salle serveurs", at(430.0, -80.0), 400.0),
    ];
    let document = Document::new("Atelier", devices.to_vec(), links.collect()).unwrap();
    let cabling = Cabling {
        shape: CableShape::Angled,
        combed: false,
    };
    document.with_cabling(cabling).with_areas(areas).unwrap()
}

/// Les câbles couchés trop près du bord haut d'une zone, et ceux qui passent sous un titre à 80 %.
fn skimming(plan: &Plan) -> Vec<String> {
    let mut found = Vec::new();
    let view = View {
        zoom: 0.8,
        ..View::default()
    };
    let titles = plan.scene().items.iter().filter_map(|item| match &item.shape {
        Shape::Title(title) => Some(view.title(title, true)?.place),
        _ => None,
    });
    let titles: Vec<Rect> = titles.collect();
    for item in &plan.scene().items {
        let Shape::Path { path, .. } = &item.shape else {
            continue;
        };
        for (a, b) in path.segments() {
            let on_screen = view.rect_to_screen(&Rect::from_points(a, b));
            if titles.iter().any(|title| title.intersects(&on_screen)) {
                found.push(format!("{} sous un titre", item.object));
            }
        }
        for (a, b) in path.segments().filter(|(a, b)| a.y == b.y) {
            let piece = Rect::from_points(a, b);
            for area in plan.document().areas() {
                let frame = rect(area);
                let title = Rect {
                    min: Point::new(frame.min.x, frame.min.y - 8.0),
                    max: Point::new(frame.max.x, frame.min.y + 28.0),
                };
                if title.intersects(&piece) {
                    found.push(format!("{} / {}", item.object, area.name));
                }
            }
        }
    }
    found
}

#[test]
fn les_zones_de_la_planche_contiennent_les_noms_et_rien_d_autre() {
    let mut session = Session::new(atelier());
    for how in [Tidy::ByRole, Tidy::Straighten] {
        let made = go(&session, how);
        for zoom in ZOOMS {
            let found = spilled(&made.after, zoom);
            assert!(found.is_empty(), "{how:?}, zoom {zoom} : {found:?}");
        }
        let skimming = skimming(&made.after);
        assert!(skimming.is_empty(), "{how:?} : {skimming:?}");
        if made.still.is_none() {
            made.keep(&mut session).unwrap();
        }
    }
    // Redresser seul, de même.
    let made = go(&Session::new(atelier()), Tidy::Straighten);
    assert!(spilled(&made.after, 0.8).is_empty());
}

/// Une zone verrouillée ne grandit pas et n'avance pas : coincé contre elle, un nom peut encore déborder, mais jamais plus qu'avant.
#[test]
fn une_zone_verrouillee_ne_fait_deborder_personne_de_plus() {
    let [before, after] = count_spills(0..13, true);
    assert!(before > 2_000 && after * 10 < before, "{before} {after}");
}

/// Vrai si rien de tout cela n'arrive à cette zone, d'un état de la page à l'autre : se couvrir d'un équipement ou d'une zone de plus, perdre
/// un des siens, sortir de celle qui l'entourait.
pub(super) fn is_sound(before: &Document, after: &Document, rank: usize) -> bool {
    let [old, new] = [before, after].map(|page| &page.areas()[rank]);
    let body = |device: &Device| {
        let center = Point::new(device.position.x, device.position.y);
        Rect::square(center, kyf_layout::side(device.size))
    };
    let mut devices = before.devices().iter().zip(after.devices());
    let keeps = devices.all(|(from, to)| {
        let held = old.holds(from.position);
        let enters = !rect(old).intersects(&body(from)) && rect(new).intersects(&body(to));
        held == new.holds(to.position) && (held || !enters)
    });
    let mut others = before.areas().iter().zip(after.areas());
    let fits = others.all(|(from, to)| {
        let leaves = holds(&rect(from), &rect(old)) && !holds(&rect(to).expand(1e-3), &rect(new));
        let meets = !rect(from).intersects(&rect(old)) && rect(to).intersects(&rect(new));
        !leaves && !meets
    });
    keeps && fits
}

/// Des salles, des étages et des sites, rangés puis redressés : chaque zone suit les siens ou reste avec eux, et son titre se lit.
#[test]
fn les_zones_suivent_sans_rien_prendre_ni_perdre() {
    let (mut followed, mut fixed, mut nested) = (0, 0, 0);
    for seed in 0..14 {
        for shape in SHAPES {
            let document = rooms(seed, shape);
            let mut session = Session::new(document.clone());
            for how in [Tidy::ByRole, Tidy::Straighten] {
                let made = go(&session, how);
                if made.still.is_some() {
                    continue;
                }
                let name = format!("tirage {seed}, {shape:?}, {how:?}");
                let after = Arc::clone(made.after.document());
                for (rank, (old, new)) in document.areas().iter().zip(after.areas()).enumerate() {
                    assert!(is_sound(&document, &after, rank), "{name} : {}", old.name);
                    assert!(!old.locked || old == new, "{name} : {}", old.name);
                    followed += usize::from(old != new);
                    nested += usize::from(old != new && old.name.starts_with("Site"));
                }
                let (known, bad) = (bad_titles(&made.before), bad_titles(&made.after));
                let more: Vec<_> = bad.difference(&known).collect();
                assert!(more.is_empty(), "{name} : {more:?}");
                // Une zone verrouillée où des équipements bougent se dit.
                let has_moved = |area: &&Area| {
                    let mut moves = made.moves().iter();
                    area.locked && moves.any(|own| area.holds(own.from))
                };
                let count = document.areas().iter().filter(has_moved).count();
                fixed += count;
                let said = made.said(false).1;
                assert_eq!(said.contains("verrouillée"), count > 0, "{name} : {said}");
                // L'aperçu montre les zones à leur place future, et Annuler les remet.
                let [before, next] = made.looks();
                assert_eq!(before.sheet().areas(), document.areas());
                assert_eq!(next.sheet().areas(), after.areas());
                made.keep(&mut session).unwrap().unwrap();
                assert_eq!(session.document().areas(), after.areas(), "{name}");
                assert!(session.undo().unwrap());
                assert_eq!(*session.document(), document, "{name}");
            }
        }
    }
    assert!(
        followed > 40 && fixed > 5 && nested > 3,
        "{followed} {fixed} {nested}"
    );
}

/// Un cœur et quatre postes en désordre, dans une zone verrouillée trop étroite pour une rangée.
fn locked_room() -> Session {
    let device = |(name, kind, x, y): (&str, &str, f64, f64)| Device::new(id(name), kind, name, at(x, y));
    let devices = [
        ("SW", "switch", 0.0, 400.0),
        ("PC-1", "pc", 0.0, 0.0),
        ("PC-2", "pc", 20.0, 130.0),
        ("PC-3", "pc", -15.0, 260.0),
        ("PC-4", "pc", 10.0, 540.0),
    ];
    let links = (1..5).map(|rank| {
        let host = id(format!("PC-{rank}"));
        Link::new(id(format!("c{rank}")), id("SW"), host, Medium::Copper)
    });
    let size = Extent {
        width: 200.0,
        height: 700.0,
    };
    let room = Area {
        name: "Local".to_owned(),
        locked: true,
        ..Area::new(id("z"), at(0.0, 270.0), size)
    };
    let document = Document::new("Local", devices.map(device).to_vec(), links.collect()).unwrap();
    Session::new(document.with_areas(vec![room]).unwrap())
}

#[test]
fn une_zone_verrouillee_garde_les_siens_et_la_phrase_le_dit() {
    let session = locked_room();
    let made = go(&session, Tidy::ByRole);
    assert!(made.moves().is_empty());
    assert_eq!(
        made.nothing().unwrap().to_string(),
        "Rien n'a bougé\u{a0}: une zone n'aurait pas pu suivre ses équipements."
    );
    // Redresser les laisse dedans : ils bougent, pas elle.
    let made = go(&session, Tidy::Straighten);
    assert!(!made.moves().is_empty());
    let said = made.said(false).1;
    assert!(said.contains(" 1 zone verrouillée ne bouge pas."), "{said}");
    assert_eq!(made.after.document().areas(), session.document().areas());
}

/// Ce que dit le titre du menu est ce qui se range : le contenu des zones choisies, ou les seuls équipements s'il y en a deux.
#[test]
fn ranger_vise_ce_que_dit_le_titre() {
    let whole = rooms(3, CableShape::Angled);
    let free = whole.areas().iter().map(|area| Area {
        locked: false,
        ..area.clone()
    });
    let areas: Vec<Area> = free.filter(|area| !area.name.starts_with("Site")).collect();
    assert!(areas.len() > 2);
    let empty = (0..2).map(|rank| {
        let size = Extent {
            width: 60.0,
            height: 60.0,
        };
        Area::new(
            id(format!("vide-{rank}")),
            at(-5_000.0 - 100.0 * f64::from(rank), 0.0),
            size,
        )
    });
    let areas: Vec<Area> = areas.into_iter().chain(empty).collect();
    let document = Document::new("Salles", whole.devices().to_vec(), whole.links().to_vec()).unwrap();
    let mut session = Session::new(document.with_areas(areas.clone()).unwrap());
    let title = |session: &Session| {
        crate::tidy::title(session, crate::arrange::devices(session, session.selection()))
    };
    let held = |rank: usize| {
        let devices = whole
            .devices()
            .iter()
            .filter(|device| areas[rank].holds(device.position));
        devices.map(|device| device.id.clone()).collect::<HashSet<_>>()
    };
    let aims = |session: &Session| {
        let wish = Order::new(session, Tidy::ByRole).unwrap().wish;
        wish.chosen.into_iter().collect::<HashSet<_>>()
    };
    let two = [areas[0].id.clone(), areas[1].id.clone()];
    session.select_only(two.clone());
    assert_eq!(title(&session), "Les 2 zones choisies");
    let both: HashSet<ObjectId> = held(0).union(&held(1)).cloned().collect();
    assert_eq!(aims(&session), both);
    assert_eq!(crate::tidy::why(&session), None);
    for own in go(&session, Tidy::ByRole).moves() {
        assert!(both.contains(&own.id));
    }
    // Une seule zone, ou un seul équipement avec des zones : toute la page, et le titre le dit.
    session.select_only([two[0].clone()]);
    assert_eq!(
        (title(&session), aims(&session).len()),
        ("Tout le schéma".to_owned(), 0)
    );
    let others = whole.devices().iter().map(|device| &device.id);
    let hosts: Vec<ObjectId> = others.filter(|id| !both.contains(*id)).take(2).cloned().collect();
    session.select_only(two.iter().chain(&hosts[..1]).cloned());
    assert_eq!(
        (title(&session), aims(&session).len()),
        ("Tout le schéma".to_owned(), 0)
    );
    // Deux équipements et des zones : les équipements seuls, comme pour aligner.
    session.select_only(two.iter().chain(&hosts).cloned());
    assert_eq!(title(&session), "Les 2 équipements choisis");
    assert_eq!(aims(&session), hosts.into_iter().collect());
    // Deux zones vides : la ligne est grisée, et dit pourquoi.
    session.select_only(["vide-0", "vide-1"].map(id));
    assert_eq!(title(&session), "Les 2 zones choisies");
    assert_eq!(
        crate::tidy::why(&session),
        Some("Ces zones n'ont pas deux équipements à ranger.")
    );
}
