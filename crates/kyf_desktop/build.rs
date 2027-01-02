//! Ce que Windows lit dans `kyftopo.exe` sans le lancer, et où il cherche ses bibliothèques.

use std::error::Error;
use std::path::Path;

#[path = "../kyf_windows/link.rs"]
mod link;
#[path = "../kyf_windows/resources.rs"]
mod resources;

const PROGRAM: resources::Program = resources::Program {
    name: "kyftopo",
    description: "kyfTopo",
};

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../kyf_windows/link.rs");
    if !link::programs() {
        return Ok(());
    }
    let own = resources::write(&PROGRAM, Path::new("../../assets/app/kyftopo.ico"))?;
    println!("cargo:rustc-link-arg-bins={}", own.display());
    // Le nôtre est dans le fichier `.res`.
    println!("cargo:rustc-link-arg-bins=/MANIFEST:NO");
    Ok(())
}
