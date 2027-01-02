//! Ce que kyfTopo écrit dans le registre : une liste fermée, dans la partie de ce compte.
//!
//! Jamais `UserChoice`, ni le programme par défaut de `.drawio` et `.vsdx`, ni ce qui se lance avec Windows, ni le PATH.

use crate::inventory::Choices;
use crate::package::Item;
use crate::{Data, NAME, Version};
use std::path::Path;

/// L'entrée de « Applications installées ».
pub(crate) const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\kyfTopo";
/// Ce qu'est un schéma kyfTopo pour Windows.
const SCHEMA: &str = r"Software\Classes\kyfTopo.Schema.1";
const SCHEMA_NAME: &str = "kyfTopo.Schema.1";
const PROGRAM: &str = r"Software\Classes\Applications\kyftopo.exe";
const KIND: &str = r"Software\Classes\.kyftopo";
/// Nos fichiers, puis ceux que kyfTopo sait aussi lire.
const KINDS: [&str; 3] = [".kyftopo", ".drawio", ".vsdx"];

/// Où est installé kyfTopo, dans son entrée.
pub(crate) const LOCATION: &str = "InstallLocation";
pub(crate) const DISPLAY_VERSION: &str = "DisplayVersion";

/// Toutes les clés où l'on écrit, et celles qui les contiennent et peuvent manquer à un compte neuf. Celle qui contient vient toujours
/// avant.
pub const KEYS: [&str; 20] = [
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
    UNINSTALL,
    r"Software\Classes",
    SCHEMA,
    r"Software\Classes\kyfTopo.Schema.1\DefaultIcon",
    r"Software\Classes\kyfTopo.Schema.1\shell",
    r"Software\Classes\kyfTopo.Schema.1\shell\open",
    r"Software\Classes\kyfTopo.Schema.1\shell\open\command",
    r"Software\Classes\Applications",
    PROGRAM,
    r"Software\Classes\Applications\kyftopo.exe\SupportedTypes",
    r"Software\Classes\Applications\kyftopo.exe\shell",
    r"Software\Classes\Applications\kyftopo.exe\shell\open",
    r"Software\Classes\Applications\kyftopo.exe\shell\open\command",
    r"Software\Classes\.kyftopo",
    r"Software\Classes\.kyftopo\OpenWithProgids",
    r"Software\Classes\.drawio",
    r"Software\Classes\.drawio\OpenWithProgids",
    r"Software\Classes\.vsdx",
    r"Software\Classes\.vsdx\OpenWithProgids",
];

/// Vrai si cette clé porte notre nom : elle est à nous, même laissée par une installation coupée.
pub(crate) fn is_named(key: &str) -> bool {
    key == UNINSTALL || key.starts_with(SCHEMA) || key.starts_with(PROGRAM)
}

/// Vrai si, l'inventaire perdu, cette clé est encore sûrement à nous. Les autres servent à tous (`…\Uninstall`, `Applications`,
/// `.drawio`…) : vides, elles ont pu l'être avant nous, et elles restent.
pub(crate) fn is_surely_ours(key: &str) -> bool {
    is_named(key) || key.starts_with(KIND)
}

/// À quelle condition une valeur s'écrit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rule {
    /// Elle est à nous : toujours.
    Ours,
    /// Seulement si elle est vide, ou déjà la nôtre : un autre programme a pu la prendre.
    IfFree,
}

/// Une valeur à écrire.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub key: String,
    pub name: &'static str,
    pub data: Data,
    pub rule: Rule,
}

impl Entry {
    /// Vrai si c'est à l'entrée de « Applications installées ».
    pub fn is_uninstall(&self) -> bool {
        self.key == UNINSTALL
    }
}

/// Tout ce qui s'écrit pour ce dossier et ces choix.
pub(crate) fn entries(folder: &Path, version: Version, size: u64, choices: &Choices) -> Vec<Entry> {
    let file = |item: Item| folder.join(item.name()).to_string_lossy().into_owned();
    let (program, uninstaller) = (file(Item::Program), file(Item::Uninstaller));
    let mut all = Vec::new();
    let mut add = |key: &str, name, data, rule| {
        all.push(Entry {
            key: key.to_owned(),
            name,
            data,
            rule,
        });
    };
    let text = |text: &str| Data::text(text);
    // Les chemins sont entre guillemets : sans eux, « C:\Mes outils\… » lancerait « C:\Mes.exe ».
    let open = format!("\"{program}\" \"%1\"");
    let size = u32::try_from(size / 1024).unwrap_or(u32::MAX);
    for (name, data) in [
        ("DisplayName", text(NAME)),
        (DISPLAY_VERSION, text(&version.to_string())),
        ("Publisher", text("KyllianFF")),
        ("DisplayIcon", text(&format!("\"{program}\",0"))),
        (LOCATION, text(&folder.to_string_lossy())),
        ("UninstallString", text(&format!("\"{uninstaller}\""))),
        (
            "QuietUninstallString",
            text(&format!("\"{uninstaller}\" --silencieux")),
        ),
        ("URLInfoAbout", text("https://github.com/KyllianFF/kyfTopo")),
        ("EstimatedSize", Data::number(size)),
        ("NoModify", Data::number(1)),
        ("NoRepair", Data::number(1)),
    ] {
        add(UNINSTALL, name, data, Rule::Ours);
    }
    if choices.own_files || choices.other_files {
        add(SCHEMA, "", text("Schéma kyfTopo"), Rule::Ours);
        add(
            &format!(r"{SCHEMA}\DefaultIcon"),
            "",
            text(&format!("\"{program}\",0")),
            Rule::Ours,
        );
        add(
            &format!(r"{SCHEMA}\shell\open\command"),
            "",
            text(&open),
            Rule::Ours,
        );
    }
    add(PROGRAM, "FriendlyAppName", text(NAME), Rule::Ours);
    add(
        &format!(r"{PROGRAM}\shell\open\command"),
        "",
        text(&open),
        Rule::Ours,
    );
    for kind in KINDS {
        add(&format!(r"{PROGRAM}\SupportedTypes"), kind, text(""), Rule::Ours);
    }
    let [own, others @ ..] = KINDS;
    if choices.own_files {
        add(
            &format!(r"Software\Classes\{own}"),
            "",
            text(SCHEMA_NAME),
            Rule::IfFree,
        );
        add(
            &format!(r"Software\Classes\{own}\OpenWithProgids"),
            SCHEMA_NAME,
            Data::nothing(),
            Rule::Ours,
        );
    }
    if choices.other_files {
        for kind in others {
            add(
                &format!(r"Software\Classes\{kind}\OpenWithProgids"),
                SCHEMA_NAME,
                Data::nothing(),
                Rule::Ours,
            );
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Vec<Entry> {
        let choices = Choices::default();
        entries(
            Path::new(r"D:\Mes outils\kyfTopo"),
            Version(1, 2, 3),
            5 * 1024,
            &choices,
        )
    }

    #[test]
    fn la_liste_est_fermee() {
        let all = all();
        assert!(all.iter().all(|entry| KEYS.contains(&entry.key.as_str())));
        for entry in &all {
            let lower = format!(r"{}\{}", entry.key, entry.name).to_lowercase();
            for banned in [
                "userchoice",
                r"currentversion\run",
                "environment",
                "services",
                "fileexts",
            ] {
                assert!(!lower.contains(banned), "{lower}");
            }
            // Le programme par défaut de draw.io et de Visio reste le leur.
            let is_other = lower.contains(".drawio") || lower.contains(".vsdx");
            let is_type = entry.key.ends_with("SupportedTypes");
            assert!(
                !is_other || is_type || (entry.key.ends_with("OpenWithProgids") && entry.name == SCHEMA_NAME)
            );
        }
        // Une clé vient après celle qui la contient.
        for (rank, key) in KEYS.iter().enumerate() {
            let above = KEYS
                .iter()
                .position(|other| key.strip_prefix(other).is_some_and(|rest| rest.starts_with('\\')));
            assert!(above.is_none_or(|above| above < rank), "{key}");
        }
    }

    #[test]
    fn les_commandes_sont_entre_guillemets() {
        let all = all();
        let find = |key: &str, name: &str| {
            let found = all
                .iter()
                .find(|entry| entry.key.ends_with(key) && entry.name == name);
            found.unwrap().data.as_text().unwrap().replace('/', r"\")
        };
        for key in [
            r"kyfTopo.Schema.1\shell\open\command",
            r"kyftopo.exe\shell\open\command",
        ] {
            assert_eq!(find(key, ""), r#""D:\Mes outils\kyfTopo\kyftopo.exe" "%1""#);
        }
        assert_eq!(
            find("Uninstall\\kyfTopo", "UninstallString"),
            r#""D:\Mes outils\kyfTopo\desinstaller.exe""#
        );
    }

    #[test]
    fn sans_les_fichiers_aucun_type_n_est_touche() {
        let choices = Choices {
            own_files: false,
            other_files: false,
            ..Choices::default()
        };
        let all = entries(Path::new("D:/k"), Version(0, 1, 0), 0, &choices);
        assert!(
            all.iter()
                .all(|entry| entry.is_uninstall() || entry.key.starts_with(PROGRAM))
        );
    }
}
