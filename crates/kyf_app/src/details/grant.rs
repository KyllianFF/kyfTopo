//! « Ajouter » un VLAN à des ports d'un équipement (planche 2T) : quels ports, et ce que cela change, dit avant de l'écrire.

use super::network::{ports as ports_count, said};
use super::{port_named, quoted};
use crate::legend::{declared, tagged};
use crate::review::{VlanSet, voice};
use crate::texts::count;
use kyf_edit::{Command, PortSetting, VlanSetting, vlans_after};
use kyf_model::{Aggregate, Device, Document, ObjectId, PortMode, PortVlans, VlanId, fold, one_line};
use std::collections::{HashMap, HashSet};
use std::fmt;

/// Ce que « Ajouter » dit au lecteur d'écran, et le titre de son formulaire.
pub const GRANT: &str = "Ajouter un VLAN à des ports";
/// Ses champs.
pub const GRANT_VLAN: &str = "VLAN";
/// Les ports.
pub const GRANT_PORTS: &str = "Ports";
/// Leur exemple, en gris.
pub const GRANT_EXAMPLE: &str = "Exemple : 1/21-1/24, 1/28";
/// Comment il y passe.
pub const GRANT_HOW: &str = "Comment il y passe";
/// Les deux façons : la seconde est taguée.
pub const GRANT_WAYS: [&str; 2] = ["En accès", "Tagué"];
/// Ce qui manque.
pub const GRANT_NO_VLAN: &str = "Choisissez d'abord un VLAN.";
/// La même chose, pour les ports.
pub const GRANT_NO_PORT: &str = "Écrivez d'abord les ports.";
/// Combien de caractères dans le champ des ports, au plus.
pub const GRANT_MOST: usize = 2_000;
/// Combien de ports une phrase cite.
const CITED: usize = 3;

/// Pourquoi les ports ne se lisent pas. Rien n'est alors changé.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PortsError {
    /// Rien n'est écrit.
    Empty,
    /// Ceux-ci ne sont pas à l'équipement : le premier, et combien d'autres.
    Unknown(String, usize),
    /// « 1/24-1/21 ».
    Reversed(String),
}

impl fmt::Display for PortsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str(GRANT_NO_PORT),
            Self::Unknown(name, 0) => write!(f, "{name} n'est pas un port de cet équipement."),
            Self::Unknown(name, 1) => write!(f, "{name} et 1 autre ne sont pas des ports de cet équipement."),
            Self::Unknown(name, more) => write!(
                f,
                "{name} et {} autres ne sont pas des ports de cet équipement.",
                count(*more)
            ),
            Self::Reversed(part) => write!(f, "{part} : la suite est à l'envers."),
        }
    }
}

/// Les ports que dit ce texte, chacun une fois : des noms séparés par des virgules, et des suites, « 1/21-1/24 » ou « 1/21-24 ». Un seul
/// qui manque, et rien ne se lit. Plusieurs ports du même nom viennent tous.
///
/// # Errors
/// Un nom inconnu, une suite à l'envers, ou rien.
pub fn read_ports(device: &Device, text: &str) -> Result<Vec<ObjectId>, PortsError> {
    let mut names: HashMap<String, Vec<&ObjectId>> = HashMap::new();
    for port in &device.interfaces {
        names
            .entry(fold(&one_line(&port.name)))
            .or_default()
            .push(&port.id);
    }
    let (mut all, mut seen) = (Vec::new(), HashSet::new());
    let mut unknown: Vec<String> = Vec::new();
    let mut is_written = false;
    for part in text.split([',', ';', '\n']).map(one_line) {
        if part.is_empty() {
            continue;
        }
        is_written = true;
        let found = match names.get(&fold(&part)) {
            // Le nom entier passe avant la suite : « Gi-1 » est un port.
            Some(own) => own.clone(),
            None => match series(&part, &names) {
                Series::Found(own) => own,
                Series::Reversed => return Err(PortsError::Reversed(quoted(&part))),
                Series::Missing(names) => {
                    unknown.extend(names);
                    continue;
                }
            },
        };
        all.extend(found.into_iter().filter(|port| seen.insert(*port)).cloned());
    }
    match unknown.split_first() {
        Some((first, more)) => Err(PortsError::Unknown(quoted(first), more.len())),
        None if !is_written => Err(PortsError::Empty),
        None => Ok(all),
    }
}

/// Ce que vaut « 1/21-1/24 ».
enum Series<'a> {
    Found(Vec<&'a ObjectId>),
    /// Ceux qui manquent, ou tout le morceau s'il n'est pas une suite.
    Missing(Vec<String>),
    Reversed,
}

fn series<'a>(part: &str, names: &HashMap<String, Vec<&'a ObjectId>>) -> Series<'a> {
    let missing = || Series::Missing(vec![part.to_owned()]);
    // Un nom peut avoir un tiret : on essaie chacun, et le premier qui fait une suite compte.
    for (at, _) in part.match_indices('-') {
        let (Some((start, first)), Some(after)) = (numbered(part[..at].trim()), part.get(at + 1..)) else {
            continue;
        };
        let after = after.trim();
        let Some((other, last)) = numbered(after) else {
            continue;
        };
        if !other.is_empty() && fold(other) != fold(start) {
            continue;
        }
        let (Ok(from), Ok(to)) = (first.parse::<u32>(), last.parse::<u32>()) else {
            continue;
        };
        if to < from {
            return Series::Reversed;
        }
        if to - from >= 10_000 {
            return missing();
        }
        // « Gi01 » garde son zéro.
        let wide = if first.starts_with('0') { first.len() } else { 0 };
        let (mut found, mut lost) = (Vec::new(), Vec::new());
        for number in from..=to {
            let name = format!("{start}{number:0wide$}");
            match names.get(&fold(&name)) {
                Some(own) => found.extend(own),
                None => lost.push(name),
            }
        }
        if found.is_empty() {
            return missing();
        }
        return if lost.is_empty() {
            Series::Found(found)
        } else {
            Series::Missing(lost)
        };
    }
    missing()
}

/// « 1/21 » : son début et son numéro.
fn numbered(name: &str) -> Option<(&str, &str)> {
    let start = name.trim_end_matches(|sign: char| sign.is_ascii_digit());
    let digits = name.get(start.len()..).filter(|digits| !digits.is_empty())?;
    Some((start, digits))
}

/// Un VLAN donné à des ports, et ce que cela change.
#[derive(Clone, Debug, PartialEq)]
pub struct Grant {
    /// Ce qui l'écrit, d'un seul pas. `None` : rien ne changerait.
    pub command: Option<Command>,
    /// Ce que cela change de plus que le VLAN, et ce qui ne change pas. À dire avant.
    pub effects: Vec<String>,
    /// Une fois fait, pour le lecteur d'écran.
    pub done: String,
}

/// Les phrases, et les ports dont chacune parle.
#[derive(Default)]
struct Effects<'a> {
    /// Passent en trunk, ou en accès.
    trunk: Vec<&'a str>,
    access: Vec<&'a str>,
    /// Quittent leur VLAN d'accès, par VLAN.
    left: Vec<(VlanId, Vec<&'a str>)>,
    /// Gardent leur VLAN d'avant, non tagué.
    untagged: Vec<&'a str>,
    /// Leurs VLAN tagués gardés ne comptent plus, ou comptent de nouveau.
    kept: Vec<&'a str>,
    back: Vec<&'a str>,
    /// Leur VLAN voix ne compte plus, ou compte de nouveau.
    voice: Vec<&'a str>,
    heard: Vec<&'a str>,
    /// L'ont déjà, sont des trunks sans liste, ou en ont trop.
    already: Vec<&'a str>,
    bare: Vec<&'a str>,
    full: Vec<&'a str>,
    off: Vec<&'a str>,
}

/// Donner ce VLAN à ces ports. `is_tagged` : sans retirer ceux qu'ils ont ; sinon en accès, à la place de celui qu'ils avaient. Suit les mêmes
/// règles que l'onglet Ports : un agrégat change pour tous ses ports, et un port désactivé se règle sans se remettre en service.
pub fn grant(
    document: &Document,
    device: &Device,
    ports: &[ObjectId],
    vlan: VlanId,
    is_tagged: bool,
) -> Grant {
    let setting = if is_tagged {
        VlanSetting::AlsoTagged(vlan)
    } else {
        VlanSetting::Access(Some(vlan))
    };
    let chosen: HashSet<&ObjectId> = ports.iter().collect();
    let mut bundles: HashMap<&ObjectId, &Aggregate> = HashMap::new();
    for bundle in document.aggregates().iter().filter(|one| one.device == device.id) {
        for port in &bundle.members {
            bundles.entry(port).or_insert(bundle);
        }
    }
    let mut effects = Effects::default();
    let mut changed: Vec<ObjectId> = Vec::new();
    let mut whole: Vec<&Aggregate> = Vec::new();
    for (port, before) in device.interfaces.iter().zip(said(document, device)) {
        if !chosen.contains(&port.id) {
            continue;
        }
        let (name, before) = (&*port.name, before.1);
        let after = vlans_after(before, &setting);
        if port.disabled {
            effects.off.push(name);
        }
        if before == after.as_ref() {
            if carries(before, vlan) {
                effects.already.push(name);
            } else if before.is_some_and(|own| tagged(own).is_none()) {
                effects.bare.push(name);
            } else {
                effects.full.push(name);
            }
            continue;
        }
        changed.push(port.id.clone());
        if let Some(bundle) = bundles.get(&port.id)
            && !whole.iter().any(|known| known.id == bundle.id)
        {
            whole.push(bundle);
        }
        if let Some(after) = &after {
            effects.compare(name, before, after);
        }
    }
    let known = declared(document);
    let name = known.get(&vlan).map(|own| quoted(&own.name)).unwrap_or_default();
    let named = if name.is_empty() {
        format!("VLAN {vlan}")
    } else {
        format!("VLAN {vlan}, {name}")
    };
    Grant {
        done: format!(
            "{named} : {} réglé{}.",
            ports_count(changed.len()),
            plural(changed.len())
        ),
        effects: effects.said(device, &whole, vlan, changed.len()),
        command: (!changed.is_empty()).then(|| Command::SetPorts {
            device: device.id.clone(),
            ports: changed,
            setting: PortSetting::Vlans(setting),
        }),
    }
}

/// Vrai si ce port porte déjà ce VLAN.
fn carries(vlans: Option<&PortVlans>, vlan: VlanId) -> bool {
    vlans.is_some_and(|own| {
        own.untagged == Some(vlan) || tagged(own).is_some_and(|list| VlanSet::new(list).has(vlan))
    })
}

fn plural(number: usize) -> &'static str {
    if number == 1 { "" } else { "s" }
}

/// « 1/3 », « 1/3, 1/4 et 1/5 », « 24 ports ».
fn cited(names: &[&str]) -> String {
    if names.len() > CITED {
        return ports_count(names.len());
    }
    let names: Vec<String> = names.iter().map(|name| port_named(name)).collect();
    match names.split_last() {
        Some((last, before)) if !before.is_empty() => format!("{} et {last}", before.join(", ")),
        _ => names.concat(),
    }
}

impl<'a> Effects<'a> {
    fn compare(&mut self, name: &'a str, before: Option<&PortVlans>, after: &PortVlans) {
        let was = before.map(|own| own.mode);
        let kept = before.and_then(|own| own.tagged.as_ref()).is_some();
        match (before.and_then(voice), voice(after)) {
            (Some(_), None) => self.voice.push(name),
            (None, Some(_)) => self.heard.push(name),
            _ => {}
        }
        if after.mode == PortMode::Access {
            if was.is_some_and(|mode| mode != PortMode::Access) {
                self.access.push(name);
                if kept {
                    self.kept.push(name);
                }
            }
            let left = before
                .and_then(|own| own.untagged)
                .filter(|own| after.untagged != Some(*own));
            if let Some(left) = left {
                match self.left.iter_mut().find(|(vlan, _)| *vlan == left) {
                    Some((_, names)) => names.push(name),
                    None => self.left.push((left, vec![name])),
                }
            }
            return;
        }
        if matches!(was, None | Some(PortMode::Access)) {
            self.trunk.push(name);
            if after.untagged.is_some() {
                self.untagged.push(name);
            }
            if kept {
                self.back.push(name);
            }
        }
    }

    fn said(self, device: &Device, whole: &[&Aggregate], vlan: VlanId, changed: usize) -> Vec<String> {
        let mut all = Vec::new();
        let mut say = |names: &[&str], one: &str, several: &str| {
            if !names.is_empty() {
                let verb = if names.len() == 1 { one } else { several };
                all.push(format!("{} {verb}", cited(names)));
            }
        };
        say(&self.trunk, "passe en trunk.", "passent en trunk.");
        let same = |names: &[&str]| names.len() == self.trunk.len();
        // La même chose pour tous ceux qui y passent ne les cite pas deux fois.
        let list = [
            (
                &self.untagged,
                "Leur VLAN d'accès y reste, non tagué.",
                "garde son VLAN d'accès, non tagué.",
                "gardent leur VLAN d'accès, non tagué.",
            ),
            (
                &self.back,
                "Leurs anciens VLAN tagués y comptent de nouveau.",
                "retrouve ses anciens VLAN tagués.",
                "retrouvent leurs anciens VLAN tagués.",
            ),
            (
                &self.voice,
                "Leur VLAN voix n'y compte plus.",
                "a un VLAN voix qui ne compte plus.",
                "ont un VLAN voix qui ne compte plus.",
            ),
        ];
        let mut shared = Vec::new();
        for (names, all, one, several) in list {
            if names.len() > 1 && same(names) {
                shared.push(all.to_owned());
            } else {
                say(names, one, several);
            }
        }
        say(&self.access, "passe en accès.", "passent en accès.");
        say(
            &self.kept,
            "garde ses VLAN tagués dans le fichier, sans qu'ils comptent.",
            "gardent leurs VLAN tagués dans le fichier, sans qu'ils comptent.",
        );
        say(
            &self.heard,
            "a un VLAN voix qui compte de nouveau.",
            "ont un VLAN voix qui compte de nouveau.",
        );
        for (left, names) in &self.left {
            say(
                names,
                &format!("quitte le VLAN {left}."),
                &format!("quittent le VLAN {left}."),
            );
        }
        let already = [
            format!("est déjà dans le VLAN {vlan} : rien n'y change."),
            format!("sont déjà dans le VLAN {vlan} : rien n'y change."),
        ];
        say(&self.already, &already[0], &already[1]);
        say(
            &self.bare,
            "n'a pas de liste de VLAN : rien n'y change.",
            "n'ont pas de liste de VLAN : rien n'y change.",
        );
        say(
            &self.full,
            "a trop de VLAN pour un de plus : rien n'y change.",
            "ont trop de VLAN pour un de plus : rien n'y change.",
        );
        say(
            &self.off,
            "est désactivé, et le reste.",
            "sont désactivés, et le restent.",
        );
        let at = usize::from(!self.trunk.is_empty());
        all.splice(at..at, shared);
        let names: HashMap<&ObjectId, &str> = device
            .interfaces
            .iter()
            .map(|port| (&port.id, &*port.name))
            .collect();
        for bundle in whole {
            let members = bundle
                .members
                .iter()
                .filter(|port| names.contains_key(port))
                .count();
            all.push(format!(
                "L'agrégat {} change pour {}.",
                quoted(&bundle.name),
                if members == 1 {
                    "son port".to_owned()
                } else {
                    format!("ses {}", ports_count(members))
                }
            ));
        }
        if changed == 0 {
            all.push("Rien à ajouter.".to_owned());
        }
        all
    }
}
