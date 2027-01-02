//! Les formes d'une page ou d'un maître, telles qu'elles sont écrites.
//!
//! Chaque cellule de Visio porte une valeur et, souvent, la formule qui l'a donnée. Seule la valeur est lue : aucune formule n'est
//! regardée, donc aucune ne s'exécute.

use kyf_model::Position;
use roxmltree::Node;
use std::collections::HashMap;

/// Au-delà, un nombre est ramené ici : aucun calcul ne déborde.
const FAR: f64 = 10_000_000.0;

/// Les cellules qui servent. Les autres ne sont pas gardées.
const KEPT: [&str; 30] = [
    "PinX",
    "PinY",
    "LocPinX",
    "LocPinY",
    "Width",
    "Height",
    "Angle",
    "FlipX",
    "FlipY",
    "BeginX",
    "BeginY",
    "EndX",
    "EndY",
    "TxtPinX",
    "TxtPinY",
    "LinePattern",
    "FillPattern",
    "LineColor",
    "BeginArrow",
    "EndArrow",
    "ConLineRouteExt",
    "LayerMember",
    "PageWidth",
    "PageHeight",
    "PageScale",
    "DrawingScale",
    "ShapeRouteStyle",
    "NoShow",
    "Value",
    "Label",
];

/// Octets gardés d'une valeur. Aucune de celles qui servent n'approche de cela, et celles d'un maître se relisent pour chaque copie.
const MAX_VALUE: usize = 256;

/// La valeur d'une cellule.
#[derive(Clone, Debug)]
struct Kept {
    name: &'static str,
    text: String,
    /// Son nombre, ramené à [`FAR`]. `None` si elle n'en est pas un.
    number: Option<f64>,
    /// Ce nombre ne se lit pas, ou il est démesuré.
    is_wrong: bool,
}

impl Kept {
    fn new(name: &'static str, text: &str) -> Self {
        // Celles d'une donnée de forme ne servent qu'une fois.
        let is_data = ["Value", "Label"].contains(&name);
        let end = if is_data {
            text.len()
        } else {
            text.floor_char_boundary(MAX_VALUE)
        };
        let text = &text[..end];
        let read = || text.trim().parse::<f64>().ok().filter(|value| value.is_finite());
        let read = if is_data { None } else { read() };
        let number = read.map(|read| read.clamp(-FAR, FAR));
        Self {
            name,
            text: text.to_owned(),
            number,
            is_wrong: number.is_none() || number != read,
        }
    }
}

/// Les valeurs des cellules d'une forme, sans celles qui sont vides. Chaque nom y est une fois : la dernière valeur compte.
#[derive(Clone, Debug, Default)]
pub struct Cells(Vec<Kept>);

impl Cells {
    pub fn read(node: Node) -> Self {
        let mut cells = Self::default();
        for cell in node.children().filter(|node| node.has_tag_name("Cell")) {
            let name = cell.attribute("N").unwrap_or_default();
            let name = KEPT.iter().find(|kept| **kept == name);
            let value = cell.attribute("V").filter(|value| !value.is_empty());
            let Some((name, value)) = name.zip(value) else {
                continue;
            };
            let kept = Kept::new(name, value);
            match cells.0.iter_mut().find(|own| own.name == *name) {
                Some(own) => *own = kept,
                None => cells.0.push(kept),
            }
        }
        cells
    }

    fn find(&self, name: &str) -> Option<&Kept> {
        self.0.iter().find(|own| own.name == name)
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.find(name).map(|own| own.text.as_str())
    }

    /// Un nombre. `is_wrong` passe à vrai s'il ne se lit pas, ou s'il est démesuré.
    pub fn number(&self, name: &str, is_wrong: &mut bool) -> Option<f64> {
        let own = self.find(name)?;
        *is_wrong |= own.is_wrong;
        own.number
    }
}

/// Une étape d'un tracé.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Part d'un point.
    Move,
    /// Va tout droit.
    Line,
    /// Un petit arc : un coin arrondi, ou le pont d'un câble qui en croise un autre.
    Arc,
    /// Une vraie courbe.
    Curve,
}

/// Une ligne d'un tracé : son étape, et où elle mène.
#[derive(Clone, Debug)]
pub struct Row {
    rank: usize,
    /// `None` : elle ne dit que ce qui change de son maître.
    step: Option<Step>,
    /// Ses nombres sont une part de la taille.
    is_share: bool,
    x: Option<f64>,
    y: Option<f64>,
    is_deleted: bool,
}

/// Un des tracés d'une forme.
#[derive(Clone, Debug)]
pub struct Geometry {
    rank: usize,
    is_hidden: Option<bool>,
    rows: Vec<Row>,
}

impl Shape {
    /// Les points de tous ses tracés.
    pub fn points(&self) -> usize {
        self.geometries.iter().map(|one| one.rows.len()).sum()
    }
}

/// Une donnée de forme.
#[derive(Clone, Debug)]
pub struct Property {
    pub key: String,
    pub label: Option<String>,
    /// Vide : elle n'est pas remplie.
    pub value: Option<String>,
}

/// Ce qu'une forme vient d'ailleurs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Shape,
    Group,
    /// Une image. Elle n'est jamais décodée.
    Picture,
    /// Un document d'un autre logiciel, un contrôle. Il n'est jamais ouvert.
    Object,
}

/// Une forme.
#[derive(Clone, Debug)]
pub struct Shape {
    pub id: String,
    /// Le rang du groupe où elle est.
    pub parent: Option<usize>,
    pub sort: Sort,
    /// L'identifiant de son maître.
    pub master: Option<String>,
    /// La forme du maître dont elle est la copie, pour un morceau de groupe.
    pub master_shape: Option<String>,
    /// Son nom universel, sinon celui qui se voit. Vide si elle n'en a pas.
    pub name: String,
    pub cells: Cells,
    /// `None` : son texte est celui de son maître.
    pub text: Option<String>,
    pub geometries: Vec<Geometry>,
    /// Un de ces tracés se voit. Cherché une fois : toutes les copies d'un maître le demandent.
    has_outline: bool,
    pub properties: Vec<Property>,
    pub links: usize,
    /// Le rôle que Visio donne à ses conteneurs et à ses légendes.
    pub structure: Option<String>,
    /// Ce que kyfTopo a écrit pour se relire : `1` si ses données parlent pour elle, sinon la sorte de décor qu'elle est.
    pub mark: Option<String>,
    /// Les feuilles de style de son trait et de son fond.
    pub styles: [Option<String>; 2],
}

fn text_of(node: Node, name: &str) -> Option<String> {
    node.attribute(name)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn elements<'a, 'i>(node: Node<'a, 'i>, name: &'static str) -> impl Iterator<Item = Node<'a, 'i>> {
    node.children().filter(move |node| node.has_tag_name(name))
}

fn rank(node: Node) -> usize {
    node.attribute("IX")
        .and_then(|text| text.trim().parse().ok())
        .unwrap_or_default()
}

impl Geometry {
    fn read(section: Node) -> Self {
        let rows = elements(section, "Row").map(|row| {
            let kind = row.attribute("T").unwrap_or_default();
            let step = match kind.trim_start_matches("Rel") {
                "" => None,
                "MoveTo" => Some(Step::Move),
                "LineTo" => Some(Step::Line),
                "ArcTo" => Some(Step::Arc),
                _ => Some(Step::Curve),
            };
            let value = |name: &str| {
                let cell = elements(row, "Cell").find(|cell| cell.attribute("N") == Some(name))?;
                let read = cell.attribute("V")?.trim().parse::<f64>().ok()?;
                read.is_finite().then(|| read.clamp(-FAR, FAR))
            };
            Row {
                rank: rank(row),
                step,
                is_share: kind.starts_with("Rel"),
                x: value("X"),
                y: value("Y"),
                is_deleted: row.attribute("Del") == Some("1"),
            }
        });
        Self {
            rank: rank(section),
            is_hidden: Cells::read(section).get("NoShow").map(|value| value == "1"),
            rows: rows.collect(),
        }
    }
}

impl Shape {
    fn read(node: Node, parent: Option<usize>) -> Self {
        let mut shape = Self {
            id: text_of(node, "ID").unwrap_or_default(),
            parent,
            sort: match node.attribute("Type") {
                Some("Group") => Sort::Group,
                Some("Foreign") => {
                    let data = elements(node, "ForeignData").next();
                    match data.and_then(|data| data.attribute("ForeignType")) {
                        Some("Object") => Sort::Object,
                        _ => Sort::Picture,
                    }
                }
                _ => Sort::Shape,
            },
            master: text_of(node, "Master"),
            master_shape: text_of(node, "MasterShape"),
            name: text_of(node, "NameU")
                .or_else(|| text_of(node, "Name"))
                .unwrap_or_default(),
            cells: Cells::read(node),
            text: None,
            geometries: Vec::new(),
            has_outline: false,
            properties: Vec::new(),
            links: 0,
            structure: None,
            mark: None,
            styles: ["LineStyle", "FillStyle"].map(|name| text_of(node, name)),
        };
        if let Some(text) = elements(node, "Text").next() {
            let parts = text
                .descendants()
                .filter(Node::is_text)
                .filter_map(|node| node.text());
            // Un retour à la ligne sans nouveau paragraphe.
            shape.text = Some(parts.collect::<String>().replace(['\u{2028}', '\u{2029}'], "\n"));
        }
        for section in elements(node, "Section").filter(|node| node.attribute("Del") != Some("1")) {
            let rows = || elements(section, "Row").filter(|row| row.attribute("Del") != Some("1"));
            match section.attribute("N") {
                Some("Geometry") => shape.geometries.push(Geometry::read(section)),
                // Un renvoi porte le nôtre, vers une autre page du fichier. Ceux que quelqu'un y ajoute se comptent.
                Some("Hyperlink") => {
                    shape.links += rows().filter(|row| row.attribute("N") != Some("kyfTopo")).count();
                }
                Some("Property") => shape.properties.extend(rows().map(|row| {
                    let cells = Cells::read(row);
                    Property {
                        key: text_of(row, "N").unwrap_or_else(|| rank(row).to_string()),
                        label: cells.get("Label").map(str::to_owned),
                        value: cells.get("Value").map(str::to_owned),
                    }
                })),
                Some("User") => {
                    let value = |name: &str| {
                        let cells = Cells::read(rows().find(|row| row.attribute("N") == Some(name))?);
                        cells.get("Value").map(str::to_owned)
                    };
                    shape.structure = value("msvStructureType");
                    shape.mark = value("kyfTopo");
                }
                _ => {}
            }
        }
        let is_seen = |one: &Geometry| one.is_hidden != Some(true) && !one.rows.is_empty();
        shape.has_outline = shape.geometries.iter().any(is_seen);
        shape
    }

    /// Vrai si l'un de ses tracés se voit.
    pub fn has_geometry(&self) -> bool {
        self.has_outline
    }
}

/// Le premier tracé qui se voit, celui du maître complété par celui de la forme. Ses points sont dans le repère de la forme.
pub fn trace(own: &Shape, master: Option<&Shape>, [width, height]: [f64; 2]) -> Vec<(Step, Position)> {
    let list = |shape: &Shape| -> Vec<usize> { shape.geometries.iter().map(|one| one.rank).collect() };
    let mut ranks = list(own);
    ranks.extend(master.map(list).unwrap_or_default());
    ranks.sort_unstable();
    ranks.dedup();
    for rank in ranks {
        let find =
            |shape: &'_ Shape| -> Option<usize> { shape.geometries.iter().position(|one| one.rank == rank) };
        let mine = find(own).map(|at| &own.geometries[at]);
        let theirs = master.and_then(|master| Some(&master.geometries[find(master)?]));
        let is_hidden = mine
            .and_then(|one| one.is_hidden)
            .or(theirs.and_then(|one| one.is_hidden));
        if is_hidden == Some(true) {
            continue;
        }
        let rows = |one: Option<&Geometry>| one.map(|one| one.rows.clone()).unwrap_or_default();
        let mut merged: HashMap<usize, Row> = rows(theirs).into_iter().map(|row| (row.rank, row)).collect();
        for row in rows(mine) {
            let base = merged
                .remove(&row.rank)
                .filter(|base| row.step.is_none() || row.step == base.step);
            let base = base.filter(|_| !row.is_deleted);
            merged.insert(
                row.rank,
                Row {
                    step: row.step.or(base.as_ref().and_then(|base| base.step)),
                    is_share: if row.step.is_some() {
                        row.is_share
                    } else {
                        base.as_ref().is_some_and(|base| base.is_share)
                    },
                    x: row.x.or(base.as_ref().and_then(|base| base.x)),
                    y: row.y.or(base.as_ref().and_then(|base| base.y)),
                    ..row
                },
            );
        }
        let mut rows: Vec<Row> = merged.into_values().filter(|row| !row.is_deleted).collect();
        rows.sort_by_key(|row| row.rank);
        let points = rows.iter().filter_map(|row| {
            let (step, x, y) = (row.step?, row.x?, row.y?);
            let (wide, high) = if row.is_share { (width, height) } else { (1.0, 1.0) };
            Some((
                step,
                Position {
                    x: x * wide,
                    y: y * high,
                },
            ))
        });
        let points: Vec<(Step, Position)> = points.collect();
        if !points.is_empty() {
            return points;
        }
    }
    Vec::new()
}

/// Les formes rangées dans une forme, ou dans une page.
fn inside<'a, 'i>(node: Node<'a, 'i>) -> Vec<Node<'a, 'i>> {
    let shapes = elements(node, "Shapes").flat_map(|list| list.children().filter(Node::is_element));
    shapes.collect()
}

/// Un collage : le trait, le côté (0 au début, 1 à la fin), la forme.
pub struct Glue {
    pub line: String,
    /// `None` : ce n'est pas un bout, mais une poignée, comme celles d'un réseau dessiné en barre.
    pub side: Option<usize>,
    pub to: String,
}

/// Le contenu d'une page ou d'un maître.
#[derive(Default)]
pub struct Sheet {
    /// Un groupe toujours avant ce qu'il contient.
    pub shapes: Vec<Shape>,
    pub glues: Vec<Glue>,
    /// Les formes sans identifiant, et ce qui n'est pas une forme.
    pub strangers: usize,
}

impl Sheet {
    /// Lit sans récursion : des groupes peuvent être rangés les uns dans les autres.
    pub fn read(root: Node) -> Self {
        let mut sheet = Self::default();
        let mut left: Vec<(Node, Option<usize>)> = Vec::new();
        left.extend(inside(root).into_iter().rev().map(|node| (node, None)));
        while let Some((node, parent)) = left.pop() {
            if node.attribute("Del") == Some("1") {
                continue;
            }
            let has_id = node.attribute("ID").is_some_and(|id| !id.trim().is_empty());
            if !node.has_tag_name("Shape") || !has_id {
                sheet.strangers += 1;
                continue;
            }
            sheet.shapes.push(Shape::read(node, parent));
            let own = Some(sheet.shapes.len() - 1);
            left.extend(inside(node).into_iter().rev().map(|node| (node, own)));
        }
        for connect in elements(root, "Connects").flat_map(|list| elements(list, "Connect")) {
            let (Some(line), Some(to)) = (text_of(connect, "FromSheet"), text_of(connect, "ToSheet")) else {
                continue;
            };
            let side = match (
                connect.attribute("FromCell").unwrap_or_default(),
                connect.attribute("FromPart"),
            ) {
                (cell, _) if cell.starts_with("Begin") => Some(0),
                (cell, _) if cell.starts_with("End") => Some(1),
                ("", Some("9")) => Some(0),
                ("", Some("12")) => Some(1),
                _ => None,
            };
            sheet.glues.push(Glue { line, side, to });
        }
        sheet
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un maître a parfois des milliers de tracés : chaque copie demande s'il s'en voit un, sans les reparcourir.
    #[test]
    fn un_trace_qui_se_voit_se_cherche_une_fois() {
        let read = |section: &str| {
            let text = format!("<Shape ID=\"1\"><Section N=\"Geometry\"/>{section}</Shape>");
            let xml = roxmltree::Document::parse(&text).unwrap();
            let mut shape = Shape::read(xml.root_element(), None);
            shape.geometries.clear();
            shape.has_geometry()
        };
        let row = "<Row T=\"LineTo\" IX=\"1\"><Cell N=\"X\" V=\"1\"/></Row>";
        assert!(read(&format!("<Section N=\"Geometry\" IX=\"1\">{row}</Section>")));
        assert!(!read(&format!(
            "<Section N=\"Geometry\" IX=\"1\"><Cell N=\"NoShow\" V=\"1\"/>{row}</Section>"
        )));
        assert!(!read(""));
    }

    /// La valeur d'un maître se relit pour chacune de ses copies : elle est courte, et ne se cherche pas parmi des milliers.
    #[test]
    fn une_cellule_garde_peu() {
        let many = "<Cell N=\"PinX\" V=\"1\"/>".repeat(5_000);
        let long = ";".repeat(100_000);
        let text = format!(
            "<Row>{many}<Cell N=\"PinX\" V=\"2\"/><Cell N=\"LayerMember\" V=\"é{long}\"/><Cell N=\"PinY\" V=\"{}1\"/>\
             <Cell N=\"Value\" V=\"{long}\"/></Row>",
            "9".repeat(100_000)
        );
        let xml = roxmltree::Document::parse(&text).unwrap();
        let cells = Cells::read(xml.root_element());
        assert_eq!(cells.0.len(), 4);
        // La dernière compte.
        assert_eq!(cells.number("PinX", &mut false), Some(2.0));
        assert!(cells.get("LayerMember").unwrap().len() <= 256);
        let mut is_wrong = false;
        cells.number("PinY", &mut is_wrong);
        assert!(is_wrong && cells.get("PinY").unwrap().len() <= 256);
        // Une donnée de forme garde la sienne : elle ne sert qu'une fois.
        assert_eq!(cells.get("Value").unwrap().len(), long.len());
    }
}
