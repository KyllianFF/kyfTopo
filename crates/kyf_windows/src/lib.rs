//! Ce que Windows ne donne que par des appels non sûrs, derrière des fonctions sûres.
//!
//! Seul crate du projet où `unsafe` est permis ; chaque bloc dit pourquoi il est juste. Vide ailleurs que sous Windows.

#[cfg(windows)]
mod background;
#[cfg(windows)]
mod clock;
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
mod libraries;
#[cfg(windows)]
mod motion;
#[cfg(windows)]
mod owner;
#[cfg(all(windows, feature = "screen"))]
pub mod screen;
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
pub use folders::documents;
#[cfg(windows)]
pub use front::{come_front, give_front};
#[cfg(windows)]
pub use icon::set_icon;
#[cfg(windows)]
pub use libraries::only_system_libraries;
#[cfg(windows)]
pub use motion::animations;
#[cfg(windows)]
pub use owner::{computer, is_private, session};
#[cfg(windows)]
pub use title_bar::{Area, Hover, TitleBar, Zones};
#[cfg(windows)]
pub use trash::{erase_file, has_other_name, recycle, restore, show_in_folder};
