//! GARDE, à retirer avec l'écran des pages (lot V1 du plan).
//!
//! Le fichier sait dire plusieurs pages, l'écran non. Un tel schéma s'ouvre donc en lecture seule, sur sa première page : dessinées
//! ensemble, elles se couvriraient, et un changement fait ici porterait sur un schéma que l'on ne voit pas en entier. Le fichier ne se
//! réécrit jamais ; une copie le reprend à l'octet.
//!
//! Pour la retirer : ce module, puis tout ce qui porte le mot GARDE, et les variantes `NotYet` de `Access` et de `Lock`.

use kyf_format::{Access, NotYet, Opened};
use std::sync::Arc;

/// Ce que ce programme sait montrer d'un fichier, et s'il peut le modifier.
pub fn only_shown(mut opened: Opened) -> Opened {
    if opened.document.page_count() > 1 {
        opened.document = Arc::unwrap_or_clone(Arc::new(opened.document).on_page(0));
        // Un fichier déjà en lecture seule garde sa raison.
        if opened.access == Access::Write {
            opened.access = Access::NotYet(NotYet::Pages);
            opened.kept.lock();
        }
    }
    opened
}

/// La raison, dans le bandeau.
pub fn banner(why: NotYet) -> &'static str {
    match why {
        NotYet::Pages => {
            "Ce schéma a plusieurs pages. Cette version ne montre que la première, et ne la modifie pas encore."
        }
    }
}

/// Ce qui manque à un export.
pub fn left_out(why: NotYet) -> &'static str {
    match why {
        NotYet::Pages => "seule la première page est reprise",
    }
}
