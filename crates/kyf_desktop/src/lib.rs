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
use eframe::egui_wgpu::{SurfaceConfig, WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
use eframe::wgpu::Dx12SwapchainKind;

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
fn graphics() -> WgpuSetupCreateNew {
    let mut setup = WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backend_options.dx12.presentation_system = Dx12SwapchainKind::DxgiFromVisual;
    setup
}
