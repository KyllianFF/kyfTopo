//! Masquer les zones, les notes et les relations.

use super::lists::lists;
use super::written::folded;
use super::{Left, Mask};
use kyf_exchange::to_drawio::Place;
use kyf_model::{
    Area, Device, Document, MAX_AREA_NAME, MAX_NOTE, MAX_RELATION_NAME, Note, ObjectId, Relation, one_line,
    shorten,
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

    /// Les mêmes, valeurs remplacées. Une image peut montrer un nom ou une adresse : elle ne suit pas.
    pub fn masked(mut self, mask: &mut Mask) -> Self {
        for area in &mut self.areas {
            area.name = shorten(&mask.text(&area.name), MAX_AREA_NAME).0;
        }
        for note in &mut self.notes {
            note.text = mask.replacing(|own| own.lines(&note.text, MAX_NOTE));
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

/// Les mêmes signes, sur une seule ligne.
pub(super) fn flat(signs: &[char]) -> Vec<char> {
    let flat = |sign: &char| if sign.is_whitespace() { ' ' } else { *sign };
    signs.iter().map(flat).collect()
}

impl Mask {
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
        let text = &*self.unbroken(text);
        let before = std::mem::take(&mut self.left);
        // Une suite qui continue sur une autre ligne y est toujours une suite : « VLAN », puis ses numéros.
        let clean: Vec<String> = text.split('\n').map(one_line).collect();
        let lists = lists(&flat(&folded(&clean.join("\n")).0));
        let (mut start, mut own) = (0, Vec::new());
        for (line, clean) in text.split('\n').zip(&clean) {
            let end = start + folded(clean).0.len();
            let around = lists.iter().filter(|list| list.start < end && start < list.end);
            let around: Vec<Range<usize>> = around
                .map(|list| list.start.saturating_sub(start)..list.end.min(end) - start)
                .collect();
            own.push(self.line(line, &around));
            start = end + 1;
        }
        let own = own.join("\n");
        let own = self.text(&own);
        // Un texte ne compte qu'une fois, même si la valeur y est à plusieurs lignes.
        for (key, left) in std::mem::replace(&mut self.left, before) {
            let known = self.left.entry(key).or_insert(Left { count: 0, ..left });
            known.count += 1;
        }
        cut(own)
    }

    /// Ce texte, sans les adresses matérielles qu'un retour à la ligne coupe : ligne par ligne, il en resterait un bout. Les lignes où il
    /// n'y en a pas ne changent pas.
    fn unbroken(&mut self, text: &str) -> String {
        let raw: Vec<&str> = text.split('\n').collect();
        let clean: Vec<String> = raw.iter().map(|line| one_line(line)).collect();
        let whole = clean.join("\n");
        let (signs, places) = folded(&whole);
        let breaks: Vec<bool> = signs.iter().map(|sign| *sign == '\n').collect();
        let signs = flat(&signs);
        let lists = lists(&signs);
        let (mut found, mut at) = (Vec::new(), 0);
        while at < signs.len() {
            let Some(end) = self.card_end(&signs, &lists, at) else {
                at += 1;
                continue;
            };
            if breaks[at..end].contains(&true) {
                let stand = self.card_stand(&signs[at..end]);
                found.push((places[at]..places[end], self.written(stand)));
            }
            at = end;
        }
        // De la dernière à la première : ce qui précède garde sa place. Une ligne que rien ne touche reste comme elle était.
        let mut lines: Vec<(&str, Option<String>)> = raw.into_iter().map(|line| (line, None)).collect();
        for (own, stand) in found.into_iter().rev() {
            let place = |at: usize| {
                let before = &whole[..at];
                let start = before.rfind('\n').map_or(0, |at| at + 1);
                (before.matches('\n').count(), at - start)
            };
            let ((first, from), (last, to)) = (place(own.start), place(own.end));
            let rest = lines[last].1.as_ref().unwrap_or(&clean[last])[to..].to_owned();
            lines[first].1 = Some(format!("{}{stand}{rest}", &clean[first][..from]));
            lines.drain(first + 1..=last);
        }
        let lines: Vec<&str> = lines
            .iter()
            .map(|(raw, own)| own.as_deref().unwrap_or(raw))
            .collect();
        lines.join("\n")
    }
}
