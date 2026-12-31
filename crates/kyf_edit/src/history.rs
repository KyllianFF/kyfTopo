//! Annuler et rétablir.

use kyf_model::{Document, ModelError, ObjectId, Patch};
use std::collections::VecDeque;

/// Pas gardés, au plus.
pub const MAX_STEPS: usize = 200;
/// Mémoire estimée de tous les pas, au plus, en octets.
pub const MAX_WEIGHT: usize = 256 * 1024 * 1024;

/// Ce qu'un pas garde en plus de sa différence. L'historique n'en lit que le poids.
pub trait Extra: Default {
    /// Mémoire estimée, en octets.
    fn weight(&self) -> usize;
}

impl Extra for () {
    fn weight(&self) -> usize {
        0
    }
}

/// Un pas : une différence, et la sélection de chaque côté.
#[derive(Debug)]
struct Step<T> {
    patch: Patch,
    before: Vec<ObjectId>,
    after: Vec<ObjectId>,
    extra: T,
    /// Le poids, sans `extra`.
    own: usize,
}

impl<T: Extra> Step<T> {
    fn new(patch: Patch, before: Vec<ObjectId>, after: Vec<ObjectId>, extra: T) -> Self {
        let own = size_of::<Self>()
            + patch.weight()
            + size_of_val(before.as_slice())
            + size_of_val(after.as_slice());
        Self {
            patch,
            before,
            after,
            extra,
            own,
        }
    }

    fn weight(&self) -> usize {
        self.own + self.extra.weight()
    }
}

/// Ce que rend « Annuler » ou « Rétablir ».
#[derive(Clone, Debug, PartialEq)]
pub struct Restored {
    /// Le document.
    pub document: Document,
    /// Ce qui vient de changer.
    pub patch: Patch,
    /// La sélection de ce moment-là.
    pub selection: Vec<ObjectId>,
}

/// Les pas d'un schéma, faits et annulés. `T` : ce que chacun garde en plus, voir [`History::revise`].
#[derive(Debug)]
pub struct History<T = ()> {
    steps: VecDeque<Step<T>>,
    /// Les pas faits. Les suivants sont annulés.
    done: usize,
    weight: usize,
    /// Le geste du dernier pas, tant qu'il peut encore grandir.
    open: Option<u64>,
    max_steps: usize,
    max_weight: usize,
}

impl<T: Extra> Default for History<T> {
    fn default() -> Self {
        Self::with_limits(MAX_STEPS, MAX_WEIGHT)
    }
}

impl<T: Extra> History<T> {
    pub(crate) fn with_limits(max_steps: usize, max_weight: usize) -> Self {
        Self {
            steps: VecDeque::new(),
            done: 0,
            weight: 0,
            open: None,
            max_steps,
            max_weight,
        }
    }

    /// Ajoute un pas, une fois sa différence appliquée. Ce qui était annulé est oublié. Une différence sans effet ne compte
    /// pas : « Rétablir » reste possible.
    ///
    /// Au-delà des bornes, les pas les plus anciens partent. Le dernier reste toujours, même trop lourd à lui seul.
    pub fn push(&mut self, patch: Patch, before: Vec<ObjectId>, after: Vec<ObjectId>) {
        if patch.is_empty() {
            return;
        }
        self.open = None;
        while self.steps.len() > self.done {
            self.steps.pop_back();
        }
        self.steps
            .push_back(Step::new(patch, before, after, T::default()));
        self.settle();
    }

    /// Comme [`History::push`], mais les différences d'un même geste ne font qu'un pas : une flèche tenue, par exemple. `gesture`
    /// le désigne ; [`History::close`] le termine.
    ///
    /// Un geste revenu à son départ ne laisse aucun pas : ce que le sien gardait en plus est rendu.
    pub fn push_joined(
        &mut self,
        gesture: u64,
        patch: Patch,
        before: Vec<ObjectId>,
        after: Vec<ObjectId>,
    ) -> Option<T> {
        if patch.is_empty() {
            return None;
        }
        let last = self.steps.back().filter(|_| self.open == Some(gesture));
        let joined = last
            .filter(|last| last.after == before)
            .and_then(|last| last.patch.then(&patch));
        let Some(joined) = joined else {
            self.push(patch, before, after);
            self.open = Some(gesture);
            return None;
        };
        let last = self.steps.pop_back()?;
        let back = if joined.is_empty() {
            // Revenu au départ : il ne reste rien à annuler, et le pas d'avant n'est pas à ce geste.
            self.open = None;
            Some(last.extra)
        } else {
            self.steps
                .push_back(Step::new(joined, last.before, after, last.extra));
            None
        };
        self.settle();
        back
    }

    /// Ce que gardent en plus le dernier pas fait et le premier pas annulé.
    pub fn around(&self) -> (Option<&T>, Option<&T>) {
        let extra = |rank: usize| self.steps.get(rank).map(|step| &step.extra);
        (self.done.checked_sub(1).and_then(extra), extra(self.done))
    }

    /// Change ce que gardent en plus ces deux mêmes pas. Les bornes ne sont revues qu'au prochain ajout.
    pub fn revise(&mut self, change: impl FnOnce(Option<&mut T>, Option<&mut T>)) {
        let (done, undone) = self.steps.make_contiguous().split_at_mut(self.done);
        let (mut last, mut next) = (done.last_mut(), undone.first_mut());
        let weigh = |last: &Option<&mut Step<T>>, next: &Option<&mut Step<T>>| {
            let both = [last, next].into_iter().flatten();
            both.map(|step| step.extra.weight()).sum::<usize>()
        };
        self.weight -= weigh(&last, &next);
        change(
            last.as_mut().map(|step| &mut step.extra),
            next.as_mut().map(|step| &mut step.extra),
        );
        self.weight += weigh(&last, &next);
    }

    /// Termine le geste en cours : la prochaine différence fera un nouveau pas.
    pub fn close(&mut self) {
        self.open = None;
    }

    /// Après un ajout : tous les pas sont faits, et les bornes tiennent.
    fn settle(&mut self) {
        self.weight = self.steps.iter().map(Step::weight).sum();
        while self.steps.len() > 1 && (self.steps.len() > self.max_steps || self.weight > self.max_weight) {
            self.weight -= self.steps.pop_front().map_or(0, |step| step.weight());
        }
        self.done = self.steps.len();
    }

    /// Vrai s'il y a un pas à annuler.
    pub fn can_undo(&self) -> bool {
        self.done > 0
    }

    /// Vrai s'il y a un pas à rétablir.
    pub fn can_redo(&self) -> bool {
        self.done < self.steps.len()
    }

    /// La mémoire estimée de tous les pas, en octets.
    pub fn weight(&self) -> usize {
        self.weight
    }

    /// Annule le dernier pas. `None` s'il n'y en a aucun.
    ///
    /// # Errors
    /// Ce document n'est pas celui du dernier pas : rien ne change.
    pub fn undo(&mut self, document: &Document) -> Result<Option<Restored>, ModelError> {
        self.open = None;
        let Some((done, step)) = self
            .done
            .checked_sub(1)
            .and_then(|rank| Some((rank, self.steps.get(rank)?)))
        else {
            return Ok(None);
        };
        let restored = restored(document, step.patch.reversed(), &step.before)?;
        self.done = done;
        Ok(Some(restored))
    }

    /// Refait le premier pas annulé. `None` s'il n'y en a aucun.
    ///
    /// # Errors
    /// Ce document n'est pas celui d'avant ce pas : rien ne change.
    pub fn redo(&mut self, document: &Document) -> Result<Option<Restored>, ModelError> {
        self.open = None;
        let Some(step) = self.steps.get(self.done) else {
            return Ok(None);
        };
        let restored = restored(document, step.patch.clone(), &step.after)?;
        self.done += 1;
        Ok(Some(restored))
    }
}

fn restored(document: &Document, patch: Patch, selection: &[ObjectId]) -> Result<Restored, ModelError> {
    Ok(Restored {
        document: document.apply(&patch)?,
        patch,
        selection: selection.to_vec(),
    })
}
