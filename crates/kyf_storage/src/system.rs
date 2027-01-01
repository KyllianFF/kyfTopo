//! Le vrai disque.

use crate::{
    Binned, Cause, Disk, Entry, Fault, Fingerprint, Identity, Kind, Look, MAX_FILE, Secrecy, Whereabouts,
};
use std::fs::{self, File, FileType, Metadata, OpenOptions, TryLockError};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[cfg(windows)]
use windows as own;

#[cfg(not(windows))]
use other as own;

/// Le disque de la machine. À n'utiliser que hors du fil de la fenêtre.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemDisk;

impl Disk for SystemDisk {
    type File = File;
    type Guard = File;
    type Dress = own::Dress;
    type Lock = File;

    fn resolve(&self, path: &Path) -> Result<PathBuf, Fault> {
        Ok(fs::canonicalize(path)?)
    }

    fn dress_of(&self, path: &Path) -> Result<own::Dress, Fault> {
        Ok(own::Dress::of(path)?)
    }

    fn obstacle(&self, dress: &own::Dress) -> Option<Cause> {
        if dress.read_only() {
            Some(Cause::ReadOnly)
        } else {
            dress.shared().then_some(Cause::RightsLost)
        }
    }

    fn secrecy(&self, dress: &own::Dress) -> Secrecy {
        secrecy(dress.encrypted())
    }

    fn create(&self, path: &Path, secrecy: Secrecy) -> Result<File, Fault> {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        own::alone(&mut options, secrecy);
        let file = options.open(path).map_err(|error| match error.kind() {
            // Le fichier n'existe pas encore : c'est donc le dossier qui manque, ou qui ne veut pas.
            io::ErrorKind::NotFound => {
                let mut fault = Fault::from(error);
                let folder = path.parent().is_some_and(Path::is_dir);
                fault.cause = if folder {
                    Cause::Refused
                } else {
                    Cause::Unreachable
                };
                fault
            }
            _ => error.into(),
        })?;
        // Un disque qui ne chiffre pas ne le dit pas toujours.
        if secrecy == Secrecy::Encrypted && !file.metadata().is_ok_and(|found| own::is_encrypted(&found)) {
            drop(file);
            fs::remove_file(path)?;
            return Err(Fault::new(Cause::RightsLost));
        }
        Ok(file)
    }

    fn put_on(&self, file: &mut File, path: &Path, dress: &own::Dress) -> Result<(), Fault> {
        if dress.put_on(file, path)? {
            Ok(())
        } else {
            Err(Fault::new(Cause::RightsLost))
        }
    }

    fn write(&self, file: &mut File, bytes: &[u8]) -> Result<(), Fault> {
        Ok(file.write_all(bytes)?)
    }

    fn flush(&self, file: &mut File) -> Result<(), Fault> {
        Ok(file.sync_all()?)
    }

    fn read(&self, path: &Path) -> Result<(Vec<u8>, File), Fault> {
        let mut options = OpenOptions::new();
        options.read(true);
        own::without_writers(&mut options);
        let file = options.open(path)?;
        let mut bytes = Vec::new();
        (&file).take(MAX_FILE as u64 + 1).read_to_end(&mut bytes)?;
        if bytes.len() > MAX_FILE {
            return Err(Fault::new(Cause::TooLarge));
        }
        Ok((bytes, file))
    }

    fn is_still(&self, path: &Path, guard: &File) -> Result<bool, Fault> {
        let Ok(read) = own::open_file_identity(guard) else {
            return Ok(true);
        };
        match own::file_identity(path) {
            Ok(now) => Ok(now == read),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Err(error.into()),
            Err(_) => Ok(true),
        }
    }

    fn replace(&self, from: &Path, to: &Path) -> Result<(), Fault> {
        Ok(own::replace_file(from, to)?)
    }

    fn replace_closed(&self, from: &Path, to: &Path) -> Result<(), Fault> {
        Ok(own::replace_closed_file(from, to)?)
    }

    fn place(&self, from: &Path, to: &Path) -> Result<(), Fault> {
        Ok(own::place_file(from, to)?)
    }

    fn remove(&self, path: &Path) -> Result<(), Fault> {
        Ok(fs::remove_file(path)?)
    }

    fn recycle(&self, path: &Path, known: Identity) -> Result<Option<Binned>, Fault> {
        let place = own::recycle(path, (known.volume, known.file))?;
        Ok(place.map(|place| Binned::new(place, known)))
    }

    fn restore(&self, binned: &Binned, path: &Path) -> Result<(), Fault> {
        let Identity { volume, file } = binned.identity();
        Ok(own::restore(binned.place(), (volume, file), path)?)
    }

    fn erase(&self, path: &Path, known: Identity, seen: Look) -> Result<bool, Fault> {
        let is_expected = |now: &Metadata| look(now) == seen;
        Ok(own::erase_file(path, (known.volume, known.file), is_expected)?)
    }

    fn is_held(&self, path: &Path) -> bool {
        own::is_held(path)
    }

    fn look(&self, path: &Path) -> Result<Look, Fault> {
        Ok(look(&fs::metadata(path)?))
    }

    fn identity(&self, path: &Path) -> Result<Identity, Fault> {
        let (volume, file) = own::file_identity(path)?;
        Ok(Identity { volume, file })
    }

    fn has_other_name(&self, path: &Path) -> bool {
        own::has_other_name(path).unwrap_or(false)
    }

    fn list(&self, folder: &Path) -> Result<Vec<Entry>, Fault> {
        let mut entries = Vec::new();
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            // Les données de l'entrée elle-même : un lien n'est pas suivi. Partie entre-temps : elle ne compte plus.
            let Ok(found) = entry.metadata() else { continue };
            entries.push(Entry {
                name: entry.file_name().to_string_lossy().into_owned(),
                kind: kind(found.file_type()),
                look: look(&found),
            });
        }
        Ok(entries)
    }

    fn make_folder(&self, folder: &Path) -> Result<(), Fault> {
        Ok(fs::create_dir_all(folder)?)
    }

    fn remove_folder(&self, folder: &Path) -> Result<(), Fault> {
        Ok(fs::remove_dir(folder)?)
    }

    fn is_private(&self, folder: &Path) -> Result<bool, Fault> {
        Ok(own::is_private(folder)?)
    }

    fn whereabouts(&self, path: &Path) -> Whereabouts {
        own::whereabouts(path)
    }

    fn lock(&self, path: &Path, make: bool) -> Result<Option<File>, Fault> {
        let open = |write| {
            OpenOptions::new()
                .read(true)
                .write(write)
                .create(make && write)
                .truncate(false)
                .open(path)
        };
        // On n'y écrit jamais : un verrou en lecture seule se prend aussi.
        let file = open(true).or_else(|error| match error.kind() {
            io::ErrorKind::PermissionDenied => open(false).map_err(|_| error),
            _ => Err(error),
        })?;
        match file.try_lock() {
            Ok(()) => Ok(Some(file)),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(error)) => Err(error.into()),
        }
    }

    fn wait(&self, time: Duration) {
        std::thread::sleep(time);
    }

    fn now(&self) -> Duration {
        since_1970(SystemTime::now())
    }
}

/// Ce qui désigne la séance du système où tourne ce programme, à mettre dans un nom de fichier : une fenêtre d'une autre séance, ou d'un
/// autre poste qui partage ce dossier, ne se voit pas d'ici. Le nom du poste n'y est qu'en empreinte. `None` s'il ne doit rien recevoir
/// d'un autre : lancé avec plus de droits qu'eux, ou dans une séance inconnue.
pub fn session() -> Option<String> {
    let number = own::session().ok().flatten()?;
    let computer = Fingerprint::of(own::computer().ok()?.as_bytes()).to_string();
    Some(format!("{number}-{}", computer.get(..16)?))
}

/// Cède à un autre programme le droit de passer devant. Seulement à un programme vivant de la même séance et du même compte ; sinon, ou
/// si le système refuse, rien n'est fait.
pub fn give_front(process: u32) {
    own::give_front(process);
}

fn since_1970(time: SystemTime) -> Duration {
    time.duration_since(UNIX_EPOCH).unwrap_or_default()
}

fn look(found: &Metadata) -> Look {
    Look {
        size: found.len(),
        modified: found.modified().map(since_1970).unwrap_or_default(),
        secrecy: secrecy(own::is_encrypted(found)),
    }
}

fn secrecy(encrypted: bool) -> Secrecy {
    if encrypted {
        Secrecy::Encrypted
    } else {
        Secrecy::Ordinary
    }
}

/// Une jonction compte pour un lien.
fn kind(found: FileType) -> Kind {
    if found.is_symlink() {
        Kind::Other
    } else if found.is_file() {
        Kind::File
    } else if found.is_dir() {
        Kind::Folder
    } else {
        Kind::Other
    }
}

#[cfg(windows)]
mod windows {
    use crate::{Cause, Fault, Secrecy, Whereabouts};
    use std::fs::{Metadata, OpenOptions};
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use std::path::Path;

    pub use kyf_windows::{
        Dress, computer, erase_file, file_identity, give_front, has_other_name, is_private,
        open_file_identity, place_file, recycle, replace_closed_file, replace_file, restore, session,
    };

    /// Partages laissés aux autres programmes (`FILE_SHARE_…`).
    const READ: u32 = 1;
    const DELETE: u32 = 4;
    /// `FILE_ATTRIBUTE_ENCRYPTED`.
    const ENCRYPTED: u32 = 0x4000;

    pub fn whereabouts(path: &Path) -> Whereabouts {
        use kyf_windows::Whereabouts as Found;
        match kyf_windows::whereabouts(path) {
            Found::Here => Whereabouts::Here,
            Found::Online => Whereabouts::Online,
            Found::Missing(folder) => Whereabouts::Missing(folder),
            Found::Far => Whereabouts::Far,
            Found::Unsure => Whereabouts::Unsure,
        }
    }

    /// Personne d'autre n'ouvre ce fichier tant que nous l'écrivons.
    pub fn alone(options: &mut OpenOptions, secrecy: Secrecy) {
        options.share_mode(0).attributes(match secrecy {
            Secrecy::Ordinary => 0,
            Secrecy::Encrypted => ENCRYPTED,
        });
    }

    pub fn is_encrypted(found: &Metadata) -> bool {
        found.file_attributes() & ENCRYPTED != 0
    }

    /// Les autres peuvent lire et supprimer, pas écrire. Si l'un d'eux écrit déjà, l'ouverture échoue.
    pub fn without_writers(options: &mut OpenOptions) {
        options.share_mode(READ | DELETE);
    }

    /// L'ouvrir seul, un instant, échoue si un autre l'a ouvert.
    pub fn is_held(path: &Path) -> bool {
        let alone = OpenOptions::new().read(true).share_mode(0).open(path);
        alone.is_err_and(|error| Fault::from(error).cause == Cause::Held)
    }
}

/// Le projet ne se livre que pour Windows. Ceci fait tourner les essais ailleurs.
#[cfg(not(windows))]
mod other {
    use crate::{Secrecy, Whereabouts};
    use std::fs::{self, File, Metadata, OpenOptions, Permissions};
    use std::io;
    use std::os::unix::fs::MetadataExt;
    use std::path::{Path, PathBuf};

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct Dress(Permissions);

    impl Dress {
        pub fn of(path: &Path) -> io::Result<Self> {
            let dress = Self(fs::metadata(path)?.permissions());
            if !dress.read_only() {
                OpenOptions::new().append(true).open(path)?;
            }
            Ok(dress)
        }

        pub fn read_only(&self) -> bool {
            self.0.readonly()
        }

        pub fn encrypted(&self) -> bool {
            false
        }

        pub fn shared(&self) -> bool {
            false
        }

        pub fn put_on(&self, file: &File, _path: &Path) -> io::Result<bool> {
            file.set_permissions(self.0.clone())?;
            Ok(file.metadata()?.permissions() == self.0)
        }
    }

    pub fn alone(_options: &mut OpenOptions, _secrecy: Secrecy) {}

    pub fn is_encrypted(_found: &Metadata) -> bool {
        false
    }

    /// Ici, seule l'écriture compte : le dossier et ses fichiers sont au même compte.
    pub fn is_private(folder: &Path) -> io::Result<bool> {
        let found = fs::symlink_metadata(folder)?;
        Ok(found.is_dir() && found.mode() & 0o022 == 0)
    }

    pub fn whereabouts(path: &Path) -> Whereabouts {
        if !path.is_absolute() || path.ancestors().any(Path::is_symlink) {
            Whereabouts::Unsure
        } else if path.is_file() {
            Whereabouts::Here
        } else {
            Whereabouts::Missing(!path.parent().is_some_and(Path::is_dir))
        }
    }

    pub fn give_front(_process: u32) -> bool {
        false
    }

    pub fn session() -> io::Result<Option<u32>> {
        Ok(Some(0))
    }

    pub fn computer() -> io::Result<String> {
        fs::read_to_string("/proc/sys/kernel/hostname")
    }

    pub fn file_identity(path: &Path) -> io::Result<(u64, [u8; 16])> {
        open_file_identity(&File::open(path)?)
    }

    pub fn open_file_identity(file: &File) -> io::Result<(u64, [u8; 16])> {
        let found = file.metadata()?;
        Ok((found.dev(), u128::from(found.ino()).to_le_bytes()))
    }

    pub fn has_other_name(path: &Path) -> io::Result<bool> {
        Ok(fs::symlink_metadata(path)?.nlink() > 1)
    }

    pub fn without_writers(_options: &mut OpenOptions) {}

    /// La Corbeille de Windows, et elle seule.
    pub fn recycle(_path: &Path, _identity: (u64, [u8; 16])) -> io::Result<Option<PathBuf>> {
        Ok(None)
    }

    pub fn restore(_binned: &Path, _identity: (u64, [u8; 16]), _path: &Path) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub fn erase_file(
        _path: &Path,
        _identity: (u64, [u8; 16]),
        _is_expected: impl FnOnce(&Metadata) -> bool,
    ) -> io::Result<bool> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub fn is_held(_path: &Path) -> bool {
        false
    }

    pub fn replace_file(from: &Path, to: &Path) -> io::Result<()> {
        fs::rename(from, to)?;
        flush_folder(to)
    }

    pub fn replace_closed_file(from: &Path, to: &Path) -> io::Result<()> {
        replace_file(from, to)
    }

    pub fn place_file(from: &Path, to: &Path) -> io::Result<()> {
        // Un second nom, refusé si quelqu'un le porte ; puis le premier s'en va.
        fs::hard_link(from, to)?;
        fs::remove_file(from)?;
        flush_folder(to)
    }

    fn flush_folder(path: &Path) -> io::Result<()> {
        path.parent()
            .map_or(Ok(()), |folder| File::open(folder)?.sync_all())
    }
}
