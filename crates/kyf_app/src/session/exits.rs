//! Les renvois : ce que l'on vise, ce qu'ils disent, et où ils mènent.

use super::{Insets, Session};
use crate::focus::Target;
use crate::page_texts;
use crate::plan::Plan;
use kyf_model::{Beyond, Document, Lead, ObjectId};
use kyf_scene::exit::Exit;
use kyf_scene::{Point, Rect, Shape};
use std::collections::HashSet;

/// Où mène un renvoi.
#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    /// Le rang de la page.
    pub page: usize,
    /// Ce qui s'y choisit : l'autre bout ; pour un groupe, l'équipement de départ s'il y est, sinon les autres bouts.
    pub objects: Vec<ObjectId>,
}

impl Plan {
    /// Un renvoi dans la scène.
    pub fn exit(&self, rank: usize) -> Option<&Exit> {
        match &self.scene().items.get(self.ties.exit(rank)?.0)?.shape {
            Shape::Exit(exit) => Some(exit),
            _ => None,
        }
    }

    fn lead(&self, rank: usize) -> Option<(&Beyond, &Lead)> {
        let beyond = self.document().beyond()?;
        Some((beyond, beyond.leads.get(rank)?))
    }

    /// Les câbles d'un renvoi.
    pub(crate) fn leaving(&self, rank: usize) -> impl Iterator<Item = &ObjectId> {
        let links = self.lead(rank).into_iter().flat_map(|(beyond, lead)| {
            let links = lead.links.iter();
            links.filter_map(|link| beyond.document.links().get(*link))
        });
        links.map(|link| &link.id)
    }
}

/// Les noms des autres bouts.
fn others<'a>((beyond, lead): (&'a Beyond, &'a Lead)) -> Vec<&'a str> {
    let others = lead.others.iter().filter_map(|id| beyond.document.device(id));
    others.map(|device| device.name.as_str()).collect()
}

impl Session {
    /// Les renvois que le plan montre encore à tort : leur équipement a bougé ou n'est plus là, leurs câbles non plus.
    pub(super) fn exits_aside(&self, is_touched: impl Fn(&ObjectId) -> bool) -> impl Iterator<Item = usize> {
        let leads = |document: &'_ Document| document.beyond().map_or(0, |beyond| beyond.leads.len());
        let count = leads(self.plan.document());
        let own: HashSet<&ObjectId> = match self.sheet.beyond() {
            Some(beyond) if count > 0 => beyond.document.links().iter().map(|link| &link.id).collect(),
            _ => HashSet::new(),
        };
        (0..count).filter(move |rank| {
            let device = self.plan.lead(*rank).map(|(_, lead)| &lead.device);
            device.is_none_or(|device| self.sheet.rank(device).is_none() || is_touched(device))
                || !self.plan.leaving(*rank).any(|id| own.contains(id))
        })
    }

    /// Le renvoi dont le cadre est sous ce point de l'écran : un clic y mène. Son trait, lui, n'est qu'un câble.
    pub fn exit_at(&self, point: Point) -> Option<usize> {
        let place = self.view.to_plan(point);
        let near = self.plan.index.candidates(&Rect::from_points(place, place));
        let exits = near.filter_map(|rank| match self.owner(rank)? {
            Target::Exit(rank) => Some(rank),
            _ => None,
        });
        exits
            .filter(|rank| self.exit_frame(*rank).is_some_and(|frame| frame.contains(point)))
            .last()
    }

    /// Le cadre d'un renvoi à l'écran, là où le montre le plan.
    fn exit_frame(&self, rank: usize) -> Option<Rect> {
        self.view.exit(self.plan.exit(rank)?, true).frame
    }

    /// La place d'un renvoi, déplacement compris : son cadre, ou son trait si l'on est trop loin.
    pub(super) fn place_of_exit(&self, rank: usize) -> Option<Rect> {
        let exit = self.plan.exit(rank)?;
        let placed = self.view.exit(exit, true);
        let place = placed.frame.unwrap_or_else(|| placed.bounds(&self.view));
        let device = self.sheet.device(&self.plan.lead(rank)?.1.device)?;
        let (from, to) = (
            self.view.to_screen(exit.from),
            self.place_of_device(device).center(),
        );
        let moved = |point: Point| Point::new(point.x + to.x - from.x, point.y + to.y - from.y);
        Some(Rect::from_points(moved(place.min), moved(place.max)))
    }

    /// Ce que dit un lecteur d'écran d'un renvoi.
    pub(super) fn spoken_exit(&self, rank: usize, chosen: bool) -> Option<String> {
        let own = self.plan.lead(rank)?;
        Some(page_texts::spoken_exit(&others(own), &own.1.page.name, chosen))
    }

    /// Ce que dit la bulle d'un renvoi.
    pub fn exit_hint(&self, rank: usize) -> Option<String> {
        let own = self.plan.lead(rank)?;
        Some(page_texts::exit_hint(&others(own), &own.1.page.name))
    }

    /// Le rang de la page où mène ce renvoi.
    pub fn page_past(&self, rank: usize) -> Option<usize> {
        let (_, lead) = self.plan.lead(rank)?;
        self.document.page_rank(Some(&lead.page.id))
    }

    /// Où mène ce câble, s'il quitte la page.
    pub fn way(&self, link: &ObjectId) -> Option<Way> {
        let Some(Target::Exit(rank)) = self.plan.target(link.as_str()) else {
            return None;
        };
        let (_, lead) = self.plan.lead(rank)?;
        let document = self.document();
        let page = self.page_past(rank)?;
        let start = document.device(&lead.device);
        let start = start.filter(|device| document.place_on(device, page).is_some());
        let objects = match start {
            Some(start) if lead.others.len() > 1 => vec![start.id.clone()],
            _ => lead.others.clone(),
        };
        Some(Way { page, objects })
    }

    /// Choisit ces objets sur la page que l'on vient d'ouvrir, et les amène à l'écran.
    pub fn arrive(&mut self, objects: &[ObjectId], insets: Insets) {
        self.uncover(objects);
        self.select_only(objects.iter().cloned());
        if let Some(first) = self.selection().first().cloned() {
            self.move_keyboard(&first);
        }
        let chosen = self.selection().to_vec();
        let view = self.view_of(&chosen, insets);
        self.set_view(view);
    }
}
