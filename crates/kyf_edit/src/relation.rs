//! Les relations : en noter une, la changer. Elles se retirent comme un câble, avec [`crate::Command::Delete`].

use crate::{Counted, Ids, Refusal, RelationSetting, Report, Transaction, add, device};
use kyf_model::{Change, Document, MAX_RELATION_NAME, ObjectId, Patch, Relation, RelationKind, one_line};

/// Ce qu'une relation dit, pour en parler.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Related {
    /// Son identifiant.
    pub id: ObjectId,
    /// Ce qui lie les deux équipements.
    pub kind: RelationKind,
    /// Leurs noms, du premier au second.
    pub devices: [String; 2],
    /// Son nom, qui peut être vide.
    pub name: String,
}

impl Related {
    /// Ce que dit cette relation de ce document.
    pub fn of(document: &Document, relation: &Relation) -> Self {
        let name = |id: &ObjectId| {
            let own = document.device(id);
            own.map_or_else(String::new, |own| own.name.clone())
        };
        Self {
            id: relation.id.clone(),
            kind: relation.kind,
            devices: [name(&relation.a), name(&relation.b)],
            name: relation.name.clone(),
        }
    }
}

pub fn add(
    document: &Document,
    [a, b]: [&ObjectId; 2],
    kind: RelationKind,
    name: &str,
    ids: &mut Ids,
) -> Result<Transaction, Refusal> {
    for end in [a, b] {
        device(document, end)?;
    }
    let name = readable(name)?;
    let mut new = Relation {
        name,
        ..Relation::new(ObjectId::new(""), kind, a.clone(), b.clone())
    };
    allowed(document, &new)?;
    add::room(document, &[(Counted::Relations, 1)])?;
    new.id = ids.draw("r", &mut Ids::taken(document));
    Ok(Transaction {
        report: said(document, &new),
        patch: Patch {
            relations: vec![Change::added(document.relations().len(), new)],
            ..Patch::default()
        },
    })
}

pub fn set(document: &Document, id: &ObjectId, setting: &RelationSetting) -> Result<Transaction, Refusal> {
    let mut all = document.relations().iter().enumerate();
    let found = all.find(|(_, own)| own.id == *id);
    let (rank, before) = found.ok_or_else(|| Refusal::UnknownObject(id.clone()))?;
    let mut after = before.clone();
    match setting {
        RelationSetting::Kind(kind) => after.kind = *kind,
        RelationSetting::Word(kind, name) => {
            after.kind = *kind;
            rename(&mut after, name)?;
        }
        RelationSetting::Status(status) => after.status = *status,
        RelationSetting::Name(name) => rename(&mut after, name)?,
        RelationSetting::Turned => {
            std::mem::swap(&mut after.a, &mut after.b);
            // Ses points vont du premier au second.
            after.waypoints.reverse();
            for course in &mut after.elsewhere {
                course.waypoints.reverse();
            }
        }
    }
    if after == *before {
        return Ok(Transaction::default());
    }
    // Un état ne la rend pas pareille à une autre.
    if !matches!(setting, RelationSetting::Status(_)) {
        allowed(document, &after)?;
    }
    Ok(Transaction {
        report: said(document, &after),
        patch: Patch {
            relations: vec![Change::replaced(rank, before.clone(), after)],
            ..Patch::default()
        },
    })
}

/// Pourquoi cette relation ne peut pas se noter. `None` : elle le peut.
pub fn relation_refusal(
    document: &Document,
    [a, b]: [&ObjectId; 2],
    kind: RelationKind,
    name: &str,
) -> Option<Refusal> {
    let name = match readable(name) {
        Ok(name) => name,
        Err(refusal) => return Some(refusal),
    };
    let new = Relation {
        name,
        ..Relation::new(ObjectId::new(""), kind, a.clone(), b.clone())
    };
    allowed(document, &new).err()
}

/// Un vieux nom mal écrit ne change pas pour autant.
fn rename(own: &mut Relation, name: &str) -> Result<(), Refusal> {
    let name = readable(name)?;
    if name != one_line(&own.name) {
        own.name = name;
    }
    Ok(())
}

/// Le nom, tel qu'il se garde.
fn readable(name: &str) -> Result<String, Refusal> {
    let name = one_line(name);
    if name.chars().nth(MAX_RELATION_NAME).is_some() {
        return Err(Refusal::RelationNameTooLong);
    }
    Ok(name)
}

/// Refuse une relation vers soi-même, ou déjà notée. Un fichier peut avoir les deux : elles se gardent, et le reste se change.
fn allowed(document: &Document, new: &Relation) -> Result<(), Refusal> {
    if new.a == new.b {
        return Err(Refusal::SelfRelation);
    }
    let name = one_line(&new.name);
    let is_same = |own: &Relation| {
        let is_along = own.a == new.a && own.b == new.b;
        let is_back = new.kind.is_mutual() && own.a == new.b && own.b == new.a;
        own.id != new.id && own.kind == new.kind && (is_along || is_back) && one_line(&own.name) == name
    };
    match document.relations().iter().find(|own| is_same(own)) {
        Some(own) => Err(Refusal::RelationTaken(Box::new(Related::of(document, own)))),
        None => Ok(()),
    }
}

fn said(document: &Document, relation: &Relation) -> Report {
    Report {
        related: Some(Related::of(document, relation)),
        ..Report::default()
    }
}
