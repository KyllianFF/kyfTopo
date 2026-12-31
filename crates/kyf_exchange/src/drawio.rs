//! Lire un fichier draw.io : `.drawio` ou `.xml`, pages en clair ou compressées.
//!
//! Chaque page devient un schéma à part : un document n'en a qu'une. Sont repris les équipements (type, nom, place, taille, adresse), et
//! les câbles entre deux d'entre eux (forme, coudes, support, débit), avec leurs ports et leurs VLAN quand le texte les dit sans doute.
//! Tout le reste est dans un [`Report`]. Un câble sans équipement à chaque bout est compté, jamais complété.
//!
//! Le fichier n'est pas fiable. Il se lit en mémoire, sans rien ouvrir d'autre : ni image, ni lien, ni entité, ni page voisine.

// Un dessin de Visio, une fois ses formes placées, se lit de la même façon.
pub(crate) mod cells;
pub(crate) mod page;
mod report;
pub(crate) mod shapes;
pub(crate) mod text;
pub(crate) mod xml;

pub use cells::Area;
pub use report::{Detailed, Item, Level, MAX_ITEMS, Note, Reason, Report, Taken, UnsureShape};

use cells::Cells;
use kyf_model::{Counted, Document, ModelError, shorten};
use std::fmt;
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
    /// Ses pages, dans l'ordre du fichier. Une page vide y est aussi.
    pub pages: Vec<Page>,
    /// Ce qui reste dans le fichier sans être à une page.
    pub apart: Report,
}

impl Import {
    /// Ce qui est repris, toutes pages réunies.
    pub fn taken(&self) -> Taken {
        let mut all = Taken::default();
        for page in &self.pages {
            let own = page.report.taken;
            all.devices += own.devices;
            all.links += own.links;
            all.ports += own.ports;
            all.addresses += own.addresses;
            all.port_vlans += own.port_vlans;
            all.vlans += own.vlans;
        }
        all
    }

    /// Combien d'objets pour une raison, dans tout le fichier.
    pub fn count(&self, reason: Reason) -> usize {
        let pages = self.pages.iter().map(|page| page.report.count(reason));
        pages.sum::<usize>() + self.apart.count(reason)
    }
}

/// Une page, devenue un schéma. Un identifiant ne sert qu'une fois dans tout le fichier : deux pages peuvent se réunir.
#[derive(Clone, Debug)]
pub struct Page {
    /// Son nom, « Page 2 » si le fichier n'en donne pas.
    pub name: String,
    /// Son schéma.
    pub document: Document,
    /// Ce qui en est repris, et ce qui ne l'est pas.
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
/// Un fichier trop gros, illisible, abîmé, piégé, ou qui n'est pas un dessin de draw.io.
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
    let mut pages = Vec::with_capacity(sheets.len());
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
        let name = progress.name.clone();
        let mut watch = || watch(&progress);
        let is_model = |node: &roxmltree::Node| node.has_tag_name("mxGraphModel");
        let own = if is_model(sheet) {
            Some(*sheet)
        } else {
            sheet.children().find(is_model)
        };
        let page = match own {
            Some(model) => page::read(model, number, name, &mut left, &mut shapes, &mut watch)?,
            None => {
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
                page::read(model, number, name, &mut left, &mut shapes, &mut watch)?
            }
        };
        pages.push(page);
    }
    Ok(Import {
        pages,
        apart: Report::default(),
    })
}

/// Les cellules d'une page.
fn cells<'a>(model: roxmltree::Node<'a, '_>) -> Option<Cells<'a>> {
    let root = model.children().find(|node| node.has_tag_name("root"))?;
    Some(Cells::read(root))
}

#[cfg(test)]
mod tests;
