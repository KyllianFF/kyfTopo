//! Le rangement avec de vraies zones : des salles autour de leurs équipements, parfois dans un site, et parfois verrouillées.

use super::*;
use kyf_scene::Point;
use kyf_scene::area::AreaTitle;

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
fn rooms(seed: u64, shape: CableShape) -> Document {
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
    names.sort();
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

/// Vrai si rien de tout cela n'arrive à cette zone, d'un état de la page à l'autre : se couvrir d'un équipement ou d'une zone de plus, perdre
/// un des siens, sortir de celle qui l'entourait.
fn is_sound(before: &Document, after: &Document, rank: usize) -> bool {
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
