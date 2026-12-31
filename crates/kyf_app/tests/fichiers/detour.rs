//! Un disque qui demande la permission avant chaque opération : l'essai peut la refuser, ou la faire attendre.

use kyf_storage::{Binned, Cause, Disk, Entry, Fault, Identity, Look, Secrecy, Whereabouts};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Ce qu'une opération fait au disque.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Read,
    Write,
}

/// Celui à qui l'on demande.
pub trait Gate {
    fn ask(&self, path: &Path, act: Act) -> Result<(), Fault>;

    /// Si ses dossiers sont à nous seuls. `None` : au disque de le dire.
    fn owns(&self) -> Option<bool> {
        None
    }
}

impl<F: Fn(&Path, Act) -> Result<(), Fault>> Gate for F {
    fn ask(&self, path: &Path, act: Act) -> Result<(), Fault> {
        self(path, act)
    }
}

#[derive(Clone)]
pub struct Detour<D, H> {
    pub disk: D,
    /// Appelé avant chaque opération, avec son chemin.
    pub before: H,
}

impl<D: Disk, H: Gate> Disk for Detour<D, H> {
    type File = (D::File, PathBuf);
    type Guard = D::Guard;
    type Dress = D::Dress;
    type Lock = D::Lock;

    fn resolve(&self, path: &Path) -> Result<PathBuf, Fault> {
        self.before.ask(path, Act::Read)?;
        self.disk.resolve(path)
    }
    fn dress_of(&self, path: &Path) -> Result<D::Dress, Fault> {
        self.before.ask(path, Act::Read)?;
        self.disk.dress_of(path)
    }
    fn obstacle(&self, dress: &D::Dress) -> Option<Cause> {
        self.disk.obstacle(dress)
    }
    fn secrecy(&self, dress: &D::Dress) -> Secrecy {
        self.disk.secrecy(dress)
    }
    fn create(&self, path: &Path, secrecy: Secrecy) -> Result<Self::File, Fault> {
        self.before.ask(path, Act::Write)?;
        Ok((self.disk.create(path, secrecy)?, path.to_owned()))
    }
    fn put_on(&self, file: &mut Self::File, path: &Path, dress: &D::Dress) -> Result<(), Fault> {
        self.before.ask(path, Act::Read)?;
        self.disk.put_on(&mut file.0, path, dress)
    }
    fn write(&self, file: &mut Self::File, bytes: &[u8]) -> Result<(), Fault> {
        self.before.ask(&file.1, Act::Write)?;
        self.disk.write(&mut file.0, bytes)
    }
    fn flush(&self, file: &mut Self::File) -> Result<(), Fault> {
        self.before.ask(&file.1, Act::Write)?;
        self.disk.flush(&mut file.0)
    }
    fn read(&self, path: &Path) -> Result<(Vec<u8>, D::Guard), Fault> {
        self.before.ask(path, Act::Read)?;
        self.disk.read(path)
    }
    fn is_still(&self, path: &Path, guard: &D::Guard) -> Result<bool, Fault> {
        self.disk.is_still(path, guard)
    }
    fn replace(&self, from: &Path, to: &Path) -> Result<(), Fault> {
        self.before.ask(to, Act::Read)?;
        self.disk.replace(from, to)
    }
    fn replace_closed(&self, from: &Path, to: &Path) -> Result<(), Fault> {
        self.before.ask(to, Act::Read)?;
        self.disk.replace_closed(from, to)
    }
    fn place(&self, from: &Path, to: &Path) -> Result<(), Fault> {
        self.before.ask(to, Act::Read)?;
        self.disk.place(from, to)
    }
    fn remove(&self, path: &Path) -> Result<(), Fault> {
        self.before.ask(path, Act::Read)?;
        self.disk.remove(path)
    }
    fn recycle(&self, path: &Path, known: Identity) -> Result<Option<Binned>, Fault> {
        self.before.ask(path, Act::Write)?;
        self.disk.recycle(path, known)
    }
    fn restore(&self, binned: &Binned, path: &Path) -> Result<(), Fault> {
        self.before.ask(path, Act::Write)?;
        self.disk.restore(binned, path)
    }
    fn erase(&self, path: &Path, known: Identity, seen: Look) -> Result<bool, Fault> {
        self.before.ask(path, Act::Write)?;
        self.disk.erase(path, known, seen)
    }
    fn is_held(&self, path: &Path) -> bool {
        self.disk.is_held(path)
    }
    fn look(&self, path: &Path) -> Result<Look, Fault> {
        self.before.ask(path, Act::Read)?;
        self.disk.look(path)
    }
    fn identity(&self, path: &Path) -> Result<Identity, Fault> {
        self.before.ask(path, Act::Read)?;
        self.disk.identity(path)
    }
    fn has_other_name(&self, path: &Path) -> bool {
        self.before.ask(path, Act::Read).is_ok() && self.disk.has_other_name(path)
    }
    fn list(&self, folder: &Path) -> Result<Vec<Entry>, Fault> {
        self.before.ask(folder, Act::Read)?;
        self.disk.list(folder)
    }
    fn make_folder(&self, folder: &Path) -> Result<(), Fault> {
        // Sur un disque plein, un dossier vide se crée encore.
        let gate = self.before.ask(folder, Act::Write);
        gate.or_else(|fault| {
            if fault.system == Some(112) {
                Ok(())
            } else {
                Err(fault)
            }
        })?;
        self.disk.make_folder(folder)
    }
    fn remove_folder(&self, folder: &Path) -> Result<(), Fault> {
        self.before.ask(folder, Act::Read)?;
        self.disk.remove_folder(folder)
    }
    fn is_private(&self, folder: &Path) -> Result<bool, Fault> {
        self.before.ask(folder, Act::Read)?;
        self.before
            .owns()
            .map_or_else(|| self.disk.is_private(folder), Ok)
    }
    fn whereabouts(&self, path: &Path) -> Whereabouts {
        self.disk.whereabouts(path)
    }
    fn lock(&self, path: &Path, make: bool) -> Result<Option<D::Lock>, Fault> {
        self.before.ask(path, Act::Read)?;
        self.disk.lock(path, make)
    }
    fn wait(&self, time: Duration) {
        self.disk.wait(time);
    }
    fn now(&self) -> Duration {
        self.disk.now()
    }
}
