//! Les équipements en tableau : un fichier CSV, qu'un tableur français ouvre d'un double-clic.
//!
//! Une ligne par équipement, toutes pages confondues. Une cellule qui commence comme une formule serait calculée par le tableur, et un
//! schéma vient parfois d'ailleurs : elle est précédée d'une apostrophe. Un nombre ou un téléphone, lui, ne change pas.

use super::mask::{Hidden, Mask};
use kyf_model::{Criticality, Device, Document, Status};
use std::collections::HashMap;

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
/// Un numéro plus court se trouve dans trop de textes pour y être remplacé.
const SHORT: usize = 4;
/// Ce par quoi commence une formule, même en pleine largeur.
const FORMULA: [char; 8] = ['=', '+', '-', '@', '＝', '＋', '－', '＠'];

/// Une ligne.
pub type Row = [String; HEAD.len()];

/// Le tableau prêt, tel qu'il sortira.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Table {
    /// Ses lignes, sans celle des titres.
    pub rows: Vec<Row>,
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
    /// Le tableau de ce schéma, déjà masqué. `hides_numbers` : ses numéros de série et d'inventaire aussi, partout où ils se lisent.
    pub(super) fn of(document: &Document, hides_numbers: bool) -> Self {
        let mut rows: Vec<Row> = document
            .devices()
            .iter()
            .map(|device| row(document, device))
            .collect();
        if hides_numbers {
            hide(&mut rows);
        }
        Self { rows }
    }

    /// Le fichier. Sa marque dit au tableur que les accents sont en UTF-8.
    pub(super) fn bytes(&self) -> Vec<u8> {
        let mut out = String::from("\u{feff}");
        let head = HEAD.map(str::to_owned);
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
    let pages: Vec<String> = document
        .pages_of(device)
        .map(|page| super::sheets::page_name(document, page))
        .collect();
    let criticality = match own.criticality {
        None => "",
        Some(Criticality::Normal) => "Normale",
        Some(Criticality::Important) => "Importante",
        Some(Criticality::Critical) => "Critique",
    };
    [
        &*device.name,
        kind,
        device.shown_address().unwrap_or_default(),
        status(own.status),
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

fn status(status: Status) -> &'static str {
    match status {
        Status::Active => "En service",
        Status::Planned => "Prévu",
        Status::Maintenance => "En maintenance",
        Status::Down => "Hors service",
    }
}

/// Remplace chaque numéro, dans sa colonne et dans les autres. Le même a toujours le même remplaçant.
fn hide(rows: &mut [Row]) {
    let mut ranks: HashMap<String, usize> = HashMap::new();
    let mut known: Vec<(String, String)> = Vec::new();
    for row in rows.iter() {
        for column in NUMBERS {
            let own = row[column].to_lowercase();
            if own.is_empty() || ranks.contains_key(&own) {
                continue;
            }
            let rank = ranks.len() + 1;
            if own.chars().count() >= SHORT {
                known.push((own.clone(), stand(rank)));
            }
            ranks.insert(own, rank);
        }
    }
    // Un numéro peut en commencer un autre : le plus long d'abord.
    known.sort_by_key(|(own, _)| std::cmp::Reverse(own.len()));
    for row in rows {
        for (column, text) in row.iter_mut().enumerate() {
            if NUMBERS.contains(&column) {
                if let Some(rank) = ranks.get(&text.to_lowercase()) {
                    *text = stand(*rank);
                }
                continue;
            }
            for (own, stand) in &known {
                if let Some(new) = replaced(text, own, stand) {
                    *text = new;
                }
            }
        }
    }
}

fn stand(rank: usize) -> String {
    format!("Numéro {rank}")
}

/// Ce texte, où `own`, écrit en minuscules, est remplacé quelles que soient ses majuscules. `None` : il n'y est pas.
fn replaced(text: &str, own: &str, stand: &str) -> Option<String> {
    // Chaque signe en minuscules, et où commence celui dont il vient.
    let mut lower = String::with_capacity(text.len());
    let mut places = Vec::with_capacity(text.len() + 1);
    for (at, sign) in text.char_indices() {
        for sign in sign.to_lowercase() {
            lower.push(sign);
            places.resize(lower.len(), at);
        }
    }
    places.push(text.len());
    let (mut out, mut from) = (String::new(), 0);
    for (at, _) in lower.match_indices(own) {
        let (start, end) = (*places.get(at)?, *places.get(at + own.len())?);
        out.push_str(text.get(from..start)?);
        out.push_str(stand);
        from = end;
    }
    if from == 0 {
        return None;
    }
    out.push_str(text.get(from..)?);
    Some(out)
}

/// Une cellule : sûre, et entre guillemets si elle contient ce qui sépare.
fn cell(text: &str) -> String {
    // Un tableur coupe à sa façon le signe nul et les autres signes qui ne se voient pas.
    let clean: String = text
        .replace("\r\n", "\n")
        .chars()
        .map(|sign| if sign == '\r' { '\n' } else { sign })
        .filter(|sign| !sign.is_control() || matches!(sign, '\n' | '\t'))
        .collect();
    let safe = if is_formula(text) {
        format!("'{clean}")
    } else {
        clean
    };
    if safe.contains([';', '"', '\n', '\t', ',']) || safe.starts_with(' ') || safe.ends_with(' ') {
        format!("\"{}\"", safe.replace('"', "\"\""))
    } else {
        safe
    }
}

/// Vrai si un tableur calculerait cette cellule. « -40 », « +33 1 23 45 67 89 » et « - » n'ont rien à calculer.
fn is_formula(text: &str) -> bool {
    if text.starts_with(['\t', '\r', '\n']) {
        return true;
    }
    let start =
        text.trim_start_matches(|sign: char| sign.is_whitespace() || sign.is_control() || sign == '\u{feff}');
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
) -> (usize, usize) {
    let mut addresses = 0;
    let rows = Table::of(original, hides_numbers).rows;
    for (own, device) in rows.iter().zip(original.devices()) {
        // Un mot du programme ne trahit personne.
        let is_known = kyf_catalog::find(&device.kind).is_some();
        let is_ours = |column: usize| matches!(column, 3 | 14) || column == 1 && is_known;
        let cells = own.iter().enumerate();
        for (column, text) in cells.filter(|(column, text)| !text.is_empty() && !is_ours(*column)) {
            let is_address = column == 2;
            addresses += usize::from(is_address || probe.has_address(text));
            let is_whole = is_address && hidden.addresses || matches!(column, 0 | 12) && hidden.names;
            if !is_whole {
                mask.text(text);
            }
        }
    }
    (original.devices().len(), addresses)
}

#[cfg(test)]
mod tests;
