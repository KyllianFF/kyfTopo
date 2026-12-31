//! Un disque en mémoire, plus méchant qu'un vrai. À la coupure, il oublie ce qui n'a pas été vidé : le contenu d'un fichier devient
//! vide, coupé ou rempli de zéros, et les derniers changements de noms peuvent manquer.

use kyf_storage::{Binned, Cause, Disk, Entry, Fault, Identity, Kind, Look, Secrecy, Whereabouts};
use std::cell::{RefCell, RefMut};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// Un fichier, sans son nom.
#[derive(Debug)]
struct Inode {
    /// Le même par tous ses noms, et après une coupure. Jamais celui d'un autre.
    number: u64,
    bytes: Vec<u8>,
    /// Ce qui est vraiment sur le disque.
    flushed: Option<Vec<u8>>,
    dress: FakeDress,
    modified: Duration,
    /// Ceux qui lisent en interdisant d'écrire.
    readers: u32,
    /// Un autre programme le tient.
    held: bool,
    locked: bool,
}

impl Inode {
    fn next_number() -> u64 {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        NEXT.fetch_add(1, Ordering::Relaxed)
    }

    fn look(&self) -> Look {
        Look {
            size: self.bytes.len() as u64,
            modified: self.modified,
            secrecy: self.dress.secrecy(),
        }
    }
}

type File = Rc<RefCell<Inode>>;
type Names = BTreeMap<PathBuf, File>;

/// Les droits, réduits à un nombre, la lecture seule et le chiffrement de Windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FakeDress {
    /// Sans le bit [`WRITE`], y écrire est interdit.
    pub rights: u8,
    pub read_only: bool,
    pub encrypted: bool,
    /// Ceux qui peuvent lire un fichier chiffré.
    pub accounts: u8,
}

pub const WRITE: u8 = 2;

impl FakeDress {
    fn secrecy(self) -> Secrecy {
        if self.encrypted {
            Secrecy::Encrypted
        } else {
            Secrecy::Ordinary
        }
    }
}

impl Default for FakeDress {
    fn default() -> Self {
        Self {
            rights: 7,
            read_only: false,
            encrypted: false,
            accounts: 1,
        }
    }
}

/// Quand un imprévu arrive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    /// Juste avant l'opération de ce rang.
    Before(usize),
    /// Juste après.
    After(usize),
    /// Au milieu, pour une écriture ; ailleurs, comme `After`.
    During(usize),
    /// À la fin de l'attente de ce rang.
    Wait(usize),
}

/// Une panne : le code de Windows que rend l'opération de ce rang, et, si elle dure, toutes celles du même nom ensuite.
#[derive(Clone, Copy, Debug)]
pub struct Breakdown {
    pub at: usize,
    pub code: u32,
    pub lasts: bool,
    /// Le réseau s'est coupé après : l'opération s'est faite quand même.
    pub done_anyway: bool,
}

type Event = Box<dyn FnOnce(&FakeDisk)>;

#[derive(Default)]
struct State {
    names: Names,
    folders: BTreeSet<PathBuf>,
    /// Les états des noms que l'on pourrait retrouver après une coupure, le dernier compris.
    possible: Vec<Names>,
    /// Chaque opération faite, dans l'ordre.
    trace: Vec<(&'static str, PathBuf)>,
    waits: usize,
    clock: Duration,
    crash: Option<When>,
    dead: bool,
    breakdown: Option<Breakdown>,
    events: Vec<(When, Event)>,
    /// Un dossier et le vrai, où il mène.
    link: Option<(PathBuf, PathBuf)>,
    /// Ce disque ne sait pas remplacer un fichier ouvert.
    only_closed: bool,
    /// Rien ne se chiffre sous ce dossier.
    never_encrypts: Option<PathBuf>,
    /// Ses dossiers sont ouverts à d'autres comptes.
    is_shared: bool,
    /// Combien de fichiers sont passés par la Corbeille.
    binned: usize,
    /// Ce disque ne donne pas de numéro à ses fichiers.
    never_numbers: bool,
}

fn number(file: &File) -> Identity {
    let number = u128::from(file.borrow().number);
    Identity {
        volume: 1,
        file: number.to_le_bytes(),
    }
}

#[derive(Clone)]
pub struct FakeDisk(Rc<RefCell<State>>);

/// Un disque vide, et sûr de l'être.
impl Default for FakeDisk {
    fn default() -> Self {
        let mut state = State::default();
        state.barrier();
        Self(Rc::new(RefCell::new(state)))
    }
}

/// Empêche d'écrire dans un fichier tant qu'il vit.
pub struct Guard(File);

impl Drop for Guard {
    fn drop(&mut self) {
        self.0.borrow_mut().readers -= 1;
    }
}

#[derive(Debug)]
pub struct Lock(File);

impl Drop for Lock {
    fn drop(&mut self) {
        self.0.borrow_mut().locked = false;
    }
}

/// Un fichier ouvert en écriture, avec son nom pour la trace.
pub struct Open(File, PathBuf);

const DEAD: u32 = 9_999;

impl std::fmt::Debug for FakeDisk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("faux disque")
    }
}

impl FakeDisk {
    fn state(&self) -> RefMut<'_, State> {
        self.0.borrow_mut()
    }

    /// Pose un fichier déjà sûr, sans compter d'opération.
    pub fn put(&self, path: &str, bytes: &[u8]) {
        let mut state = self.state();
        let file = Rc::new(RefCell::new(Inode {
            number: Inode::next_number(),
            bytes: bytes.to_vec(),
            flushed: Some(bytes.to_vec()),
            dress: FakeDress::default(),
            modified: state.clock,
            readers: 0,
            held: false,
            locked: false,
        }));
        state.names.insert(path.into(), file);
        state.barrier();
    }

    pub fn content(&self, path: &str) -> Option<Vec<u8>> {
        self.state()
            .names
            .get(Path::new(path))
            .map(|file| file.borrow().bytes.clone())
    }

    pub fn dress(&self, path: &str) -> FakeDress {
        self.state().names[Path::new(path)].borrow().dress
    }

    pub fn set_dress(&self, path: &str, dress: FakeDress) {
        self.state().names[Path::new(path)].borrow_mut().dress = dress;
    }

    /// Un autre programme tient ce fichier, ou le rend.
    pub fn hold(&self, path: &str, held: bool) {
        self.state().names[Path::new(path)].borrow_mut().held = held;
    }

    /// Un autre programme écrit dans le fichier, sur place. Rend faux si Windows le lui refuse.
    pub fn other_writes(&self, path: &str, bytes: &[u8]) -> bool {
        let state = self.state();
        let Some(file) = state.names.get(Path::new(path)) else {
            return false;
        };
        let mut file = file.borrow_mut();
        if file.readers > 0 {
            return false;
        }
        file.bytes = bytes.to_vec();
        file.flushed = Some(bytes.to_vec());
        file.modified = state.clock + Duration::from_nanos(1);
        true
    }

    /// Le chemin de tous les fichiers, avec des « / » partout.
    #[allow(dead_code, reason = "pour les essais de kyf_app")]
    pub fn names(&self) -> Vec<String> {
        let state = self.state();
        state
            .names
            .keys()
            .map(|path| path.to_str().unwrap().replace('\\', "/"))
            .collect()
    }

    /// Un autre programme retire le fichier.
    pub fn other_removes(&self, path: &str) {
        self.state().names.remove(Path::new(path));
    }

    /// Un autre programme le déplace : c'est toujours le même fichier.
    #[allow(dead_code, reason = "pour les essais de kyf_app")]
    pub fn other_moves(&self, from: &str, to: &str) {
        let mut state = self.state();
        let file = state.names.remove(Path::new(from)).unwrap();
        state.folders.extend(Path::new(to).parent().map(Path::to_owned));
        state.names.insert(to.into(), file);
        state.barrier();
    }

    pub fn only_closed(&self) {
        self.state().only_closed = true;
    }

    /// Rien ne se chiffre sous ce dossier.
    pub fn never_encrypts(&self, folder: &str) {
        self.state().never_encrypts = Some(folder.into());
    }

    /// Ce disque ne dit plus qui sont ses fichiers.
    #[allow(dead_code, reason = "pour les essais de kyf_app")]
    pub fn never_numbers(&self) {
        self.state().never_numbers = true;
    }

    /// D'autres comptes ont accès à tous ses dossiers, ou non.
    pub fn share(&self, shared: bool) {
        self.state().is_shared = shared;
    }

    /// Le fichier reçoit un second nom.
    pub fn second_name(&self, path: &str, other: &str) {
        let mut state = self.state();
        let file = state.names[Path::new(path)].clone();
        state.names.insert(other.into(), file);
    }

    /// Un dossier qui mène à un autre.
    pub fn link(&self, from: &str, to: &str) {
        self.state().link = Some((from.into(), to.into()));
    }

    pub fn tick(&self, time: Duration) {
        self.state().clock += time;
    }

    pub fn crash(&self, when: When) {
        self.state().crash = Some(when);
    }

    pub fn is_dead(&self) -> bool {
        self.state().dead
    }

    pub fn break_down(&self, breakdown: Option<Breakdown>) {
        self.state().breakdown = breakdown;
    }

    pub fn event(&self, when: When, event: impl FnOnce(&FakeDisk) + 'static) {
        self.state().events.push((when, Box::new(event)));
    }

    /// Repart de zéro dans le compte des opérations.
    pub fn restart(&self) {
        self.state().trace.clear();
        self.state().waits = 0;
    }

    /// Combien d'opérations jusqu'ici.
    #[allow(dead_code, reason = "pour les essais de kyf_app")]
    pub fn operations(&self) -> usize {
        self.state().trace.len()
    }

    pub fn trace(&self) -> Vec<(&'static str, PathBuf)> {
        self.state().trace.clone()
    }

    pub fn waits(&self) -> usize {
        self.state().waits
    }

    /// Tous les disques que l'on peut retrouver au redémarrage. Les verrous sont rendus, l'heure continue.
    pub fn after_reboot(&self) -> Vec<Self> {
        let state = self.state();
        let mut disks = Vec::new();
        for names in &state.possible {
            for loss in 0..4 {
                let names = names.iter().map(|(path, file)| {
                    let file = file.borrow();
                    let bytes = file.flushed.clone().unwrap_or_else(|| match loss {
                        0 => Vec::new(),
                        1 => file.bytes[..file.bytes.len() / 2].to_vec(),
                        2 => vec![0; file.bytes.len()],
                        // Rien n'interdit que tout y soit.
                        _ => file.bytes.clone(),
                    });
                    let file = Inode {
                        flushed: Some(bytes.clone()),
                        bytes,
                        readers: 0,
                        held: false,
                        locked: false,
                        ..*file
                    };
                    (path.clone(), Rc::new(RefCell::new(file)))
                });
                let names: Names = names.collect();
                // Un dossier retiré après son dernier fichier revient avec lui.
                let mut folders = state.folders.clone();
                folders.extend(names.keys().filter_map(|path| path.parent()).map(Path::to_owned));
                let mut after = State {
                    names,
                    folders,
                    clock: state.clock + Duration::from_secs(60),
                    ..State::default()
                };
                after.barrier();
                disks.push(Self(Rc::new(RefCell::new(after))));
            }
        }
        disks
    }

    /// Une opération, avec ce qui était prévu avant, pendant et après.
    fn act<T>(
        &self,
        name: &'static str,
        path: &Path,
        act: impl FnOnce(&mut State) -> Result<T, Fault>,
    ) -> Result<T, Fault> {
        let rank = self.state().trace.len();
        self.state().trace.push((name, path.to_owned()));
        self.happen(When::Before(rank));
        let mut state = self.state();
        if state.dead {
            return Err(Fault::windows(DEAD));
        }
        let mut done = None;
        if let Some(broken) = state.breakdown
            && (broken.at == rank || (broken.lasts && rank > broken.at && state.trace[broken.at].0 == name))
        {
            let fault = Err(Fault::windows(broken.code));
            if !broken.done_anyway {
                return fault;
            }
            done = Some(fault);
        }
        let result = act(&mut state);
        drop(state);
        self.happen(When::During(rank));
        self.happen(When::After(rank));
        if self.is_dead() {
            return Err(Fault::windows(DEAD));
        }
        done.unwrap_or(result)
    }

    fn happen(&self, now: When) {
        let mut state = self.state();
        if state.crash == Some(now) {
            state.dead = true;
        }
        let (due, later) = std::mem::take(&mut state.events)
            .into_iter()
            .partition(|(when, _)| *when == now);
        state.events = later;
        drop(state);
        let due: Vec<(When, Event)> = due;
        for (_, event) in due {
            event(self);
        }
    }
}

impl State {
    /// Tout ce qui précède est sûr.
    fn barrier(&mut self) {
        self.possible = vec![self.names.clone()];
    }

    fn renamed(&mut self) {
        let now = self.names.clone();
        self.possible.push(now);
    }

    fn file(&self, path: &Path) -> Result<File, Fault> {
        let file = self.names.get(path).cloned();
        file.ok_or(Fault::windows(if self.folders.contains(path.parent().unwrap()) {
            2
        } else {
            3
        }))
    }

    /// Le fichier, s'il est celui-là et que rien ne le tient. Un autre a pu prendre son nom.
    fn known(&self, path: &Path, known: Identity) -> Result<File, Fault> {
        let file = self.free(path)?;
        if number(&file) == known {
            Ok(file)
        } else {
            Err(Fault::new(Cause::Missing))
        }
    }

    /// Le fichier, si aucun autre programme ne le tient.
    fn free(&self, path: &Path) -> Result<File, Fault> {
        let file = self.file(path)?;
        if file.borrow().held {
            Err(Fault::windows(32))
        } else {
            Ok(file)
        }
    }
}

impl Disk for FakeDisk {
    type File = Open;
    type Guard = Guard;
    type Dress = FakeDress;
    type Lock = Lock;

    fn resolve(&self, path: &Path) -> Result<PathBuf, Fault> {
        self.act("resolve", path, |state| {
            let real = match &state.link {
                Some((from, to)) if path == from => to.clone(),
                Some((from, to)) if path.starts_with(from) => to.join(path.strip_prefix(from).unwrap()),
                _ => path.to_owned(),
            };
            if !state.folders.contains(&real) {
                state.file(&real)?;
            }
            Ok(real)
        })
    }

    fn dress_of(&self, path: &Path) -> Result<FakeDress, Fault> {
        self.act("dress_of", path, |state| {
            let dress = state.free(path)?.borrow().dress;
            // Comme Windows : le droit d'écrire se demande, et manque.
            if dress.rights & WRITE == 0 && !dress.read_only {
                return Err(Fault::windows(5));
            }
            Ok(dress)
        })
    }

    fn obstacle(&self, dress: &FakeDress) -> Option<Cause> {
        if dress.read_only {
            Some(Cause::ReadOnly)
        } else {
            (dress.encrypted && dress.accounts != 1).then_some(Cause::RightsLost)
        }
    }

    fn secrecy(&self, dress: &FakeDress) -> Secrecy {
        dress.secrecy()
    }

    fn create(&self, path: &Path, secrecy: Secrecy) -> Result<Open, Fault> {
        self.act("create", path, |state| {
            if state.names.contains_key(path) {
                return Err(Fault::windows(80));
            }
            let encrypted = secrecy == Secrecy::Encrypted;
            if encrypted
                && state
                    .never_encrypts
                    .as_ref()
                    .is_some_and(|folder| path.starts_with(folder))
            {
                return Err(Fault::windows(6004));
            }
            let file = Rc::new(RefCell::new(Inode {
                number: Inode::next_number(),
                bytes: Vec::new(),
                flushed: None,
                dress: FakeDress {
                    encrypted,
                    ..FakeDress::default()
                },
                modified: state.clock,
                readers: 0,
                held: false,
                locked: false,
            }));
            state.names.insert(path.to_owned(), file.clone());
            state.renamed();
            Ok(Open(file, path.to_owned()))
        })
    }

    fn put_on(&self, file: &mut Open, path: &Path, dress: &FakeDress) -> Result<(), Fault> {
        self.act("put_on", path, |_| {
            assert!(
                file.0.borrow().bytes.is_empty(),
                "les droits viennent avant le contenu"
            );
            file.0.borrow_mut().dress = *dress;
            Ok(())
        })
    }

    fn write(&self, file: &mut Open, bytes: &[u8]) -> Result<(), Fault> {
        // La moitié d'abord : une panne ou une coupure peut tomber là.
        file.0.borrow_mut().bytes = bytes[..bytes.len() / 2].to_vec();
        self.act("write", &file.1, |state| {
            if state.crash != Some(When::During(state.trace.len() - 1)) {
                file.0.borrow_mut().bytes = bytes.to_vec();
            }
            Ok(())
        })
    }

    fn flush(&self, file: &mut Open) -> Result<(), Fault> {
        self.act("flush", &file.1, |state| {
            let mut file = file.0.borrow_mut();
            file.flushed = Some(file.bytes.clone());
            state.barrier();
            Ok(())
        })
    }

    fn read(&self, path: &Path) -> Result<(Vec<u8>, Guard), Fault> {
        self.act("read", path, |state| {
            let file = state.free(path)?;
            file.borrow_mut().readers += 1;
            let bytes = file.borrow().bytes.clone();
            Ok((bytes, Guard(file)))
        })
    }

    fn is_still(&self, path: &Path, guard: &Guard) -> Result<bool, Fault> {
        self.act("is_still", path, |state| {
            Ok(Rc::ptr_eq(&state.file(path)?, &guard.0))
        })
    }

    fn replace(&self, from: &Path, to: &Path) -> Result<(), Fault> {
        self.act("replace", to, |state| {
            if state.only_closed {
                return Err(Fault::windows(87));
            }
            let file = state.free(from)?;
            if state.names.contains_key(to) {
                state.free(to)?;
            }
            state.names.remove(from);
            state.names.insert(to.to_owned(), file);
            state.barrier();
            Ok(())
        })
    }

    fn replace_closed(&self, from: &Path, to: &Path) -> Result<(), Fault> {
        self.act("replace_closed", to, |state| {
            let file = state.free(from)?;
            if state.names.contains_key(to) && state.free(to)?.borrow().readers > 0 {
                return Err(Fault::windows(5));
            }
            state.names.remove(from);
            state.names.insert(to.to_owned(), file);
            state.barrier();
            Ok(())
        })
    }

    fn place(&self, from: &Path, to: &Path) -> Result<(), Fault> {
        self.act("place", to, |state| {
            let file = state.free(from)?;
            if state.names.contains_key(to) {
                return Err(Fault::windows(183));
            }
            state.names.remove(from);
            state.names.insert(to.to_owned(), file);
            state.barrier();
            Ok(())
        })
    }

    fn remove(&self, path: &Path) -> Result<(), Fault> {
        self.act("remove", path, |state| {
            state.free(path)?;
            state.names.remove(path);
            state.renamed();
            Ok(())
        })
    }

    /// Sous `/corbeille`. Un partage et un lecteur amovible n'en ont pas.
    fn recycle(&self, path: &Path, known: Identity) -> Result<Option<Binned>, Fault> {
        self.act("recycle", path, |state| {
            if path.starts_with("/partage") || path.starts_with("/usb") {
                return Ok(None);
            }
            let file = state.known(path, known)?;
            state.binned += 1;
            let place = PathBuf::from(format!("/corbeille/$R{}.kyftopo", state.binned));
            state.names.remove(path);
            state.names.insert(place.clone(), file);
            state.barrier();
            Ok(Some(Binned::new(place, known)))
        })
    }

    fn restore(&self, binned: &Binned, path: &Path) -> Result<(), Fault> {
        self.act("restore", path, |state| {
            let Some(file) = state.names.get(binned.place()).cloned() else {
                return Err(Fault::windows(2));
            };
            if number(&file) != binned.identity() {
                return Err(Fault::new(Cause::Missing));
            }
            if state.names.contains_key(path) {
                return Err(Fault::windows(183));
            }
            state.names.remove(binned.place());
            state.names.insert(path.to_owned(), file);
            state.barrier();
            Ok(())
        })
    }

    fn erase(&self, path: &Path, known: Identity, seen: Look) -> Result<bool, Fault> {
        self.act("erase", path, |state| {
            if state.known(path, known)?.borrow().look() != seen {
                return Ok(false);
            }
            state.names.remove(path);
            state.barrier();
            Ok(true)
        })
    }

    fn is_alive(&self, place: &Path, known: Identity) -> Result<bool, Fault> {
        self.act("is_alive", place, |state| {
            if state.never_numbers || place.starts_with("/partage") || place.starts_with("/usb") {
                return Err(Fault::windows(50));
            }
            Ok(state.names.values().any(|file| number(file) == known))
        })
    }

    fn is_held(&self, path: &Path) -> bool {
        self.state()
            .names
            .get(path)
            .is_some_and(|file| file.borrow().held)
    }

    fn look(&self, path: &Path) -> Result<Look, Fault> {
        self.act("look", path, |state| {
            let file = state.file(path)?;
            let file = file.borrow();
            Ok(file.look())
        })
    }

    fn identity(&self, path: &Path) -> Result<Identity, Fault> {
        self.act("identity", path, |state| {
            let file = state.file(path)?;
            if state.never_numbers {
                return Err(Fault::windows(87));
            }
            Ok(number(&file))
        })
    }

    fn has_other_name(&self, path: &Path) -> bool {
        let found = self.act("has_other_name", path, |state| {
            let file = state.file(path)?;
            Ok(state.names.values().filter(|one| Rc::ptr_eq(one, &file)).count() > 1)
        });
        found.unwrap_or(false)
    }

    fn list(&self, folder: &Path) -> Result<Vec<Entry>, Fault> {
        self.act("list", folder, |state| {
            if !state.folders.contains(folder) {
                return Err(Fault::windows(3));
            }
            let name = |path: &Path| path.file_name().unwrap().to_str().unwrap().to_owned();
            let here = |path: &&PathBuf| path.parent() == Some(folder);
            let files = state.names.keys().filter(here).map(|path| {
                let file = state.names[path].borrow();
                (name(path), Kind::File, file.look())
            });
            let nothing = Look {
                size: 0,
                modified: Duration::ZERO,
                secrecy: Secrecy::Ordinary,
            };
            let folders = state
                .folders
                .iter()
                .filter(here)
                .map(|path| (name(path), Kind::Folder, nothing));
            Ok(files
                .chain(folders)
                .map(|(name, kind, look)| Entry { name, kind, look })
                .collect())
        })
    }

    fn make_folder(&self, folder: &Path) -> Result<(), Fault> {
        self.act("make_folder", folder, |state| {
            state.folders.extend(folder.ancestors().map(Path::to_owned));
            Ok(())
        })
    }

    fn remove_folder(&self, folder: &Path) -> Result<(), Fault> {
        self.act("remove_folder", folder, |state| {
            if state.names.keys().any(|path| path.starts_with(folder)) {
                return Err(Fault::windows(145));
            }
            state.folders.remove(folder);
            Ok(())
        })
    }

    /// Un partage : tout ce qui est sous `/partage`. Un lecteur amovible : `/usb`. Ni l'un ni l'autre n'est touché.
    fn whereabouts(&self, path: &Path) -> Whereabouts {
        if path.starts_with("/partage") {
            return Whereabouts::Far;
        }
        if path.starts_with("/usb") {
            return Whereabouts::Unsure;
        }
        let found = self.act("whereabouts", path, |state| {
            Ok(if state.names.contains_key(path) {
                Whereabouts::Here
            } else {
                Whereabouts::Missing(!state.folders.contains(path.parent().unwrap()))
            })
        });
        found.unwrap_or(Whereabouts::Unsure)
    }

    fn is_private(&self, folder: &Path) -> Result<bool, Fault> {
        self.act("is_private", folder, |state| {
            if state.folders.contains(folder) {
                Ok(!state.is_shared)
            } else {
                Err(Fault::windows(3))
            }
        })
    }

    fn lock(&self, path: &Path, make: bool) -> Result<Option<Lock>, Fault> {
        self.act("lock", path, |state| {
            if !state.names.contains_key(path) {
                if !make {
                    return Err(Fault::windows(2));
                }
                if !state.folders.contains(path.parent().unwrap()) {
                    return Err(Fault::windows(3));
                }
                let file = Inode {
                    number: Inode::next_number(),
                    bytes: Vec::new(),
                    flushed: Some(Vec::new()),
                    dress: FakeDress::default(),
                    modified: state.clock,
                    readers: 0,
                    held: false,
                    locked: false,
                };
                state.names.insert(path.to_owned(), Rc::new(RefCell::new(file)));
                state.renamed();
            }
            let file = state.file(path)?;
            if file.borrow().locked {
                return Ok(None);
            }
            file.borrow_mut().locked = true;
            Ok(Some(Lock(file)))
        })
    }

    fn wait(&self, time: Duration) {
        let rank = self.waits();
        self.state().waits += 1;
        self.state().clock += time;
        self.happen(When::Wait(rank));
    }

    fn now(&self) -> Duration {
        self.state().clock
    }
}

/// Le faux disque a lui-même un comportement à tenir.
#[test]
fn ce_qui_n_est_pas_vide_se_perd() {
    let disk = FakeDisk::default();
    disk.make_folder(Path::new("/d")).unwrap();
    let mut file = disk.create(Path::new("/d/a"), Secrecy::Ordinary).unwrap();
    disk.write(&mut file, b"abcd").unwrap();
    let found: Vec<_> = disk
        .after_reboot()
        .iter()
        .map(|disk| disk.content("/d/a"))
        .collect();
    assert!(
        found.contains(&None) && found.contains(&Some(Vec::new())) && found.contains(&Some(b"ab".to_vec()))
    );
    disk.flush(&mut file).unwrap();
    assert!(
        disk.after_reboot()
            .iter()
            .all(|disk| disk.content("/d/a").unwrap() == b"abcd")
    );
    disk.replace(Path::new("/d/a"), Path::new("/d/b")).unwrap();
    assert!(
        disk.after_reboot()
            .iter()
            .all(|disk| disk.content("/d/b").is_some() && disk.content("/d/a").is_none())
    );
}
