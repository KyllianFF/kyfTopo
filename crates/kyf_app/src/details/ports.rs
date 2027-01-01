//! Les ports à qui donner une adresse.

use super::{cut, port_named};
use crate::texts::{count, port_state};
use kyf_edit::{PortBlock, PortChoice};
use kyf_model::{Document, ObjectId, fold, one_line};

/// Le nom d'un équipement a tant de caractères au plus, à droite d'un port : le nom du port passe avant.
const MOST_TOWARDS: usize = 22;

/// Un port sans adresse, dans la liste qui en donne une.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BarePort {
    /// Le port.
    pub id: ObjectId,
    /// Son nom, tel qu'il se montre.
    pub name: String,
    /// Où va son câble : « vers SW-Serveurs », ou « libre ».
    pub state: String,
    /// Ce que le filtre cherche.
    words: Vec<String>,
}

impl BarePort {
    fn new(port: PortChoice) -> Self {
        let state = match (port.towards.as_slice(), &port.block) {
            ([], Some(PortBlock::Radio)) => "Wi-Fi".to_owned(),
            ([], Some(PortBlock::Logical)) => "logique".to_owned(),
            ([], Some(PortBlock::OnOtherPage)) => "vers une autre page".to_owned(),
            ([], Some(PortBlock::Bundled(_) | PortBlock::InAggregate(_))) => "agrégat".to_owned(),
            ([], Some(_)) => port_state(&port).to_owned(),
            ([], None) => "libre".to_owned(),
            ([first], _) => format!("vers {}", cut(first, MOST_TOWARDS)),
            ([first, more @ ..], _) => {
                format!("vers {} et {}", cut(first, MOST_TOWARDS), count(more.len()))
            }
        };
        let words = port.towards.iter().chain([&port.name, &state]);
        Self {
            words: words.map(|word| fold(&one_line(word))).collect(),
            name: port_named(&port.name),
            id: port.id,
            state,
        }
    }

    /// Vrai si ce que l'on tape est dans son nom, ou dans celui de l'équipement au bout de son câble.
    pub fn matches(&self, text: &str) -> bool {
        let text = fold(text.trim());
        self.words.iter().any(|word| word.contains(&text))
    }
}

/// Les ports de cet équipement qui n'ont pas d'adresse, dans l'ordre du menu des ports : 1/2 vient avant 1/10.
pub fn bare_ports(document: &Document, device: &ObjectId) -> Vec<BarePort> {
    let Ok(menu) = kyf_edit::ports(document, device, None, None) else {
        return Vec::new();
    };
    let own = super::device(document, device);
    let taken = own.map(|own| own.port_addresses).unwrap_or_default();
    let is_bare = |port: &PortChoice| !taken.iter().any(|one| *one.port == port.id);
    menu.ports
        .into_iter()
        .filter(is_bare)
        .map(BarePort::new)
        .collect()
}
