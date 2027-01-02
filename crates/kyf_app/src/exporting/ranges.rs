//! L'adressage en tableau (planche 2R) : une ligne par adresse prise, toutes pages confondues, et une par plage qui n'en a pas à elle.
//!
//! Le calcul se fait sur le vrai schéma : une fois les adresses masquées, il n'y aurait plus de plage à trouver. Chaque valeur passe ensuite
//! par le même masque que le reste. Les noms viennent du schéma déjà masqué.

use super::mask::{Hidden, Mask, Reading};
use super::table::Table;
use super::{Unmade, going, texts};
use crate::addressing::{Addressing, Row, Source};
use kyf_exchange::to_drawio::Place;
use kyf_model::Document;
use std::collections::HashSet;
use std::sync::Arc;

/// Les titres des colonnes.
const HEAD: [&str; 8] = [
    "VLAN",
    "Nom",
    "Plage",
    "Passerelle",
    "Adresse",
    "Équipement",
    "Port",
    "Page",
];
/// Celles qui ne sont que des adresses.
const ADDRESSES: [usize; 3] = [2, 3, 4];
/// Celle de l'adresse prise, et celle de qui l'a.
const ADDRESS: usize = 4;
const DEVICE: usize = 5;

/// Le tableau, et ce qu'il laisse lire.
pub(super) struct Ranges {
    pub table: Table,
    /// Combien d'équipements y ont leur nom.
    pub names: usize,
    /// Combien d'adresses il montre, ou montrerait.
    pub addresses: usize,
    pub places: HashSet<Place>,
    /// Vrai s'il dit un numéro de VLAN.
    pub has_numbers: bool,
    /// Ce qui n'y est pas.
    pub changes: Vec<String>,
}

/// Le tableau de ce schéma. `masked` : le même, déjà masqué.
pub(super) fn list(
    original: &Arc<Document>,
    masked: &Document,
    hidden: Hidden,
    (mask, probe): (&mut Mask, &mut Mask),
    stops: &dyn Fn() -> bool,
) -> Result<Ranges, Unmade> {
    let own = Addressing::new(original);
    going(stops)?;
    mask.reads(Reading::Told);
    let mut rows = own.rows(masked);
    for row in &mut rows {
        going(stops)?;
        for column in ADDRESSES {
            row[column] = mask.text(&row[column]);
        }
    }
    // Ce qui reste à lire se relève dans les vrais textes, et chacun une seule fois : un VLAN a des centaines d'adresses.
    mask.forget();
    let shown = own.rows(original);
    let mut seen: HashSet<(usize, &str)> = HashSet::new();
    let mut addresses = 0;
    for row in &shown {
        going(stops)?;
        let cells = row.iter().enumerate().skip(1);
        for (column, text) in cells.filter(|(_, text)| !text.is_empty()) {
            if !seen.insert((column, text)) {
                continue;
            }
            let is_address = ADDRESSES.contains(&column);
            addresses += usize::from(column == ADDRESS || !is_address && probe.has_address(text));
            if !is_address && !(column == DEVICE && hidden.names) {
                mask.text(text);
            }
        }
    }
    let says = |column: usize| seen.iter().any(|(own, _)| *own == column);
    let has_pages = original.pages().iter().any(|page| !page.name.trim().is_empty());
    let places = [
        (says(1), Place::VlanName),
        (says(6), Place::PortName),
        (says(7) && has_pages, Place::PageName),
    ];
    let listed: HashSet<usize> = own.devices().collect();
    let bare = shown.iter().filter(|row| row[ADDRESS].is_empty()).count();
    // Mal écrite, une adresse a quand même sa ligne. Une passerelle n'en aurait pas.
    let lost = own.uncounted.iter();
    let lost = lost.filter(|one| !one.is_held && !matches!(one.source, Source::Gateway { .. }));
    let changes = texts::ranges(original.devices().len() - listed.len(), lost.count(), bare);
    let has_numbers = shown.iter().any(|row: &Row| !row[0].is_empty());
    Ok(Ranges {
        places: places
            .into_iter()
            .filter(|(is, _)| *is)
            .map(|(_, place)| place)
            .collect(),
        table: Table {
            head: &HEAD,
            rows: rows.into_iter().map(Vec::from).collect(),
        },
        names: listed.len(),
        addresses,
        has_numbers,
        changes,
    })
}

#[cfg(test)]
mod tests;
