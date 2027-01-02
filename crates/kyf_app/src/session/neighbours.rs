//! Le voisinage de ce schéma : ce que l'on en montre, comment on y entre, et ce qui en fait sortir. C'est une façon de regarder : ni le
//! document, ni son fichier, ni l'historique n'y changent, et un schéma en lecture seule s'y prête aussi.

use super::{Frame, Insets, Session};
use crate::focus::Target;
use crate::neighbours::{Neighbours, Why, centre, texts, touches_hidden};
use crate::plan::{Plan, Version};
use crate::texts::Notice;
use kyf_edit::Report;
use kyf_model::{Document, ObjectId};
use kyf_scene::{Point, Rect, View};
use std::collections::HashSet;
use std::sync::Arc;

/// Le plus près où va la vue pour montrer un voisinage.
pub(super) const MOST: f64 = 1.5;

/// Le voisinage que l'on regarde.
#[derive(Clone)]
pub(super) struct Near {
    own: Arc<Neighbours>,
    /// Ce que l'on a ajouté depuis que l'on y est : cela se voit jusqu'à la sortie.
    added: HashSet<ObjectId>,
    /// D'où l'on regardait avant d'y entrer : la vue, la taille de la fenêtre, et ce qu'elle cadrait.
    before: (View, Point, Option<Frame>),
    /// Ce que le plan à l'écran montrerait, et que l'on ne voit pas.
    targets: HashSet<Target>,
    /// Combien de câbles cachés le dernier changement a retirés.
    gone: usize,
    /// Un autre à chaque fois que ce que l'on voit change.
    stamp: Version,
}

impl Near {
    /// Ce qui est caché dans ce plan.
    fn targets(&self, plan: &Plan) -> HashSet<Target> {
        let shown = plan.document();
        let is_hidden = |id: &ObjectId| self.own.hides(id.as_str());
        let of = |ids: &mut dyn Iterator<Item = &ObjectId>, target: fn(usize) -> Target| {
            let hidden = ids.enumerate().filter(|(_, id)| is_hidden(id));
            hidden.map(|(rank, _)| target(rank)).collect::<Vec<_>>()
        };
        let mut all = of(&mut shown.devices().iter().map(|own| &own.id), Target::Device);
        all.extend(of(&mut shown.links().iter().map(|own| &own.id), Target::Cable));
        all.extend(of(&mut shown.areas().iter().map(|own| &own.id), Target::Area));
        all.extend(of(&mut shown.notes().iter().map(|own| &own.id), Target::Note));
        // L'étiquette de plusieurs câbles vaut tant qu'il s'en voit un.
        let cable = |rank: &usize| shown.links().get(*rank).is_none_or(|own| is_hidden(&own.id));
        let sets = plan.ties.sets().iter().enumerate();
        let sets = sets.filter(|(_, cables)| cables.iter().all(cable));
        all.extend(sets.map(|(set, _)| Target::Cables(set)));
        let exits = 0..shown.beyond().map_or(0, |beyond| beyond.leads.len());
        let exits = exits.filter(|rank| plan.leaving(*rank).all(is_hidden));
        all.extend(exits.map(Target::Exit));
        all.into_iter().collect()
    }
}

impl Session {
    /// Le voisinage que l'on regarde. `None` : on voit toute la page.
    pub fn neighbours(&self) -> Option<&Arc<Neighbours>> {
        self.near.as_ref().map(|near| &near.own)
    }

    /// Si « Voisinage » s'allume ou s'éteint en ce moment.
    ///
    /// # Errors
    /// Pourquoi il ne s'allume pas. Jamais quand il est allumé.
    pub fn can_turn_near(&self) -> Result<(), Why> {
        if self.near.is_some() {
            return Ok(());
        }
        centre(&self.sheet, &self.selection).map(|_| ())
    }

    /// Montre le voisinage de l'équipement choisi, cadré entre les barres, ou remontre toute la page là où on l'avait laissée. Sans effet
    /// pendant un déplacement.
    ///
    /// # Errors
    /// Pourquoi il ne se montre pas : rien ne change.
    pub fn turn_near(&mut self, insets: Insets) -> Result<(), Why> {
        if self.drag.is_some() || self.leave_near() {
            return Ok(());
        }
        let centre = centre(&self.sheet, &self.selection)?.id.clone();
        self.show_near(&centre, insets);
        Ok(())
    }

    /// Passe au voisinage de cet équipement, et le choisit. Faux si aucun voisinage ne se montre, ou s'il n'est pas sur cette page.
    pub fn go_near(&mut self, id: &ObjectId, insets: Insets) -> bool {
        let goes = self.near.is_some() && self.drag.is_none() && self.show_near(id, insets);
        if goes {
            self.select_only([id.clone()]);
            self.move_keyboard(id);
        }
        goes
    }

    fn show_near(&mut self, centre: &ObjectId, insets: Insets) -> bool {
        let (added, before) = match self.near.take() {
            Some(near) => (near.added, near.before),
            None => (HashSet::new(), (self.view, self.size, self.frame)),
        };
        let Some(own) = Neighbours::of(&self.document, &self.sheet, centre, &added) else {
            return false;
        };
        self.near = Some(Near {
            own: Arc::new(own),
            added,
            before,
            targets: HashSet::new(),
            gone: 0,
            stamp: Version::next(),
        });
        self.see_again();
        if self.current.as_ref().is_some_and(|id| self.hides(id.as_str())) {
            self.current = Some(centre.clone());
        }
        self.fit(insets);
        true
    }

    /// Ce que l'on voit vient de changer : ce qui est caché ne reste ni choisi, ni survolé.
    fn see_again(&mut self) {
        self.selection = self.existing(self.selection.iter().cloned());
        self.look_again();
    }

    /// Remontre toute la page, d'où on la regardait avant. Faux si on la voyait déjà.
    pub fn leave_near(&mut self) -> bool {
        let Some(near) = self.near.take() else {
            return false;
        };
        let (view, size, frame) = near.before;
        self.look_back(view, size, frame);
        self.look_again();
        true
    }

    /// On va choisir ceci : si l'on ne peut pas, toute la page se remontre, et la vue reste où elle est.
    pub fn uncover<'a>(&mut self, ids: impl IntoIterator<Item = &'a ObjectId>) {
        let Some(near) = &self.near else { return };
        if ids.into_iter().any(|id| near.own.refuses(id.as_str())) {
            self.near = None;
            self.look_again();
        }
    }

    /// Vrai si cet objet est sur la page, et que le voisinage le cache.
    pub fn hides(&self, object: &str) -> bool {
        self.near.as_ref().is_some_and(|near| near.own.hides(object))
    }

    /// Un autre à chaque fois que le voisinage change. `None` : on voit toute la page.
    pub fn near_stamp(&self) -> Option<Version> {
        self.near.as_ref().map(|near| near.stamp)
    }

    /// Vrai si cette zone se voit, et ne se choisit pas.
    pub(super) fn is_fixed(&self, target: Target) -> bool {
        let Target::Area(rank) = target else {
            return false;
        };
        let area = self.plan.document().areas().get(rank);
        let own = self.near.as_ref().zip(area);
        own.is_some_and(|(near, area)| near.own.refuses(area.id.as_str()))
    }

    /// Vrai si le voisinage cache ceci dans le plan.
    pub(super) fn is_beyond(&self, target: Target) -> bool {
        self.near
            .as_ref()
            .is_some_and(|near| near.targets.contains(&target))
    }

    /// Ce que le voisinage cache dans le plan.
    pub(super) fn beyond(&self) -> impl Iterator<Item = Target> {
        let near = self.near.iter();
        near.flat_map(|near| near.targets.iter().copied())
    }

    /// Le plan, ou ce que l'on voit, vient de changer.
    pub(super) fn find_beyond(&mut self) {
        let targets = self.near.as_ref().map(|near| near.targets(&self.plan));
        if let Some((near, targets)) = self.near.as_mut().zip(targets) {
            near.targets = targets;
        }
    }

    /// Ceci arrive dans le schéma, et se verra.
    pub(super) fn keep_near(&mut self, report: &Report) {
        if let Some(near) = &mut self.near {
            let added = report.added.iter().map(|added| &added.id);
            let one = report.linked.iter().map(|linked| &linked.id);
            let one = one.chain(report.related.iter().map(|related| &related.id));
            near.added.extend(added.chain(&report.drawn).chain(one).cloned());
        }
    }

    /// Le document vient de changer, sur la même page : `before` est ce qu'elle montrait. Le voisinage suit. Toute la page se remontre si
    /// son centre est parti, ou si quelque chose de caché a changé : on le verrait sinon trop tard.
    pub(super) fn stay_near(&mut self, before: &Document) {
        let Some(near) = &mut self.near else { return };
        let left: HashSet<&ObjectId> = self.sheet.links().iter().map(|own| &own.id).collect();
        let gone = before.links().iter().filter(|own| !left.contains(&own.id));
        near.gone = gone.filter(|own| near.own.hides(own.id.as_str())).count();
        let own = Neighbours::of(&self.document, &self.sheet, &near.own.centre, &near.added);
        match own.filter(|own| !touches_hidden((before, &near.own), (&self.sheet, own))) {
            Some(own) if own == *near.own => {}
            Some(own) => (near.own, near.stamp) = (Arc::new(own), Version::next()),
            None => _ = self.leave_near(),
        }
    }

    /// Ce que dit une suppression qui vient de se faire, avec les câbles cachés qui sont partis : un équipement les emporte tous.
    pub fn with_unseen(&self, notice: Option<Notice>) -> Option<Notice> {
        let gone = self.near.as_ref().map_or(0, |near| near.gone);
        notice.map(|mut notice| {
            if notice.undoes.is_some() && gone > 0 {
                notice.text += &texts::gone(gone);
            }
            notice
        })
    }

    /// Regarde le voisinage que regardait un autre, le même schéma relu.
    pub(super) fn near_like(&mut self, other: &Self) {
        let centre = other.near.as_ref().and_then(|near| {
            let own = Neighbours::of(&self.document, &self.sheet, &near.own.centre, &near.added);
            Some((near, Arc::new(own?)))
        });
        self.near = centre.map(|(near, own)| Near { own, ..near.clone() });
        if let (None, Some(near)) = (&self.near, &other.near) {
            let (view, size, frame) = near.before;
            self.look_back(view, size, frame);
        }
        self.see_again();
    }

    /// La place à l'écran de tout ce que l'on voit. Les zones d'un voisinage n'y comptent pas : elles ont aussi la place de ce qui est
    /// caché.
    pub(super) fn whole_place(&self, view: &View) -> Option<Rect> {
        if self.near.is_none() {
            return self.scene().on_screen(view);
        }
        let items = self.scene().items.iter().enumerate();
        let items = items.filter(|(rank, _)| {
            let owner = self.plan.ties.owner(*rank);
            owner.is_none_or(|own| !matches!(own, Target::Area(_)) && !self.is_beyond(own))
        });
        let items = items.filter_map(|(_, item)| item.painted(view));
        let arcs = self.scene().relations.iter().filter(|own| self.shows_arc(own));
        let arcs = arcs.flat_map(|own| {
            let word = own.word.as_ref().and_then(|word| view.label(word));
            let arc = view.relation(own).map(|placed| placed.bounds());
            arc.into_iter().chain(word.map(|word| word.place))
        });
        items.chain(arcs).reduce(|all, one| all.union(&one))
    }

    /// Faux si le voisinage cache toutes les relations de cet arc.
    pub(super) fn shows_arc(&self, own: &kyf_scene::relation::Relation) -> bool {
        let shown = self.plan.document().relations();
        let mut all = own.relations.iter().filter_map(|rank| shown.get(*rank));
        self.near.is_none() || all.any(|own| !self.hides(own.id.as_str()))
    }
}

#[cfg(test)]
mod tests;
