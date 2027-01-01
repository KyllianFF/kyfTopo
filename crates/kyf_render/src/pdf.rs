//! Des feuilles au PDF.
//!
//! Chaque feuille est le SVG que l'aperçu dessine, lu par la même bibliothèque que le PNG : rien ne se dessine une seconde fois. Ses
//! traits restent des traits et ses textes des textes, que l'on cherche et que l'on copie. Un dessin du catalogue ne s'écrit qu'une fois.
//!
//! Le fichier ne dit que ce qui se voit, son titre et son auteur : ni date, ni programme, ni compte, ni chemin. Il n'a ni script, ni
//! lien, ni action, ni pièce jointe. Les mêmes feuilles donnent les mêmes octets.

mod font;
mod ink;
mod objects;

#[cfg(test)]
pub(crate) mod reader;
#[cfg(test)]
mod tests;

use crate::RenderError;
use crate::sheet::{POINT, Sheet};
use crate::svg::seen;
use ink::Press;
use objects::{File, Number, utf16};

/// Ce que le PDF dit de lui-même. Vide : rien.
#[derive(Clone, Copy, Debug, Default)]
pub struct About<'a> {
    /// Son titre.
    pub title: &'a str,
    /// Qui l'a fait.
    pub author: &'a str,
}

/// Écrit ces feuilles, une par page et dans cet ordre. `stops` est demandé entre deux dessins : vrai arrête tout.
///
/// # Errors
/// [`RenderError::Stopped`] ; [`RenderError::Unknown`] pour un dessin que l'on ne sait pas encore écrire ; le reste serait un défaut du
/// programme.
pub fn pdf(sheets: &[Sheet], about: About<'_>, stops: &dyn Fn() -> bool) -> Result<Vec<u8>, RenderError> {
    let mut file = File::new(stops);
    let (root, tree) = (file.reserve(), file.reserve());
    let mut press = Press::default();
    let mut pages = Vec::with_capacity(sheets.len());
    for sheet in sheets {
        file.going()?;
        let (width, height) = sheet.size();
        let (wide, tall) = (width * POINT, height * POINT);
        let page = press.page(&mut file, &sheet.trees(stops)?, tall)?;
        let content = file.stream("", &page.bytes)?;
        let media = format!("[0 0 {} {}]", Number(wide), Number(tall));
        let resources = press.resources(&page);
        pages.push(file.add(format!(
            "<</Type/Page/Parent {tree} 0 R/MediaBox{media}/Resources{resources}/Contents {content} 0 R>>"
        )));
    }
    press.finish(&mut file)?;
    let kids: String = pages.iter().map(|page| format!("{page} 0 R ")).collect();
    file.set(
        tree,
        format!("<</Type/Pages/Count {}/Kids[{}]>>", pages.len(), kids.trim_end()),
    );
    file.set(root, format!("<</Type/Catalog/Pages {tree} 0 R>>"));
    let said = [("Title", about.title), ("Author", about.author)];
    // Les mêmes signes que sur la feuille : rien de caché, rien qui retourne un texte.
    let said = said.map(|(key, text)| (key, seen(text).collect::<String>()));
    let said: String = said
        .iter()
        .map(|(key, text)| (key, text.trim()))
        .filter(|(_, text)| !text.is_empty())
        .map(|(key, text)| format!("/{key}<{}>", utf16(text, true)))
        .collect();
    let info = (!said.is_empty()).then(|| file.add(format!("<<{said}>>")));
    Ok(file.finish(root, info))
}
