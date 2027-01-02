//! Le vrai Windows, qui note ce que le moteur fait des clés du registre. Une clé vide qui reste après un retrait a deux causes possibles :
//! le moteur l'a oubliée, ou un autre programme l'occupait ou l'a recréée. Ces notes le disent.

use crate::releve::{notes, reg};
use kyf_install::{Data, Machine, Others, Places, REGISTRY_KEYS, Scope, SystemMachine};
use kyf_storage::{Fault, Identity};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub struct Witness;

/// Tous les programmes de l'essai écrivent à la suite, dans l'ordre.
fn note(said: &str) {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap();
    let line = format!("{} [{}] {said}\n", now.as_millis(), std::process::id());
    let file = std::fs::File::options().create(true).append(true).open(notes());
    file.unwrap().write_all(line.as_bytes()).unwrap();
}

impl Machine for Witness {
    type Hold = <SystemMachine as Machine>::Hold;
    type Anchor = <SystemMachine as Machine>::Anchor;
    type Turn = <SystemMachine as Machine>::Turn;

    fn has_key(&self, key: &str) -> Result<bool, Fault> {
        let found = SystemMachine.has_key(key);
        note(&format!("{key} : là ? {found:?}"));
        found
    }

    fn set_value(&self, key: &str, name: &str, data: &Data) -> Result<(), Fault> {
        let done = SystemMachine.set_value(key, name, data);
        note(&format!("{key} : valeur « {name} » écrite, {done:?}"));
        done
    }

    fn remove_empty_key(&self, key: &str) -> Result<bool, Fault> {
        let done = SystemMachine.remove_empty_key(key);
        note(&format!("{key} : retirée ? {done:?}"));
        if !matches!(done, Ok(true)) {
            let inside = reg(&["query", &format!(r"HKCU\{key}")]);
            note(&format!("{key} : elle contient {:?}", inside.trim()));
        }
        // Le dernier geste d'un retrait : ce qui est là à cet instant, et non ce qu'un autre y mettra ensuite.
        if Some(&key) == REGISTRY_KEYS.first() {
            let is_there = |key: &&&str| SystemMachine.has_key(key).unwrap_or(true);
            let left: Vec<_> = REGISTRY_KEYS.iter().filter(is_there).collect();
            note(&format!("il reste {left:?}"));
        }
        done
    }

    fn remove_value(&self, key: &str, name: &str) -> Result<(), Fault> {
        SystemMachine.remove_value(key, name)
    }

    fn places(&self) -> Option<Places> {
        SystemMachine.places()
    }

    fn free_space(&self, folder: &Path) -> Result<u64, Fault> {
        SystemMachine.free_space(folder)
    }

    fn others(&self, folder: &Path) -> Result<Others, Fault> {
        SystemMachine.others(folder)
    }

    fn make_private_folder(&self, folder: &Path) -> Result<(), Fault> {
        SystemMachine.make_private_folder(folder)
    }

    fn keep_folder(&self, folder: &Path) -> Result<Self::Anchor, Fault> {
        SystemMachine.keep_folder(folder)
    }

    fn unlock(&self, path: &Path, known: Identity) -> Result<(), Fault> {
        SystemMachine.unlock(path, known)
    }

    fn hold(&self, program: &Path) -> Result<Option<Self::Hold>, Fault> {
        SystemMachine.hold(program)
    }

    fn take_turn(&self) -> Result<Option<Self::Turn>, Fault> {
        SystemMachine.take_turn()
    }

    fn value(&self, scope: Scope, key: &str, name: &str) -> Result<Option<Data>, Fault> {
        SystemMachine.value(scope, key, name)
    }

    fn shortcut_target(&self, shortcut: &Path) -> Option<PathBuf> {
        SystemMachine.shortcut_target(shortcut)
    }

    fn write_shortcut(&self, shortcut: &Path, program: &Path) -> Result<(), Fault> {
        SystemMachine.write_shortcut(shortcut, program)
    }

    fn announce(&self) {
        SystemMachine.announce();
    }
}
