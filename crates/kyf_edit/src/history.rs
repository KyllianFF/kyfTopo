//! Annuler et rétablir.

use kyf_model::{Document, ModelError, Patch};
use std::collections::VecDeque;

/// Pas gardés, au plus.
pub const MAX_STEPS: usize = 200;
/// Mémoire estimée de tous les pas, au plus, en octets. C'est aussi la borne de tous les schémas ouverts réunis : voir
/// [`History::shed`].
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

/// Un pas.
#[derive(Debug)]
struct Step<T> {
    patch: Patch,
    extra: T,
    /// Le poids, sans `extra`.
    own: usize,
}

impl<T: Extra> Step<T> {
    fn new(patch: Patch, extra: T) -> Self {
        let own = size_of::<Self>() + patch.weight();
        Self { patch, extra, own }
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
}

/// Les pas d'un schéma, faits et annulés. `T` : ce que chacun garde en plus, voir [`History::revise`].
#[derive(Debug)]
pub struct History<T = ()> {
    steps: VecDeque<Step<T>>,
    /// Les pas faits. Les suivants sont annulés.
    done: usize,
    weight: usize,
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
            max_steps,
            max_weight,
        }
    }

    /// Ajoute un pas, une fois sa différence appliquée. Ce qui était annulé est oublié. Une différence sans effet ne compte
    /// pas : « Rétablir » reste possible.
    ///
    /// Au-delà des bornes, les pas les plus anciens partent. Le dernier reste toujours, même trop lourd à lui seul.
    pub fn push(&mut self, patch: Patch) {
        if !patch.is_empty() {
            self.push_with(patch, T::default());
        }
    }

    /// Ajoute un pas qui change aussi ce que garde `extra`. Il compte, même si le document reste le même.
    pub fn push_with(&mut self, patch: Patch, extra: T) {
        while self.steps.len() > self.done {
            self.steps.pop_back();
        }
        self.steps.push_back(Step::new(patch, extra));
        // Tous les pas sont faits, et les bornes tiennent.
        self.weight = self.steps.iter().map(Step::weight).sum();
        while self.steps.len() > 1 && (self.steps.len() > self.max_steps || self.weight > self.max_weight) {
            self.weight -= self.steps.pop_front().map_or(0, |step| step.weight());
        }
        self.done = self.steps.len();
    }

    /// Joint au dernier pas une différence déjà appliquée, pour que les deux s'annulent ensemble. Seuls les réglages du schéma se
    /// joignent : ils ne touchent aucun objet du pas. Rend la différence si ce n'est pas possible : il faut alors en faire un pas.
    pub fn join(&mut self, patch: Patch) -> Result<(), Box<Patch>> {
        let only = Patch {
            settings: patch.settings.clone(),
            ..Patch::default()
        };
        let is_last = self.done > 0 && self.done == self.steps.len();
        let Some(step) = self.steps.back_mut().filter(|_| is_last && patch == only) else {
            return Err(Box::new(patch));
        };
        let before = self.weight - step.weight();
        step.patch.settings = match (step.patch.settings.take(), patch.settings) {
            (Some(first), Some(last)) => Some(Box::new((first.0, last.1))),
            (first, last) => first.or(last),
        };
        step.own = size_of::<Step<T>>() + step.patch.weight();
        self.weight = before + step.weight();
        Ok(())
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

    /// Rend de la mémoire à un autre schéma : oublie les pas les plus anciens jusqu'à en avoir libéré `wanted` octets, si possible.
    /// Le dernier pas fait reste toujours ; s'il n'y en a pas, le premier pas annulé. Rend ce qui a été libéré.
    pub fn shed(&mut self, wanted: usize) -> usize {
        let before = self.weight;
        while before - self.weight < wanted && self.steps.len() > 1 {
            let step = if self.done > 1 {
                self.done -= 1;
                self.steps.pop_front()
            } else {
                // Un pas annulé ne se refait qu'après ceux d'avant : le dernier part le premier.
                self.steps.pop_back()
            };
            self.weight -= step.map_or(0, |step| step.weight());
        }
        before - self.weight
    }

    /// Annule le dernier pas. `None` s'il n'y en a aucun.
    ///
    /// # Errors
    /// Ce document n'est pas celui du dernier pas : rien ne change.
    pub fn undo(&mut self, document: &Document) -> Result<Option<Restored>, ModelError> {
        let Some((done, step)) = self
            .done
            .checked_sub(1)
            .and_then(|rank| Some((rank, self.steps.get(rank)?)))
        else {
            return Ok(None);
        };
        let restored = restored(document, step.patch.reversed())?;
        self.done = done;
        Ok(Some(restored))
    }

    /// Refait le premier pas annulé. `None` s'il n'y en a aucun.
    ///
    /// # Errors
    /// Ce document n'est pas celui d'avant ce pas : rien ne change.
    pub fn redo(&mut self, document: &Document) -> Result<Option<Restored>, ModelError> {
        let Some(step) = self.steps.get(self.done) else {
            return Ok(None);
        };
        let restored = restored(document, step.patch.clone())?;
        self.done += 1;
        Ok(Some(restored))
    }
}

fn restored(document: &Document, patch: Patch) -> Result<Restored, ModelError> {
    Ok(Restored {
        document: document.apply(&patch)?,
        patch,
    })
}
