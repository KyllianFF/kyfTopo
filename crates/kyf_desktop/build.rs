//! Ce que Windows lit dans `kyftopo.exe` sans le lancer : son icône, sa version et son manifeste. Et où il cherche ses bibliothèques.
//!
//! Le fichier `.res` est écrit ici, sans outil ni paquet. C'est une suite de ressources : un en-tête, le contenu, et de quoi finir sur un
//! multiple de quatre octets.

use std::error::Error;
use std::path::{Path, PathBuf};

#[path = "../kyf_windows/link.rs"]
mod link;

const ICON: &str = "../../assets/app/kyftopo.ico";

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const RT_VERSION: u16 = 16;
const RT_MANIFEST: u16 = 24;
/// Français de France, et sans langue pour ce qui ne se lit pas.
const FRENCH: u16 = 0x040c;
const NEUTRAL: u16 = 0;

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../kyf_windows/link.rs");
    println!("cargo:rerun-if-changed={ICON}");
    // Le système visé, pas celui qui compile.
    let target = |name| std::env::var(name).unwrap_or_default();
    if target("CARGO_CFG_TARGET_OS") != "windows" || target("CARGO_CFG_TARGET_ENV") != "msvc" {
        return Ok(());
    }
    let resources = resources(&std::fs::read(ICON)?)?;
    let path = PathBuf::from(std::env::var("OUT_DIR")?).join("kyftopo.res");
    std::fs::write(&path, resources)?;
    options(&path);
    Ok(())
}

/// Ce que reçoit l'éditeur de liens. L'essai `programme` joue le programme : il se lie comme lui.
fn options(resources: &Path) {
    for option in link::only_system_libraries() {
        println!("cargo:rustc-link-arg-bins={option}");
        println!("cargo:rustc-link-arg-tests={option}");
    }
    println!("cargo:rustc-link-arg-bins={}", resources.display());
    // Le nôtre est dans le fichier `.res`.
    println!("cargo:rustc-link-arg-bins=/MANIFEST:NO");
}

fn resources(icon: &[u8]) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut all = Vec::new();
    // La première, vide, dit que le fichier est en 32 bits.
    push(&mut all, 0, 0, NEUTRAL, &[])?;
    let group = icons(&mut all, icon)?;
    push(&mut all, RT_GROUP_ICON, 1, NEUTRAL, &group)?;
    push(&mut all, RT_VERSION, 1, FRENCH, &version()?)?;
    push(&mut all, RT_MANIFEST, 1, NEUTRAL, MANIFEST.as_bytes())?;
    Ok(all)
}

fn push(
    all: &mut Vec<u8>,
    kind: u16,
    number: u16,
    language: u16,
    content: &[u8],
) -> Result<(), Box<dyn Error>> {
    all.extend(u32::try_from(content.len())?.to_le_bytes());
    all.extend(32_u32.to_le_bytes());
    // Un type et un nom donnés par un numéro, pas par un texte. La version des données ; l'usage de la mémoire, que Windows ne lit plus ;
    // la langue ; deux nombres libres.
    for half in [0xffff, kind, 0xffff, number, 0, 0, 0, language, 0, 0, 0, 0] {
        all.extend(half.to_le_bytes());
    }
    all.extend(content);
    all.resize(all.len().next_multiple_of(4), 0);
    Ok(())
}

/// Chaque image d'un fichier `.ico` devient une ressource. Rend leur liste : celle du fichier, où un numéro remplace la place de l'image.
fn icons(all: &mut Vec<u8>, icon: &[u8]) -> Result<Vec<u8>, Box<dyn Error>> {
    let cut = || format!("{ICON} : fichier coupé");
    let (head, rest) = icon.split_at_checked(6).ok_or_else(cut)?;
    let count = u16::from_le_bytes([head[4], head[5]]);
    let mut group = head.to_vec();
    for (number, entry) in (1..=count).zip(rest.as_chunks::<16>().0) {
        let word = |at: usize| u32::from_le_bytes([entry[at], entry[at + 1], entry[at + 2], entry[at + 3]]);
        let (size, start) = (usize::try_from(word(8))?, usize::try_from(word(12))?);
        let image = icon
            .get(start..)
            .and_then(|from| from.get(..size))
            .ok_or_else(cut)?;
        push(all, RT_ICON, number, NEUTRAL, image)?;
        group.extend(&entry[..12]);
        group.extend(number.to_le_bytes());
    }
    Ok(group)
}

/// La version, telle que la montrent les propriétés du fichier et le gestionnaire des tâches.
fn version() -> Result<Vec<u8>, Box<dyn Error>> {
    let number = |name: &str| -> Result<u32, Box<dyn Error>> { Ok(std::env::var(name)?.parse()?) };
    let (major, minor, patch) = (
        number("CARGO_PKG_VERSION_MAJOR")?,
        number("CARGO_PKG_VERSION_MINOR")?,
        number("CARGO_PKG_VERSION_PATCH")?,
    );
    let text = std::env::var("CARGO_PKG_VERSION")?;
    let high = (major << 16) | minor;
    let low = patch << 16;
    // VS_FIXEDFILEINFO : sa marque, sa propre version, celles du fichier et du produit, aucun drapeau, Windows 32 ou 64 bits, un programme.
    let fixed = [
        0xfeef_04bd,
        0x0001_0000,
        high,
        low,
        high,
        low,
        0x3f,
        0,
        0x0004_0004,
        1,
        0,
        0,
        0,
    ];
    let fixed: Vec<u8> = fixed.into_iter().flat_map(u32::to_le_bytes).collect();
    let texts = [
        ("FileDescription", "kyfTopo"),
        ("FileVersion", &text),
        ("InternalName", "kyftopo"),
        ("LegalCopyright", "Copyright (c) 2026 KyllianFF. Licence MIT."),
        ("OriginalFilename", "kyftopo.exe"),
        ("ProductName", "kyfTopo"),
        ("ProductVersion", &text),
    ];
    let texts = texts
        .into_iter()
        .map(|(name, value)| {
            let value = utf16(value);
            block(name, value.len() / 2, true, &value, &[])
        })
        .collect::<Result<Vec<_>, _>>()?;
    // 040c : français ; 04b0 : Unicode.
    let table = block("040c04b0", 0, true, &[], &texts)?;
    let strings = block("StringFileInfo", 0, true, &[], &[table])?;
    let language = block("Translation", 4, false, &[0x0c, 0x04, 0xb0, 0x04], &[])?;
    let languages = block("VarFileInfo", 0, true, &[], &[language])?;
    block(
        "VS_VERSION_INFO",
        fixed.len(),
        false,
        &fixed,
        &[strings, languages],
    )
}

/// Un bloc de la version : sa taille, celle de sa valeur, son genre, son nom, sa valeur, puis ceux qu'il contient. Chaque partie commence sur
/// un multiple de quatre octets.
fn block(
    name: &str,
    length: usize,
    is_text: bool,
    value: &[u8],
    inside: &[Vec<u8>],
) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut all = vec![0, 0];
    all.extend(u16::try_from(length)?.to_le_bytes());
    all.extend(u16::from(is_text).to_le_bytes());
    all.extend(utf16(name));
    for part in std::iter::once(value).chain(inside.iter().map(Vec::as_slice)) {
        if !part.is_empty() {
            all.resize(all.len().next_multiple_of(4), 0);
            all.extend(part);
        }
    }
    let size = u16::try_from(all.len())?.to_le_bytes();
    all[..2].copy_from_slice(&size);
    Ok(all)
}

/// Le texte en UTF-16, et le zéro qui le finit.
fn utf16(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

/// Aucun droit de plus que celui qui le lance ; écrit pour Windows 10 et 11 ; net sur chaque écran, comme winit le demande ensuite.
const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </windowsSettings>
  </application>
</assembly>
"#;
