//! Les « Supprimer pour de bon » qu'un arrêt a coupés en deux : le fichier n'est plus là, mais ce poste en garde encore des copies.
//!
//! Une marque s'écrit avant que le fichier parte, avec son numéro. Dès qu'il est parti, elle se réécrit sans numéro. Elle s'en va quand plus
//! rien ne parle de lui.
//! Au lancement suivant, seule une marque sans numéro permet de finir. Avec un numéro, le fichier manque peut-être parce que l'utilisateur
//! l'a rangé ailleurs, même sur un autre disque : ses versions sont encore les siennes. On garde tout, et on le dit.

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
    /// Le volume du fichier et son numéro, tant qu'il n'est pas effacé. `None` : il est parti. Le champ est toujours là : sans lui, une
    /// marque ne dirait pas que le fichier est parti.
    #[serde(deserialize_with = "Option::deserialize")]
    file: Option<(u64, [u8; 16])>,
}

/// Ce qu'une marque permet.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Verdict {
    /// Le fichier est effacé : finir d'effacer ce qui en reste.
    Finish,
    /// Il n'est plus là, mais peut-être pas par nous : tout garder, et le dire.
    Keep,
    /// Il existe : la marque s'en va seule.
    Drop,
    /// On ne sait pas : ne toucher à rien.
    Wait,
}

/// Ce que les marques laissées par un arrêt disent des fichiers qui ne sont plus là.
#[derive(Default)]
pub(super) struct Left {
    /// Ceux que kyfTopo a effacés : leurs copies restent à effacer.
    pub gone: Vec<PathBuf>,
    /// Ceux dont on ne sait pas qui les a retirés. Rien à eux ne s'efface. Leurs marques sont encore là : à qui le dit de les retirer.
    pub cut: Vec<PathBuf>,
}

/// Les marques, à côté des dossiers de versions.
pub(crate) struct Unfinished(Drawer);

impl Unfinished {
    /// `versions` : le dossier des versions.
    pub fn new(versions: PathBuf) -> Self {
        Self(Drawer::new(versions))
    }

    /// Ce fichier va être effacé, et tout ce que ce poste en garde. `file` : ce qu'il est, ou `None` dès qu'il est parti.
    ///
    /// # Errors
    /// La marque n'a pas changé. Avant d'effacer : ne pas le faire, un arrêt laisserait des copies sans le dire.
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

    /// Un fichier est revenu à cette place : ses versions sont de nouveau les siennes, et la marque s'en va. Sauf s'il en est déjà reparti.
    pub fn seen<D: Disk>(&self, disk: &D, path: &Path) {
        if !matches!(disk.whereabouts(path), Whereabouts::Missing(_)) {
            self.unmark(disk, path);
        }
    }

    /// Il est parti : le dit à sa marque. Vrai si le lancement suivant finira d'effacer ce qui reste de lui, d'après ce que l'on voit
    /// maintenant.
    pub fn erased<D: Disk>(&self, disk: &D, path: &Path) -> bool {
        self.mark(disk, path, None).is_ok() && verdict(disk, path, true) == Verdict::Finish
    }

    /// Vrai si la marque de ce fichier dit que kyfTopo l'a effacé. Ne regarde que ce poste.
    pub fn was_erased<D: Disk>(&self, disk: &D, path: &Path) -> bool {
        let name = name_of(path);
        let bytes = self.0.read(disk, &name).ok().flatten();
        let mark = bytes.and_then(|bytes| serde_json::from_slice::<Mark>(&bytes).ok());
        mark.is_some_and(|mark| mark.format == FORMAT && name_of(&mark.path) == name && mark.file.is_none())
    }

    /// Ce qu'un arrêt a laissé. La marque d'un fichier qui est à sa place s'en va ; dans le doute, elle attend.
    pub(super) fn all<D: Disk>(&self, disk: &D) -> Left {
        let mut left = Left::default();
        // Une marque à moitié écrite dit un chemin elle aussi. Si c'est celle d'une autre fenêtre, qui l'écrit en ce moment, son effacement
        // échoue ou ne se finit pas : rien n'est perdu.
        self.0.sweep(disk);
        for name in self.0.names(disk) {
            if !name.starts_with(START) || !name.ends_with(END) {
                continue;
            }
            let Ok(Some(bytes)) = self.0.read(disk, &name) else {
                continue;
            };
            let verdict = match serde_json::from_slice::<Mark>(&bytes) {
                Ok(mark) if mark.format != FORMAT => Verdict::Wait,
                Ok(mark) if name_of(&mark.path) == name => {
                    let verdict = verdict(disk, &mark.path, mark.file.is_none());
                    match verdict {
                        Verdict::Finish => left.gone.push(mark.path),
                        Verdict::Keep => left.cut.push(mark.path),
                        Verdict::Drop | Verdict::Wait => {}
                    }
                    verdict
                }
                // Entière, mais d'une autre version de kyfTopo.
                Err(error) if error.classify() == Category::Data => Verdict::Wait,
                // Abîmée, ou pas la sienne : on ne sait plus ce qu'elle voulait dire.
                _ => Verdict::Drop,
            };
            if verdict == Verdict::Drop {
                self.0.remove(disk, &name);
            }
        }
        left
    }
}

/// Sur un partage ou un lecteur amovible, on ne regarde pas. `is_erased` : sa marque dit que kyfTopo l'a effacé.
fn verdict<D: Disk>(disk: &D, path: &Path, is_erased: bool) -> Verdict {
    match disk.whereabouts(path) {
        Whereabouts::Here | Whereabouts::Online => Verdict::Drop,
        Whereabouts::Far | Whereabouts::Unsure => Verdict::Wait,
        Whereabouts::Missing(_) if is_erased => Verdict::Finish,
        Whereabouts::Missing(_) => Verdict::Keep,
    }
}

fn name_of(path: &Path) -> String {
    format!("{START}{}{END}", RecentId::of(path))
}
