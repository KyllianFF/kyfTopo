//! Ce que reçoit l'éditeur de liens, pour que seul System32 serve (`docs/adr/0022-bibliotheques-de-windows.md`). Chaque programme livré
//! reprend ce fichier dans son `build.rs` et appelle [`programs`] : kyfTopo, l'installateur, le désinstallateur. `cargo xtask architecture`
//! refuse celui qui l'oublie.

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

/// Donne ces options à tout ce que lie le crate : ses programmes, et les essais qui les jouent. Rend faux, et ne donne rien, sans Windows et
/// l'éditeur de liens de Microsoft.
pub fn programs() -> bool {
    // Le système visé, pas celui qui compile.
    let target = |name| std::env::var(name).unwrap_or_default();
    if target("CARGO_CFG_TARGET_OS") != "windows" || target("CARGO_CFG_TARGET_ENV") != "msvc" {
        return false;
    }
    for option in only_system_libraries() {
        println!("cargo:rustc-link-arg={option}");
    }
    true
}

/// Les options de l'éditeur de liens de Microsoft.
///
/// Une bibliothèque de Windows peut en charger d'autres dès son arrivée, et les chercher partout. Avant `main`, rien ne l'en empêche. On les
/// fait donc toutes attendre leur premier appel : `kyf_windows::only_system_libraries` a parlé, et vaut aussi pour ce qu'elles chargent.
fn only_system_libraries() -> impl Iterator<Item = String> {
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
