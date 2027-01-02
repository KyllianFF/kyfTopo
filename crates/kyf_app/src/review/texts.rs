//! Ce que dit l'écran « Revue », en plus des phrases de chaque point.
//!
//! Jamais « Rien trouvé » sans ce qui a été vérifié : la revue se tait dans le doute, et un schéma sans point peut contenir une erreur.

use super::{Finding, Outages, Review};
use crate::texts::count;
use kyf_model::{Document, ObjectId, one_line};

/// Son bouton et son titre.
pub const NAME: &str = "Revue";
/// La bulle du bouton.
pub const TIP: &str = "Revue : les points à vérifier";
/// La croix.
pub const CLOSE: &str = "Fermer la revue";
/// La flèche de gauche, quand les points se montrent un par un.
pub const BEFORE: &str = "Point précédent";
/// Celle de droite.
pub const AFTER: &str = "Point suivant";
/// Le premier calcul dure plus d'une seconde.
pub const BUSY: &str = "Vérification en cours…";
/// Le calcul a échoué : rien d'autre ne se montre.
pub const FAILED: &str = "La vérification n'a pas pu se faire.";
/// Une liste vide. Jamais seul : voir [`checks`].
pub const NOTHING: &str = "Rien trouvé.";
/// Aucun équipement : il n'y a rien à vérifier.
pub const EMPTY: [&str; 2] = [
    "Ce schéma est vide.",
    "Ajoutez des équipements : la revue se fera toute seule.",
];
/// Au bas d'une liste vide.
pub const SILENCE: &str = "Quand le schéma n'en dit pas assez, kyfTopo se tait. Un schéma sans remarque peut donc contenir une erreur.";
/// En gras, devant [`outages`].
pub const OUTAGES: &str = "Pannes : pas vérifiées.";

/// « 3 points à vérifier ».
pub fn counted(points: usize) -> String {
    let what = if points == 1 { "point" } else { "points" };
    format!("{} {what} à vérifier", count(points))
}

/// Le nombre de points, sur son bouton : « 3 », et « 99+ » au-delà. Aucun point, aucun nombre.
pub fn badge(points: usize) -> Option<String> {
    match points {
        0 => None,
        1..=99 => Some(points.to_string()),
        _ => Some("99+".to_owned()),
    }
}

/// La bulle de son bouton, avec le vrai nombre. `points` : `None` tant qu'il n'est pas connu.
pub fn tip(points: Option<usize>) -> String {
    match points {
        Some(points) if points > 0 => format!("{NAME}\u{a0}: {}", counted(points)),
        _ => TIP.to_owned(),
    }
}

/// La bulle de son bouton quand ce nombre date d'avant le dernier changement : le suivant arrive.
pub fn old_tip(points: usize) -> String {
    if points == 0 {
        return TIP.to_owned();
    }
    let what = if points == 1 { "point" } else { "points" };
    format!(
        "{NAME}\u{a0}: {} {what} avant le dernier changement",
        count(points)
    )
}

/// Ce qu'un lecteur d'écran dit de son bouton : « Revue, 3 points à vérifier ».
pub fn button(points: Option<usize>) -> String {
    match points {
        Some(points) if points > 0 => format!("{NAME}, {}", counted(points)),
        _ => NAME.to_owned(),
    }
}

/// « 2 sur 3 », quand les points se montrent un par un. `rank` part de zéro.
pub fn place(rank: usize, points: usize) -> String {
    format!("{} sur {}", count(rank + 1), count(points))
}

/// Ce que la revue a vérifié, pour une liste vide : la phrase, puis chaque chose.
pub fn checks(outages: Outages) -> (&'static str, &'static [&'static str]) {
    const ADDRESSES: &str = "deux équipements avec la même adresse ;";
    match outages {
        Outages::Checked => (
            "kyfTopo vérifie quatre choses :",
            &[
                ADDRESSES,
                "des VLAN différents aux deux bouts d'un câble ;",
                "deux bouts d'un agrégat qui ne s'accordent pas ;",
                "un équipement dont la panne coupe plusieurs parties du réseau.",
            ],
        ),
        Outages::NoInternet | Outages::Unlinked | Outages::Elsewhere => (
            "kyfTopo vérifie trois choses :",
            &[
                ADDRESSES,
                "des VLAN différents aux deux bouts d'un câble ;",
                "deux bouts d'un agrégat qui ne s'accordent pas.",
            ],
        ),
    }
}

/// Le bouton d'un numéro, sur le plan. `has_more` : son objet en a d'autres, plus loin dans la liste.
pub fn shows(rank: usize, has_more: bool) -> String {
    let more = if has_more { ", le premier de cet objet" } else { "" };
    format!("Montrer le point {}{more}", rank + 1)
}

/// Ce que dit en plus la page sans point, quand le schéma renvoie à une autre page.
pub const PART: &str = "Seule cette page est vérifiée.";

/// Pourquoi les pannes ne sont pas vérifiées. `None` : elles le sont.
pub fn outages(review: &Review) -> Option<&'static str> {
    match review.outages {
        Outages::Checked => None,
        // Il est peut-être sur l'autre page : l'ajouter ici en ferait deux.
        Outages::NoInternet if review.is_part => {
            Some("kyfTopo part de l'équipement « Internet », et il n'y en a pas sur cette page.")
        }
        Outages::NoInternet => Some(
            "kyfTopo part de l'équipement « Internet », et il n'y en a pas ici. Ajoutez-le et reliez-le pour les vérifier.",
        ),
        Outages::Unlinked => Some("« Internet » ne mène pas au reste du réseau sur ce schéma."),
        Outages::Elsewhere => Some("« Internet » n'est relié à rien sur cette page."),
    }
}

/// Le pied d'une liste qui a des points.
pub fn foot(review: &Review) -> String {
    // Ce qui n'a pas pu être vérifié n'est pas cité : la phrase d'à côté le dit.
    let outages = match review.outages {
        Outages::Checked => ", les points uniques de panne",
        Outages::NoInternet | Outages::Unlinked | Outages::Elsewhere => "",
    };
    let end = if review.is_part { ", sur cette page." } else { "." };
    format!(
        "kyfTopo cherche seulement : les adresses en double, les VLAN différents aux deux bouts d'un câble, les agrégats qui ne s'accordent pas{outages}{end}"
    )
}

/// Un seul conseil pour tous les agrégats dont la négociation n'est pas dite. `None` : aucun.
pub fn unsaid(bundles: usize) -> Option<String> {
    let (which, it) = match bundles {
        0 => return None,
        1 => ("1 agrégat".to_owned(), "le"),
        _ => (format!("{} agrégats", count(bundles)), "les"),
    };
    Some(format!(
        "Négociation non précisée sur {which} : pour {it} vérifier aussi, choisissez-la dans « Agrégats »."
    ))
}

/// Ce qu'un lecteur d'écran dit quand le nombre de points a changé.
pub fn said(review: &Review) -> String {
    let count = match (review.findings.len(), review.outages) {
        (0, Outages::Checked) => "quatre",
        (0, _) => "trois",
        (points, _) => return format!("{}.", counted(points)),
    };
    let part = if review.is_part {
        format!(" {PART}")
    } else {
        String::new()
    };
    let start = if review.ignored.is_empty() {
        "Rien trouvé"
    } else {
        "Rien d'autre"
    };
    format!("{start} parmi les {count} vérifications.{part}")
}

/// Le bouton qui mène à cet agrégat : le nom de son équipement, puis ce qu'en dit le lecteur d'écran. `None` s'il n'est plus là.
pub fn bundle(document: &Document, (device, bundle): &(ObjectId, ObjectId)) -> Option<(String, String)> {
    let device = super::name(document.device(device)?);
    let bundle = document.aggregates().iter().find(|own| own.id == *bundle)?;
    let spoken = match &*one_line(&bundle.name) {
        "" => format!("Régler l'agrégat de {device}"),
        name => format!("Régler l'agrégat {name} de {device}"),
    };
    Some((device, spoken))
}

/// Le bouton en tête des propriétés ouvertes depuis un point.
pub const BACK: &str = "Revue";
/// Ce qu'en dit le lecteur d'écran.
pub const BACK_SPOKEN: &str = "Revenir à la revue";

/// Un point, pour un lecteur d'écran. `rank` part de zéro.
pub fn spoken(rank: usize, finding: &Finding) -> String {
    let topic = finding.rule.topic().name();
    let start = format!("{}, {topic}. {}.", count(rank + 1), finding.title);
    let parts = [&start, &finding.between, &finding.reason];
    let parts = parts.into_iter().filter(|part| !part.is_empty());
    parts.map(String::as_str).collect::<Vec<_>>().join(" ")
}
