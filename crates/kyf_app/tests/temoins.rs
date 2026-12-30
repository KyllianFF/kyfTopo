//! Les tracés et les textes de kyfTopo sont ceux de kyfRev : chaque témoin est refait, et comparé.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "un fichier d'essai : ses fonctions d'aide aussi"
)]

use kyf_layout::{Cable, CableLabels, RouteShape, cable_labels, device_label, layout, tint};
use kyf_model::{CableShape, Color, Document};
use kyf_scene::path::{Leg, Path};
use kyf_scene::{Dash, Point};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::PathBuf;

/// Écart permis, dans l'unité du plan.
const TOLERANCE: f64 = 0.01;
/// Les chemins de kyfRev sont écrits au dixième.
const TENTH: f64 = 0.05 + TOLERANCE;

/// Une différence : le cas, le câble ou l'équipement, le champ, et ce qui ne va pas.
struct Gap {
    case: String,
    cable: String,
    field: &'static str,
    detail: String,
}

/// Un écart voulu, lu dans `ecarts.toml`. Sans câble, il vaut pour tout le cas.
#[derive(Default)]
struct Wanted {
    case: String,
    cable: Option<String>,
    field: String,
    reason: String,
}

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testdata/temoins")
}

/// Lit `ecarts.toml` : des tables `[[ecart]]` de textes simples, et rien d'autre.
fn wanted() -> Vec<Wanted> {
    let text = std::fs::read_to_string(folder().join("ecarts.toml")).unwrap();
    let mut all: Vec<Wanted> = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "[[ecart]]" {
            all.push(Wanted::default());
            continue;
        }
        let (key, value) = line.split_once('=').unwrap();
        let value = value.trim().strip_prefix('"').unwrap();
        let value = value[..value.find('"').unwrap()].to_owned();
        let last = all.last_mut().unwrap();
        match key.trim() {
            "cas" => last.case = value,
            "cable" => last.cable = Some(value),
            "champ" => last.field = value,
            "raison" => last.reason = value,
            key => panic!("clé inconnue : {key}"),
        }
    }
    all
}

fn number(value: &Value) -> f64 {
    value.as_f64().unwrap()
}

fn points(value: &Value) -> Vec<Point> {
    let point = |pair: &Value| Point::new(number(&pair[0]), number(&pair[1]));
    value.as_array().unwrap().iter().map(point).collect()
}

/// Ce qui sépare deux suites de points ; rien si elles sont les mêmes.
fn compare(name: &str, expected: &[Point], found: &[Point], tolerance: f64) -> Option<String> {
    if expected.len() != found.len() {
        return Some(format!(
            "{name} : {} points au lieu de {}\n    kyfRev  {expected:?}\n    kyfTopo {found:?}",
            found.len(),
            expected.len()
        ));
    }
    let far = |(a, b): &(&Point, &Point)| (a.x - b.x).abs() > tolerance || (a.y - b.y).abs() > tolerance;
    let rank = expected.iter().zip(found).position(|pair| far(&pair))?;
    Some(format!(
        "{name}, point {rank} : {:?} au lieu de {:?}",
        found[rank], expected[rank]
    ))
}

/// Les points d'un chemin SVG de kyfRev, un pont marqué par son sommet.
fn svg_points(path: &str) -> Vec<Point> {
    let mut points: Vec<Point> = Vec::new();
    let spaced: String = path
        .chars()
        .flat_map(|c| {
            if c.is_ascii_alphabetic() {
                [' ', c, ' ']
            } else {
                [c, '\0', '\0']
            }
        })
        .filter(|c| *c != '\0')
        .collect();
    let mut words = spaced.split_whitespace();
    while let Some(command) = words.next() {
        let mut next = || words.next().unwrap().parse::<f64>().unwrap();
        match command {
            "M" | "L" => points.push(Point::new(next(), next())),
            "Q" => points.extend([Point::new(next(), next()), Point::new(next(), next())]),
            "A" => {
                let (radius, _, _, _, sweep) = (next(), next(), next(), next(), next());
                let end = Point::new(next(), next());
                let start = *points.last().unwrap();
                // Le demi-cercle passe toujours par le haut.
                assert_eq!(sweep > 0.0, end.x > start.x);
                points.extend([Point::new((start.x + end.x) / 2.0, end.y - radius), end]);
            }
            command => panic!("commande inconnue : {command}"),
        }
    }
    points
}

/// Les mêmes points, lus dans notre chemin.
fn path_points(path: &Path) -> Vec<Point> {
    let mut points = vec![path.start()];
    for (rank, leg) in path.legs().iter().enumerate() {
        match *leg {
            Leg::Line(end) => points.push(end),
            Leg::Corner { start, corner, end } => points.extend([start, corner, end]),
            Leg::Bridge { center, radius } => {
                let ahead = path.legs()[rank..].iter().find_map(|leg| match leg {
                    Leg::Line(end) => Some(*end),
                    Leg::Corner { corner, .. } => Some(*corner),
                    _ => None,
                });
                let side = radius.copysign(ahead.unwrap().x - center.x);
                points.extend([
                    Point::new(center.x - side, center.y),
                    Point::new(center.x, center.y - radius),
                    Point::new(center.x + side, center.y),
                ]);
            }
            Leg::Curve { .. } => panic!("un câble à angle n'a pas de courbe"),
        }
    }
    points
}

fn dash(value: &Value) -> Option<Dash> {
    let lengths: Vec<f64> = value
        .as_str()?
        .split(' ')
        .map(|one| one.parse().unwrap())
        .collect();
    Some(match lengths[..] {
        [full, gap] => [full, gap, full, gap],
        [a, b, c, d] => [a, b, c, d],
        _ => panic!("tirets inconnus : {value}"),
    })
}

/// Compare un câble à son témoin. `report` reçoit le champ et la différence.
fn check(expected: &Value, found: &Cable, mut report: impl FnMut(&'static str, String)) {
    let mut same = |field: &'static str, same: bool, detail: String| {
        if !same {
            report(field, detail);
        }
    };
    let near = |a: f64, b: f64| (a - b).abs() <= TOLERANCE;

    let angled = found.shape == CableShape::Angled;
    same("coude", expected["coude"] == angled, format!("{angled}"));
    let curved = found.shape == CableShape::Curved;
    same("courbe", expected["courbe"] == curved, format!("{curved}"));

    let route = &expected["route"];
    let agrees = found.route.as_ref().map_or(route.is_null(), |own| {
        let shape = match own.shape {
            RouteShape::VerticalZ => "z-vertical",
            RouteShape::HorizontalZ => "z-horizontal",
            RouteShape::VerticalL => "l-vertical",
            RouteShape::HorizontalL => "l-horizontal",
        };
        !route.is_null()
            && route["forme"] == shape
            && near(number(&route["depart"]), own.start)
            && near(number(&route["arrivee"]), own.end)
            && near(number(&route["milieu"]), own.middle)
            && match (route.get("palier"), own.landing) {
                (Some(expected), Some(found)) => near(number(expected), found),
                (expected, found) => expected.is_none() && found.is_none(),
            }
    });
    same("route", agrees, format!("{:?} au lieu de {route}", found.route));

    let spread = number(&expected["ecart"]);
    same(
        "ecart",
        near(spread, found.spread),
        format!("{} au lieu de {spread}", found.spread),
    );
    let trace = compare("axe", &points(&expected["trace"]), &found.trace, TOLERANCE);
    same("trace", trace.is_none(), trace.unwrap_or_default());

    let strands: Vec<Vec<Point>> = expected["brins"]
        .as_array()
        .into_iter()
        .flatten()
        .map(points)
        .collect();
    let count = (strands.len(), found.strands.len());
    same(
        "brins",
        count.0 == count.1,
        format!("{} traits au lieu de {}", count.1, count.0),
    );
    for (rank, (expected, found)) in strands.iter().zip(&found.strands).enumerate() {
        let gap = compare(&format!("trait {rank}"), expected, found, TOLERANCE);
        same("brins", gap.is_none(), gap.unwrap_or_default());
    }

    if let Some(paths) = expected["chemins"].as_array() {
        let count = (paths.len(), found.paths.len());
        same(
            "chemins",
            count.0 == count.1,
            format!("{} chemins au lieu de {}", count.1, count.0),
        );
        for (rank, (expected, found)) in paths.iter().zip(&found.paths).enumerate() {
            let expected = svg_points(expected.as_str().unwrap());
            let gap = compare(&format!("chemin {rank}"), &expected, &path_points(found), TENTH);
            same("chemins", gap.is_none(), gap.unwrap_or_default());
        }
    }

    let circle = &expected["cercle"];
    let agrees = found.ring.as_ref().map_or(circle.is_null(), |ring| {
        !circle.is_null()
            && near(number(&circle["x"]), ring.center.x)
            && near(number(&circle["y"]), ring.center.y)
            && near(number(&circle["rx"]), ring.radii.0)
            && near(number(&circle["ry"]), ring.radii.1)
            // Un demi-tour rend la même ellipse.
            && near((number(&circle["angle"]) - ring.angle + 90.0).rem_euclid(180.0), 90.0)
    });
    same("cercle", agrees, format!("{:?} au lieu de {circle}", found.ring));

    let width = number(&expected["epaisseur"]);
    same(
        "epaisseur",
        width == found.stroke.width,
        format!("{} au lieu de {width}", found.stroke.width),
    );
    let lengths = dash(&expected["tirets"]);
    same(
        "tirets",
        lengths == found.stroke.dash,
        format!("{:?} au lieu de {lengths:?}", found.stroke.dash),
    );
}

/// Les témoins d'un dossier, dans l'ordre des noms.
fn witnesses(kind: &str) -> Vec<Value> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder().join(kind))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    files.sort();
    let read = |file: &PathBuf| serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    files.iter().map(read).collect()
}

fn document(witness: &Value) -> Document {
    let schema = serde_json::to_vec(&witness["schema"]).unwrap();
    kyf_exchange::kyfrev::read(&schema).unwrap().document
}

#[test]
fn les_traces_sont_ceux_de_kyfrev() {
    let witnesses = witnesses("cables");
    assert!(witnesses.len() >= 86, "{} témoins", witnesses.len());
    let mut gaps: Vec<Gap> = Vec::new();
    let mut cases: BTreeSet<String> = BTreeSet::new();
    for witness in &witnesses {
        let case = witness["cas"].as_str().unwrap().to_owned();
        let document = document(witness);
        let links = document.links();
        let found = layout(&document).cables;
        let expected = witness["cables"].as_array().unwrap();
        // L'ordre de dessin est celui du fichier.
        let ids: Vec<&str> = found.iter().map(|cable| links[cable.link].id.as_str()).collect();
        let visible: Vec<&str> = witness["visibles"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        assert_eq!(ids, visible, "{case}");
        assert_eq!(found.len(), expected.len(), "{case}");
        for ((expected, found), id) in expected.iter().zip(&found).zip(ids) {
            assert_eq!(expected["id"], id, "{case}");
            check(expected, found, |field, detail| {
                gaps.push(Gap {
                    case: case.clone(),
                    cable: id.to_owned(),
                    field,
                    detail,
                });
            });
        }
        cases.insert(case);
    }
    judge(&gaps, &cases, |field| !LABEL_FIELDS.contains(&field));
}

/// Ce que `ecarts.toml` peut dire d'une étiquette ; le reste parle des tracés.
const LABEL_FIELDS: [&str; 5] = ["nom", "adresse", "port-a", "port-b", "vlan"];

/// Compare les étiquettes d'un câble à celles de son témoin, ou à rien s'il n'en a pas.
fn check_labels(expected: &Value, found: &CableLabels, mut report: impl FnMut(&'static str, String)) {
    for (rank, field) in ["port-a", "port-b"].into_iter().enumerate() {
        let expected: Option<Vec<&str>> = expected["ports"][rank]
            .as_array()
            .map(|lines| lines.iter().map(|line| line.as_str().unwrap()).collect());
        // L'espace des milliers de kyfRev manque à la police livrée : une autre, de même allure, la remplace.
        let expected: Option<Vec<String>> = expected.map(|lines| {
            lines
                .iter()
                .map(|line| line.replace('\u{202f}', "\u{2009}"))
                .collect()
        });
        let own = found.ports[rank].as_ref();
        let lines = own.map(|label| label.lines.clone());
        if lines != expected {
            report(field, format!("{lines:?} au lieu de {expected:?}"));
        }
    }
    let vlan = &expected["vlan"];
    // Le signe entre les deux bouts de kyfRev manque aussi à la police.
    let written = |field: &str| vlan[field].as_str().map(|text| text.replace('↔', "—"));
    let same = found.vlan.as_ref().map_or(vlan.is_null(), |own| {
        let full = own.full.as_ref().map(|full| match &own.prefix {
            Some(prefix) => format!("{prefix} : {full}"),
            None => full.clone(),
        });
        let color = vlan["couleur"]
            .as_str()
            .map(|color| tint(Color::parse(color).unwrap()));
        !vlan.is_null()
            && written("texte") == Some(own.line(false))
            && written("entier") == full
            && color == own.color
            && vlan["rang"].as_u64() == own.stacked.map(|rank| rank as u64)
    });
    if !same {
        report("vlan", format!("{:?} au lieu de {vlan}", found.vlan));
    }
}

#[test]
fn les_etiquettes_sont_celles_de_kyfrev() {
    let (schemas, labels) = (witnesses("cables"), witnesses("etiquettes"));
    assert_eq!(schemas.len(), labels.len());
    let mut gaps: Vec<Gap> = Vec::new();
    let mut cases: BTreeSet<String> = BTreeSet::new();
    for (schema, witness) in schemas.iter().zip(&labels) {
        let case = witness["cas"].as_str().unwrap().to_owned();
        assert_eq!(schema["cas"], case.as_str());
        let mut report = |object: &str, field, detail| {
            gaps.push(Gap {
                case: case.clone(),
                cable: object.to_owned(),
                field,
                detail,
            });
        };
        let document = document(schema);
        let expected = witness["equipements"].as_array().unwrap();
        assert_eq!(expected.len(), document.devices().len(), "{case}");
        for (expected, device) in expected.iter().zip(document.devices()) {
            let (id, found) = (device.id.as_str(), device_label(&document, device));
            assert_eq!(expected["id"], id, "{case}");
            if expected["nom"] != found.name {
                report(
                    id,
                    "nom",
                    format!("{} au lieu de {}", found.name, expected["nom"]),
                );
            }
            if expected["adresse"].as_str() != found.address {
                let detail = format!("{:?} au lieu de {}", found.address, expected["adresse"]);
                report(id, "adresse", detail);
            }
        }
        // L'ordre des câbles est celui du fichier ; un câble sans étiquette n'est pas dans le témoin.
        let layout = layout(&document);
        let found = cable_labels(&document, &layout);
        assert_eq!(found.len(), layout.cables.len(), "{case}");
        let mut expected = witness["cables"].as_array().unwrap().iter().peekable();
        for (found, cable) in found.iter().zip(&layout.cables) {
            let id = document.links()[cable.link].id.as_str();
            let own = expected.next_if(|expected| expected["id"] == id);
            check_labels(own.unwrap_or(&Value::Null), found, |field, detail| {
                report(id, field, detail)
            });
        }
        assert!(
            expected.next().is_none(),
            "{case} : un câble de trop, ou dans un autre ordre"
        );
        cases.insert(case);
    }
    judge(&gaps, &cases, |field| LABEL_FIELDS.contains(&field));
}

/// Échoue pour une différence qui n'est pas voulue, et pour un écart voulu qui n'existe plus. `concerns` dit de quels
/// champs il s'agit.
fn judge(gaps: &[Gap], cases: &BTreeSet<String>, concerns: impl Fn(&str) -> bool) {
    let mut wanted = wanted();
    wanted.retain(|one| concerns(&one.field));
    let fits = |wanted: &Wanted, gap: &Gap| {
        wanted.case == gap.case
            && wanted.field == gap.field
            && wanted.cable.as_ref().is_none_or(|cable| *cable == gap.cable)
    };
    for one in &wanted {
        assert!(cases.contains(&one.case), "{} : ce cas n'existe pas", one.case);
        let name = format!(
            "{} {} {}",
            one.case,
            one.cable.as_deref().unwrap_or("*"),
            one.field
        );
        assert!(!one.reason.is_empty(), "{name} : un écart voulu a une raison");
        assert!(
            gaps.iter().any(|gap| fits(one, gap)),
            "{name} : cet écart n'existe plus"
        );
    }
    let unwanted: Vec<&Gap> = gaps
        .iter()
        .filter(|gap| !wanted.iter().any(|one| fits(one, gap)))
        .collect();
    let broken: BTreeSet<&str> = unwanted.iter().map(|gap| gap.case.as_str()).collect();
    let lines: Vec<String> = unwanted
        .iter()
        .take(40)
        .map(|gap| format!("{} / {} / {} : {}", gap.case, gap.cable, gap.field, gap.detail))
        .collect();
    assert!(
        unwanted.is_empty(),
        "{} témoins tenus sur {} ; {} différences dans {broken:?}\n{}",
        cases.len() - broken.len(),
        cases.len(),
        unwanted.len(),
        lines.join("\n")
    );
}
