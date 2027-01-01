//! `manifest.json`, et le passage d'un ancien format au nôtre.

use crate::error::FormatError;
use crate::json::{Json, Object};
use crate::kept::{Extra, Opened, Room};
use crate::{FORMAT, MAX_MANIFEST, Newer, entry};
use kyf_model::Document;
use std::borrow::Cow;

/// Un schéma de plusieurs pages : sans elles, tout se dessinerait au même endroit.
const PAGES: &str = "pages";
/// Des relations : sans elles, un équipement se supprimerait en laissant les siennes.
const RELATIONS: &str = "relations";
/// Les fonctions qu'un fichier peut demander et que cette version a.
const KNOWN: [&str; 2] = [PAGES, RELATIONS];

/// Ce que dit `manifest.json`.
pub struct Manifest {
    pub format: u64,
    /// Ce qui demande une version plus récente.
    pub newer: Option<Newer>,
    pub extra: Extra,
    /// Vrai si tout l'inconnu n'a pas tenu.
    pub is_full: bool,
}

pub fn read(text: &str) -> Result<Manifest, FormatError> {
    let mut opened = Opened::new(Object::entry(entry::MANIFEST, text)?);
    let format: u64 = opened.object.need("format")?;
    if format == 0 {
        return Err(opened.object.invalid("format"));
    }
    if format > FORMAT {
        // Le reste a peut-être changé de forme.
        return Ok(Manifest {
            format,
            newer: Some(Newer::Format(format)),
            extra: Extra::default(),
            is_full: false,
        });
    }
    let requires: Vec<String> = opened.object.read("requires")?.unwrap_or_default();
    let unknown: Vec<String> = requires
        .into_iter()
        .filter(|name| !KNOWN.contains(&name.as_str()))
        .collect();
    // Qui a écrit le fichier : seulement pour un rapport de défaut, donc sans contrôle. Il est remplacé à la réécriture.
    opened.object.raw("writer");
    let mut room = Room::new(MAX_MANIFEST / 2);
    let extra = opened.finish(&mut room)?;
    Ok(Manifest {
        format,
        newer: (!unknown.is_empty()).then_some(Newer::Requires(unknown)),
        extra,
        is_full: room.is_full,
    })
}

/// Ce que ce document demande à qui le lit. Un schéma d'une page, sans relation, ne demande rien.
fn requires(document: &Document) -> impl Iterator<Item = &'static str> {
    let pages = (document.pages().len() > 1).then_some(PAGES);
    let relations = (!document.relations().is_empty()).then_some(RELATIONS);
    pages.into_iter().chain(relations)
}

pub fn write(document: &Document, extra: &Extra) -> String {
    let mut json = Json::default();
    json.0.push('{');
    json.raw("format", &FORMAT.to_string());
    json.key("requires");
    json.row(requires(document), Json::text);
    json.text_field("writer", env!("CARGO_PKG_VERSION"));
    extra.write(&mut json);
    json.0.push_str("}\n");
    json.0
}

/// Fait passer `document.json` d'un format au suivant.
type Step = fn(&str) -> Result<String, FormatError>;

/// Une marche par format, dans l'ordre : la première mène du format 1 au format 2. Chacune garde les champs qu'elle ne connaît
/// pas, et a son fichier témoin.
const STEPS: [Step; (FORMAT - 1) as usize] = [];

/// `document.json` au format d'aujourd'hui.
pub fn upgrade(text: &str, format: u64) -> Result<Cow<'_, str>, FormatError> {
    climb(text, format, &STEPS)
}

/// Monte toutes les marches depuis `format`.
fn climb<'a>(text: &'a str, format: u64, steps: &[Step]) -> Result<Cow<'a, str>, FormatError> {
    let done = usize::try_from(format - 1).unwrap_or(usize::MAX);
    let mut text = Cow::Borrowed(text);
    for step in steps.iter().skip(done) {
        text = Cow::Owned(step(&text)?);
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_ancien_format_monte_toutes_ses_marches() {
        let steps: [Step; 3] = [
            |text| Ok(format!("{text}-2")),
            |text| Ok(format!("{text}-3")),
            |text| Ok(format!("{text}-4")),
        ];
        assert_eq!(climb("1", 1, &steps).unwrap(), "1-2-3-4");
        assert_eq!(climb("3", 3, &steps).unwrap(), "3-4");
        assert_eq!(climb("4", 4, &steps).unwrap(), "4");
        let broken: [Step; 2] = [|_| Err(FormatError::Damaged), |_| Ok(String::new())];
        assert_eq!(climb("1", 1, &broken), Err(FormatError::Damaged));
    }
}
