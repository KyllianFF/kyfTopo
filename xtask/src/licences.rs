//! Les avis de licence de tout ce que le programme Windows contient, dans `docs/AVIS-DE-LICENCE.txt` (`docs/adr/0021-avis-de-licence.md`).
//!
//! Rien n'est deviné : un texte vient du paquet lui-même, ou de `docs/licences/` pour les paquets que nomme [`BY_HAND`]. Sinon, la tâche
//! échoue et le dit.

mod expression;
mod rust_std;
mod texts;

use crate::images::root;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use texts::{Text, tidy};

/// Le fichier écrit, depuis la racine du dépôt.
const NOTICES: &str = "docs/AVIS-DE-LICENCE.txt";
/// Les textes ajoutés à la main.
const OWN_TEXTS: &str = "docs/licences";
/// Les programmes : kyfTopo, puis l'installateur et le désinstallateur. Et le système pour lequel ils sont distribués.
const PROGRAMS: [&str; 2] = ["kyf_desktop", "kyf_setup"];
const TARGET: &str = "x86_64-pc-windows-msvc";

/// Les paquets publiés sans le texte de leur licence, et celle que l'on retient. Son texte est le même pour tous, sans nom à remplir. Celui
/// de MIT en a un : il ne se devine pas.
const BY_HAND: &[(&str, &str)] = &[
    ("accesskit", "Apache-2.0"),
    ("accesskit_consumer", "Apache-2.0"),
    ("accesskit_windows", "Apache-2.0"),
    ("accesskit_winit", "Apache-2.0"),
    ("clipboard-win", "BSL-1.0"),
    ("ecolor", "Apache-2.0"),
    ("eframe", "Apache-2.0"),
    ("egui", "Apache-2.0"),
    ("egui-wgpu", "Apache-2.0"),
    ("egui-winit", "Apache-2.0"),
    ("emath", "Apache-2.0"),
    ("epaint", "Apache-2.0"),
    ("profiling", "Apache-2.0"),
];

/// Ce que citent des sources sans que leur paquet le joigne : la mention, ce que c'est, la licence et son texte.
const MENTIONS: &[(&str, &str, &str, &str)] = &[(
    "LICENSE.chromium",
    "des parties viennent de Chromium",
    "BSD-3-Clause",
    "Chromium.txt",
)];

/// Ce que le dépôt joint au programme : ce que c'est, la licence, son texte, et les fichiers qu'il couvre. Tout fichier de ces dossiers y
/// est, sinon la tâche échoue.
type Joined = (&'static str, &'static str, &'static str, &'static [&'static str]);
const JOINED: &[Joined] = &[
    (
        "Police Atkinson Hyperlegible Next",
        "OFL-1.1",
        "assets/fonts/OFL-AtkinsonHyperlegibleNext.txt",
        &[
            "assets/fonts/AtkinsonHyperlegibleNext-Regular.ttf",
            "assets/fonts/AtkinsonHyperlegibleNext-SemiBold.ttf",
        ],
    ),
    (
        "Police Atkinson Hyperlegible Mono",
        "OFL-1.1",
        "assets/fonts/OFL-AtkinsonHyperlegibleMono.txt",
        &["assets/fonts/AtkinsonHyperlegibleMono-Regular.ttf"],
    ),
    (
        "Icônes au trait, en partie d'après Lucide et Feather",
        "ISC AND MIT",
        "assets/icons/ISC-Lucide.txt",
        // Leurs tracés sont dans le code, pas dans ce dossier.
        &[],
    ),
];
const JOINED_FOLDERS: [&str; 2] = ["assets/fonts", "assets/icons"];

type Fault = Box<dyn Error>;

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
    workspace_root: PathBuf,
}

/// Un paquet, tel que le décrit cargo.
#[derive(Clone, Deserialize)]
struct Package {
    name: String,
    version: String,
    license: Option<String>,
    authors: Vec<String>,
    /// Absent pour un paquet pris dans un dossier : ceux du projet, ou un autre que l'on y aurait recopié.
    source: Option<String>,
    manifest_path: PathBuf,
}

/// Ce que l'on écrit d'un paquet.
#[derive(Debug, PartialEq)]
struct Notice {
    name: String,
    /// Les licences retenues, puis ce que le paquet annonce.
    licences: String,
    declared: String,
    authors: Vec<String>,
    texts: Vec<Text>,
    /// Ce qui est à savoir de plus.
    remarks: Vec<String>,
}

/// Écrit le fichier, ou contrôle qu'il est à jour.
pub fn run(option: Option<String>) -> Result<(), Fault> {
    let checks = match option.as_deref() {
        None => false,
        Some("--verifier") => true,
        Some(other) => return Err(format!("« {other} » : seulement --verifier, ou rien").into()),
    };
    let (text, count) = all()?;
    let path = root().join(NOTICES);
    if !checks {
        fs::write(path, text)?;
        println!("{NOTICES} : {count} paquets.");
        return Ok(());
    }
    // Un dépôt copié avec des fins de ligne de Windows dit la même chose.
    let found = fs::read_to_string(path).unwrap_or_default().replace("\r\n", "\n");
    if found != text {
        return Err(format!("{NOTICES} n'est plus à jour. Le refaire : cargo xtask licences").into());
    }
    println!("{NOTICES} est à jour : {count} paquets.");
    Ok(())
}

/// Le fichier entier, et le nombre de paquets.
fn all() -> Result<(String, usize), Fault> {
    let packages = packages()?;
    let (packages, mut faults) = notices(&packages, BY_HAND);
    let joined = joined(&root()).map_err(|error| faults.push(error.to_string()));
    let rust = rust_std::notices().map_err(|error| faults.push(error.to_string()));
    let (true, Ok(joined), Ok(rust)) = (faults.is_empty(), joined, rust) else {
        return Err(format!("Avis de licence :\n  {}", faults.join("\n  ")).into());
    };
    let count = packages.len();
    let text = render(&[
        ("Polices et icônes", joined),
        ("Bibliothèque standard de Rust", rust),
        ("Paquets", packages),
    ]);
    if let Some(private) = private(&text) {
        return Err(format!("Avis de licence : {private} s'y trouve").into());
    }
    Ok((text, count))
}

fn output(program: &str, arguments: &[&str]) -> Result<String, Fault> {
    let program = match std::env::var_os("CARGO") {
        Some(cargo) if program == "cargo" => cargo,
        _ => program.into(),
    };
    let output = Command::new(program)
        .args(arguments)
        .current_dir(root())
        .output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into());
    }
    Ok(String::from_utf8(output.stdout)?)
}

/// Les paquets du programme, sans ceux du projet, dans l'ordre de leur nom.
///
/// `cargo tree` dit lesquels : `cargo metadata` y mêle ceux des essais et leurs options. Il dit, lui, où ils sont.
fn packages() -> Result<Vec<Package>, Fault> {
    let tree = output(
        "cargo",
        &[
            "tree",
            "--offline",
            "--locked",
            "--package",
            PROGRAMS[0],
            "--package",
            PROGRAMS[1],
            "--edges",
            "normal",
            "--target",
            TARGET,
            "--prefix",
            "none",
            "--format",
            "{p}",
        ],
    )?;
    let metadata = output(
        "cargo",
        &[
            "metadata",
            "--offline",
            "--locked",
            "--filter-platform",
            TARGET,
            "--format-version",
            "1",
        ],
    )?;
    let metadata: Metadata = serde_json::from_str(&metadata)?;
    let mut known: BTreeMap<(String, String), Package> = BTreeMap::new();
    for package in metadata.packages {
        known.insert((package.name.clone(), package.version.clone()), package);
    }
    let mut all = Vec::new();
    for (name, version) in compiled(&tree) {
        let package = known.remove(&(name.clone(), version.clone()));
        let package = package.ok_or_else(|| format!("{name} {version} : inconnu de cargo metadata"))?;
        if !is_ours(&package, &metadata.workspace_root) {
            all.push(package);
        }
    }
    Ok(all)
}

/// Vrai pour un crate du projet. Un paquet sans source rangé ailleurs, recopié ou remplacé par `[patch]`, est celui d'un autre.
fn is_ours(package: &Package, root: &Path) -> bool {
    package.source.is_none() && package.manifest_path.starts_with(root.join("crates"))
}

/// Le nom et la version de chaque ligne de `cargo tree`, une seule fois.
fn compiled(tree: &str) -> BTreeSet<(String, String)> {
    let lines = tree.lines().filter_map(|line| {
        let mut words = line.split_whitespace();
        let (name, version) = (words.next()?, words.next()?);
        Some((name.to_owned(), version.trim_start_matches('v').to_owned()))
    });
    lines.collect()
}

/// L'avis de chaque paquet, et tout ce qui manque.
fn notices(packages: &[Package], by_hand: &[(&str, &str)]) -> (Vec<Notice>, Vec<String>) {
    let (mut all, mut faults) = (Vec::new(), Vec::new());
    let mut unused: BTreeSet<&str> = by_hand.iter().map(|(name, _)| *name).collect();
    for package in packages {
        let hand = by_hand.iter().find(|(name, _)| *name == package.name);
        match notice(package, hand.map(|(_, licence)| *licence)) {
            Ok((notice, is_by_hand)) => {
                if is_by_hand {
                    unused.remove(&*package.name);
                }
                all.push(notice);
            }
            Err(error) => {
                unused.remove(&*package.name);
                faults.push(format!("{} {} : {error}", package.name, package.version));
            }
        }
    }
    // Un paquet parti, ou qui joint enfin son texte : ce que l'on a écrit à la main ne sert plus.
    faults.extend(
        unused
            .iter()
            .map(|name| format!("{name} : à retirer de BY_HAND, il n'en a plus besoin")),
    );
    (all, faults)
}

/// L'avis d'un paquet, et s'il a fallu le texte ajouté à la main.
fn notice(package: &Package, hand: Option<&str>) -> Result<(Notice, bool), Fault> {
    let declared = package.license.as_deref().ok_or("aucune licence annoncée")?;
    let folder = package.manifest_path.parent().ok_or("sans dossier")?;
    let found = texts::inside(folder)?;
    let mut remarks = Vec::new();
    let chosen = expression::choose(declared, &|licence| found.iter().any(|text| text.holds(licence)));
    let is_by_hand = chosen.is_none() && hand.is_some();
    let (licences, mut kept) = match (chosen, hand) {
        (Some(chosen), _) => {
            let kept = found
                .iter()
                .filter(|text| text.is_notice || chosen.iter().any(|licence| text.holds(licence)));
            let kept: Vec<Text> = kept.cloned().collect();
            (chosen, kept)
        }
        (None, Some(hand)) => {
            if expression::choose(declared, &|licence| licence == hand).is_none() {
                return Err(format!("{hand} n'est pas un choix de « {declared} »").into());
            }
            remarks.push(
                "son paquet ne joint pas le texte : c'est celui de la licence, sans changement".to_owned(),
            );
            (
                vec![hand.to_owned()],
                vec![own_text(&format!("{hand}.txt"), hand)?],
            )
        }
        (None, None) => return Err(format!("aucun texte pour « {declared} »").into()),
    };
    let mut licences = licences.join(" AND ");
    for (mention, what, licence, file) in MENTIONS {
        if texts::mentions(folder, mention)? && !found.iter().any(|text| text.name == *mention) {
            remarks.push((*what).to_owned());
            licences = format!("{licences} AND {licence}");
            kept.push(own_text(file, licence)?);
        }
    }
    let notice = Notice {
        name: format!("{} {}", package.name, package.version),
        licences,
        declared: declared.to_owned(),
        authors: authors(&package.authors, &kept),
        texts: kept,
        remarks,
    };
    Ok((notice, is_by_hand))
}

/// Les noms, sans les adresses. Un paquet qui n'en dit pas : les droits que son texte annonce.
fn authors(named: &[String], texts: &[Text]) -> Vec<String> {
    let names = named
        .iter()
        .map(|one| one.split('<').next().unwrap_or_default().trim());
    let names: Vec<String> = names.filter(|one| !one.is_empty()).map(str::to_owned).collect();
    if !names.is_empty() {
        return names;
    }
    let mut rights = Vec::new();
    for line in texts.iter().flat_map(Text::rights) {
        if !rights.contains(&line) {
            rights.push(line);
        }
    }
    rights
}

fn own_text(file: &str, licence: &str) -> Result<Text, Fault> {
    let text = fs::read_to_string(root().join(OWN_TEXTS).join(file))
        .map_err(|error| format!("{OWN_TEXTS}/{file} : {error}"))?;
    let text = Text::new(file, &text);
    if !text.holds(licence) {
        return Err(format!("{OWN_TEXTS}/{file} n'est pas le texte de {licence}").into());
    }
    Ok(text)
}

/// Les polices et les icônes du dépôt.
fn joined(root: &Path) -> Result<Vec<Notice>, Fault> {
    let mut left: BTreeSet<String> = BTreeSet::new();
    for folder in JOINED_FOLDERS {
        for entry in fs::read_dir(root.join(folder))? {
            let name = entry?.file_name().to_string_lossy().into_owned();
            left.insert(format!("{folder}/{name}"));
        }
    }
    let mut all = Vec::new();
    for (what, licence, file, covered) in JOINED {
        for file in covered.iter().chain([file]) {
            if !left.remove(*file) {
                return Err(format!("{file} : absent, à retirer de JOINED").into());
            }
        }
        let text = fs::read_to_string(root.join(file)).map_err(|error| format!("{file} : {error}"))?;
        let texts = vec![Text::new(file, &text)];
        all.push(Notice {
            name: (*what).to_owned(),
            licences: (*licence).to_owned(),
            declared: (*licence).to_owned(),
            authors: authors(&[], &texts),
            texts,
            remarks: Vec::new(),
        });
    }
    match left.first() {
        Some(file) => Err(format!("{file} : sans licence, à ajouter à JOINED").into()),
        None => Ok(all),
    }
}

/// Le fichier : chaque paquet, puis chaque texte une seule fois.
fn render(parts: &[(&str, Vec<Notice>)]) -> String {
    let mut out = String::from(
        "AVIS DE LICENCE\n\n\
         kyfTopo est sous licence MIT : voir le fichier LICENSE. Ses programmes pour Windows contiennent aussi ce qui suit, chaque partie sous sa\n\
         propre licence. Quand plusieurs licences sont au choix, celle qui est retenue vient d'abord.\n\n\
         Ce fichier est écrit par « cargo xtask licences ». Ne pas le corriger à la main.\n",
    );
    // Chaque texte, sous sa forme sans blancs, avec ceux qui l'emploient.
    let mut order: Vec<(&Text, Vec<&str>)> = Vec::new();
    let mut ranks: BTreeMap<String, usize> = BTreeMap::new();
    for (title, notices) in parts {
        let _ = write!(out, "\n\n{}\n{title}\n{}\n", "=".repeat(80), "=".repeat(80));
        for notice in notices {
            let mut numbers = Vec::new();
            for text in &notice.texts {
                let rank = *ranks.entry(text.key()).or_insert(order.len());
                if rank == order.len() {
                    order.push((text, Vec::new()));
                }
                if order[rank].1.last() != Some(&&*notice.name) {
                    order[rank].1.push(&notice.name);
                }
                let number = (rank + 1).to_string();
                if !numbers.contains(&number) {
                    numbers.push(number);
                }
            }
            let _ = write!(out, "\n{}\n  Licence : {}", notice.name, notice.licences);
            if notice.declared != notice.licences {
                let _ = write!(out, " (annoncée : {})", notice.declared);
            }
            if !notice.authors.is_empty() {
                let _ = write!(out, "\n  Auteurs et droits : {}", notice.authors.join(", "));
            }
            for remark in &notice.remarks {
                let _ = write!(out, "\n  Remarque : {remark}");
            }
            let word = if numbers.len() > 1 { "Textes" } else { "Texte" };
            let _ = writeln!(out, "\n  {word} : {}", numbers.join(", "));
        }
    }
    let _ = write!(out, "\n\n{}\nTextes\n{}\n", "=".repeat(80), "=".repeat(80));
    for (rank, (text, users)) in order.iter().enumerate() {
        let _ = write!(
            out,
            "\n{}\nTexte {}, pour : {}\n{}\n\n{}\n",
            "-".repeat(80),
            rank + 1,
            users.join(", "),
            "-".repeat(80),
            text.body
        );
    }
    tidy(&out) + "\n"
}

/// Ce qui vient de ce poste ou du compte, s'il y en a : le fichier est public.
fn private(text: &str) -> Option<&'static str> {
    let slashed = text.replace('\\', "/").to_lowercase();
    let has = |part: &str| slashed.contains(&part.replace('\\', "/").to_lowercase());
    let homes = ["USERPROFILE", "HOME", "CARGO_HOME"].map(|name| std::env::var(name).unwrap_or_default());
    if homes.iter().any(|home| home.len() > 3 && has(home)) || has(":/users/") || has("/home/") {
        return Some("un chemin de ce poste");
    }
    let mut parts = env!("CARGO_PKG_REPOSITORY").rsplit('/');
    let owner = parts.nth(1).unwrap_or_default();
    (!owner.is_empty() && has(owner)).then_some("le nom du compte")
}

#[cfg(test)]
mod tests;
