//! Les câbles d'un équipement, dans son onglet « Général » (planche 2T) : le support, l'équipement d'en face et les deux ports.

use super::{device_named, port_named};
use crate::session::Session;
use crate::texts::{count, medium_name};
use kyf_model::{Medium, ObjectId};
use std::collections::HashMap;

/// Le titre de la rubrique.
pub const CABLES: &str = "Câbles";
/// Ce qui s'y lit quand elle est vide.
pub const NO_CABLE: &str = "Aucun câble.";
/// Ce que « Ajouter » dit au lecteur d'écran.
pub const ADD_CABLE: &str = "Ajouter un câble";
/// Combien de câbles se montrent ici. Les autres sont dans « Ports ».
pub const MOST_CABLES: usize = 8;
/// À la place d'un port, à un bout qui n'en a pas.
pub const BARE_END: &str = "—";

/// Un câble d'un équipement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wire {
    /// Le câble.
    pub id: ObjectId,
    /// Son support.
    pub medium: Medium,
    /// L'équipement d'en face.
    pub to: ObjectId,
    /// Son nom.
    pub other: String,
    /// Son port, puis celui d'en face.
    pub ports: [Option<String>; 2],
    /// Le port d'en face porte le nom de son équipement, « Internet Internet » : il n'apprend rien de plus, et n'est pas dans `ports`.
    pub repeats: bool,
    /// Ce qu'en dit le lecteur d'écran.
    pub spoken: String,
}

/// Les câbles d'un équipement.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Wires {
    /// Dans l'ordre du schéma.
    pub lines: Vec<Wire>,
    /// Vrai si l'un de ceux qui ne se montrent pas n'a pas de port ici : « Ports » ne l'aurait pas.
    pub loses: bool,
}

impl Wires {
    /// Ce qui mène aux autres, s'il y en a : « Les 24 câbles, dans Ports ».
    pub fn rest(&self) -> Option<String> {
        let all = self.lines.len();
        let text = if self.loses {
            format!("Montrer les {} câbles", count(all))
        } else {
            format!("Les {} câbles, dans Ports", count(all))
        };
        (all > MOST_CABLES).then_some(text)
    }
}

/// Les ports d'un équipement, par leur identifiant.
type Ports<'a> = HashMap<&'a ObjectId, &'a str>;

/// Les câbles de cet équipement.
pub fn wires(session: &Session, device: &ObjectId) -> Wires {
    let document = session.document();
    let mut lines = Vec::new();
    let mut loses = false;
    // Deux grands switchs se touchent par des centaines de câbles : les ports ne se cherchent pas un par un.
    let mut known: HashMap<&ObjectId, Ports<'_>> = HashMap::new();
    for link in document.links() {
        let (near, far) = if link.a.device == *device {
            (&link.a, &link.b)
        } else if link.b.device == *device {
            (&link.b, &link.a)
        } else {
            continue;
        };
        let other = document.device(&far.device);
        let mut ends = [near, far].map(|end| {
            let port = end.interface.as_ref()?;
            let ports = known.entry(&end.device).or_insert_with(|| {
                let ports = document.device(&end.device).into_iter();
                let ports = ports.flat_map(|own| &own.interfaces);
                ports.map(|port| (&port.id, &*port.name)).collect()
            });
            ports.get(port).map(|name| port_named(name))
        });
        loses |= lines.len() >= MOST_CABLES && ends[0].is_none();
        let name = device_named(other.map_or("", |other| &other.name));
        let repeats = ends[1].take_if(|port| *port == name).is_some();
        lines.push(Wire {
            id: link.id.clone(),
            medium: link.medium,
            to: far.device.clone(),
            spoken: spoken(&name, link.medium, &ends),
            ports: ends,
            repeats,
            other: name,
        });
    }
    Wires { lines, loses }
}

fn spoken(name: &str, medium: Medium, ends: &[Option<String>; 2]) -> String {
    let ports = match ends {
        [None, None] => "sans port".to_owned(),
        [Some(near), None] => format!("port {near}"),
        [None, Some(far)] => format!("port {far} en face"),
        [Some(near), Some(far)] => format!("port {near} vers port {far}"),
    };
    format!("Câble vers {name}, {}, {ports}", medium_name(medium))
}
