//! `desinstaller.exe`. Tout est dans le crate : voir `kyf_setup`.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> std::process::ExitCode {
    // Avant tout le reste : rien ne doit avoir cherché une bibliothèque.
    #[cfg(windows)]
    if !kyf_windows::only_system_libraries() {
        return kyf_setup::Outcome::Libraries.into();
    }
    kyf_setup::uninstaller(&std::env::args_os().skip(1).collect::<Vec<_>>())
}
