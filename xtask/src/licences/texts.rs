//! Les textes de licence que joint un paquet, reconnus à ce qu'ils disent et non au nom de leur fichier.

use std::error::Error;
use std::fs;
use std::path::Path;

/// Un texte, tel qu'il s'écrit.
#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    /// Le nom de son fichier.
    pub name: String,
    /// Entier. Seuls les blancs en fin de ligne et les lignes vides du début et de la fin sont partis.
    pub body: String,
    /// Vrai pour un fichier NOTICE : il se joint toujours.
    pub is_notice: bool,
    licences: Vec<&'static str>,
}

impl Text {
    pub fn new(name: &str, text: &str) -> Self {
        let body = tidy(text);
        Self {
            name: name.to_owned(),
            is_notice: name.to_lowercase().starts_with("notice"),
            licences: recognized(&body),
            body,
        }
    }

    /// Vrai si c'est le texte de cette licence.
    pub fn holds(&self, licence: &str) -> bool {
        self.licences.contains(&licence)
    }

    /// Deux textes qui ne diffèrent que par leurs blancs sont le même.
    pub fn key(&self) -> String {
        flat(&self.body)
    }

    /// Les lignes qui disent à qui sont les droits.
    pub fn rights(&self) -> Vec<String> {
        let lines = self.body.lines().map(str::trim).filter(|line| {
            let rest = line.strip_prefix("Copyright").unwrap_or_default();
            // « Copyright [yyyy] [name] » est un modèle à remplir, pas un avis.
            (rest.starts_with(" (c)")
                || rest.starts_with(" ©")
                || rest.chars().any(|one| one.is_ascii_digit()))
                && !rest.contains(['[', '{'])
        });
        lines.map(str::to_owned).collect()
    }
}

/// Un texte avec des fins de ligne simples, sans blancs en fin de ligne.
pub fn tidy(text: &str) -> String {
    let text = text.trim_start_matches('\u{feff}').replace(['\r', '\u{c}'], "");
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    lines.join("\n").trim_matches('\n').to_owned()
}

fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Les licences dont c'est le texte. Un fichier qui ne fait qu'y renvoyer n'en a aucune.
fn recognized(text: &str) -> Vec<&'static str> {
    let text = flat(text).to_lowercase();
    let has = |part: &str| text.contains(part);
    let is_bsd = has("redistribution and use in source and binary forms");
    let is_named = has("endorse or promote products");
    let all = [
        (
            "MIT",
            has(
                "permission is hereby granted, free of charge, to any person obtaining a copy of this software and",
            ) && has("the above copyright notice and this permission notice"),
        ),
        (
            "Apache-2.0",
            has("apache license version 2.0, january 2004") && has("9. accepting warranty"),
        ),
        ("BSD-2-Clause", is_bsd && !is_named),
        ("BSD-3-Clause", is_bsd && is_named),
        (
            "ISC",
            has("permission to use, copy, modify, and") && has("provided that the above copyright notice"),
        ),
        (
            "Zlib",
            has("this software is provided 'as-is', without any express or implied")
                && has("altered source versions"),
        ),
        (
            "BSL-1.0",
            has("boost software license - version 1.0") && has("permission is hereby granted"),
        ),
        (
            "Unicode-3.0",
            has("unicode license v3") && has("permission is hereby granted"),
        ),
        (
            "LLVM-exception",
            has("llvm exceptions to the apache 2.0 license") && has("as an exception"),
        ),
    ];
    all.into_iter()
        .filter_map(|(licence, is_it)| is_it.then_some(licence))
        .collect()
}

/// Les textes d'un paquet : à sa racine, et à côté du code repris d'ailleurs. Toujours dans le même ordre.
pub fn inside(folder: &Path) -> Result<Vec<Text>, Box<dyn Error>> {
    let mut all = Vec::new();
    let mut add = |path: &Path, name: &str| -> Result<(), Box<dyn Error>> {
        let text = String::from_utf8(fs::read(path)?).map_err(|_| format!("{name} n'est pas en UTF-8"))?;
        all.push(Text::new(name, &text));
        Ok(())
    };
    for (path, name) in entries(folder)? {
        if path.is_file() && is_licence(&name) {
            add(&path, &name)?;
        }
    }
    walk(&folder.join("src"), &mut |path, name| {
        if is_licence(name) && !name.ends_with(".rs") {
            add(path, name)?;
        }
        Ok(())
    })?;
    Ok(all)
}

/// Vrai si une source de ce paquet contient ces mots.
pub fn mentions(folder: &Path, words: &str) -> Result<bool, Box<dyn Error>> {
    let mut is_there = false;
    walk(&folder.join("src"), &mut |path, name| {
        if !is_there && name.ends_with(".rs") {
            is_there = String::from_utf8_lossy(&fs::read(path)?).contains(words);
        }
        Ok(())
    })?;
    Ok(is_there)
}

type Act<'a> = dyn FnMut(&Path, &str) -> Result<(), Box<dyn Error>> + 'a;

fn walk(folder: &Path, act: &mut Act<'_>) -> Result<(), Box<dyn Error>> {
    if !folder.is_dir() {
        return Ok(());
    }
    for (path, name) in entries(folder)? {
        if path.is_dir() {
            walk(&path, act)?;
        } else {
            act(&path, &name)?;
        }
    }
    Ok(())
}

/// Ce que contient un dossier, rangé par nom : le système ne promet aucun ordre.
fn entries(folder: &Path) -> Result<Vec<(std::path::PathBuf, String)>, Box<dyn Error>> {
    let mut all = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        all.push((entry.path(), entry.file_name().to_string_lossy().into_owned()));
    }
    all.sort_by(|left, right| left.1.cmp(&right.1));
    Ok(all)
}

fn is_licence(name: &str) -> bool {
    let name = name.to_lowercase();
    ["licen", "copying", "copyright", "notice"]
        .iter()
        .any(|part| name.contains(part))
}
