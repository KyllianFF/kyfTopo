//! Les relations dans un dessin : sous les câbles, à leur place, et jamais prises pour l'un d'eux.

use super::*;
use crate::drawio::Reason;
use kyf_model::{Relation, RelationKind, Status};

/// Quatre équipements, un câble, et de quoi faire un arc seul, un aller et retour, et un arc pour trois.
pub(crate) fn related() -> Document {
    let place = |x: f64, y: f64| Position { x, y };
    let devices = [
        ("a", "SRV-Web", place(0.0, 0.0)),
        ("b", "SRV-Base", place(420.0, 0.0)),
        ("c", "NAS-Nord", place(0.0, 360.0)),
        ("d", "FW-Lyrane", place(420.0, 360.0)),
    ];
    let devices = devices.map(|(own, name, at)| Device::new(id(own), "serveur", name, at));
    let relation = |own: &str, kind, a: &str, b: &str, name: &str| Relation {
        name: name.to_owned(),
        ..Relation::new(id(own), kind, id(a), id(b))
    };
    let mut flow = relation("r1", RelationKind::DataFlow, "a", "c", "SQL <1433>");
    flow.status = Status::Planned;
    let all = vec![
        flow,
        relation("r2", RelationKind::HighAvailability, "b", "d", ""),
        relation("r3", RelationKind::Dependency, "a", "b", "Aller"),
        relation("r4", RelationKind::Dependency, "b", "a", "Retour"),
        relation("r5", RelationKind::Management, "a", "d", "Un"),
        relation("r6", RelationKind::Management, "d", "a", "Deux"),
        relation("r7", RelationKind::Vpn, "a", "d", "Trois"),
        relation("r8", RelationKind::Vpn, "c", "c", "Boucle"),
    ];
    let link = Link::new(id("l"), id("a"), id("b"), Medium::Copper);
    Document::new("Plan", devices.to_vec(), vec![link])
        .and_then(|document| document.with_relations(all))
        .unwrap()
}

/// Les textes libres que le fichier montre : pas ceux d'un arc qui en réunit trois, ni celui d'une relation qui ne se dessine pas.
pub(crate) const WRITTEN: [&str; 3] = ["SQL <1433>", "Aller", "Retour"];

#[test]
fn les_relations_se_dessinent_sous_les_cables() {
    let document = related();
    let export = check("relations", &document, &Options::default());
    let xml = roxmltree::Document::parse(&export.text).unwrap();
    let cells: Vec<_> = xml
        .descendants()
        .filter(|node| node.has_tag_name("mxCell"))
        .collect();
    let arcs: Vec<_> = cells
        .iter()
        .filter(|cell| cell.attribute("parent") == Some("relations"))
        .collect();
    assert_eq!(arcs.len(), 5);
    let own = |cell: &&roxmltree::Node, name: &str| cell.parent().unwrap().attribute(name).map(str::to_owned);
    let said: Vec<_> = arcs
        .iter()
        .map(|arc| (own(arc, "genre").unwrap(), own(arc, "nom"), own(arc, "statut")))
        .collect();
    let text = |text: &str| Some(text.to_owned());
    assert_eq!(
        said[0],
        ("flux vers".to_owned(), text("SQL <1433>"), text("prévu"))
    );
    assert_eq!(said[1], ("Haute disponibilité".to_owned(), None, None));
    assert_eq!(said[4], ("3 relations".to_owned(), None, None));
    // Leur calque vient avant celui des câbles.
    let at = |name: &str| {
        cells
            .iter()
            .position(|cell| cell.attribute("id") == Some(name))
            .unwrap()
    };
    assert!(at("relations") < at("1"));
    let layout = kyf_layout::layout(&document);
    let drawing = layout.write(&document, &kyf_layout::Texts::of(&document));
    let view = kyf_scene::View {
        zoom: 1.5,
        origin: Point::default(),
    };
    for (arc, own) in arcs.iter().zip(&drawing.scene.relations) {
        let style: HashMap<&str, &str> = arc
            .attribute("style")
            .unwrap()
            .split(';')
            .filter_map(|one| one.split_once('='))
            .collect();
        assert_eq!((style["dashed"], style["curved"]), ("1", "1"));
        assert!(!style.contains_key("edgeStyle"));
        assert_eq!(
            [style["startArrow"], style["endArrow"]],
            own.arrows.map(|has| if has { "open" } else { "none" })
        );
        // Ses bouts et sa courbe, comme à l'écran : draw.io part du coin de la forme, puis ajoute l'écart.
        let placed = view.relation(own).unwrap().curve.map(|point| view.to_plan(point));
        for (side, rank, point) in [("exit", 0, placed[0]), ("entry", 1, placed[2])] {
            let device = &document.devices()[own.ends[rank]];
            assert_eq!(
                arc.attribute(["source", "target"][rank]),
                Some(&*format!("d{}", own.ends[rank] + 1))
            );
            let half = kyf_layout::side(device.size) / 2.0;
            let part = |axis: &str, shift: &str, center: f64| {
                let share: f64 = style[&*format!("{side}{axis}")].parse().unwrap();
                assert!((0.0..=1.0).contains(&share), "{share}");
                center - half + share * 2.0 * half + style[&*format!("{side}{shift}")].parse::<f64>().unwrap()
            };
            let found = Point::new(
                part("X", "Dx", device.position.x),
                part("Y", "Dy", device.position.y),
            );
            assert!(
                (found.x - point.x).hypot(found.y - point.y) < 0.01,
                "{found:?} {point:?}"
            );
        }
        let bend = arc
            .descendants()
            .find(|node| node.has_tag_name("mxPoint"))
            .unwrap();
        let bend = ["x", "y"].map(|axis| bend.attribute(axis).unwrap().parse::<f64>().unwrap());
        assert!((bend[0] - placed[1].x).hypot(bend[1] - placed[1].y) < 0.01);
    }
}

/// Relu, le dessin n'a qu'un câble : chaque arc se compte comme une relation.
#[test]
fn une_relation_relue_n_est_jamais_un_cable() {
    let export = export(&related(), &Options::default());
    let page = read_back(&export.text);
    assert_eq!(page.document.links().len(), 1);
    assert_eq!(page.report.count(Reason::Relation), 5);
}

/// Chaque mot est à sa place du plan, ou compté.
#[test]
fn le_mot_d_une_relation_tient_a_son_arc() {
    let document = related();
    let text = export(&document, &Options::default()).text;
    for word in [
        "SQL &amp;lt;1433&amp;gt;",
        "prévu",
        "Haute disponibilité",
        "3 relations",
    ] {
        assert!(text.contains(word), "{word} : {text}");
    }
    for word in ["Boucle", "Trois"] {
        assert!(!text.contains(word), "{word}");
    }
    let layout = kyf_layout::layout(&document);
    let said = texts(&document, &layout, &Options::default());
    let named: Vec<&str> = said
        .iter()
        .filter(|(place, _)| *place == Place::RelationName)
        .map(|(_, text)| *text)
        .collect();
    assert_eq!(named, WRITTEN);
}

/// Masquer garde les relations, et dit un nom resté dans le leur.
#[test]
fn un_nom_masque_repete_par_une_relation_se_dit() {
    let document = related();
    let mut all = document.relations().to_vec();
    all[0].name = "vers NAS-Nord, 10.0.0.9".to_owned();
    let document = document.with_relations(all).unwrap();
    for options in [
        Options {
            hide_names: true,
            ..Options::default()
        },
        Options {
            hide_addresses: true,
            ..Options::default()
        },
    ] {
        let export = export(&document, &options);
        assert!(export.text.contains("genre=\"flux vers\""));
        assert_eq!(export.report.leaks.count(Place::RelationName), 1, "{options:?}");
    }
}

/// Une page sans relation s'écrit comme avant : pas de calque vide.
#[test]
fn sans_relation_il_n_y_a_pas_de_calque() {
    let document = related().with_relations(Vec::new()).unwrap();
    assert!(!export(&document, &Options::default()).text.contains("elations"));
}

/// Un fichier que notre lecture refuserait ne s'écrit pas ; en deçà, tout s'écrit en un temps borné. Visio demande plus d'éléments par arc.
#[test]
fn des_milliers_de_relations_s_ecrivent_vite() {
    let of = |count: usize| {
        let devices = (0..2_000_u32).map(|rank| {
            let place = Position {
                x: f64::from(rank % 50) * 180.0,
                y: f64::from(rank / 50) * 170.0,
            };
            Device::new(id(&format!("d{rank}")), "serveur", format!("SRV-{rank}"), place)
        });
        let all = (0..count).map(|rank| {
            let (a, b) = (rank * 7 % 2_000, (rank * 7 + 1 + rank % 53) % 2_000);
            let (a, b) = (id(&format!("d{a}")), id(&format!("d{b}")));
            Relation::new(id(&format!("r{rank}")), RelationKind::Dependency, a, b)
        });
        Document::new("Plan", devices.collect(), Vec::new())
            .and_then(|document| document.with_relations(all.collect()))
            .unwrap()
    };
    let (large, medium) = (of(20_000), of(2_000));
    let layouts = [&large, &medium].map(kyf_layout::layout);
    let start = std::time::Instant::now();
    let drawing = write(&large, &layouts[0], &Options::default()).unwrap();
    let visio = crate::to_visio::write(&medium, &layouts[1], &Options::default()).unwrap();
    let took = start.elapsed();
    println!(
        "draw.io et Visio : {took:?}, {} et {} octets",
        drawing.text.len(),
        visio.bytes.len()
    );
    assert!(drawing.text.matches("genre=").count() > 15_000);
    assert!(took < std::time::Duration::from_secs(60), "{took:?}");
}

/// Chaque sorte s'y écrit avec son mot, nommée ou non.
#[test]
fn chaque_sorte_a_son_mot() {
    use RelationKind::{Backup, Management, Monitoring};
    for (kind, word) in [
        (Backup, "se sauvegarde vers"),
        (Monitoring, "surveille"),
        (Management, "administre"),
    ] {
        for name in ["", "ICMP"] {
            let own = Relation {
                name: name.to_owned(),
                ..Relation::new(id("r"), kind, id("a"), id("b"))
            };
            let document = related().with_relations(vec![own]).unwrap();
            let drawn = check("une sorte", &document, &Options::default()).text;
            assert!(drawn.contains(&format!("genre=\"{word}\"")), "{drawn}");
            assert_eq!(drawn.contains("nom=\"ICMP\""), !name.is_empty());
        }
    }
}
