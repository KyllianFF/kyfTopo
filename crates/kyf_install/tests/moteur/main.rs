//! Installer, mettre à jour et retirer, sur un faux disque et un faux système qui tombent en panne à chaque opération. Le vrai Windows :
//! `vrai_poste`, chez GitHub seulement.
#![cfg(test)]
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "des essais, et ce qui les aide : s'arrêter est leur façon d'échouer"
)]

mod arrets;
mod cles;
#[path = "../../../kyf_storage/tests/ecriture/faux_disque.rs"]
#[allow(dead_code, reason = "partagé : chaque essai n'en prend qu'une partie")]
mod faux_disque;
mod faux_systeme;
mod installer;
mod retirer;
#[cfg(windows)]
mod vrai_disque;
#[cfg(windows)]
mod windows;

use faux_systeme::{World, home};
use kyf_install::{Flow, Installed, Order, Package, Progress, Removed, Stop, Version};
use std::path::PathBuf;

/// Deux versions qui n'ont pas un seul fichier pareil.
const OLD: Package<'static> = Package {
    version: Version(0, 1, 0),
    uninstaller: b"ancien desinstallateur",
    notices: b"anciens avis",
    program: b"ancien programme, entier",
};
const NEW: Package<'static> = Package {
    version: Version(0, 2, 0),
    uninstaller: b"nouveau desinstallateur, plus long",
    notices: b"nouveaux avis",
    program: b"nouveau programme, entier lui aussi, et plus long",
};

/// Le dossier prévu.
fn usual() -> PathBuf {
    home().join("Programs").join("kyfTopo")
}

fn install(world: &World, package: &Package<'_>, order: &Order) -> Result<Installed, Stop> {
    world
        .engine()
        .install(package, order, &mut |_: Progress| Flow::Go)
}

/// Tout accepté, le raccourci du Bureau compris.
fn everything() -> Order {
    let mut order = Order::default();
    order.choices.desktop = true;
    order
}

fn remove(world: &World, fate: kyf_install::Fate) -> Result<Removed, Stop> {
    world
        .engine()
        .remove(&usual().to_string_lossy(), fate, &mut |_| {})
}
