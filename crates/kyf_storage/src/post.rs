//! Une seule fenêtre par séance : la première tient un verrou, les suivantes lui laissent un message.
//!
//! Tout se passe dans un dossier de ce compte, sans réseau ni canal ouvert à d'autres. Un message y est un fichier `message-….json`.
//! Le prendre, c'est créer `message-….pris`, que le disque ne laisse créer qu'une fois : la fenêtre qui reçoit et celle qui renonce à
//! attendre ne peuvent pas y arriver toutes les deux. Ce que dit un message est donc fait une fois, et une seule.

use crate::write::{clear, put};
use crate::{Cause, Disk, Fault, Kind, Secrecy, Step, StorageError, names};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Le verrou, dans le dossier. Le système le rend si la fenêtre meurt.
const LOCK: &str = "lock";
/// Le numéro du programme qui a la place, pour que les suivants lui cèdent le premier plan. Absent ou faux, on s'en passe.
const HOLDER: &str = "processus";
const MESSAGE: [&str; 2] = ["message-", ".json"];
const TAKEN: &str = ".pris";
const DRAWN: usize = 13;
/// Les messages en attente, au plus. Au-delà, personne ne les lit : une nouvelle fenêtre s'ouvre.
const MAX_MESSAGES: usize = 128;
/// La taille d'un message, au plus, en octets.
pub const MAX_MESSAGE: usize = 256 * 1024;
/// Entre deux regards, pour celui qui attend.
const GLANCE: Duration = Duration::from_millis(50);
/// Plus vieux, un message n'a plus personne derrière lui.
const FORGOTTEN: Duration = Duration::from_secs(30);

/// La place de la première fenêtre.
#[derive(Debug)]
pub struct Post<D: Disk> {
    folder: PathBuf,
    _lock: D::Lock,
}

/// Ce que devient un lancement.
#[derive(Debug)]
pub enum Entry<D: Disk> {
    /// Aucune autre fenêtre : celle-ci recevra les messages des suivantes.
    First(Post<D>),
    /// L'autre fenêtre a pris le message : il n'y a rien à ouvrir ici.
    Delivered,
    /// L'autre ne répond pas, ou le dossier ne convient pas : ouvrir une fenêtre, sans rien recevoir. Le message n'est pas parti.
    Alone(Option<StorageError>),
}

impl<D: Disk> Post<D> {
    /// Prend la place si elle est libre ; sinon, laisse ce message à celle qui l'a, et attend `limit` au plus qu'elle le prenne. Juste
    /// avant de le laisser, donne à `meet` le numéro du programme qui a la place, s'il est connu. Rien ne prouve ce numéro : à `meet` de
    /// le vérifier.
    pub fn enter(
        disk: &D,
        folder: &Path,
        message: &[u8],
        limit: Duration,
        meet: impl FnOnce(u32),
    ) -> Entry<D> {
        let entry = Self::try_enter(disk, folder, message, limit, meet);
        let entry = entry.unwrap_or_else(|error| Entry::Alone(Some(error)));
        if let Entry::First(post) = &entry {
            let path = post.folder.join(HOLDER);
            let number = std::process::id().to_string();
            if put(disk, &path, number.as_bytes(), Secrecy::Ordinary).is_err() {
                // Pas celui d'avant à la place du nôtre.
                clear(disk, &path);
            }
        }
        entry
    }

    fn try_enter(
        disk: &D,
        folder: &Path,
        message: &[u8],
        limit: Duration,
        meet: impl FnOnce(u32),
    ) -> Result<Entry<D>, StorageError> {
        disk.make_folder(folder).map_err(|fault| fault.at(Step::Create))?;
        // Un autre compte pourrait lire nos chemins, ou en envoyer : ni l'un ni l'autre.
        for folder in folder.ancestors().take(2) {
            if !disk.is_private(folder).map_err(|fault| fault.at(Step::Locate))? {
                return Err(Fault::new(Cause::Refused).at(Step::Locate));
            }
        }
        let lock = || {
            let lock = disk
                .lock(&folder.join(LOCK), true)
                .map_err(|fault| fault.at(Step::Lock))?;
            Ok(lock.map(|lock| Self {
                folder: folder.to_owned(),
                _lock: lock,
            }))
        };
        if let Some(post) = lock()? {
            return Ok(Entry::First(post));
        }
        if message.len() > MAX_MESSAGE {
            return Err(Fault::new(Cause::TooLarge).at(Step::Write));
        }
        let waiting = disk.list(folder).map_err(|fault| fault.at(Step::List))?;
        if waiting.iter().filter(|entry| is_message(&entry.name)).count() >= MAX_MESSAGES {
            return Err(Fault::new(Cause::Full).at(Step::Write));
        }
        if let Ok((number, _guard)) = disk.read(&folder.join(HOLDER))
            && let Some(number) = str::from_utf8(&number).ok().and_then(|it| it.parse().ok())
        {
            meet(number);
        }
        let [start, end] = MESSAGE;
        let path = folder.join(format!("{start}{}{end}", names::drawn(DRAWN)));
        let taken = path.with_extension(&TAKEN[1..]);
        // Renoncer, c'est prendre le message soi-même. Trop tard ? Alors l'autre l'a.
        let is_ours = || match disk.create(&taken, Secrecy::Ordinary) {
            Err(fault) => fault.cause != Cause::Exists,
            Ok(_) => true,
        };
        if let Err(error) = put(disk, &path, message, Secrecy::Ordinary) {
            // Il est peut-être arrivé quand même.
            let is_ours = is_ours();
            clear(disk, &path);
            return if is_ours { Err(error) } else { Ok(Entry::Delivered) };
        }
        let start = disk.now();
        loop {
            if disk.look(&taken).is_ok() {
                // Tant que le message est là, sa marque dit qu'il est pris.
                if clear(disk, &path) {
                    clear(disk, &taken);
                }
                return Ok(Entry::Delivered);
            }
            // L'autre vient peut-être de se fermer : sa place est à prendre.
            let post = lock().ok().flatten();
            if post.is_none() && disk.now().saturating_sub(start) < limit {
                disk.wait(GLANCE);
                continue;
            }
            let is_ours = is_ours();
            clear(disk, &path);
            // La marque reste : elle dit non à celui qui aurait lu le message juste avant. Le ménage la retirera.
            return Ok(match (is_ours, post) {
                (false, _) => Entry::Delivered,
                (true, Some(post)) => Entry::First(post),
                (true, None) => Entry::Alone(None),
            });
        }
    }

    /// Vrai si un message attend. À demander souvent : ce n'est qu'un petit dossier de ce poste.
    pub fn is_waiting(&self, disk: &D) -> bool {
        let entries = disk.list(&self.folder).unwrap_or_default();
        let is_free = |name: &str| {
            let taken = name.replace(MESSAGE[1], TAKEN);
            !entries.iter().any(|entry| entry.name == taken)
        };
        entries
            .iter()
            .any(|entry| is_message(&entry.name) && is_free(&entry.name))
    }

    /// Prend les messages arrivés, dans l'ordre. `read` les comprend ; ceux qu'elle ne comprend pas restent à qui les a envoyés, qui
    /// ouvrira sa propre fenêtre. S'arrête au premier que `fits` refuse : il attend le relevé suivant, avec ceux d'après.
    pub fn take<T>(
        &self,
        disk: &D,
        read: impl Fn(&[u8]) -> Option<T>,
        mut fits: impl FnMut(&T) -> bool,
    ) -> Vec<T> {
        let Ok(mut entries) = disk.list(&self.folder) else {
            return Vec::new();
        };
        entries.retain(|entry| entry.kind == Kind::File);
        entries.sort_by(|a, b| (a.look.modified, &a.name).cmp(&(b.look.modified, &b.name)));
        let now = disk.now();
        let mut found = Vec::new();
        let mut is_full = false;
        for entry in entries {
            let path = self.folder.join(&entry.name);
            let is_old = now.saturating_sub(entry.look.modified) > FORGOTTEN;
            if is_old && (is_message(&entry.name) || is_mark(&entry.name)) {
                clear(disk, &path);
                continue;
            }
            if is_full || !is_message(&entry.name) || entry.look.size > MAX_MESSAGE as u64 {
                continue;
            }
            let taken = path.with_extension(&TAKEN[1..]);
            if disk.look(&taken).is_ok() {
                continue;
            }
            let read = disk.read(&path).ok().and_then(|(bytes, _guard)| read(&bytes));
            if let Some(message) = read {
                is_full = !fits(&message);
                if !is_full && take_mark(disk, &taken) {
                    found.push(message);
                }
            }
        }
        // Un temporaire laissé par une fenêtre morte.
        let _ = crate::tidy(disk, &self.folder);
        found
    }
}

/// Pose la marque. Une panne peut l'avoir posée sans le dire : si elle est là, ce message est à faire. Deux fois vaut mieux que jamais.
fn take_mark<D: Disk>(disk: &D, taken: &Path) -> bool {
    match disk.create(taken, Secrecy::Ordinary) {
        Ok(_) => true,
        Err(fault) if fault.cause == Cause::Exists => false,
        Err(_) => disk.look(taken).is_ok(),
    }
}

fn is_named(name: &str, end: &str) -> bool {
    let middle = name
        .strip_prefix(MESSAGE[0])
        .and_then(|rest| rest.strip_suffix(end));
    middle
        .is_some_and(|middle| middle.len() == DRAWN && middle.bytes().all(|one| one.is_ascii_alphanumeric()))
}

fn is_message(name: &str) -> bool {
    is_named(name, MESSAGE[1])
}

fn is_mark(name: &str) -> bool {
    is_named(name, TAKEN)
}
