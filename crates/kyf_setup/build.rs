//! Ce que Windows lit dans les deux programmes sans les lancer, où ils cherchent leurs bibliothèques, et ce que joint l'installateur.

use std::error::Error;
use std::path::{Path, PathBuf};

#[path = "../kyf_windows/link.rs"]
mod link;
#[path = "../kyf_windows/resources.rs"]
mod resources;

const PROGRAMS: [resources::Program; 2] = [
    resources::Program {
        name: "installateur",
        description: "Installer kyfTopo",
    },
    resources::Program {
        name: "desinstaller",
        description: "Désinstaller kyfTopo",
    },
];

/// Le dossier que prépare `cargo xtask paquet`. Sans lui, l'installateur sert aux essais et n'installe rien.
const PARCEL: &str = "KYFTOPO_PAQUET";
/// La liste de ce qu'il contient : une ligne par fichier, son empreinte, sa taille, son nom.
const LIST: &str = "paquet.txt";

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../kyf_windows/link.rs");
    println!("cargo:rerun-if-env-changed={PARCEL}");
    let out = PathBuf::from(std::env::var("OUT_DIR")?);
    let parcel = match std::env::var_os(PARCEL) {
        Some(folder) => joined(Path::new(&folder), &out)?,
        None => "None".to_owned(),
    };
    std::fs::write(out.join("paquet.rs"), parcel)?;
    if !link::programs() {
        return Ok(());
    }
    for program in PROGRAMS {
        let own = resources::write(&program, Path::new("../../assets/app/kyftopo.ico"))?;
        println!("cargo:rustc-link-arg-bin={}={}", program.name, own.display());
        // Le nôtre est dans le fichier `.res`.
        println!("cargo:rustc-link-arg-bin={}=/MANIFEST:NO", program.name);
    }
    Ok(())
}

/// Recopie les fichiers compressés à côté du code écrit ici, et rend ce code. L'empreinte et la taille sont celles du fichier décompressé.
fn joined(folder: &Path, out: &Path) -> Result<String, Box<dyn Error>> {
    println!("cargo:rerun-if-changed={}", folder.join(LIST).display());
    let mut code = String::from("Some([");
    for line in std::fs::read_to_string(folder.join(LIST))?.lines() {
        let mut words = line.splitn(3, ' ');
        let mut word = || words.next().ok_or("paquet.txt : ligne coupée");
        let (print, size, name) = (word()?, word()?.parse::<usize>()?, word()?);
        let packed = format!("{name}.z");
        println!("cargo:rerun-if-changed={}", folder.join(&packed).display());
        std::fs::copy(folder.join(&packed), out.join(&packed))?;
        code.push_str(&format!(
            "Sealed {{ name: {name:?}, print: {print:?}, size: {size}, bytes: include_bytes!(concat!(env!(\"OUT_DIR\"), {:?})) }},",
            format!("/{packed}")
        ));
    }
    code.push_str("])");
    Ok(code)
}
