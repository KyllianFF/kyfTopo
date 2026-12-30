//! Annuler et rétablir.

use kyf_model::{Document, ModelError, ObjectId, Patch};
use std::collections::VecDeque;

/// Pas gardés, au plus.
pub const MAX_STEPS: usize = 200;
/// Mémoire estimée de tous les pas, au plus, en octets.
pub const MAX_WEIGHT: usize = 256 * 1024 * 1024;

/// Un pas : une différence, et la sélection de chaque côté.
#[derive(Debug)]
struct Step {
    patch: Patch,
    before: Vec<ObjectId>,
    after: Vec<ObjectId>,
    weight: usize,
}

impl Step {
    fn new(patch: Patch, before: Vec<ObjectId>, after: Vec<ObjectId>) -> Self {
        let weight = size_of::<Self>()
            + patch.weight()
            + size_of_val(before.as_slice())
            + size_of_val(after.as_slice());
        Self {
            patch,
            before,
            after,
            weight,
        }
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

/// Les pas d'un schéma, faits et annulés.
#[derive(Debug)]
pub struct History {
    steps: VecDeque<Step>,
    /// Les pas faits. Les suivants sont annulés.
    done: usize,
    weight: usize,
    /// Le geste du dernier pas, tant qu'il peut encore grandir.
    open: Option<u64>,
    max_steps: usize,
    max_weight: usize,
}

impl Default for History {
    fn default() -> Self {
        Self::with_limits(MAX_STEPS, MAX_WEIGHT)
    }
}

impl History {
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
        self.steps.push_back(Step::new(patch, before, after));
        self.settle();
    }

    /// Comme [`History::push`], mais les différences d'un même geste ne font qu'un pas : une flèche tenue, par exemple. `gesture`
    /// le désigne ; [`History::close`] le termine.
    pub fn push_joined(&mut self, gesture: u64, patch: Patch, before: Vec<ObjectId>, after: Vec<ObjectId>) {
        if patch.is_empty() {
            return;
        }
        let last = self.steps.back().filter(|_| self.open == Some(gesture));
        let joined = last
            .filter(|last| last.after == before)
            .and_then(|last| last.patch.then(&patch));
        let Some(joined) = joined else {
            self.push(patch, before, after);
            self.open = Some(gesture);
            return;
        };
        let Some(last) = self.steps.pop_back() else { return };
        if joined.is_empty() {
            // Revenu au départ : il ne reste rien à annuler, et le pas d'avant n'est pas à ce geste.
            self.open = None;
        } else {
            self.steps.push_back(Step::new(joined, last.before, after));
        }
        self.settle();
    }

    /// Termine le geste en cours : la prochaine différence fera un nouveau pas.
    pub fn close(&mut self) {
        self.open = None;
    }

    /// Après un ajout : tous les pas sont faits, et les bornes tiennent.
    fn settle(&mut self) {
        self.weight = self.steps.iter().map(|step| step.weight).sum();
        while self.steps.len() > 1 && (self.steps.len() > self.max_steps || self.weight > self.max_weight) {
            self.weight -= self.steps.pop_front().map_or(0, |step| step.weight);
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
