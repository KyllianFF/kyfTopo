//! Ce que reçoit l'éditeur de liens, pour que seul System32 serve (`docs/adr/0022-bibliotheques-de-windows.md`). Chaque programme livré
//! reprend ce fichier dans son `build.rs` : kyfTopo, l'installateur, le désinstallateur.

/// Tout ce que nos programmes importent, hors du cœur de Windows. L'essai `programme` refuse une absente.
const LATE: [&str; 18] = [
    "advapi32.dll",
    "bcryptprimitives.dll",
    "combase.dll",
    "comctl32.dll",
    "dwmapi.dll",
    "dxgi.dll",
    "gdi32.dll",
    "imm32.dll",
    "ole32.dll",
    "oleaut32.dll",
    "opengl32.dll",
    "setupapi.dll",
    "shell32.dll",
    "uiautomationcore.dll",
    "user32.dll",
    "userenv.dll",
    "uxtheme.dll",
    "ws2_32.dll",
];

/// Les options de l'éditeur de liens de Microsoft.
///
/// Une bibliothèque de Windows peut en charger d'autres dès son arrivée, et les chercher partout. Avant `main`, rien ne l'en empêche. On les
/// fait donc toutes attendre leur premier appel : `kyf_windows::only_system_libraries` a parlé, et vaut aussi pour ce qu'elles chargent.
pub fn only_system_libraries() -> impl Iterator<Item = String> {
    let late = LATE.into_iter().map(|name| format!("/DELAYLOAD:{name}"));
    let more = [
        // Ce qui fait attendre.
        "delayimp.lib",
        // Un programme n'importe pas toute la liste.
        "/IGNORE:4199",
        // S'il en restait une au lancement, elle du moins viendrait de System32.
        "/DEPENDENTLOADFLAG:0x800",
    ];
    late.chain(more.map(str::to_owned))
}
