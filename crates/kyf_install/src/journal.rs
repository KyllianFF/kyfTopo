//! De quoi tout remettre : chaque changement s'y note avant de se faire.

use crate::install::{put, swap, write_new};
use crate::{Data, Engine, Machine};
use kyf_storage::{Cause, Disk, Fault, temporary};
use std::path::PathBuf;

/// Comment défaire un changement. Défaire ce qui ne s'est pas fait ne change rien.
pub(crate) enum Undo {
    /// Retirer un dossier que nous avons créé.
    Folder(PathBuf),
    /// Retirer un fichier que nous avons créé, à un nom qui était libre.
    File(PathBuf),
    /// Remettre la copie à sa place.
    Copy { copy: PathBuf, path: PathBuf },
    /// Remettre ce petit contenu.
    Content { path: PathBuf, bytes: Vec<u8> },
    /// Retirer une clé que nous avons créée.
    Key(&'static str),
    /// Remettre une valeur, ou son absence.
    Value {
        key: String,
        name: &'static str,
        before: Option<Data>,
    },
}

impl<D: Disk, M: Machine> Engine<'_, D, M> {
    /// Défait tout, du dernier au premier. L'inventaire est donc le dernier fichier à bouger : si cela s'arrête au milieu, il dit encore
    /// tout ce qui peut être là. Faux si quelque chose a résisté.
    pub(crate) fn undo(&self, journal: Vec<Undo>) -> bool {
        let mut is_restored = true;
        for undo in journal.into_iter().rev() {
            is_restored &= self.undo_one(&undo).is_ok();
        }
        is_restored
    }

    fn undo_one(&self, undo: &Undo) -> Result<(), Fault> {
        match undo {
            Undo::Folder(path) => absent_is_done(self.patiently(|| self.disk.remove_folder(path))),
            Undo::File(path) => self.clear(path),
            Undo::Copy { copy, path } => swap(self, copy, path),
            Undo::Content { path, bytes } => {
                let draft = path.with_file_name(temporary());
                let done = write_new(self, &draft, bytes).and_then(|()| swap(self, &draft, path));
                if done.is_err() {
                    let _ = self.clear(&draft);
                }
                done
            }
            Undo::Key(key) => self.machine.remove_empty_key(key).map(|_| ()),
            Undo::Value { key, name, before } => match before {
                Some(before) => put(self, key, name, before),
                None => self.machine.remove_value(key, name),
            },
        }
    }

    /// Retire un fichier à nous. Absent, il n'y a rien à faire.
    pub(crate) fn clear(&self, path: &std::path::Path) -> Result<(), Fault> {
        absent_is_done(self.patiently(|| self.disk.remove(path)))
    }
}

pub(crate) fn absent_is_done(done: Result<(), Fault>) -> Result<(), Fault> {
    match done {
        Err(fault) if matches!(fault.cause, Cause::Missing | Cause::Unreachable) => Ok(()),
        done => done,
    }
}
