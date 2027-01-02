//! `cargo xtask paquet` : l'installateur de kyfTopo, prêt à donner, et son empreinte (`docs/adr/0030-fenetres-d-installation.md`).
//!
//! L'application et le désinstallateur d'abord, puis l'installateur qui les contient, compressés. Rien n'est installé, lancé, signé ni
//! envoyé. Aucun des trois ne doit dire sur quel poste il a été fait : sinon, rien n'est rendu.

use crate::images::root;
use flate2::{Compression, write::DeflateEncoder};
use kyf_storage::Fingerprint;
use serde::Deserialize;
use std::error::Error;
use std::ffi::OsString;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

type Fault = Box<dyn Error>;

const TARGET: &str = "x86_64-pc-windows-msvc";
const NOTICES: &str = "docs/AVIS-DE-LICENCE.txt";
/// Ce que `build.rs` de `kyf_setup` attend.
const PARCEL: &str = "KYFTOPO_PAQUET";
const LIST: &str = "paquet.txt";

#[derive(Deserialize)]
struct Metadata {
    target_directory: PathBuf,
}

pub fn run() -> Result<(), Fault> {
    if !cfg!(all(windows, target_env = "msvc")) {
        return Err("paquet : sous Windows seulement, avec l'éditeur de liens de Microsoft".into());
    }
    // Une variable remplacerait les options ci-dessous, et le moteur C ne serait plus dans les programmes.
    for name in ["RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS"] {
        if std::env::var_os(name).is_some() {
            return Err(format!("paquet : retirer la variable {name}").into());
        }
    }
    let target = target()?;
    let folder = target.join("paquet");
    fs::create_dir_all(&folder)?;
    let secrets = Secrets::here();
    let built = target.join(TARGET).join("release");

    cargo(&["--package", "kyf_desktop", "--bin", "kyftopo"], None)?;
    cargo(&["--package", "kyf_setup", "--bin", "desinstaller"], None)?;
    let mut list = String::new();
    for name in ["kyftopo.exe", "desinstaller.exe"] {
        let bytes = fs::read(built.join(name))?;
        secrets.check(name, &bytes, name != "kyftopo.exe")?;
        fs::copy(built.join(name), folder.join(name))?;
        list.push_str(&seal(&folder, name, &bytes)?);
    }
    // Un dépôt copié avec des fins de ligne de Windows donne le même fichier.
    let notices = fs::read_to_string(root().join(NOTICES))?.replace("\r\n", "\n");
    list.push_str(&seal(&folder, "AVIS-DE-LICENCE.txt", notices.as_bytes())?);
    fs::write(folder.join(LIST), list)?;

    cargo(
        &["--package", "kyf_setup", "--bin", "installateur"],
        Some(&folder),
    )?;
    let bytes = fs::read(built.join("installateur.exe"))?;
    secrets.check("installateur.exe", &bytes, true)?;
    let name = format!("kyfTopo-{}-installateur.exe", env!("CARGO_PKG_VERSION"));
    let print = Fingerprint::of(&bytes);
    fs::write(folder.join(&name), &bytes)?;
    // La forme que lit `sha256sum -c`.
    fs::write(
        folder.join(format!("{name}.sha256")),
        format!("{print}  {name}\n"),
    )?;
    println!(
        "{} : {} octets\nSHA-256 : {print}",
        folder.join(name).display(),
        bytes.len()
    );
    Ok(())
}

/// Compresse ce fichier dans le paquet, et rend sa ligne : son empreinte et sa taille, avant d'être compressé.
fn seal(folder: &Path, name: &str, bytes: &[u8]) -> Result<String, Fault> {
    let mut packed = DeflateEncoder::new(Vec::new(), Compression::best());
    packed.write_all(bytes)?;
    fs::write(folder.join(format!("{name}.z")), packed.finish()?)?;
    Ok(format!("{} {} {name}\n", Fingerprint::of(bytes), bytes.len()))
}

fn cargo_program() -> OsString {
    std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into())
}

/// Le dossier où cargo compile.
fn target() -> Result<PathBuf, Fault> {
    let found = Command::new(cargo_program())
        .args([
            "metadata",
            "--offline",
            "--locked",
            "--no-deps",
            "--format-version",
            "1",
        ])
        .current_dir(root())
        .output()?;
    if !found.status.success() {
        return Err(String::from_utf8_lossy(&found.stderr).into());
    }
    Ok(serde_json::from_slice::<Metadata>(&found.stdout)?.target_directory)
}

/// Compile pour livrer, sans les chemins de ce poste. `parcel` : ce que l'installateur contient.
///
/// Le système est nommé : les options ne valent alors que pour ce qui se livre, pas pour ce qui aide à compiler.
fn cargo(what: &[&str], parcel: Option<&Path>) -> Result<(), Fault> {
    let mut command = Command::new(cargo_program());
    command
        .args(["build", "--release", "--locked", "--target", TARGET])
        .args(what)
        .args(["--config", &options()])
        .current_dir(root())
        .env_remove(PARCEL);
    if let Some(parcel) = parcel {
        command.env(PARCEL, parcel);
    }
    if command.status()?.success() {
        Ok(())
    } else {
        Err("paquet : la compilation s'arrête là".into())
    }
}

/// Une option s'ajoute à celles de `.cargo/config.toml`, qui gardent le moteur C dans le programme.
fn options() -> String {
    let root = root();
    let flags = remaps(&root).map(|(from, to)| {
        // Un texte JSON est aussi un texte TOML.
        serde_json::Value::from(format!("--remap-path-prefix={from}={to}")).to_string()
    });
    let flags: Vec<String> = flags.collect();
    format!("target.{TARGET}.rustflags=[{}]", flags.join(","))
}

/// Les dossiers de ce poste, et ce qui en reste dans un programme.
fn remaps(root: &Path) -> impl Iterator<Item = (String, &'static str)> {
    let home = |name: &str| std::env::var(name).ok().filter(|path| !path.is_empty());
    let user = home("USERPROFILE").unwrap_or_default();
    let places = [
        (Some(user.clone()), "~"),
        (
            home("CARGO_HOME").or_else(|| Some(format!(r"{user}\.cargo"))),
            "cargo",
        ),
        (
            home("RUSTUP_HOME").or_else(|| Some(format!(r"{user}\.rustup"))),
            "rustup",
        ),
        (Some(root.to_string_lossy().into_owned()), "kyftopo"),
    ];
    // La dernière qui convient gagne : le plus précis vient donc après.
    places
        .into_iter()
        .filter_map(|(from, to)| Some((from.filter(|from| from.len() > 3)?, to)))
}

/// Ce qu'un programme ne doit pas contenir.
struct Secrets {
    /// Le nom du compte de ce poste. Trop court, il se trouverait partout par hasard.
    account: Option<String>,
}

/// Ce qui précède le nom de l'auteur quand il est là à bon droit, si c'est aussi celui du compte.
const ALLOWED: [&str; 2] = ["(c) 2026 ", "github.com/"];

impl Secrets {
    fn here() -> Self {
        let account = std::env::var("USERNAME").ok().filter(|name| name.len() > 3);
        Self { account }
    }

    /// `has_publisher` : ce programme écrit l'éditeur dans le registre. Son nom y est donc seul, une fois.
    ///
    /// # Errors
    /// Ce programme dit d'où il vient. Le message se lit dans un journal public : il ne répète pas le nom.
    fn check(&self, name: &str, bytes: &[u8], has_publisher: bool) -> Result<(), Fault> {
        let texts = texts(bytes);
        let lower = texts.each_ref().map(|text| text.to_ascii_lowercase());
        if let Some(text) = lower.iter().find(|text| has_home(text)) {
            let count = text.matches(":\\users\\").count() + text.matches(":/users/").count();
            return Err(format!("paquet : {name} contient le chemin d'un compte ({count} fois)").into());
        }
        let Some(account) = &self.account else {
            return Ok(());
        };
        let low = account.to_ascii_lowercase();
        let mut alone = 0;
        for (text, lower) in texts.iter().zip(&lower) {
            for (at, _) in lower.match_indices(&low) {
                let (before, after) = (&text[..at], &text[at + low.len()..]);
                if ALLOWED.iter().any(|allowed| before.ends_with(allowed)) {
                    continue;
                }
                let is_exact = text[at..].starts_with(account.as_str());
                let in_path = before.ends_with(['\\', '/']) || after.starts_with(['\\', '/', '@']);
                alone += 1;
                if !has_publisher || !is_exact || in_path || alone > 1 {
                    return Err(format!("paquet : {name} contient le nom du compte").into());
                }
            }
        }
        Ok(())
    }
}

/// Vrai si ce texte, en minuscules, nomme le dossier d'un compte.
fn has_home(text: &str) -> bool {
    [":\\users\\", ":/users/", "/home/"]
        .iter()
        .any(|home| text.contains(home))
}

/// Ces octets lus comme du texte, de trois façons : tels quels, puis en UTF-16, à partir de chaque parité.
fn texts(bytes: &[u8]) -> [String; 3] {
    let wide = |bytes: &[u8]| {
        let (pairs, _) = bytes.as_chunks::<2>();
        let text = pairs.iter().map(|pair| match pair {
            [byte, 0] if byte.is_ascii() => *byte,
            _ => 0xff,
        });
        String::from_utf8_lossy(&text.collect::<Vec<u8>>()).into_owned()
    };
    [
        String::from_utf8_lossy(bytes).into_owned(),
        wide(bytes),
        wide(bytes.get(1..).unwrap_or_default()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secrets() -> Secrets {
        Secrets {
            account: Some("Inventee".to_owned()),
        }
    }

    fn wide(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    #[test]
    fn un_programme_qui_dit_d_ou_il_vient_est_refuse() {
        for text in [
            r"C:\Users\quelqu-un\projet\src\main.rs",
            "c:/users/quelqu-un/projet",
            r"D:\USERS\autre",
            r"\\?\C:\Users\x",
            "fait par inventee",
            "/home/Inventee/src",
        ] {
            let narrow = [b"\x80\xfe\0".as_slice(), text.as_bytes(), b"\0\x01"].concat();
            assert!(secrets().check("essai.exe", &narrow, false).is_err(), "{text}");
            for start in [b"".as_slice(), b"\x07"] {
                let wide = [start, &wide(text), b"\0\0"].concat();
                assert!(
                    secrets().check("essai.exe", &wide, false).is_err(),
                    "{text}, UTF-16"
                );
            }
        }
    }

    #[test]
    fn les_droits_l_editeur_et_le_depot_passent() {
        let fine = "Copyright (c) 2026 Inventee\0https://github.com/Inventee/kyfTopo\0Inventee\0~/x/src/lib.rs\0C:\\Windows";
        secrets().check("essai.exe", fine.as_bytes(), true).unwrap();
        assert!(secrets().check("essai.exe", fine.as_bytes(), false).is_err());
        secrets().check("essai.exe", &wide(fine), true).unwrap();
        // Permis une fois ne veut pas dire permis partout.
        let mixed = format!("{fine}\0compte Inventee ici");
        assert!(secrets().check("essai.exe", mixed.as_bytes(), true).is_err());
        assert!(
            Secrets { account: None }
                .check("essai.exe", mixed.as_bytes(), false)
                .is_ok()
        );
    }

    /// Le message se lit dans un journal public : il ne répète pas le nom.
    #[test]
    fn le_refus_ne_repete_pas_le_nom() {
        let said = |text: &str| {
            secrets()
                .check("essai.exe", text.as_bytes(), true)
                .unwrap_err()
                .to_string()
        };
        for text in [r"C:\Users\Inventee\.cargo\lib.rs", r"D:\Inventee\lib.rs"] {
            assert!(!said(text).to_lowercase().contains("inventee"), "{}", said(text));
        }
    }

    #[test]
    fn les_options_retirent_les_dossiers_du_poste() {
        let root = Path::new(r"D:\projets\kyftopo");
        let all: Vec<_> = remaps(root).collect();
        // rustc retient la dernière qui convient : le dépôt d'abord, puis les outils, puis le compte.
        assert_eq!(all.last(), Some(&(r"D:\projets\kyftopo".to_owned(), "kyftopo")));
        assert!(all.iter().all(|(from, _)| from.len() > 3));
        let options = options();
        assert!(options.starts_with("target.x86_64-pc-windows-msvc.rustflags=[\"--remap-path-prefix="));
    }

    #[test]
    fn un_fichier_compresse_garde_son_empreinte() {
        let folder = std::env::temp_dir().join(format!("kyftopo-paquet-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let line = seal(&folder, "a.exe", b"le programme").unwrap();
        let packed = fs::read(folder.join("a.exe.z")).unwrap();
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(line, format!("{} 12 a.exe\n", Fingerprint::of(b"le programme")));
        let mut back = Vec::new();
        std::io::Read::read_to_end(&mut flate2::read::DeflateDecoder::new(&*packed), &mut back).unwrap();
        assert_eq!(back, b"le programme");
    }
}
