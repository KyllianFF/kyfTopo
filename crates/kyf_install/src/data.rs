//! Ce que kyfTopo garde pour son utilisateur : réglages, récents, versions, copies de reprise. Jamais ses schémas.

use crate::{Engine, Machine, Places};
use kyf_storage::{Disk, Kind};
use std::path::{Path, PathBuf};

/// Les sous-dossiers de `kyf_app::files::Folders`. Un essai les compare.
pub(crate) const KNOWN: [&str; 5] = [RECOVERY, "versions", "recents", "reglages", "fenetre"];
const RECOVERY: &str = "reprise";
/// Et un par séance, pour les demandes des fenêtres suivantes : `fenetre-1-0123456789abcdef`.
const CALLS: &str = "fenetre-";

fn is_known(name: &str) -> bool {
    KNOWN.contains(&name) || name.starts_with(CALLS)
}

/// Ce qu'il y a à garder, ou à effacer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PersonalData {
    /// Sa taille, en octets.
    pub size: u64,
    /// Les travaux jamais enregistrés, qui attendent encore d'être récupérés.
    pub drafts: usize,
}

impl<D: Disk, M: Machine> Engine<'_, D, M> {
    pub(crate) fn personal_data(&self, places: &Places) -> PersonalData {
        let mut data = PersonalData::default();
        self.walk(places, &mut |_, _, name, size, is_recovery| {
            data.size += size;
            data.drafts +=
                usize::from(is_recovery && name.starts_with("schema-") && name.ends_with(".kyftopo"));
        });
        data
    }

    /// Efface ces fichiers un par un, chacun désigné par ce qu'il est, puis les dossiers vides. Faux s'il en reste.
    pub(crate) fn erase_data(&self, places: &Places) -> bool {
        let mut is_gone = true;
        let folders = self.walk(places, &mut |path, look, _, _, _| {
            let erased = self.patiently(|| {
                let identity = self.disk.identity(path)?;
                self.disk.erase(path, identity, look)
            });
            is_gone &= erased == Ok(true);
        });
        // Les sous-dossiers d'abord.
        for folder in folders.iter().rev() {
            is_gone &= self.disk.remove_folder(folder).is_ok();
        }
        is_gone
    }

    /// Passe sur chaque fichier des sous-dossiers connus, sur deux niveaux. Un lien n'est jamais suivi. Rend les dossiers vus, celui qui
    /// contient avant les siens.
    fn walk(
        &self,
        places: &Places,
        each: &mut dyn FnMut(&Path, kyf_storage::Look, &str, u64, bool),
    ) -> Vec<PathBuf> {
        let list = |folder: &Path| self.disk.list(folder).unwrap_or_default();
        let is_folder = |above: &Path, name: &str| {
            list(above)
                .iter()
                .any(|entry| entry.kind == Kind::Folder && entry.name == name)
        };
        let root = places.data();
        if !is_folder(&places.local_data, crate::NAME) {
            return Vec::new();
        }
        let mut folders = vec![root.clone()];
        for entry in list(&root) {
            if entry.kind != Kind::Folder || !is_known(&entry.name) {
                continue;
            }
            let is_recovery = entry.name == RECOVERY;
            let first = root.join(&entry.name);
            let mut inside = vec![first.clone()];
            let below = list(&first)
                .into_iter()
                .filter(|entry| entry.kind == Kind::Folder);
            inside.extend(below.map(|entry| first.join(entry.name)));
            for folder in inside {
                for file in list(&folder).into_iter().filter(|entry| entry.kind == Kind::File) {
                    each(
                        &folder.join(&file.name),
                        file.look,
                        &file.name,
                        file.look.size,
                        is_recovery,
                    );
                }
                folders.push(folder);
            }
        }
        folders
    }
}

#[cfg(test)]
mod tests {
    use super::KNOWN;

    /// Le moteur ne dépend pas de `kyf_app`, qui connaît seul ses dossiers : leur liste se compare ici.
    #[test]
    fn les_dossiers_sont_ceux_de_l_application() {
        let source = include_str!("../../kyf_app/src/files/line.rs");
        let (_, under) = source.split_once("pub fn under(").unwrap();
        let (under, _) = under.split_once("\n    }").unwrap();
        let mut found: Vec<&str> = under
            .split("root.join(\"")
            .skip(1)
            .filter_map(|rest| rest.split('"').next())
            .collect();
        let mut known = KNOWN.to_vec();
        found.sort_unstable();
        known.sort_unstable();
        assert_eq!(found, known);
        assert!(source.contains(&format!("format!(\"{}{{session}}\")", super::CALLS)));
    }
}
