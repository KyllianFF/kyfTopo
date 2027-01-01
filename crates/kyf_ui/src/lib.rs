//! L'apparence de kyfTopo, pour l'application et pour son installateur : thème, polices, boutons, champs, dessins et barre de titre.
//!
//! Rien ici ne connaît un schéma, un fichier ou le réseau : ce crate ne voit que le catalogue et les couleurs du plan
//! (`docs/adr/0003-couches.md`).

pub mod drawings;
pub mod echo;
mod graphics;
pub mod theme;
pub mod title;
pub mod widgets;

pub use graphics::graphics;
