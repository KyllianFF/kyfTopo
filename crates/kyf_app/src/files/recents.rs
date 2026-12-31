//! La liste des récents et leurs aperçus, sur ce poste.
//!
//! `recents.json` dit les schémas, et `<empreinte du chemin>.kyftopo` le dernier dessin de chacun : une copie du schéma, à peindre dans le
//! thème de la fenêtre. Un schéma que Windows protège n'a ni aperçu, ni nombre d'équipements. Aucun fichier de l'utilisateur n'est lu.

use super::shelf::{Drawing, MAX_RECENTS, Recent, RecentId, Seen, Whereabouts};
use super::{Failure, open, shown_path};
use kyf_storage::{Disk, Drawer, Secrecy, StorageError};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::cmp::Reverse;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

const LIST: &str = "recents.json";
/// Une liste abîmée, gardée de côté : ce nom, puis l'heure.
const BROKEN: &str = "recents-abime-";
/// Autant de ces copies, au plus : elles contiennent des chemins.
const MAX_BROKEN: usize = 3;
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
    /// Son fichier a été retrouvé ailleurs, et des versions sont restées à cette place : rien d'autre ne mène à elles.
    stays: bool,
    /// Ce que cette version ne connaît pas.
    #[serde(flatten)]
    rest: Map<String, Value>,
}

/// La liste, telle qu'elle est sur le disque. Ce que cette version ne connaît pas s'y récrit tel quel.
#[derive(Default, Deserialize)]
#[serde(default)]
struct File {
    recents: Vec<Value>,
    #[serde(flatten)]
    rest: Map<String, Value>,
}

/// La liste, comprise.
#[derive(Default)]
struct List {
    lines: Vec<Line>,
    /// Les lignes que l'on ne comprend pas.
    odd: Vec<Value>,
    rest: Map<String, Value>,
    /// Le fichier entier, s'il est abîmé : il se garde de côté avant qu'un neuf prenne sa place.
    broken: Option<Vec<u8>>,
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
        let lines = self.read(disk).unwrap_or_default().lines.into_iter();
        lines
            .map(|line| Recent {
                id: line.id(),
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
        let mut list = self.read(disk)?;
        let old = list.lines.iter().position(|line| line.id() == id);
        let old = old.map(|rank| list.lines.remove(rank)).unwrap_or_default();
        list.lines.push(Line {
            path: seen.path.clone(),
            seen: millis(disk.now()),
            modified: seen.modified.map(millis),
            devices: (!is_protected).then(|| seen.saving.document().devices().len()),
            pinned: old.pinned,
            protected: is_protected,
            stays: false,
            rest: old.rest,
        });
        // Sans son dessin, il est quand même dans la liste.
        let drawn = drawing.map_or(Ok(()), |bytes| self.0.write(disk, &name, &bytes));
        self.write(disk, list)?;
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
        let mut list = self.read(disk)?;
        let Some(rank) = list.lines.iter().position(|line| line.id() == id) else {
            return Ok(());
        };
        let line = list.lines.remove(rank);
        list.lines.extend(change(line));
        self.write(disk, list)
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

    /// « Supprimer pour de bon » : retire tout ce qui parle de ce fichier. Rend combien de nos fichiers en parlent encore, peut-être.
    ///
    /// Une liste abîmée, ou gardée de côté, ne se lit pas : elle s'en va tout entière. Une ligne que l'on ne comprend pas s'en va si elle
    /// porte ce chemin.
    pub fn erase<D: Disk>(&self, disk: &D, path: &Path) -> usize {
        let id = RecentId::of(path);
        let lock = self.0.hold(disk);
        let mut left = usize::from(!self.0.remove(disk, &drawing_of(id)));
        let cleaned = self.read(disk).map_err(Failure::from).and_then(|mut list| {
            list.broken = None;
            list.lines.retain(|line| line.id() != id);
            let text = shown_path(path).to_string_lossy().to_lowercase();
            list.odd.retain(|value| !says(value, &text));
            list.rest.retain(|_, value| !says(value, &text));
            for line in &mut list.lines {
                line.rest.retain(|_, value| !says(value, &text));
            }
            self.write(disk, list)
        });
        left += usize::from(cleaned.is_err());
        let names = self.0.names(disk).into_iter();
        let resists = |name: &String| name.starts_with(BROKEN) && !self.0.remove(disk, name);
        left += names.filter(resists).count();
        // Un arrêt brutal a pu laisser une liste ou un dessin à moitié écrit. Sans le verrou, ce serait peut-être celui d'une autre fenêtre.
        if lock.is_some() {
            self.0.sweep(disk);
        }
        left
    }

    /// Cette ligne suit maintenant un autre fichier : elle devient la sienne, ou lui laisse son épingle s'il en a déjà une. `has_more` : ce
    /// poste garde encore des versions à l'ancienne place, et une ligne y reste. Elle y revient si elle était sortie de la liste.
    pub fn follow<D: Disk>(&self, disk: &D, old: &Path, new: &Path, has_more: bool) -> Result<(), Failure> {
        let _lock = self.0.hold(disk);
        let mut list = self.read(disk)?;
        let (from, to) = (RecentId::of(old), RecentId::of(new));
        let rank = list.lines.iter().position(|line| line.id() == from);
        let line = match rank {
            Some(rank) => list.lines.remove(rank),
            None if has_more => Line {
                path: old.to_owned(),
                seen: millis(disk.now()),
                ..Line::default()
            },
            None => return Ok(()),
        };
        if has_more {
            list.lines.push(Line {
                pinned: false,
                stays: true,
                ..line.clone()
            });
        }
        if let Some(other) = list.lines.iter_mut().find(|other| other.id() == to) {
            other.pinned |= line.pinned;
        } else {
            list.lines.push(Line {
                path: new.to_owned(),
                stays: false,
                ..line
            });
        }
        self.write(disk, list)
    }

    /// Ce que contenait ce fichier la dernière fois qu'on l'a vu, tel qu'il s'enregistre : c'est de cela que se fait son dessin. `None`
    /// s'il est protégé.
    pub fn seen_content<D: Disk>(&self, disk: &D, id: RecentId) -> Option<Vec<u8>> {
        self.0.read(disk, &drawing_of(id)).ok()?
    }

    /// Le dernier dessin, lu sur ce poste seulement.
    pub fn drawing<D: Disk>(&self, disk: &D, id: RecentId) -> Option<Drawing> {
        let list = self.read(disk).ok()?;
        let line = list.lines.into_iter().find(|line| line.id() == id)?;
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

    /// Les lignes, dans leur ordre. Une ligne abîmée est sautée, un fichier abîmé n'en a aucune.
    ///
    /// # Errors
    /// La liste existe peut-être, mais ne se lit pas : ne pas l'écrire.
    fn read<D: Disk>(&self, disk: &D) -> Result<List, StorageError> {
        let bytes = self.0.read(disk, LIST)?.unwrap_or_default();
        if bytes.is_empty() {
            return Ok(List::default());
        }
        let Ok(file) = serde_json::from_slice::<File>(&bytes) else {
            return Ok(List {
                broken: Some(bytes),
                ..List::default()
            });
        };
        let mut list = List {
            rest: file.rest,
            ..List::default()
        };
        for value in file.recents {
            match Line::deserialize(&value) {
                Ok(line) => list.lines.push(line),
                Err(_) => list.odd.push(value),
            }
        }
        list.lines = sorted(list.lines);
        Ok(list)
    }

    /// Écrit la liste, puis retire les aperçus de ceux qui n'y sont plus. Rien ne s'écrit si celle d'avant est abîmée et ne se garde pas.
    fn write<D: Disk>(&self, disk: &D, list: List) -> Result<(), Failure> {
        if let Some(broken) = &list.broken {
            // Une écriture qui a échoué juste après l'a peut-être déjà gardée.
            let is_own = |name: &String| {
                name.starts_with(BROKEN)
                    && matches!(self.0.read(disk, name), Ok(Some(bytes)) if bytes == *broken)
            };
            if !self.0.names(disk).iter().any(is_own) {
                let name = format!("{BROKEN}{}.json", millis(disk.now()));
                self.0.write(disk, &name, broken)?;
            }
            // Leur nom porte l'heure : dans l'ordre, les plus anciennes d'abord.
            let mut copies = self.0.names(disk);
            copies.retain(|name| name.starts_with(BROKEN));
            copies.sort_by_key(|name| (name.len(), name.clone()));
            let excess = copies.len().saturating_sub(MAX_BROKEN);
            for name in &copies[..excess] {
                self.0.remove(disk, name);
            }
        }
        let lines = sorted(list.lines);
        let kept: HashSet<String> = lines.iter().map(|line| drawing_of(line.id())).collect();
        let mut all: Vec<Value> = Vec::with_capacity(lines.len() + list.odd.len());
        for line in &lines {
            all.push(serde_json::to_value(line).map_err(|_| Failure::Crash)?);
        }
        let knows_all = list.odd.is_empty();
        all.extend(list.odd);
        let mut file = list.rest;
        file.insert("recents".to_owned(), Value::Array(all));
        self.0
            .write(disk, LIST, Value::Object(file).to_string().as_bytes())?;
        // Une ligne que l'on ne comprend pas a peut-être aussi son aperçu.
        let names = if knows_all { self.0.names(disk) } else { Vec::new() };
        for name in names {
            if name.ends_with(DRAWING) && !kept.contains(&name) {
                self.0.remove(disk, &name);
            }
        }
        Ok(())
    }
}

/// Vrai si ce texte, en minuscules, est quelque part dans cette valeur.
fn says(value: &Value, text: &str) -> bool {
    match value {
        Value::String(found) => found.to_lowercase().contains(text),
        Value::Array(all) => all.iter().any(|one| says(one, text)),
        Value::Object(all) => all
            .iter()
            .any(|(key, one)| key.to_lowercase().contains(text) || says(one, text)),
        _ => false,
    }
}

/// Les épinglés d'abord, puis le plus récent ; sans doublon, et pas plus que la borne. Les lignes des versions restées ne prennent la
/// place d'aucune autre : elles ont la leur, avec la même borne.
fn sorted(mut lines: Vec<Line>) -> Vec<Line> {
    lines.sort_by_key(|line| (!line.pinned, Reverse(line.seen)));
    let (mut known, mut left, mut stays_left) = (HashSet::new(), MAX_RECENTS, MAX_RECENTS);
    lines.retain(|line| {
        if !is_whole(&line.path) || !known.insert(line.id()) {
            return false;
        }
        if line.pinned {
            return true;
        }
        let left = if line.stays { &mut stays_left } else { &mut left };
        let is_kept = *left > 0;
        *left = left.saturating_sub(1);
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
