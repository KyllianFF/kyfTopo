//! De quoi tout remettre : chaque changement s'y note avant de se faire.
//!
//! Un fichier se défait par ce qu'il est, jamais par son seul nom : celui qu'un autre a mis entre-temps à sa place reste.

use crate::entries::LOCATION;
use crate::install::{put, swap, write_new};
use crate::inventory::INVENTORY;
use crate::{Data, Engine, Machine, Object};
use kyf_storage::{Cause, Disk, Fault, Identity, Look, temporary};
use std::path::{Path, PathBuf};

/// Un fichier que nous venons d'écrire ou de lire : lequel c'est, et comment il était.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Known {
    pub identity: Identity,
    pub look: Look,
}

/// Comment défaire un changement. Défaire ce qui ne s'est pas fait ne change rien.
pub(crate) enum Undo {
    /// Retirer un dossier que nous avons créé, s'il est vide.
    Folder(PathBuf),
    /// Retirer un fichier que nous avons créé à un nom tiré au sort. `ours` manque tant qu'il n'est pas fini.
    Draft { path: PathBuf, ours: Option<Known> },
    /// Rendre un de nos noms à ce qu'il portait. `ours` : tout ce que nous y avons mis.
    Placed {
        path: PathBuf,
        before: Before,
        ours: Vec<Known>,
    },
    /// Rendre son nom à un fichier qui n'est pas à nous. Il n'a pas été copié : c'est lui qui est à côté, et il n'est jamais effacé.
    Aside {
        path: PathBuf,
        aside: PathBuf,
        was: Known,
        object: Object,
    },
    /// Retirer une clé que nous avons créée.
    Key(&'static str),
    /// Remettre une valeur, ou son absence.
    Value {
        key: String,
        name: &'static str,
        before: Option<Data>,
    },
}

impl Undo {
    /// Ce qui dit où est kyfTopo, et ce qui peut être là.
    fn is_trace(&self) -> bool {
        match self {
            Self::Placed { path, .. } => path.ends_with(INVENTORY),
            Self::Value { name, .. } => *name == LOCATION,
            _ => false,
        }
    }
}

/// Ce qu'a donné un retour en arrière.
pub(crate) struct Undone {
    /// Tout est comme avant.
    pub is_restored: bool,
    /// Ceux qui sont restés à côté.
    pub aside: Vec<Object>,
}

/// Ce que portait un de nos noms.
pub(crate) enum Before {
    Nothing,
    /// Ce fichier, dont voici une copie.
    Copy {
        was: Known,
        copy: PathBuf,
    },
    /// Ce fichier, petit, et son contenu.
    Content {
        was: Known,
        bytes: Vec<u8>,
    },
}

impl<D: Disk, M: Machine> Engine<'_, D, M> {
    /// Défait tout, du dernier au premier, sauf les dossiers ([`Engine::undo_folders`]).
    ///
    /// L'inventaire et l'adresse du dossier sont les derniers. Ils restent si quelque chose a résisté, ou si cela s'arrête au milieu :
    /// relancer l'installateur ou le retrait retrouve alors tout, et le finit.
    pub(crate) fn undo(&self, journal: &[Undo]) -> Undone {
        let mut undone = Undone {
            is_restored: true,
            aside: Vec::new(),
        };
        for undo in journal.iter().rev() {
            if (undone.is_restored || !undo.is_trace()) && self.undo_one(undo).is_err() {
                undone.is_restored = false;
                // Quelqu'un a pu l'effacer depuis : il n'est alors plus gardé.
                if let Undo::Aside { object, aside, .. } = undo
                    && !self.is_missing(aside)
                {
                    undone.aside.push(*object);
                }
            }
        }
        undone
    }

    /// Retire les dossiers créés. À part : il faut d'abord les lâcher. Il n'y reste rien à nous si `is_clean` ; ce qu'un autre y a mis les
    /// retient alors, et c'est bien.
    pub(crate) fn undo_folders(&self, journal: &[Undo], is_clean: bool) -> bool {
        let mut is_restored = true;
        for undo in journal.iter().rev() {
            if let Undo::Folder(path) = undo {
                let gone = absent_is_done(self.patiently(|| self.disk.remove_folder(path)));
                let is_used = || self.disk.list(path).is_ok_and(|entries| !entries.is_empty());
                is_restored &= gone.is_ok() || (is_clean && is_used());
            }
        }
        is_restored
    }

    fn undo_one(&self, undo: &Undo) -> Result<(), Fault> {
        match undo {
            Undo::Folder(_) => Ok(()),
            Undo::Draft { path, ours } => match ours {
                Some(ours) => self.erase(path, *ours),
                None => self.clear(path),
            },
            Undo::Placed { path, before, ours } => self.give_back(path, before, ours),
            Undo::Aside { path, aside, was, .. } => self.bring_back(path, aside, *was),
            Undo::Key(key) => self.machine.remove_empty_key(key).map(|_| ()),
            Undo::Value { key, name, before } => match before {
                Some(before) => put(self, key, name, before),
                None => self.machine.remove_value(key, name),
            },
        }
    }

    /// Sa place est prise, ou l'on ne sait pas s'il y est : il reste où il est.
    fn bring_back(&self, path: &Path, aside: &Path, was: Known) -> Result<(), Fault> {
        let is_there = |path: &Path| self.known(path).is_ok_and(|now| now.identity == was.identity);
        // Il n'avait pas encore bougé.
        if is_there(path) {
            return Ok(());
        }
        match self.patiently(|| self.disk.place(aside, path)) {
            // Un échec annoncé peut s'être fait quand même.
            Err(_) if is_there(path) => Ok(()),
            done => done,
        }
    }

    fn give_back(&self, path: &Path, before: &Before, ours: &[Known]) -> Result<(), Fault> {
        let now = match self.patiently(|| self.disk.identity(path)) {
            Ok(now) => Some(now),
            Err(fault) if is_absent(fault) => None,
            Err(fault) => return Err(fault),
        };
        let found = ours.iter().find(|ours| Some(ours.identity) == now);
        let was = match before {
            Before::Nothing => return found.map_or(Ok(()), |found| self.erase(path, *found)),
            Before::Copy { was, .. } | Before::Content { was, .. } => was,
        };
        if now == Some(was.identity) {
            // Il n'avait pas encore bougé.
            return Ok(());
        }
        let is_ours = match found {
            Some(found) => self.known(path)? == *found,
            None => now.is_none(),
        };
        if !is_ours {
            // Ni l'ancien ni le nôtre : quelqu'un d'autre l'a mis là, ou a écrit dedans.
            return Err(Fault::new(Cause::Exists));
        }
        let put_back = |from: &Path| match now {
            Some(_) => swap(self, from, path),
            None => self.patiently(|| self.disk.place(from, path)),
        };
        match before {
            Before::Nothing => Ok(()),
            Before::Copy { copy, .. } => put_back(copy),
            Before::Content { bytes, .. } => {
                let draft = path.with_file_name(temporary());
                let known = write_new(self, &draft, bytes)?;
                let done = put_back(&draft);
                if done.is_err() {
                    let _ = self.erase(&draft, known);
                }
                done
            }
        }
    }

    /// Il n'y a rien à ce nom. Dans le doute, faux.
    pub(crate) fn is_missing(&self, path: &Path) -> bool {
        self.disk.look(path).is_err_and(is_absent)
    }

    /// Ce qu'est ce fichier, maintenant.
    pub(crate) fn known(&self, path: &Path) -> Result<Known, Fault> {
        self.patiently(|| {
            Ok(Known {
                identity: self.disk.identity(path)?,
                look: self.disk.look(path)?,
            })
        })
    }

    /// Retire ce fichier, s'il est encore celui-là. Parti, ou remplacé par un autre, il n'y a rien à faire.
    pub(crate) fn erase(&self, path: &Path, known: Known) -> Result<(), Fault> {
        match self.patiently(|| self.disk.erase(path, known.identity, known.look)) {
            // Quelqu'un y a écrit depuis.
            Ok(false) => Err(Fault::new(Cause::Exists)),
            done => absent_is_done(done.map(|_| ())),
        }
    }

    /// Pareil au retrait, où la lecture seule ne retient rien. Faux si quelqu'un y a écrit depuis : il reste.
    pub(crate) fn erase_anyway(&self, path: &Path, known: Known) -> Result<bool, Fault> {
        let dress = self.disk.dress_of(path);
        let is_locked = dress.is_ok_and(|dress| self.disk.obstacle(&dress) == Some(Cause::ReadOnly));
        if is_locked && self.known(path) == Ok(known) {
            self.patiently(|| self.machine.unlock(path, known.identity))?;
        }
        self.patiently(|| self.disk.erase(path, known.identity, known.look))
    }

    /// Retire un fichier par son nom : un nom tiré au sort, que nous venons de créer ou que l'inventaire note.
    pub(crate) fn clear(&self, path: &Path) -> Result<(), Fault> {
        absent_is_done(self.patiently(|| self.disk.remove(path)))
    }
}

fn is_absent(fault: Fault) -> bool {
    matches!(fault.cause, Cause::Missing | Cause::Unreachable)
}

pub(crate) fn absent_is_done(done: Result<(), Fault>) -> Result<(), Fault> {
    match done {
        Err(fault) if is_absent(fault) => Ok(()),
        done => done,
    }
}
