use super::*;
use crate::tests::{Dice, any_document, device, link};
use crate::{Drawing, layout};
use kyf_model::{Device, ObjectId, Position, RelationKind, Status};
use kyf_scene::{Shape, View};
use std::time::{Duration, Instant};

fn id(text: &str) -> ObjectId {
    ObjectId::new(text)
}

/// Des relations écrites « a b sorte nom ».
fn relations(all: &[(&str, &str, RelationKind, &str)]) -> Vec<Own> {
    let all = all.iter().enumerate();
    all.map(|(rank, (a, b, kind, name))| Own {
        name: (*name).to_owned(),
        ..Own::new(id(&format!("r{rank}")), *kind, id(a), id(b))
    })
    .collect()
}

fn drawn(document: &Document) -> Drawing {
    layout(document).write(document, &Texts::of(document))
}

/// Trois équipements en ligne, le troisième loin dessous.
fn three(all: Vec<Own>) -> Document {
    let devices = vec![
        device("a", "SRV-Web", 0.0, 0.0),
        device("b", "SRV-Base", 400.0, 0.0),
        device("c", "NAS", 400.0, 400.0),
    ];
    let own = Document::new("", devices, vec![]).unwrap();
    own.with_relations(all).unwrap()
}

fn said(document: &Document) -> Vec<String> {
    let scene = drawn(document).scene;
    let word = |own: &Relation| {
        let word = own.word.as_ref().map(|word| word.lines[0].text().to_owned());
        let arrow = |is_there: bool| if is_there { "x" } else { "-" };
        let ends = own.arrows.map(arrow).concat();
        format!("{:?} {ends} {}", own.ends, word.unwrap_or_default())
    };
    scene.relations.iter().map(word).collect()
}

#[test]
fn une_deux_ou_trois_relations() {
    use RelationKind::{DataFlow, Dependency, Storage, Vpn};
    let one = three(relations(&[("a", "b", Dependency, ""), ("c", "c", Vpn, "")]));
    assert_eq!(said(&one), ["[0, 1] -x utilise"]);
    // Seul au milieu de tant de place, son mot s'écrit dès 55 %, et pas avant.
    let word = drawn(&one).scene.relations[0].word.clone().unwrap();
    assert!(!word.shows(0.54) && word.shows(0.55));
    // L'aller et le retour : deux arcs, un de chaque côté, chacun avec sa flèche.
    let two = three(relations(&[
        ("a", "b", Dependency, "SQL"),
        ("b", "a", DataFlow, ""),
    ]));
    assert_eq!(said(&two), ["[0, 1] -x SQL", "[1, 0] -x flux vers"]);
    let arcs = drawn(&two).scene.relations;
    assert!(arcs[0].bend.y < 0.0 && arcs[1].bend.y > 0.0);
    // Dans le même sens aussi.
    let same = three(relations(&[("a", "b", Dependency, ""), ("a", "b", Storage, "")]));
    let arcs = drawn(&same).scene.relations;
    assert!(arcs[0].bend.y < 0.0 && arcs[1].bend.y > 0.0);
    // Une sorte réciproque n'a pas de flèche.
    let mutual = three(relations(&[("b", "c", Vpn, "")]));
    assert_eq!(said(&mutual), ["[1, 2] -- Tunnel VPN"]);
    // Trois : un seul arc. Une flèche vers chaque équipement où l'une mène.
    let all = [
        ("a", "b", Dependency, ""),
        ("a", "b", Vpn, ""),
        ("a", "b", Storage, ""),
    ];
    assert_eq!(said(&three(relations(&all))), ["[0, 1] -x 3 relations"]);
    let back = [all[0], all[1], ("b", "a", Storage, ""), ("a", "c", Storage, "")];
    assert_eq!(
        said(&three(relations(&back))),
        ["[0, 1] xx 3 relations", "[0, 2] -x stocke ses données sur"]
    );
    let none = [all[1]; 3].map(|(a, b, kind, _)| (a, b, kind, ""));
    assert_eq!(said(&three(relations(&none))), ["[0, 1] -- 3 relations"]);
}

/// En noir et blanc, un arc ne se prend pas pour un câble : aucun support n'a ses tirets, et il n'est jamais droit.
#[test]
fn un_arc_n_a_le_trait_d_aucun_cable() {
    use kyf_model::Medium::*;
    let (full, gap) = kyf_scene::relation::DASH;
    for medium in [
        Copper,
        SingleModeFiber,
        MultiModeFiber,
        Dac,
        Aoc,
        FibreChannel,
        Radio,
        Cellular,
        Virtual,
        Wan,
        HighAvailability,
        Console,
        Usb,
        Custom,
    ] {
        let stroke = crate::medium_stroke(Some(medium));
        assert_ne!(stroke.dash, Some([full, gap, full, gap]), "{medium:?}");
        assert!(stroke.width >= kyf_scene::relation::Ink::PLAIN.line, "{medium:?}");
    }
    let document = three(relations(&[
        ("a", "b", RelationKind::Vpn, ""),
        ("b", "c", RelationKind::Dependency, ""),
        ("c", "a", RelationKind::Cluster, ""),
    ]));
    for own in &drawn(&document).scene.relations {
        let [a, b] = own.centers;
        let (x, y) = (b.x - a.x, b.y - a.y);
        let far = ((own.bend.x - a.x) * y - (own.bend.y - a.y) * x).abs() / x.hypot(y);
        assert!(far > 20.0, "{far}");
    }
}

/// Un nom trop long se coupe, son état jamais.
#[test]
fn l_etat_s_ajoute_au_mot_et_ne_se_coupe_pas() {
    for (status, wanted) in [
        (Status::Planned, ", prévu"),
        (Status::Maintenance, ", en maintenance"),
        (Status::Down, ", hors service"),
    ] {
        let mut all = relations(&[("a", "b", RelationKind::Vpn, &"Lien très long ".repeat(6))]);
        all[0].status = status;
        let [said] = &*said(&three(all.clone())) else {
            panic!()
        };
        assert!(said.ends_with(wanted) && said.contains('…'), "{said}");
        all[0].name.clear();
        assert_eq!(words::word(&all[0]), format!("Tunnel VPN{wanted}"));
    }
}

#[test]
fn un_arc_contourne_un_equipement() {
    let mut devices = three(Vec::new()).devices().to_vec();
    devices.push(device("d", "Milieu", 200.0, 0.0));
    let all = relations(&[("a", "b", RelationKind::Dependency, "")]);
    let document = Document::new("", devices, vec![]).unwrap();
    let document = document.with_relations(all).unwrap();
    let own = &drawn(&document).scene.relations[0];
    let body = crate::signed_body(&document.devices()[3]);
    assert!((0..=100).all(|share| !body.contains(own.at(f64::from(share) / 100.0))));
}

/// Plié à la main dans un autre logiciel, il passe par son point du milieu.
#[test]
fn un_arc_passe_par_son_point() {
    let mut all = relations(&[("a", "b", RelationKind::Vpn, "")]);
    all[0].waypoints = vec![Position { x: 150.0, y: 90.0 }];
    let own = &drawn(&three(all)).scene.relations[0];
    let middle = own.at(0.5);
    assert!((middle.x - 150.0).abs() < 1e-9 && (middle.y - 90.0).abs() < 1e-9);
}

/// La pointe de la flèche ne passe jamais sous le nom de son équipement : elle s'arrête avant.
#[test]
fn la_fleche_s_arrete_avant_le_nom() {
    let all = relations(&[("c", "b", RelationKind::Dependency, "")]);
    let scene = drawn(&three(all)).scene;
    let own = &scene.relations[0];
    for zoom in [0.34, 0.4, 0.55, 0.7, 1.0, 1.5, 3.0] {
        let tip = own.at(own.shown(zoom)[1]);
        for item in &scene.items {
            let zone = match &item.shape {
                Shape::Label(label) if label.shows(zoom) => label.area(zoom),
                _ => continue,
            };
            assert!(!zone.contains(tip), "{zoom} {item:?}");
        }
        for device in three(Vec::new()).devices() {
            assert!(!crate::signed_body(device).contains(tip));
        }
        assert!(own.shown(zoom)[1] > 0.55);
    }
}

/// Ce qu'un mot toucherait, à un zoom où les deux se lisent.
fn covered(document: &Document, scene: &kyf_scene::Scene, zooms: &[f64]) -> Option<String> {
    let view = |zoom| View {
        zoom,
        origin: Point::default(),
    };
    for zoom in zooms {
        let words = scene.relations.iter().filter_map(|own| own.word.as_ref());
        let words: Vec<(&Label, Rect)> = words
            .filter_map(|word| Some((word, view(*zoom).label(word)?.place)))
            .collect();
        for (rank, (word, place)) in words.iter().enumerate() {
            let what = word.lines[0].text();
            for (other, area) in words.iter().skip(rank + 1) {
                if area.intersects(place) {
                    return Some(format!("{zoom} : {what} et {}", other.lines[0].text()));
                }
            }
            for item in &scene.items {
                let area = match &item.shape {
                    Shape::Label(label) => view(*zoom).label(label).map(|own| own.place),
                    Shape::Exit(exit) => view(*zoom).exit(exit, true).frame,
                    _ => None,
                };
                if area.is_some_and(|area| area.intersects(place)) {
                    return Some(format!("{zoom} : {what} et {}", item.object));
                }
            }
            for device in document.devices() {
                let body = view(*zoom).rect_to_screen(&crate::signed_body(device));
                if body.intersects(place) {
                    return Some(format!("{zoom} : {what} sur {}", device.id));
                }
            }
        }
    }
    None
}

const ZOOMS: [f64; 12] = [0.34, 0.5, 0.55, 0.6, 0.75, 0.9, 1.0, 1.3, 1.5, 2.1, 2.9, 4.0];

/// Des équipements serrés, des câbles et des relations partout : aucun mot n'en couvre un autre, ni un nom, ni une adresse, ni une
/// étiquette, ni un dessin.
#[test]
fn un_mot_ne_couvre_jamais_un_texte_ni_un_dessin() {
    let kinds = [RelationKind::Dependency, RelationKind::Vpn, RelationKind::Storage];
    let mut written = 0;
    for seed in 1..60 {
        let mut dice = Dice(seed * 7_919);
        let count = 8 + dice.next(30);
        let devices = (0..count).map(|rank| Device {
            address: (dice.next(2) == 0).then(|| format!("10.0.{rank}.1/24")),
            ..device(
                format!("d{rank}"),
                &format!("SRV-{rank}"),
                dice.next(1_200) as f64,
                dice.next(900) as f64,
            )
        });
        let devices: Vec<Device> = devices.collect();
        let mut end = || format!("d{}", dice.next(count));
        let links = (0..count).map(|rank| link(format!("l{rank}"), &end(), &end()));
        let links = links.collect();
        let all = (0..count).map(|rank| Own {
            name: ["", "SQL", "Sauvegarde de nuit"][rank % 3].to_owned(),
            ..Own::new(id(&format!("r{rank}")), kinds[rank % 3], id(&end()), id(&end()))
        });
        let all = all.collect();
        let document = Document::new("", devices, links).unwrap();
        let document = document.with_relations(all).unwrap();
        let scene = drawn(&document).scene;
        written += scene.relations.iter().filter(|own| own.word.is_some()).count();
        assert_eq!(covered(&document, &scene, &ZOOMS), None, "{seed}");
    }
    assert!(written > 300, "{written}");
}

/// Le pire document : rien ne casse, et les câbles et les étiquettes restent les mêmes.
#[test]
fn un_document_quelconque_garde_son_dessin() {
    for seed in 0..300 {
        let bare = any_document(seed);
        let count = bare.devices().len();
        let mut dice = Dice(seed + 17);
        let mut end = || bare.devices()[dice.next(count)].id.clone();
        let all = (0..count).map(|rank| {
            Own::new(
                id(&format!("relation{rank}")),
                RelationKind::Dependency,
                end(),
                end(),
            )
        });
        let all = all.collect();
        let document = bare.clone().with_relations(all).unwrap();
        let (bare, scene) = (drawn(&bare).scene, drawn(&document).scene);
        assert_eq!(bare.items, scene.items);
        for own in &scene.relations {
            for zoom in ZOOMS {
                let view = View {
                    zoom,
                    origin: Point::default(),
                };
                if let Some(placed) = view.relation(own) {
                    assert!(placed.curve.iter().all(|at| at.x.is_finite() && at.y.is_finite()));
                }
            }
        }
    }
}

/// Le plus gros fichier permis.
#[test]
fn vingt_mille_relations_se_tracent_vite() {
    let mut dice = Dice(42);
    let devices = (0..2_000).map(|rank| {
        let (x, y) = (f64::from(rank % 50) * 180.0, f64::from(rank / 50) * 170.0);
        device(format!("d{rank}"), &format!("SRV-{rank}"), x, y)
    });
    let document = Document::new("", devices.collect(), vec![]).unwrap();
    let all = (0..20_000).map(|rank| {
        let a = dice.next(2_000);
        let b = (a + 1 + dice.next(60)) % 2_000;
        let (a, b) = (id(&format!("d{a}")), id(&format!("d{b}")));
        Own::new(id(&format!("r{rank}")), RelationKind::Dependency, a, b)
    });
    let document = document.with_relations(all.collect()).unwrap();
    let traced = layout(&document);
    let (start, texts) = (Instant::now(), Texts::of(&document));
    let scene = traced.write(&document, &texts).scene;
    let took = start.elapsed();
    println!("20 000 relations : {took:?}");
    assert!(scene.relations.len() > 15_000);
    assert!(took < Duration::from_secs(20), "{took:?}");
}

/// Une zone dessous, une note au milieu : le mot prend la couleur de la zone, et ne touche ni la note, ni le titre de la zone.
#[test]
fn un_mot_evite_les_notes_et_les_titres_des_zones() {
    use kyf_model::{Area, Extent, Note, NoteKind};
    let base = three(relations(&[("a", "b", RelationKind::Dependency, "SQL")]));
    let bare = drawn(&base).scene.relations[0].clone();
    let word = bare.word.clone().unwrap();
    assert!(word.ground.is_empty());
    let middle = word.area(1.0).center();
    let size = Extent {
        width: 900.0,
        height: 500.0,
    };
    let mut area = Area::new(id("z"), Position { x: 250.0, y: 0.0 }, size);
    area.name = "Salle".to_owned();
    for (x, is_moved) in [(middle.x, true), (middle.x - 900.0, false)] {
        let mut note = Note::new(id("n"), NoteKind::Info, "ici", Position { x, y: middle.y });
        note.size = Some(Extent {
            width: 60.0,
            height: 40.0,
        });
        let own = base.clone().with_notes(vec![note]).unwrap();
        let own = own.with_areas(vec![Area {
            position: Position { x: 250.0, y: 0.0 },
            ..area.clone()
        }]);
        let scene = drawn(&own.unwrap()).scene;
        let arc = &scene.relations[0];
        let word = arc.word.as_ref().expect("il y a de la place à côté");
        assert!(!word.ground.is_empty());
        assert_eq!(word.area(1.0).center() != middle, is_moved);
        for item in &scene.items {
            let taken = match &item.shape {
                Shape::Title(title) => title.reach(),
                Shape::Note(note) => note.rect,
                _ => continue,
            };
            for zoom in [0.55, 1.0, 2.0] {
                assert!(!word.shows(zoom) || !word.area(zoom).intersects(&taken), "{zoom}");
            }
        }
    }
    // Le titre d'une zone juste là où le mot irait.
    area.position = Position {
        x: middle.x + 420.0,
        y: middle.y + 258.0,
    };
    let scene = drawn(&base.with_areas(vec![area]).unwrap()).scene;
    let title = scene.items.iter().find_map(|item| match &item.shape {
        Shape::Title(title) => Some(title.reach()),
        _ => None,
    });
    let title = title.unwrap();
    assert!(title.contains(middle), "{title:?} {middle:?}");
    if let Some(word) = &scene.relations[0].word {
        assert!(!word.area(1.0).intersects(&title));
    }
}
