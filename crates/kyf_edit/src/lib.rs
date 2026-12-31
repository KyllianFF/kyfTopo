//! Modifier un schéma. Une commande dit ce qui est voulu ; [`plan`] en tire une différence, que le document applique.
//!
//! Rien ici ne change un document en place, et rien n'écrit de phrase : un refus est un code et ses paramètres, un compte
//! rendu des noms à compter.

mod delete;
mod history;
mod ids;
mod shift;

pub use history::{Extra, History, MAX_STEPS, MAX_WEIGHT, Restored};
pub use ids::Ids;
pub use shift::reach;

use kyf_model::{Document, ObjectId, Patch, Position};
use std::collections::HashSet;
use std::fmt;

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
}

/// Ce qu'une commande change, et ce qu'il faut en dire.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Transaction {
    /// La différence. Elle est vide si la commande n'a aucun effet.
    pub patch: Patch,
    /// Ce qui est parti, et ce qui n'a pas voulu.
    pub report: Report,
}

/// Ce qui est parti, dans l'ordre du document. Un câble n'y est qu'une fois, qu'il ait été choisi ou non.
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
}

/// Pourquoi une commande est refusée. Le document ne change pas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Aucun équipement ni câble ne porte cet identifiant.
    UnknownObject(ObjectId),
    /// Le décalage n'est pas un nombre.
    InvalidShift,
}

impl Refusal {
    /// Code stable, à traduire par l'interface.
    pub fn code(&self) -> &'static str {
        match self {
            Self::UnknownObject(_) => "EDT-001",
            Self::InvalidShift => "EDT-002",
        }
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownObject(id) => write!(f, "{} : {id} n'est pas dans le schéma", self.code()),
            Self::InvalidShift => write!(f, "{} : décalage illisible", self.code()),
        }
    }
}

impl std::error::Error for Refusal {}

/// Ce que ferait cette commande. Le document ne change pas ; le même tirage donne le même résultat.
///
/// # Errors
/// Une commande impossible, entière : elle ne se fait jamais à moitié.
pub fn plan(document: &Document, command: &Command, _ids: &mut Ids) -> Result<Transaction, Refusal> {
    match command {
        Command::Move { objects, by } => shift::plan(document, &chosen(document, objects)?, *by),
        Command::Delete { objects } => Ok(delete::plan(document, &chosen(document, objects)?)),
    }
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
