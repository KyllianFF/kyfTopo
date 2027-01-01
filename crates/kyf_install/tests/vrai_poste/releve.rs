//! Ce qu'un installateur pourrait toucher sur un vrai Windows, relevé avant et après. Pour les deux essais qui installent pour de vrai :
//! le moteur seul, puis les programmes livrés (`kyf_setup`).

use kyf_install::{Machine, Places, REGISTRY_KEYS, SystemMachine};
use std::collections::BTreeSet;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// Compilé chez GitHub. Ailleurs, ces essais refusent toujours, quelles que soient les variables posées en les lançant.
pub const IS_BUILT_THERE: bool = option_env!("GITHUB_ACTIONS").is_some();
/// Le compte des machines jetables de GitHub. Windows le dit, et non une variable.
const ACCOUNT: &str = "runneradmin";
/// Ce que GitHub pose lui-même sur ses machines, puis ce que demande l'étape.
pub const ALLOWED: [(&str, &str); 3] = [
    ("GITHUB_ACTIONS", "true"),
    ("RUNNER_ENVIRONMENT", "github-hosted"),
    ("KYFTOPO_INSTALLE", "1"),
];

/// Vrai sur une machine jetable de GitHub, et nulle part ailleurs : ces essais installent pour de vrai.
pub fn is_disposable() -> bool {
    let profile = SystemMachine.places().map(|places| places.profile);
    IS_BUILT_THERE && profile.is_some_and(|profile| profile.ends_with(ACCOUNT))
}

/// Et l'étape a bien demandé cet essai.
pub fn is_allowed() -> bool {
    let is = |(name, value): (&str, &str)| std::env::var(name).is_ok_and(|found| found == value);
    is_disposable() && ALLOWED.into_iter().all(is)
}

const NO_WINDOW: u32 = 0x0800_0000;

pub fn places() -> Places {
    SystemMachine.places().unwrap()
}

pub fn reg(words: &[&str]) -> String {
    let out = Command::new(places().windows.join(r"System32\reg.exe"))
        .args(words)
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Chaque valeur du registre où un installateur pourrait écrire, avec sa clé devant, et chaque fichier des dossiers touchés.
pub fn photo() -> BTreeSet<String> {
    let mut all = BTreeSet::new();
    for root in [
        r"HKCU\Software\Classes",
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall",
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\RunOnce",
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts",
        r"HKCU\Environment",
        r"HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall",
        r"HKLM\Software\Microsoft\Windows\CurrentVersion\Run",
        r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment",
    ] {
        let mut key = String::new();
        for line in reg(&["query", root, "/s"])
            .lines()
            .filter(|line| !line.trim().is_empty())
        {
            if line.starts_with("HKEY_") {
                key = line.to_owned();
                all.insert(key.clone());
            } else {
                all.insert(format!("{key} :: {}", line.trim()));
            }
        }
    }
    // `reg query` n'écrit rien pour une clé vide : chacune de celles où kyfTopo passe se demande par son nom.
    for key in REGISTRY_KEYS {
        if SystemMachine.has_key(key).unwrap() {
            all.insert(format!(r"HKEY_CURRENT_USER\{key}"));
        }
    }
    // Ce que l'Explorateur note pour lui-même pendant l'essai.
    all.retain(|line| !line.contains(r"\Local Settings"));
    let places = places();
    for folder in [
        &places.start_menu,
        &places.desktop,
        &places.local_data.join("Programs"),
        &places.local_data.join(r"Programs\kyfTopo"),
    ] {
        for entry in std::fs::read_dir(folder).into_iter().flatten() {
            let path = entry.unwrap().path();
            let size = path
                .metadata()
                .map_or(0, |found| if found.is_file() { found.len() } else { 0 });
            all.insert(format!("{} ({size})", path.display()));
            // Sa taille ne dirait pas quelle clé lui manque.
            if path.ends_with("installation.txt") {
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                all.extend(text.lines().map(|line| format!("{} :: {line}", path.display())));
            }
        }
    }
    all
}

/// Ce que le moteur a fait des clés depuis le dernier retrait demandé. Seul `vrai_poste` l'écrit.
pub fn notes() -> PathBuf {
    std::env::temp_dir().join("kyftopo-cles.txt")
}

#[track_caller]
pub fn assert_same(found: &BTreeSet<String>, expected: &BTreeSet<String>) {
    let more: Vec<_> = found.difference(expected).collect();
    let less: Vec<_> = expected.difference(found).collect();
    assert!(
        more.is_empty() && less.is_empty(),
        "en plus : {more:#?}\nen moins : {less:#?}\n{}",
        std::fs::read_to_string(notes()).unwrap_or_default()
    );
}

pub fn start(program: &Path, words: &[&str]) -> Child {
    Command::new(program)
        .args(words)
        .stdin(Stdio::piped())
        .creation_flags(NO_WINDOW)
        .spawn()
        .unwrap()
}

pub fn comes(mut is_true: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while !is_true() {
        if start.elapsed() > Duration::from_secs(30) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    true
}
