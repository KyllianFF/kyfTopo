//! Ce que Windows ne donne que par des appels non sûrs, derrière des fonctions sûres.
//!
//! Seul crate du projet où `unsafe` est permis ; chaque bloc dit pourquoi il est juste. Vide ailleurs que sous Windows.

// Ici, parce que tout programme livré dépend de ce crate : l'application, l'installateur, le désinstallateur.
#[cfg(all(
    windows,
    not(all(target_env = "msvc", target_feature = "crt-static")),
    not(debug_assertions)
))]
compile_error!(
    "Le moteur C n'est pas dans le programme : un Windows neuf pourrait ne pas l'ouvrir. Une variable RUSTFLAGS cache sans doute celle de `.cargo/config.toml`, ou la cible n'est pas MSVC (ADR 0022)."
);

#[cfg(windows)]
mod background;
#[cfg(windows)]
mod clock;
#[cfg(windows)]
mod com;
#[cfg(windows)]
mod contrast;
#[cfg(windows)]
mod ending;
#[cfg(windows)]
mod files;
#[cfg(windows)]
mod folders;
#[cfg(windows)]
mod front;
#[cfg(windows)]
mod icon;
#[cfg(windows)]
mod install;
#[cfg(windows)]
mod libraries;
#[cfg(windows)]
mod motion;
#[cfg(windows)]
mod owner;
#[cfg(windows)]
mod registry;
#[cfg(all(windows, feature = "screen"))]
pub mod screen;
#[cfg(windows)]
mod shortcut;
#[cfg(windows)]
mod taskbar;
#[cfg(windows)]
mod title_bar;
#[cfg(windows)]
mod trash;
#[cfg(all(windows, feature = "screen"))]
pub mod watch;

#[cfg(windows)]
pub use background::set_background;
#[cfg(windows)]
pub use clock::local_time;
#[cfg(windows)]
pub use contrast::high_contrast;
#[cfg(windows)]
pub use ending::is_ending;
#[cfg(windows)]
pub use files::{
    Dress, Whereabouts, file_identity, open_file_identity, place_file, replace_closed_file, replace_file,
    whereabouts,
};
#[cfg(windows)]
pub use folders::{desktop, documents, local_data, profile, start_menu, windows};
#[cfg(windows)]
pub use front::{come_front, give_front};
#[cfg(windows)]
pub use icon::set_icon;
#[cfg(windows)]
pub use install::{
    Turn, free_space, hold_folder, hold_own_program, hold_program, make_private_folder, open_to_vanish,
    outlast_exit, run_next, take_turn, vanish_after_exit,
};
#[cfg(windows)]
pub use libraries::only_system_libraries;
#[cfg(windows)]
pub use motion::animations;
#[cfg(windows)]
pub use owner::{Others, computer, is_private, others, session};
#[cfg(windows)]
pub use registry::{
    Hive, Raw, announce_associations, has_key, remove_empty_user_key, remove_user_value, set_user_value,
    value,
};
#[cfg(windows)]
pub use shortcut::{shortcut_target, write_shortcut};
#[cfg(windows)]
pub use title_bar::{Area, Hover, TitleBar, Zones};
#[cfg(windows)]
pub use trash::{erase_file, has_other_name, recycle, restore, show_in_folder, unlock_file};
