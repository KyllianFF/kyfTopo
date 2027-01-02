//! Le voisinage d'un équipement (planche 2U) : lui, ceux qu'un câble relie directement à lui sur cette page, et les câbles entre eux tous.
//!
//! Regarder n'est pas modifier : rien ici ne change le document, son fichier ni l'historique.
//!
//! - Un agrégat ne fait qu'un voisin ; une relation n'en fait pas. Elle se voit si ses deux équipements se voient.
//! - Une zone se voit si elle contient un équipement montré, mais ne se choisit pas : la déplacer emporterait ce qui est caché.
//! - Les textes et les notes ne se voient pas. Les renvois vers d'autres pages sont ceux du centre.
//! - Ce que l'on ajoute se voit jusqu'à la sortie.

use crate::review::name;
use kyf_model::{Device, Document, Link, ObjectId};
use std::collections::{HashMap, HashSet};

pub mod texts;

/// Pourquoi « Voisinage » ne s'allume pas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// Rien n'est choisi, ou autre chose qu'un équipement.
    NoDevice,
    /// Plusieurs objets sont choisis.
    Several,
    /// Cet équipement n'a aucun câble vers un autre de la page.
    NoCable(String),
}

/// L'équipement dont on peut montrer le voisinage, d'après ce qui est choisi.
///
/// # Errors
/// Pourquoi il n'y en a pas.
pub fn centre<'a>(sheet: &'a Document, chosen: &[ObjectId]) -> Result<&'a Device, Why> {
    let mut devices = chosen.iter().filter_map(|id| sheet.device(id));
    let Some(device) = devices.next() else {
        return Err(Why::NoDevice);
    };
    if chosen.len() > 1 {
        return Err(Why::Several);
    }
    let has_cable = sheet
        .links()
        .iter()
        .any(|link| across(link, &device.id).is_some());
    if has_cable {
        Ok(device)
    } else {
        Err(Why::NoCable(name(device)))
    }
}

/// L'autre équipement d'un câble de celui-ci.
fn across<'a>(link: &'a Link, device: &ObjectId) -> Option<&'a ObjectId> {
    let (a, b) = (&link.a.device, &link.b.device);
    match (a == device, b == device) {
        (true, false) => Some(b),
        (false, true) => Some(a),
        _ => None,
    }
}

/// Ce que montre le voisinage d'un équipement, et ce qu'il cache.
#[derive(Clone, Debug, PartialEq)]
pub struct Neighbours {
    /// L'équipement du centre, et son nom.
    pub centre: ObjectId,
    name: String,
    /// Combien d'équipements un câble lui relie.
    pub count: usize,
    /// Combien la page en a.
    pub total: usize,
    /// Les équipements qui se voient, dans l'ordre de la page.
    pub devices: Vec<ObjectId>,
    /// Ceux dont des câbles sont cachés, et combien.
    pub more: Vec<(ObjectId, usize)>,
    /// Tout ce que l'on ne voit pas.
    hidden: HashSet<ObjectId>,
    /// Les zones que l'on voit, et qui ne se choisissent pas.
    fixed: HashSet<ObjectId>,
}

impl Neighbours {
    /// Le voisinage de `centre` sur `sheet`, une page de `document`. `kept` : ce qui se voit quoi qu'il arrive. `None` si cet équipement
    /// n'est pas sur la page.
    pub fn of(
        document: &Document,
        sheet: &Document,
        centre: &ObjectId,
        kept: &HashSet<ObjectId>,
    ) -> Option<Self> {
        let name = name(sheet.device(centre)?);
        let links = sheet.links().iter();
        let near: HashSet<&ObjectId> = links.filter_map(|link| across(link, centre)).collect();
        let is_shown = |id: &ObjectId| id == centre || near.contains(id) || kept.contains(id);
        let mut hidden = HashSet::new();
        let (shown, gone): (Vec<&Device>, Vec<&Device>) =
            sheet.devices().iter().partition(|device| is_shown(&device.id));
        hidden.extend(gone.iter().map(|device| device.id.clone()));
        let more = Self::cables(sheet, centre, is_shown, &mut hidden);
        for own in document.relations() {
            let ends = [&own.a, &own.b];
            let here = ends.iter().filter(|end| sheet.rank(end).is_some());
            // Celle qui mène à une autre page suit la règle des renvois.
            let is_seen = match here.clone().count() {
                2 => here.clone().all(|end| is_shown(end)),
                _ => here.clone().all(|end| *end == centre),
            };
            if !is_seen {
                hidden.insert(own.id.clone());
            }
        }
        let notes = sheet.notes().iter().filter(|note| !kept.contains(&note.id));
        hidden.extend(notes.map(|note| note.id.clone()));
        let mut fixed = HashSet::new();
        for area in sheet.areas() {
            let is_added = kept.contains(&area.id);
            if !is_added && !shown.iter().any(|device| area.holds(device.position)) {
                hidden.insert(area.id.clone());
            } else if !is_added || gone.iter().any(|device| area.holds(device.position)) {
                fixed.insert(area.id.clone());
            }
        }
        // Ce qui est caché dans une zone ajoutée partirait aussi avec elle : une note, ou une autre zone.
        for area in sheet.areas() {
            if !hidden.contains(&area.id) && !fixed.contains(&area.id) {
                let inside = kyf_edit::inside(sheet, std::slice::from_ref(&area.id));
                if inside.iter().any(|id| hidden.contains(id)) {
                    fixed.insert(area.id.clone());
                }
            }
        }
        let count = |device: &&&Device| more.get(&device.id).copied();
        Some(Self {
            centre: centre.clone(),
            name,
            count: near.len(),
            total: sheet.devices().len(),
            devices: shown.iter().map(|device| device.id.clone()).collect(),
            more: shown
                .iter()
                .filter_map(|device| Some((device.id.clone(), count(&device)?)))
                .collect(),
            hidden,
            fixed,
        })
    }

    /// Met dans `hidden` les câbles qui ne se voient pas, et compte ceux de chaque équipement qui se voit.
    fn cables(
        sheet: &Document,
        centre: &ObjectId,
        is_shown: impl Fn(&ObjectId) -> bool,
        hidden: &mut HashSet<ObjectId>,
    ) -> HashMap<ObjectId, usize> {
        let mut more: HashMap<ObjectId, usize> = HashMap::new();
        let here = sheet.links().iter().filter(|link| {
            let ends = [&link.a.device, &link.b.device];
            !ends.into_iter().all(&is_shown)
        });
        // Ceux qui mènent à une autre page, sauf ceux du centre.
        let away = sheet.beyond().into_iter().flat_map(|beyond| {
            let leads = beyond.leads.iter().filter(|lead| lead.device != *centre);
            leads.flat_map(|lead| {
                lead.links
                    .iter()
                    .filter_map(|rank| beyond.document.links().get(*rank))
            })
        });
        for link in here.chain(away) {
            hidden.insert(link.id.clone());
            let ends = [&link.a.device, &link.b.device].into_iter();
            for end in ends.filter(|end| sheet.rank(end).is_some() && is_shown(end)) {
                *more.entry(end.clone()).or_default() += 1;
            }
        }
        more
    }

    /// Vrai si ceci ne se voit pas.
    pub fn hides(&self, object: &str) -> bool {
        self.hidden.contains(object)
    }

    /// Vrai si ceci ne se choisit pas : il est caché, ou c'est une zone qui emporterait ce qui l'est.
    pub fn refuses(&self, object: &str) -> bool {
        self.hides(object) || self.fixed.contains(object)
    }
}

/// Une page, et ce que l'on en voit.
type Seen<'a> = (&'a Document, &'a Neighbours);

/// Vrai si un changement ne se voit pas : un équipement, un câble, une relation, une zone ou une note cachés avant comme après. Ce qui part
/// ou arrive avec un équipement montré n'en est pas : son « + 4 » le disait, ou le dira.
pub(crate) fn touches_hidden(before: Seen<'_>, after: Seen<'_>) -> bool {
    let changes = |id: &ObjectId| {
        let own = |(sheet, near): Seen<'_>| !near.hides(id.as_str()) && sheet.rank(id).is_some();
        (own(before) || own(after)) && before.0.device(id) != after.0.device(id)
    };
    let told = |a: &ObjectId, b: &ObjectId| changes(a) || changes(b);
    let near = (before.1, after.1);
    let (old, new) = (before.0, after.0);
    differs((old.devices(), new.devices()), near, |own| &own.id, |_| false)
        || differs(
            (old.links(), new.links()),
            near,
            |own| &own.id,
            |own| told(&own.a.device, &own.b.device),
        )
        || differs(
            (old.relations(), new.relations()),
            near,
            |own| &own.id,
            |own| told(&own.a, &own.b),
        )
        || differs((old.notes(), new.notes()), near, |own| &own.id, |_| false)
        || differs((old.areas(), new.areas()), near, |own| &own.id, |_| false)
}

/// La même chose pour une sorte d'objets. `is_told` : ce que l'on sait parti ou arrivé avec un autre.
fn differs<'a, T: PartialEq>(
    (before, after): (&'a [T], &'a [T]),
    (was, is): (&Neighbours, &Neighbours),
    id: impl Fn(&'a T) -> &'a ObjectId,
    is_told: impl Fn(&'a T) -> bool,
) -> bool {
    let old: HashMap<&ObjectId, &T> = before.iter().map(|own| (id(own), own)).collect();
    let new: HashMap<&ObjectId, &T> = after.iter().map(|own| (id(own), own)).collect();
    let gone = before.iter().filter(|own| !new.contains_key(id(own)));
    let changed = after.iter().filter(|own| old.get(id(own)) != Some(own));
    // Seule la page qui l'a sait si on le voit.
    let is_hidden = |own: &ObjectId| {
        let before = !old.contains_key(own) || was.hides(own.as_str());
        before && (!new.contains_key(own) || is.hides(own.as_str()))
    };
    gone.chain(changed).any(|own| is_hidden(id(own)) && !is_told(own))
}

#[cfg(test)]
mod tests;
