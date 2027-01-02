//! Les phrases que l'application écrit sous le plan ou dit au lecteur d'écran.

use crate::area_texts;
use crate::arrange;
use crate::details;
use crate::note_texts;
use crate::page_texts;
use crate::plan::Version;
use crate::relations;
use crate::session::Refused;
use kyf_edit::{Counted, Junction, PortBlock, PortChoice, Refusal, Report, Side, Unique};
use kyf_model::{Device, Document, End, Link, MAX_NAME, Medium, PortKind};
use std::fmt;

/// Un message bref, à montrer en bas du plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    /// Ce qui se lit avant le nom. Vide, le plus souvent.
    pub before: &'static str,
    /// Le début, en gras : le nom de l'équipement retiré, s'il est seul.
    pub name: Option<String>,
    /// La suite, telle quelle.
    pub text: String,
    /// Le bouton « Annuler » défait ce que dit le message, tant que l'état du document est celui-ci. Un autre état : le message
    /// n'a plus lieu d'être. `None` : rien à annuler.
    pub undoes: Option<Version>,
    /// Il dit que quelque chose est retiré : son dessin est une corbeille.
    pub removes: bool,
}

impl fmt::Display for Notice {
    /// La phrase entière, pour le lecteur d'écran.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.before)?;
        f.write_str(self.name.as_deref().unwrap_or_default())?;
        f.write_str(&self.text)
    }
}

/// Ce qu'une suppression a fait, à `now`, l'état du document qui en vient. `None` s'il n'y avait rien à supprimer.
///
/// Chaque câble compte une fois, qu'il ait été choisi ou non.
pub fn removed(report: &Report, now: Version) -> Option<Notice> {
    if let Some(paged) = &report.paged {
        return page_texts::left(report, paged, now);
    }
    let mut name = None;
    let mut text = match (report.devices.as_slice(), report.links.as_slice()) {
        ([], []) => match &*report.areas {
            [] if report.notes > 0 => area_texts::notes(report.notes),
            [] => String::new(),
            [area] => {
                name = Some(area_texts::named(area).to_owned());
                " retirée. Ce qu'elle contenait reste".to_owned()
            }
            all => format!(
                "{} zones retirées. Ce qu'elles contenaient reste",
                count(all.len())
            ),
        },
        ([], [ends]) => format!("Câble entre {} et {} retiré", named(&ends[0]), named(&ends[1])),
        ([], links) => format!("{} câbles retirés", count(links.len())),
        ([device], _) => {
            name = Some(named(device).to_owned());
            " retiré".to_owned()
        }
        (devices, _) => format!("{} équipements retirés", count(devices.len())),
    };
    if !report.devices.is_empty() {
        text += &relations::with(report);
    } else if let Some(related) = relations::removed(report) {
        (name, text) = related;
    }
    let undoes = (!text.is_empty()).then_some(now);
    if undoes.is_some() {
        text.push('.');
    }
    let has_more = !report.devices.is_empty() || !report.links.is_empty() || !report.relations.is_empty();
    if has_more {
        text += &area_texts::also(report);
    } else if !report.areas.is_empty() {
        text += &area_texts::also_notes(report);
    }
    let locked = match (report.locked.as_slice(), report.locked_areas) {
        ([], _) => None,
        ([area], 1) => Some(format!(
            "« {} » est verrouillée : elle ne s'efface pas.",
            area_texts::named(area)
        )),
        ([device], _) => Some(format!(
            "« {} » est verrouillé : il ne s'efface pas.",
            named(device)
        )),
        (all, areas) => {
            let all = all.len();
            let (what, they) = match areas {
                0 => ("équipements sont verrouillés", "ils"),
                _ if areas == all => ("zones sont verrouillées", "elles"),
                _ => ("objets sont verrouillés", "ils"),
            };
            Some(format!("{} {what} : {they} ne s'effacent pas.", count(all)))
        }
    };
    if let Some(locked) = locked {
        if !text.is_empty() {
            text.push(' ');
        }
        text += &locked;
    }
    let removes = undoes.is_some();
    (!text.is_empty()).then_some(Notice {
        before: "",
        name,
        text,
        undoes,
        removes,
    })
}

/// Un équipement posé sans pointeur : au centre, ou à la place libre la plus proche. `kind` : le nom de son type.
pub fn placed(kind: &str, name: &str) -> Notice {
    plain(format!("{kind} posé sur le plan : {name}."))
}

/// La dernière ligne de « / » : ce que fait Ctrl+Entrée. `from` : le nom de l'équipement de départ.
pub fn attach_to(from: &str) -> String {
    format!("Poser et relier à {}", named(from))
}

/// Dessous, les ports qu'elle prendrait. `has_ports` : l'équipement de départ en a, libres ou non.
pub fn junction(junction: &Junction, has_ports: bool) -> String {
    let [own, far] = junction.ports.each_ref().map(|port| port_name(Some(port)));
    match (junction.is_added, has_ports) {
        (false, _) => {
            let known = match (junction.is_shared, junction.has_vlans) {
                (false, false) => "",
                (true, false) => " (partagé)",
                (false, true) => " (VLAN déjà réglé)",
                (true, true) => " (partagé, VLAN déjà réglé)",
            };
            format!("Port {own}{known}, vers le port {far}")
        }
        (true, true) => format!("Plus de port libre : {own} sera ajouté"),
        (true, false) => format!("Aucun port : {own} sera ajouté"),
    }
}

/// Le type n'a pas de port, ou pas de prise : la ligne est grisée, et dit pourquoi.
pub const NO_PORT: &str = "Aucun port : se pose sans câble";
/// La même chose, pour un type qui n'a que du Wi-Fi.
pub const WIRELESS: &str = "Sans fil : se pose sans câble";

/// Le schéma, ou l'équipement de départ, est plein.
pub fn full(what: Counted, most: usize) -> String {
    format!("Pas plus de {} {}", count(most), counted(what))
}

/// Un équipement posé déjà relié, à `now`, l'état du document qui en vient. `port` : celui de l'équipement de départ.
pub fn attached(name: &str, from: &str, port: Option<&str>, is_added: bool, now: Version) -> Notice {
    let added = if is_added { " ajouté" } else { "" };
    Notice {
        before: "",
        name: Some(named(name).to_owned()),
        text: format!(
            " posé et relié à {}, port {}{added}.",
            named(from),
            port_name(port)
        ),
        undoes: Some(now),
        removes: false,
    }
}

/// Des équipements copiés.
pub fn copied(devices: usize) -> Notice {
    let devices = count(devices);
    plain(format!(
        "Copié ({devices}) : Ctrl+V pour coller, ici ou dans un autre schéma."
    ))
}

/// La copie est collée. `left` : ce que les originaux avaient, et qu'elle n'a pas.
pub fn pasted(left: Unique) -> Notice {
    plain(format!("Collé{}.", without(left)))
}

/// Copié et collé d'un coup.
pub fn duplicated(left: Unique) -> Notice {
    plain(format!("Dupliqué{}.", without(left)))
}

/// « , sans numéro de série ni nom d'hôte ». Rien si la copie a tout repris.
fn without(left: Unique) -> String {
    let all = [
        (left.serial, "numéro de série"),
        (left.asset_tag, "numéro d'inventaire"),
        (left.hostname, "nom d'hôte"),
        (left.mac, "adresse MAC"),
    ];
    let all: Vec<&str> = all
        .into_iter()
        .filter(|(is, _)| *is)
        .map(|(_, name)| name)
        .collect();
    match all.as_slice() {
        [] => String::new(),
        [only] => format!(", sans {only}"),
        [first @ .., last] => format!(", sans {} ni {last}", first.join(", ")),
    }
}

/// Un équipement a un autre nom.
pub fn renamed(name: &str) -> Notice {
    plain(format!("Renommé : {name}."))
}

/// Une tuile est en main. `kind` : le nom de son type.
pub fn armed(kind: &str) -> Notice {
    plain(format!(
        "{kind} : cliquez sur le plan à l'endroit voulu. Échap pour renoncer."
    ))
}

/// L'arrivée d'un câble est choisie, mais pas encore son port de départ. `start` : le nom du premier équipement.
pub fn port_first(start: &str) -> Notice {
    plain(format!("Choisissez d'abord un port sur {}.", named(start)))
}

/// Près de l'équipement d'où part le câble en main : le port où il est branché.
pub fn starts_at(port: Option<&str>) -> String {
    port.map_or_else(|| "Départ".to_owned(), |port| format!("Départ {port}"))
}

/// Un câble est arrivé. `joined` : l'agrégat où il entre à chaque bout, s'il y en a un.
pub fn connected(joined: [Option<&str>; 2]) -> Notice {
    let named = |bundle: &str| match bundle.trim() {
        "" => "dans un agrégat".to_owned(),
        name => format!("dans l'agrégat {name}"),
    };
    let way = match joined.map(|bundle| bundle.map(named)) {
        [None, None] => String::new(),
        [Some(one), None] | [None, Some(one)] => format!(" : il entre {one}"),
        [Some(one), Some(other)] if one == other => format!(" : il entre {one} aux deux bouts"),
        [Some(one), Some(other)] => format!(" : il entre {one} et {other}"),
    };
    plain(format!("Câble branché{way}."))
}

/// Un bout de câble a changé de port. `left` et `joined` : l'agrégat qu'il quitte et celui où il entre, s'il a changé d'agrégat.
pub fn reconnected(left: Option<&str>, joined: Option<&str>) -> Notice {
    let named = |bundle: &str, known: &str, unknown: &str| match bundle.trim() {
        "" => format!("{unknown} agrégat"),
        name => format!("{known}agrégat {name}"),
    };
    let way = match (left, joined) {
        (None, None) => String::new(),
        (None, Some(joined)) => format!(" : il entre dans {}", named(joined, "l'", "un")),
        (Some(left), None) => format!(" : il sort {}", named(left, "de l'", "d'un")),
        (Some(left), Some(joined)) => {
            let (left, joined) = (named(left, "de l'", "d'un"), named(joined, "à l'", "à un"));
            format!(" : il passe {left} {joined}")
        }
    };
    plain(format!("Câble rebranché{way}."))
}

/// Un bout d'un câble a changé de port sur son équipement, à `now`, l'état du document qui en vient. `port` : le nouveau ; `before` :
/// l'ancien, s'il en avait un ; `bundle` : l'agrégat où l'un a pris la place de l'autre.
pub fn port_changed(
    device: &str,
    (port, before, bundle): (Option<&str>, Option<&str>, Option<&str>),
    now: Version,
) -> Notice {
    let port = port_name(port);
    // Un port sans nom ne dirait rien de plus.
    let before = before.filter(|before| !before.trim().is_empty());
    let before = before.map_or_else(String::new, |before| format!(" au lieu de {before}"));
    let bundle = match bundle.map(str::trim) {
        None => String::new(),
        Some("") => " dans l'agrégat".to_owned(),
        Some(name) => format!(" dans l'agrégat {name}"),
    };
    Notice {
        before: "",
        name: Some(named(device).to_owned()),
        text: format!(" : port {port}{before}{bundle}."),
        undoes: Some(now),
        removes: false,
    }
}

/// Les VLAN d'un câble rebranché ne sont plus les mêmes : d'où ils viennent maintenant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewVlans {
    /// De son nouveau port.
    OfThisPort,
    /// Ce port n'en a pas : de l'autre bout.
    OfTheOtherEnd,
    /// De nulle part.
    None,
}

/// Le même message, qui dit aussi que les VLAN du câble ont changé.
pub fn with_vlans(mut notice: Notice, vlans: Option<NewVlans>) -> Notice {
    notice.text.push_str(match vlans {
        None => "",
        Some(NewVlans::OfThisPort) => " Ses VLAN sont maintenant ceux de ce port.",
        Some(NewVlans::OfTheOtherEnd) => " Ses VLAN sont maintenant ceux de l'autre bout.",
        Some(NewVlans::None) => " Il n'a plus de VLAN.",
    });
    notice
}

/// Le port d'un bout de câble, dans la barre de ce câble.
pub fn port_name(port: Option<&str>) -> &str {
    match port {
        None => "Sans port",
        Some(name) if name.trim().is_empty() => "Sans nom",
        Some(name) => name,
    }
}

/// Le bouton de ce port, tel que le dit le lecteur d'écran : « Port de SW-Core : 1/5 ».
pub fn port_of(device: &str, port: Option<&str>) -> String {
    format!("Port de {} : {}", named(device), port_name(port))
}

/// Le bouton qui montre les ports d'un faisceau : « 2 câbles ».
pub fn cables(links: usize) -> String {
    format!("{} câbles", count(links))
}

/// Le titre du menu des ports, pour un câble en main.
pub fn plug_on(device: &str) -> String {
    format!("Brancher sur {}", named(device))
}

/// Le titre du même menu, pour changer le port d'un câble branché.
pub fn change_port(device: &str) -> String {
    format!("{} : changer de port", named(device))
}

/// Un câble est en main. `start` : l'équipement où il est déjà branché. `is_moved` : c'est le bout d'un câble du schéma. `asked` :
/// l'équipement qui montre ses ports.
pub fn cable_held(
    medium: Option<Medium>,
    start: Option<&str>,
    is_moved: bool,
    asked: Option<&str>,
) -> Notice {
    let start = start.map(named);
    let next = |click: &str| match asked {
        Some(asked) => format!("choisissez le port de {}.", named(asked)),
        None => click.to_owned(),
    };
    let cable = medium.map_or("Câble automatique", called);
    plain(match start {
        Some(start) if is_moved => {
            let next = next("cliquez l'équipement où le brancher.");
            format!("Bout de câble en main (l'autre reste sur {start}) : {next}")
        }
        Some(start) => format!(
            "{cable} branché sur {start} : {}",
            next("cliquez le second équipement.")
        ),
        None => format!("{cable} en main : {}", next("cliquez le premier équipement.")),
    })
}

/// Un câble de ce support, au début d'une phrase.
fn called(medium: Medium) -> &'static str {
    match medium {
        Medium::Copper => "Câble cuivre",
        Medium::SingleModeFiber => "Câble fibre monomode",
        Medium::MultiModeFiber => "Câble fibre multimode",
        Medium::Dac => "Câble DAC",
        Medium::Aoc => "Câble AOC",
        Medium::Radio => "Câble radio",
        Medium::Cellular => "Câble cellulaire",
        Medium::FibreChannel => "Câble Fibre Channel",
        Medium::Usb => "Câble USB",
        Medium::Console => "Câble console",
        Medium::Virtual => "Câble virtuel",
        Medium::Wan => "Câble d'opérateur",
        Medium::HighAvailability => "Câble de haute disponibilité",
        Medium::Custom => "Câble personnalisé",
    }
}

/// Le câble dont les ports décideront, dans le menu des câbles.
pub const AUTOMATIC: &str = "Automatique (d'après les ports)";

/// Les supports que l'on peut choisir, et leur nom, dans l'ordre des menus.
pub const MEDIA: [(Medium, &str); 13] = [
    (Medium::Copper, "Cuivre (Ethernet)"),
    (Medium::SingleModeFiber, "Fibre monomode"),
    (Medium::MultiModeFiber, "Fibre multimode"),
    (Medium::Dac, "Câble DAC"),
    (Medium::Aoc, "Câble AOC"),
    (Medium::Radio, "Liaison radio point à point"),
    (Medium::Cellular, "Cellulaire"),
    (Medium::FibreChannel, "Fibre Channel"),
    (Medium::Usb, "USB"),
    (Medium::Console, "Console"),
    (Medium::Virtual, "Connexion virtuelle"),
    (Medium::Wan, "Interconnexion opérateur / WAN"),
    (Medium::HighAvailability, "Lien de haute disponibilité (HA)"),
];

/// Le nom d'un support, tel que les menus l'écrivent.
pub fn medium_name(medium: Medium) -> &'static str {
    let mut known = MEDIA.iter();
    let known = known.find(|(own, _)| *own == medium);
    known.map_or("Personnalisé", |(_, name)| name)
}

/// L'équipement au bout du câble d'un port pris, s'il est dans le schéma.
pub fn port_towards(port: &PortChoice) -> Option<&str> {
    let is_taken = port.block == Some(PortBlock::Taken);
    port.towards.first().filter(|_| is_taken).map(|name| named(name))
}

/// Ce que le menu écrit sous un port : libre, l'agrégat où entrerait le câble, ou vers qui il va. La flèche qui précède ce nom se
/// dessine : la police ne l'a pas.
pub fn port_state(port: &PortChoice) -> &str {
    let bundle = |name| {
        if str::trim(name).is_empty() {
            "agrégat"
        } else {
            name
        }
    };
    match (port_towards(port), &port.block) {
        (Some(other), _) => other,
        (None, Some(PortBlock::Bundled(name))) => bundle(name),
        (None, Some(PortBlock::OtherEnd)) => "autre bout",
        (None, Some(_)) => "indisponible",
        (None, None) if port.is_own => "ce câble",
        (None, None) if let Some(name) = &port.joins => bundle(name),
        (None, None) if port.kind == PortKind::Fiber => "fibre",
        (None, None) => "libre",
    }
}

/// Un port, tel que le dit le lecteur d'écran : « Port 1/3, occupé, va vers Tel-201 ».
pub fn spoken_port(port: &PortChoice) -> String {
    let name = match port.name.trim() {
        "" => "sans nom",
        _ => &*port.name,
    };
    match &port.block {
        None if port.is_own => format!("Port {name}, ce câble"),
        None => {
            let fiber = if port.kind == PortKind::Fiber {
                ", fibre"
            } else {
                ""
            };
            let bundle = port.joins.as_deref().map(|name| format!(", {}", part_of(name)));
            format!("Port {name}, libre{fiber}{}", bundle.unwrap_or_default())
        }
        Some(PortBlock::Bundled(bundle)) => format!("Port {name}, {}", part_of(bundle)),
        Some(PortBlock::OtherEnd) => format!("Port {name}, ce câble, autre bout"),
        Some(block) => {
            let towards: Vec<&str> = port.towards.iter().map(|other| named(other)).collect();
            if towards.is_empty() {
                format!("Port {name}, indisponible : {}", blocked(block))
            } else {
                format!("Port {name}, occupé, va vers {}", towards.join(", "))
            }
        }
    }
}

/// « fait partie de l'agrégat Po1 ».
fn part_of(bundle: &str) -> String {
    match bundle.trim() {
        "" => "fait partie d'un agrégat".to_owned(),
        name => format!("fait partie de l'agrégat {name}"),
    }
}

/// Un port au début d'une phrase.
fn this_port(name: &str) -> &str {
    match name.trim() {
        "" => "Ce port",
        name => name,
    }
}

/// Pourquoi un port d'agrégat ne se change pas : « 1/1 fait partie de l'agrégat Po1. »
pub fn port_bundled(port: &str, bundle: &str) -> Notice {
    Notice {
        before: "",
        name: Some(this_port(port).to_owned()),
        ..plain(format!(" {}.", part_of(bundle)))
    }
}

/// Pourquoi un port pris ne se choisit pas, et quoi faire : dans sa bulle, et quand on le choisit quand même. `None` s'il n'y a pas de
/// câble à déplacer dans ce schéma.
pub fn port_taken(port: &PortChoice) -> Option<Notice> {
    let name = this_port(&port.name);
    match &port.block {
        Some(PortBlock::Bundled(bundle)) => return Some(port_bundled(name, bundle)),
        Some(PortBlock::OtherEnd) => {
            return Some(Notice {
                before: "",
                name: Some(name.to_owned()),
                ..plain(" est l'autre bout de ce câble.".to_owned())
            });
        }
        _ => {}
    }
    let towards = port_towards(port)?;
    Some(Notice {
        before: "",
        name: Some(format!("{name} est pris")),
        ..plain(format!(
            " par le câble vers {towards}. Déplacez d'abord ce câble."
        ))
    })
}

/// Combien de ports sont libres : « 26 ports libres sur 28 ».
pub fn free_ports(free: usize, all: usize) -> String {
    let all = count(all);
    match free {
        0 => format!("Aucun port libre sur {all}"),
        1 => format!("1 port libre sur {all}"),
        _ => format!("{} ports libres sur {all}", count(free)),
    }
}

/// Pourquoi un port ne prend pas de câble.
pub fn blocked(block: &PortBlock) -> String {
    match block {
        PortBlock::Taken => "déjà occupé par un câble.".to_owned(),
        PortBlock::InAggregate(name) => format!("membre de l'agrégat « {name} », déjà câblé."),
        PortBlock::Bundled(name) => format!("{}.", part_of(name)),
        PortBlock::OtherEnd => "déjà l'autre bout de ce câble.".to_owned(),
        PortBlock::OnOtherPage => "déjà occupé par un câble, sur une autre page.".to_owned(),
        PortBlock::Radio => "un port radio se relie par une association, pas par un câble.".to_owned(),
        PortBlock::Logical => "port logique : pas de câble.".to_owned(),
    }
}

/// Une action refusée : rien n'a changé.
pub fn refused(refused: &Refused) -> Notice {
    if let Refused::Command(Refusal::PortBlocked {
        port,
        block: PortBlock::Bundled(bundle),
        ..
    }) = refused
    {
        return port_bundled(port, bundle);
    }
    if let Refused::Command(refusal) = refused
        && let Some(notice) = relations::refusal(refusal)
    {
        return notice;
    }
    plain(match refused {
        Refused::Command(Refusal::SamePort) => "Un port ne peut pas être relié à lui-même.".to_owned(),
        Refused::Command(Refusal::SameDevice) => "Un câble relie deux équipements différents.".to_owned(),
        Refused::Command(Refusal::PortBlocked { side, port, block }) => {
            let side = match side {
                Side::Source => "source",
                Side::Destination => "destination",
            };
            format!("Port {side} « {port} » : {}", blocked(block))
        }
        Refused::Command(Refusal::EmptyName) => "Un équipement doit avoir un nom.".to_owned(),
        Refused::Command(Refusal::NameTooLong) => format!("Un nom a {MAX_NAME} caractères au plus."),
        Refused::Command(Refusal::TooMany { what, most }) => {
            format!(
                "Rien n'a été ajouté : un schéma a {} {} au plus.",
                count(*most),
                counted(*what)
            )
        }
        other => match other {
            Refused::Command(refusal) => details::refusal(refusal)
                .or_else(|| area_texts::refusal(refusal))
                .or_else(|| note_texts::refusal(refusal))
                .or_else(|| arrange::refusal(refusal))
                .or_else(|| page_texts::refusal(refusal)),
            _ => None,
        }
        .unwrap_or_else(|| format!("Rien n'a changé : cette action a échoué ({}).", refused.code())),
    })
}

fn counted(what: Counted) -> &'static str {
    match what {
        Counted::Devices => "équipements",
        Counted::Links => "câbles",
        Counted::Aggregates => "agrégats",
        Counted::Interfaces => "ports",
        Counted::Waypoints => "points de passage",
        Counted::Pages => "pages",
        Counted::Presences => "équipements, comptés sur chaque page",
        Counted::Traces => "tracés de câbles hors de leur page",
        Counted::Areas => "zones",
        Counted::Notes => "textes et notes",
        Counted::Relations => "relations",
    }
}

pub(crate) fn plain(text: String) -> Notice {
    Notice {
        before: "",
        name: None,
        text,
        undoes: None,
        removes: false,
    }
}

/// Ce qui est choisi, en un mot : « 3 éléments ».
pub fn elements(chosen: usize) -> String {
    match chosen {
        0 => "Aucun élément".to_owned(),
        1 => "1 élément".to_owned(),
        _ => format!("{} éléments", count(chosen)),
    }
}

/// Un nombre, ses milliers séparés par une espace insécable.
pub fn count(number: usize) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (rank, digit) in digits.chars().enumerate() {
        if rank > 0 && (digits.len() - rank).is_multiple_of(3) {
            text.push('\u{202f}');
        }
        text.push(digit);
    }
    text
}

/// Un équipement peut n'avoir aucun nom.
pub fn named(name: &str) -> &str {
    if name.trim().is_empty() {
        "Équipement sans nom"
    } else {
        name
    }
}

/// Un équipement, tel que le dit le lecteur d'écran : « SW-Core, Switch de cœur (core), 10.0.99.1, choisi ».
pub(crate) fn spoken_device(device: &Device, chosen: bool) -> String {
    let kind = kyf_catalog::find_or_generic(&device.kind).name;
    let mut parts = vec![named(&device.name), kind];
    parts.extend(device.shown_address());
    parts.extend(device.locked.then_some("verrouillé"));
    parts.extend(chosen.then_some("choisi"));
    parts.join(", ")
}

/// La page que l'on regarde, en y arrivant : « Page 3 sur 4 : Étage 1. »
pub(crate) fn spoken_page(document: &Document, page: usize) -> String {
    let name = kyf_edit::page_name(document, page);
    format!("Page {} sur {} : {name}.", page + 1, document.page_count())
}

/// Un câble : « Câble entre SW-Core (1/1) et SW-Etage2 (1/48), fibre multimode, choisi ». Les interfaces distinguent des câbles
/// parallèles.
pub(crate) fn spoken_link(document: &Document, link: &Link, chosen: bool) -> String {
    let end = |end: &End| {
        let device = document.device(&end.device);
        let name = named(device.map_or("", |device| &device.name));
        let port = device.and_then(|device| {
            let mut ports = device.interfaces.iter();
            ports.find(|port| Some(&port.id) == end.interface.as_ref())
        });
        match port.map(|port| port.name.trim()) {
            Some(port) if !port.is_empty() => format!("{name} ({port})"),
            _ => name.to_owned(),
        }
    };
    let (a, b) = (end(&link.a), end(&link.b));
    let chosen = if chosen { ", choisi" } else { "" };
    format!("Câble entre {a} et {b}, {}{chosen}", medium(link.medium))
}

/// Le nom court d'un support, seul sur sa ligne : « Fibre multimode ».
pub fn short_medium(own: Medium) -> String {
    let mut letters = medium(own).chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).collect()
}

/// Le support d'un câble, dans une phrase.
fn medium(medium: Medium) -> &'static str {
    match medium {
        Medium::Copper => "cuivre",
        Medium::SingleModeFiber => "fibre monomode",
        Medium::MultiModeFiber => "fibre multimode",
        Medium::Dac => "câble DAC",
        Medium::Aoc => "câble AOC",
        Medium::Radio => "liaison radio",
        Medium::Cellular => "réseau cellulaire",
        Medium::FibreChannel => "Fibre Channel",
        Medium::Usb => "USB",
        Medium::Console => "console",
        Medium::Virtual => "connexion virtuelle",
        Medium::Wan => "liaison d'opérateur",
        Medium::HighAvailability => "haute disponibilité",
        Medium::Custom => "support personnalisé",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(devices: &[&str], links: usize, locked: &[&str]) -> Option<String> {
        let all = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
        let report = Report {
            devices: all(devices),
            links: vec![["SW-Core".to_owned(), "SW-Etage2".to_owned()]; links],
            locked: all(locked),
            ..Report::default()
        };
        let now = Version::next();
        let notice = removed(&report, now)?;
        let is_undoable = !devices.is_empty() || links > 0;
        assert_eq!(notice.undoes, is_undoable.then_some(now));
        assert_eq!(
            notice.name.as_deref(),
            devices.first().copied().filter(|_| devices.len() == 1)
        );
        Some(notice.to_string())
    }

    #[test]
    fn le_message_compte_et_s_accorde() {
        let one = |links| said(&["SW-Etage1"], links, &[]).unwrap();
        assert_eq!(one(0), "SW-Etage1 retiré.");
        assert_eq!(one(1), "SW-Etage1 retiré, avec 1 câble.");
        assert_eq!(one(3), "SW-Etage1 retiré, avec 3 câbles.");
        let three = |links| said(&["A", "B", "C"], links, &[]).unwrap();
        assert_eq!(three(0), "3 équipements retirés.");
        assert_eq!(three(1), "3 équipements retirés, avec 1 câble.");
        assert_eq!(three(5), "3 équipements retirés, avec 5 câbles.");
        assert_eq!(three(12_345), "3 équipements retirés, avec 12\u{202f}345 câbles.");
        assert_eq!(
            said(&[], 1, &[]).unwrap(),
            "Câble entre SW-Core et SW-Etage2 retiré."
        );
        assert_eq!(said(&[], 2, &[]).unwrap(), "2 câbles retirés.");
        assert_eq!(said(&[], 0, &[]), None);
    }

    #[test]
    fn le_message_dit_ce_qui_est_verrouille() {
        let locked = "« FW-1 » est verrouillé : il ne s'efface pas.";
        assert_eq!(said(&[], 0, &["FW-1"]).unwrap(), locked);
        let both = said(&["SW-Etage1"], 1, &["FW-1"]).unwrap();
        assert_eq!(both, format!("SW-Etage1 retiré, avec 1 câble. {locked}"));
        assert_eq!(
            said(&[], 0, &["FW-1", "FW-2"]).unwrap(),
            "2 équipements sont verrouillés : ils ne s'effacent pas."
        );
    }

    #[test]
    fn les_elements_se_comptent() {
        assert_eq!(
            [0, 1, 3].map(elements),
            ["Aucun élément", "1 élément", "3 éléments"]
        );
        assert_eq!(
            [1, 999, 1_000, 1_234_567].map(count),
            ["1", "999", "1\u{202f}000", "1\u{202f}234\u{202f}567"]
        );
    }
}
