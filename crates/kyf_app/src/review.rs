//! La revue du schéma : ce qu'il faudrait vérifier, d'après ce qui y est écrit.
//!
//! Rien n'est deviné. Une donnée absente est un oubli, pas une erreur ; et devant une raison connue de faire exprès, la revue se
//! tait. Chaque règle dit la sienne en tête de son fichier ; celle des adresses est dans [`crate::addresses`].
//!
//! Le calcul relit tout le document : à faire sur un autre fil après un changement, jamais à chaque image.

mod failure;
pub mod ignored;
mod negotiation;
pub mod texts;
mod vlan;

pub(crate) use negotiation::{Fault, facing, fault};
pub(crate) use vlan::{Faults, Set as VlanSet, Way, has_say, is_apart, is_plain, relays, voice};

use crate::addresses::{AddressBook, Clash, is_outside};
use crate::texts::{count, named};
use ignored::{Cause, point};
use kyf_model::{Cited, Device, Document, Ignored, ObjectId, one_line};
use std::sync::Arc;

/// Noms écrits dans une phrase, au plus ; les autres se comptent.
const NAMED: usize = 3;
/// Endroits d'une adresse nommés dans un identifiant, au plus.
const PLACES: usize = 16;

/// Ce qu'un point met en cause. Dans l'ordre où la revue les montre.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Topic {
    /// Une panne ou un accès qui coûterait cher.
    Security,
    /// Deux choses écrites qui se contredisent.
    Coherence,
    /// Un plan difficile à lire. Aucune règle n'en parle encore.
    Legibility,
}

impl Topic {
    /// Toutes, dans l'ordre.
    pub const ALL: [Self; 3] = [Self::Security, Self::Coherence, Self::Legibility];

    /// Son nom, en tête d'un point et sur son filtre.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Security => "Sécurité",
            Self::Coherence => "Cohérence",
            Self::Legibility => "Lisibilité",
        }
    }
}

/// La règle qui a trouvé un point.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Rule {
    /// La panne d'un seul équipement coupe plusieurs parties du réseau d'Internet.
    SinglePoint,
    /// Les deux bouts d'un câble n'ont pas les mêmes VLAN.
    VlanMismatch,
    /// Deux équipements ont la même adresse.
    SameAddress,
    /// Les deux bouts d'un agrégat ne négocient pas pareil.
    Negotiation,
}

impl Rule {
    /// Ce qu'elle met en cause.
    pub const fn topic(self) -> Topic {
        match self {
            Self::SinglePoint => Topic::Security,
            Self::VlanMismatch | Self::SameAddress | Self::Negotiation => Topic::Coherence,
        }
    }
}

/// Un point à vérifier.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    /// Le même tant que le point porte sur les mêmes objets, quoi qu'on renomme, déplace ou range. Unique dans une revue.
    ///
    /// Il n'est fait que d'identifiants du document : ni nom ni adresse, qui sortiraient d'un export masqué.
    pub id: String,
    /// La règle qui l'a trouvé.
    pub rule: Rule,
    /// Le fait, en une phrase courte, sans point final.
    pub title: String,
    /// « Entre SW-Core et SW-Etage2. », dans l'ordre du titre. Vide quand le titre nomme déjà les équipements.
    pub between: String,
    /// Pourquoi c'est à vérifier.
    pub reason: String,
    /// Les équipements concernés, dans l'ordre du document.
    pub devices: Vec<ObjectId>,
    /// Les câbles concernés, dans l'ordre du document.
    pub links: Vec<ObjectId>,
    /// Où une adresse en double est écrite : l'équipement, et son interface, ou `None` pour son adresse de gestion. Dans l'ordre du
    /// document ; vide pour les autres règles.
    pub places: Vec<(ObjectId, Option<ObjectId>)>,
    /// Les agrégats qui ne s'accordent pas, chacun après son équipement, dans l'ordre du titre. Vide pour les autres règles.
    pub bundles: Vec<(ObjectId, ObjectId)>,
    /// Ce que le fichier en écrit si on l'ignore.
    pub point: Ignored,
    /// Son rang parmi tous les points, ignorés compris.
    pub rank: usize,
}

/// Ce que la revue a pu vérifier des pannes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Outages {
    /// Elles le sont.
    Checked,
    /// Aucun « Internet » sur le plan : rien ne dit ce qui serait coupé de quoi.
    NoInternet,
    /// « Internet » est là, mais ne dessert aucun équipement réseau.
    Unlinked,
    /// « Internet » n'est relié qu'à une autre page.
    Elsewhere,
}

/// La revue d'un schéma.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Review {
    /// Les points à vérifier.
    pub findings: Vec<Finding>,
    /// Ceux que le schéma ignore, dans le même ordre.
    pub ignored: Vec<Finding>,
    /// Les agrégats face à un autre, dont la négociation n'est pas dite. Dans l'ordre du document.
    pub unsaid: Vec<ObjectId>,
    /// Sans `Checked`, l'absence de point unique de panne ne dit rien.
    pub outages: Outages,
    /// Un câble part vers une autre page, que la revue ne voit pas.
    pub is_part: bool,
}

/// La revue d'un schéma. Le même document donne toujours la même liste : par catégorie, puis par règle, puis les pannes
/// les plus larges d'abord, et le reste dans l'ordre du document.
pub fn review(document: &Arc<Document>) -> Review {
    review_with(&AddressBook::new(document))
}

/// La même, quand la table des adresses de ce document est déjà faite.
pub fn review_with(addresses: &AddressBook) -> Review {
    let document = addresses.document();
    let clashes = addresses.clashes();
    let (mut findings, outages) = failure::find(document);
    findings.extend(vlan::find(document));
    findings.extend(clashes.into_iter().map(|clash| same_address(document, clash)));
    let (negotiations, unsaid) = negotiation::find(document);
    findings.extend(negotiations);
    // Le tri garde l'ordre de chaque règle.
    findings.sort_by_key(|finding| (finding.rule.topic(), finding.rule));
    for (rank, finding) in findings.iter_mut().enumerate() {
        finding.rank = rank;
    }
    let mut ports = document.devices().iter().flat_map(|device| &device.interfaces);
    let whole = Review {
        findings,
        ignored: Vec::new(),
        unsaid,
        outages,
        is_part: ports.any(|port| port.wired_elsewhere),
    };
    whole.sorted_out(document).unwrap_or(whole)
}

fn same_address(document: &Document, clash: Clash) -> Finding {
    let mut devices: Vec<ObjectId> = clash.places.iter().map(|(device, _)| device.clone()).collect();
    // Les endroits d'un même équipement se suivent.
    devices.dedup();
    let places = clash.places.iter().map(|(device, port)| match port {
        Some(port) => format!("{device}/{port}"),
        None => device.to_string(),
    });
    let mut places: Vec<String> = places.collect();
    places.sort_unstable();
    // Chaque endroit n'a qu'une adresse : les premiers suffisent, et le compte dit s'il en vient un autre.
    let more = places.len().saturating_sub(PLACES);
    places.truncate(PLACES);
    if more > 0 {
        places.push(more.to_string());
    }
    let cited = clash.places.iter().map(|(device, port)| Cited {
        object: device.clone(),
        port: port.clone(),
    });
    let point = point(
        Rule::SameAddress,
        cited.collect(),
        Cause::Same(&clash.address.to_string()),
    );
    Finding {
        id: format!("adresse:{}", places.join("+")),
        rule: Rule::SameAddress,
        title: format!(
            "Adresse {} utilisée par {}",
            clash.address,
            listed(document, &devices)
        ),
        between: String::new(),
        reason: "Deux équipements avec la même adresse se gênent, sauf si elle est partagée exprès (VRRP, cluster, anycast)."
            .to_owned(),
        devices,
        links: Vec::new(),
        places: clash.places,
        bundles: Vec::new(),
        point,
        rank: 0,
    }
}

/// « PC-101, PC-201 et PC-301 », ou « PC-101, PC-201 et 4 autres ».
pub(crate) fn listed(document: &Document, devices: &[ObjectId]) -> String {
    let is_long = devices.len() > NAMED;
    let shown = if is_long { NAMED - 1 } else { devices.len() };
    let mut names: Vec<String> = devices[..shown]
        .iter()
        .filter_map(|id| document.device(id))
        .map(name)
        .collect();
    let last = if is_long {
        format!("{} autres", count(devices.len() - shown))
    } else {
        names.pop().unwrap_or_default()
    };
    if names.is_empty() {
        last
    } else {
        format!("{} et {last}", names.join(", "))
    }
}

/// Le nom d'un équipement dans une phrase.
pub(crate) fn name(device: &Device) -> String {
    one_line(named(&device.name))
}

/// Ce que fait un équipement, d'après son type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    /// Il relie les autres : un switch, un pare-feu, un routeur.
    Network,
    /// Il est au bout : un poste, un serveur, une borne. Un type inconnu aussi, faute de mieux.
    Host,
    /// Il n'a pas d'électronique : une prise, un panneau de brassage, une baie.
    Passive,
    /// Il n'est pas à nous : Internet, un opérateur, un site distant.
    Outside,
}

fn part(device: &Device) -> Part {
    match &*device.kind {
        "baie" | "panneau-brassage" | "prise-reseau" => Part::Passive,
        _ if is_outside(device) => Part::Outside,
        // Une borne reçoit souvent plus de VLAN qu'elle n'en diffuse, et rien d'important n'est derrière elle.
        "point-acces" => Part::Host,
        kind if kyf_catalog::find(kind).is_some_and(|kind| kind.category == "reseau") => Part::Network,
        _ => Part::Host,
    }
}

/// Vrai pour un équipement réseau qui se pose à côté du chemin : il prend ce qu'il emploie, et ne fait pas passer le reste.
fn is_aside(device: &Device) -> bool {
    matches!(
        &*device.kind,
        "repartiteur" | "controleur-wifi" | "passerelle-vpn"
    )
}

#[cfg(test)]
mod tests;
