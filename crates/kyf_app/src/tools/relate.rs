//! L'outil Relation : une sorte en main, d'un équipement à l'autre. Le second peut être sur une autre page.

use crate::relations::{self, Word};
use crate::session::{Refused, Session};
use crate::texts::{self, Notice};
use kyf_edit::Command;
use kyf_model::ObjectId;
use kyf_scene::Point;

use super::Tip;

/// Une relation en main.
pub struct Relating {
    word: &'static Word,
    /// Son premier équipement, une fois désigné.
    from: Option<ObjectId>,
}

impl Relating {
    pub(super) fn new(word: &'static Word, from: Option<ObjectId>) -> Self {
        Self { word, from }
    }

    /// Ce qu'elle dira.
    pub fn word(&self) -> &'static Word {
        self.word
    }

    /// Son premier équipement, s'il est encore dans le schéma.
    pub fn start<'a>(&'a self, session: &Session) -> Option<&'a ObjectId> {
        self.from
            .as_ref()
            .filter(|from| session.document().rank(from).is_some())
    }

    /// Désigne un équipement : le premier, puis le second. Rend ce qu'il faut dire une fois la relation notée.
    pub(super) fn visit(
        &mut self,
        device: &ObjectId,
        session: &mut Session,
    ) -> Result<Option<Notice>, Refused> {
        let Some(from) = self.start(session).cloned() else {
            self.from = Some(device.clone());
            return Ok(None);
        };
        note(self.word, [&from, device], session).map(Some)
    }

    /// Ce qu'il y a à faire, en une phrase.
    pub(super) fn hint(&self, session: &Session) -> Notice {
        let start = self.start(session);
        let start = start.and_then(|id| session.document().device(id));
        relations::held(self.word, start.map(|start| &*start.name))
    }

    /// Les équipements qui ressortent : le premier, et celui qu'un clic prendrait.
    pub(super) fn ends(&self, at: Option<Point>, session: &Session) -> Vec<ObjectId> {
        let mut ends: Vec<ObjectId> = self.start(session).into_iter().cloned().collect();
        let under = under(at, session).filter(|id| !ends.contains(id));
        ends.extend(under);
        ends
    }

    /// Son trait : l'équipement d'où elle part, et où elle va. Rien s'il est sur une autre page.
    pub(super) fn line(&self, at: Option<Point>, session: &Session) -> Option<(ObjectId, Tip)> {
        let start = self.start(session)?;
        session.sheet().rank(start)?;
        let under = under(at, session).filter(|id| id != start);
        Some((start.clone(), under.map(Tip::On).or(at.map(Tip::At))?))
    }
}

/// L'équipement sous le pointeur ; sans lui, celui qui a le clavier.
fn under(at: Option<Point>, session: &Session) -> Option<ObjectId> {
    match at {
        Some(at) => session.device_at(at).map(|device| device.id.clone()),
        None => {
            let current = session.current();
            current.filter(|id| session.sheet().rank(id).is_some()).cloned()
        }
    }
}

/// Note cette relation, la choisit, et dit ce qui vient d'être noté.
pub(super) fn note(word: &Word, [a, b]: [&ObjectId; 2], session: &mut Session) -> Result<Notice, Refused> {
    let command = Command::Relate {
        a: a.clone(),
        b: b.clone(),
        kind: word.kind,
        name: word.name.to_owned(),
    };
    let report = session.play(&command)?;
    let related = report.and_then(|report| report.related);
    Ok(related.map_or_else(|| texts::plain(String::new()), |own| relations::noted(&own)))
}
