//! Les relations dans un dessin Visio.

use super::*;
use crate::to_drawio::tests::relations::related;

/// Un trait fin et courbe, sous les câbles, collé à ses deux équipements : la donnée « Relation » dit ce qu'il est.
#[test]
fn les_relations_se_dessinent_sous_les_cables() {
    let document = related();
    let options = Options::default();
    let export = export(&document, &options);
    check_syntax("relations", &export.bytes);
    check_read(
        "relations",
        &document,
        &options,
        &export.report,
        &read_back(&export.bytes),
        true,
    );
    let files = files(&export.bytes);
    let page = &files["visio/pages/page1.xml"];
    let xml = roxmltree::Document::parse(page).unwrap();
    let shapes: Vec<Xml> = xml
        .descendants()
        .filter(|node| node.has_tag_name("Shape"))
        .collect();
    let row = |shape: &Xml, name: &str| {
        let mut rows = shape.descendants().filter(|node| node.has_tag_name("Row"));
        let row = rows.find(|row| row.attribute("N") == Some(name))?;
        let value = row.children().find(|cell| cell.attribute("N") == Some("Value"))?;
        value.attribute("V").map(str::to_owned)
    };
    let (mut arcs, mut cable) = (Vec::new(), None);
    for (rank, shape) in shapes.iter().enumerate() {
        if row(shape, "genre").is_some() {
            arcs.push((rank, *shape));
        } else if row(shape, "support").is_some() {
            cable = Some(rank);
        }
    }
    assert_eq!(arcs.len(), 5);
    assert!(
        arcs.iter().all(|(rank, _)| *rank < cable.unwrap()),
        "sous les câbles"
    );
    assert_eq!(row(&arcs[0].1, "nom").as_deref(), Some("SQL <1433>"));
    assert_eq!(row(&arcs[0].1, "statut").as_deref(), Some("prévu"));
    assert_eq!(row(&arcs[4].1, "genre").as_deref(), Some("3 relations"));
    let layout = kyf_layout::layout(&document);
    let drawing = layout.write(&document, &kyf_layout::Texts::of(&document));
    for ((_, shape), own) in arcs.iter().zip(&drawing.scene.relations) {
        let arrows = ["BeginArrow", "EndArrow"].map(|name| value(*shape, name).is_some_and(|own| own > 0.0));
        assert_eq!(arrows, own.arrows);
        let number = shape.attribute("ID").unwrap();
        let glued = page.matches(&format!("FromSheet=\"{number}\"")).count();
        assert_eq!(glued, 2);
        assert!(
            value(*shape, "LineWeight").unwrap()
                < value(shapes[cable.unwrap()], "LineWeight").unwrap() + 1e-9
        );
    }
    let page = read_back(&export.bytes);
    assert_eq!(page.document.links().len(), 1);
    assert_eq!(page.report.count(Reason::Relation), 5);
}

/// Deux équipements à la même hauteur : la forme n'a pas de hauteur, et l'arc reste courbe.
#[test]
fn un_arc_plat_reste_courbe() {
    let own = related();
    let devices = own.devices()[..2].iter().cloned().map(|device| Device {
        name: "SRV".to_owned(),
        ..device
    });
    let all = own.relations()[2..3].to_vec();
    let document = Document::new("Plan", devices.collect(), Vec::new())
        .and_then(|document| document.with_relations(all))
        .unwrap();
    let files = files(&export(&document, &Options::default()).bytes);
    let xml = roxmltree::Document::parse(&files["visio/pages/page1.xml"]).unwrap();
    let genre = |node: &Xml| node.attribute("N") == Some("genre");
    let arc = xml
        .descendants()
        .find(genre)
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let section = arc
        .children()
        .find(|node| node.attribute("N") == Some("Geometry"))
        .unwrap();
    let rows = section.children().filter(|node| node.has_tag_name("Row"));
    let heights = rows.flat_map(|row| {
        // Une courbe se mesure en parts de sa hauteur, une ligne brisée en pouces.
        let unit = if row.attribute("T").unwrap().starts_with("Rel") {
            value(arc, "Height").unwrap()
        } else {
            1.0
        };
        ["Y", "B", "D"]
            .into_iter()
            .filter_map(move |name| Some(value(row, name)? * unit))
    });
    let heights: Vec<f64> = heights.collect();
    let most = heights.iter().fold(0.0_f64, |most, own| most.max(own.abs()));
    assert!(most * 96.0 > 5.0, "{heights:?}");
}

/// Une sauvegarde et une surveillance s'y écrivent avec leur mot, pas celui d'un flux.
#[test]
fn une_sauvegarde_et_une_surveillance_ont_leur_mot() {
    use kyf_model::{Relation, RelationKind};
    for (kind, word) in [
        (RelationKind::Backup, "se sauvegarde vers"),
        (RelationKind::Monitoring, "surveille"),
    ] {
        let own = Relation {
            name: "ICMP".to_owned(),
            ..Relation::new(id("r"), kind, id("a"), id("b"))
        };
        let document = related().with_relations(vec![own]).unwrap();
        let export = export(&document, &Options::default());
        let page = &files(&export.bytes)["visio/pages/page1.xml"];
        assert!(page.contains(word) && page.contains("ICMP"), "{word}");
    }
}
