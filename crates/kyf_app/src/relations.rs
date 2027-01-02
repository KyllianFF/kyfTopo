//! Ce que l'application dit des relations : un message, un refus, le lecteur d'écran. Une relation se lit comme une phrase, « SRV-Web utilise
//! SRV-Base », et n'est jamais un câble.

pub mod listing;

use crate::session::Session;
use crate::session::relations::{MANY, Relations};
use crate::texts::{Notice, count, named, plain};
use kyf_edit::{Refusal, Related, Report};
pub use kyf_layout::relations::words::{kind, sentence, status, word};
use kyf_model::{Document, MAX_RELATION_NAME, ObjectId, Relation, RelationKind, one_line};
use std::sync::Arc;

/// Une ligne du menu « Relation » : ce qu'elle dit, et ce qu'elle écrit.
#[derive(Debug, PartialEq, Eq)]
pub struct Word {
    /// Dans le menu : « Sauvegarde vers ».
    pub text: &'static str,
    /// Après le premier nom, tant que l'on cherche le second : « SRV-Web sauvegarde vers… ».
    pub verb: &'static str,
    /// La sorte écrite.
    pub kind: RelationKind,
    /// Le nom écrit : le format n'a pas de sorte pour tout.
    pub name: &'static str,
}

const fn words(text: &'static str, verb: &'static str, kind: RelationKind, name: &'static str) -> Word {
    Word {
        text,
        verb,
        kind,
        name,
    }
}

/// Les sortes du menu, dans l'ordre.
pub const WORDS: &[Word] = &[
    words("Utilise", "utilise", RelationKind::Dependency, ""),
    words("Flux vers", "a un flux vers", RelationKind::DataFlow, ""),
    words(
        "Sauvegarde vers",
        "se sauvegarde vers",
        RelationKind::DataFlow,
        "Sauvegarde",
    ),
    words("Surveille", "surveille", RelationKind::Management, "Surveillance"),
    words("Administre", "administre", RelationKind::Management, ""),
    words(
        "S'authentifie sur",
        "s'authentifie sur",
        RelationKind::Authentication,
        "",
    ),
    words("Héberge", "héberge", RelationKind::Hosting, ""),
];

/// Celles de « Autres sortes ».
pub const OTHERS: &[Word] = &[
    words(
        "Stocke ses données sur",
        "stocke ses données sur",
        RelationKind::Storage,
        "",
    ),
    words(
        "Monte un volume de",
        "monte un volume de",
        RelationKind::Volume,
        "",
    ),
    words("Tunnel VPN avec", "a un tunnel VPN avec", RelationKind::Vpn, ""),
    words("Grappe avec", "est en grappe avec", RelationKind::Cluster, ""),
    words(
        "Haute disponibilité avec",
        "est en haute disponibilité avec",
        RelationKind::HighAvailability,
        "",
    ),
    words("Wi-Fi avec", "est en Wi-Fi avec", RelationKind::Wifi, ""),
    words(
        "Liaison d'opérateur avec",
        "a une liaison d'opérateur avec",
        RelationKind::Carrier,
        "",
    ),
    words(
        "Réseau de conteneurs avec",
        "partage un réseau de conteneurs avec",
        RelationKind::ContainerNetwork,
        "",
    ),
];

/// Ce qu'une relation de cette sorte et de ce nom est dans le menu : « Sauvegarde vers » pour un flux nommé « Sauvegarde ».
pub fn word_of(kind: RelationKind, name: &str) -> Option<&'static Word> {
    let name = one_line(name);
    let all = || WORDS.iter().chain(OTHERS).filter(|own| own.kind == kind);
    let named = all().find(|own| !own.name.is_empty() && own.name == name);
    named.or_else(|| all().find(|own| own.name.is_empty()))
}

/// Une relation est en main. `start` : son premier équipement, s'il est désigné.
pub fn held(word: &Word, start: Option<&str>) -> Notice {
    let bold = |name: String, text: String| Notice {
        name: Some(name),
        ..plain(text)
    };
    match start {
        None => bold(
            format!("{} :", word.text),
            " cliquez le premier équipement, puis le second. Échap pour renoncer.".to_owned(),
        ),
        Some(start) => bold(
            named(start).to_owned(),
            format!(
                " {}… cliquez le second, ici ou sur une autre page. Échap pour renoncer.",
                word.verb
            ),
        ),
    }
}

/// « SRV-Web utilise SRV-Base : relation notée. »
pub fn noted(own: &Related) -> Notice {
    Notice {
        name: Some(phrase(own)),
        ..plain(" : relation notée.".to_owned())
    }
}

/// « 3 relations entre SRV-Web et SRV-Base. »
pub fn between(document: &Document, own: &Relation, number: usize) -> String {
    let own = Related::of(document, own);
    let [a, b] = own.devices.each_ref().map(|name| named(name));
    format!("{} entre {a} et {b}.", counted(number))
}

/// « 1 relation », « 12 relations ».
pub fn counted(number: usize) -> String {
    match number {
        1 => "1 relation".to_owned(),
        _ => format!("{} relations", count(number)),
    }
}

/// « SRV-Web utilise SRV-Base », « SRV-Base se sauvegarde vers NAS-01 ».
pub fn phrase(own: &Related) -> String {
    let [a, b] = own.devices.each_ref().map(|name| named(name));
    match word_of(own.kind, &own.name) {
        Some(word) if !own.kind.is_mutual() => format!("{a} {} {b}", word.verb),
        _ => sentence(own.kind, [a, b]),
    }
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
    // La phrase dit déjà le nom qu'écrit une sorte : « Sauvegarde ».
    let word = word_of(own.kind, &own.name).filter(|_| !session.has_newer_kind(relation));
    let name = match one_line(&own.name) {
        name if name.is_empty() || word.is_some_and(|word| word.name == name) => String::new(),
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
    let all = session.sheet().relations().len();
    let is_told =
        all >= MANY && session.asked_relations().is_none() && session.relations() == Relations::Chosen;
    is_told.then(|| Notice {
        name: Some(counted(all)),
        ..plain(" sur cette page : celles de l'équipement choisi se montrent.".to_owned())
    })
}

/// Le titre de leur réglage, dans « Affichage ».
pub const SHOWN: &str = "Relations";

/// Ses trois choix.
pub const SHOWS: [(Relations, &str); 3] = [
    (Relations::All, "Toutes"),
    (Relations::Chosen, "Du choisi"),
    (Relations::Hidden, "Aucune"),
];

/// Combien il y en a sur la page que l'on regarde.
pub fn here(session: &Session) -> String {
    match session.sheet().relations().len() {
        0 => "Aucune sur cette page.".to_owned(),
        number => format!("{} sur cette page.", count(number)),
    }
}

/// Ce que dit le lecteur d'écran quand ce réglage change.
pub fn says(how: Relations) -> &'static str {
    match how {
        Relations::All => "Toutes les relations se montrent.",
        Relations::Chosen => "Les relations de l'équipement choisi se montrent.",
        Relations::Hidden => "Aucune relation ne se montre.",
    }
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
