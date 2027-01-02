//! Un dessin draw.io ou Visio, avec les pages choisies.
//!
//! Un schéma d'une page s'écrit seul, sous son titre. Dès qu'il en a deux, chaque page porte son nom, et un renvoi mène à la sienne.

use super::{Format, Unmade, Wish, going};
use crate::files::Saving;
use crate::session::relations::Relations;
use kyf_exchange::to_drawio::{self, Look, Options, Place, Report, Sheet, WriteError};
use kyf_exchange::to_visio;
use kyf_layout::Layout;
use kyf_model::{Document, ObjectId, Relation};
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
    /// Combien de relations du schéma n'y sont pas.
    pub unseen: usize,
    /// La page que montre l'aperçu.
    pub page: usize,
}

/// Les pages qui restent, dans l'ordre.
pub(super) fn chosen(document: &Document, apart: &BTreeSet<usize>) -> Vec<usize> {
    let all = 0..document.page_count();
    all.filter(|page| !apart.contains(page)).collect()
}

/// Cette page, avec les relations que l'écran y montre : toutes, ou aucune. Il n'en montre aucune quand on suit un VLAN. Une sorte que cette version ne connaît pas n'y est pas : rien
/// dans un dessin ne dirait ce qu'elle est.
fn related(saving: &Saving, wish: &Wish, page: Arc<Document>) -> Result<Arc<Document>, Unmade> {
    let all = page.relations();
    // Demandées pour ce dessin, elles y sont : lui ne suit pas de VLAN.
    let follows = wish.following.is_some() && wish.relations != Some(Relations::All);
    let is_shown = !follows && Relations::of(saving.relations, all.len()) == Relations::All;
    let is_seen = |own: &Relation| is_shown && saving.kept.unknown_relation(&own.id).is_empty();
    if all.iter().all(is_seen) {
        return Ok(page);
    }
    let kept = all.iter().filter(|own| is_seen(own)).cloned().collect();
    let page = (*page).clone().with_relations(kept).map_err(Unmade::Model)?;
    Ok(Arc::new(page))
}

/// Vrai si l'écran cache des relations de ce que l'on exporte, et que ce fichier peut les montrer.
pub(super) fn can_show(saving: &Saving, wish: &Wish, whole: &Arc<Document>) -> bool {
    let is_drawing = matches!(wish.format, Format::DrawIo | Format::Visio);
    let has_plan = is_drawing || wish.format == Format::Pdf || wish.format.is_picture();
    if !has_plan || wish.relations == Some(Relations::All) {
        return false;
    }
    if wish.following.is_some() {
        // Une image et un PDF suivent ce VLAN : tant qu'ils le suivent, aucune relation n'y est.
        return is_drawing;
    }
    let pages = if wish.format.is_picture() {
        vec![saving.page]
    } else {
        chosen(whole, &wish.sheets.apart)
    };
    pages.into_iter().any(|page| {
        let number = whole.on_page(page).relations().len();
        number > 0 && Relations::of(saving.relations, number) != Relations::All
    })
}

/// Combien de relations ne se dessinent sur aucune de ces pages.
fn unseen<'a>(whole: &Document, pages: impl Iterator<Item = &'a Arc<Document>>) -> usize {
    let drawn = pages.flat_map(|page| page.relations());
    let drawn: HashSet<&ObjectId> = drawn.filter(|own| own.a != own.b).map(|own| &own.id).collect();
    let all = whole.relations().iter();
    all.filter(|own| !drawn.contains(&own.id)).count()
}

/// Écrit ces pages : voir [`draw_all`]. Trop gros à cause de ses relations, le dessin se refuse en le disant.
pub(super) fn draw(
    saving: &Saving,
    documents: (&Arc<Document>, &Arc<Document>),
    wish: &Wish,
    stops: &dyn Fn() -> bool,
) -> Result<Drawn, Unmade> {
    let done = draw_all(saving, documents, wish, stops);
    let Err(Unmade::TooLarge(format, _)) = done else {
        return done;
    };
    let (whole, _) = documents;
    let mut shown = HashSet::new();
    for page in chosen(whole, &wish.sheets.apart) {
        let page = related(saving, wish, whole.on_page(page))?;
        shown.extend(page.relations().iter().map(|own| own.id.clone()));
    }
    if shown.is_empty() {
        return done;
    }
    let bare = Wish {
        relations: Some(Relations::Hidden),
        ..wish.clone()
    };
    let without = Saving {
        relations: bare.relations,
        ..saving.clone()
    };
    match draw_all(&without, documents, &bare, stops) {
        Ok(_) => Err(Unmade::TooManyRelations(format, shown.len())),
        Err(Unmade::Stopped) => Err(Unmade::Stopped),
        Err(_) => done,
    }
}

/// Écrit ces pages. `whole` : le schéma, sans ce qui n'est que sur les pages laissées. `entire` : le même, déjà masqué.
fn draw_all(
    saving: &Saving,
    (whole, entire): (&Arc<Document>, &Arc<Document>),
    wish: &Wish,
    stops: &dyn Fn() -> bool,
) -> Result<Drawn, Unmade> {
    let (format, apart) = (wish.format, &wish.sheets.apart);
    let Options { theme, legend, .. } = Options::default();
    let pages = chosen(whole, apart);
    let refused = |error| match error {
        WriteError::TooLarge => Unmade::TooLarge(format, pages.len()),
        error => Unmade::Write(error),
    };
    let (Some(first), true) = (pages.first(), whole.page_count() > 1) else {
        let document = related(saving, wish, entire.on_page(saving.page))?;
        let layout = kyf_layout::layout_after(&document, &saving.memory);
        let options = Options::default();
        let (bytes, report) = if format == Format::DrawIo {
            let export = to_drawio::write(&document, &layout, &options).map_err(refused)?;
            (export.text.into_bytes(), export.report)
        } else {
            let export = to_visio::write(&document, &layout, &options).map_err(refused)?;
            (export.bytes, export.report)
        };
        let before = related(saving, wish, whole.on_page(saving.page))?;
        let unseen = unseen(whole, [&before].into_iter());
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
            unseen,
            page: saving.page,
        });
    };
    let (mut leaves, mut masked) = (Vec::new(), Vec::new());
    for page in &pages {
        going(stops)?;
        let document = related(saving, wish, entire.on_page(*page))?;
        let layout = kyf_layout::layout_after(&document, &saving.drawing(*page));
        leaves.push(Leaf {
            before: related(saving, wish, whole.on_page(*page))?,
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
        unseen: unseen(whole, leaves.iter().map(|leaf| &leaf.before)),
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
