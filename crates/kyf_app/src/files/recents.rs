//! La liste des récents et leurs aperçus, sur ce poste.
//!
//! `recents.json` dit les schémas, et `<empreinte du chemin>.kyftopo` le dernier dessin de chacun : une copie du schéma, à peindre dans le
//! thème de la fenêtre. Un schéma que Windows protège n'a ni aperçu, ni nombre d'équipements. Aucun fichier de l'utilisateur n'est lu.

use super::shelf::{Drawing, MAX_RECENTS, Recent, RecentId, Seen, Whereabouts};
use super::{Failure, open};
use kyf_storage::{Disk, Drawer, Secrecy, StorageError};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

const LIST: &str = "recents.json";
/// Un aperçu plus gros n'est pas gardé : trente d'entre eux rempliraient le disque.
const MAX_DRAWING: usize = 8 * 1024 * 1024;

/// Une ligne, telle qu'elle s'écrit. Une version plus récente peut en dire plus.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Line {
    path: PathBuf,
    /// Ouvert ou enregistré ici, en millisecondes depuis le 1er janvier 1970.
    seen: u64,
    /// La date du fichier, de même.
    modified: Option<u64>,
    devices: Option<usize>,
    pinned: bool,
    protected: bool,
}

impl Line {
    fn id(&self) -> RecentId {
        RecentId::of(&self.path)
    }
}

/// La liste et les aperçus d'un poste.
pub(super) struct Recents(Drawer);

impl Recents {
    pub fn new(folder: PathBuf) -> Self {
        Self(Drawer::new(folder))
    }

    /// Les lignes, dans leur ordre, avec ce qui se sait de leur place sans rien attendre.
    pub fn list<D: Disk>(&self, disk: &D) -> Vec<Recent> {
        let lines = self.read(disk).unwrap_or_default().into_iter();
        lines
            .map(|line| Recent {
                whereabouts: Whereabouts::of(disk.whereabouts(&line.path)),
                devices: line.devices.filter(|_| !line.protected),
                modified: line.modified.map(Duration::from_millis),
                seen: Duration::from_millis(line.seen),
                is_pinned: line.pinned,
                is_protected: line.protected,
                path: line.path,
            })
            .collect()
    }

    /// Le met en tête, et garde son dessin.
    pub fn saw<D: Disk>(&self, disk: &D, seen: &Seen) -> Result<(), Failure> {
        let id = RecentId::of(&seen.path);
        let is_protected = seen.secrecy == Secrecy::Encrypted;
        // Avant le verrou : c'est le plus long.
        let drawing = if is_protected {
            None
        } else {
            seen.saving
                .picture()
                .ok()
                .filter(|bytes| bytes.len() <= MAX_DRAWING)
        };
        let _lock = self.0.hold(disk);
        // Un vieux dessin ne reste jamais à côté d'un schéma maintenant protégé, même si la suite échoue.
        let name = drawing_of(id);
        if drawing.is_none() {
            self.0.remove(disk, &name);
        }
        let mut lines = self.read(disk)?;
        let old = lines.iter().position(|line| line.id() == id);
        let old = old.map(|rank| lines.remove(rank)).unwrap_or_default();
        lines.push(Line {
            path: seen.path.clone(),
            seen: millis(disk.now()),
            modified: seen.modified.map(millis),
            devices: (!is_protected).then(|| seen.saving.document().devices().len()),
            pinned: old.pinned,
            protected: is_protected,
        });
        // Sans son dessin, il est quand même dans la liste.
        let drawn = drawing.map_or(Ok(()), |bytes| self.0.write(disk, &name, &bytes));
        self.write(disk, lines)?;
        Ok(drawn?)
    }

    /// Change la ligne d'un schéma ; `None` la retire.
    fn change<D: Disk>(
        &self,
        disk: &D,
        id: RecentId,
        change: impl FnOnce(Line) -> Option<Line>,
    ) -> Result<(), Failure> {
        let _lock = self.0.hold(disk);
        let mut lines = self.read(disk)?;
        let Some(rank) = lines.iter().position(|line| line.id() == id) else {
            return Ok(());
        };
        let line = lines.remove(rank);
        lines.extend(change(line));
        self.write(disk, lines)
    }

    pub fn pin<D: Disk>(&self, disk: &D, id: RecentId, pinned: bool) -> Result<(), Failure> {
        self.change(disk, id, |line| Some(Line { pinned, ..line }))
    }

    /// Retire la ligne et l'aperçu. L'aperçu d'abord : il s'en va même si la liste ne s'écrit pas, sur un disque plein par exemple.
    pub fn forget<D: Disk>(&self, disk: &D, id: RecentId) -> Result<(), Failure> {
        let is_gone = self.0.remove(disk, &drawing_of(id));
        self.change(disk, id, |_| None)?;
        if is_gone { Ok(()) } else { Err(Failure::Crash) }
    }

    /// Cette ligne suit maintenant un autre fichier, déjà dans la liste : elle s'en va, et lui laisse son épingle.
    pub fn follow<D: Disk>(&self, disk: &D, id: RecentId, now: RecentId) -> Result<(), Failure> {
        let mut pinned = false;
        self.change(disk, id, |line| {
            pinned = line.pinned;
            None
        })?;
        if pinned { self.pin(disk, now, true) } else { Ok(()) }
    }

    /// Le dernier dessin, lu sur ce poste seulement.
    pub fn drawing<D: Disk>(&self, disk: &D, id: RecentId) -> Option<Drawing> {
        let lines = self.read(disk).ok()?;
        let line = lines.into_iter().find(|line| line.id() == id)?;
        if line.protected {
            return None;
        }
        let bytes = self.0.read(disk, &drawing_of(id)).ok()??;
        let mut session = open(&bytes).ok()?.session;
        session.freeze(true);
        Some(Drawing {
            session,
            taken: Duration::from_millis(line.modified.unwrap_or(line.seen)),
        })
    }

    /// Les lignes, dans leur ordre. Une ligne abîmée est sautée ; un fichier abîmé n'en a aucune, et la prochaine écriture le remplace.
    ///
    /// # Errors
    /// La liste existe peut-être, mais ne se lit pas : ne pas l'écrire.
    fn read<D: Disk>(&self, disk: &D) -> Result<Vec<Line>, StorageError> {
        #[derive(Default, Deserialize)]
        #[serde(default)]
        struct File {
            recents: Vec<serde_json::Value>,
        }
        let bytes = self.0.read(disk, LIST)?.unwrap_or_default();
        let file: File = serde_json::from_slice(&bytes).unwrap_or_default();
        let lines = file.recents.into_iter();
        Ok(sorted(
            lines
                .filter_map(|line| serde_json::from_value(line).ok())
                .collect(),
        ))
    }

    /// Écrit la liste, puis retire les aperçus de ceux qui n'y sont plus.
    fn write<D: Disk>(&self, disk: &D, lines: Vec<Line>) -> Result<(), Failure> {
        let lines = sorted(lines);
        let file = serde_json::json!({ "recents": lines });
        self.0.write(disk, LIST, file.to_string().as_bytes())?;
        let kept: HashSet<String> = lines.iter().map(|line| drawing_of(line.id())).collect();
        for name in self.0.names(disk) {
            if name.ends_with(DRAWING) && !kept.contains(&name) {
                self.0.remove(disk, &name);
            }
        }
        Ok(())
    }
}

/// Les épinglés d'abord, puis le plus récent ; sans doublon, et pas plus que la borne.
fn sorted(mut lines: Vec<Line>) -> Vec<Line> {
    lines.sort_by_key(|line| (!line.pinned, Reverse(line.seen)));
    let (mut known, mut left) = (HashSet::new(), MAX_RECENTS);
    lines.retain(|line| {
        if !is_whole(&line.path) || !known.insert(line.id()) {
            return false;
        }
        if line.pinned {
            return true;
        }
        let is_kept = left > 0;
        left = left.saturating_sub(1);
        is_kept
    });
    lines
}

/// Un chemin entier, qui s'écrit : seul lui désigne toujours le même fichier.
fn is_whole(path: &Path) -> bool {
    path.has_root() && path.file_name().is_some() && path.to_str().is_some()
}

const DRAWING: &str = ".kyftopo";

fn drawing_of(id: RecentId) -> String {
    format!("{id}{DRAWING}")
}

fn millis(time: Duration) -> u64 {
    u64::try_from(time.as_millis()).unwrap_or(u64::MAX)
}
