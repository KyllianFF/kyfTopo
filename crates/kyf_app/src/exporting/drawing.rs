//! Un dessin draw.io ou Visio, avec les pages choisies.
//!
//! Un schéma d'une page s'écrit seul, sous son titre. Dès qu'il en a deux, chaque page porte son nom, et un renvoi mène à la sienne.

use super::{Format, Unmade, going};
use crate::files::Saving;
use kyf_exchange::to_drawio::{self, Look, Options, Place, Report, Sheet, WriteError};
use kyf_exchange::to_visio;
use kyf_layout::Layout;
use kyf_model::{Document, ObjectId};
use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

/// Une page du dessin.
struct Leaf {
    /// Telle qu'elle est, avant tout masque.
    before: Arc<Document>,
    /// Son nom à l'écran, avant tout masque.
    name: String,
    /// Vide pour un schéma d'une page : il s'écrit sous son titre, et rien n'y mène.
    id: ObjectId,
    /// Le tracé écrit, celui de la copie masquée.
    layout: Layout,
}

/// Un dessin écrit, et de quoi dire ce qu'il montre.
pub(super) struct Drawn {
    pub bytes: Vec<u8>,
    pub report: Report,
    leaves: Vec<Leaf>,
    /// Ce qui s'y perd se cherche là, une fois chacun.
    pub sources: Vec<Arc<Document>>,
    /// La page que montre l'aperçu.
    pub page: usize,
}

/// Les pages qui restent, dans l'ordre.
pub(super) fn chosen(document: &Document, apart: &BTreeSet<usize>) -> Vec<usize> {
    let all = 0..document.page_count();
    all.filter(|page| !apart.contains(page)).collect()
}

/// Écrit ces pages. `whole` : le schéma, sans ce qui n'est que sur les pages laissées. `entire` : le même, déjà masqué.
pub(super) fn draw(
    saving: &Saving,
    (whole, entire): (&Arc<Document>, &Arc<Document>),
    (format, apart): (Format, &BTreeSet<usize>),
    stops: &dyn Fn() -> bool,
) -> Result<Drawn, Unmade> {
    let Options { theme, legend, .. } = Options::default();
    let pages = chosen(whole, apart);
    let refused = |error| match error {
        WriteError::TooLarge => Unmade::TooLarge(format, pages.len()),
        error => Unmade::Write(error),
    };
    let (Some(first), true) = (pages.first(), whole.page_count() > 1) else {
        let document = entire.on_page(saving.page);
        let layout = kyf_layout::layout_after(&document, &saving.memory);
        let options = Options::default();
        let (bytes, report) = if format == Format::DrawIo {
            let export = to_drawio::write(&document, &layout, &options).map_err(refused)?;
            (export.text.into_bytes(), export.report)
        } else {
            let export = to_visio::write(&document, &layout, &options).map_err(refused)?;
            (export.bytes, export.report)
        };
        let before = whole.on_page(saving.page);
        let leaf = Leaf {
            before: Arc::clone(&before),
            name: String::new(),
            id: ObjectId::new(""),
            layout,
        };
        return Ok(Drawn {
            bytes,
            report,
            leaves: vec![leaf],
            sources: vec![before],
            page: saving.page,
        });
    };
    let (mut leaves, mut masked) = (Vec::new(), Vec::new());
    for page in &pages {
        going(stops)?;
        let document = entire.on_page(*page);
        let layout = kyf_layout::layout_after(&document, &saving.drawing(*page));
        leaves.push(Leaf {
            before: whole.on_page(*page),
            name: kyf_edit::page_name(whole, *page),
            id: whole.pages()[*page].id.clone(),
            layout,
        });
        masked.push((document, kyf_edit::page_name(entire, *page)));
    }
    going(stops)?;
    let sheets = leaves.iter().zip(&masked);
    let sheets = sheets.map(|(leaf, (document, name))| Sheet {
        document,
        layout: &leaf.layout,
        id: &leaf.id,
        name,
    });
    let sheets: Vec<Sheet> = sheets.collect();
    let look = Look { theme, legend };
    let (bytes, report) = if format == Format::DrawIo {
        let export = to_drawio::write_pages(&sheets, look).map_err(refused)?;
        (export.text.into_bytes(), export.report)
    } else {
        let export = to_visio::write_pages(&sheets, look).map_err(refused)?;
        (export.bytes, export.report)
    };
    let sources = if pages.len() == whole.page_count() {
        vec![Arc::clone(whole)]
    } else {
        leaves.iter().map(|leaf| Arc::clone(&leaf.before)).collect()
    };
    let page = if pages.contains(&saving.page) {
        saving.page
    } else {
        *first
    };
    Ok(Drawn {
        bytes,
        report,
        leaves,
        sources,
        page,
    })
}

impl Drawn {
    /// Les textes que ce dessin écrit, tels qu'ils étaient avant tout masque.
    pub fn texts(&self) -> Vec<(Place, &str)> {
        let options = Options::default();
        if let [only] = &self.leaves[..]
            && only.id.as_str().is_empty()
        {
            return to_drawio::texts(&only.before, &only.layout, &options);
        }
        let sheets = self.leaves.iter().map(|leaf| Sheet {
            document: &leaf.before,
            layout: &leaf.layout,
            id: &leaf.id,
            name: &leaf.name,
        });
        let look = Look {
            theme: options.theme,
            legend: options.legend,
        };
        to_drawio::texts_of(&sheets.collect::<Vec<_>>(), look)
    }

    /// Combien d'agrégats de ces pages répondent à ceci.
    pub fn count_aggregates(&self, has: impl Fn(&ObjectId) -> bool) -> usize {
        let groups = self.sources.iter().flat_map(|source| source.aggregates());
        let groups: HashSet<&ObjectId> = groups.map(|group| &group.id).collect();
        groups.into_iter().filter(|id| has(id)).count()
    }
}
