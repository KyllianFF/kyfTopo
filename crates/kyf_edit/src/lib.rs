//! Modifier un schéma. Une commande dit ce qui est voulu ; [`plan`] en tire une différence, que le document applique.
//!
//! Rien ici ne change un document en place, et rien n'écrit de phrase : un refus est un code et ses paramètres, un compte
//! rendu des noms à compter.

mod add;
mod attach;
mod connect;
mod delete;
mod history;
mod ids;
mod paste;
mod ports;
mod rename;
mod setting;
mod shift;

pub use add::{free_place, free_place_in};
pub use attach::{Junction, junction};
pub use connect::{Plug, PlugPort, free_name};
pub use history::{Extra, History, MAX_STEPS, MAX_WEIGHT, Restored};
pub use ids::Ids;
pub use kyf_model::Counted;
pub use paste::Clip;
pub use ports::{PortBlock, PortChoice, PortMenu, medium_between, ports, reconnect_ports};
pub use shift::reach;

use kyf_model::{CableShape, Device, Document, MAX_NAME, Medium, ObjectId, Patch, Position};
use std::collections::HashSet;
use std::fmt;
use std::sync::Arc;

/// Ce qui est voulu. Une sélection se donne telle quelle, câbles compris, dans n'importe quel ordre.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Décale des équipements, avec le tracé des câbles dont les deux bouts bougent. Un câble choisi seul ne bouge pas, un
    /// équipement verrouillé non plus.
    Move {
        /// Les objets choisis.
        objects: Vec<ObjectId>,
        /// Le décalage voulu. Au bord du plan, le groupe s'arrête d'un bloc : voir [`reach`].
        by: Position,
    },
    /// Retire des équipements, avec leurs câbles et leurs agrégats, et des câbles. Un équipement verrouillé reste.
    Delete {
        /// Les objets choisis.
        objects: Vec<ObjectId>,
    },
    /// Pose un équipement neuf, avec les interfaces de son type et un nom libre : « SW 3 ».
    Add {
        /// La clé de son type dans le catalogue.
        kind: String,
        /// Son centre. Hors du plan, il est ramené au bord.
        at: Position,
    },
    /// Pose un équipement neuf et le relie à un autre, d'un seul pas. Les ports sont ceux que dit [`junction`] : si celui de départ
    /// manque, il arrive avec le reste.
    Attach {
        /// La clé de son type dans le catalogue.
        kind: String,
        /// Son centre. Hors du plan, il est ramené au bord.
        at: Position,
        /// L'équipement à qui le relier.
        from: ObjectId,
    },
    /// Colle une copie, d'ici ou d'un autre schéma. Au bord du plan, elle s'arrête d'un bloc.
    Paste {
        /// La copie.
        clip: Arc<Clip>,
        /// Le décalage depuis la place d'origine : voir [`Clip::shift`].
        by: Position,
    },
    /// Copie et colle d'un coup, à la place libre la plus proche. Sans équipement choisi, rien ne se passe.
    Duplicate {
        /// Les objets choisis.
        objects: Vec<ObjectId>,
    },
    /// Change le nom d'un équipement, même verrouillé : le verrou ne tient que sa place.
    Rename {
        /// L'équipement.
        device: ObjectId,
        /// Le nom voulu. Il est mis sur une ligne, sans signe invisible.
        name: String,
    },
    /// Relie deux équipements. Un port ajouté pour ce câble arrive avec lui, en un seul pas.
    Connect {
        /// Le premier bout.
        a: Plug,
        /// Le second.
        b: Plug,
        /// Le support voulu, même s'il ne va pas à un port ; `None` : d'après les deux ports.
        medium: Option<Medium>,
    },
    /// Branche un bout d'un câble ailleurs. Son identifiant, l'autre bout et son tracé restent.
    Reconnect {
        /// Le câble.
        link: ObjectId,
        /// Le bout détaché.
        side: Side,
        /// Où le brancher.
        to: Plug,
    },
    /// Règle des câbles : tous ceux d'un agrégat, d'un seul pas.
    SetLink {
        /// Les objets choisis. Les équipements ne changent pas.
        objects: Vec<ObjectId>,
        /// Le réglage.
        setting: LinkSetting,
    },
}

/// Un réglage d'un câble.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkSetting {
    /// Son support, même s'il ne va pas à ses ports.
    Medium(Medium),
    /// Sa forme : coudé à angle droit, ou droit.
    Shape(CableShape),
}

/// Ce qu'une commande change, et ce qu'il faut en dire.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Transaction {
    /// La différence. Elle est vide si la commande n'a aucun effet.
    pub patch: Patch,
    /// Ce qui est parti ou arrivé, et ce qui n'a pas voulu.
    pub report: Report,
}

/// Ce qui est parti et ce qui est arrivé, dans l'ordre du document. Un câble n'y est qu'une fois, qu'il ait été choisi ou non.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Les noms des équipements.
    pub devices: Vec<String>,
    /// Les noms aux deux bouts de chaque câble.
    pub links: Vec<[String; 2]>,
    /// Les noms des agrégats.
    pub aggregates: Vec<String>,
    /// Les noms des équipements choisis qui restent, parce qu'ils sont verrouillés.
    pub locked: Vec<String>,
    /// Les équipements arrivés : ce sont eux qu'il faut choisir ensuite.
    pub added: Vec<Added>,
    /// Le nouveau nom d'un équipement, tel qu'il est gardé.
    pub renamed: Option<String>,
    /// Le câble arrivé, ou rebranché : c'est lui qu'il faut choisir ensuite, sauf si un équipement est arrivé avec lui.
    pub linked: Option<Linked>,
}

/// Un câble arrivé ou rebranché. Ses deux bouts sont dans son ordre.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Linked {
    /// Son identifiant.
    pub id: ObjectId,
    /// Son support.
    pub medium: Medium,
    /// Les noms de ses équipements.
    pub devices: [String; 2],
    /// Les noms de ses ports, ajoutés ou non.
    pub ports: [Option<String>; 2],
}

/// Un bout d'un câble.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// Le premier.
    Source,
    /// Le second.
    Destination,
}

/// Un équipement arrivé.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Added {
    /// Son identifiant.
    pub id: ObjectId,
    /// La clé de son type.
    pub kind: Arc<str>,
    /// Son nom.
    pub name: String,
}

/// Pourquoi une commande est refusée. Le document ne change pas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Aucun équipement ni câble ne porte cet identifiant.
    UnknownObject(ObjectId),
    /// Le décalage, ou la place, n'est pas un nombre.
    InvalidShift,
    /// Le catalogue n'a pas ce type.
    UnknownKind(String),
    /// Le schéma en aurait trop : il ne se rouvrirait pas.
    TooMany {
        /// De quoi.
        what: Counted,
        /// Combien il peut en avoir.
        most: usize,
    },
    /// Un équipement doit avoir un nom.
    EmptyName,
    /// Le nom dépasse [`MAX_NAME`] caractères.
    NameTooLong,
    /// Les deux bouts sont le même port.
    SamePort,
    /// Les deux bouts sont sur le même équipement.
    SameDevice,
    /// L'équipement n'a pas ce port.
    UnknownPort {
        /// L'équipement.
        device: ObjectId,
        /// Le port.
        port: ObjectId,
    },
    /// Aucun câble ne se branche sur ce type d'équipement.
    NoPlug,
    /// Ce port ne prend pas de câble de plus.
    PortBlocked {
        /// À quel bout.
        side: Side,
        /// Le nom du port.
        port: String,
        /// Pourquoi.
        block: PortBlock,
    },
}

impl Refusal {
    /// Code stable, à traduire par l'interface.
    pub fn code(&self) -> &'static str {
        match self {
            Self::UnknownObject(_) => "EDT-001",
            Self::InvalidShift => "EDT-002",
            Self::UnknownKind(_) => "EDT-003",
            Self::TooMany { .. } => "EDT-004",
            Self::EmptyName => "EDT-005",
            Self::NameTooLong => "EDT-006",
            Self::SamePort => "EDT-007",
            Self::SameDevice => "EDT-008",
            Self::UnknownPort { .. } => "EDT-009",
            Self::PortBlocked { block, .. } => match block {
                PortBlock::Taken => "EDT-010",
                PortBlock::InAggregate(_) => "EDT-011",
                PortBlock::Radio => "EDT-012",
                PortBlock::Logical => "EDT-013",
                PortBlock::OnOtherPage => "EDT-014",
            },
            Self::NoPlug => "EDT-015",
        }
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownObject(id) => write!(f, "{} : {id} n'est pas dans le schéma", self.code()),
            Self::InvalidShift => write!(f, "{} : décalage ou place illisible", self.code()),
            Self::UnknownKind(kind) => write!(f, "{} : type inconnu, {kind}", self.code()),
            Self::TooMany { what, most } => write!(f, "{} : plus de {most} {what}", self.code()),
            Self::EmptyName => write!(f, "{} : nom vide", self.code()),
            Self::NameTooLong => write!(f, "{} : nom de plus de {MAX_NAME} caractères", self.code()),
            Self::SamePort => write!(f, "{} : un port relié à lui-même", self.code()),
            Self::SameDevice => write!(f, "{} : un équipement relié à lui-même", self.code()),
            Self::UnknownPort { device, port } => {
                write!(f, "{} : {device} n'a pas de port {port}", self.code())
            }
            Self::NoPlug => write!(f, "{} : type sans port à brancher", self.code()),
            Self::PortBlocked { port, block, .. } => {
                let why = match block {
                    PortBlock::Taken => "déjà un câble",
                    PortBlock::InAggregate(_) => "agrégat déjà câblé",
                    PortBlock::Radio => "port radio",
                    PortBlock::Logical => "interface logique",
                    PortBlock::OnOtherPage => "câblé sur une autre page",
                };
                write!(f, "{} : port {port}, {why}", self.code())
            }
        }
    }
}

impl std::error::Error for Refusal {}

/// Ce que ferait cette commande. Le document ne change pas ; le même tirage donne le même résultat.
///
/// # Errors
/// Une commande impossible, entière : elle ne se fait jamais à moitié.
pub fn plan(document: &Document, command: &Command, ids: &mut Ids) -> Result<Transaction, Refusal> {
    match command {
        Command::Move { objects, by } => shift::plan(document, &chosen(document, objects)?, *by),
        Command::Delete { objects } => Ok(delete::plan(document, &chosen(document, objects)?)),
        Command::Add { kind, at } => add::plan(document, kind, *at, ids),
        Command::Attach { kind, at, from } => attach::plan(document, kind, *at, from, ids),
        Command::Paste { clip, by } => paste::plan(document, clip, *by, ids),
        Command::Duplicate { objects } => {
            // Compté avant de copier : un refus ne coûte rien.
            let chosen = chosen(document, objects)?;
            let devices = chosen.iter().filter(|id| document.rank(id).is_some()).count();
            add::room(document, &[(Counted::Devices, devices)])?;
            match Clip::copy(document, objects)? {
                Some(clip) => paste::plan(document, &clip, clip.beside(document), ids),
                None => Ok(Transaction::default()),
            }
        }
        Command::Rename { device, name } => rename::plan(document, device, name),
        Command::Connect { a, b, medium } => connect::plan(document, a, b, *medium, ids),
        Command::Reconnect { link, side, to } => connect::move_end(document, link, *side, to, ids),
        Command::SetLink { objects, setting } => {
            Ok(setting::plan(document, &chosen(document, objects)?, *setting))
        }
    }
}

/// Un équipement et son rang.
fn device<'a>(document: &'a Document, id: &ObjectId) -> Result<(usize, &'a Device), Refusal> {
    let rank = document.rank(id);
    let found = rank.and_then(|rank| Some((rank, document.devices().get(rank)?)));
    found.ok_or_else(|| Refusal::UnknownObject(id.clone()))
}

/// Les objets choisis. Tous doivent être des équipements ou des câbles du document.
fn chosen<'a>(document: &Document, objects: &'a [ObjectId]) -> Result<HashSet<&'a ObjectId>, Refusal> {
    let chosen: HashSet<&ObjectId> = objects.iter().collect();
    let mut others: HashSet<&ObjectId> = chosen.iter().copied().collect();
    others.retain(|id| document.rank(id).is_none());
    if !others.is_empty() {
        for link in document.links() {
            others.remove(&link.id);
        }
    }
    // Le premier dans l'ordre donné, pour que le refus soit toujours le même.
    match objects.iter().find(|id| others.contains(id)) {
        Some(id) => Err(Refusal::UnknownObject(id.clone())),
        None => Ok(chosen),
    }
}

#[cfg(test)]
mod tests;
