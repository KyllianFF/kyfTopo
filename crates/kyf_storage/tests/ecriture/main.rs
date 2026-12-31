//! Écrire sans rien perdre : sur un disque en mémoire qui tombe en panne à chaque étape, puis sur le vrai.
#![cfg(test)]

mod ailleurs;
mod arret_force;
mod coupures;
mod faux_disque;
mod pannes;
mod poste;
mod reprise;
mod versions;
mod vrai_disque;

use faux_disque::FakeDisk;
use kyf_storage::{
    Cause, Disk, Draft, Fingerprint, Kept, Kind, OpenFile, Saved, Secrecy, StorageError, Versions, Work,
};
use std::path::{Path, PathBuf};

const FILE: &str = "/schemas/bureau.kyftopo";
const FOLDER: &str = "/schemas";
const VERSIONS: &str = "/local/versions";
const DRAFTS: &str = "/local/reprise";
const OLD: &[u8] = b"l'ancien contenu, entier";
const NEW: &[u8] = b"le nouveau contenu, un peu plus long, entier lui aussi";

/// Un disque où le fichier existe déjà.
fn disk() -> FakeDisk {
    let disk = FakeDisk::default();
    for folder in [FOLDER, VERSIONS, DRAFTS] {
        disk.make_folder(Path::new(folder)).unwrap();
    }
    disk.put(FILE, OLD);
    disk
}

fn versions() -> Versions {
    Versions::new(PathBuf::from(VERSIONS))
}

/// Ouvre le fichier et y écrit le nouveau contenu.
fn open_and_save<D: Disk>(disk: &D, path: &Path, versions: &Versions) -> Result<Saved, StorageError> {
    let (mut file, _) = OpenFile::open(disk, path, Work::start())?;
    file.save(disk, versions, NEW, 1)
}

/// Tous les contenus gardés dans les versions.
fn kept<D: Disk>(disk: &D, root: &Path) -> Vec<Vec<u8>> {
    let mut found = Vec::new();
    for folder in disk.list(root).unwrap_or_default() {
        let folder = root.join(folder.name);
        for entry in disk.list(&folder).unwrap() {
            if entry.name.ends_with(".kyftopo") {
                found.push(disk.read(&folder.join(entry.name)).unwrap().0);
            }
        }
    }
    found
}

/// Les temporaires d'un dossier.
fn temporaries<D: Disk>(disk: &D, folder: &Path) -> Vec<String> {
    let entries = disk.list(folder).unwrap().into_iter();
    let found = entries.filter(|entry| entry.kind == Kind::File && entry.name.ends_with(".tmp"));
    found.map(|entry| entry.name).collect()
}

/// Écrit une copie de reprise. Ici, elle n'a pas de fiche : son travail est tout son contenu.
fn write_draft<D: Disk>(
    draft: &mut Draft,
    disk: &D,
    bytes: &[u8],
    revision: u64,
) -> Result<Kept, StorageError> {
    draft.write(disk, bytes, revision, Fingerprint::of(bytes), Secrecy::Ordinary)
}

fn cause<T: std::fmt::Debug>(result: Result<T, StorageError>) -> Cause {
    result.unwrap_err().cause
}
