//! Les fichiers d'un dessin Visio, et les liens de l'un à l'autre.

use super::ImportError;
use super::archive::Archive;
use crate::drawio::xml::Budget;
use roxmltree::Node;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

const DRAWING: &str = "application/vnd.ms-visio.drawing.main+xml";

/// Une archive dont on sait qu'elle est un dessin Visio, sans macro.
pub struct Package<'a> {
    archive: Archive<'a>,
    /// Le nom du document lui-même.
    pub document: String,
}

/// Octets d'un identifiant, au plus. Il est recopié ou cherché pour chaque forme qui le cite.
const MAX_ID: usize = 200;
/// Les attributs qui en portent un.
const IDS: [&str; 11] = [
    "ID",
    "Id",
    "id",
    "Master",
    "MasterShape",
    "LineStyle",
    "FillStyle",
    "TextStyle",
    "FromSheet",
    "ToSheet",
    "BackPage",
];

/// Lit le XML d'un fichier de l'archive. `page` : la page du dessin, s'il en est une.
pub fn parse<'t>(
    text: &'t str,
    page: Option<usize>,
    budget: &mut Budget,
) -> Result<roxmltree::Document<'t>, ImportError> {
    let xml = budget.parse_part(text, page).map_err(ImportError::Drawing)?;
    let mut attributes = xml.descendants().flat_map(|node| node.attributes());
    if attributes.any(|one| one.value().len() > MAX_ID && IDS.contains(&one.name())) {
        return Err(ImportError::Drawing(crate::drawio::ImportError::TooComplex));
    }
    Ok(xml)
}

/// Un lien d'un fichier à un autre de la même archive.
pub struct Relation {
    /// Le dernier mot de sa sorte : `pages`, `master`…
    pub kind: String,
    /// Le nom du fichier visé, dans l'archive.
    pub target: Rc<str>,
}

impl<'a> Package<'a> {
    pub fn open(archive: Archive<'a>, budget: &mut Budget) -> Result<Self, ImportError> {
        // Le nom suffit : une macro est refusée même si rien n'y mène.
        if archive
            .names()
            .any(|name| name.contains("vbaproject") || name.contains("vbadata"))
        {
            return Err(ImportError::Macros);
        }
        let types = archive.read("[Content_Types].xml", budget)?;
        let types = types.ok_or(ImportError::NotVisio)?;
        let types = budget.parse_part(&types, None).map_err(ImportError::Drawing)?;
        let mut by_name = HashMap::new();
        for node in types.root_element().children().filter(Node::is_element) {
            let kind = node.attribute("ContentType").unwrap_or_default();
            let lower = kind.to_ascii_lowercase();
            if lower.contains("macroenabled") || lower.contains("vbaproject") {
                return Err(ImportError::Macros);
            }
            if let Some(name) = node.attribute("PartName") {
                by_name.insert(name.trim_start_matches('/').to_ascii_lowercase(), lower);
            }
        }
        let mut package = Self {
            archive,
            document: String::new(),
        };
        let first = package.relations("", budget)?;
        let document = first.into_values().find(|link| link.kind == "document");
        let document = document.ok_or(ImportError::NotVisio)?.target.to_string();
        match by_name.get(&document.to_ascii_lowercase()).map(String::as_str) {
            Some(DRAWING) => {}
            Some(kind) if kind.starts_with("application/vnd.ms-visio.") => {
                return Err(ImportError::NotADrawing);
            }
            _ => return Err(ImportError::NotVisio),
        }
        package.document = document;
        Ok(package)
    }

    /// Le texte d'un fichier.
    pub fn read(&self, name: &str, budget: &mut Budget) -> Result<String, ImportError> {
        self.archive.read(name, budget)?.ok_or(ImportError::Damaged)
    }

    /// Combien de fichiers ont ce début de nom.
    pub fn count(&self, start: &str) -> usize {
        self.archive
            .names()
            .filter(|name| name.starts_with(start))
            .count()
    }

    /// Les liens d'un fichier, par identifiant. Un lien vers l'extérieur n'y est pas : il n'est jamais suivi. `from` : son nom, vide pour
    /// l'archive entière.
    pub fn relations(
        &self,
        from: &str,
        budget: &mut Budget,
    ) -> Result<BTreeMap<String, Relation>, ImportError> {
        let (folder, file) = from.rsplit_once('/').unwrap_or(("", from));
        let name = if folder.is_empty() {
            format!("_rels/{file}.rels")
        } else {
            format!("{folder}/_rels/{file}.rels")
        };
        let mut all = BTreeMap::new();
        let Some(text) = self.archive.read(&name, budget)? else {
            return Ok(all);
        };
        let links = parse(&text, None, budget)?;
        for node in links.root_element().children().filter(Node::is_element) {
            let value = |name: &str| node.attribute(name).unwrap_or_default();
            let kind = value("Type").rsplit('/').next().unwrap_or_default();
            // Un projet VBA, même sous un autre nom et un autre type, ou s'il manque.
            if kind.to_ascii_lowercase().contains("vbaproject") {
                return Err(ImportError::Macros);
            }
            if value("TargetMode").eq_ignore_ascii_case("External") {
                continue;
            }
            // Un nom qui sort de l'archive ne mène nulle part.
            let Some(target) = joined(folder, value("Target")).filter(|name| self.archive.has(name)) else {
                continue;
            };
            all.entry(value("Id").to_owned()).or_insert(Relation {
                kind: kind.to_owned(),
                target: target.into(),
            });
        }
        Ok(all)
    }
}

/// Le nom que vise un lien écrit dans ce dossier. Ce n'est jamais un chemin du disque : il ne sert qu'à chercher dans l'archive.
fn joined(folder: &str, target: &str) -> Option<String> {
    let (start, target) = match target.strip_prefix('/') {
        Some(target) => ("", target),
        None => (folder, target),
    };
    let mut parts: Vec<&str> = start.split('/').filter(|part| !part.is_empty()).collect();
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_lien_reste_dans_l_archive() {
        for (folder, target, name) in [
            ("visio", "pages/pages.xml", Some("visio/pages/pages.xml")),
            (
                "visio/pages",
                "../masters/master1.xml",
                Some("visio/masters/master1.xml"),
            ),
            ("visio", "/visio/document.xml", Some("visio/document.xml")),
            ("visio", "./a//b.xml", Some("visio/a/b.xml")),
            ("visio", "../../windows/win.ini", None),
            ("", "..", None),
        ] {
            assert_eq!(joined(folder, target).as_deref(), name);
        }
    }
}
