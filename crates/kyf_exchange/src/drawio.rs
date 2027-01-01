//! Lire un fichier draw.io : `.drawio` ou `.xml`, pages en clair ou compressées.
//!
//! Le fichier devient un seul schéma, avec toutes ses pages. Sont repris les équipements (type, nom, place, taille, adresse), et les
//! câbles entre deux d'entre eux (forme, coudes, support, débit), avec leurs ports et leurs VLAN quand le texte les dit sans doute ; puis
//! les cadres qui en rangent d'autres, devenus des zones, et les textes libres. Tout le reste est dans un [`Report`]. Un câble sans
//! équipement à chaque bout est compté, jamais complété. Une page qui ne se lit pas est nommée, et les autres sont reprises.
//!
//! Le fichier n'est pas fiable. Il se lit en mémoire, sans rien ouvrir d'autre : ni image, ni lien, ni entité, ni page voisine.

// Un dessin de Visio, une fois ses formes placées, se lit de la même façon.
pub(crate) mod cells;
pub(crate) mod page;
mod report;
pub(crate) mod shapes;
pub(crate) mod text;
mod whole;
pub(crate) mod xml;

pub use crate::vlans::Numbers;
pub use cells::Area;
pub use report::{Detailed, Item, Level, MAX_ITEMS, Note, Reason, Report, Taken, UnsureShape};
pub use whole::{Joined, main_shape};

use cells::Cells;
use kyf_model::{Counted, Document, ModelError, Vlan, shorten};
use std::fmt;
use std::sync::Arc;
pub(crate) use whole::Gathered;
use xml::Budget;
pub(crate) use xml::MAX_ELEMENTS;

/// Taille maximale d'un fichier, en octets.
pub const MAX_BYTES: usize = 32 * 1024 * 1024;
/// Pages d'un fichier, au plus.
pub const MAX_PAGES: usize = 200;
/// Caractères du nom d'une page, au plus.
pub(crate) const MAX_PAGE_NAME: usize = 80;

/// Un fichier lu.
#[derive(Clone, Debug)]
pub struct Import {
    /// Le schéma, avec toutes ses pages.
    pub document: Arc<Document>,
    /// Le compte rendu de chacune, dans le même ordre. Une page vide y est aussi ; une page qui ne se lit pas est dans `apart`.
    pub pages: Vec<Page>,
    /// Ce qui se dit d'objets dessinés sur plusieurs pages.
    pub shared: Vec<Shared>,
    /// Ce qui reste dans le fichier sans être à une page.
    pub apart: Report,
}

impl Import {
    /// Ce qui est repris, toutes pages réunies. Un objet de plusieurs pages compte une fois.
    pub fn taken(&self) -> Taken {
        Taken::of(&self.document)
    }

    /// Combien d'objets pour une raison, dans tout le fichier.
    pub fn count(&self, reason: Reason) -> usize {
        let pages = self.pages.iter().map(|page| &page.report);
        let shared = self.shared.iter().map(|shared| &shared.report);
        let reports = pages.chain(shared).chain([&self.apart]);
        reports.map(|report| report.count(reason)).sum()
    }

    /// Chaque page comme un schéma à part, avec son compte rendu : pour les essais qui n'en regardent qu'une.
    #[cfg(test)]
    pub(crate) fn split(&self) -> Vec<OnePage> {
        let pages = self.pages.iter().enumerate();
        let pages = pages.map(|(rank, page)| OnePage {
            name: page.name.clone(),
            document: Arc::unwrap_or_clone(self.document.on_page(rank)),
            report: page.report.clone(),
        });
        pages.collect()
    }
}

/// Une page vue comme un schéma.
#[cfg(test)]
#[derive(Clone, Debug)]
pub(crate) struct OnePage {
    pub name: String,
    pub document: Document,
    pub report: Report,
}

/// Une page du schéma.
#[derive(Clone, Debug)]
pub struct Page {
    /// Son nom, « Page 2 » si le fichier n'en donne pas.
    pub name: String,
    /// Ce qui en est repris, et ce qui ne l'est pas.
    pub report: Report,
    /// Les VLAN que cette page nomme, comme elle les nomme : voir [`Joined`]. Vide si le fichier les donne pour toutes.
    pub vlans: Vec<Vlan>,
    /// Les numéros dont elle se sert, si le fichier donne les VLAN pour toutes : ceux que dit un de ses équipements, même là où le schéma
    /// ne les porte pas. Sinon, aucun.
    pub uses: Numbers,
}

/// Le compte rendu d'objets qui sont tous sur les mêmes pages, plus d'une.
#[derive(Clone, Debug)]
pub struct Shared {
    /// Leurs pages, par leurs rangs, dans l'ordre.
    pub pages: Vec<usize>,
    /// Ce qui en est repris à peu près, ou laissé.
    pub report: Report,
}

/// Où en est la lecture. Une page longue redonne le même.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Progress {
    /// La page en cours, à partir de 1.
    pub page: usize,
    /// Combien il y en a.
    pub pages: usize,
    /// Son nom.
    pub name: String,
    /// Les formes et les traits des pages d'avant.
    pub shapes: usize,
}

/// Pourquoi un fichier est refusé.
#[derive(Clone, Debug, PartialEq)]
pub enum ImportError {
    /// Plus de [`MAX_BYTES`].
    TooLarge,
    /// Le XML ne se lit pas.
    Unreadable {
        /// La page, à partir de 1, si la faute est dans une page compressée.
        page: Option<usize>,
        /// Ligne, à partir de 1.
        line: usize,
        /// Colonne, à partir de 1.
        column: usize,
        /// La sorte d'erreur, en anglais, pour un journal. Jamais un mot du fichier.
        detail: String,
    },
    /// Du XML ou du texte, mais pas un dessin de draw.io.
    NotADrawing,
    /// Une bibliothèque de formes de draw.io, pas un dessin.
    Library,
    /// Trop d'équipements ou de câbles, toutes pages réunies.
    TooMany(Counted),
    /// Une définition de type de document : elle peut en cacher d'autres, ou appeler un autre fichier.
    Doctype,
    /// Trop d'éléments, trop imbriqués, ou un attribut démesuré.
    TooComplex,
    /// Plus de [`MAX_PAGES`] pages.
    TooManyPages(usize),
    /// Cette page, à partir de 1, ne se décompresse pas ou n'est pas un dessin.
    BrokenPage(usize),
    /// Une fois décompressées, les pages prennent trop de place.
    TooMuchUnpacked,
    /// Arrêté par l'utilisateur.
    Stopped,
    /// Le schéma ne tient pas dans les bornes d'un document.
    Model(ModelError),
}

impl ImportError {
    /// Code stable, à traduire par l'interface. Le même que pour kyfRev quand la cause est la même.
    pub fn code(&self) -> &'static str {
        match self {
            Self::TooLarge => "XCH-001",
            Self::Unreadable { .. } => "XCH-002",
            Self::NotADrawing => "XCH-003",
            Self::TooMany(_) => "XCH-005",
            Self::Doctype => "XCH-007",
            Self::TooComplex => "XCH-008",
            Self::TooManyPages(_) => "XCH-009",
            Self::BrokenPage(_) => "XCH-010",
            Self::TooMuchUnpacked => "XCH-011",
            Self::Library => "XCH-012",
            Self::Stopped => "XCH-013",
            Self::Model(error) => error.code(),
        }
    }
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let code = self.code();
        match self {
            Self::TooLarge => write!(f, "{code} : fichier de plus de {} Mo", MAX_BYTES / 1024 / 1024),
            Self::Unreadable {
                page,
                line,
                column,
                detail,
            } => {
                write!(f, "{code} : fichier illisible, ")?;
                if let Some(page) = page {
                    write!(f, "page {page}, ")?;
                }
                write!(f, "ligne {line}, colonne {column} ({detail})")
            }
            Self::NotADrawing => write!(f, "{code} : ce n'est pas un dessin de draw.io"),
            Self::Library => write!(f, "{code} : une bibliothèque de formes, pas un dessin"),
            Self::TooMany(counted) => write!(f, "{code} : plus de {} {counted}", counted.most()),
            Self::Doctype => write!(f, "{code} : fichier avec une définition de document (DTD)"),
            Self::TooComplex => write!(f, "{code} : fichier trop complexe"),
            Self::TooManyPages(count) => write!(f, "{code} : {count} pages, plus que {MAX_PAGES}"),
            Self::BrokenPage(page) => write!(f, "{code} : page {page} abîmée"),
            Self::TooMuchUnpacked => write!(f, "{code} : fichier trop gros une fois décompressé"),
            Self::Stopped => write!(f, "{code} : lecture arrêtée"),
            Self::Model(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for ImportError {}

/// Lit un fichier draw.io.
///
/// # Errors
/// Un fichier trop gros, illisible, piégé, ou qui n'est pas un dessin de draw.io ; ou dont aucune page ne se lit.
pub fn read(bytes: &[u8]) -> Result<Import, ImportError> {
    read_with(bytes, |_| true)
}

/// Lit un fichier draw.io. `watch` est appelé avant chaque page, puis pendant celles qui demandent beaucoup de
/// comparaisons ; s'il rend faux, la lecture s'arrête.
///
/// # Errors
/// Les mêmes que [`read`], et [`ImportError::Stopped`].
pub fn read_with(bytes: &[u8], mut watch: impl FnMut(&Progress) -> bool) -> Result<Import, ImportError> {
    if bytes.len() > MAX_BYTES {
        return Err(ImportError::TooLarge);
    }
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let text = std::str::from_utf8(bytes).map_err(|_| ImportError::NotADrawing)?;
    if !text.trim_start().starts_with('<') {
        return Err(ImportError::NotADrawing);
    }
    let mut budget = Budget::default();
    let file = budget.parse(text, None)?;
    let root = file.root_element();
    let sheets: Vec<_> = match root.tag_name().name() {
        "mxGraphModel" => vec![root],
        "mxfile" => {
            let pages = root.children().filter(|node| node.has_tag_name("diagram"));
            pages.collect()
        }
        "mxlibrary" => return Err(ImportError::Library),
        _ => return Err(ImportError::NotADrawing),
    };
    if sheets.is_empty() {
        return Err(ImportError::NotADrawing);
    }
    if sheets.len() > MAX_PAGES {
        return Err(ImportError::TooManyPages(sheets.len()));
    }

    let mut left = page::Left::default();
    let mut all = Gathered::default();
    let mut shapes = 0;
    for (rank, sheet) in sheets.iter().enumerate() {
        let number = rank + 1;
        let (name, _) = shorten(sheet.attribute("name").unwrap_or_default(), MAX_PAGE_NAME);
        let name = if name.is_empty() {
            format!("Page {number}")
        } else {
            name
        };
        let progress = Progress {
            page: number,
            pages: sheets.len(),
            name,
            shapes,
        };
        if !watch(&progress) {
            return Err(ImportError::Stopped);
        }
        let mut watch = || watch(&progress);
        match read_page(
            *sheet,
            number,
            &progress.name,
            &mut budget,
            &mut left,
            &mut shapes,
            &mut watch,
        ) {
            Ok(page) => all.add(number, page),
            Err(error) => all.skip(progress.name.clone(), error)?,
        }
    }
    all.finish(Report::default())
}

/// Lit une page, en clair ou compressée.
fn read_page(
    sheet: roxmltree::Node,
    number: usize,
    name: &str,
    budget: &mut Budget,
    left: &mut page::Left,
    shapes: &mut usize,
    watch: &mut dyn FnMut() -> bool,
) -> Result<page::Read, ImportError> {
    let is_model = |node: &roxmltree::Node| node.has_tag_name("mxGraphModel");
    let name = name.to_owned();
    let own = if is_model(&sheet) {
        Some(sheet)
    } else {
        sheet.children().find(is_model)
    };
    if let Some(model) = own {
        return page::read(model, number, name, left, shapes, watch);
    }
    // Le texte peut être coupé en morceaux par un commentaire.
    let texts = sheet.children().filter(|node| node.is_text());
    let packed: String = texts.filter_map(|node| node.text()).collect();
    let xml = if packed.trim().is_empty() {
        // Une page jamais touchée.
        "<mxGraphModel><root/></mxGraphModel>".to_owned()
    } else {
        budget.unpack(&packed, number)?
    };
    let inner = budget.parse(&xml, Some(number))?;
    let model = Some(inner.root_element()).filter(is_model);
    let model = model.ok_or(ImportError::BrokenPage(number))?;
    page::read(model, number, name, left, shapes, watch)
}

/// Les cellules d'une page.
fn cells<'a>(model: roxmltree::Node<'a, '_>) -> Option<Cells<'a>> {
    let root = model.children().find(|node| node.has_tag_name("root"))?;
    Some(Cells::read(root))
}

#[cfg(test)]
mod tests;
