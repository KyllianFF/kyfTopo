//! Les équipements en tableau : un fichier CSV, qu'un tableur français ouvre d'un double-clic.
//!
//! Une ligne par équipement, toutes pages confondues. Une cellule qui commence comme une formule serait calculée par le tableur, et un
//! schéma vient parfois d'ailleurs : elle est précédée d'une apostrophe. Un nombre ou un téléphone, lui, ne change pas.

use super::mask::{Hidden, Mask, Reading};
use super::{Unmade, going};
use crate::details::{criticality_name, status_name};
use kyf_model::{Device, Document, one_line};
use std::collections::BTreeSet;

/// Les titres des colonnes.
pub const HEAD: [&str; 18] = [
    "Nom",
    "Type",
    "Adresse",
    "Statut",
    "Fabricant",
    "Modèle",
    "Numéro de série",
    "Numéro d'inventaire",
    "Site",
    "Salle",
    "Baie",
    "Place dans la baie",
    "Nom d'hôte",
    "Rôle",
    "Criticité",
    "Fin de garantie",
    "Description",
    "Pages",
];
/// Les colonnes des numéros, que l'on masque à part.
const NUMBERS: [usize; 2] = [6, 7];
/// Celle d'une date, et celle où un numéro se remplace aussi.
const WARRANTY: usize = 15;
const DESCRIPTION: usize = 16;
/// Les chiffres qu'un tableur garde d'un nombre.
const PRECISE: usize = 15;
/// Ce par quoi commence une formule, même en pleine largeur.
const FORMULA: [char; 8] = ['=', '+', '-', '@', '＝', '＋', '－', '＠'];

/// Ce que liste un tableau.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Listing {
    /// Une ligne par équipement.
    #[default]
    Devices,
    /// Une ligne par adresse prise.
    Addresses,
}

/// Une ligne.
type Row = [String; HEAD.len()];

/// Le tableau prêt, tel qu'il sortira.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Table {
    /// Les titres de ses colonnes.
    pub head: &'static [&'static str],
    /// Ses lignes, sans celle des titres. Chacune a une cellule par colonne.
    pub rows: Vec<Vec<String>>,
}

/// Sans les textes : ils décrivent le réseau de quelqu'un.
impl std::fmt::Debug for Table {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Table({} lignes)", self.rows.len())
    }
}

/// Combien de numéros de série et d'inventaire ce tableau montre, ou montrerait.
pub(super) fn numbers(document: &Document) -> usize {
    let own = document
        .devices()
        .iter()
        .filter_map(|device| device.details.as_ref());
    own.flat_map(|own| [&own.serial, &own.asset_tag])
        .filter(|text| !text.trim().is_empty())
        .count()
}

impl Table {
    /// Le tableau de ce schéma, déjà masqué.
    pub(super) fn of(document: &Document) -> Self {
        let rows = document.devices().iter();
        Self {
            head: &HEAD,
            rows: rows.map(|device| row(document, device).into()).collect(),
        }
    }

    /// Les colonnes où un tableur changerait un numéro en l'ouvrant, puis vrai s'il en enlèverait des zéros, et vrai s'il en
    /// arrondirait. Le fichier, lui, les a entiers.
    pub(super) fn risky(&self) -> (Vec<&'static str>, [bool; 2]) {
        let mut kinds = [false; 2];
        let columns = self.head.iter().enumerate().filter(|(column, _)| {
            let mut is_risky = false;
            for own in self
                .rows
                .iter()
                .filter_map(|row| row.get(*column))
                .map(|text| loss(text))
            {
                is_risky |= own.contains(&true);
                kinds = [kinds[0] | own[0], kinds[1] | own[1]];
            }
            is_risky
        });
        (columns.map(|(_, name)| *name).collect(), kinds)
    }

    /// Le fichier. Sa marque dit au tableur que les accents sont en UTF-8.
    pub(super) fn bytes(&self) -> Vec<u8> {
        let mut out = String::from("\u{feff}");
        let head: Vec<String> = self.head.iter().map(|name| (*name).to_owned()).collect();
        for row in std::iter::once(&head).chain(&self.rows) {
            let cells: Vec<String> = row.iter().map(|text| cell(text)).collect();
            out.push_str(&cells.join(";"));
            out.push_str("\r\n");
        }
        out.into_bytes()
    }
}

fn row(document: &Document, device: &Device) -> Row {
    let empty = kyf_model::DeviceDetails::default();
    let own = device.details.as_deref().unwrap_or(&empty);
    // Un type inconnu se dit comme le fichier le dit : il n'a pas d'autre nom.
    let kind = kyf_catalog::find(&device.kind).map_or(&*device.kind, |kind| kind.name);
    // Dans l'ordre du schéma : le fichier les a dans celui où l'on y a montré l'équipement.
    let pages: BTreeSet<usize> = document.pages_of(device).collect();
    let pages = pages.iter().map(|page| kyf_edit::page_name(document, *page));
    let pages: Vec<String> = pages.collect();
    // Ce qui n'est pas dit laisse sa cellule vide.
    let criticality = own.criticality.map_or("", |_| criticality_name(own.criticality));
    [
        &*device.name,
        kind,
        device.shown_address().unwrap_or_default(),
        status_name(own.status),
        &own.vendor,
        &own.model,
        &own.serial,
        &own.asset_tag,
        &own.site,
        &own.room,
        &own.rack,
        &own.rack_unit,
        &own.hostname,
        &own.role,
        criticality,
        &own.warranty,
        &own.description,
        &pages.join(", "),
    ]
    .map(|text| text.trim().to_owned())
}

/// Un texte sans signe caché, précédé d'une apostrophe si un tableur le calculerait.
pub(crate) fn guarded(text: &str) -> String {
    // Un tableur coupe à sa façon le signe nul et les autres signes qui ne se voient pas.
    let clean: String = text
        .replace("\r\n", "\n")
        .chars()
        .map(|sign| if sign == '\r' { '\n' } else { sign })
        .filter(|sign| !sign.is_control() || matches!(sign, '\n' | '\t'))
        .collect();
    if is_formula(text) {
        format!("'{clean}")
    } else {
        clean
    }
}

/// Une cellule : sûre, et entre guillemets si elle contient ce qui sépare.
fn cell(text: &str) -> String {
    let safe = guarded(text);
    if safe.contains([';', '"', '\n', '\t', ',']) || safe.starts_with(' ') || safe.ends_with(' ') {
        format!("\"{}\"", safe.replace('"', "\"\""))
    } else {
        safe
    }
}

/// Ce qu'un tableur perd de ce nombre : ses zéros du début, puis ses chiffres au-delà de [`PRECISE`].
fn loss(text: &str) -> [bool; 2] {
    if text.is_empty() || !text.bytes().all(|sign| sign.is_ascii_digit()) {
        return [false; 2];
    }
    let rest = text.trim_start_matches('0');
    [text.len() > 1 && rest.len() < text.len(), rest.len() > PRECISE]
}

/// Vrai si un tableur calculerait cette cellule. « -40 », « +33 1 23 45 67 89 » et « - » n'ont rien à calculer.
fn is_formula(text: &str) -> bool {
    if text.starts_with(['\t', '\r', '\n']) {
        return true;
    }
    // Un signe qui ne se voit pas ne protège de rien : le tableur peut le retirer.
    let start = one_line(text);
    let Some(first) = start.chars().next().filter(|first| FORMULA.contains(first)) else {
        return false;
    };
    let rest = &start[first.len_utf8()..];
    let is_number = matches!(first, '+' | '-')
        && rest
            .chars()
            .all(|sign| sign.is_ascii_digit() || matches!(sign, ' ' | '\u{a0}' | '\u{202f}' | '.' | ','));
    !is_number
}

/// Relève ce que le tableau laisse lire : combien de noms, puis d'adresses. L'original ne sert qu'à cela.
pub(super) fn count(
    original: &Document,
    hidden: Hidden,
    hides_numbers: bool,
    (mask, probe): (&mut Mask, &mut Mask),
    stops: &dyn Fn() -> bool,
) -> Result<(usize, usize), Unmade> {
    let mut addresses = 0;
    let rows = Table::of(original).rows;
    for (own, device) in rows.iter().zip(original.devices()) {
        going(stops)?;
        // Un mot du programme ne trahit personne.
        let is_known = kyf_catalog::find(&device.kind).is_some();
        let is_ours = |column: usize| matches!(column, 3 | 14) || column == 1 && is_known;
        let cells = own.iter().enumerate();
        for (column, text) in cells.filter(|(column, text)| !text.is_empty() && !is_ours(*column)) {
            let is_address = column == 2;
            addresses += usize::from(is_address || probe.has_address(text));
            let is_whole = is_address && hidden.addresses
                || matches!(column, 0 | 12) && hidden.names
                || NUMBERS.contains(&column) && hides_numbers;
            if !is_whole {
                mask.reads(match column {
                    WARRANTY => Reading::Dated,
                    DESCRIPTION => Reading::Replaced,
                    _ => Reading::Told,
                });
                mask.text(text);
            }
        }
    }
    Ok((original.devices().len(), addresses))
}

#[cfg(test)]
mod tests;
