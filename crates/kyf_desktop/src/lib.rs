//! La fenêtre de l'application.

pub mod addressing;
mod also;
pub mod app;
mod areas;
mod arrange;
mod asking;
mod band;
mod banner;
mod bar;
mod cables;
pub mod calls;
pub mod canvas;
mod catalog;
pub mod dialogs;
mod display;
pub mod drawer;
mod exporting;
mod foot;
mod ghost;
mod guard;
pub mod home;
mod importing;
mod input;
mod insert;
mod legend;
mod menu;
pub mod meter;
#[cfg(windows)]
pub mod native;
mod neighbours;
mod notes;
mod notice;
mod open;
mod pages;
mod plug;
mod ports;
mod preferences;
pub mod presenting;
mod properties;
mod recovery;
pub mod relations;
pub mod relief;
mod rename;
pub mod review;
mod search;
mod settings;
mod sheet;
mod slide;
mod start;
mod steady;
mod still;
pub mod store;
mod strip;
pub mod tidying;
pub mod title;
mod versions;
mod views;
mod worker;
mod writing;

// L'apparence est à `kyf_ui`, pour que l'installateur ait la même. Elle garde ici ses anciens noms.
use kyf_ui::echo;
pub use kyf_ui::{drawings, theme, widgets};

use eframe::egui;

/// Les réglages de la fenêtre.
pub fn options() -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("kyfTopo")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size(settings::LEAST)
            // Vide : sinon, eframe met le signe d'egui. La nôtre est dans le programme, voir `native`.
            .with_icon(egui::IconData::default())
            // Sous Windows, la barre de titre est la nôtre : voir `title` et `native`.
            .with_decorations(!cfg!(windows)),
        // Aucun dégradé dans l’interface : rien à lisser.
        dithering: false,
        wgpu_options: kyf_ui::graphics(),
        ..eframe::NativeOptions::default()
    }
}
