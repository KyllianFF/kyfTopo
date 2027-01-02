//! Les zones, les notes et les relations, tant qu'aucun écran ne les montre (lots V2 et V3 du plan).
//!
//! Une zone ou une note ne gêne pas ce que l'on fait à côté : le fichier se modifie, et elles y demeurent. Une relation, elle, part avec ses
//! équipements : les commandes savent le faire, mais rien à l'écran ne dirait ce qui s'en va. GARDE : un schéma qui en a s'ouvre donc en
//! lecture seule, jusqu'à ce que l'écran les montre.
//! Il restera alors à retirer `only_shown`, `unseen` et `NotYet::Relations`.

use kyf_format::{Access, NotYet, Opened};
use kyf_model::Document;
use std::sync::Arc;

/// Ce fichier, en lecture seule s'il a des relations.
pub fn only_shown(mut opened: Opened) -> Opened {
    // Un fichier déjà en lecture seule garde sa raison.
    if !opened.document.relations().is_empty() && opened.access == Access::Write {
        opened.access = Access::NotYet(NotYet::Relations);
        opened.kept.lock();
    }
    opened
}

/// Ce que l'on ne voit pas, dans le bandeau d'un fichier en lecture seule.
pub fn unseen(document: &Document) -> Option<String> {
    let has = !document.relations().is_empty();
    has.then(|| "Les relations entre équipements ne se montrent pas.".to_owned())
}

/// Ce qui manque à un dessin de ces pages.
pub fn left_out(pages: &[Arc<Document>]) -> Option<String> {
    let has = |has: fn(&Document) -> bool| pages.iter().any(|page| has(page));
    let all = [
        (has(|page| !page.areas().is_empty()), "zones"),
        (has(|page| !page.notes().is_empty()), "notes"),
        (
            has(|page| !page.relations().is_empty()),
            "relations entre équipements",
        ),
    ];
    let all: Vec<&str> = all
        .iter()
        .filter(|(has, _)| *has)
        .map(|(_, name)| *name)
        .collect();
    let (last, first) = all.split_last()?;
    Some(if first.is_empty() {
        format!("les {last} n'y sont pas")
    } else {
        format!("les {} et les {last} n'y sont pas", first.join(", les "))
    })
}
