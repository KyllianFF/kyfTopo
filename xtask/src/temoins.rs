//! Les témoins : ce que le moteur de kyfRev calcule vraiment, relevé par `tools/temoins/relever.mjs`.

use crate::images::root;
use serde::Deserialize;
use std::error::Error;
use std::path::Path;
use std::process::Command;

/// L'origine des témoins, écrite dans `testdata/temoins/SOURCE.json`.
#[derive(Deserialize)]
struct Source {
    /// Le commit de kyfRev dont ils viennent.
    commit: String,
    /// Le dossier du moteur, dans kyfRev.
    dossier: String,
}

/// Refait les témoins depuis `kyfrev`, un dossier de kyfRev au commit attendu et sans modification du moteur.
pub fn run(kyfrev: Option<String>) -> Result<(), Box<dyn Error>> {
    let kyfrev = kyfrev.ok_or("usage : cargo xtask temoins <dossier de kyfRev>")?;
    let root = root();
    let source = std::fs::read(root.join("testdata/temoins/SOURCE.json"))?;
    let source: Source = serde_json::from_slice(&source)?;

    let commit = git(&kyfrev, &["rev-parse", "HEAD"])?;
    if commit != source.commit {
        return Err(format!(
            "kyfRev est au commit {commit}, les témoins viennent de {}. Pour en changer, l'écrire dans \
             testdata/temoins/SOURCE.json.",
            source.commit
        )
        .into());
    }
    let changed = git(&kyfrev, &["status", "--porcelain", "--", &source.dossier])?;
    if !changed.is_empty() {
        return Err(format!("le moteur de kyfRev a été modifié sur place :\n{changed}").into());
    }

    let status = Command::new("node")
        .arg(root.join("tools/temoins/relever.mjs"))
        .arg(Path::new(&kyfrev))
        .status()
        .map_err(|error| format!("node ne se lance pas : {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("le relevé a échoué".into())
    }
}

/// La sortie d'une commande git de lecture, sans les blancs autour.
fn git(folder: &str, arguments: &[&str]) -> Result<String, Box<dyn Error>> {
    let output = Command::new("git")
        .arg("-C")
        .arg(folder)
        .args(arguments)
        .output()?;
    if !output.status.success() {
        return Err(format!("git : {}", String::from_utf8_lossy(&output.stderr).trim()).into());
    }
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}
