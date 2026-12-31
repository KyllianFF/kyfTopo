//! Quel onglet a quel fichier. Un seul registre pour tous les fils : deux chemins d'un même fichier peuvent passer par deux d'entre eux.
//!
//! Il ne touche aucun disque : il compare ce que chaque fil a vu du sien. Un fichier remplacé par un autre programme a pu changer de
//! numéro depuis. Deux onglets l'auraient alors tous les deux ; l'empreinte relue avant chaque remplacement protège encore ce qu'il
//! contient : le second à écrire voit un fichier changé ailleurs.

use super::jobs::Handle;
use kyf_storage::{Identity, Work};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Un fichier, comme un fil l'a vu.
#[derive(Clone)]
pub(crate) struct Sight {
    /// Son vrai chemin.
    pub target: PathBuf,
    /// Son numéro, si le disque l'a dit.
    pub identity: Option<Identity>,
    /// Il n'y a rien à ce chemin.
    pub is_absent: bool,
}

impl Sight {
    fn is(&self, other: &Self) -> bool {
        // Un fichier disparu, ou dont le disque ne dit pas le numéro, garde son nom ; rien ne dit alors sa vraie casse.
        let is_name = |other: &Self| {
            let plain = |sight: &Self| PathBuf::from(sight.target.to_string_lossy().to_lowercase());
            (self.identity.is_none() || other.identity.is_none()) && plain(self) == plain(other)
        };
        let is_number = self.identity.is_some() && self.identity == other.identity;
        self.target == other.target || is_number || is_name(other)
    }
}

struct Entry {
    work: Work,
    sight: Sight,
    /// Son onglet est fermé : un autre peut ouvrir le même fichier.
    hidden: bool,
}

/// Le registre.
#[derive(Clone, Default)]
pub struct Registry(Arc<Mutex<HashMap<Handle, Entry>>>);

impl Registry {
    fn all(&self) -> MutexGuard<'_, HashMap<Handle, Entry>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// L'autre onglet qui a ce fichier.
    pub(crate) fn other(&self, work: Work, sight: &Sight) -> Option<Work> {
        other(&self.all(), work, sight)
    }

    /// Donne ce fichier à ce travail, sauf si un autre onglet l'a. D'un seul geste : deux fils n'y arrivent pas tous les deux.
    pub(crate) fn claim(&self, work: Work, handle: Handle, sight: Sight) -> Result<(), Work> {
        let mut all = self.all();
        if let Some(other) = other(&all, work, &sight) {
            return Err(other);
        }
        let entry = Entry {
            work,
            sight,
            hidden: false,
        };
        all.insert(handle, entry);
        Ok(())
    }

    /// Ce qu'il est devenu, après une écriture : un fichier remplacé change de numéro.
    pub(crate) fn note(&self, work: Work, handle: Handle, sight: Sight) {
        let mut all = self.all();
        let hidden = all.get(&handle).is_some_and(|entry| entry.hidden);
        all.insert(handle, Entry { work, sight, hidden });
    }

    /// Pareil, pour un fichier déjà inscrit seulement.
    pub(crate) fn renew(&self, handle: Handle, sight: Sight) {
        if let Some(entry) = self.all().get_mut(&handle) {
            entry.sight = sight;
        }
    }

    /// Vrai si ce fichier est celui-là.
    pub(crate) fn is(&self, handle: Handle, sight: &Sight) -> bool {
        self.all().get(&handle).is_some_and(|entry| entry.sight.is(sight))
    }

    /// Un onglet fermé se rouvre avec son fichier, tel qu'on l'a vu la dernière fois, sauf si un autre onglet l'a maintenant.
    pub(crate) fn show(&self, work: Work, handle: Handle) -> Result<(), Work> {
        let mut all = self.all();
        let Some(entry) = all.get(&handle) else {
            return Ok(());
        };
        if let Some(other) = other(&all, work, &entry.sight) {
            return Err(other);
        }
        if let Some(entry) = all.get_mut(&handle) {
            entry.hidden = false;
        }
        Ok(())
    }

    pub(crate) fn hide(&self, handle: Handle) {
        if let Some(entry) = self.all().get_mut(&handle) {
            entry.hidden = true;
        }
    }

    pub(crate) fn forget(&self, handle: Handle) {
        self.all().remove(&handle);
    }
}

fn other(all: &HashMap<Handle, Entry>, work: Work, sight: &Sight) -> Option<Work> {
    let mut others = all.values().filter(|entry| entry.work != work && !entry.hidden);
    others.find(|entry| entry.sight.is(sight)).map(|entry| entry.work)
}
