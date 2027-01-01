//! Un câble dans le tiroir : son tracé, ses deux bouts, son débit et ses VLAN.

use super::{device_named, quoted};
use crate::texts::count;
use kyf_edit::vlan_owner;
use kyf_model::{
    Aggregate, CableShape, Color, Document, End, Interface, Link, Medium, ObjectId, PortMode, PortVlans,
    Speed, VlanId, VlanList,
};
use std::fmt;

/// Ce que le tiroir montre d'un câble.
#[derive(Clone, Debug, PartialEq)]
pub struct CableDetails<'a> {
    /// Son départ et son arrivée.
    pub ends: [CableEnd<'a>; 2],
    /// Sa forme à lui ; `None` : il suit le schéma.
    pub shape: Option<CableShape>,
    /// Son support : voir [`crate::texts::medium_name`].
    pub medium: Medium,
    /// Son débit à lui ; `None` : le champ est vide et montre [`CableDetails::speed_hint`].
    pub speed: Option<Speed>,
    /// Le débit que donnent ses ports.
    pub port_speed: Option<PortSpeed>,
    /// Ses VLAN ; `None` : un bout n'a pas de port, voir [`super::NO_PORT`].
    pub vlans: Option<CableVlans<'a>>,
    /// Son VLAN voix, si l'un de ses bouts est un switch en accès.
    pub voice: Option<super::CableVoice>,
}

/// Un bout de câble : « SW-Core · 1/5 ».
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CableEnd<'a> {
    /// L'équipement.
    pub device: &'a ObjectId,
    /// Son nom, ou ce qui en tient lieu.
    pub name: String,
    /// Le nom du port, peut-être vide. `None` : aucun port, ou un port perdu.
    pub port: Option<&'a str>,
}

/// Le débit des ports d'un câble : le plus lent, comme sur le plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PortSpeed {
    /// Les deux ports ont le même.
    Both(Speed),
    /// Les ports diffèrent : le plus lent.
    Slowest(Speed),
    /// Un seul port le dit.
    One(Speed),
}

/// Ce que disent les deux bouts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shared<T> {
    /// La même chose.
    Same(T),
    /// Deux choses : le champ reste vide. Sans frappe, la fenêtre ne doit rien jouer : ce vide effacerait les deux bouts.
    Different(T, T),
}

/// Les VLAN d'un câble. Une seule saisie règle les deux bouts.
#[derive(Clone, Debug, PartialEq)]
pub struct CableVlans<'a> {
    /// Le VLAN non tagué.
    pub untagged: Shared<Option<VlanId>>,
    /// Les VLAN tagués.
    pub tagged: Shared<Option<&'a VlanList>>,
    /// Les modes.
    pub modes: Shared<Option<PortMode>>,
    /// Les phrases sous les champs, dans l'ordre. Les premières étonnent : voir [`CableVlans::doubts`].
    pub notes: Vec<String>,
    /// Combien de phrases disent que les VLAN ne vont pas ; les autres disent pour qui ils valent.
    pub doubts: usize,
}

/// Un VLAN que le schéma déclare, et que porte un câble.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedVlan {
    /// « 10 Bureaux ».
    pub text: String,
    /// Sa couleur.
    pub color: Option<Color>,
}

/// Ce que dit le tiroir quand les deux bouts diffèrent.
pub const WRITES_BOTH: &str = "Écrire ici règle les deux bouts.";
/// Après les noms de VLAN que le tiroir montre : « et 3 autres ».
pub fn more_vlans(more: usize) -> String {
    match more {
        1 => "et 1 autre".to_owned(),
        more => format!("et {} autres", count(more)),
    }
}

/// Combien de noms de VLAN se lisent sous les champs d'un câble.
const MOST_NAMED: usize = 12;

impl<T: PartialEq> Shared<T> {
    pub(super) fn new(a: T, b: T) -> Self {
        if a == b {
            Self::Same(a)
        } else {
            Self::Different(a, b)
        }
    }
}

impl<T: fmt::Display> Shared<Option<T>> {
    /// Ce qu'écrit le champ : vide sans valeur, ou si les bouts diffèrent. Quitter le champ sans y avoir tapé ne joue donc rien.
    pub fn text(&self) -> String {
        match self {
            Self::Same(Some(value)) => value.to_string(),
            _ => String::new(),
        }
    }

    /// « Différents : 10,30,99 et 10,99. »
    pub fn difference(&self) -> Option<String> {
        let Self::Different(a, b) = self else { return None };
        let write = |value: &Option<T>| {
            let value = value.as_ref().map(|value| quoted(&value.to_string()));
            value.unwrap_or_else(|| "aucun".to_owned())
        };
        Some(format!("Différents : {} et {}.", write(a), write(b)))
    }
}

impl CableDetails<'_> {
    /// Le débit en gris d'un champ vide, et d'où il vient.
    pub fn speed_hint(&self) -> String {
        match self.port_speed {
            None => "Non précisé".to_owned(),
            Some(PortSpeed::Both(speed)) => format!("{}, comme ses ports", mbits(speed)),
            Some(PortSpeed::Slowest(speed)) => format!("{}, le plus lent de ses ports", mbits(speed)),
            Some(PortSpeed::One(speed)) => format!("{}, comme son port", mbits(speed)),
        }
    }
}

fn mbits(speed: Speed) -> String {
    usize::try_from(speed.mbits()).map_or_else(|_| speed.mbits().to_string(), count)
}

impl CableVlans<'_> {
    /// Ce que les deux bouts ont de différent, une phrase par réglage. Chacune dit lequel s'il y en a plusieurs.
    pub fn differences(&self) -> Vec<String> {
        let name = |mode: Option<PortMode>| {
            let known = super::MODES.iter().find(|(own, _)| *own == mode);
            known.map_or("", |(_, name)| name).to_lowercase()
        };
        let modes = match self.modes {
            // « Un bout en trunk, l'autre en accès. » le dit déjà.
            Shared::Different(Some(PortMode::Access), Some(PortMode::Trunk))
            | Shared::Different(Some(PortMode::Trunk), Some(PortMode::Access))
            | Shared::Same(_) => None,
            Shared::Different(a, b) => Some(format!("Différents : {} et {}.", name(a), name(b))),
        };
        let all = [
            ("Mode", modes),
            ("VLAN non tagué", self.untagged.difference()),
            ("VLAN tagués", self.tagged.difference()),
        ];
        let said = all.iter().filter(|(_, text)| text.is_some()).count();
        let all = all.into_iter().filter_map(|(what, text)| Some((what, text?)));
        all.map(|(what, text)| match text.strip_prefix('D') {
            Some(rest) if said > 1 => format!("{what}, d{rest}"),
            _ => text,
        })
        .collect()
    }

    /// Vrai si les deux bouts n'ont pas les mêmes réglages.
    pub fn differs(&self) -> bool {
        let is_same = matches!(self.modes, Shared::Same(_))
            && matches!(self.untagged, Shared::Same(_))
            && matches!(self.tagged, Shared::Same(_));
        !is_same
    }

    /// Les VLAN déclarés que portent les deux bouts, dans l'ordre de leurs numéros, et combien d'autres ne se nomment pas ici. Une liste
    /// qui dit « tous » n'en nomme aucun.
    pub fn names(&self, document: &Document) -> (Vec<NamedVlan>, usize) {
        let mut own: Vec<(u16, u16)> = Vec::new();
        if let Shared::Same(Some(untagged)) = self.untagged {
            own.push((untagged.number(), untagged.number()));
        }
        if let (Shared::Same(Some(tagged)), Shared::Same(mode)) = (self.tagged, self.modes)
            && mode != Some(PortMode::Access)
        {
            own.extend(super::port_list::named_ranges(tagged));
        }
        let mut all: Vec<(u16, NamedVlan)> = Vec::new();
        for vlan in document.vlans() {
            let number = vlan.number.number();
            let is_own = own.iter().any(|(first, last)| (*first..=*last).contains(&number));
            // Le premier de ce numéro donne son nom et sa couleur.
            if is_own && !all.iter().any(|(known, _)| *known == number) {
                let text = format!("{number} {}", quoted(&vlan.name));
                let text = text.trim_end().to_owned();
                all.push((
                    number,
                    NamedVlan {
                        text,
                        color: vlan.color,
                    },
                ));
            }
        }
        all.sort_by_key(|(number, _)| *number);
        let more = all.len().saturating_sub(MOST_NAMED);
        let all = all.into_iter().take(MOST_NAMED);
        (all.map(|(_, one)| one).collect(), more)
    }

    /// À dire après avoir écrit des VLAN tagués : les ports en accès, ou sans mode, sont passés en trunk. À demander avant d'écrire, et à ne
    /// dire que si une liste a été écrite : vider le champ ne change pas le mode.
    pub fn trunk_notice(&self) -> Option<&'static str> {
        let turns = |mode: Option<PortMode>| matches!(mode, None | Some(PortMode::Access));
        let (a, b) = match self.modes {
            Shared::Same(mode) => (mode, mode),
            Shared::Different(a, b) => (a, b),
        };
        match (turns(a), turns(b)) {
            (true, true) => Some("Les deux ports passent en trunk."),
            (false, false) => None,
            _ => Some("Un port passe en trunk."),
        }
    }
}

/// Un port, et qui dit ses VLAN.
struct Port<'a> {
    port: &'a Interface,
    owner: Option<&'a Aggregate>,
}

impl<'a> Port<'a> {
    fn new(document: &'a Document, end: &End) -> Option<Self> {
        let mut ports = document.device(&end.device)?.interfaces.iter();
        let port = ports.find(|port| Some(&port.id) == end.interface.as_ref())?;
        Some(Self {
            port,
            owner: vlan_owner(document, &end.device, &port.id),
        })
    }

    fn vlans(&self) -> Option<&'a PortVlans> {
        let owner = self.owner.map(|aggregate| aggregate.vlans.as_ref());
        owner.unwrap_or(self.port.vlans.as_ref())
    }
}

/// Ce que le tiroir montre de ce câble. `None` s'il n'est pas dans le schéma.
pub fn cable<'a>(document: &'a Document, id: &ObjectId) -> Option<CableDetails<'a>> {
    let link = document.links().iter().find(|link| link.id == *id)?;
    let ports = [Port::new(document, &link.a), Port::new(document, &link.b)];
    let end = |end: &'a End, port: &Option<Port<'a>>| {
        let device = document.device(&end.device);
        CableEnd {
            device: &end.device,
            name: device_named(device.map_or("", |device| &device.name)),
            port: port.as_ref().map(|port| &*port.port.name),
        }
    };
    let speeds = ports
        .each_ref()
        .map(|port| port.as_ref().and_then(|port| port.port.speed));
    let port_speed = match speeds {
        [Some(a), Some(b)] if a == b => Some(PortSpeed::Both(a)),
        [Some(a), Some(b)] => Some(PortSpeed::Slowest(a.min(b))),
        [Some(one), None] | [None, Some(one)] => Some(PortSpeed::One(one)),
        [None, None] => None,
    };
    Some(CableDetails {
        ends: [end(&link.a, &ports[0]), end(&link.b, &ports[1])],
        shape: link.shape,
        medium: link.medium,
        speed: link.speed,
        port_speed,
        voice: super::voice::of_cable(document, link),
        vlans: match &ports {
            [Some(a), Some(b)] => Some(vlans(document, link, [a, b])),
            _ => None,
        },
    })
}

fn vlans<'a>(document: &'a Document, link: &'a Link, ports: [&Port<'a>; 2]) -> CableVlans<'a> {
    let [a, b] = ports.map(Port::vlans);
    let modes = Shared::new(a.map(|own| own.mode), b.map(|own| own.mode));
    let mut notes = Vec::new();
    let mut note = |text: String| {
        if !notes.contains(&text) {
            notes.push(text);
        }
    };
    if let Shared::Different(Some(PortMode::Access), Some(PortMode::Trunk))
    | Shared::Different(Some(PortMode::Trunk), Some(PortMode::Access)) = modes
    {
        note("Un bout en trunk, l'autre en accès.".to_owned());
    }
    for own in [a, b].into_iter().flatten() {
        if let (PortMode::Access, Some(tagged)) = (own.mode, &own.tagged) {
            note(format!(
                "{} : ne compte pas en accès.",
                quoted(&tagged.to_string())
            ));
        }
    }
    let doubts = notes.len();
    let mut note = |text: String| {
        if !notes.contains(&text) {
            notes.push(text);
        }
    };
    for text in super::aggregate::cable_notes(document, link, ports.map(|port| port.owner)) {
        note(text);
    }
    let ends = [&link.a, &link.b];
    // Un agrégat dit déjà qu'il vaut pour plusieurs câbles.
    let own = || {
        ends.into_iter()
            .zip(ports)
            .filter(|(_, port)| port.owner.is_none())
    };
    let is_other = |other: &&Link| {
        other.id != link.id
            && [&other.a, &other.b]
                .into_iter()
                .any(|end| own().any(|(own, _)| own == end))
    };
    match document.links().iter().filter(is_other).count() {
        0 => {}
        1 => note("Vaut aussi pour 1 autre câble.".to_owned()),
        others => note(format!("Vaut aussi pour {} autres câbles.", count(others))),
    }
    CableVlans {
        untagged: Shared::new(a.and_then(|own| own.untagged), b.and_then(|own| own.untagged)),
        tagged: Shared::new(
            a.and_then(|own| own.tagged.as_ref()),
            b.and_then(|own| own.tagged.as_ref()),
        ),
        modes,
        notes,
        doubts,
    }
}
