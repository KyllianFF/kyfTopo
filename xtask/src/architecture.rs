//! Compare les dépendances du projet à la table des couches (`docs/adr/0003-couches.md`).

use serde::Deserialize;
use std::error::Error;
use std::path::PathBuf;
use std::process::Command;

/// Chaque crate, et ceux du projet dont il peut dépendre. Un crate absent de la table est refusé.
const LAYERS: &[(&str, &[&str])] = &[
    ("kyf_model", &[]),
    ("kyf_scene", &[]),
    ("kyf_catalog", &["kyf_model"]),
    ("kyf_format", &["kyf_model"]),
    ("kyf_edit", &["kyf_model", "kyf_catalog"]),
    ("kyf_layout", &["kyf_model", "kyf_catalog", "kyf_scene"]),
    ("kyf_render", &["kyf_catalog", "kyf_scene"]),
    (
        "kyf_exchange",
        &["kyf_model", "kyf_catalog", "kyf_layout", "kyf_scene"],
    ),
    // Les appels non sûrs à Windows, et rien d'autre : il ne connaît aucun autre crate du projet.
    ("kyf_windows", &[]),
    // Il ne voit que des octets. Les droits et le remplacement d'un fichier viennent de Windows.
    ("kyf_storage", &["kyf_windows"]),
    // L'apparence, commune à l'application et à l'installateur. Il ne connaît ni un schéma, ni un fichier.
    ("kyf_ui", &["kyf_catalog", "kyf_scene"]),
    // L'installateur, sans fenêtre. Il écrit par le disque de `kyf_storage` : `docs/adr/0024-moteur-d-installation.md`.
    ("kyf_install", &["kyf_storage", "kyf_windows"]),
    (
        "kyf_app",
        &[
            "kyf_model",
            "kyf_edit",
            "kyf_scene",
            "kyf_catalog",
            "kyf_layout",
            "kyf_render",
            "kyf_exchange",
            "kyf_format",
            // Décider quand écrire, et le faire sur deux fils : `docs/adr/0010-onglets-et-fils.md`.
            "kyf_storage",
        ],
    ),
    ("kyf_desktop", &["kyf_app", "kyf_scene", "kyf_ui", "kyf_windows"]),
    // Les fenêtres de l'installateur et du désinstallateur : elles ne connaissent pas l'application.
    (
        "kyf_setup",
        &["kyf_install", "kyf_scene", "kyf_storage", "kyf_ui", "kyf_windows"],
    ),
];

/// Les seuls crates qui connaissent la bibliothèque d'interface. `kyf_setup` : l'installateur et le désinstallateur.
const INTERFACE: [&str; 3] = ["kyf_ui", "kyf_desktop", "kyf_setup"];
/// Un crate fermé, et les seuls paquets d'ailleurs dont il peut dépendre : de quoi dessiner, rien pour le réseau ni le disque.
const CLOSED: (&str, &[&str]) = ("kyf_ui", &["eframe", "wgpu", "resvg"]);
/// Ce que reprend le `build.rs` de chaque programme : `docs/adr/0022-bibliotheques-de-windows.md`.
const LINK: [&str; 2] = ["kyf_windows/link.rs", "link::programs()"];
/// Les outils du dépôt, libres de tout utiliser sauf l'interface.
const TOOLS: &str = "xtask";

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
}

#[derive(Deserialize)]
struct Package {
    name: String,
    dependencies: Vec<Dependency>,
    targets: Vec<Target>,
    manifest_path: PathBuf,
}

/// Un programme, une bibliothèque, un essai.
#[derive(Deserialize)]
struct Target {
    name: String,
    kind: Vec<String>,
    src_path: PathBuf,
}

#[derive(Deserialize)]
struct Dependency {
    name: String,
    /// Le dossier d'un crate du projet ; absent pour un crate de crates.io.
    path: Option<String>,
    /// `dev` ou `build` ; absent pour ce qui part dans le programme.
    kind: Option<String>,
}

/// Échoue si une dépendance n'est pas prévue.
pub fn run() -> Result<(), Box<dyn Error>> {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let output = Command::new(cargo)
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(crate::images::root())
        .output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into());
    }
    let metadata: Metadata = serde_json::from_slice(&output.stdout)?;
    let mut faults = faults(&metadata.packages);
    for package in metadata.packages.iter().filter(|package| is_program(package)) {
        let build = package.manifest_path.with_file_name("build.rs");
        // Sans ce fichier, il n'a aucune option.
        faults.extend(unlinked(
            &package.name,
            &std::fs::read_to_string(build).unwrap_or_default(),
        ));
        for target in package.targets.iter().filter(|target| is_bin(target)) {
            let source = std::fs::read_to_string(&target.src_path).unwrap_or_default();
            faults.extend(unguarded(package, &target.name, &source));
        }
    }
    if !faults.is_empty() {
        return Err(format!("Architecture :\n  {}", faults.join("\n  ")).into());
    }
    println!(
        "Architecture : {} crates, rien à redire.",
        metadata.packages.len()
    );
    Ok(())
}

fn is_interface(name: &str) -> bool {
    name.starts_with("egui") || ["eframe", "epaint", "emath", "ecolor"].contains(&name)
}

/// Vrai si ce crate donne un programme à livrer.
fn is_program(package: &Package) -> bool {
    package.name != TOOLS && package.targets.iter().any(is_bin)
}

fn is_bin(target: &Target) -> bool {
    target.kind.iter().any(|kind| kind == "bin")
}

/// Ce qui manque au `build.rs` d'un programme pour que Windows ne lui donne que ses propres bibliothèques.
fn unlinked(name: &str, build: &str) -> Option<String> {
    let is_linked = LINK.iter().all(|part| build.contains(part));
    (!is_linked).then(|| {
        format!("{name} est un programme : son build.rs doit reprendre kyf_windows/link.rs et appeler link::programs()")
    })
}

/// Ce qui manque au `main` d'un programme. Les options de `link.rs` ne suffisent pas : elles retardent les bibliothèques, et c'est ce premier
/// geste qui dit où les chercher. `source` : le fichier qui contient `main`.
fn unguarded(package: &Package, program: &str, source: &str) -> Option<String> {
    let has_windows = package
        .dependencies
        .iter()
        .any(|dependency| dependency.name == "kyf_windows" && dependency.kind.is_none());
    let lines = source.lines().map(str::trim);
    let lines = lines.filter(|line| !line.is_empty() && !line.starts_with("//"));
    let mut first = lines
        .skip_while(|line| !line.starts_with("fn main("))
        .skip(1)
        .skip_while(|line| *line == "#[cfg(windows)]");
    let is_asked = first.next() == Some("if !kyf_windows::only_system_libraries() {");
    // Refusé, il s'arrête.
    let is_guarded = is_asked && first.next().is_some_and(|line| line.starts_with("return "));
    (!has_windows || !is_guarded).then(|| {
        format!(
            "{program} ({}) : son main doit commencer par « if !kyf_windows::only_system_libraries() {{ return … }} »",
            package.name
        )
    })
}

/// Les dépendances d'essai et de compilation comptent aussi : elles créeraient le même nœud.
fn faults(packages: &[Package]) -> Vec<String> {
    let mut faults = Vec::new();
    for Package {
        name, dependencies, ..
    } in packages
    {
        let allowed = LAYERS
            .iter()
            .find_map(|(layer, allowed)| (layer == name).then_some(*allowed));
        if allowed.is_none() && name != TOOLS {
            faults.push(format!("{name} n'est pas dans la table des couches"));
        }
        for dependency in dependencies {
            let target = dependency.name.as_str();
            if is_interface(target) && !INTERFACE.contains(&name.as_str()) {
                faults.push(format!(
                    "{name} dépend de {target} : seuls {} connaissent l'interface",
                    INTERFACE.join(", ")
                ));
            }
            if name == CLOSED.0 && dependency.path.is_none() && !CLOSED.1.contains(&target) {
                faults.push(format!(
                    "{name} dépend de {target} : il ne connaît que {}",
                    CLOSED.1.join(", ")
                ));
            }
            if dependency.path.is_some() && allowed.is_some_and(|allowed| !allowed.contains(&target)) {
                faults.push(format!("{name} ne peut pas dépendre de {target}"));
            }
        }
    }
    faults
}

#[cfg(test)]
mod tests {
    use super::*;

    fn package(name: &str, dependencies: &[(&str, bool)]) -> Package {
        Package {
            name: name.to_owned(),
            dependencies: dependencies
                .iter()
                .map(|(name, local)| Dependency {
                    name: (*name).to_owned(),
                    path: local.then(String::new),
                    kind: None,
                })
                .collect(),
            targets: Vec::new(),
            manifest_path: PathBuf::new(),
        }
    }

    #[test]
    fn une_dependance_prevue_passe() {
        let packages = [
            package("kyf_layout", &[("kyf_model", true), ("serde", false)]),
            package("kyf_ui", &[("kyf_scene", true), ("eframe", false)]),
            package("kyf_desktop", &[("kyf_app", true), ("eframe", false)]),
            package("xtask", &[("kyf_render", true)]),
        ];
        assert_eq!(faults(&packages), Vec::<String>::new());
    }

    #[test]
    fn une_dependance_vers_le_haut_est_refusee() {
        assert_eq!(faults(&[package("kyf_model", &[("kyf_app", true)])]).len(), 1);
        assert_eq!(faults(&[package("kyf_render", &[("kyf_layout", true)])]).len(), 1);
    }

    #[test]
    fn l_interface_ne_sort_pas_des_fenetres() {
        for name in ["egui", "eframe", "egui_kittest"] {
            assert_eq!(faults(&[package("kyf_install", &[(name, false)])]).len(), 1);
            assert_eq!(faults(&[package("kyf_app", &[(name, false)])]).len(), 1);
            assert_eq!(faults(&[package("xtask", &[(name, false)])]).len(), 1);
        }
    }

    #[test]
    fn l_apparence_ne_connait_ni_l_application_ni_le_reseau() {
        for name in ["kyf_app", "kyf_storage", "kyf_windows"] {
            assert_eq!(faults(&[package("kyf_ui", &[(name, true)])]).len(), 1);
        }
        for name in ["ureq", "socket2", "rfd"] {
            assert_eq!(faults(&[package("kyf_ui", &[(name, false)])]).len(), 1);
        }
    }

    #[test]
    fn un_programme_a_les_options_de_tous() {
        let program = |name: &str| Package {
            targets: vec![Target {
                name: name.to_owned(),
                kind: vec!["bin".to_owned()],
                src_path: PathBuf::new(),
            }],
            ..package(name, &[])
        };
        assert!(is_program(&program("kyf_setup")));
        assert!(!is_program(&program(TOOLS)) && !is_program(&package("kyf_ui", &[])));
        let build =
            "#[path = \"../kyf_windows/link.rs\"]\nmod link;\nfn main() {\n    link::programs();\n}\n";
        assert_eq!(unlinked("kyf_setup", build), None);
        for build in [
            "",
            "fn main() {}",
            "#[path = \"../kyf_windows/link.rs\"]\nmod link;",
        ] {
            assert!(unlinked("kyf_setup", build).is_some());
        }
    }

    #[test]
    fn un_programme_choisit_ses_bibliotheques_avant_tout() {
        let bound = package("kyf_setup", &[("kyf_windows", true)]);
        let call = "    if !kyf_windows::only_system_libraries() {\n        return refus();\n    }\n";
        for source in [
            format!("fn main() {{\n{call}    suite();\n}}\n"),
            format!("fn main() -> ExitCode {{\n    // Avant tout.\n    #[cfg(windows)]\n{call}}}\n"),
        ] {
            assert_eq!(unguarded(&bound, "installateur", &source), None, "{source}");
        }
        for source in [
            String::new(),
            "fn main() {}\n".to_owned(),
            // Après autre chose, dans un commentaire, ailleurs que dans `main`, ou sans en tenir compte.
            format!("fn main() {{\n    fenetre();\n{call}}}\n"),
            format!("fn main() {{\n    // {}\n    suite();\n}}\n", call.trim()),
            format!("fn autre() {{\n{call}}}\nfn main() {{\n    suite();\n}}\n"),
            "fn main() {\n    kyf_windows::only_system_libraries();\n}\n".to_owned(),
            "fn main() {\n    if !kyf_windows::only_system_libraries() {\n        suite();\n    }\n}\n"
                .to_owned(),
            format!("fn main() {{\n    #[cfg(debug_assertions)]\n{call}}}\n"),
        ] {
            assert!(unguarded(&bound, "installateur", &source).is_some(), "{source}");
        }
        // Sans kyf_windows, ou pour ses essais seulement, il ne peut rien appeler.
        let good = format!("fn main() {{\n{call}}}\n");
        assert!(unguarded(&package("kyf_setup", &[]), "installateur", &good).is_some());
        let mut tested = package("kyf_setup", &[("kyf_windows", true)]);
        tested.dependencies[0].kind = Some("dev".to_owned());
        assert!(unguarded(&tested, "installateur", &good).is_some());
    }

    #[test]
    fn un_crate_inconnu_est_refuse() {
        assert_eq!(faults(&[package("kyf_nouveau", &[])]).len(), 1);
    }

    /// Les couches ne vont que vers le bas : chaque crate de la table ne cite que des crates déjà vus.
    #[test]
    fn la_table_n_a_pas_de_boucle() {
        for (rank, (name, allowed)) in LAYERS.iter().enumerate() {
            for target in *allowed {
                assert!(
                    LAYERS[..rank].iter().any(|(layer, _)| layer == target),
                    "{name} vers {target}"
                );
            }
        }
    }
}
