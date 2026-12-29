//! Les règles des noms et des adresses, sur le siège et sur les réseaux inventés.
//!
//! Tout se lit à l'écran, comme le voit la fenêtre : aucun calcul du placement n'est repris ici.

use kyf_app::model::Document;
use kyf_app::session::{Insets, Session};
use kyf_app::{Texts, device_side, samples};
use kyf_scene::font::Face;
use kyf_scene::label::{Label, MIN_TEXT, Side};
use kyf_scene::{Item, MAX_ZOOM, NAMES_FROM, Point, Rect, Shape, View};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Les zooms où du texte peut apparaître, et d'autres entre eux.
const ZOOMS: [f64; 24] = [
    0.34, 0.37, 0.40, 0.43, 0.47, 0.51, 0.55, 0.6, 0.64, 0.7, 0.74, 0.8, 0.85, 0.92, 1.0, 1.1, 1.22, 1.4,
    1.5, 1.8, 2.0, 2.4, 2.8, MAX_ZOOM,
];

/// Une adresse inventée par équipement, sauf un sur sept.
fn addresses(document: &Document) -> Texts {
    let address = |rank: usize| {
        let text = format!("10.{}.{}.{}/24", rank / 40_000, rank / 200 % 200, rank % 200 + 1);
        (rank % 7 != 3).then(|| Arc::from(text))
    };
    Texts {
        addresses: (0..document.devices().len()).map(address).collect(),
    }
}

fn open(document: Document) -> Session {
    let texts = addresses(&document);
    Session::with_texts(document, &texts)
}

fn documents() -> Vec<Document> {
    let generated = [50, 500, 2_000].map(|count| samples::generated(count).ok());
    let all: Vec<Document> = std::iter::once(samples::siege().ok())
        .chain(generated)
        .flatten()
        .collect();
    assert_eq!(all.len(), 4);
    all
}

fn view(zoom: f64) -> View {
    View {
        zoom,
        origin: Point::new(-300.0, 170.0),
    }
}

/// Les étiquettes écrites à cette vue, avec ce qu'elles nomment et leur place.
fn written<'a>(items: &'a [Item], view: &View) -> Vec<(&'a str, &'a Label, Rect)> {
    let label = |item: &'a Item| match &item.shape {
        Shape::Label(label) => Some((&*item.object, label, view.label(label)?.place)),
        _ => None,
    };
    items.iter().filter_map(label).collect()
}

/// Les couples de rectangles qui se touchent, parmi des rectangles rangés de gauche à droite.
fn touching(mut places: Vec<(&str, Rect)>) -> Vec<(&str, &str)> {
    places.sort_by(|a, b| a.1.min.x.total_cmp(&b.1.min.x));
    let mut found = Vec::new();
    for (rank, (name, place)) in places.iter().enumerate() {
        for (other, near) in places[rank + 1..]
            .iter()
            .take_while(|(_, near)| near.min.x <= place.max.x)
        {
            if name != other && place.intersects(near) {
                found.push((*name, *other));
            }
        }
    }
    found
}

/// Vrai si le segment touche le rectangle.
fn crosses(a: Point, b: Point, area: &Rect) -> bool {
    let (mut enter, mut leave) = (0.0_f64, 1.0_f64);
    for (start, step, low, high) in [
        (a.x, b.x - a.x, area.min.x, area.max.x),
        (a.y, b.y - a.y, area.min.y, area.max.y),
    ] {
        if step == 0.0 {
            if start < low || start > high {
                return false;
            }
        } else {
            let (first, second) = ((low - start) / step, (high - start) / step);
            enter = enter.max(first.min(second));
            leave = leave.min(first.max(second));
        }
    }
    enter <= leave
}

/// Les étiquettes qu'un câble traverse, trait compris.
fn crossed<'a>(items: &[Item], view: &View, labels: &[(&'a str, &'a Label, Rect)]) -> HashSet<&'a str> {
    const CELL: f64 = 200.0;
    let cell = |value: f64| (value / CELL).floor() as i64;
    let mut cells: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (rank, (.., place)) in labels.iter().enumerate() {
        for x in cell(place.min.x)..=cell(place.max.x) {
            for y in cell(place.min.y)..=cell(place.max.y) {
                cells.entry((x, y)).or_default().push(rank);
            }
        }
    }
    let mut found = HashSet::new();
    for item in items {
        let Shape::Path { path, stroke } = &item.shape else {
            continue;
        };
        let pen = view.pen(stroke.width);
        let mut points = Vec::new();
        let start = path.draw(&pen, |step| {
            let from = points.last().copied().unwrap_or(view.to_screen(path.start()));
            step.flatten(from, |point| points.push(point));
        });
        points.insert(0, start);
        for ends in points.windows(2) {
            let zone = Rect::from_points(ends[0], ends[1]);
            for x in cell(zone.min.x)..=cell(zone.max.x) {
                for y in cell(zone.min.y)..=cell(zone.max.y) {
                    // Un trait se cale sur les pixels : il peut bouger d'un demi, soit la marge laissée.
                    for rank in cells.get(&(x, y)).into_iter().flatten() {
                        let (name, _, place) = &labels[*rank];
                        if crosses(ends[0], ends[1], &place.expand(pen.width / 2.0 - 0.01)) {
                            found.insert(*name);
                        }
                    }
                }
            }
        }
    }
    found
}

#[test]
fn aucune_etiquette_n_en_touche_une_autre_ni_un_equipement_ni_un_cable() {
    for document in documents() {
        let title = document.title().to_owned();
        let count = document.devices().len();
        let session = open(document);
        assert!(session.shortcuts().is_none());
        let items = &session.scene().items;
        for zoom in ZOOMS {
            let view = view(zoom);
            let labels = written(items, &view);
            let mut places: Vec<(&str, Rect)> = labels
                .iter()
                .map(|(name, _, place)| (*name, place.expand(0.49)))
                .collect();
            assert_eq!(touching(places.clone()), [], "{title} à {zoom}");
            for device in session.document().devices() {
                let kind = kyf_app::catalog::find_or_generic(&device.kind);
                let side = device_side(device.size);
                let corner = Point::new(device.position.x - side / 2.0, device.position.y - side / 2.0);
                let [left, top, right, bottom] = kind.extent.map(|edge| f64::from(edge) * side / 64.0);
                let body = Rect {
                    min: Point::new(corner.x + left, corner.y + top),
                    max: Point::new(corner.x + right, corner.y + bottom),
                };
                places.push((device.id.as_str(), view.rect_to_screen(&body)));
            }
            assert_eq!(touching(places), [], "{title} à {zoom}");
            // Un nom sans aucune place libre en cache quand même : il doit rester une exception.
            let crossed = crossed(items, &view, &labels);
            println!("{title} à {zoom} : {} noms sur un câble", crossed.len());
            assert!(
                crossed.len() <= 4.max(count / 25),
                "{title} à {zoom} : {crossed:?}"
            );
            assert!(count > 13 || crossed.is_empty(), "{title} à {zoom} : {crossed:?}");
        }
    }
}

#[test]
fn de_plus_pres_aucun_texte_ne_disparait_ni_ne_change_de_cote() {
    for document in documents() {
        let session = open(document);
        let mut before: HashMap<&str, &Label> = HashMap::new();
        for zoom in ZOOMS {
            let now: HashMap<&str, &Label> = written(&session.scene().items, &view(zoom))
                .into_iter()
                .map(|(name, label, _)| (name, label))
                .collect();
            for (name, old) in &before {
                let new = now
                    .get(name)
                    .unwrap_or_else(|| panic!("{name} disparaît à {zoom}"));
                assert_eq!(
                    (old.anchor, old.side, old.shift),
                    (new.anchor, new.side, new.shift)
                );
                assert!(new.lines.len() >= old.lines.len() || new.lines.len() == 1);
            }
            before = now;
        }
        assert_eq!(before.len(), session.document().devices().len());
    }
}

#[test]
fn se_deplacer_ne_change_ni_la_place_ni_le_choix_des_etiquettes() {
    let session = open(samples::generated(500).unwrap());
    let items = &session.scene().items;
    for zoom in [0.4, 0.7, 1.3] {
        let far = View {
            zoom,
            origin: Point::new(4_321.0, -987.0),
        };
        let (here, there) = (written(items, &view(zoom)), written(items, &far));
        assert_eq!(here.len(), there.len());
        for ((name, label, place), (other, same, moved)) in here.iter().zip(&there) {
            assert!(name == other && std::ptr::eq(*label, *same));
            let back = view(zoom).to_screen(far.to_plan(moved.min));
            assert!((back.x - place.min.x).hypot(back.y - place.min.y) < 1e-6);
        }
    }
}

#[test]
fn aucun_texte_sous_douze_pixels_ni_sous_trente_quatre_pour_cent() {
    let session = open(samples::generated(500).unwrap());
    let items = &session.scene().items;
    assert!(written(items, &view(NAMES_FROM - 1e-9)).is_empty());
    let mut before: HashMap<String, f64> = HashMap::new();
    for zoom in ZOOMS {
        let view = view(zoom);
        for (name, label, _) in written(items, &view) {
            for (line, written) in view.label(label).unwrap().lines(label) {
                assert!(written.size >= MIN_TEXT);
                let size = written.size / zoom;
                let last = before.insert(format!("{name} {}", line.text()), size);
                assert!(last.is_none_or(|last| size <= last), "{name} à {zoom}");
            }
        }
    }
}

#[test]
fn deux_ouvertures_donnent_la_meme_scene() {
    for document in documents() {
        assert_eq!(open(document.clone()).scene(), open(document).scene());
    }
}

/// Les côtés de la planche 1A.
#[test]
fn le_siege_a_les_cotes_de_la_planche() {
    let session = open(samples::siege().unwrap());
    let sides: Vec<(&str, Side)> = written(&session.scene().items, &view(0.9))
        .into_iter()
        .map(|(id, label, _)| {
            let device = session
                .document()
                .device(&kyf_app::model::ObjectId::new(id))
                .unwrap();
            (device.name.as_str(), label.side)
        })
        .collect();
    assert_eq!(
        sides,
        [
            ("Internet", Side::Right),
            ("FW-1", Side::Left),
            ("FW-2", Side::Right),
            ("SW-Core", Side::Right),
            ("SW-Serveurs", Side::Right),
            ("SRV-Web", Side::Below),
            ("SRV-Fichiers", Side::Below),
            ("SW-Etage1", Side::Right),
            ("PC-101", Side::Below),
            ("Borne-Etage1", Side::Below),
            ("SW-Etage2", Side::Right),
            ("PC-201", Side::Below),
            ("Tel-201", Side::Below),
        ]
    );
}

/// La part des noms et des adresses qui s'écrivent. De loin, quelques-uns attendent : aucun n'est jamais sur un autre.
#[test]
fn presque_tous_les_noms_s_ecrivent_des_quarante_pour_cent() {
    for (document, least) in documents().into_iter().zip([100, 95, 95, 95]) {
        let title = document.title().to_owned();
        let session = open(document);
        let count = session.document().devices().len();
        for zoom in [0.34, 0.40, 0.55, 0.85, 1.0, 1.22] {
            let labels = written(&session.scene().items, &view(zoom));
            let has = |label: &Label, face| label.lines.iter().any(|line| line.face() == face);
            let part = |face| {
                let count = labels.iter().filter(|(_, label, _)| has(label, face)).count();
                count as f64 * 100.0
            };
            let names = part(Face::Strong) / count as f64;
            let addresses =
                part(Face::Mono) / addresses(session.document()).addresses.iter().flatten().count() as f64;
            println!("{title} à {zoom} : {names:.1} % des noms, {addresses:.1} % des adresses");
            assert!(
                zoom < 0.4 || names >= f64::from(least),
                "{title} à {zoom} : {names}"
            );
            assert!(
                zoom < 0.85 || names == 100.0 && addresses >= 95.0,
                "{title} à {zoom}"
            );
        }
    }
}

#[test]
fn tout_voir_tient_compte_des_textes_qui_apparaissent() {
    const BARS: Insets = Insets {
        side: 24.0,
        top: 64.0,
        bottom: 64.0,
    };
    for document in documents() {
        for (width, height) in [(470.0, 540.0), (900.0, 700.0), (1440.0, 900.0), (3440.0, 1440.0)] {
            let mut session = open(document.clone());
            session.resize(width, height);
            session.fit(BARS);
            let view = session.view();
            let place = session.scene().on_screen(&view).unwrap();
            let room = Rect::from_points(
                Point::new(BARS.side - 0.1, BARS.top - 0.1),
                Point::new(width - BARS.side + 0.1, height - BARS.bottom + 0.1),
            );
            assert!(
                room.contains(place.min) && room.contains(place.max),
                "{place:?} à {}",
                view.zoom
            );
            // Un peu plus près, quelque chose dépasserait.
            let closer = View {
                zoom: view.zoom * 1.01,
                ..view
            };
            let place = session.scene().on_screen(&closer).unwrap();
            let full = place.width() > room.width() || place.height() > room.height();
            assert!(
                full || view.zoom == 1.0,
                "{} à {}",
                session.document().title(),
                view.zoom
            );
        }
    }
}
