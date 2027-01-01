//! GARDE, à retirer avec l'écran des pages (lot V1 du plan).
//!
//! Le fichier sait dire plusieurs pages, l'écran non. Un tel schéma s'ouvre donc en lecture seule, sur sa première page : dessinées
//! ensemble, elles se couvriraient, et un changement fait ici porterait sur un schéma que l'on ne voit pas en entier. Le fichier ne se
//! réécrit jamais ; une copie le reprend à l'octet.
//!
//! Pour la retirer : ce module, puis tout ce qui porte le mot GARDE, et les variantes `NotYet` de `Access` et de `Lock`.

use kyf_format::{Access, NotYet, Opened};
use kyf_model::Document;
use std::sync::Arc;

/// Ce que ce programme sait montrer d'un fichier, et s'il peut le modifier ; puis le schéma entier, s'il en manque des pages.
pub fn only_shown(mut opened: Opened) -> (Opened, Option<Arc<Document>>) {
    if opened.document.page_count() < 2 {
        return (opened, None);
    }
    let whole = Arc::new(opened.document);
    opened.document = Arc::unwrap_or_clone(whole.on_page(0));
    // Un fichier déjà en lecture seule garde sa raison.
    if opened.access == Access::Write {
        opened.access = Access::NotYet(NotYet::Pages);
        opened.kept.lock();
    }
    (opened, Some(whole))
}

/// La raison, dans le bandeau.
pub fn banner(why: NotYet) -> &'static str {
    match why {
        NotYet::Pages | NotYet::Relations => {
            "Cette version de kyfTopo ne sait pas encore modifier un tel schéma."
        }
    }
}

/// Ce que l'on ne voit pas, dans le bandeau. Vaut aussi pour un fichier en lecture seule pour une autre raison.
pub fn unseen(whole: &Document) -> Option<String> {
    let count = whole.page_count();
    (count > 1).then(|| format!("Ce schéma a {count} pages : seule la première se montre."))
}

/// Ce qui manque à un export.
pub fn left_out(whole: &Document) -> String {
    format!("seule la première des {} pages est reprise", whole.page_count())
}
