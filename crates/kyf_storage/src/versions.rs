//! Les versions : des états entiers, gardés à part avant d'être remplacés ou écartés.

use crate::write::{Kept, Patience, put};
use crate::{Cause, Disk, Fingerprint, Kind, Secrecy, Step, StorageError};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Pourquoi un état est gardé.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// C'est ce que contenait le fichier à l'ouverture.
    Opened,
    /// Un conflit ou une reprise l'a écarté.
    SetAside,
}

impl Reason {
    fn word(self) -> &'static str {
        match self {
            Self::Opened => "opened",
            Self::SetAside => "set-aside",
        }
    }
}

/// Le dossier des versions, dans les données locales : un dossier par fichier, une copie entière par état.
///
/// Un nom de version dit sa date et sa raison : `001798700000-opened-0123456789abcdef.kyftopo`. Le dossier porte l'empreinte du
/// chemin d'origine, pas ce chemin.
#[derive(Clone, Debug)]
pub struct Versions {
    root: PathBuf,
}

impl Versions {
    /// Rien n'est créé avant la première version.
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    /// Garde un état. `origin` : le vrai chemin du fichier ([`crate::OpenFile::target`]), s'il en a un. Un état déjà gardé pour la
    /// même raison ne l'est pas deux fois. `secrecy` : celle de ce qu'on copie ([`crate::OpenFile::secrecy`], ou celle d'un reste).
    ///
    /// # Errors
    /// La version n'est pas sûre : il ne faut alors ni remplacer ni retirer ce qu'elle copiait.
    pub fn keep<D: Disk>(
        &self,
        disk: &D,
        origin: Option<&Path>,
        reason: Reason,
        bytes: &[u8],
        secrecy: Secrecy,
    ) -> Result<Kept, StorageError> {
        let folder = self.folder(origin);
        let mut patience = Patience::without_absence();
        patience.insist(disk, Step::Create, || disk.make_folder(&folder))?;
        let fingerprint = Fingerprint::of(bytes);
        let end = format!("-{}-{}.kyftopo", reason.word(), fingerprint.short());
        let entries = patience.insist(disk, Step::List, || disk.list(&folder))?;
        for entry in entries {
            // Une copie en clair ne vaut pas pour un fichier chiffré.
            if entry.kind != Kind::File || !entry.name.ends_with(&end) || entry.look.secrecy < secrecy {
                continue;
            }
            // Relu en entier : une copie abîmée ne compte pas.
            let path = folder.join(&entry.name);
            if disk.read(&path).is_ok_and(|(found, _)| found == bytes) {
                return Ok(Kept {
                    path,
                    fingerprint,
                    secrecy: entry.look.secrecy,
                });
            }
        }
        let path = folder.join(format!("{:012}{end}", disk.now().as_secs()));
        let _ = crate::tidy(disk, &folder);
        put(disk, &path, bytes, secrecy)
    }

    /// Déplace un de nos fichiers parmi les versions. Rien n'est recopié : cela marche sur un disque plein, et il reste chiffré s'il
    /// l'est. Rend faux s'il est toujours là.
    pub(crate) fn take_in<D: Disk>(
        &self,
        disk: &D,
        origin: Option<&Path>,
        reason: Reason,
        path: &Path,
    ) -> bool {
        let bytes = match disk.read(path) {
            Ok((bytes, _guard)) => bytes,
            Err(fault) => return fault.cause == Cause::Missing,
        };
        let folder = self.folder(origin);
        // Il existe peut-être : c'est le déplacement qui compte.
        let _ = disk.make_folder(&folder);
        let end = format!("-{}-{}.kyftopo", reason.word(), Fingerprint::of(&bytes).short());
        let to = folder.join(format!("{:012}{end}", disk.now().as_secs()));
        let mut patience = Patience::without_absence();
        let moved = patience.insist(disk, Step::Replace, || disk.place(path, &to));
        moved.is_ok() || disk.look(path).is_err_and(|fault| fault.cause == Cause::Missing)
    }

    /// Relit une version, « l'état d'ouverture » par exemple.
    ///
    /// # Errors
    /// Elle a disparu, ou n'est plus ce qui avait été gardé.
    pub fn read<D: Disk>(&self, disk: &D, kept: &Kept) -> Result<Vec<u8>, StorageError> {
        let (bytes, _guard) = disk.read(&kept.path).map_err(|fault| fault.at(Step::Read))?;
        let found = Fingerprint::of(&bytes);
        if found != kept.fingerprint {
            return Err(crate::Fault::new(Cause::Changed(found)).at(Step::Read));
        }
        Ok(bytes)
    }

    /// Les versions gardées de ce fichier, la plus récente d'abord, avec leur date depuis le 1er janvier 1970, et si elles sont
    /// chiffrées. Pour un fichier qui ne s'ouvre plus. Une version illisible n'y est pas.
    pub fn of<'a, D: Disk>(
        &'a self,
        disk: &'a D,
        origin: &Path,
    ) -> impl Iterator<Item = (Duration, Secrecy, Vec<u8>)> + 'a {
        let folder = self.folder(Some(origin));
        let mut entries: Vec<_> = disk
            .list(&folder)
            .unwrap_or_default()
            .into_iter()
            .filter(|entry| entry.kind == Kind::File && entry.name.ends_with(".kyftopo"))
            .filter_map(|entry| {
                let taken: u64 = entry.name.split('-').next()?.parse().ok()?;
                Some((taken, entry.name, entry.look.secrecy))
            })
            .collect();
        entries.sort_unstable_by(|a, b| b.cmp(a));
        entries.into_iter().filter_map(move |(taken, name, secrecy)| {
            let (bytes, _guard) = disk.read(&folder.join(name)).ok()?;
            Some((Duration::from_secs(taken), secrecy, bytes))
        })
    }

    /// Windows ne distingue pas les majuscules : le même fichier a toujours le même dossier.
    fn folder(&self, origin: Option<&Path>) -> PathBuf {
        self.root.join(origin.map_or_else(
            || "unnamed".to_owned(),
            |path| Fingerprint::of(path.to_string_lossy().to_lowercase().as_bytes()).short(),
        ))
    }
}
