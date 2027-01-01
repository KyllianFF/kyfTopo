//! Ouvre la fenêtre de kyfTopo.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(any(windows, debug_assertions)))]
compile_error!(
    "Hors de Windows, kyfTopo n'a pas de lecteur d'écran : remettre « accesskit » d'eframe avant de livrer (ADR 0001)."
);

#[cfg(all(
    windows,
    not(all(target_env = "msvc", target_feature = "crt-static")),
    not(debug_assertions)
))]
compile_error!(
    "Le moteur C n'est pas dans le programme : un Windows neuf pourrait ne pas l'ouvrir. Une variable RUSTFLAGS cache sans doute celle de `.cargo/config.toml`, ou la cible n'est pas MSVC (ADR 0022)."
);

use kyf_app::files::Folders;
use kyf_desktop::app::App;
use kyf_desktop::calls::Calls;
use std::path::PathBuf;

fn main() -> eframe::Result {
    // Avant tout le reste : rien ne doit avoir cherché une bibliothèque.
    #[cfg(windows)]
    if !kyf_windows::only_system_libraries() {
        return Err(eframe::Error::AppCreation(
            "Windows refuse de limiter la recherche des bibliothèques".into(),
        ));
    }
    let paths = given(std::env::args_os().skip(1));
    // Une fenêtre de cette séance est déjà ouverte : elle s'en charge.
    let Some(calls) = Calls::start(Folders::local(), &paths) else {
        return Ok(());
    };
    eframe::run_native(
        "kyfTopo",
        kyf_desktop::options(),
        Box::new(|context| Ok(Box::new(App::new(context, paths, calls)))),
    )
}

/// Les fichiers donnés au lancement. Tout est un chemin, même « --option » : kyfTopo n'a pas d'options. Un chemin court part du
/// dossier d'où l'on a lancé le programme.
fn given(words: impl Iterator<Item = std::ffi::OsString>) -> Vec<PathBuf> {
    let words = words.filter(|word| !word.is_empty());
    words
        .map(|word| std::path::absolute(&word).unwrap_or_else(|_| word.into()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::given;

    #[test]
    fn tout_ce_qui_est_donne_est_un_chemin() {
        let words = ["--option", "", "un schéma.kyftopo", "-a b"].map(Into::into);
        let paths = given(words.into_iter());
        let names: Vec<_> = paths.iter().map(|path| path.file_name().unwrap()).collect();
        assert_eq!(names, ["--option", "un schéma.kyftopo", "-a b"]);
        assert!(paths.iter().all(|path| path.is_absolute()));
    }
}
