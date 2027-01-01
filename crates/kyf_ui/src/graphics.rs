//! Le moteur de dessin d'une fenêtre de kyfTopo, le même pour tout programme.

use eframe::egui_wgpu::{SurfaceConfig, WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
use eframe::wgpu::{Dx12BackendOptions, Dx12Compiler, Dx12SwapchainKind};

/// Direct3D par la composition de Windows.
///
/// Quand la fenêtre s'agrandit, Windows la montre à sa nouvelle taille avant que l'image suivante soit prête. Liée
/// directement à la fenêtre, l'ancienne image s'étire ou laisse du noir. Posée par-dessus, elle garde sa taille, et la
/// partie découverte montre le fond de la fenêtre, que le programme met à la couleur du plan.
///
/// Le compilateur de dessins est celui de Windows, `d3dcompiler_47.dll`. Laissé libre, wgpu cherche d'abord `dxcompiler.dll`, que Windows n'a pas :
/// il prendrait celui d'un dossier quelconque. Tout le reste est écrit ici, pour qu'aucune variable `WGPU_DX12_*` n'en désigne un autre.
pub fn graphics() -> WgpuConfiguration {
    let mut setup = WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backend_options.dx12 = Dx12BackendOptions {
        shader_compiler: Dx12Compiler::Fxc,
        presentation_system: Dx12SwapchainKind::DxgiFromVisual,
        agility_sdk: None,
        ..Dx12BackendOptions::default()
    };
    WgpuConfiguration {
        // Une seule image d'avance : le plan suit la main de plus près.
        surface: SurfaceConfig::LOW_LATENCY,
        wgpu_setup: WgpuSetup::CreateNew(setup),
        ..WgpuConfiguration::default()
    }
}
