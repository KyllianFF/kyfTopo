//! La fenêtre de l'application. Seul crate à connaître la bibliothèque d'interface.

pub mod app;
pub mod canvas;
pub mod drawings;
pub mod meter;
#[cfg(windows)]
pub mod native;
pub mod relief;
pub mod theme;
pub mod widgets;

use eframe::egui;
use eframe::egui_wgpu::{SurfaceConfig, WgpuConfiguration};

/// Les réglages de la fenêtre.
pub fn options() -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("kyfTopo")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([470.0, 540.0]),
        // Aucun dégradé dans l’interface : rien à lisser.
        dithering: false,
        // Une seule image d'avance : le plan suit la main de plus près.
        wgpu_options: WgpuConfiguration {
            surface: SurfaceConfig::LOW_LATENCY,
            ..WgpuConfiguration::default()
        },
        ..eframe::NativeOptions::default()
    }
}
