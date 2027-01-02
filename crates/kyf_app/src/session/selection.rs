//! Ce qui est choisi : des équipements et des câbles, par leur identifiant, dans l'ordre où ils l'ont été.

use super::Session;
use crate::focus::{Chosen, Target};
use kyf_model::{Device, ObjectId};
use kyf_scene::{Point, Rect};
use std::collections::HashSet;

impl Session {
    /// Ce qui est choisi, dans l'ordre où chacun l'a été. Rien n'y est deux fois.
    pub fn selection(&self) -> &[ObjectId] {
        &self.selection
    }

    /// Vrai si cet objet est choisi.
    pub fn is_selected(&self, id: &ObjectId) -> bool {
        self.selection.contains(id)
    }

    /// L'équipement choisi, s'il est seul.
    pub fn selected(&self) -> Option<&Device> {
        self.document.device(self.alone()?)
    }

    /// L'équipement à qui « Poser et relier » propose de se relier : celui qui est choisi, s'il est seul. Juste après une pose reliée,
    /// c'est encore celui d'où elle partait, pour en relier plusieurs de suite.
    pub fn start(&self) -> Option<&Device> {
        let own = self.selected()?;
        let from = self.chained.as_ref().filter(|(posed, _)| *posed == own.id);
        from.and_then(|(_, from)| self.document.device(from))
            .or(Some(own))
    }

    /// L'utilisateur désigne lui-même ce qui est choisi, même s'il l'était déjà : le prochain câble partira de là.
    pub(crate) fn forget_start(&mut self) {
        self.chained = None;
    }

    /// L'objet choisi, s'il est seul.
    pub(super) fn alone(&self) -> Option<&ObjectId> {
        match self.selection.as_slice() {
            [id] => Some(id),
            _ => None,
        }
    }

    /// Les câbles choisis, s'il n'y a rien d'autre, dans l'ordre du schéma. Vide sinon.
    pub fn only_cables(&self) -> Vec<ObjectId> {
        // Un équipement parmi des milliers d'objets choisis arrête tout de suite.
        if self.selection.iter().any(|id| self.document.rank(id).is_some()) {
            return Vec::new();
        }
        let chosen: HashSet<&ObjectId> = self.selection.iter().collect();
        let links = self.document.links().iter().map(|link| &link.id);
        let links: Vec<ObjectId> = links.filter(|id| chosen.contains(id)).cloned().collect();
        if links.len() == chosen.len() {
            links
        } else {
            Vec::new()
        }
    }

    /// Choisit un équipement seul, ou rien.
    pub fn select(&mut self, id: Option<ObjectId>) {
        self.select_only(id);
    }

    /// Choisit ces objets, et eux seuls. Ce que le document n'a pas est laissé de côté.
    pub fn select_only(&mut self, ids: impl IntoIterator<Item = ObjectId>) {
        let selection = self.existing(ids);
        if self.selection != selection {
            self.chained = None;
            self.selection = selection;
            self.refocus();
        }
    }

    /// Ajoute ces objets au choix. S'ils y sont déjà tous, les en retire.
    pub fn toggle(&mut self, ids: &[ObjectId]) {
        if !ids.is_empty() && ids.iter().all(|id| self.is_selected(id)) {
            let left = self.selection.iter().filter(|id| !ids.contains(id));
            self.select_only(left.cloned().collect::<Vec<_>>());
        } else {
            self.select_also(ids.iter().cloned());
        }
    }

    /// Ajoute ces objets au choix.
    pub fn select_also(&mut self, ids: impl IntoIterator<Item = ObjectId>) {
        let before = std::mem::take(&mut self.selection);
        let all = self.existing(before.iter().cloned().chain(ids));
        self.selection = before;
        self.select_only(all);
    }

    /// Choisit tous les équipements, toutes les zones et toutes les notes, sans les câbles. Ce qui ne se dessine pas ne se choisit pas :
    /// il s'effacerait sans que personne le voie.
    pub fn select_all(&mut self) {
        let devices = self.sheet.devices().iter().map(|device| &device.id);
        let areas = self.sheet.areas().iter().map(|area| &area.id);
        let notes = self.sheet.notes().iter().map(|note| &note.id);
        let all = devices.chain(areas).chain(notes);
        self.select_only(all.cloned().collect::<Vec<_>>());
    }

    /// Les objets que désigne une cible : un équipement, un câble, ceux d'un agrégat, d'un renvoi ou ceux dont parle une étiquette, les
    /// relations d'un arc.
    pub fn objects(&self, target: Target) -> Vec<ObjectId> {
        let shown = self.plan.document();
        if let Target::Device(rank) = target {
            let id = shown.devices().get(rank).map(|device| device.id.clone());
            return self.existing(id);
        }
        if let Target::Area(rank) = target {
            let id = shown.areas().get(rank).map(|area| &area.id);
            return id
                .filter(|id| self.area(id).is_some() && !self.is_fixed(target))
                .cloned()
                .into_iter()
                .collect();
        }
        if let Target::Note(rank) = target {
            // Sans parcourir la page : un lecteur d'écran le demande pour chaque note, à chaque image.
            let id = shown.notes().get(rank).map(|note| &note.id);
            return id
                .filter(|id| self.note(id).is_some() && !self.hides(id.as_str()))
                .cloned()
                .into_iter()
                .collect();
        }
        if let Target::Exit(rank) = target {
            return self.existing(self.plan.leaving(rank).cloned());
        }
        if let Target::Relation(rank) = target {
            return self.existing(self.arc_ids(rank));
        }
        let links = self.plan.ties.links_of(target).into_iter();
        self.existing(links.filter_map(|rank| Some(shown.links().get(rank)?.id.clone())))
    }

    /// Les équipements dont le centre est dans cette zone du plan, dans l'ordre du document.
    pub fn devices_in(&self, area: &Rect) -> Vec<ObjectId> {
        let devices = self.sheet.devices().iter();
        let devices = devices.filter(|device| !self.hides(device.id.as_str()));
        let inside = devices.filter(|device| area.contains(Point::new(device.position.x, device.position.y)));
        inside.map(|device| device.id.clone()).collect()
    }

    /// Les rangs, dans le plan, de ce qui est choisi. Ce qu'il ne montre pas encore manque.
    pub(super) fn chosen(&self) -> Chosen {
        let shown = self.plan.document();
        let mut chosen = Chosen::default();
        let mut others = HashSet::new();
        for id in &self.selection {
            match shown.rank(id) {
                Some(rank) => _ = chosen.devices.insert(rank),
                None => _ = others.insert(id),
            }
        }
        others.retain(|id| {
            let (area, note) = (self.plan.areas.get(*id), self.plan.notes.get(*id));
            chosen.areas.extend(area);
            chosen.notes.extend(note);
            let arc = match self.plan.target(id.as_str()) {
                Some(Target::Relation(first)) => Some(first),
                _ => None,
            };
            chosen.relations.extend(arc);
            area.is_none() && note.is_none() && arc.is_none()
        });
        if !others.is_empty() {
            let links = shown.links().iter().enumerate();
            let links = links.filter(|(_, link)| others.contains(&link.id));
            chosen.cables = links
                .filter_map(|(rank, _)| self.plan.ties.bundle(rank))
                .collect();
            let exits = others
                .iter()
                .filter_map(|id| match self.plan.target(id.as_str()) {
                    Some(Target::Exit(rank)) => Some(rank),
                    _ => None,
                });
            let exits: HashSet<usize> = exits.collect();
            chosen.exits = exits
                .into_iter()
                .filter(|rank| self.plan.leaving(*rank).all(|id| others.contains(id)))
                .collect();
        }
        chosen
    }
}

impl Session {
    /// Ceux de ces objets qui touchent cette page, chacun une fois, dans l'ordre donné : ses équipements, ses zones, ses notes dessinées, et
    /// tout câble ou toute relation dont un bout au moins y est. Une note que rien ne montre s'effacerait sans que personne le voie ; ce que
    /// cache un voisinage, de même, et ce qu'emporterait une zone que l'on y voit.
    pub(super) fn existing(&self, ids: impl IntoIterator<Item = ObjectId>) -> Vec<ObjectId> {
        let is_here = |id: &ObjectId| self.sheet.rank(id).is_some();
        let mut seen = HashSet::new();
        let mut known: Vec<ObjectId> = ids.into_iter().filter(|id| seen.insert(id.clone())).collect();
        seen.retain(|id| !is_here(id) && self.known_area(id).is_none());
        if !seen.is_empty() {
            for area in self.sheet.areas() {
                seen.remove(&area.id);
            }
        }
        if !seen.is_empty() {
            for note in self.sheet.notes() {
                if seen.contains(&note.id) && kyf_layout::is_drawn(note) {
                    seen.remove(&note.id);
                }
            }
        }
        if !seen.is_empty() {
            for link in self.document.links() {
                if seen.contains(&link.id) && (is_here(&link.a.device) || is_here(&link.b.device)) {
                    seen.remove(&link.id);
                }
            }
            for own in self.document.relations() {
                if seen.contains(&own.id) && (is_here(&own.a) || is_here(&own.b)) {
                    seen.remove(&own.id);
                }
            }
            known.retain(|id| !seen.contains(id));
        }
        if let Some(near) = self.neighbours() {
            known.retain(|id| !near.refuses(id.as_str()));
        }
        known
    }
}
