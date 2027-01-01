//! Ce que dit l'écran « Revue », en plus des phrases de chaque point.
//!
//! Jamais « Rien trouvé » sans ce qui a été vérifié : la revue se tait dans le doute, et un schéma sans point peut contenir une erreur.

use super::{Finding, Outages, Review};
use crate::texts::count;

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

/// « 2 sur 3 », quand les points se montrent un par un. `rank` part de zéro.
pub fn place(rank: usize, points: usize) -> String {
    format!("{} sur {}", count(rank + 1), count(points))
}

/// Ce que la revue a vérifié, pour une liste vide : la phrase, puis chaque chose.
pub fn checks(outages: Outages) -> (&'static str, &'static [&'static str]) {
    const ADDRESSES: &str = "deux équipements avec la même adresse ;";
    match outages {
        Outages::Checked => (
            "kyfTopo vérifie trois choses :",
            &[
                ADDRESSES,
                "des VLAN différents aux deux bouts d'un câble ;",
                "un équipement dont la panne coupe plusieurs parties du réseau.",
            ],
        ),
        Outages::NoInternet | Outages::Unlinked | Outages::Elsewhere => (
            "kyfTopo vérifie deux choses :",
            &[ADDRESSES, "des VLAN différents aux deux bouts d'un câble."],
        ),
    }
}

/// Pourquoi les pannes ne sont pas vérifiées. `None` : elles le sont.
pub fn outages(outages: Outages) -> Option<&'static str> {
    match outages {
        Outages::Checked => None,
        Outages::NoInternet => Some(
            "kyfTopo part de l'équipement « Internet », et il n'y en a pas ici. Ajoutez-le et reliez-le pour les vérifier.",
        ),
        Outages::Unlinked => Some("« Internet » ne mène pas au reste du réseau sur ce schéma."),
        Outages::Elsewhere => Some("« Internet » n'est relié à rien sur cette page."),
    }
}

/// Le pied d'une liste qui a des points.
pub fn foot(review: &Review) -> String {
    let end = if review.is_part { ", sur cette page." } else { "." };
    format!(
        "kyfTopo cherche seulement : les adresses en double, les VLAN différents aux deux bouts d'un câble, les points uniques de panne{end}"
    )
}

/// Ce qu'un lecteur d'écran dit quand le nombre de points a changé.
pub fn said(review: &Review) -> String {
    match (review.findings.len(), review.outages) {
        (0, Outages::Checked) => "Rien trouvé parmi les trois vérifications.".to_owned(),
        (0, _) => "Rien trouvé parmi les deux vérifications.".to_owned(),
        (points, _) => format!("{}.", counted(points)),
    }
}

/// Un point, pour un lecteur d'écran. `rank` part de zéro.
pub fn spoken(rank: usize, finding: &Finding) -> String {
    let topic = finding.rule.topic().name();
    let start = format!("{}, {topic}. {}.", count(rank + 1), finding.title);
    let parts = [&start, &finding.between, &finding.reason];
    let parts = parts.into_iter().filter(|part| !part.is_empty());
    parts.map(String::as_str).collect::<Vec<_>>().join(" ")
}
