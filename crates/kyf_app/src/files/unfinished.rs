//! Les « Supprimer pour de bon » qu'un arrêt a coupés en deux : le fichier n'est plus là, mais ce poste en garde encore des copies.
//!
//! Une marque s'écrit avant que le fichier parte, et s'en va quand plus rien n'en parle. Elle dit son chemin et son numéro, rien d'autre.
//! Au lancement suivant, elle ne vaut que si ce fichier n'existe sûrement plus : revenu, ou rangé ailleurs, ses versions sont les siennes.

use super::{Failure, RecentId};
use kyf_storage::{Disk, Drawer, Identity, Whereabouts};
use serde::{Deserialize, Serialize};
use serde_json::error::Category;
use std::path::{Path, PathBuf};

const START: &str = "efface-";
const END: &str = ".json";
/// À changer avec le sens de la marque : une version de kyfTopo qui ne connaît pas ce numéro n'y touche pas.
const FORMAT: u32 = 1;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Mark {
    format: u32,
    path: PathBuf,
    /// Le volume du fichier et son numéro. `None` : il était déjà parti quand l'utilisateur l'a demandé.
    file: Option<(u64, [u8; 16])>,
}

/// Ce qu'une marque permet.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Verdict {
    /// Le fichier n'existe plus : finir d'effacer ce qui en reste.
    Finish,
    /// Il existe : la marque s'en va seule.
    Drop,
    /// On ne sait pas : ne toucher à rien.
    Wait,
}

/// Les marques, à côté des dossiers de versions.
pub(super) struct Unfinished(Drawer);

impl Unfinished {
    /// `versions` : le dossier des versions.
    pub fn new(versions: PathBuf) -> Self {
        Self(Drawer::new(versions))
    }

    /// Ce fichier va être effacé, et tout ce que ce poste en garde. `file` : ce qu'il est, ou `None` s'il est déjà parti.
    ///
    /// # Errors
    /// La marque n'est pas écrite : ne pas l'effacer, un arrêt laisserait des copies sans le dire.
    pub fn mark<D: Disk>(&self, disk: &D, path: &Path, file: Option<Identity>) -> Result<(), Failure> {
        let mark = Mark {
            format: FORMAT,
            path: path.to_owned(),
            file: file.map(|file| (file.volume, file.file)),
        };
        let bytes = serde_json::to_vec(&mark).map_err(|_| Failure::Crash)?;
        Ok(self.0.write(disk, &name_of(path), &bytes)?)
    }

    /// Retire la marque de ce fichier : tout est fait, ou il est toujours là. Faux si elle reste.
    pub fn unmark<D: Disk>(&self, disk: &D, path: &Path) -> bool {
        self.0.remove(disk, &name_of(path))
    }

    /// Vrai si le lancement suivant finira d'effacer ce qui reste de ce fichier, d'après ce que l'on voit maintenant.
    pub fn will_finish<D: Disk>(disk: &D, path: &Path, file: Option<Identity>) -> bool {
        verdict(disk, path, file) == Verdict::Finish
    }

    /// Les fichiers dont les copies restent à effacer. La marque d'un fichier qui existe encore s'en va ; dans le doute, elle attend.
    pub fn all<D: Disk>(&self, disk: &D) -> Vec<PathBuf> {
        let names = self.0.names(disk).into_iter();
        let names = names.filter(|name| name.starts_with(START) && name.ends_with(END));
        let gone = names.filter_map(|name| {
            let bytes = self.0.read(disk, &name).ok()??;
            let verdict = match serde_json::from_slice::<Mark>(&bytes) {
                Ok(mark) if mark.format != FORMAT => Verdict::Wait,
                Ok(mark) if name_of(&mark.path) == name => {
                    let file = mark.file.map(|(volume, file)| Identity { volume, file });
                    match verdict(disk, &mark.path, file) {
                        Verdict::Finish => return Some(mark.path),
                        verdict => verdict,
                    }
                }
                // Entière, mais d'une autre version de kyfTopo.
                Err(error) if error.classify() == Category::Data => Verdict::Wait,
                // Abîmée, ou pas la sienne : on ne sait plus ce qu'elle voulait dire.
                _ => Verdict::Drop,
            };
            if verdict == Verdict::Drop {
                self.0.remove(disk, &name);
            }
            None
        });
        gone.collect()
    }
}

/// Sur un partage ou un lecteur amovible, on ne regarde pas.
fn verdict<D: Disk>(disk: &D, path: &Path, file: Option<Identity>) -> Verdict {
    match disk.whereabouts(path) {
        Whereabouts::Here | Whereabouts::Online => Verdict::Drop,
        Whereabouts::Far | Whereabouts::Unsure => Verdict::Wait,
        Whereabouts::Missing(_) => match file.map(|file| disk.is_alive(path, file)) {
            None | Some(Ok(false)) => Verdict::Finish,
            Some(Ok(true)) => Verdict::Drop,
            Some(Err(_)) => Verdict::Wait,
        },
    }
}

fn name_of(path: &Path) -> String {
    format!("{START}{}{END}", RecentId::of(path))
}
