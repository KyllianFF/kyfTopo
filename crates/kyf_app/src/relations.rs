//! Ce que l'application dit des relations : un message, un refus, le lecteur d'écran. Une relation se lit comme une phrase, « SRV-Web utilise
//! SRV-Base », et n'est jamais un câble.

use crate::session::Session;
use crate::texts::{Notice, count, named, plain};
use kyf_edit::{Refusal, Related, Report};
pub use kyf_layout::relations::words::{kind, sentence, status, word};
use kyf_model::{Document, MAX_RELATION_NAME, ObjectId, Relation, RelationKind, one_line};
use std::sync::Arc;

/// « 1 relation », « 12 relations ».
pub fn counted(number: usize) -> String {
    match number {
        1 => "1 relation".to_owned(),
        _ => format!("{} relations", count(number)),
    }
}

/// « SRV-Web utilise SRV-Base ».
pub fn phrase(own: &Related) -> String {
    sentence(own.kind, own.devices.each_ref().map(|name| named(name)))
}

/// Ce que dit une relation de ce document : « SRV-Web utilise SRV-Base ». `is_newer` : son fichier en dit une sorte que cette version ne
/// connaît pas.
pub fn line(document: &Document, relation: &Relation, is_newer: bool) -> String {
    let own = Related::of(document, relation);
    if is_newer {
        let [a, b] = own.devices.each_ref().map(|name| named(name));
        return format!("Relation d'une sorte inconnue : {a} et {b}");
    }
    phrase(&own)
}

/// Ce qu'en dit le lecteur d'écran : « Relation : SRV-Web utilise SRV-Base, SQL. En service. »
pub fn spoken(session: &Session, relation: &ObjectId) -> Option<String> {
    let document = session.document();
    let own = document.relations().iter().find(|own| own.id == *relation)?;
    let line = line(document, own, session.has_newer_kind(relation));
    let start = if line.starts_with("Relation") {
        ""
    } else {
        "Relation : "
    };
    let name = match one_line(&own.name) {
        name if name.is_empty() => name,
        name => format!(", {name}"),
    };
    Some(format!(
        "{start}{line}{name}. {}.",
        crate::details::status_name(own.status)
    ))
}

/// Ce qui part avec un équipement : « , avec 1 câble et 2 relations ». Rien s'il part seul.
pub(crate) fn with(report: &Report) -> String {
    match leaving(report) {
        Some(all) => format!(", avec {all}"),
        None => String::new(),
    }
}

/// « 1 câble et 2 relations ».
pub(crate) fn leaving(report: &Report) -> Option<String> {
    let links = match report.links.len() {
        0 => None,
        1 => Some("1 câble".to_owned()),
        links => Some(format!("{} câbles", count(links))),
    };
    let relations = (!report.relations.is_empty()).then(|| counted(report.relations.len()));
    match (links, relations) {
        (Some(links), Some(relations)) => Some(format!("{links} et {relations}")),
        (links, relations) => links.or(relations),
    }
}

/// Des relations retirées, sans équipement : un nom en gras, et la suite. `None` s'il n'y en a pas.
pub(crate) fn removed(report: &Report) -> Option<(Option<String>, String)> {
    match (&*report.links, &*report.relations) {
        (_, []) => None,
        ([], [own]) => Some((Some(phrase(own)), " : relation retirée".to_owned())),
        ([], all) => Some((None, format!("{} retirées", counted(all.len())))),
        _ => Some((None, format!("{} retirés", leaving(report)?))),
    }
}

pub(crate) fn refusal(refusal: &Refusal) -> Option<Notice> {
    Some(match refusal {
        Refusal::SelfRelation => Notice {
            before: "Une relation va d'un équipement à un ",
            name: Some("autre".to_owned()),
            ..plain(".".to_owned())
        },
        Refusal::RelationTaken(own) => {
            let other = if own.name.trim().is_empty() { "" } else { "autre " };
            plain(format!(
                "{}. Donnez un {other}nom pour les distinguer.",
                already(own)
            ))
        }
        Refusal::RelationNameTooLong => plain(format!(
            "Le nom d'une relation a {MAX_RELATION_NAME} caractères au plus."
        )),
        _ => return None,
    })
}

/// « SRV-Web utilise déjà SRV-Base ».
fn already(own: &Related) -> String {
    let [a, b] = own.devices.each_ref().map(|name| named(name));
    let verb = match own.kind {
        RelationKind::Dependency => "utilise déjà",
        RelationKind::Hosting => "héberge déjà",
        RelationKind::Storage => "stocke déjà ses données sur",
        RelationKind::Volume => "monte déjà un volume de",
        RelationKind::DataFlow => "a déjà un flux vers",
        RelationKind::Management => "administre déjà",
        RelationKind::Authentication => "s'authentifie déjà sur",
        RelationKind::Cluster
        | RelationKind::HighAvailability
        | RelationKind::Wifi
        | RelationKind::Vpn
        | RelationKind::Carrier
        | RelationKind::ContainerNetwork => return format!("{} est déjà notée", quoted(own)),
    };
    format!("{a} {verb} {b}")
}

/// « La relation « Grappe » entre A et B ».
fn quoted(own: &Related) -> String {
    let [a, b] = own.devices.each_ref().map(|name| named(name));
    format!("La relation « {} » entre {a} et {b}", kind(own.kind))
}

/// Une page en a beaucoup : à dire une fois, quand on l'ouvre. `None` si toutes se montrent.
pub fn many(session: &Session) -> Option<Notice> {
    use crate::session::relations::{MANY, Relations};
    let all = session.sheet().relations().len();
    let is_told =
        all >= MANY && session.asked_relations().is_none() && session.relations() == Relations::Chosen;
    is_told.then(|| Notice {
        name: Some(counted(all)),
        ..plain(" sur cette page : celles de l'équipement choisi se montrent.".to_owned())
    })
}

/// Ce qu'un dessin ne montre pas, dans « Exporter ». `None` s'il les montre toutes.
pub fn unseen(number: usize) -> Option<String> {
    match number {
        0 => None,
        1 => Some("1 relation ne se voit pas".to_owned()),
        _ => Some(format!("{} ne se voient pas", counted(number))),
    }
}

/// Ce qui manque à un dessin de ces pages.
pub fn left_out(pages: &[Arc<Document>]) -> Option<String> {
    let has = |has: fn(&Document) -> bool| pages.iter().any(|page| has(page));
    let all = [
        (has(|page| !page.areas().is_empty()), "zones"),
        (has(|page| !page.notes().is_empty()), "notes"),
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
