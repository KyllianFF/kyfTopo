//! L'installateur de kyfTopo et son désinstallateur : `docs/adr/0030-fenetres-d-installation.md`.
//!
//! - [`setup`] et [`leaving`] : où en est chaque programme, sans fenêtre ni disque. Ils demandent des tâches et écoutent des réponses.
//! - [`installing`] et [`removing`] : ce que dit chaque page, dans une [`sheet`].
//! - [`view`] : dessine cette feuille, la même pour les deux.
//! - `windows` : la vraie fenêtre, le moteur de `kyf_install` sur son fil, et le mode silencieux.

pub mod installing;
pub mod leaving;
mod outcome;
// Hors de Windows, rien ne s'installe : ils ne servent qu'à leurs essais.
#[cfg_attr(not(windows), allow(dead_code))]
mod parcel;
pub mod recents;
pub mod removing;
pub mod setup;
pub mod sheet;
mod trail;
pub mod view;
#[cfg(windows)]
mod windows;
#[cfg_attr(not(windows), allow(dead_code))]
mod words;

pub use outcome::Outcome;

use std::ffi::OsString;
use std::process::ExitCode;

/// `installateur.exe`. `words` : ce qu'il reçoit, sans son nom.
pub fn installer(words: &[OsString]) -> ExitCode {
    #[cfg(windows)]
    return windows::installer(words);
    #[cfg(not(windows))]
    nowhere(words)
}

/// `desinstaller.exe`. `words` : ce qu'il reçoit, sans son nom.
pub fn uninstaller(words: &[OsString]) -> ExitCode {
    #[cfg(windows)]
    return windows::uninstaller(words);
    #[cfg(not(windows))]
    nowhere(words)
}

#[cfg(not(windows))]
fn nowhere(_: &[OsString]) -> ExitCode {
    Outcome::NoWindow.into()
}
