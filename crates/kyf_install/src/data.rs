//! Ce que kyfTopo garde pour son utilisateur : réglages, récents, versions, copies de reprise. Jamais ses schémas.

use crate::journal::Known;
use crate::{Engine, Machine, Places};
use kyf_storage::{Cause, Disk, Entry, Fault, Identity, Kind, Look};
use std::path::{Path, PathBuf};

/// Les sous-dossiers de `kyf_app::files::Folders`. Un essai les compare.
pub(crate) const KNOWN: [&str; 5] = [RECOVERY, "versions", "recents", "reglages", "fenetre"];
const RECOVERY: &str = "reprise";
/// Et un par séance, pour les demandes des fenêtres suivantes : `fenetre-1-0123456789abcdef`.
const CALLS: &str = "fenetre-";

fn is_known(name: &str) -> bool {
    KNOWN.contains(&name) || name.starts_with(CALLS)
}

/// Les verrous de `kyf_storage` : celui d'une fenêtre, tenu tant qu'elle vit, et celui d'un tiroir, tenu le temps d'y écrire.
const LOCKS: [&str; 2] = ["lock", "verrou"];

/// Ce qu'il y a à garder, ou à effacer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PersonalData {
    /// Sa taille, en octets.
    pub size: u64,
    /// Les travaux jamais enregistrés, qui attendent encore d'être récupérés.
    pub drafts: Drafts,
    /// Une fenêtre de kyfTopo s'en sert, peut-être lancée d'ailleurs. Les garder n'attend personne ; les effacer attendra sa fermeture.
    pub is_used: bool,
    /// Leur dossier est un lien : rien n'y est compté, et rien ne s'y effacera.
    pub is_elsewhere: bool,
}

/// Des travaux non récupérés, tels que l'utilisateur les a vus. Deux listes ne sont égales que si ce sont les mêmes, inchangés : un autre
/// travail à la place d'un de ceux-là ne s'efface pas sans être montré.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Drafts(Vec<(PathBuf, Option<Identity>, Look)>);

impl Drafts {
    /// Combien.
    pub fn count(&self) -> usize {
        self.0.len()
    }
}

/// Sans chemin : ils portent le nom du compte.
impl std::fmt::Debug for Drafts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Drafts({})", self.count())
    }
}

/// Les données, vues une fois. Tant que ceci vit, aucune fenêtre ne peut reprendre ces travaux ni y écrire.
pub(crate) struct Hoard<L> {
    pub seen: PersonalData,
    files: Vec<(PathBuf, Look)>,
    /// Celui qui contient vient avant les siens.
    folders: Vec<PathBuf>,
    locks: Vec<L>,
}

impl<D: Disk, M: Machine> Engine<'_, D, M> {
    /// Passe sur chaque fichier des sous-dossiers connus, sur deux niveaux, et prend les verrous qu'il y trouve. Un lien n'est jamais suivi.
    pub(crate) fn hoard(&self, places: &Places) -> Hoard<D::Lock> {
        let mut hoard = Hoard {
            seen: PersonalData::default(),
            files: Vec::new(),
            folders: Vec::new(),
            locks: Vec::new(),
        };
        let list = |folder: &Path| self.disk.list(folder).unwrap_or_default();
        let root = places.data();
        let above = list(&places.local_data);
        match above.iter().find(|entry| entry.name == crate::NAME) {
            Some(entry) if entry.kind == Kind::Folder => {}
            other => {
                hoard.seen.is_elsewhere = other.is_some_and(|entry| entry.kind == Kind::Other);
                return hoard;
            }
        }
        hoard.folders.push(root.clone());
        for entry in list(&root) {
            if entry.kind != Kind::Folder || !is_known(&entry.name) {
                continue;
            }
            let first = root.join(&entry.name);
            let below = list(&first)
                .into_iter()
                .filter(|entry| entry.kind == Kind::Folder);
            let mut inside = vec![first.clone()];
            inside.extend(below.map(|entry| first.join(entry.name)));
            for folder in inside {
                self.lock_all(&folder, &mut hoard);
                // Lu une fois les verrous pris : ce qui s'y trouve ne bouge plus.
                for file in list(&folder).into_iter().filter(|entry| entry.kind == Kind::File) {
                    let path = folder.join(&file.name);
                    hoard.seen.size += file.look.size;
                    if entry.name == RECOVERY
                        && file.name.starts_with("schema-")
                        && file.name.ends_with(".kyftopo")
                    {
                        let identity = self.disk.identity(&path).ok();
                        hoard.seen.drafts.0.push((path.clone(), identity, file.look));
                    }
                    hoard.files.push((path, file.look));
                }
                hoard.folders.push(folder);
            }
        }
        hoard.seen.drafts.0.sort_by(|one, other| one.0.cmp(&other.0));
        hoard
    }

    fn lock_all(&self, folder: &Path, hoard: &mut Hoard<D::Lock>) {
        for name in LOCKS {
            let lock = self.patiently(|| {
                let lock = self.disk.lock(&folder.join(name), false)?;
                lock.ok_or(Fault::new(Cause::Held))
            });
            match lock {
                Ok(lock) => hoard.locks.push(lock),
                // Sans verrou, aucune fenêtre n'est là : chacune prend le sien avant d'écrire.
                Err(fault) if matches!(fault.cause, Cause::Missing | Cause::Unreachable) => {}
                Err(_) => {
                    // Un dossier de ce nom n'est le verrou de personne. Dans le doute, quelqu'un s'en sert.
                    let entries = self.disk.list(folder).unwrap_or_default();
                    let is_folder = |entry: &Entry| entry.name == name && entry.kind == Kind::Folder;
                    hoard.seen.is_used |= !entries.iter().any(is_folder);
                }
            }
        }
    }

    /// Efface ces fichiers un par un, chacun désigné par ce qu'il est, puis les dossiers vides. Ce qui est venu depuis reste. Faux s'il en
    /// reste.
    pub(crate) fn erase_data(&self, hoard: Hoard<D::Lock>) -> bool {
        let Hoard {
            seen,
            files,
            folders,
            locks,
        } = hoard;
        let erase = |(path, look): &(PathBuf, Look)| {
            let erased = self.patiently(|| {
                let identity = self.disk.identity(path)?;
                let shown = seen.drafts.0.iter().find(|(draft, ..)| draft == path);
                if shown.is_some_and(|(_, shown, _)| *shown != Some(identity)) {
                    return Ok(false);
                }
                self.erase_anyway(
                    path,
                    Known {
                        identity,
                        look: *look,
                    },
                )
            });
            erased == Ok(true)
        };
        let is_lock = |(path, _): &&(PathBuf, Look)| LOCKS.iter().any(|name| path.ends_with(name));
        let mut is_gone = !seen.is_elsewhere;
        // Les verrous en dernier : rendus plus tôt, une fenêtre reprendrait un travail que l'on efface.
        for file in files.iter().filter(|file| !is_lock(file)) {
            is_gone &= erase(file);
        }
        drop(locks);
        for file in files.iter().filter(is_lock) {
            is_gone &= erase(file);
        }
        for folder in folders.iter().rev() {
            is_gone &= self.disk.remove_folder(folder).is_ok();
        }
        is_gone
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
