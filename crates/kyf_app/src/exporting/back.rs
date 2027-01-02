//! Le fichier de retour pour kyfRev : toujours un nouveau fichier, avec toutes les pages.

use super::mask::Renamed;
use super::texts::{many, quoted};
use super::{Unmade, texts};
use crate::review::ignored::standing;
use crate::texts::count;
use kyf_exchange::to_kyfrev::{self, Left, MAX_BYTES, Refusal};
use kyf_model::{Document, ModelError};

/// Ce que l'import de kyfRev n'a pas repris ne peut pas y revenir. Toujours dit : rien ne garde la trace d'un import.
pub const IMPORTED: &str =
    "ce que l'import depuis kyfRev avait laissé n'y est pas\u{a0}: gardez le fichier d'origine";

/// Ce que ce format porte du schéma : ce qui n'en sort pas ne se masque pas, ne se compte pas et ne se dit pas lisible.
pub(super) fn carried(document: &Document) -> Result<Document, ModelError> {
    let notes = document.notes().iter();
    let notes = notes.filter(|note| to_kyfrev::has_note(note)).cloned();
    let relations = document.relations().iter();
    let relations = relations.filter(|own| to_kyfrev::has_relation(own)).cloned();
    document
        .clone()
        .with_relations(relations.collect())?
        .with_ignored(Vec::new())?
        .with_notes(notes.collect())
}

/// Écrit ce schéma. `left` : ce que perd l'original, que [`carried`] n'a déjà plus.
pub(super) fn write(
    whole: &Document,
    document: &Document,
    is_masked: bool,
) -> Result<(Vec<u8>, Vec<String>), Unmade> {
    let renamed = is_masked.then(|| Renamed::new(document)).transpose();
    let renamed = renamed.map_err(Unmade::Model)?;
    let own = renamed.as_ref().map_or(document, |own| &own.document);
    let export = to_kyfrev::write(own).map_err(Unmade::KyfRev)?;
    let mut all = Vec::new();
    if is_masked {
        all.push(texts::REPLACED.to_owned());
    }
    let lost = to_kyfrev::left(whole)
        .into_iter()
        .map(|(left, number)| match left {
            Left::IgnoredPoint => (left, standing(whole)),
            _ => (left, number),
        });
    let lost = lost.filter(|(_, number)| *number > 0);
    all.extend(lost.map(|(left, number)| said(left, number)));
    all.push(IMPORTED.to_owned());
    if document.page_count() > 1 {
        all.push(texts::EVERY_PAGE.to_owned());
    }
    Ok((export.text.into_bytes(), all))
}

fn said(left: Left, number: usize) -> String {
    let (one, several) = match left {
        Left::Relation => (
            "relation n'y est pas\u{a0}: kyfRev n'a pas de mot connu pour sa sorte",
            "relations n'y sont pas\u{a0}: kyfRev n'a pas de mot connu pour leur sorte",
        ),
        Left::NearRelation => (
            "relation «\u{a0}Sauvegarde vers\u{a0}» ou «\u{a0}Surveille\u{a0}» y devient un flux",
            "relations «\u{a0}Sauvegarde vers\u{a0}» ou «\u{a0}Surveille\u{a0}» y deviennent des flux",
        ),
        Left::RelationRoute => (
            "tracé de relation n'y est pas",
            "tracés de relations n'y sont pas",
        ),
        Left::Grouping => ("groupe d'objets se défait", "groupes d'objets se défont"),
        Left::Drawing => (
            "forme, flèche ou image n'y est pas",
            "formes, flèches ou images n'y sont pas",
        ),
        Left::EmptyNote => ("note vide n'y est pas", "notes vides n'y sont pas"),
        Left::FarArea => (
            "zone trop loin du centre du plan n'y est pas",
            "zones trop loin du centre du plan n'y sont pas",
        ),
        Left::LoopCable => (
            "câble d'un équipement à lui-même n'y est pas",
            "câbles d'un équipement à lui-même n'y sont pas",
        ),
        Left::EmptyAggregate => ("agrégat sans port n'y est pas", "agrégats sans port n'y sont pas"),
        Left::Property => (
            "champ ajouté, vide ou en double, n'y est pas",
            "champs ajoutés, vides ou en double, n'y sont pas",
        ),
        Left::Nameless => (
            "équipement sans nom en recevra un de kyfRev",
            "équipements sans nom en recevront un de kyfRev",
        ),
        Left::IgnoredPoint => (
            "point ignoré de la Revue n'y est pas",
            "points ignorés de la Revue n'y sont pas",
        ),
    };
    many(number, one, several)
}

/// Pourquoi il ne s'écrit pas, avec les deux nombres.
pub(super) fn refused(why: &Refusal) -> String {
    let end = "Rien n'est coupé à votre place.";
    match why {
        Refusal::Ports {
            name,
            ports,
            most,
            devices,
        } => {
            let own = format!(
                "«\u{a0}{}\u{a0}» a {} ports, et kyfRev en accepte {} au plus.",
                quoted(name),
                count(*ports),
                count(*most)
            );
            let others = match devices.saturating_sub(1) {
                0 => String::new(),
                1 => " Un autre équipement en a trop.".to_owned(),
                more => format!(" {} autres équipements en ont trop.", count(more)),
            };
            format!("{own}{others} {end}")
        }
        Refusal::Texts { texts, longest, most } => format!(
            "{} pour kyfRev\u{a0}: {} caractères pour le plus long, {} au plus. {end}",
            many(*texts, "texte est trop long", "textes sont trop longs"),
            count(*longest),
            count(*most)
        ),
        Refusal::TooLarge { bytes } => format!(
            "Ce fichier serait trop gros pour kyfRev\u{a0}: {} Mo, et il en accepte {} au plus.",
            bytes.div_ceil(1024 * 1024),
            MAX_BYTES / (1024 * 1024)
        ),
    }
}
