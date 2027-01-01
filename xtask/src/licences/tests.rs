use super::expression::choose;
use super::*;

const MIT: &str = "MIT License\n\nCopyright (c) 2020 Ada Exemple\n\nPermission is hereby granted, free of charge, to any person obtaining a \
                   copy of this software and associated files.\nThe above copyright notice and this permission notice shall be included.\n";

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("kyftopo-licences-{}-{name}", std::process::id()));
    fs::create_dir_all(folder.join("src")).unwrap();
    folder
}

fn package(folder: &Path, name: &str, license: &str) -> Package {
    Package {
        name: name.to_owned(),
        version: "1.0.0".to_owned(),
        license: Some(license.to_owned()),
        authors: vec!["Ada Exemple <ada@example.org>".to_owned()],
        source: Some("registry".to_owned()),
        manifest_path: folder.join("Cargo.toml"),
    }
}

fn apache() -> String {
    fs::read_to_string(root().join(OWN_TEXTS).join("Apache-2.0.txt")).unwrap()
}

#[test]
fn le_choix_prefere_mit_et_garde_ce_qui_va_ensemble() {
    let all = |_: &str| true;
    for (declared, expected) in [
        ("MIT OR Apache-2.0", "MIT"),
        ("Apache-2.0/MIT", "MIT"),
        ("0BSD OR MIT OR Apache-2.0", "MIT"),
        ("BSD-3-Clause OR Apache-2.0", "BSD-3-Clause"),
        ("Apache-2.0 OR GPL-2.0-only", "Apache-2.0"),
        ("Apache-2.0 AND MIT", "Apache-2.0 MIT"),
        ("(MIT OR Apache-2.0) AND Unicode-3.0", "MIT Unicode-3.0"),
        ("MIT OR Apache-2.0 AND Unicode-3.0", "MIT"),
        ("Apache-2.0 WITH LLVM-exception", "Apache-2.0 LLVM-exception"),
    ] {
        assert_eq!(choose(declared, &all).unwrap().join(" "), expected, "{declared}");
    }
    for unknown in [
        "GPL-3.0-only",
        "MIT AND GPL-3.0-only",
        "",
        "MIT OR",
        "(MIT",
        "MIT Apache-2.0",
    ] {
        assert_eq!(choose(unknown, &all), None, "{unknown}");
    }
    // Sans le texte de MIT, celui d'Apache-2.0 ; sans aucun, rien.
    let only = choose("MIT OR Apache-2.0", &|licence| licence == "Apache-2.0");
    assert_eq!(only.unwrap(), ["Apache-2.0"]);
    assert_eq!(choose("MIT OR Apache-2.0", &|_| false), None);
}

/// Un fichier se reconnaît à son contenu : un simple renvoi n'est pas un texte.
#[test]
fn un_renvoi_n_est_pas_une_licence() {
    assert!(Text::new("LICENSE", MIT).holds("MIT"));
    for other in ["MIT OR Apache-2.0", "See LICENSE-MIT.", ""] {
        assert!(!Text::new("LICENSE-MIT", other).holds("MIT"));
    }
    let apache = Text::new("x", &apache());
    assert!(apache.holds("Apache-2.0") && !apache.holds("MIT"));
    assert_eq!(Text::new("x", MIT).rights(), ["Copyright (c) 2020 Ada Exemple"]);
}

#[test]
fn un_paquet_sans_texte_arrete_tout() {
    let empty = folder("vide");
    let bare = package(&empty, "nu", "MIT OR Apache-2.0");
    let (all, faults) = notices(std::slice::from_ref(&bare), &[]);
    assert!(all.is_empty());
    assert_eq!(faults, ["nu 1.0.0 : aucun texte pour « MIT OR Apache-2.0 »"]);

    // Nommé dans la table, il prend le texte ajouté à la main, et le dit.
    let (all, faults) = notices(std::slice::from_ref(&bare), &[("nu", "Apache-2.0")]);
    assert_eq!(faults, [""; 0]);
    assert_eq!((&*all[0].licences, all[0].remarks.len()), ("Apache-2.0", 1));
    assert_eq!(all[0].authors, ["Ada Exemple"]);

    // La table ne choisit pas une licence que le paquet n'offre pas, et ne garde rien d'inutile.
    let (_, faults) = notices(std::slice::from_ref(&bare), &[("nu", "BSL-1.0")]);
    assert_eq!(faults.len(), 1);
    fs::write(empty.join("LICENSE-MIT"), MIT).unwrap();
    let (all, faults) = notices(std::slice::from_ref(&bare), &[("nu", "Apache-2.0")]);
    assert_eq!(all[0].licences, "MIT");
    assert!(faults[0].contains("à retirer"), "{faults:?}");
    let (_, faults) = notices(&[], &[("parti", "Apache-2.0")]);
    assert_eq!(faults.len(), 1);
    fs::remove_dir_all(empty).unwrap();
}

/// Des sources citent un texte que leur paquet ne joint pas.
#[test]
fn une_source_reprise_d_ailleurs_apporte_sa_licence() {
    let place = folder("repris");
    fs::write(place.join("LICENSE"), MIT).unwrap();
    fs::write(
        place.join("src").join("lib.rs"),
        "// found in the LICENSE.chromium file.\n",
    )
    .unwrap();
    fs::create_dir_all(place.join("src/spin")).unwrap();
    let other = MIT.replace("Ada", "Léo");
    fs::write(place.join("src/spin/LICENSE"), &other).unwrap();
    let (notice, _) = notice(&package(&place, "x", "MIT"), None).unwrap();
    assert_eq!(notice.licences, "MIT AND BSD-3-Clause");
    let names: Vec<&str> = notice.texts.iter().map(|text| &*text.name).collect();
    assert_eq!(names, ["LICENSE", "LICENSE", "Chromium.txt"]);
    fs::remove_dir_all(place).unwrap();
}

/// Deux textes pareils aux blancs près ne s'écrivent qu'une fois, et rien ne dépend de la machine.
#[test]
fn les_textes_pareils_se_groupent() {
    let one = |name: &str, text: &str| Notice {
        name: name.to_owned(),
        licences: "MIT".to_owned(),
        declared: "MIT".to_owned(),
        authors: Vec::new(),
        texts: vec![Text::new("LICENSE", text)],
        remarks: Vec::new(),
    };
    let parts = || {
        let windows = MIT.replace('\n', "  \r\n");
        vec![(
            "Paquets",
            vec![
                one("a", MIT),
                one("b", &windows),
                one("c", &MIT.replace("2020", "2021")),
            ],
        )]
    };
    let text = render(&parts());
    assert_eq!(text, render(&parts()));
    assert!(text.contains("Texte 1, pour : a, b\n") && text.contains("Texte 2, pour : c\n"));
    assert!(!text.contains("Texte 3") && !text.contains('\r') && !text.contains(" \n"));
}

/// La page de Rust, réduite à sa forme.
#[test]
fn la_page_de_rust_se_lit_ou_se_refuse() {
    let package = |name: &str| {
        format!(
            "<h3>📦 {name}-1.0.0</h3><p><b>Authors:</b> Ada &#60;a@b.c&#62;, Léo</p><p><b>License:</b> MIT OR Apache-2.0</p>\
             <summary><code>LICENSE-MIT</code></summary><pre>\n{MIT}</pre>"
        )
    };
    let page = |names: &[&str]| {
        let all: String = names.iter().map(|name| package(name)).collect();
        format!(
            "<h2 id=\"in-tree-files\"><p><b>License:</b> Apache-2.0 OR MIT</p><p><b>Copyright:</b> The Rust Project</p>\
             <h2 id=\"out-of-tree-dependencies\">{all}"
        )
    };
    let own = |licence: &str| (licence == "MIT").then(|| Text::new("MIT", MIT));
    let names = [
        "cfg-if",
        "clap",
        "hashbrown",
        "libm",
        "rustc-demangle",
        "windows-link",
    ];
    let all = rust_std::read(&page(&names), "1.0", &own).unwrap();
    // « clap » ne sert qu'aux essais de Rust.
    assert_eq!(all.len(), 6);
    assert_eq!(all[1].authors, ["Ada", "Léo"]);
    assert_eq!(all[1].texts[0].body, tidy(MIT));
    for bad in [
        page(&names[..5]),
        String::new(),
        page(&names).replace("&#60;", "&eacute;"),
    ] {
        assert!(rust_std::read(&bad, "1.0", &own).is_err());
    }
}

/// Un paquet recopié dans le dépôt, ou remplacé par `[patch]`, n'a pas de source non plus : il lui faut un avis.
#[test]
fn un_paquet_recopie_n_est_pas_du_projet() {
    let root = Path::new("/depot");
    let at = |place: &str, source: Option<&str>| Package {
        source: source.map(str::to_owned),
        ..package(&root.join(place), "x", "MIT")
    };
    assert!(is_ours(&at("crates/kyf_app", None), root));
    for place in ["tiers/x", "xtask", "crates-tiers/x", "../crates/x"] {
        assert!(!is_ours(&at(place, None), root), "{place}");
    }
    assert!(!is_ours(&at("crates/x", Some("registry")), root));
}

/// Une police, une icône ou un texte que rien ne rattache à une licence.
#[test]
fn chaque_fichier_joint_a_sa_licence() {
    let place = folder("joints");
    for folder in JOINED_FOLDERS {
        fs::create_dir_all(place.join(folder)).unwrap();
    }
    for (_, _, text, covered) in JOINED {
        for file in covered.iter().chain([text]) {
            fs::copy(root().join(file), place.join(file)).unwrap();
        }
    }
    assert_eq!(joined(&place).unwrap().len(), JOINED.len());
    for file in [
        "assets/fonts/Autre.ttf",
        "assets/icons/autre.svg",
        "assets/icons/Autre.txt",
    ] {
        fs::write(place.join(file), "x").unwrap();
        let error = joined(&place).unwrap_err().to_string();
        assert!(error.starts_with(file), "{error}");
        fs::remove_file(place.join(file)).unwrap();
    }
    // Une police partie ne garde pas son avis.
    fs::remove_file(place.join("assets/fonts/AtkinsonHyperlegibleMono-Regular.ttf")).unwrap();
    assert!(joined(&place).is_err());
    fs::remove_dir_all(place).unwrap();
}

/// Le fichier du dépôt : rien du poste ni du compte, et les polices y sont.
#[test]
fn le_fichier_du_depot_est_public() {
    let text = fs::read_to_string(root().join(NOTICES)).unwrap();
    assert_eq!(private(&text), None);
    assert!(text.contains("SIL OPEN FONT LICENSE Version 1.1"));
    let owner = env!("CARGO_PKG_REPOSITORY").rsplit('/').nth(1).unwrap();
    assert!(private(owner).is_some());
    for path in ["C:\\Users\\ada\\x", "/home/ada/x"] {
        assert!(private(path).is_some(), "{path}");
    }
}
