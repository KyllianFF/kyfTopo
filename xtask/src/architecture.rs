//! Compare les dépendances du projet à la table des couches (`docs/adr/0003-couches.md`).

use serde::Deserialize;
use std::error::Error;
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
    ("kyf_desktop", &["kyf_app", "kyf_scene", "kyf_windows"]),
];

/// Le seul crate qui connaît la bibliothèque d'interface.
const DESKTOP: &str = "kyf_desktop";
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
}

#[derive(Deserialize)]
struct Dependency {
    name: String,
    /// Le dossier d'un crate du projet ; absent pour un crate de crates.io.
    path: Option<String>,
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
    let faults = faults(&metadata.packages);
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

/// Les dépendances d'essai et de compilation comptent aussi : elles créeraient le même nœud.
fn faults(packages: &[Package]) -> Vec<String> {
    let mut faults = Vec::new();
    for Package { name, dependencies } in packages {
        let allowed = LAYERS
            .iter()
            .find_map(|(layer, allowed)| (layer == name).then_some(*allowed));
        if allowed.is_none() && name != TOOLS {
            faults.push(format!("{name} n'est pas dans la table des couches"));
        }
        for dependency in dependencies {
            let target = dependency.name.as_str();
            if is_interface(target) && name != DESKTOP {
                faults.push(format!(
                    "{name} dépend de {target} : seul {DESKTOP} connaît l'interface"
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
                })
                .collect(),
        }
    }

    #[test]
    fn une_dependance_prevue_passe() {
        let packages = [
            package("kyf_layout", &[("kyf_model", true), ("serde", false)]),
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
    fn l_interface_ne_sort_pas_de_la_fenetre() {
        for name in ["egui", "eframe", "egui_kittest"] {
            assert_eq!(faults(&[package("kyf_app", &[(name, false)])]).len(), 1);
            assert_eq!(faults(&[package("xtask", &[(name, false)])]).len(), 1);
        }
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
