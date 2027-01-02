//! Les textes de l'adressage.

use super::{Addressing, Mentioned, Range, Reason, Source, Stray, Uncounted};
use crate::plan::Version;
use crate::texts::{Notice, count};
use kyf_exchange::to_drawio::Place;
use kyf_model::{Device, Document, Vlan, one_line};
use std::collections::BTreeSet;
use std::net::IpAddr;

/// Le nom du panneau, et de la ligne de menu qui l'ouvre.
pub const TITLE: &str = "Adressage";
/// Cette ligne.
pub const OPEN: &str = "Adressage…";
/// Ce que l'on lit avant de prendre une adresse. Toujours visible.
pub const RESERVE: &str = "D'après ce schéma. Une adresse donnée par DHCP, ou jamais notée, n'y est pas : vérifiez avant de la prendre.";
/// Le champ de recherche, et ce qu'on y lit en fenêtre étroite.
pub const SEARCH: &str = "Chercher une adresse, un nom";
/// Le même, quand la place manque.
pub const SEARCH_SHORT: &str = "Chercher";
/// Le bouton qui copie toutes les plages.
pub const COPY_TABLE: &str = "Copier le tableau";
/// Le bouton à côté d'une adresse libre.
pub const COPY: &str = "Copier";
/// Agrandit le panneau à toute la hauteur.
pub const EXPAND: &str = "Toute la hauteur";
/// L'inverse.
pub const SHRINK: &str = "Réduire";
/// Ferme le panneau.
pub const CLOSE: &str = "Fermer l'adressage";
/// Revient au tableau.
pub const BACK: &str = "Toutes les plages";
/// Ce que dit la pastille d'une plage sans VLAN.
pub const UNKNOWN: &str = "?";
/// Une plage qu'aucun VLAN ne déclare.
pub const UNDECLARED: &str = "Pas déclarée";
/// Les adresses qui ne sont pas dans la plage de leur VLAN.
pub const OUTSIDE: &str = "Hors de leur plage";
/// Celles qui ne comptent pas.
pub const UNCOUNTED: &str = "Pas comptées";
/// Devant la passerelle d'une plage.
pub const GATEWAY: &str = "passerelle";
/// Une passerelle que des équipements notent, et que personne ne porte.
pub(super) const NOBODY: &str = "Aucun équipement";
/// Une adresse écrite quelque part, sans être à personne.
pub(super) const TO_CHECK: &str = "À vérifier";
/// Une plage dont personne ne dit la passerelle.
pub const NO_GATEWAY: &str = "pas notée";
/// Une plage pleine.
pub const FULL: &str = "aucune";
/// Pendant le premier calcul, s'il dure.
pub const READING: &str = "Lecture des adresses…";
/// Le calcul s'est arrêté.
pub const FAILED: &str = "L'adressage n'a pas pu se lire. Modifiez le schéma pour réessayer.";
/// Rien à montrer.
pub const EMPTY: &str = "Aucune adresse sur ce schéma.";
/// Par où commencer.
pub const EMPTY_WHY: &str = "Écrivez-en une dans « Réseau », pour un équipement, ou donnez une plage à un VLAN. Le tableau se remplira tout seul.";
/// Les titres des colonnes.
pub const COLUMNS: [&str; 7] = [
    "VLAN",
    "Plage",
    "Passerelle",
    "Prises",
    "Libres",
    "Prochaine libre",
    "À vérifier",
];

/// Au-delà, le nombre exact d'une plage IPv6 n'aide plus.
const MILLION: u128 = 1_000_000;

/// « plage », « 2 plages ».
fn several(number: usize, one: &str) -> String {
    let end = if number > 1 { "s" } else { "" };
    format!("{} {one}{end}", count(number))
}

/// « 6 plages · 2 points à vérifier ».
pub fn summary(own: &Addressing) -> String {
    let ranges = several(own.ranges.len(), "plage");
    points(own).map_or(ranges.clone(), |points| format!("{ranges} · {points}"))
}

/// « 2 points à vérifier ». `None` s'il n'y en a pas.
pub fn points(own: &Addressing) -> Option<String> {
    (own.points() > 0).then(|| format!("{} à vérifier", several(own.points(), "point")))
}

/// Un nombre d'adresses. En IPv4, il est toujours exact ; en IPv6, il ne se lirait plus.
pub fn amount(number: u128, is_six: bool) -> String {
    match usize::try_from(number) {
        Ok(number) if !is_six || number as u128 <= MILLION => count(number),
        _ => "plus d'un million".to_owned(),
    }
}

/// « 99 libres », « 1 libre ».
pub(super) fn free(number: u128, is_six: bool) -> String {
    if is_six && number > MILLION {
        return "plus d'un million de libres".to_owned();
    }
    let end = if number > 1 { "s" } else { "" };
    format!("{} libre{end}", amount(number, is_six))
}

/// « 254 adresses, 250 libres ».
pub fn room(range: &Range) -> String {
    let (is_six, number) = (range.subnet.is_six(), range.subnet.room());
    let all = if is_six && number > MILLION {
        "Plus d'un million d'adresses".to_owned()
    } else {
        format!(
            "{} adresse{}",
            amount(number, is_six),
            if number > 1 { "s" } else { "" }
        )
    };
    let left = match range.content.free {
        0 => "aucune libre".to_owned(),
        // La plage est presque vide : le redire n'apprend rien.
        number if is_six && number > MILLION => return all,
        number => free(number, is_six),
    };
    format!("{all}, {left}")
}

/// « 4 prises · 250 libres », sur une ligne étroite.
pub fn short(range: &Range) -> String {
    let taken = range.content.taken.len();
    let end = if taken == 1 { "" } else { "s" };
    let free = free(range.content.free, range.subnet.is_six());
    format!("{} prise{end} · {free}", count(taken))
}

/// Le nom d'une plage : celui de son VLAN, ou « Pas déclarée ».
pub fn name(range: &Range) -> String {
    range.vlan.as_ref().map_or_else(
        || UNDECLARED.to_owned(),
        |vlan| {
            vlan.name
                .clone()
                .unwrap_or_else(|| format!("VLAN {}", vlan.number))
        },
    )
}

/// Où est une adresse trouvée : le nom de son VLAN, ou sa plage.
pub fn place(range: &Range) -> String {
    if range.vlan.is_some() {
        name(range)
    } else {
        range.subnet.to_string()
    }
}

/// Sa passerelle : l'adresse, « pas notée », ou « 2 notées ». Le second est vrai si c'est une adresse.
pub fn gateway(range: &Range) -> (String, bool) {
    let mut all = range.content.gateways();
    match (all.next(), all.count()) {
        (None, _) => (NO_GATEWAY.to_owned(), false),
        (Some(own), 0) => (own.address.to_string(), true),
        (Some(_), more) => (format!("{} notées", count(more + 1)), false),
    }
}

/// Ce qui est à vérifier dans cette plage, en peu de mots.
pub fn warnings(own: &Addressing, range: &Range) -> Vec<String> {
    let mut all = Vec::new();
    if range.content.doubles > 0 {
        all.push(format!("{} en double", count(range.content.doubles)));
    }
    if let Some(overlap) = range.overlap
        && let Some(other) = own.ranges.get(overlap.with)
    {
        let number = |range: &Range| range.vlan.as_ref().map(|vlan| vlan.number);
        let other = match number(other).filter(|own| number(range) != Some(*own)) {
            Some(number) => format!("le {number}"),
            // Le même VLAN : son numéro ne dirait pas laquelle.
            None => other.subnet.to_string(),
        };
        let more = match overlap.others {
            0 => String::new(),
            1 => " et 1 autre".to_owned(),
            others => format!(" et {} autres", count(others)),
        };
        all.push(format!("Chevauche {other}{more}"));
    }
    if range.content.gateways().count() > 1 {
        all.push("Passerelle".to_owned());
    }
    all
}

/// La dernière ligne du tableau : son nom, ce qu'elle dit, et si c'est à vérifier. `None` si tout est à sa place.
pub fn outside(own: &Addressing) -> Option<(&'static str, String, bool)> {
    let doubles: usize = own.uncounted.iter().map(|one| one.clashes.len()).sum();
    let addresses = |number| several(number, "adresse");
    match (own.strays.len(), own.uncounted.len()) {
        (0, 0) => None,
        (0, _) if doubles > 0 => Some((UNCOUNTED, format!("{} en double", count(doubles)), true)),
        (0, left) => Some((UNCOUNTED, addresses(left), false)),
        (strays, _) => Some((OUTSIDE, addresses(strays), true)),
    }
}

/// Pourquoi une adresse est hors de sa plage.
pub(super) fn why(own: &Addressing, stray: &Stray) -> String {
    let is_own = |range: &&Range| {
        let vlan = range.vlan.as_ref();
        vlan.is_some_and(|vlan| vlan.number == stray.vlan) && range.subnet.is_six() == stray.address.is_ipv6()
    };
    let all: Vec<String> = own
        .ranges
        .iter()
        .filter(is_own)
        .map(|range| range.subnet.to_string())
        .collect();
    let ranges = match all.as_slice() {
        [one] => format!("la plage est {one}"),
        [first, second] => format!("les plages sont {first} et {second}"),
        [first, rest @ ..] => format!("les plages sont {first} et {} autres", rest.len()),
        [] => "la plage est ailleurs".to_owned(),
    };
    let start = if stray.is_inside {
        "Dans le"
    } else {
        "Branché sur le"
    };
    let place = match stray.range.and_then(|rank| own.ranges.get(rank)) {
        Some(range) => match &range.vlan {
            Some(vlan) => match &vlan.name {
                Some(name) => format!("L'adresse est dans celle de {name}, VLAN {}.", vlan.number),
                None => format!("L'adresse est dans celle du VLAN {}.", vlan.number),
            },
            None => format!("L'adresse est dans {}, pas déclarée.", range.subnet),
        },
        None => "L'adresse n'est dans aucune plage.".to_owned(),
    };
    format!("{start} VLAN {}, dont {ranges}. {place}", stray.vlan)
}

/// Une plage plus petite, vue de celle qui la contient.
pub(super) fn apart(range: &Range) -> String {
    match &range.vlan {
        Some(vlan) => vlan.name.clone().map_or_else(
            || format!("Plage du VLAN {}", vlan.number),
            |name| format!("Plage de {name}, VLAN {}", vlan.number),
        ),
        None => "Une autre plage, pas déclarée".to_owned(),
    }
}

/// Pourquoi une adresse ne compte pas. Vide si le texte le dit assez : « DHCP ».
pub(super) fn reason(own: &Uncounted) -> String {
    let is_gateway = matches!(own.source, Source::Gateway { .. });
    let why = match own.reason {
        Reason::Words if is_gateway => "mal écrite",
        // Une adresse s'y lit quand même.
        Reason::Words if !own.readable.is_empty() => "mal écrite",
        Reason::Words => "",
        Reason::NoMask => "sans masque",
        Reason::WrongMask => "masque impossible",
        Reason::Network => "adresse du réseau",
        Reason::Broadcast => "adresse de diffusion",
        Reason::Local => "adresse locale",
        Reason::Alone => "seule dans sa plage",
    };
    let start = match (is_gateway, own.reason) {
        (true, Reason::Words) => "passerelle ",
        (true, _) => "passerelle, ",
        (false, _) => "",
    };
    let end = if own.is_held { ", tenue pour prise" } else { "" };
    format!("{start}{why}{end}")
}

/// « PC-1 et 2 autres ».
pub(super) fn and_others(name: String, others: usize) -> String {
    match others {
        0 => name,
        1 => format!("{name} et 1 autre"),
        _ => format!("{name} et {} autres", count(others)),
    }
}

/// « À vérifier, écrite sur PC-1 ».
pub(super) fn to_check(place: &str) -> String {
    let rest = place.trim_start_matches('É');
    format!("{TO_CHECK}, é{rest}")
}

/// Où est écrite une adresse qui n'est à personne.
pub(super) fn mentioned(own: &Addressing, place: Mentioned) -> String {
    let text = match place {
        Mentioned::Device(rank) => {
            let device = own.document().devices().get(rank);
            return device.map_or_else(String::new, |own| {
                format!("Écrite sur {}", crate::review::name(own))
            });
        }
        Mentioned::Vlan(rank) => {
            let vlan = own.document().vlans().get(rank);
            return vlan.map_or_else(String::new, |own| format!("Écrite dans {}", of_vlan(own)));
        }
        Mentioned::Text(Some(Place::NoteText)) => "Écrite dans une note",
        Mentioned::Text(Some(Place::AreaName)) => "Écrite dans une zone",
        Mentioned::Text(Some(Place::RelationName)) => "Écrite dans une relation",
        Mentioned::Text(Some(Place::PageName)) => "Écrite dans le nom d'une page",
        Mentioned::Text(Some(Place::Title)) => "Écrite dans le titre du schéma",
        Mentioned::Text(_) => "Écrite ailleurs sur ce schéma",
    };
    text.to_owned()
}

/// Le VLAN où un texte est écrit.
pub(super) fn of_vlan(vlan: &Vlan) -> String {
    let name = one_line(&vlan.name);
    if name.trim().is_empty() {
        format!("VLAN {}", vlan.number)
    } else {
        format!("{}, VLAN {}", name.trim(), vlan.number)
    }
}

/// « 2 adresses », « Aucune adresse ».
pub(super) fn found(number: usize) -> String {
    if number == 0 {
        "Aucune adresse".to_owned()
    } else {
        several(number, "adresse")
    }
}

/// Ce que l'on sait d'une adresse que personne n'a : ce qu'elle est, où, et si elle est libre.
pub(super) fn asked(own: &Addressing, address: IpAddr) -> (&'static str, String, bool) {
    let place = own.mentioned(address).map(|place| mentioned(own, place));
    let Some(range) = own.range_of(address).and_then(|rank| own.ranges.get(rank)) else {
        if let Some(place) = place {
            return (TO_CHECK, place, false);
        }
        return ("Pas sur ce schéma", "Dans aucune de ses plages".to_owned(), false);
    };
    let at = super::key(address);
    if let Some(place) = place.filter(|_| range.subnet.gives(at)) {
        return (TO_CHECK, place, false);
    }
    let place = if range.vlan.is_some() {
        format!("Dans {}, {}", name(range), range.subnet)
    } else {
        format!("Dans {}, pas déclarée", range.subnet)
    };
    let (first, last) = range.subnet.ends();
    if range.subnet.gives(at) {
        ("Libre sur ce schéma", place, true)
    } else if at == first {
        ("Adresse du réseau", place, false)
    } else if at == last {
        ("Adresse de diffusion", place, false)
    } else {
        ("Ne se donne pas", place, false)
    }
}

/// Les pages d'un équipement, dans l'ordre du schéma.
pub(super) fn pages(document: &Document, device: &Device) -> String {
    let pages: BTreeSet<usize> = document.pages_of(device).collect();
    let pages: Vec<String> = pages
        .iter()
        .map(|page| kyf_edit::page_name(document, *page))
        .collect();
    pages.join(", ")
}

/// « 10.0.10.2 copiée. »
pub fn copied(address: IpAddr) -> Notice {
    said(address.to_string(), " copiée.".to_owned())
}

fn said(name: String, text: String) -> Notice {
    Notice {
        before: "",
        name: Some(name),
        text,
        undoes: None,
        removes: false,
    }
}

/// « 6 plages copiées, à coller dans un tableur. »
pub fn copied_table(own: &Addressing) -> Notice {
    let end = if own.ranges.len() > 1 { "s" } else { "" };
    let text = format!(" copiée{end}, à coller dans un tableur.");
    said(several(own.ranges.len(), "plage"), text)
}

/// « 10.0.10.2 est à PC-201. », avec de quoi l'annuler. `before` : l'adresse qu'elle remplace, qui se dit. `now` : l'état du schéma qui en
/// vient.
pub fn given(address: IpAddr, name: &str, before: Option<&str>, now: Version) -> Notice {
    let name = kyf_model::shorten(name, 40).0;
    let before = one_line(before.unwrap_or_default());
    let text = match before.trim() {
        "" => format!(" est à {name}."),
        before => format!(
            " est à {name}, à la place de {}.",
            kyf_model::shorten(before, 40).0
        ),
    };
    Notice {
        undoes: Some(now),
        ..said(address.to_string(), text)
    }
}

/// « 10.0.10.2 n'est plus libre. »
pub fn no_longer_free(address: IpAddr) -> Notice {
    said(address.to_string(), " n'est plus libre.".to_owned())
}

/// « 10.0.10.2 ne convient plus : elle n'est pas donnée à PC-201. » : le schéma a changé, et l'adresse en place reste. Sans nom si
/// l'équipement n'est plus là.
pub fn no_longer_offered(address: IpAddr, name: Option<&str>) -> Notice {
    let to = name.map_or_else(String::new, |name| {
        format!(" à {}", kyf_model::shorten(name, 40).0)
    });
    said(
        address.to_string(),
        format!(" ne convient plus : elle n'est pas donnée{to}."),
    )
}

/// « 10.0.10.2 est déjà à PC-201. »
pub fn already_there(address: IpAddr, name: &str) -> Notice {
    let name = kyf_model::shorten(name, 40).0;
    said(address.to_string(), format!(" est déjà à {name}."))
}

/// « Prochaine libre dans Bureaux : », suivie de l'adresse.
pub fn next_in(range: &Range) -> String {
    format!("Prochaine libre dans {} :", place(range))
}

/// Une adresse telle qu'elle s'écrit à la place de `before` : avec son masque, sauf si l'ancienne s'en passait.
pub fn written(address: IpAddr, prefix: Option<u32>, before: Option<&str>) -> String {
    let before = before.map_or("", str::trim);
    match prefix {
        Some(prefix) if before.is_empty() || before.contains(['/', ' ']) => format!("{address}/{prefix}"),
        _ => address.to_string(),
    }
}

/// « La donner à PC-201 ».
pub fn give(name: &str) -> String {
    format!("La donner à {name}")
}

/// Toute une ligne du tableau, pour le lecteur d'écran.
pub fn spoken(own: &Addressing, range: &Range) -> String {
    let vlan = match &range.vlan {
        Some(vlan) if vlan.name.is_some() => format!("VLAN {}, {}", vlan.number, name(range)),
        _ => name(range),
    };
    let (gateway, _) = gateway(range);
    let next = range
        .content
        .next()
        .map_or_else(|| FULL.to_owned(), |next| next.to_string());
    let mut parts = vec![
        vlan,
        range.subnet.to_string(),
        format!("passerelle {gateway}"),
        short(range).replace(" · ", ", "),
        format!("prochaine libre {next}"),
    ];
    parts.extend(warnings(own, range));
    parts.join(", ")
}
