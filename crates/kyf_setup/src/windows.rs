//! Les deux programmes, sur un vrai Windows : leur ligne de commande, leur fenêtre, et le moteur sur son fil.

mod native;
mod shell;
mod work;

use crate::installing::Home;
use crate::leaving::Leaving;
use crate::parcel::{self, Contents};
use crate::setup::{Setup, Start};
use crate::words::{self, SILENT, Unknown, Wanted};
use crate::{Outcome, parcel::version};
use kyf_install::{
    Engine, Fate, Flow, Order, RELAY, REMOVE, Refusal, Stop, SystemMachine, keep_own_program, relay,
    stand_guard,
};
use kyf_storage::SystemDisk;
use std::ffi::OsString;
use std::io::Write;
use std::process::ExitCode;

fn engine() -> Engine<'static, SystemDisk, SystemMachine> {
    Engine::new(&SystemDisk, &SystemMachine)
}

/// Vrai si le programme a été lancé « en tant qu'administrateur ». Un compte d'administrateur dont Windows ne sépare pas les droits
/// (contrôle de compte d'utilisateur coupé) n'a pas d'autre façon de le lancer : il passe.
fn is_raised() -> bool {
    matches!(kyf_windows::session(), Ok(None))
}

fn home() -> Home {
    Home {
        local: kyf_windows::local_data(),
        profile: kyf_windows::profile(),
    }
}

/// Une ligne pour celui qui a lancé le programme depuis une console ou un script. Sans personne pour la lire, elle se perd.
fn say(text: impl std::fmt::Display) {
    let _ = writeln!(std::io::stderr(), "{text}");
}

fn misunderstood(Unknown(word): &Unknown) -> ExitCode {
    say(format_args!(
        "Mot inconnu, répété ou incomplet : {word}. Voir docs/installation-silencieuse.md."
    ));
    Outcome::Words.into()
}

/// `installateur.exe`.
pub fn installer(words: &[OsString]) -> ExitCode {
    // Tenu jusqu'au bout : personne ne change le fichier d'où sort kyfTopo.
    let own = keep_own_program();
    match words::installer(words) {
        Err(unknown) => misunderstood(&unknown),
        Ok(Wanted::Silent(order)) => silently(&order, own.is_ok()).into(),
        Ok(Wanted::Window) => {
            let start = Start {
                is_full: parcel::is_here(),
                is_raised: is_raised(),
            };
            let setup = Setup::new(version(), start);
            shell::open("Installer kyfTopo", move |context| {
                shell::Installing::new(setup, work::Installer::new(context, own.is_ok()), home())
            })
        }
    }
}

fn silently(order: &Order, is_held: bool) -> Outcome {
    if is_raised() {
        return Outcome::Raised;
    }
    let Some(contents) = Contents::open().filter(|_| is_held) else {
        return Outcome::Empty;
    };
    let done = engine().install(&contents.package(), order, &mut |_| {
        // La séance se ferme : tout se remet comme avant, tant qu'il en est temps.
        if kyf_windows::is_ending() {
            Flow::Cancel
        } else {
            Flow::Go
        }
    });
    match done {
        Ok(_) => Outcome::Done,
        Err(stop) => {
            if let Stop::Failed(failure) = &stop {
                say(failure);
            }
            Outcome::from(&stop)
        }
    }
}

/// `desinstaller.exe`. Un programme qui tourne ne s'efface pas : il lance une copie, qui attend un second exemplaire, qui fait le travail.
pub fn uninstaller(words: &[OsString]) -> ExitCode {
    match words.split_first() {
        Some((first, rest)) if first == RELAY => match stand_guard(rest.to_vec()) {
            Ok(code) => {
                let code = code.and_then(|code| u8::try_from(code).ok());
                code.map_or(Outcome::NoWindow.into(), ExitCode::from)
            }
            Err(_) => Outcome::NoWindow.into(),
        },
        Some((first, rest)) if first == REMOVE => {
            let Some((folder, rest)) = rest.split_first() else {
                return Outcome::Words.into();
            };
            let Ok(folder) = folder.clone().into_string() else {
                return Outcome::Refused.into();
            };
            match words::uninstaller(rest) {
                Err(unknown) => misunderstood(&unknown),
                // Sans fenêtre, tout ce qui est à l'utilisateur reste.
                Ok(true) => match engine().remove(&folder, Fate::Keep, &mut |_| {}) {
                    Ok(_) => Outcome::Done.into(),
                    Err(stop) => Outcome::from(&stop).into(),
                },
                Ok(false) => window(Leaving::new(false), folder),
            }
        }
        _ => first(words),
    }
}

/// Lancé par Windows ou par l'utilisateur, depuis le dossier de kyfTopo.
fn first(words: &[OsString]) -> ExitCode {
    let is_silent = match words::uninstaller(words) {
        Err(unknown) => return misunderstood(&unknown),
        Ok(is_silent) => is_silent,
    };
    if is_raised() {
        // La copie irait dans le dossier d'un autre compte.
        return if is_silent {
            Outcome::Raised.into()
        } else {
            window(Leaving::new(true), String::new())
        };
    }
    let more = is_silent.then(|| OsString::from(SILENT));
    match relay(more) {
        // La copie a la suite. Celui-ci s'arrête tout de suite : il doit pouvoir s'effacer.
        Ok(()) => Outcome::Done.into(),
        Err(_) if is_silent => Outcome::Refused.into(),
        Err(_) => window(Leaving::stopped(Stop::Refused(Refusal::Programs)), String::new()),
    }
}

fn window(leaving: Leaving, folder: String) -> ExitCode {
    shell::open("Désinstaller kyfTopo", move |context| {
        shell::Removing::new(leaving, work::Remover::new(context, folder), home())
    })
}
