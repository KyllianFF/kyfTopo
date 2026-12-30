//! « Petit bureau » refait de zéro : le critère 10 de « Relier », sans la souris.

use crate::{add, at, connect, done, medium, plug, rename};
use kyf_edit::{Command, History, Ids};
use kyf_model::{Document, ObjectId};

/// Le modèle de kyfRev, au commit de `testdata/temoins/SOURCE.json` : ses équipements, puis ses câbles. Ses adresses et sa zone n'y sont
/// pas : aucune commande ne les pose encore.
const WITNESS: &str = include_str!("petit-bureau.tsv");

/// Le schéma, écrit comme le témoin.
fn written(document: &Document) -> String {
    let mut text = String::new();
    for device in document.devices() {
        let place = device.position;
        text += &format!(
            "equipement\t{}\t{}\t{}\t{}\n",
            device.kind, device.name, place.x, place.y
        );
    }
    let name = |id: &ObjectId, port: Option<&ObjectId>| {
        let device = document.device(id).unwrap();
        let port = device
            .interfaces
            .iter()
            .find(|one| Some(&one.id) == port)
            .unwrap();
        format!("{}\t{}", device.name, port.name)
    };
    for link in document.links() {
        let [a, b] = [&link.a, &link.b].map(|end| name(&end.device, end.interface.as_ref()));
        let mut supports = WITNESS
            .lines()
            .filter(|line| line.starts_with("cable"))
            .filter_map(|line| line.split('\t').nth(5));
        let support = supports.find(|text| medium(text) == link.medium).unwrap();
        let speed = link
            .speed
            .map_or_else(|| "-".to_owned(), |speed| speed.mbits().to_string());
        text += &format!("cable\t{a}\t{b}\t{support}\t{speed}\n");
    }
    text
}

#[test]
fn le_petit_bureau_se_refait_s_annule_et_se_retablit() {
    let start = Document::new("Petit bureau", vec![], vec![]).unwrap();
    let mut document = start.clone();
    let mut ids = Ids::seeded(10);
    let mut history: History = History::default();
    let mut steps = 0;
    let mut run = |document: &mut Document, command: &Command| {
        let patch = kyf_edit::plan(document, command, &mut ids.clone()).unwrap().patch;
        let (next, report) = done(document, command, &mut ids);
        assert!(next.dangling().is_empty());
        assert_eq!(document.apply(&patch).unwrap(), next);
        *document = next;
        history.push(patch, Vec::new(), Vec::new());
        steps += 1;
        report
    };
    let mut given = Vec::new();
    for line in WITNESS.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        match fields[..] {
            ["equipement", kind, name, x, y] => {
                let place = at(x.parse().unwrap(), y.parse().unwrap());
                // Posé sur la grille, puis poussé jusqu'à sa place.
                let grid = |place: f64| (place / 20.0).round() * 20.0;
                let (x, y) = (grid(place.x), grid(place.y));
                let added = run(&mut document, &add(kind, x, y)).added.remove(0);
                given.push(added.name);
                if (x, y) != (place.x, place.y) {
                    let objects = vec![added.id.clone()];
                    let by = at(place.x - x, place.y - y);
                    run(&mut document, &Command::Move { objects, by });
                }
                run(&mut document, &rename(added.id.as_str(), name));
            }
            ["cable", a, port_a, b, port_b, support, _] => {
                let ends = (plug(&document, a, port_a), plug(&document, b, port_b));
                // Entre Internet et la box, « Automatique » donnerait une fibre.
                let wanted = (support == "operateur").then(|| medium(support));
                let linked = run(&mut document, &connect(ends.0, ends.1, wanted))
                    .linked
                    .unwrap();
                assert_eq!(linked.medium, medium(support));
                assert_eq!(linked.devices, [a, b]);
                assert_eq!(linked.ports, [Some(port_a.to_owned()), Some(port_b.to_owned())]);
            }
            _ => panic!("{line}"),
        }
    }
    // Un nom rendu libre ressert.
    let names = [
        "Internet 1",
        "ONT 1",
        "SW 1",
        "PC 1",
        "PC 1",
        "PC 1",
        "PC 1",
        "IMP 1",
        "AP 1",
    ];
    assert_eq!(given, names);
    assert_eq!((document.devices().len(), document.links().len()), (9, 8));
    assert_eq!(written(&document), WITNESS);

    let rebuilt = document.clone();
    for _ in 0..steps {
        document = history.undo(&document).unwrap().unwrap().document;
    }
    assert!(!history.can_undo());
    assert_eq!(document, start);
    for _ in 0..steps {
        document = history.redo(&document).unwrap().unwrap().document;
    }
    assert!(!history.can_redo());
    assert_eq!(document, rebuilt);
}
