//! Réunir des câbles ou des ports en agrégat, puis le régler : ce que le tiroir en montre et ses phrases.

use super::port_list::signed;
use super::{cut, device_named, port_named, quoted};
use crate::plan::Version;
use crate::texts::{Notice, count, plain};
use kyf_edit::{
    BundleEnd, Command, Ids, PortBlock, Refusal, Report, aggregate_of, bundle_ends, bundle_ports, far_end,
    member_choices, plan, port_of, vlan_owner,
};
use kyf_model::{
    Aggregate, Document, End, Interface, Lacp, Link, MAX_MEMBERS, MAX_SHORT_TEXT, Medium, ObjectId,
    PortVlans, Speed, one_line,
};
use std::collections::{HashMap, HashSet};

/// Le bouton et la ligne de menu qui ouvrent la réunion.
pub const UNITE: &str = "Réunir en agrégat…";
/// Le bouton qui la fait.
pub const UNITE_NOW: &str = "Réunir";
/// Celui qui y renonce.
pub const NOT_NOW: &str = "Annuler";
/// Le nom d'un seul agrégat.
pub const BUNDLE_NAME: &str = "Nom de l'agrégat";
/// La rubrique des agrégats d'un équipement.
pub const BUNDLES: &str = "Agrégats";
/// La liste de ses ports.
pub const MEMBERS: &str = "Ports";
/// Le bouton qui en défait un.
pub const UNBUNDLE: &str = "Défaire l'agrégat";

/// Comment un agrégat se négocie.
pub const NEGOTIATION: &str = "Négociation";
/// Quand personne ne l'a dit : ni le fichier, ni un choix.
const UNSAID: &str = "Non précisé";
/// Sous les choix, quand le fichier en dit un que cette version ne connaît pas. Aucun n'est alors retenu.
pub const NEWER_NEGOTIATION: &str = "Valeur d'une version plus récente";
/// Les choix d'un agrégat à faire : LACP l'écrit « actif » aux deux bouts. Le dernier vaut tant que rien n'est choisi.
pub const NEW_NEGOTIATIONS: [(Option<Lacp>, &str); 3] = [
    (Some(Lacp::Active), "LACP"),
    (Some(Lacp::Static), "Statique"),
    (None, UNSAID),
];
/// Les choix d'un agrégat fait.
pub const NEGOTIATIONS: [(Option<Lacp>, &str); 4] = [
    (Some(Lacp::Active), "LACP actif"),
    (Some(Lacp::Passive), "LACP passif"),
    (Some(Lacp::Static), "Statique"),
    (None, UNSAID),
];

/// Un câble parmi ceux que l'on a choisis.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CableLine {
    /// Le câble.
    pub id: ObjectId,
    /// Son support.
    pub medium: Medium,
    /// Ses ports : « 1/3 — 1/1 ».
    pub ports: String,
    /// Ses VLAN, comme sur le plan : « T 10,40,99 ». Vide s'il n'en a pas.
    pub vlans: String,
}

/// Plusieurs câbles choisis.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cables {
    /// « SW-Core — SW-Etage1 », s'ils relient tous les deux mêmes équipements. Vide sinon.
    pub between: String,
    /// Chacun, dans l'ordre du schéma.
    pub lines: Vec<CableLine>,
}

/// Ce que l'on peut réunir.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Union {
    /// L'agrégat d'un bout, puis celui de l'autre s'il peut se faire aussi.
    pub ends: Vec<UnionEnd>,
    /// Ce qui se dit sans empêcher : pour le premier bout seul, puis pour les deux.
    notes: [Vec<String>; 2],
}

/// Un bout de ce que l'on peut réunir.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnionEnd {
    /// Ses ports, et le nom proposé.
    pub end: BundleEnd,
    /// Le nom de l'équipement.
    pub device: String,
    /// Ses ports : « 1/1 et 1/2 ».
    pub ports: String,
}

impl UnionEnd {
    /// Le nom de son champ : « Nom sur SW-Core ».
    pub fn label(&self) -> String {
        format!("Nom sur {}", quoted(&self.device))
    }

    /// La case qui réunit aussi ce bout : « Aussi sur SW-Etage1 : 1/1 et 1/2 ». `name` : le nom écrit pour l'autre bout ; s'il est pris ici,
    /// elle dit lequel viendra.
    pub fn offer(&self, document: &Document, name: &str) -> String {
        let text = format!("Aussi sur {} : {}", quoted(&self.device), self.ports);
        match self.named(document, name) {
            own if own == one_line(name) => text,
            own => format!("{text}, sous le nom {own}"),
        }
    }

    /// Le nom de cet agrégat quand un seul s'écrit pour les deux bouts : le même, ou le premier libre s'il est pris ici.
    pub fn named(&self, document: &Document, name: &str) -> String {
        let end = BundleEnd {
            name: name.to_owned(),
            ..self.end.clone()
        };
        match try_it(document, vec![end]) {
            Err(Refusal::BundleNameTaken { .. }) => self.end.name.clone(),
            _ => one_line(name),
        }
    }
}

impl Union {
    /// Ce qui se dit sans empêcher. `both` : l'autre bout se réunit aussi.
    pub fn notes(&self, both: bool) -> &[String] {
        &self.notes[usize::from(both)]
    }

    /// La commande qui la fait, avec un nom par bout et une même négociation. Un bout sans nom n'est pas réuni.
    pub fn command(&self, names: &[String], lacp: Option<Lacp>) -> Command {
        let ends = self.ends.iter().zip(names);
        let ends = ends.map(|(own, name)| BundleEnd {
            name: name.clone(),
            ..own.end.clone()
        });
        Command::Bundle {
            ends: ends.collect(),
            lacp,
        }
    }

    /// Le premier nom qui ne va pas, et pourquoi.
    pub fn refusal(&self, document: &Document, names: &[String]) -> Option<(usize, String)> {
        let mut ends = self.ends.iter().zip(names).enumerate();
        ends.find_map(|(rank, (own, name))| {
            let end = BundleEnd {
                name: name.clone(),
                ..own.end.clone()
            };
            let refused = try_it(document, vec![end]).err()?;
            Some((rank, sentence(&refused)))
        })
    }
}

/// Ce que ferait cette réunion, sans la faire.
fn try_it(document: &Document, ends: Vec<BundleEnd>) -> Result<(), Refusal> {
    let command = Command::Bundle { ends, lacp: None };
    plan(document, &command, &mut Ids::seeded(0)).map(|_| ())
}

/// Ces câbles, tels que le tiroir les liste.
pub fn cables(document: &Document, links: &[ObjectId]) -> Cables {
    let chosen: HashSet<&ObjectId> = links.iter().collect();
    let links: Vec<&Link> = document
        .links()
        .iter()
        .filter(|link| chosen.contains(&link.id))
        .collect();
    let left = links.first().map(|link| [&link.a.device, &link.b.device]);
    let is_same = |link: &&Link| {
        left.is_some_and(|[a, b]| {
            [&link.a.device, &link.b.device] == [a, b] || [&link.b.device, &link.a.device] == [a, b]
        })
    };
    let between = left.filter(|_| links.iter().all(is_same));
    let between = between.map(|ends| ends.map(|end| device_of(document, end)).join(" — "));
    let line = |link: &&Link| {
        // Tous dans le même sens, pour que leurs ports se lisent en colonnes.
        let turns = between.is_some() && left.is_some_and(|[a, _]| link.a.device != *a);
        let ends = if turns {
            [&link.b, &link.a]
        } else {
            [&link.a, &link.b]
        };
        let port = |end: &End| {
            port_of(document, end).map_or_else(|| "sans port".to_owned(), |port| port_named(&port.name))
        };
        CableLine {
            id: link.id.clone(),
            medium: link.medium,
            ports: ends.map(port).join(" — "),
            vlans: vlans_of(document, link),
        }
    };
    Cables {
        lines: links.iter().map(line).collect(),
        between: between.unwrap_or_default(),
    }
}

/// Ce que l'étiquette du plan dirait de ce câble. Deux bouts différents : « différents ».
fn vlans_of(document: &Document, link: &Link) -> String {
    let own = |end: &End| {
        let port = port_of(document, end)?;
        let vlans = vlans_on(document, &end.device, &port.id, port.vlans.as_ref());
        Some(vlans.map(signed).unwrap_or_default())
    };
    match (own(&link.a), own(&link.b)) {
        (Some(a), Some(b)) if a == b => a,
        (Some(_), Some(_)) => "différents".to_owned(),
        // Un bout sans port n'en dit rien.
        _ => String::new(),
    }
}

/// Les VLAN qui comptent pour ce port : ceux de son agrégat, s'il en suit un.
fn vlans_on<'a>(
    document: &'a Document,
    device: &ObjectId,
    port: &ObjectId,
    own: Option<&'a PortVlans>,
) -> Option<&'a PortVlans> {
    vlan_owner(document, device, port).map_or(own, |owner| owner.vlans.as_ref())
}

fn device_of(document: &Document, id: &ObjectId) -> String {
    device_named(document.device(id).map_or("", |device| &device.name))
}

/// Un agrégat qui réunit déjà tous les câbles choisis, d'un côté.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct United {
    /// L'équipement.
    pub device: ObjectId,
    /// L'agrégat.
    pub bundle: ObjectId,
    /// « Po1 de SW-Core ».
    pub text: String,
}

/// Les agrégats qui réunissent déjà tous ces câbles : aucun, celui d'un bout, ou les deux.
pub fn already(document: &Document, links: &[ObjectId]) -> Vec<United> {
    let chosen: HashSet<&ObjectId> = links.iter().collect();
    let links = document.links().iter().filter(|link| chosen.contains(&link.id));
    let mut common: Option<HashSet<&ObjectId>> = None;
    for link in links {
        let own = [&link.a, &link.b].into_iter();
        let own = own
            .filter_map(|end| Some(&aggregate_of(document, end)?.1.id))
            .collect();
        common = Some(match common {
            Some(all) => &all & &own,
            None => own,
        });
        if common.as_ref().is_some_and(HashSet::is_empty) {
            break;
        }
    }
    let common = common.unwrap_or_default();
    let own = document
        .aggregates()
        .iter()
        .filter(|one| common.contains(&one.id));
    own.map(|one| {
        let device = device_of(document, &one.device);
        United {
            device: one.device.clone(),
            bundle: one.id.clone(),
            text: match &*quoted(&one.name) {
                "" => device,
                name => format!("{name} de {device}"),
            },
        }
    })
    .collect()
}

/// Ce qui réunirait ces câbles, à leurs deux bouts.
///
/// # Errors
/// La phrase qui dit pourquoi ils ne se réunissent pas.
pub fn unite_cables(document: &Document, links: &[ObjectId]) -> Result<Union, String> {
    let ends = bundle_ends(document, &links.iter().collect()).map_err(|refused| sentence(&refused))?;
    try_it(document, ends.to_vec()).map_err(|refused| sentence(&refused))?;
    Ok(union(document, ends.to_vec()))
}

/// Ce qui réunirait ces ports d'un équipement, et l'autre bout de leurs câbles s'il peut l'être aussi.
///
/// # Errors
/// La phrase qui dit pourquoi ils ne se réunissent pas.
pub fn unite_ports(document: &Document, device: &ObjectId, ports: &[ObjectId]) -> Result<Union, String> {
    let ports = ports.iter().cloned().collect();
    let own = bundle_ports(document, device, &ports).map_err(|refused| sentence(&refused))?;
    try_it(document, vec![own.clone()]).map_err(|refused| sentence(&refused))?;
    let far = far_end(document, &own).filter(|far| try_it(document, vec![far.clone()]).is_ok());
    Ok(union(document, [own].into_iter().chain(far).collect()))
}

fn union(document: &Document, ends: Vec<BundleEnd>) -> Union {
    Union {
        notes: [1, 2].map(|count| doubts(document, &ends[..count.min(ends.len())])),
        ends: ends
            .into_iter()
            .map(|end| UnionEnd {
                device: device_of(document, &end.device),
                ports: names(document, &end.device, &end.ports, " et "),
                end,
            })
            .collect(),
    }
}

/// Ce qui diffère entre les ports de ces bouts. Les VLAN qui ne seront pas gardés se disent ici, avant.
fn doubts(document: &Document, ends: &[BundleEnd]) -> Vec<String> {
    let (mut kept, mut speeds) = (Vec::new(), false);
    for (rank, end) in ends.iter().enumerate() {
        let Some(device) = document.device(&end.device) else {
            continue;
        };
        let ports: HashMap<&ObjectId, _> = device.interfaces.iter().map(|port| (&port.id, port)).collect();
        let ports: Vec<_> = end.ports.iter().filter_map(|port| ports.get(port)).collect();
        let differs = ports.windows(2).any(|pair| pair[0].vlans != pair[1].vlans);
        let first = ports.iter().find(|port| port.vlans.is_some());
        if let Some(first) = first.filter(|_| differs) {
            let whose = if rank > 0 && kept.is_empty() {
                format!(" de {}", quoted(&device_named(&device.name)))
            } else {
                String::new()
            };
            kept.push(format!("{}{whose}", port_named(&first.name)));
        }
        let mut known: Vec<Speed> = ports.iter().filter_map(|port| port.speed).collect();
        known.dedup();
        speeds |= known.len() > 1;
    }
    let vlans = match &*kept {
        [] => None,
        [one] => Some(format!("VLAN différents : ceux du port {one} seront gardés.")),
        all => Some(format!(
            "VLAN différents : ceux des ports {} seront gardés.",
            all.join(" et ")
        )),
    };
    let speeds = speeds.then(|| "Débits différents : un agrégat attend des ports pareils.".to_owned());
    vlans.into_iter().chain(speeds).collect()
}

/// Combien de signes d'une liste de VLAN se citent au plus.
const MOST_LISTED: usize = 30;

/// Combien de ports se nomment au plus dans une phrase.
const MOST_NAMED: usize = 4;

/// « 1/1, 1/2 et 1/3 » : `last` est ce qui précède le dernier.
fn names(document: &Document, device: &ObjectId, ports: &[ObjectId], last: &str) -> String {
    let own = document.device(device);
    let names: HashMap<&ObjectId, &str> = own
        .into_iter()
        .flat_map(|device| &device.interfaces)
        .map(|port| (&port.id, &*port.name))
        .collect();
    let all: Vec<String> = ports
        .iter()
        .map(|port| port_named(names.get(port).copied().unwrap_or_default()))
        .collect();
    match &*all {
        [] => String::new(),
        [one] => one.clone(),
        many if many.len() > MOST_NAMED => {
            let shown = &many[..MOST_NAMED - 1];
            let more = many.len() - shown.len();
            format!("{} et {} autres", shown.join(", "), count(more))
        }
        [start @ .., end] => format!("{}{last}{end}", start.join(", ")),
    }
}

/// Un agrégat d'un équipement, dans l'onglet Ports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BundleLine {
    /// L'agrégat.
    pub id: ObjectId,
    /// Son nom, tel que son champ l'écrit.
    pub name: String,
    /// Le même, ou ce qui en tient lieu.
    pub title: String,
    /// « 2 ports ».
    pub size: String,
    /// Ses ports : « 1/3, 1/4 ».
    pub ports: String,
    /// Où il mène : « SW-Etage1 · Po1 ». Vide sans câble.
    pub towards: String,
    /// Comment il se négocie.
    pub lacp: Option<Lacp>,
}

impl BundleLine {
    /// Ce qu'en dit le lecteur d'écran.
    pub fn spoken(&self) -> String {
        let mut text = format!("Agrégat {}, {}", self.title, self.size);
        if !self.towards.is_empty() {
            text += &format!(", relié à {}", self.towards);
        }
        text
    }
}

/// Les agrégats de cet équipement, dans l'ordre du schéma.
pub fn bundles(document: &Document, device: &ObjectId) -> Vec<BundleLine> {
    let own = document.aggregates().iter().filter(|one| one.device == *device);
    own.map(|one| {
        let members: HashSet<&ObjectId> = one.members.iter().collect();
        let mut far: Vec<&End> = Vec::new();
        for link in document.links() {
            for (here, other) in [(&link.a, &link.b), (&link.b, &link.a)] {
                let is_here = here.device == *device;
                if is_here && here.interface.as_ref().is_some_and(|port| members.contains(port)) {
                    far.push(other);
                }
            }
        }
        let name = one_line(&one.name);
        BundleLine {
            id: one.id.clone(),
            title: if name.is_empty() {
                "sans nom".to_owned()
            } else {
                name.clone()
            },
            name,
            size: ports_count(one.members.len()),
            ports: names(document, device, &one.members, ", "),
            towards: towards(document, &far),
            lacp: one.lacp,
        }
    })
    .collect()
}

/// L'équipement d'en face, et son agrégat si tous les câbles y vont.
fn towards(document: &Document, far: &[&End]) -> String {
    let Some(first) = far.first() else {
        return String::new();
    };
    let mut others: Vec<&ObjectId> = far.iter().map(|end| &end.device).collect();
    others.sort_unstable();
    others.dedup();
    if others.len() > 1 {
        return format!("{} équipements", count(others.len()));
    }
    let name = device_of(document, &first.device);
    let bundle = aggregate_of(document, first).map(|(_, one)| one);
    let is_whole = far
        .iter()
        .all(|end| aggregate_of(document, end).map(|(_, one)| &one.id) == bundle.map(|one| &one.id));
    match bundle.filter(|_| is_whole).map(|one| quoted(&one.name)) {
        Some(bundle) if !bundle.is_empty() => format!("{name} · {bundle}"),
        _ => name,
    }
}

fn ports_count(ports: usize) -> String {
    match ports {
        1 => "1 port".to_owned(),
        ports => format!("{} ports", count(ports)),
    }
}

/// Un port que l'agrégat réunit ou pourrait réunir.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    /// Le port.
    pub id: ObjectId,
    /// Son nom.
    pub name: String,
    /// Il y est.
    pub is_in: bool,
    /// Pourquoi il ne peut ni entrer ni sortir.
    pub why: Option<String>,
}

/// Les ports de l'équipement de cet agrégat, dans l'ordre où ils se lisent.
pub fn members(document: &Document, bundle: &ObjectId) -> Vec<Member> {
    let all = member_choices(document, bundle).unwrap_or_default();
    all.into_iter()
        .map(|choice| Member {
            id: choice.id,
            name: super::whole_port_name(&choice.name),
            is_in: choice.is_in,
            why: choice.block.as_ref().map(|refused| match refused {
                // Ils sont tous du même équipement.
                Refusal::InBundle { port, bundle, .. } => inside(port, bundle, ""),
                refused => sentence(refused),
            }),
        })
        .collect()
}

/// La commande qui fait entrer ou sortir ce port.
pub fn turn_member(bundle: &ObjectId, all: &[Member], port: &ObjectId) -> Command {
    let own = all.iter().filter(|one| one.is_in != (one.id == *port));
    Command::SetMembers {
        bundle: bundle.clone(),
        ports: own.map(|one| one.id.clone()).collect(),
    }
}

/// Un port entre dans l'agrégat ou en sort avec des VLAN à lui, et le plan en montre d'autres : à dire une fois que c'est fait. `None` :
/// rien n'est remplacé ni mis de côté.
pub fn entry_notice(document: &Document, command: &Command) -> Option<Notice> {
    let Command::SetMembers { bundle, ports } = command else {
        return None;
    };
    let own = document.aggregates().iter().find(|one| one.id == *bundle)?;
    let device = document.device(&own.device)?;
    let said = device.interfaces.iter().find_map(|port| {
        let (was, is_in) = (own.members.contains(&port.id), ports.contains(&port.id));
        let vlans = port.vlans.as_ref().filter(|_| was != is_in)?;
        let name = port_named(&port.name);
        if replaces(document, own, port) {
            // Celle d'un trunk ne compte pas sur le plan, mais elle s'efface aussi : elle se dit.
            let kept = own.vlans.as_ref().and_then(|own| own.voice);
            let voice = vlans.voice.filter(|voice| kept != Some(*voice));
            let rest = PortVlans {
                voice: None,
                ..vlans.clone()
            };
            let old = match (&*cut(&signed(&rest), MOST_LISTED), voice) {
                ("", None) => "des siens".to_owned(),
                ("", Some(voice)) => format!("de la voix {voice}"),
                (old, None) => format!("de {old}"),
                (old, Some(voice)) => format!("de {old} et de la voix {voice}"),
            };
            return Some(format!(
                "Le port {name} prend les VLAN de l'agrégat, à la place {old}."
            ));
        }
        (is_in && own.vlans.is_none())
            .then(|| format!("Le port {name} garde ses VLAN, sans effet dans l'agrégat."))
    });
    said.map(plain)
}

/// Vrai si ce port, en entrant ou en sortant, laisse ses VLAN pour ceux de cet agrégat.
fn replaces(document: &Document, own: &Aggregate, port: &Interface) -> bool {
    // Celui qui suit un autre agrégat ne prend pas ceux de celui-ci.
    let follows = vlan_owner(document, &own.device, &port.id).is_none_or(|one| one.id == own.id);
    follows && own.vlans.is_some() && port.vlans.is_some() && port.vlans != own.vlans
}

/// Après « Réunir » : « Agrégat Po1 créé, avec 2 câbles. » `ends` : ce qui a été réuni.
pub fn united(document: &Document, report: &Report, ends: &[BundleEnd]) -> Notice {
    let mut all: Vec<String> = report.aggregates.iter().map(|name| quoted(name)).collect();
    all.dedup();
    let (name, made) = match &*all {
        [one] => (format!("Agrégat {one}"), "créé"),
        all => (format!("Agrégats {}", all.join(" et ")), "créés"),
    };
    let ports = ends.first().map_or(0, |end| end.ports.len());
    let wired = ends.first().map_or(0, |own| {
        let is_own = |end: &End| {
            let port = end.interface.as_ref();
            end.device == own.device && port.is_some_and(|port| own.ports.contains(port))
        };
        let links = document.links().iter();
        links.filter(|link| is_own(&link.a) || is_own(&link.b)).count()
    });
    let what = if wired == ports {
        crate::texts::cables(wired)
    } else {
        ports_count(ports)
    };
    Notice {
        name: Some(name),
        ..plain(format!(" {made}, avec {what}."))
    }
}

/// Après « Défaire l'agrégat ». `before` : le schéma d'avant ; `now` : l'état d'après, que « Annuler » défait.
pub fn unbundled(before: &Document, bundle: &ObjectId, now: Version) -> Option<Notice> {
    let own = before.aggregates().iter().find(|one| one.id == *bundle)?;
    let ports = before
        .device(&own.device)
        .into_iter()
        .flat_map(|device| &device.interfaces);
    let ports: Vec<_> = ports.filter(|port| own.members.contains(&port.id)).collect();
    let replaced = ports.iter().any(|port| replaces(before, own, port));
    let kept = match (own.members.len(), &own.vlans) {
        (_, None) if ports.iter().all(|port| port.vlans.is_none()) => String::new(),
        (1, None) => " Son port garde ses VLAN.".to_owned(),
        (_, None) => " Ses ports gardent leurs VLAN.".to_owned(),
        (1, _) if replaced => " Son port prend ses VLAN, à la place des siens.".to_owned(),
        (1, _) => " Son port garde ses VLAN.".to_owned(),
        (count, _) if replaced => format!(
            " Ses {} prennent ses VLAN, à la place des leurs.",
            ports_count(count)
        ),
        (count, _) => format!(" Ses {} gardent ses VLAN.", ports_count(count)),
    };
    Some(Notice {
        name: Some(format!("Agrégat {}", quoted(&own.name)).trim_end().to_owned()),
        undoes: Some(now),
        removes: true,
        ..plain(format!(" défait.{kept}"))
    })
}

/// Pourquoi cet agrégat ne se fait pas, ou ne change pas. `None` : ce refus n'est pas d'ici.
pub(super) fn refusal(refusal: &Refusal) -> Option<String> {
    Some(match refusal {
        Refusal::InBundle { port, bundle, device } => {
            let device = format!(" de {}", quoted(&device_named(device)));
            inside(port, bundle, &device)
        }
        Refusal::TooFewMembers => "Un agrégat réunit au moins deux ports.".to_owned(),
        Refusal::TooManyMembers => format!("Un agrégat a {MAX_MEMBERS} ports au plus."),
        Refusal::EmptyBundleName => "Un agrégat doit avoir un nom.".to_owned(),
        Refusal::BundleNameTooLong => {
            format!("Un nom d'agrégat a {MAX_SHORT_TEXT} caractères au plus.")
        }
        Refusal::BundleNameTaken { device, name } => format!(
            "{} a déjà un agrégat {}.",
            quoted(&device_named(device)),
            quoted(name)
        ),
        Refusal::NotBundled { port, block } => {
            let port = port_named(port);
            match block {
                PortBlock::Radio => format!("Le port {port} est un port radio : pas d'agrégat."),
                PortBlock::Logical => format!("Le port {port} est un port logique : pas d'agrégat."),
                _ => format!("Le port {port} a plusieurs câbles : pas d'agrégat."),
            }
        }
        Refusal::LinksApart => "Ces câbles ne relient pas les deux mêmes équipements.".to_owned(),
        _ => return None,
    })
}

/// `of` : « de SW-Core », ou rien quand on le sait déjà.
fn inside(port: &str, bundle: &str, of: &str) -> String {
    let port = port_named(port);
    match &*quoted(bundle) {
        "" => format!("Le port {port}{of} est déjà dans un agrégat."),
        bundle => format!("Le port {port}{of} est déjà dans l'agrégat {bundle}."),
    }
}

/// La phrase d'un refus, quel qu'il soit.
fn sentence(refused: &Refusal) -> String {
    crate::texts::refused(&crate::session::Refused::Command(refused.clone())).to_string()
}
