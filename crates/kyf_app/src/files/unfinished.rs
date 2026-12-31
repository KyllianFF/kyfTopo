//! Les « Supprimer pour de bon » qu'un arrêt a coupés en deux : le fichier n'est plus là, mais ce poste en garde encore des copies.
//!
//! Une marque s'écrit avant que le fichier parte, et s'en va quand plus rien n'en parle. Elle dit son chemin, rien d'autre. Au lancement
//! suivant, elle ne vaut que si le fichier manque sûrement : s'il est revenu, ses versions sont de nouveau les siennes.

use super::{Failure, RecentId};
use kyf_storage::{Disk, Drawer, Whereabouts};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const START: &str = "efface-";
const END: &str = ".json";

#[derive(Serialize, Deserialize)]
struct Mark {
    path: PathBuf,
}

/// Les marques, à côté des dossiers de versions.
pub(super) struct Unfinished(Drawer);

impl Unfinished {
    /// `versions` : le dossier des versions.
    pub fn new(versions: PathBuf) -> Self {
        Self(Drawer::new(versions))
    }

    /// Ce fichier va être effacé, et tout ce que ce poste en garde.
    ///
    /// # Errors
    /// La marque n'est pas écrite : ne pas l'effacer, un arrêt laisserait des copies sans le dire.
    pub fn mark<D: Disk>(&self, disk: &D, path: &Path) -> Result<(), Failure> {
        let mark = Mark {
            path: path.to_owned(),
        };
        let bytes = serde_json::to_vec(&mark).map_err(|_| Failure::Crash)?;
        Ok(self.0.write(disk, &name_of(path), &bytes)?)
    }

    /// Retire la marque de ce fichier : tout est fait, ou il est toujours là. Faux si elle reste.
    pub fn unmark<D: Disk>(&self, disk: &D, path: &Path) -> bool {
        self.0.remove(disk, &name_of(path))
    }

    /// Les fichiers dont les copies restent à effacer. Un fichier qui est là n'en est pas : sa marque s'en va. Sur un partage ou un
    /// lecteur amovible, on ne regarde pas : elle attend.
    pub fn all<D: Disk>(&self, disk: &D) -> Vec<PathBuf> {
        let names = self.0.names(disk).into_iter();
        let names = names.filter(|name| name.starts_with(START) && name.ends_with(END));
        let gone = names.filter_map(|name| {
            let bytes = self.0.read(disk, &name).ok()??;
            let mark = serde_json::from_slice::<Mark>(&bytes).ok();
            // Abîmée, ou pas la sienne : on ne sait plus ce qu'elle voulait dire.
            let Some(Mark { path }) = mark.filter(|mark| name_of(&mark.path) == name) else {
                self.0.remove(disk, &name);
                return None;
            };
            match disk.whereabouts(&path) {
                Whereabouts::Missing(_) => Some(path),
                Whereabouts::Here | Whereabouts::Online => {
                    self.0.remove(disk, &name);
                    None
                }
                Whereabouts::Far | Whereabouts::Unsure => None,
            }
        });
        gone.collect()
    }
}

fn name_of(path: &Path) -> String {
    format!("{START}{}{END}", RecentId::of(path))
}
