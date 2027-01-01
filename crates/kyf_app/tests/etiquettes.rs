//! Les règles des étiquettes, sur le siège, les modèles, les faisceaux et les réseaux inventés.
//!
//! Tout se lit à l'écran, comme le voit la fenêtre : aucun calcul du placement n'est repris ici.

use kyf_app::model::Document;
use kyf_app::samples::{self, Template};
use kyf_app::session::{Insets, Session};
use kyf_app::{Texts, device_side};
use kyf_scene::font::Face;
use kyf_scene::label::{Label, MIN_TEXT, Owner, Side};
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
        cables: true,
    }
}

fn open(document: Document) -> Session {
    let texts = addresses(&document);
    Session::with_texts(document, &texts)
}

fn documents() -> Vec<Document> {
    let generated = [50, 500, 2_000].map(|count| samples::generated(count).ok());
    let templates = Template::ALL.map(|template| samples::template(template).ok());
    let all: Vec<Document> = [samples::siege().ok(), samples::bundles().ok()]
        .into_iter()
        .chain(generated)
        .chain(templates)
        .flatten()
        .collect();
    assert_eq!(all.len(), 10);
    all
}

fn view(zoom: f64) -> View {
    View {
        zoom,
        origin: Point::new(-300.0, 170.0),
    }
}

/// Une étiquette écrite : un nom pour la suivre de zoom en zoom, elle, et sa place.
type Written<'a> = (String, &'a Label, Rect);

/// Les étiquettes écrites à cette vue. Deux textes d'une même chose au même endroit ont le même nom : l'un remplace l'autre.
fn written<'a>(items: &'a [Item], view: &View) -> Vec<Written<'a>> {
    let label = |item: &'a Item| match &item.shape {
        Shape::Label(label) => {
            let Point { x, y } = label.anchor;
            let name = format!("{} {x} {y} {}", item.object, label.row.rank);
            Some((name, label, view.label(label)?.place))
        }
        _ => None,
    };
    items.iter().filter_map(label).collect()
}

/// Seulement les noms des équipements, avec leur identifiant.
fn names<'a>(items: &'a [Item], view: &View) -> Vec<(&'a str, &'a Label)> {
    let label = |item: &'a Item| match &item.shape {
        Shape::Label(label) if label.owner == Owner::Device && label.shows(view.zoom) => {
            Some((&*item.object, label))
        }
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
fn crossed<'a>(items: &[Item], view: &View, labels: &'a [Written]) -> HashSet<&'a str> {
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
                            found.insert(name.as_str());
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
                .map(|(name, _, place)| (name.as_str(), place.expand(0.49)))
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
            let crossed = crossed(items, &view, &labels);
            let under = |matters: fn(&Label) -> bool| {
                let labels = labels.iter().filter(|(name, ..)| crossed.contains(name.as_str()));
                labels.filter(|(_, label, _)| matters(label)).count()
            };
            // Un nom sans aucune place libre en cache quand même : il doit rester une exception.
            let names = under(|label| label.owner == Owner::Device);
            println!("{title} à {zoom} : {names} noms sur un câble");
            assert!(names <= 4.max(count / 25), "{title} à {zoom} : {names}");
            assert!(count > 13 || names == 0, "{title} à {zoom} : {names}");
            let ports = under(|label| label.owner == Owner::Cable && label.frame.is_none());
            assert_eq!(ports, 0, "{title} à {zoom} : un port sur un câble");
            // Et chaque VLAN est sur le sien.
            let vlans = labels
                .iter()
                .filter(|(_, label, _)| label.frame.is_some())
                .count();
            assert_eq!(under(|label| label.frame.is_some()), vlans, "{title} à {zoom}");
            for item in items {
                let Shape::Ring { ellipse, .. } = &item.shape else {
                    continue;
                };
                let outline: Vec<Point> = ellipse.outline().map(|point| view.to_screen(point)).collect();
                let own = |(_, label, place): &&Written| {
                    label.owner == Owner::Cable && outline.iter().any(|point| place.contains(*point))
                };
                assert!(
                    labels.iter().find(own).is_none(),
                    "{title} à {zoom} : une ellipse cachée"
                );
            }
        }
    }
}

#[test]
fn de_plus_pres_aucun_texte_ne_disparait_ni_ne_change_de_cote() {
    for document in documents() {
        let session = open(document);
        let mut before: HashMap<String, &Label> = HashMap::new();
        for zoom in ZOOMS {
            let now: HashMap<String, &Label> = written(&session.scene().items, &view(zoom))
                .into_iter()
                .map(|(name, label, _)| (name, label))
                .collect();
            for (name, old) in &before {
                let new = now
                    .get(name)
                    .unwrap_or_else(|| panic!("{name} disparaît à {zoom}"));
                assert_eq!(
                    (old.anchor, old.side, old.shift, old.cover),
                    (new.anchor, new.side, new.shift, new.cover)
                );
                assert!(new.lines.len() >= old.lines.len() || new.lines.len() == 1);
            }
            before = now;
        }
        let names = before.values().filter(|label| label.owner == Owner::Device);
        assert_eq!(names.count(), session.document().devices().len());
    }
}

/// D'un palier à l'autre, la ligne d'écriture d'un nom reste où elle est : l'adresse n'arrive que dans la place prévue.
/// Seul le passage du plan vu de loin aux adresses peut la déplacer. Un nom coupé en deux lignes ne l'est que de loin.
#[test]
fn un_nom_ne_bouge_qu_a_cinquante_cinq_pour_cent() {
    let mut moved = 0;
    for document in documents() {
        let title = document.title().to_owned();
        for session in [open(document.clone()), Session::new(document)] {
            let items = &session.scene().items;
            // Du point auquel il tient à sa première ligne d'écriture, en pixels.
            let lines = |zoom: f64| -> HashMap<&str, (&str, Point)> {
                let view = view(zoom);
                let line = |label: &Label| {
                    let anchor = view.to_screen(label.anchor);
                    let (_, written) = view.label(label)?.lines(label).next()?;
                    Some(Point::new(written.at.x - anchor.x, written.at.y - anchor.y))
                };
                let found = names(items, &view).into_iter();
                found
                    .filter_map(|(id, label)| Some((id, (label.lines[0].text(), line(label)?))))
                    .collect()
            };
            let mut steps: Vec<f64> = items
                .iter()
                .filter_map(|item| match &item.shape {
                    Shape::Label(label) if label.owner == Owner::Device => Some(label.from),
                    _ => None,
                })
                .collect();
            steps.sort_by(f64::total_cmp);
            steps.dedup();
            for zoom in steps {
                let (before, after) = (lines(zoom * (1.0 - 1e-9)), lines(zoom));
                for (id, (text, old)) in before {
                    let (now, new) = after[id];
                    let still = text == now && (old.x - new.x).hypot(old.y - new.y) < 0.01;
                    // De loin, un nom coupé en deux peut redevenir une ligne : c'est admis.
                    let joined = zoom < 0.55 && text != now && now.starts_with(text);
                    assert!(
                        still || joined || zoom == 0.55,
                        "{title} à {zoom} : « {text} » en {old:?} puis « {now} » en {new:?}"
                    );
                    moved += usize::from(!still && !joined);
                }
            }
        }
    }
    println!("{moved} noms bougent à 55 %");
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
    let sides: Vec<(&str, Side)> = names(&session.scene().items, &view(0.9))
        .into_iter()
        .map(|(id, label)| {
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
    for document in documents() {
        let title = document.title().to_owned();
        let session = open(document);
        let count = session.document().devices().len();
        // Les modèles sont serrés : de loin, un nom sur cinq peut y attendre ; à 85 %, plus aucun.
        let least = |zoom: f64| match count {
            _ if zoom < 0.4 => 0.0,
            13 => 100.0,
            50.. => 95.0,
            _ if zoom < 0.85 => 75.0,
            _ => 100.0,
        };
        for zoom in [0.34, 0.40, 0.55, 0.85, 1.0, 1.22] {
            let labels = names(&session.scene().items, &view(zoom));
            let has = |label: &Label, face| label.lines.iter().any(|line| line.face() == face);
            let part = |face| {
                let count = labels.iter().filter(|(_, label)| has(label, face)).count();
                count as f64 * 100.0
            };
            let names = part(Face::Strong) / count as f64;
            let addresses =
                part(Face::Mono) / addresses(session.document()).addresses.iter().flatten().count() as f64;
            println!("{title} à {zoom} : {names:.1} % des noms, {addresses:.1} % des adresses");
            assert!(least(zoom) <= names, "{title} à {zoom} : {names}");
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
        left: 24.0,
        right: 24.0,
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
                Point::new(BARS.left - 0.1, BARS.top - 0.1),
                Point::new(width - BARS.right + 0.1, height - BARS.bottom + 0.1),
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
                full || view.zoom == 2.0,
                "{} à {}",
                session.document().title(),
                view.zoom
            );
        }
    }
}

/// Les segments de la planche 1A : chaque VLAN du siège est au milieu du sien.
#[test]
fn le_siege_a_ses_vlan_ou_la_planche_les_met() {
    let session = open(samples::siege().unwrap());
    let document = session.document();
    let place = |name: &str| {
        let device = document
            .devices()
            .iter()
            .find(|device| device.name == name)
            .unwrap();
        Point::new(device.position.x, device.position.y)
    };
    let core = place("SW-Core");
    let mut found: Vec<(String, Point)> = Vec::new();
    for item in &session.scene().items {
        let Shape::Label(label) = &item.shape else {
            continue;
        };
        if label.frame.is_none() || !label.shows(1.0) {
            continue;
        }
        let link = document
            .links()
            .iter()
            .find(|link| *link.id.as_str() == *item.object)
            .unwrap();
        let name = |id| document.device(id).unwrap().name.clone();
        found.push((
            format!("{} {}", name(&link.a.device), name(&link.b.device)),
            label.anchor,
        ));
    }
    assert_eq!(found.len(), 11);
    let (mut upright, mut level) = (0, 0);
    for (ends, at) in found {
        let mut names = ends.split(' ').map(place);
        let (a, b) = (names.next().unwrap(), names.next().unwrap());
        if ends.contains("FW-") {
            // Debout sous le pare-feu, au-dessus du coude.
            let wall = if a.y < b.y { a } else { b };
            assert!(
                (at.x - wall.x).abs() < 6.0 && at.y > wall.y && at.y < core.y,
                "{ends} : {at:?}"
            );
            upright += 1;
        } else if ends.contains("SW-Core") {
            let other = if a.y > b.y { a } else { b };
            assert!(at.y > core.y && at.y < other.y, "{ends} : {at:?}");
            if (other.x - core.x).abs() > 30.0 {
                // Couché, à mi-chemin des deux.
                assert!(
                    (at.x - f64::midpoint(core.x, other.x)).abs() < 12.0,
                    "{ends} : {at:?}"
                );
                level += 1;
            }
        } else {
            // Debout au-dessus du poste ou du serveur.
            let last = if a.y > b.y { a } else { b };
            assert!((at.x - last.x).abs() < 6.0 && at.y < last.y, "{ends} : {at:?}");
            upright += 1;
        }
    }
    assert_eq!((upright, level), (8, 2));
}

/// La part des VLAN et des ports qui s'écrivent. Le reste se lit au survol.
#[test]
fn la_plupart_des_vlan_et_des_ports_s_ecrivent() {
    for document in documents() {
        let title = document.title().to_owned();
        let layout = kyf_layout::layout(&document);
        let texts = kyf_layout::cable_labels(&document, &layout);
        let vlans = texts.iter().filter(|text| text.vlan.is_some()).count();
        let ports: usize = texts.iter().map(|text| text.ports.iter().flatten().count()).sum();
        let session = open(document);
        for zoom in [0.55, 0.85, 1.0, 1.5, 2.0] {
            let labels = written(&session.scene().items, &view(zoom));
            let part = |framed: bool, all: usize| {
                let own =
                    |(_, label, _): &&Written| label.owner == Owner::Cable && label.frame.is_some() == framed;
                labels.iter().filter(own).count() as f64 * 100.0 / all.max(1) as f64
            };
            let (shown, written) = (part(true, vlans), part(false, ports));
            println!("{title} à {zoom} : {shown:.0} % de {vlans} VLAN, {written:.0} % de {ports} ports");
            assert!(
                zoom < 1.0 || vlans == 0 || shown >= 85.0,
                "{title} à {zoom} : {shown} %"
            );
            assert!(
                zoom < 1.5 || ports == 0 || written >= 60.0,
                "{title} à {zoom} : {written} %"
            );
            assert!(
                zoom >= 1.5 || written == 0.0,
                "{title} à {zoom} : des ports trop tôt"
            );
        }
    }
}

/// La part des noms et des adresses qui s'écrivent. Les faisceaux sont serrés exprès : un nom y attend.
#[test]
fn la_plupart_des_noms_et_des_adresses_s_ecrivent() {
    for document in documents() {
        let title = document.title().to_owned();
        let devices = document.devices().iter();
        let names = devices.clone().filter(|one| !one.name.trim().is_empty()).count();
        let addresses = devices
            .filter(|one| kyf_layout::device_label(&document, one).address.is_some())
            .count();
        let session = Session::new(document);
        for zoom in [0.4, 0.55, 0.6, 0.85] {
            let labels = written(&session.scene().items, &view(zoom));
            let part = |face: Face, all: usize| {
                let own = |(_, label, _): &&Written| {
                    label.owner == Owner::Device && label.lines.iter().any(|line| line.face() == face)
                };
                labels.iter().filter(own).count() as f64 * 100.0 / all.max(1) as f64
            };
            let (named, addressed) = (part(Face::Strong, names), part(Face::Mono, addresses));
            println!(
                "{title} à {zoom} : {named:.1} % de {names} noms, {addressed:.0} % de {addresses} adresses"
            );
            assert!(
                zoom < 0.55 || named >= if title == "Faisceaux" { 90.0 } else { 99.0 },
                "{title} à {zoom} : {named} % des noms"
            );
            assert!(
                zoom < 0.85 || addresses == 0 || addressed >= 98.0,
                "{title} à {zoom} : {addressed} % des adresses"
            );
        }
    }
}

#[test]
fn le_milieu_reste_a_l_ecran_meme_sans_place() {
    let mut session = open(samples::siege().unwrap());
    session.resize(470.0, 540.0);
    for (right, x) in [(0.0, 235.0), (460.0, 5.0), (472.0, 0.0), (2_000.0, 0.0)] {
        session.set_room(Insets {
            right,
            ..Insets::default()
        });
        assert!(
            (session.view().to_screen(session.center()).x - x).abs() < 1e-6,
            "{right}"
        );
    }
}
