//! Lire un dessin de Visio : un fichier `.vsdx`.
//!
//! Le fichier devient un seul schéma, avec toutes ses pages sauf celles d'arrière-plan, et le même compte rendu et les mêmes règles que pour
//! draw.io : ce module met les formes à leur place, avec ce que leur maître leur donne, et [`crate::drawio`] en tire les équipements, les
//! câbles, les zones, les textes et le reste. Un câble sans équipement à chaque bout est compté, jamais complété. Une page qui ne se lit
//! pas est nommée, et les autres sont reprises.
//!
//! Le fichier n'est pas fiable. Il se lit en mémoire, sans rien ouvrir d'autre. Aucune formule n'est regardée ; un fichier qui porte des
//! macros est refusé ; documents posés, contrôles et connexions à des données sont comptés, jamais ouverts.

mod archive;
mod names;
mod package;
mod page;
mod shape;

pub use crate::drawio::{Import, MAX_BYTES, MAX_PAGES, Page, Progress, Reason, Report, Taken, UnsureShape};

use crate::drawio::page::{Left, Read, read_cells};
use crate::drawio::xml::Budget;
use crate::drawio::{self, Gathered, MAX_PAGE_NAME};
use archive::Archive;
use kyf_model::shorten;
use package::{Package, Relation};
use page::{Master, Shared, Style};
use roxmltree::Node;
use shape::{Cells, Sheet};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::rc::Rc;

/// Le début d'un fichier `.vsd`, et de tout fichier Office protégé par un mot de passe ou des droits.
pub const OLD: [u8; 8] = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];

/// Le début d'une archive, comme tout `.vsdx`.
pub const ARCHIVE: [u8; 2] = *b"PK";

/// Pourquoi un fichier est refusé.
#[derive(Clone, Debug, PartialEq)]
pub enum ImportError {
    /// Les mêmes raisons que pour draw.io.
    Drawing(drawio::ImportError),
    /// Pas un fichier de Visio.
    NotVisio,
    /// Un ancien fichier de Visio, ou un fichier protégé.
    OldVisio,
    /// Un fichier avec des macros, ou fait pour en porter.
    Macros,
    /// Un gabarit de formes ou un modèle de Visio, pas un dessin.
    NotADrawing,
    /// L'archive est coupée, il y manque un fichier, ou son contenu a changé.
    Damaged,
    /// L'archive est chiffrée, ou d'une sorte que kyfTopo ne lit pas.
    Unsupported,
    /// L'archive est faite pour tromper : un nom qui sort de son dossier, deux fois le même nom, deux fichiers au même endroit.
    Trapped,
}

impl ImportError {
    /// Code stable, à traduire par l'interface.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Drawing(error) => error.code(),
            Self::NotVisio => "XCH-015",
            Self::OldVisio => "XCH-016",
            Self::Macros => "XCH-017",
            Self::NotADrawing => "XCH-018",
            Self::Damaged => "XCH-019",
            Self::Unsupported => "XCH-020",
            Self::Trapped => "XCH-021",
        }
    }
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::Drawing(error) => return error.fmt(f),
            Self::NotVisio => "ce n'est pas un dessin de Visio (.vsdx)",
            Self::OldVisio => {
                "ancien fichier Visio (.vsd), ou fichier protégé. Dans Visio : « Enregistrer sous », type « Dessin Visio (*.vsdx) »"
            }
            Self::Macros => {
                "fichier Visio avec des macros. Dans Visio : « Enregistrer sous », type « Dessin Visio (*.vsdx) », qui les retire"
            }
            Self::NotADrawing => "un gabarit ou un modèle de Visio, pas un dessin",
            Self::Damaged => "fichier abîmé ou incomplet",
            Self::Unsupported => "archive chiffrée, ou d'une sorte que kyfTopo ne lit pas",
            Self::Trapped => "archive refusée : ses fichiers portent des noms ou des places trompeurs",
        };
        write!(f, "{} : {text}", self.code())
    }
}

impl std::error::Error for ImportError {}

/// Lit un fichier Visio.
///
/// # Errors
/// Un fichier trop gros, illisible, abîmé, piégé, avec des macros, ou qui n'est pas un dessin `.vsdx` ; ou dont aucune page ne se lit.
pub fn read(bytes: &[u8]) -> Result<Import, ImportError> {
    read_with(bytes, |_| true)
}

/// Lit un fichier Visio. `watch` est appelé avant chaque page, puis pendant celles qui demandent beaucoup de comparaisons ; s'il rend faux,
/// la lecture s'arrête.
///
/// # Errors
/// Les mêmes que [`read`], et [`drawio::ImportError::Stopped`].
pub fn read_with(bytes: &[u8], mut watch: impl FnMut(&Progress) -> bool) -> Result<Import, ImportError> {
    if bytes.len() > MAX_BYTES {
        return Err(ImportError::Drawing(drawio::ImportError::TooLarge));
    }
    if bytes.starts_with(&OLD) || is_old_xml(bytes) {
        return Err(ImportError::OldVisio);
    }
    if !bytes.starts_with(&ARCHIVE) {
        return Err(ImportError::NotVisio);
    }
    let mut budget = Budget::default();
    let package = Package::open(Archive::open(bytes)?, &mut budget)?;
    let mut reader = Reader {
        package,
        budget,
        shared: Shared::default(),
        masters: HashMap::new(),
    };
    reader.read(&mut watch)
}

/// Vrai pour un dessin de Visio 2003 enregistré en XML (`.vdx`).
fn is_old_xml(bytes: &[u8]) -> bool {
    let start = bytes.get(..1_024.min(bytes.len())).unwrap_or_default();
    let name = b"VisioDocument";
    start
        .trim_ascii_start()
        .first()
        .is_some_and(|byte| [b'<', 0xef].contains(byte))
        && start.windows(name.len()).any(|part| part == name)
}

/// Une page, telle que la liste l'annonce.
struct Listed {
    name: String,
    /// Le fichier de son contenu.
    file: Option<Rc<str>>,
    is_background: bool,
    settings: Cells,
    /// Les rangs de ses calques cachés.
    hidden: HashSet<String>,
}

struct Reader<'a> {
    package: Package<'a>,
    budget: Budget,
    /// Les maîtres déjà lus, et les styles.
    shared: Shared,
    /// Le nom et le fichier de chaque maître.
    masters: HashMap<String, (String, Option<Rc<str>>)>,
}

/// L'enfant de ce nom.
fn child<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    node.children().find(|node| node.has_tag_name(name))
}

/// Le nom qui se voit, sinon le nom universel.
fn names(node: Node) -> [String; 2] {
    ["Name", "NameU"].map(|name| node.attribute(name).unwrap_or_default().trim().to_owned())
}

/// Le fichier auquel mène l'élément `Rel` d'une page ou d'un maître.
fn file_of(node: Node, links: &BTreeMap<String, Relation>) -> Option<Rc<str>> {
    let rel = child(node, "Rel")?;
    let id = rel.attributes().find(|one| one.name() == "id")?;
    Some(Rc::clone(&links.get(id.value())?.target))
}

impl Reader<'_> {
    fn read(&mut self, watch: &mut dyn FnMut(&Progress) -> bool) -> Result<Import, ImportError> {
        let document = self.package.document.clone();
        let links = self.package.relations(&document, &mut self.budget)?;
        let file = |kind: &str| {
            links
                .values()
                .find(|link| link.kind == kind)
                .map(|link| Rc::clone(&link.target))
        };
        self.read_styles(&document)?;
        if let Some(masters) = file("masters") {
            self.list_masters(&masters)?;
        }
        let list = file("pages").ok_or(ImportError::Damaged)?;
        let listed = self.list_pages(&list)?;

        // Sans page ordinaire, les arrière-plans sont tout le dessin.
        let has_front = listed.iter().any(|page| !page.is_background);
        let fronts: Vec<&Listed> = listed
            .iter()
            .filter(|page| !page.is_background || !has_front)
            .collect();
        let mut apart = Report::default();
        // Une seule fois, même derrière plusieurs pages, ou derrière aucune.
        for page in listed.iter().filter(|page| page.is_background && has_front) {
            apart.add(Reason::BackgroundPage, || page.name.clone(), None, None);
        }
        let has_data = file("connections").is_some() || self.package.count("visio/data/") > 0;
        apart.add_count(Reason::DataConnection, usize::from(has_data));
        apart.add_count(Reason::Unknown, usize::from(file("comments").is_some()));

        let mut left = Left::default();
        let mut all = Gathered::default();
        let mut copied = page::MAX_COPIED;
        let mut shapes = 0;
        for (rank, listed_page) in fronts.iter().enumerate() {
            let progress = Progress {
                page: rank + 1,
                pages: fronts.len(),
                name: listed_page.name.clone(),
                shapes,
            };
            if !watch(&progress) {
                return Err(ImportError::Drawing(drawio::ImportError::Stopped));
            }
            let number = rank + 1;
            let sheet = match self.front(listed_page, number) {
                Ok(sheet) => sheet,
                Err(ImportError::Drawing(error)) => {
                    let skipped = all.skip(listed_page.name.clone(), error);
                    skipped.map_err(ImportError::Drawing)?;
                    continue;
                }
                Err(error) => return Err(error),
            };
            self.read_masters(&sheet, &mut || watch(&progress))?;
            let mut watch = || watch(&progress);
            let page = self.page(
                listed_page,
                number,
                &sheet,
                [&mut copied, &mut shapes],
                &mut left,
                &mut watch,
            );
            all.add(number, page.map_err(ImportError::Drawing)?);
        }
        all.finish(apart).map_err(ImportError::Drawing)
    }

    /// Le contenu d'une page ordinaire. Son fichier absent ou abîmé ne condamne qu'elle.
    fn front(&mut self, page: &Listed, number: usize) -> Result<Sheet, ImportError> {
        let broken = || ImportError::Drawing(drawio::ImportError::BrokenPage(number));
        let file = page.file.as_deref().ok_or_else(broken)?;
        self.sheet(Some(file), Some(number)).map_err(|error| match error {
            ImportError::Damaged => broken(),
            error => error,
        })
    }

    /// Une page, une fois son contenu et ses maîtres lus.
    fn page(
        &self,
        listed: &Listed,
        number: usize,
        sheet: &Sheet,
        [copied, shapes]: [&mut usize; 2],
        left: &mut Left,
        watch: &mut dyn FnMut() -> bool,
    ) -> Result<Read, drawio::ImportError> {
        let (settings, hidden) = (&listed.settings, &listed.hidden);
        let flat = page::flatten(sheet, settings, hidden, &self.shared, copied, watch)?;
        let name = listed.name.clone();
        read_cells(
            flat.cells(),
            number,
            name,
            |report| flat.tell(report),
            left,
            shapes,
            watch,
        )
    }

    /// Le contenu d'une page ou d'un maître. Sans fichier, il est vide.
    fn sheet(&mut self, file: Option<&str>, page: Option<usize>) -> Result<Sheet, ImportError> {
        let Some(file) = file else {
            return Ok(Sheet::default());
        };
        let text = self.package.read(file, &mut self.budget)?;
        let xml = package::parse(&text, page, &mut self.budget)?;
        Ok(Sheet::read(xml.root_element()))
    }

    fn read_styles(&mut self, document: &str) -> Result<(), ImportError> {
        let text = self.package.read(document, &mut self.budget)?;
        let xml = package::parse(&text, None, &mut self.budget)?;
        let root = xml.root_element();
        if !root.has_tag_name("VisioDocument") {
            return Err(ImportError::NotVisio);
        }
        let styles = child(root, "StyleSheets")
            .into_iter()
            .flat_map(|list| list.children());
        for node in styles.filter(|node| node.has_tag_name("StyleSheet")) {
            let text = |name: &str| node.attribute(name).map(|text| text.trim().to_owned());
            let style = Style {
                cells: Cells::read(node),
                from: ["LineStyle", "FillStyle"].map(text),
            };
            self.shared.styles.insert(text("ID").unwrap_or_default(), style);
        }
        Ok(())
    }

    fn list_masters(&mut self, file: &str) -> Result<(), ImportError> {
        let links = self.package.relations(file, &mut self.budget)?;
        let text = self.package.read(file, &mut self.budget)?;
        let xml = package::parse(&text, None, &mut self.budget)?;
        for node in xml
            .root_element()
            .children()
            .filter(|node| node.has_tag_name("Master"))
        {
            let [shown, universal] = names(node);
            // Le nom universel est le même dans toutes les langues de Visio.
            let name = if universal.is_empty() { shown } else { universal };
            let (name, _) = shorten(&name, MAX_PAGE_NAME);
            let id = node.attribute("ID").unwrap_or_default().trim().to_owned();
            self.masters.entry(id).or_insert((name, file_of(node, &links)));
        }
        Ok(())
    }

    /// Lit les maîtres qu'emploie une page, sauf ceux qui le sont déjà. Les autres ne sont jamais ouverts : un dessin en garde beaucoup.
    fn read_masters(&mut self, sheet: &Sheet, watch: &mut dyn FnMut() -> bool) -> Result<(), ImportError> {
        for id in sheet.shapes.iter().filter_map(|shape| shape.master.as_ref()) {
            if self.shared.masters.contains_key(id) {
                continue;
            }
            let Some((name, file)) = self.masters.get(id).cloned() else {
                continue;
            };
            if !watch() {
                return Err(ImportError::Drawing(drawio::ImportError::Stopped));
            }
            let sheet = self.sheet(file.as_deref(), None)?;
            self.shared.masters.insert(id.clone(), Master::new(&name, sheet));
        }
        Ok(())
    }

    fn list_pages(&mut self, file: &str) -> Result<Vec<Listed>, ImportError> {
        let links = self.package.relations(file, &mut self.budget)?;
        let text = self.package.read(file, &mut self.budget)?;
        let xml = package::parse(&text, None, &mut self.budget)?;
        let nodes: Vec<Node> = xml
            .root_element()
            .children()
            .filter(|node| node.has_tag_name("Page"))
            .collect();
        if nodes.len() > MAX_PAGES {
            return Err(ImportError::Drawing(drawio::ImportError::TooManyPages(
                nodes.len(),
            )));
        }
        let mut pages = Vec::with_capacity(nodes.len());
        for (rank, node) in nodes.into_iter().enumerate() {
            let [shown, universal] = names(node);
            let (name, _) = shorten(if shown.is_empty() { &universal } else { &shown }, MAX_PAGE_NAME);
            let sheet = child(node, "PageSheet");
            let sections = sheet.into_iter().flat_map(|sheet| sheet.children());
            let layers =
                sections.filter(|node| node.has_tag_name("Section") && node.attribute("N") == Some("Layer"));
            let rows = layers
                .flat_map(|section| section.children())
                .filter(|node| node.has_tag_name("Row"));
            let is_hidden = |row: &Node| {
                let mut cells = row
                    .children()
                    .filter(|cell| cell.attribute("N") == Some("Visible"));
                cells.any(|cell| cell.attribute("V") == Some("0"))
            };
            let hidden = rows
                .filter(is_hidden)
                .filter_map(|row| Some(row.attribute("IX")?.trim().to_owned()));
            pages.push(Listed {
                name: if name.is_empty() {
                    format!("Page {}", rank + 1)
                } else {
                    name
                },
                // Une page sans contenu n'existe pas : même vide, elle a son fichier. Sans lui, elle est abîmée.
                file: file_of(node, &links),
                is_background: node.attribute("Background") == Some("1"),
                settings: sheet.map(Cells::read).unwrap_or_default(),
                hidden: hidden.collect(),
            });
        }
        Ok(pages)
    }
}

#[cfg(test)]
mod tests;
