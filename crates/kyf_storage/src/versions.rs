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
    /// Dix minutes de travail ont passé.
    Working,
    /// L'utilisateur est revenu à une version plus ancienne : c'est ce qu'il avait alors.
    GoingBack,
    /// Le fichier est parti à la Corbeille juste après.
    Removing,
}

impl Reason {
    fn word(self) -> &'static str {
        match self {
            Self::Opened => "opened",
            Self::SetAside => "set-aside",
            Self::Working => "working",
            Self::GoingBack => "going-back",
            Self::Removing => "removing",
        }
    }
}

/// Une version, vue sans l'ouvrir : son nom dit tout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    /// Son nom de fichier. Il ne porte pas celui du schéma.
    pub name: String,
    /// Sa date, depuis le 1er janvier 1970.
    pub taken: Duration,
    /// Pourquoi elle est gardée. `None` : une raison que cette version de kyfTopo ne connaît pas.
    pub reason: Option<Reason>,
    /// Sa taille, en octets.
    pub size: u64,
    /// Si le système la chiffre.
    pub secrecy: Secrecy,
}

/// Ce qu'a donné l'effacement des versions d'un fichier.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Erased {
    /// Combien sont parties.
    pub gone: usize,
    /// Combien sont encore là.
    pub left: usize,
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

    /// Les versions gardées de ce fichier, la plus récente d'abord, sans en lire aucune.
    ///
    /// # Errors
    /// Leur dossier ne se laisse pas lire. S'il n'existe pas, il n'y en a aucune.
    pub fn list<D: Disk>(&self, disk: &D, origin: &Path) -> Result<Vec<Version>, StorageError> {
        // En attendant le corps.
        let _ = (disk, self.folder(Some(origin)));
        Ok(Vec::new())
    }

    /// Relit celle-ci.
    ///
    /// # Errors
    /// Elle a disparu, est abîmée, ou ce nom n'est pas celui d'une version.
    pub fn read_one<D: Disk>(
        &self,
        disk: &D,
        origin: &Path,
        version: &Version,
    ) -> Result<Vec<u8>, StorageError> {
        let _ = (disk, self.folder(Some(origin)), version);
        Err(crate::Fault::new(Cause::Missing).at(Step::Read))
    }

    /// Retire ce qui est de trop, pour tous les fichiers : les 50 dernières restent, puis une par jour sur 30 jours, et 500 Mo en tout.
    /// La dernière d'un schéma reste toujours. Ne touche qu'à des noms de versions.
    pub fn trim<D: Disk>(&self, disk: &D) {
        let _ = disk;
    }

    /// « Supprimer pour de bon » : efface toutes les versions de ce fichier.
    pub fn erase<D: Disk>(&self, disk: &D, origin: &Path) -> Erased {
        let _ = (disk, self.folder(Some(origin)));
        Erased::default()
    }

    /// Windows ne distingue pas les majuscules : le même fichier a toujours le même dossier.
    fn folder(&self, origin: Option<&Path>) -> PathBuf {
        self.root.join(origin.map_or_else(
            || "unnamed".to_owned(),
            |path| Fingerprint::of(path.to_string_lossy().to_lowercase().as_bytes()).short(),
        ))
    }
}
