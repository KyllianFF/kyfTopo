//! Masquer les zones, les notes et les relations.

use super::cards::card_end;
use super::written::folded;
use super::{Left, Mask, VEIL};
use kyf_exchange::to_drawio::Place;
use kyf_model::{
    Area, Device, Document, MAX_AREA_NAME, MAX_NOTE, MAX_RELATION_NAME, Note, ObjectId, Relation, shorten,
};
use std::collections::HashMap;
use std::ops::Range;

/// Ce qui se dessine en plus des équipements et des câbles.
pub struct Drawn {
    pub areas: Vec<Area>,
    pub notes: Vec<Note>,
    pub relations: Vec<Relation>,
}

impl Drawn {
    pub fn of(document: &Document) -> Self {
        Self {
            areas: document.areas().to_vec(),
            notes: document.notes().to_vec(),
            relations: document.relations().to_vec(),
        }
    }

    /// Les mêmes, valeurs remplacées, numéros compris dans le nom d'une zone et dans une note. Une image peut montrer un nom ou une
    /// adresse : elle ne suit pas.
    pub fn masked(mut self, mask: &mut Mask) -> Self {
        for area in &mut self.areas {
            area.name = shorten(&mask.replacing(|own| own.text(&area.name)), MAX_AREA_NAME).0;
        }
        for note in &mut self.notes {
            note.text = mask.replacing(|own| own.note(&note.text));
            note.image = None;
        }
        for relation in &mut self.relations {
            relation.name = shorten(&mask.text(&relation.name), MAX_RELATION_NAME).0;
        }
        self
    }

    /// Les mêmes, avec des identifiants neufs. `names` et `pages` : ceux des équipements et des pages, d'avant à après. Un groupe reçoit le
    /// sien partout, équipements compris.
    pub fn renamed(
        mut self,
        names: &HashMap<ObjectId, ObjectId>,
        pages: &HashMap<ObjectId, ObjectId>,
        devices: &mut [Device],
    ) -> Self {
        // Une page et un équipement cités existent toujours.
        let page = |own: &mut ObjectId| {
            if let Some(new) = pages.get(own) {
                *own = new.clone();
            }
        };
        let device = |own: &mut ObjectId| {
            if let Some(new) = names.get(own) {
                *own = new.clone();
            }
        };
        for (rank, area) in self.areas.iter_mut().enumerate() {
            area.id = ObjectId::new(format!("z{}", rank + 1));
            area.page.iter_mut().for_each(page);
        }
        for (rank, note) in self.notes.iter_mut().enumerate() {
            note.id = ObjectId::new(format!("n{}", rank + 1));
            note.page.iter_mut().for_each(page);
        }
        for (rank, relation) in self.relations.iter_mut().enumerate() {
            relation.id = ObjectId::new(format!("r{}", rank + 1));
            [&mut relation.a, &mut relation.b].into_iter().for_each(device);
            relation.page.iter_mut().for_each(page);
            relation.elsewhere.iter_mut().for_each(|own| page(&mut own.page));
        }
        let mut groups: HashMap<ObjectId, ObjectId> = HashMap::new();
        let all = devices.iter_mut().map(|device| &mut device.group);
        let all = all.chain(self.areas.iter_mut().map(|area| &mut area.group));
        for group in all.chain(self.notes.iter_mut().map(|note| &mut note.group)) {
            let Some(own) = group else { continue };
            let next = groups.len() + 1;
            let new = groups.entry(own.clone());
            *own = new.or_insert_with(|| ObjectId::new(format!("k{next}"))).clone();
        }
        self
    }
}

fn shorten_lines(text: &str) -> String {
    text.chars().take(MAX_NOTE).collect()
}

/// Les adresses matérielles de cette ligne.
fn cards(line: &str) -> Vec<Range<usize>> {
    let (signs, places) = folded(line);
    let (mut all, mut at) = (Vec::new(), 0);
    while at < signs.len() {
        match card_end(&signs, at).filter(|end| *end > at) {
            Some(end) => {
                all.push(places[at]..places[end]);
                at = end;
            }
            None => at += 1,
        }
    }
    all
}

/// Vrai si le texte d'une note a une adresse matérielle.
pub fn has_card(text: &str) -> bool {
    text.lines().any(|line| !cards(line).is_empty())
}

fn without_cards(text: &str) -> String {
    let lines = text.split('\n').map(|line| {
        let (mut own, mut from) = (String::with_capacity(line.len()), 0);
        for card in cards(line) {
            own.push_str(&line[from..card.start]);
            own.push_str(VEIL);
            from = card.end;
        }
        own.push_str(&line[from..]);
        own
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// Leurs textes libres, et où ils sont.
pub fn texts(document: &Document) -> impl Iterator<Item = (Place, &str)> {
    let areas = document.areas().iter();
    let notes = document.notes().iter();
    let relations = document.relations().iter();
    areas
        .map(|area| (Place::AreaName, &*area.name))
        .chain(notes.map(|note| (Place::NoteText, &*note.text)))
        .chain(relations.map(|relation| (Place::RelationName, &*relation.name)))
}

impl Mask {
    /// Le texte d'une note. On y recopie des tables entières : avec les adresses IP, les adresses matérielles s'effacent aussi.
    pub(in crate::exporting) fn note(&mut self, text: &str) -> String {
        let own = self.lines(text, MAX_NOTE);
        if self.hidden.addresses {
            shorten_lines(&without_cards(&own))
        } else {
            own
        }
    }

    /// Comme [`Mask::text`], pour un texte de plusieurs lignes : elles demeurent, sauf si une valeur masquée s'étend sur deux. `max` : ses
    /// caractères, au plus.
    pub(super) fn lines(&mut self, text: &str, max: usize) -> String {
        // Un remplaçant peut être plus long que ce qu'il remplace.
        let cut = |own: String| match own.char_indices().nth(max) {
            Some((end, _)) => own.get(..end).unwrap_or_default().to_owned(),
            None => own,
        };
        if !self.works() {
            return text.to_owned();
        }
        if !text.contains('\n') {
            return cut(self.text(text));
        }
        let before = std::mem::take(&mut self.left);
        let own: Vec<String> = text.split('\n').map(|line| self.text(line)).collect();
        let own = own.join("\n");
        let own = self.text(&own);
        // Un texte ne compte qu'une fois, même si la valeur y est à plusieurs lignes.
        for (key, left) in std::mem::replace(&mut self.left, before) {
            let known = self.left.entry(key).or_insert(Left { count: 0, ..left });
            known.count += 1;
        }
        cut(own)
    }
}
