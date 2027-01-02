//! Le vrai système, et la disparition du désinstallateur.

use crate::install::write_new;
use crate::place::whole;
use crate::remove::relay_name;
use crate::{Data, Engine, Machine, Others, Places, Scope, Stop};
use kyf_storage::{Cause, Disk, Fault, Identity, SystemDisk};
use kyf_windows::{Hive, Raw, Turn};
use std::ffi::OsString;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Windows, pour ce compte.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemMachine;

impl Machine for SystemMachine {
    type Hold = File;
    type Anchor = File;
    type Turn = Turn;

    fn places(&self) -> Option<Places> {
        Some(Places {
            local_data: kyf_windows::local_data()?,
            profile: kyf_windows::profile()?,
            documents: kyf_windows::documents(),
            windows: kyf_windows::windows()?,
            start_menu: kyf_windows::start_menu()?,
            desktop: kyf_windows::desktop()?,
        })
    }

    fn free_space(&self, folder: &Path) -> Result<u64, Fault> {
        Ok(kyf_windows::free_space(folder)?)
    }

    fn others(&self, folder: &Path) -> Result<Others, Fault> {
        let kyf_windows::Others { change, displace } = kyf_windows::others(folder)?;
        Ok(Others { change, displace })
    }

    fn make_private_folder(&self, folder: &Path) -> Result<(), Fault> {
        Ok(kyf_windows::make_private_folder(folder)?)
    }

    fn keep_folder(&self, folder: &Path) -> Result<File, Fault> {
        Ok(kyf_windows::hold_folder(folder)?)
    }

    fn unlock(&self, path: &Path, known: Identity) -> Result<(), Fault> {
        Ok(kyf_windows::unlock_file(path, (known.volume, known.file))?)
    }

    fn hold(&self, program: &Path) -> Result<Option<File>, Fault> {
        Ok(kyf_windows::hold_program(program)?)
    }

    fn take_turn(&self) -> Result<Option<Turn>, Fault> {
        Ok(kyf_windows::take_turn("kyfTopo-installation")?)
    }

    fn value(&self, scope: Scope, key: &str, name: &str) -> Result<Option<Data>, Fault> {
        let hive = match scope {
            Scope::Me => Hive::User,
            Scope::Everyone => Hive::Machine,
        };
        let found = kyf_windows::value(hive, key, name)?;
        Ok(found.map(|Raw { kind, bytes }| Data { kind, bytes }))
    }

    fn set_value(&self, key: &str, name: &str, data: &Data) -> Result<(), Fault> {
        let Data { kind, bytes } = data.clone();
        Ok(kyf_windows::set_user_value(key, name, &Raw { kind, bytes })?)
    }

    fn remove_value(&self, key: &str, name: &str) -> Result<(), Fault> {
        Ok(kyf_windows::remove_user_value(key, name)?)
    }

    fn has_key(&self, key: &str) -> Result<bool, Fault> {
        Ok(kyf_windows::has_key(Hive::User, key)?)
    }

    fn remove_empty_key(&self, key: &str) -> Result<bool, Fault> {
        Ok(kyf_windows::remove_empty_user_key(key)?)
    }

    fn shortcut_target(&self, shortcut: &Path) -> Option<PathBuf> {
        kyf_windows::shortcut_target(shortcut).ok()?
    }

    fn write_shortcut(&self, shortcut: &Path, program: &Path) -> Result<(), Fault> {
        Ok(kyf_windows::write_shortcut(shortcut, program)?)
    }

    fn announce(&self) {
        kyf_windows::announce_associations();
    }
}

/// À appeler au début de l'installateur, et à garder jusqu'à la fin : personne ne peut changer le fichier d'où il tire kyfTopo.
///
/// # Errors
/// Un autre programme y écrit : ne rien installer.
pub fn keep_own_program() -> Result<File, Fault> {
    Ok(kyf_windows::hold_own_program()?)
}

/// Le premier mot que reçoit la copie du désinstallateur ([`stand_guard`]).
pub const RELAY: &str = "--retrait";
/// Puis celui que reçoit le programme qu'elle lance, avec la fenêtre. Le dossier à retirer le suit.
pub const REMOVE: &str = "--retirer";

/// Dans `desinstaller.exe` : un programme qui tourne ne s'efface pas. Il en lance donc une copie, qui s'efface en s'arrêtant, et doit
/// s'arrêter aussitôt. Arrêtée net, elle peut rester, entière et libre : le passage suivant la retire. La copie est dans le dossier des
/// programmes de ce compte, fermé aux autres, jamais dans `%TEMP%`. Elle reçoit [`RELAY`], son dossier, puis `more`.
///
/// # Errors
/// Rien n'est lancé, et il ne reste pas de copie.
pub fn relay(more: impl IntoIterator<Item = OsString>) -> Result<(), Fault> {
    let places = SystemMachine.places().ok_or(Fault::new(Cause::Missing))?;
    let own = std::env::current_exe()?;
    let folder = own.parent().ok_or(Fault::new(Cause::Missing))?;
    // Le dossier doit se lire comme le fera la copie.
    whole(&folder.to_string_lossy()).map_err(|_| Fault::new(Cause::Name))?;
    SystemDisk.make_folder(&places.programs())?;
    let engine = Engine::new(&SystemDisk, &SystemMachine);
    // Tenu jusqu'au lancement de la copie. L'installateur l'a déjà demandé : il n'installe rien s'il ne convient pas.
    let programs = engine.relay_site(&places).map_err(|stop| match stop {
        Stop::Failed(failure) => Fault::new(failure.error.cause),
        _ => Fault::new(Cause::Refused),
    })?;
    let (bytes, guard) = SystemDisk.read(&own)?;
    // Une copie d'avant a pu rester, surtout si elle a été arrêtée net.
    engine.sweep_relays(&programs.folder);
    let copy = programs.folder.join(relay_name(&bytes));
    write_new(&engine, &copy, &bytes)?;
    drop(guard);
    // À partir d'ici, elle s'efface même si elle ne se lance pas.
    let open = match kyf_windows::open_to_vanish(&copy) {
        Ok(open) => open,
        Err(error) => {
            let _ = engine.clear(&copy);
            return Err(error.into());
        }
    };
    Command::new(&copy)
        .arg(RELAY)
        .arg(folder)
        .args(more)
        // Dans le dossier à retirer, elle l'empêcherait de partir.
        .current_dir(places.windows.join("System32"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    drop(open);
    Ok(())
}

/// Dans la copie, lancée avec [`RELAY`], avant toute fenêtre : elle se relance elle-même avec [`REMOVE`] et les mêmes mots, attend la fin,
/// et doit s'arrêter aussitôt. Elle ne fait rien d'autre : Windows tient plus longtemps un programme lourd après sa mort.
/// `words` : ce qu'elle a reçu après [`RELAY`]. Rend le code de sortie de l'autre.
///
/// # Errors
/// Elle ne se relance pas. Si seuls les témoins manquent, le retrait se fait quand même ; la copie peut alors rester dans le dossier des
/// programmes, et le prochain passage de l'installateur ou du désinstallateur la retire.
pub fn stand_guard(words: impl IntoIterator<Item = OsString>) -> Result<Option<i32>, Fault> {
    let places = SystemMachine.places().ok_or(Fault::new(Cause::Missing))?;
    let _ = kyf_windows::vanish_after_exit(&places.windows);
    let mut next = Command::new(std::env::current_exe()?);
    next.arg(REMOVE).args(words);
    // Sans notre ouverture : kyfTopo, lancé depuis sa fenêtre, retiendrait la copie tant qu'il est ouvert.
    let done = kyf_windows::run_next(&mut next);
    // Le dernier geste : Windows ne l'efface que si cette ouverture lui survit assez.
    let _ = kyf_windows::outlast_exit(&places.windows);
    Ok(done?)
}
