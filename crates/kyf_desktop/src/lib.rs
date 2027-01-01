//! La fenêtre de l'application. Seul crate à connaître la bibliothèque d'interface.

mod also;
pub mod app;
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
pub mod drawings;
mod echo;
mod exporting;
mod ghost;
pub mod home;
mod importing;
mod input;
mod insert;
mod legend;
mod menu;
pub mod meter;
#[cfg(windows)]
pub mod native;
mod notice;
mod open;
mod pages;
mod plug;
mod ports;
mod preferences;
pub mod presenting;
mod properties;
mod recovery;
pub mod relief;
mod rename;
pub mod review;
mod search;
mod settings;
mod sheet;
mod slide;
mod start;
mod still;
pub mod store;
mod strip;
pub mod theme;
pub mod title;
mod versions;
mod views;
pub mod widgets;
mod worker;

use eframe::egui;
use eframe::egui_wgpu::{SurfaceConfig, WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
use eframe::wgpu::{Dx12BackendOptions, Dx12Compiler, Dx12SwapchainKind};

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
        // Une seule image d'avance : le plan suit la main de plus près.
        wgpu_options: WgpuConfiguration {
            surface: SurfaceConfig::LOW_LATENCY,
            wgpu_setup: WgpuSetup::CreateNew(graphics()),
            ..WgpuConfiguration::default()
        },
        ..eframe::NativeOptions::default()
    }
}

/// Direct3D par la composition de Windows.
///
/// Quand la fenêtre s'agrandit, Windows la montre à sa nouvelle taille avant que l'image suivante soit prête. Liée
/// directement à la fenêtre, l'ancienne image s'étire ou laisse du noir. Posée par-dessus, elle garde sa taille, et la
/// partie découverte montre le fond de la fenêtre, que `native` met à la couleur du plan.
///
/// Le compilateur de dessins est celui de Windows, `d3dcompiler_47.dll`. Laissé libre, wgpu cherche d'abord `dxcompiler.dll`, que Windows n'a pas :
/// il prendrait celui d'un dossier quelconque. Tout le reste est écrit ici, pour qu'aucune variable `WGPU_DX12_*` n'en désigne un autre.
fn graphics() -> WgpuSetupCreateNew {
    let mut setup = WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backend_options.dx12 = Dx12BackendOptions {
        shader_compiler: Dx12Compiler::Fxc,
        presentation_system: Dx12SwapchainKind::DxgiFromVisual,
        agility_sdk: None,
        ..Dx12BackendOptions::default()
    };
    setup
}
