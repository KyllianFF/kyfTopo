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
        ..Texts::default()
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

/// Un nom long d'après le nom et le rang de l'équipement.
type Naming = fn(&str, usize) -> String;

/// Trois façons d'avoir des noms longs. Les deuxièmes ne diffèrent que par leur fin ; les troisièmes dépassent toute largeur.
const NAMINGS: [Naming; 3] = [
    |name, _| format!("{name} du bâtiment des archives, au fond"),
    |_, rank| format!("Commutateur du bâtiment A, étage {rank}"),
    |name, rank| format!("{name} {} n° {rank}", "de la salle des machines ".repeat(3)),
];

/// Le même schéma, avec ces noms.
fn renamed(document: &Document, naming: Naming) -> Option<Document> {
    let devices = document.devices().iter().cloned().enumerate();
    let devices = devices.map(|(rank, mut device)| {
        device.name = naming(&device.name, rank);
        device
    });
    let made = Document::new(document.title(), devices.collect(), document.links().to_vec()).ok()?;
    let made = made.with_aggregates(document.aggregates().to_vec()).ok()?;
    let made = made.with_vlans(document.vlans().to_vec()).ok()?;
    Some(
        made.with_cabling(document.cabling())
            .with_labels(document.labels()),
    )
}

/// Les mêmes schémas, sauf le plus grand, avec des noms longs.
fn long_documents() -> Vec<Document> {
    let documents = documents();
    let small = documents.iter().filter(|one| one.devices().len() < 2_000);
    let all: Vec<Document> = small
        .flat_map(|one| NAMINGS.map(|naming| renamed(one, naming)))
        .flatten()
        .collect();
    assert_eq!(all.len(), 27);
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
    check_free(
        documents(),
        |count| if count > 13 { 4.max(count / 25) } else { 0 },
    );
}

/// Un nom long ne touche rien, lui non plus. S'il cache un câble, faute d'une place libre à 85 %, il le cache aussi de loin,
/// mais aucun autre ne s'y ajoute.
#[test]
fn les_noms_longs_ne_touchent_rien_non_plus() {
    // Les faisceaux aux noms longs ont déjà un port sur un câble à 240 %, que les noms soient coupés ou non.
    let mut documents = long_documents();
    documents.retain(|one| one.title() != "Faisceaux");
    for hiding in check_free(documents, |count| count * 2 / 5) {
        let near = hiding[ZOOMS.iter().position(|zoom| *zoom == 0.85).unwrap()];
        assert!(hiding.iter().all(|names| *names <= near), "{hiding:?}");
    }
}

/// `hides` : combien de noms peuvent cacher un câble, pour tant d'équipements. Rend combien le font, à chaque zoom.
fn check_free(documents: Vec<Document>, hides: impl Fn(usize) -> usize) -> Vec<Vec<usize>> {
    let mut all = Vec::new();
    for document in documents {
        let mut hiding = Vec::new();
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
            assert!(names <= hides(count), "{title} à {zoom} : {names}");
            hiding.push(names);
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
        all.push(hiding);
    }
    all
}

/// Ce que dit une étiquette : le nom est-il entier, combien de lettres il a, et l'adresse est-elle là.
fn said(label: &Label) -> (bool, usize, bool) {
    let name = label.lines.iter().filter(|line| line.face() == Face::Strong);
    let letters = name
        .flat_map(|line| line.text().chars())
        .filter(|one| *one != ' ');
    let has_address = label.lines.iter().any(|line| line.face() == Face::Mono);
    (label.full.is_none(), letters.count(), has_address)
}

#[test]
fn de_plus_pres_aucun_texte_ne_disparait_ni_ne_change_de_cote() {
    for document in documents().into_iter().chain(long_documents()) {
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
                if new.owner == Owner::Device {
                    // Un nom coupé se complète, et une adresse écrite reste.
                    let ((whole, letters, address), after) = (said(old), said(new));
                    assert!(
                        after.0 >= whole && after.1 >= letters && after.2 >= address,
                        "{name} à {zoom} : {old:?} puis {new:?}"
                    );
                } else {
                    assert!(new.lines.len() >= old.lines.len() || new.lines.len() == 1);
                }
            }
            before = now;
        }
        let names = before.values().filter(|label| label.owner == Owner::Device);
        assert_eq!(names.count(), session.document().devices().len());
    }
}

/// D'un palier à l'autre, la ligne d'écriture d'un nom reste où elle est : l'adresse n'arrive que dans la place prévue.
/// Seul le passage du plan vu de loin aux adresses peut la déplacer. Un nom coupé se complète sur place.
#[test]
fn un_nom_ne_bouge_qu_a_cinquante_cinq_pour_cent() {
    let (mut moved, mut completed) = (0, 0);
    for document in documents().into_iter().chain(long_documents()) {
        let title = document.title().to_owned();
        for session in [open(document.clone()), Session::new(document)] {
            let items = &session.scene().items;
            // Du point auquel il tient à sa première ligne d'écriture, en pixels.
            // Avec le nombre de lignes du nom.
            let lines = |zoom: f64| -> HashMap<&str, (&Label, Point, usize)> {
                let view = view(zoom);
                let line = |label: &Label| {
                    let anchor = view.to_screen(label.anchor);
                    let (_, written) = view.label(label)?.lines(label).next()?;
                    Some(Point::new(written.at.x - anchor.x, written.at.y - anchor.y))
                };
                let found = names(items, &view).into_iter();
                found
                    .filter_map(|(id, label)| {
                        let name = label.lines.iter().filter(|line| line.face() == Face::Strong);
                        Some((id, (label, line(label)?, name.count())))
                    })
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
                for (id, (label, old, was)) in before {
                    let (next, new, count) = after[id];
                    let [text, now] = [label, next].map(|label| label.lines[0].text());
                    let is_there = (old.x - new.x).hypot(old.y - new.y) < 0.01;
                    let still = is_there && (text == now || label.full.is_some());
                    completed += usize::from(still && text != now);
                    // Un nom sur deux lignes peut redevenir une ligne, et un nom coupé passer sur deux : c'est admis.
                    let joined = was != count;
                    assert!(
                        still || joined || zoom == 0.55,
                        "{title} à {zoom} : « {text} » en {old:?} puis « {now} » en {new:?}"
                    );
                    moved += usize::from(!still && !joined);
                }
            }
        }
    }
    println!("{moved} noms bougent à 55 %, {completed} se complètent sur place");
    assert!(completed > 20, "{completed}");
}

/// L'image qui a montré le défaut : le siège aux noms longs, dans une petite fenêtre. Chacun a son nom, et aucun n'en sort.
#[test]
fn tout_voir_montre_le_nom_long_de_chaque_equipement() {
    // Les derniers noms dépassent toute largeur : « Tout voir » recule alors jusqu'à ne plus en écrire aucun.
    for naming in &NAMINGS[..2] {
        for (width, height) in [(900.0, 700.0), (1_280.0, 800.0), (3_440.0, 1_440.0)] {
            let mut session = Session::new(renamed(&samples::siege().unwrap(), *naming).unwrap());
            session.resize(width, height);
            session.fit(Insets {
                left: 24.0,
                right: 24.0,
                top: 64.0,
                bottom: 64.0,
            });
            let view = session.view();
            let labels = names(&session.scene().items, &view);
            let texts: Vec<&str> = labels.iter().map(|(_, label)| label.lines[0].text()).collect();
            assert_eq!(labels.len(), 13, "{width} à {} : {texts:?}", view.zoom);
            for (id, label) in labels {
                let place = view.label(label).unwrap().place;
                let is_in =
                    place.min.x >= 0.0 && place.max.x <= width && place.min.y >= 0.0 && place.max.y <= height;
                assert!(is_in, "{id} à {} : {place:?}", view.zoom);
            }
        }
    }
}

/// Des noms qui ne diffèrent que par leur fin restent distincts, de loin comme de près.
#[test]
fn deux_noms_coupes_restent_distincts() {
    let mut cuts = 0;
    for document in documents().iter().filter(|one| one.devices().len() <= 50) {
        let session = open(renamed(document, NAMINGS[1]).unwrap());
        for zoom in ZOOMS {
            let mut seen = HashSet::new();
            for (id, label) in names(&session.scene().items, &view(zoom)) {
                let name = label.lines.iter().filter(|line| line.face() == Face::Strong);
                let text: String = name.map(|line| line.text()).collect();
                cuts += usize::from(text.contains('…'));
                assert!(seen.insert(text.clone()), "{id} à {zoom} : deux fois « {text} »");
            }
        }
    }
    assert!(cuts > 50, "{cuts}");
}

/// Déplacer un équipement pas à pas ne change pas les noms qui en sont loin.
#[test]
fn deplacer_un_equipement_laisse_les_noms_lointains() {
    let document = renamed(&samples::generated(50).unwrap(), NAMINGS[0]).unwrap();
    let read = |document: Document| -> HashMap<String, (Side, f64, String)> {
        let session = Session::new(document);
        let items = &session.scene().items;
        let label = |label: &Label| {
            let lines: Vec<&str> = label.lines.iter().map(|line| line.text()).collect();
            (label.side, label.shift, lines.join(" / "))
        };
        [0.4, 0.6, 0.85, 1.5]
            .into_iter()
            .flat_map(|zoom| {
                names(items, &view(zoom))
                    .into_iter()
                    .map(move |(id, one)| (format!("{id} {zoom}"), label(one)))
            })
            .collect()
    };
    let (mut far, mut count) = (0, 0);
    for rank in [3, 20, 45] {
        let start = document.devices()[rank].position;
        let mut before = read(document.clone());
        for step in 1..=10 {
            let mut devices = document.devices().to_vec();
            devices[rank].position.x = start.x + 10.0 * f64::from(step);
            let moved = Document::new("Essai", devices, document.links().to_vec()).unwrap();
            let moved = moved
                .with_cabling(document.cabling())
                .with_labels(document.labels());
            let now = read(moved);
            for device in document.devices() {
                let away = (device.position.x - start.x).hypot(device.position.y - start.y);
                if away < 900.0 {
                    continue;
                }
                for zoom in [0.4, 0.6, 0.85, 1.5] {
                    let key = format!("{} {zoom}", device.id.as_str());
                    far += usize::from(before.get(&key) != now.get(&key));
                    count += 1;
                }
            }
            before = now;
        }
    }
    println!("{far} textes lointains changés sur {count}");
    assert!(count > 1_000 && far == 0, "{far} sur {count}");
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
