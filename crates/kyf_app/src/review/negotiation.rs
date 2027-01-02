//! Deux bouts d'un agrégat qui ne s'accordent pas sur la façon de se réunir.
//!
//! La règle ne lit que ce qui est écrit, et se tait :
//! - si un bout ne dit pas sa négociation : c'est un oubli, jamais une erreur. Elle le compte à part, pour un seul conseil ;
//! - si un seul bout est réuni en agrégat, ou si un câble de la paire n'est pas réuni des deux côtés : le travail est en cours ;
//! - si tous ses câbles passent par une interface coupée, virtuelle ou partagée ;
//! - pour Internet, un opérateur, une prise, un panneau ; et hors du cuivre et de la fibre, comme les VLAN.
//!
//! Une valeur que cette version ne connaît pas se lit comme absente : la fenêtre, qui a le fichier, la retire du conseil.

use super::ignored::{Cause, point};
use super::{Finding, Rule, has_say, is_apart, is_plain, name};
use kyf_layout::BOTH_ENDS;
use kyf_model::{Aggregate, Cited, Device, Document, End, Interface, Lacp, ObjectId, one_line};
use std::collections::{HashMap, HashSet};

/// Le rang de l'agrégat de chaque interface qui en a un.
type Owners<'a> = HashMap<(&'a ObjectId, &'a ObjectId), usize>;

/// Les agrégats de part et d'autre, par leur rang, et leurs câbles.
struct Pair<'a> {
    ends: [usize; 2],
    links: Vec<&'a ObjectId>,
}

/// Les agrégats qui se font face, et dont les négociations se comparent. Dans l'ordre de leur premier câble.
fn pairs(document: &Document) -> Vec<Pair<'_>> {
    let all = document.aggregates();
    if all.is_empty() {
        return Vec::new();
    }
    let mut owners: Owners<'_> = HashMap::new();
    for (rank, one) in all.iter().enumerate() {
        for member in &one.members {
            owners.entry((&one.device, member)).or_insert(rank);
        }
    }
    let mut pairs: Vec<Pair<'_>> = Vec::new();
    let mut known: HashMap<[usize; 2], usize> = HashMap::new();
    // Un agrégat, et l'équipement où l'un de ses câbles arrive sans en trouver un.
    let mut halves: HashSet<(usize, &ObjectId)> = HashSet::new();
    for link in document.links() {
        let owner = |end: &'_ End| {
            let port = end.interface.as_ref()?;
            owners.get(&(&end.device, port)).copied()
        };
        match (owner(&link.a), owner(&link.b)) {
            (Some(a), Some(b)) if a != b => {
                let is_told = is_plain(link.medium) && works(document, &link.a) && works(document, &link.b);
                if !is_told {
                    continue;
                }
                let ends = [a.min(b), a.max(b)];
                let rank = *known.entry(ends).or_insert(pairs.len());
                if rank == pairs.len() {
                    let links = Vec::new();
                    pairs.push(Pair { ends, links });
                }
                pairs[rank].links.push(&link.id);
            }
            (Some(own), None) => _ = halves.insert((own, &link.b.device)),
            (None, Some(own)) => _ = halves.insert((own, &link.a.device)),
            _ => {}
        }
    }
    pairs.retain(|pair| {
        let [a, b] = pair.ends;
        !halves.contains(&(a, &all[b].device)) && !halves.contains(&(b, &all[a].device))
    });
    pairs
}

/// Ceux à qui cet équipement fait face : son agrégat, puis celui d'en face.
pub(crate) fn facing<'a>(document: &'a Document, device: &ObjectId) -> Vec<(&'a Aggregate, &'a Aggregate)> {
    let all = document.aggregates();
    let pairs = pairs(document).into_iter();
    let both = pairs.flat_map(|pair| [pair.ends, [pair.ends[1], pair.ends[0]]]);
    let both = both.map(|[own, far]| (&all[own], &all[far]));
    both.filter(|(own, _)| own.device == *device).collect()
}

/// Les points, puis les agrégats dont la négociation n'est pas dite, dans l'ordre du document.
pub(super) fn find(document: &Document) -> (Vec<Finding>, Vec<ObjectId>) {
    let all = document.aggregates();
    let (mut found, mut unsaid) = (Vec::new(), HashSet::new());
    for Pair { ends, links } in &pairs(document) {
        let [a, b] = ends.map(|rank| &all[rank]);
        let Some(fault) = fault(a.lacp, b.lacp) else {
            let silent = ends.iter().filter(|rank| all[**rank].lacp.is_none());
            unsaid.extend(silent.copied());
            continue;
        };
        let devices = document.device(&a.device).zip(document.device(&b.device));
        found.extend(devices.map(|(of_a, of_b)| told(document, [(of_a, a), (of_b, b)], links, fault)));
    }
    let mut unsaid: Vec<usize> = unsaid.into_iter().collect();
    unsaid.sort_unstable();
    let unsaid = unsaid.into_iter().map(|rank| all[rank].id.clone()).collect();
    (found, unsaid)
}

/// Vrai si ce bout peut porter un agrégat : son interface marche, et son équipement est à nous.
fn works(document: &Document, end: &End) -> bool {
    let device = document.device(&end.device).filter(|device| has_say(device));
    let is_it = |port: &&Interface| Some(&port.id) == end.interface.as_ref();
    let port = device.and_then(|device| device.interfaces.iter().find(is_it));
    port.is_some_and(|port| !port.disabled && !is_apart(port))
}

/// Ce qui empêche deux agrégats de se réunir.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fault {
    /// Aucun des deux ne commence.
    BothPassive,
    /// L'un négocie, l'autre non.
    OneStatic,
}

/// Ce que donnent deux négociations. `None` : elles s'accordent, ou l'une n'est pas dite.
pub(crate) fn fault(a: Option<Lacp>, b: Option<Lacp>) -> Option<Fault> {
    match (a?, b?) {
        (Lacp::Passive, Lacp::Passive) => Some(Fault::BothPassive),
        (Lacp::Static, Lacp::Static) => None,
        (Lacp::Static, _) | (_, Lacp::Static) => Some(Fault::OneStatic),
        (Lacp::Active, _) | (_, Lacp::Active) => None,
    }
}

/// Un mot qui ne se montre pas : il dit seulement si la négociation d'un bout a changé.
fn word(lacp: Option<Lacp>) -> &'static str {
    match lacp {
        Some(Lacp::Active) => "actif",
        Some(Lacp::Passive) => "passif",
        Some(Lacp::Static) => "statique",
        None => "",
    }
}

fn told(document: &Document, ends: [(&Device, &Aggregate); 2], links: &[&ObjectId], fault: Fault) -> Finding {
    let [(of_a, a), (of_b, b)] = ends;
    let named = ends.map(|(device, own)| {
        let own = one_line(&own.name);
        if own.is_empty() { name(device) } else { own }
    });
    let (what, reason) = match fault {
        Fault::BothPassive => (
            "LACP passif des deux côtés",
            "Chacun attend l'autre : les câbles ne se réunissent pas. Mettez l'un des deux en actif.",
        ),
        Fault::OneStatic => (
            "négociation différente aux extrémités",
            "LACP d'un côté, statique de l'autre : le lien peut rester coupé, ou perdre des données. Réglez les deux côtés pareil.",
        ),
    };
    let between = if of_a.id == of_b.id {
        format!("Sur {}.", name(of_a))
    } else {
        format!("Entre {} et {}.", name(of_a), name(of_b))
    };
    let mut devices = vec![of_a.id.clone(), of_b.id.clone()];
    devices.sort_by_key(|id| document.rank(id));
    devices.dedup();
    // Une paire se retrouve, dans quelque ordre que le fichier range ses agrégats.
    let mut sides = [(&a.id, word(a.lacp)), (&b.id, word(b.lacp))];
    sides.sort_unstable();
    let [(first, of_first), (second, of_second)] = sides;
    let cited = [first, second].map(|id| Cited {
        object: id.clone(),
        port: None,
    });
    Finding {
        id: format!("negociation:{first}+{second}"),
        rule: Rule::Negotiation,
        title: format!("Agrégat « {} {BOTH_ENDS} {} » : {what}", named[0], named[1]),
        between,
        reason: reason.to_owned(),
        devices,
        links: links.iter().map(|id| (*id).clone()).collect(),
        places: Vec::new(),
        bundles: ends
            .map(|(device, own)| (device.id.clone(), own.id.clone()))
            .to_vec(),
        point: point(
            Rule::Negotiation,
            cited.to_vec(),
            Cause::Same(&format!("{of_first}/{of_second}")),
        ),
        rank: 0,
    }
}
