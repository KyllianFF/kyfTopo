//! Ouvre la fenêtre de kyfTopo.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use eframe::egui_wgpu::{SurfaceConfig, WgpuConfiguration};
use kyf_desktop::app::App;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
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
    };
    eframe::run_native(
        "kyfTopo",
        options,
        Box::new(|context| Ok(Box::new(App::new(context)))),
    )
}
