//! Où sont les schémas de l'utilisateur, d'après la liste des récents de kyfTopo. Aucun dossier n'est fouillé, aucun schéma n'est ouvert.

use crate::trail;
use serde::Deserialize;
use std::path::{Path, PathBuf};

/// Là où kyfTopo garde sa liste, dans les données locales du compte. Un essai la compare à ce qu'il écrit.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) const LIST: [&str; 3] = ["kyfTopo", "recents", "recents.json"];
/// Une liste plus grosse n'est pas la sienne.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) const LARGEST: u64 = 4 << 20;

/// Les schémas récents, du dernier ouvert au plus ancien.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Schemas {
    /// Leurs fichiers.
    pub paths: Vec<PathBuf>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct List {
    recents: Vec<serde_json::Value>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Line {
    path: PathBuf,
    seen: u64,
}

impl Schemas {
    /// Lit la liste. Illisible, elle est vide : on dit seulement moins de choses.
    pub fn read(bytes: &[u8]) -> Self {
        let list: List = serde_json::from_slice(bytes).unwrap_or_default();
        let lines = list
            .recents
            .into_iter()
            .filter_map(|line| Line::deserialize(line).ok());
        let mut lines: Vec<Line> = lines.filter(|line| !line.path.as_os_str().is_empty()).collect();
        lines.sort_by_key(|line| std::cmp::Reverse(line.seen));
        Self {
            paths: lines.into_iter().map(|line| line.path).collect(),
        }
    }

    /// Les dossiers, sans répétition, dans le même ordre.
    pub fn folders(&self) -> Vec<&Path> {
        let mut all = Vec::new();
        for folder in self.paths.iter().filter_map(|path| trail::folder(path)) {
            if !all.contains(&folder) {
                all.push(folder);
            }
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// kyfTopo et ce crate ne se connaissent pas (`docs/adr/0003-couches.md`) : c'est son texte que l'on relit.
    #[test]
    fn la_liste_est_la_ou_kyftopo_la_met() {
        let [root, folder, name] = LIST;
        let line = include_str!("../../kyf_app/src/files/line.rs");
        assert!(line.contains(&format!("place.join({root:?})")));
        assert!(line.contains(&format!("recents: root.join({folder:?})")));
        let recents = include_str!("../../kyf_app/src/files/recents.rs");
        assert!(recents.contains(&format!("const LIST: &str = {name:?};")));
    }

    #[test]
    fn la_liste_se_lit_du_plus_recent_au_plus_ancien() {
        let text = r#"{"recents":[
            {"path":"C:/a/un.kyftopo","seen":1,"pinned":true},
            {"path":"C:/b/deux.kyftopo","seen":3,"inconnu":[1]},
            {"path":"","seen":9},
            "autre chose",
            {"path":"C:/a/trois.kyftopo","seen":2}
        ],"plus":1}"#;
        let schemas = Schemas::read(text.as_bytes());
        let names: Vec<_> = schemas.paths.iter().map(|path| path.to_string_lossy()).collect();
        assert_eq!(
            names,
            ["C:/b/deux.kyftopo", "C:/a/trois.kyftopo", "C:/a/un.kyftopo"]
        );
        assert_eq!(schemas.folders(), [Path::new("C:/b"), Path::new("C:/a")]);
    }

    #[test]
    fn une_liste_abimee_est_vide() {
        for text in ["", "{", "[]", r#"{"recents":3}"#] {
            assert_eq!(Schemas::read(text.as_bytes()), Schemas::default(), "{text}");
        }
    }
}
