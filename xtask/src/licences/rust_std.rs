//! La bibliothèque standard de Rust : elle est dans le programme, mais cargo ne la nomme pas. Rust livre ses avis avec le compilateur, pour
//! tous les systèmes et ses propres essais ; on n'en garde que ce qui va dans un programme Windows.

use super::texts::Text;
use super::{Fault, Notice, expression, output};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

/// Les paquets que la bibliothèque standard contient pour Windows, parmi tous ceux du fichier.
const LINKED: [&str; 5] = ["cfg-if", "hashbrown", "libm", "rustc-demangle", "windows-link"];

/// Ses avis, et ceux des paquets qu'elle contient.
pub fn notices() -> Result<Vec<Notice>, Fault> {
    let version = output("rustc", &["--version"])?;
    let version = version
        .split_whitespace()
        .nth(1)
        .ok_or("rustc ne dit pas sa version")?
        .to_owned();
    let root = output("rustc", &["--print", "sysroot"])?;
    let folder = Path::new(root.trim()).join("share/doc/rust");
    let page = fs::read_to_string(folder.join("COPYRIGHT-library.html")).map_err(|error| {
        format!("Rust {version} n'a pas ses avis de licence (COPYRIGHT-library.html) : {error}")
    })?;
    let own = |licence: &str| {
        let text = fs::read_to_string(folder.join("licenses").join(format!("{licence}.txt"))).ok()?;
        Some(Text::new(licence, &text)).filter(|text| text.holds(licence))
    };
    read(&page, &version, &own)
}

/// `own` : le texte d'une licence, tel que Rust le livre.
pub fn read(page: &str, version: &str, own: &dyn Fn(&str) -> Option<Text>) -> Result<Vec<Notice>, Fault> {
    let odd = || format!("Rust {version} : COPYRIGHT-library.html a changé de forme, à relire");
    let (tree, packages) = page
        .split_once("<h2 id=\"out-of-tree-dependencies\">")
        .ok_or_else(odd)?;
    let (_, tree) = tree.split_once("<h2 id=\"in-tree-files\">").ok_or_else(odd)?;
    let declared: BTreeSet<String> = fields(tree, "License")?.into_iter().collect();
    let (mut rights, mut texts) = (Vec::new(), Vec::new());
    for right in fields(tree, "Copyright")? {
        if !rights.contains(&right) {
            rights.push(right);
        }
    }
    let mut kept = Vec::new();
    for expression in &declared {
        let chosen = expression::choose(expression, &|licence| own(licence).is_some())
            .ok_or_else(|| format!("Rust {version} : aucun texte pour « {expression} »"))?;
        for licence in chosen {
            if !kept.contains(&licence) {
                texts.extend(own(&licence));
                kept.push(licence);
            }
        }
    }
    if rights.is_empty() || kept.is_empty() {
        return Err(odd().into());
    }
    let mut all = vec![Notice {
        name: format!("Bibliothèque standard de Rust {version}"),
        licences: kept.join(" AND "),
        declared: kept.join(" AND "),
        authors: rights,
        texts,
        remarks: vec![
            "Rust livre les textes sans nom : les droits sont ceux de la ligne du dessus, pour tous les systèmes".to_owned(),
        ],
    }];
    let mut missing: BTreeSet<&str> = LINKED.into_iter().collect();
    for part in packages.split("<h3>").skip(1) {
        let (title, part) = part.split_once("</h3>").ok_or_else(odd)?;
        let title = title.trim_start_matches(|one: char| !one.is_ascii_alphanumeric());
        let (name, number) = title.rsplit_once('-').ok_or_else(odd)?;
        if !LINKED.contains(&name) {
            continue;
        }
        missing.remove(name);
        let declared = fields(part, "License")?.into_iter().next().ok_or_else(odd)?;
        let found = files(part)?;
        let chosen = expression::choose(&declared, &|licence| found.iter().any(|text| text.holds(licence)));
        let chosen = chosen.ok_or_else(|| format!("{title} : aucun texte pour « {declared} »"))?;
        let mut texts = found;
        texts.retain(|text| text.is_notice || chosen.iter().any(|licence| text.holds(licence)));
        let named: Vec<String> = fields(part, "Authors")?
            .iter()
            .flat_map(|line| line.split(", ").map(str::to_owned))
            .collect();
        all.push(Notice {
            name: format!("{name} {number}, dans la bibliothèque standard"),
            licences: chosen.join(" AND "),
            declared,
            authors: super::authors(&named, &texts),
            texts,
            remarks: Vec::new(),
        });
    }
    match missing.first() {
        Some(name) => {
            Err(format!("Rust {version} : {name} n'est plus dans ses avis, LINKED est à revoir").into())
        }
        None => Ok(all),
    }
}

/// Les valeurs de ce champ, dans l'ordre.
fn fields(part: &str, name: &str) -> Result<Vec<String>, Fault> {
    let start = format!("<b>{name}:</b>");
    let values = part.split(&start).skip(1);
    values
        .map(|value| plain(value.split("</p>").next().unwrap_or_default()))
        .collect()
}

/// Les fichiers que joint un paquet.
fn files(part: &str) -> Result<Vec<Text>, Fault> {
    let mut all = Vec::new();
    for file in part.split("<summary><code>").skip(1) {
        let (name, rest) = file.split_once("</code>").ok_or("fichier sans nom")?;
        let (_, rest) = rest.split_once("<pre>").ok_or("fichier sans texte")?;
        let (text, _) = rest.split_once("</pre>").ok_or("texte sans fin")?;
        all.push(Text::new(name, &plain(text)?));
    }
    Ok(all)
}

/// Le texte d'un morceau de page. Un signe inconnu se dit : rien ne s'écrit de travers.
fn plain(part: &str) -> Result<String, Fault> {
    let mut out = String::new();
    let mut pieces = part.split('&');
    out += pieces.next().unwrap_or_default();
    for piece in pieces {
        let (sign, rest) = piece
            .split_once(';')
            .ok_or("signe « & » seul dans la page de Rust")?;
        out.push(match sign {
            "#34" | "quot" => '"',
            "#38" | "amp" => '&',
            "#39" => '\'',
            "#60" | "lt" => '<',
            "#62" | "gt" => '>',
            _ => return Err(format!("signe « &{sign}; » inconnu dans la page de Rust").into()),
        });
        out += rest;
    }
    Ok(out.trim_matches([' ', '\n']).to_owned())
}
