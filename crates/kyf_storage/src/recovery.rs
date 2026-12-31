//! Les copies de reprise : ce qui reste du travail après un arrêt brutal.
//!
//! Chaque fenêtre a son dossier, avec un verrou que le système rend si elle meurt. Une copie est un seul fichier, donc une seule
//! écriture sûre : l'appelant y met lui-même la fiche qui dit d'où elle vient.

use crate::tidy::sweep;
use crate::write::{Kept, clear, put};
use crate::{
    Cause, Disk, Fault, Fingerprint, Kind, Look, Owner, Reason, Saved, Secrecy, Step, StorageError, Versions,
    Work, names,
};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// Le verrou, dans le dossier d'une fenêtre.
const LOCK: &str = "lock";
/// Les copies : `schema-1.kyftopo`.
const DRAFT: [&str; 2] = ["schema-", ".kyftopo"];
/// Longueur du nom d'un dossier : 64 bits tirés au hasard.
const DRAWN: usize = 13;

/// Le dossier de reprise d'une fenêtre. Le garder tant qu'elle vit : son verrou dit aux autres que ces copies ont un maître.
#[derive(Debug)]
pub struct Recovery<D: Disk> {
    folder: PathBuf,
    _lock: D::Lock,
    next: u32,
}

impl<D: Disk> Recovery<D> {
    /// Prend un dossier neuf dans celui des reprises.
    ///
    /// # Errors
    /// Le dossier refuse, ou ce disque n'a pas de verrous. La fenêtre marche alors sans copies de reprise : il faut le dire.
    pub fn open(disk: &D, root: &Path) -> Result<Self, StorageError> {
        for _ in 0..10 {
            let folder = root.join(names::drawn(DRAWN));
            disk.make_folder(&folder)
                .map_err(|fault| fault.at(Step::Create))?;
            let path = folder.join(LOCK);
            let lock = match disk.lock(&path, true) {
                Ok(lock) => lock,
                // Une autre fenêtre a pris ce dossier vide pour un reste, et l'a retiré.
                Err(fault) if matches!(fault.cause, Cause::Missing | Cause::Unreachable) => None,
                Err(fault) => return Err(fault.at(Step::Lock)),
            };
            // De même si elle l'a retiré juste avant que nous n'ayons le verrou : il ne vaut plus rien.
            if let Some(lock) = lock
                && disk.look(&path).is_ok()
            {
                return Ok(Self {
                    folder,
                    _lock: lock,
                    next: 1,
                });
            }
        }
        Err(Fault::new(Cause::Held).at(Step::Lock))
    }

    /// La copie d'un travail de plus. Rien n'est écrit avant [`Draft::write`].
    pub fn draft(&mut self, work: Work) -> Draft {
        let [start, end] = DRAFT;
        let path = self.folder.join(format!("{start}{}{end}", self.next));
        self.next += 1;
        Draft {
            path,
            work,
            highest: 0,
            holds: None,
        }
    }

    /// La fenêtre se ferme. Son dossier s'en va s'il est vide ; les copies qui restent seront proposées au prochain lancement.
    pub fn close(self, disk: &D) {
        remove_if_empty(disk, &self.folder);
    }
}

/// La copie de reprise d'un schéma. Il n'y en a qu'une, la dernière.
#[derive(Debug)]
pub struct Draft {
    path: PathBuf,
    work: Work,
    /// Le plus grand numéro vu, écrit ou enregistré. Il reste après un retrait : un ancien enregistrement ne doit pas retirer la copie
    /// suivante.
    highest: u64,
    /// L'empreinte du dernier travail, même si son écriture a échoué. `None` : rien n'est à retirer.
    holds: Option<Fingerprint>,
}

impl Draft {
    /// Écrit la copie, à la place de la précédente. `revision` est celle de [`crate::OpenFile::save`].
    ///
    /// `content` est l'empreinte de ce que [`crate::OpenFile::save`] recevrait pour le même état. Ce n'est pas celle de `bytes`, qui
    /// porte en plus la fiche de reprise. Le même état doit donc toujours s'encoder pareil. `secrecy` est celle du fichier.
    ///
    /// # Errors
    /// La copie précédente est intacte. Il n'y a peut-être plus de quoi écrire du tout : il faut le dire.
    pub fn write<D: Disk>(
        &mut self,
        disk: &D,
        bytes: &[u8],
        revision: u64,
        content: Fingerprint,
        secrecy: Secrecy,
    ) -> Result<Kept, StorageError> {
        // Avant d'écrire : même après un échec, la copie n'est peut-être plus l'ancienne.
        self.highest = self.highest.max(revision);
        self.holds = Some(content);
        put(disk, &self.path, bytes, secrecy)
    }

    /// Retire la copie, si un enregistrement prouve qu'elle ne sert plus : le même travail, et le même contenu ou un numéro plus
    /// grand. Rend faux si elle reste.
    pub fn retire<D: Disk>(&mut self, disk: &D, saved: &Saved) -> bool {
        let Some(content) = self.holds else {
            return true;
        };
        let same = saved.revision == self.highest && saved.fingerprint == content;
        if saved.work != self.work || !(same || saved.revision > self.highest) {
            return false;
        }
        let gone = clear(disk, &self.path);
        if gone {
            self.highest = saved.revision;
            self.holds = None;
        }
        gone
    }

    /// Retire la copie sans preuve. Seulement si l'utilisateur a défait ou remplacé ce qu'elle porte. Rend faux si elle reste.
    pub fn discard<D: Disk>(&mut self, disk: &D) -> bool {
        if self.holds.is_some() && clear(disk, &self.path) {
            self.holds = None;
        }
        self.holds.is_none()
    }
}

impl Draft {
    /// Met la copie dans les versions : l'utilisateur accepte de perdre un travail plus récent qu'elle. `origin` : le vrai chemin de son
    /// fichier, s'il en a un.
    ///
    /// # Errors
    /// Elle n'a pas pu y aller : elle est toujours là.
    pub fn set_aside<D: Disk>(
        &mut self,
        disk: &D,
        versions: &Versions,
        origin: Option<&Path>,
    ) -> Result<(), StorageError> {
        if self.holds.is_some() {
            let owner = origin.map_or(Owner::Draft(&self.path), Owner::File);
            versions.take_in(disk, owner, Reason::SetAside, &self.path)?;
            self.holds = None;
        }
        Ok(())
    }
}

/// Une copie laissée par une fenêtre qui n'est plus là. Tant qu'elle vit, son dossier est à nous : aucune autre fenêtre ne la
/// propose.
#[derive(Debug)]
pub struct Leftover<D: Disk> {
    path: PathBuf,
    /// Sa taille, sa date, et si elle est chiffrée : la garder ailleurs demande de l'être autant.
    pub look: Look,
    lock: Arc<D::Lock>,
}

/// Ce que des arrêts brutaux ont laissé.
#[derive(Debug)]
pub struct Leftovers<D: Disk> {
    /// Les copies, la plus récente d'abord.
    pub found: Vec<Leftover<D>>,
    /// Les dossiers qui n'ont pas pu être lus. Ils restent en place.
    pub unreadable: usize,
}

/// Cherche les copies sans maître. À appeler au lancement ; les dossiers vides s'en vont.
///
/// Seul ce dossier-là est lu : le chemin d'origine d'un schéma, peut-être sur un partage, ne l'est jamais. Aucune copie n'est
/// ouverte non plus.
///
/// # Errors
/// Le dossier des reprises n'a pas pu être lu. S'il n'existe pas, il n'y a rien.
pub fn leftovers<D: Disk>(disk: &D, root: &Path) -> Result<Leftovers<D>, StorageError> {
    let mut all = Leftovers {
        found: Vec::new(),
        unreadable: 0,
    };
    let folders = match disk.list(root) {
        Ok(folders) => folders,
        Err(fault) if matches!(fault.cause, Cause::Missing | Cause::Unreachable) => return Ok(all),
        Err(fault) => return Err(fault.at(Step::List)),
    };
    for folder in folders {
        let ours = folder.name.len() == DRAWN && folder.name.bytes().all(|one| one.is_ascii_alphanumeric());
        if folder.kind != Kind::Folder || !ours {
            continue;
        }
        match abandoned(disk, &root.join(&folder.name)) {
            Ok(found) => all.found.extend(found),
            Err(_) => all.unreadable += 1,
        }
    }
    all.found
        .sort_by_key(|copy| std::cmp::Reverse(copy.look.modified));
    Ok(all)
}

/// Les copies d'un dossier, s'il n'a plus de maître.
fn abandoned<D: Disk>(disk: &D, folder: &Path) -> Result<Vec<Leftover<D>>, Fault> {
    let has_drafts = drafts(disk, folder)?.next().is_some();
    // Sans copie ni verrou, une fenêtre est peut-être en train de s'ouvrir : on ne crée pas le verrou à sa place.
    let lock = match disk.lock(&folder.join(LOCK), has_drafts) {
        Ok(Some(lock)) => Arc::new(lock),
        Ok(None) => return Ok(Vec::new()),
        Err(fault) if fault.cause == Cause::Missing => return Ok(Vec::new()),
        Err(fault) => return Err(fault),
    };
    // Relu avec le verrou : son maître a pu écrire juste avant de partir.
    let found: Vec<_> = drafts(disk, folder)?
        .map(|(path, look)| Leftover {
            path,
            look,
            lock: Arc::clone(&lock),
        })
        .collect();
    if found.is_empty() {
        remove_if_empty(disk, folder);
    }
    Ok(found)
}

fn drafts<D: Disk>(disk: &D, folder: &Path) -> Result<impl Iterator<Item = (PathBuf, Look)>, Fault> {
    let [start, end] = DRAFT;
    let entries = disk.list(folder)?.into_iter().filter(move |entry| {
        let number = entry
            .name
            .strip_prefix(start)
            .and_then(|rest| rest.strip_suffix(end));
        let digits = number.is_some_and(|it| !it.is_empty() && it.bytes().all(|one| one.is_ascii_digit()));
        entry.kind == Kind::File && digits
    });
    Ok(entries.map(move |entry| (folder.join(entry.name), entry.look)))
}

/// Retire un dossier de fenêtre dont nous avons le verrou, s'il n'a plus de copie. Un fichier d'une autre origine le retient.
fn remove_if_empty<D: Disk>(disk: &D, folder: &Path) {
    // Personne n'écrit plus ici : l'âge d'un temporaire ne compte pas.
    let _ = sweep(disk, folder, Duration::ZERO);
    let only_lock = disk
        .list(folder)
        .is_ok_and(|entries| entries.iter().all(|entry| entry.name == LOCK));
    if only_lock && clear(disk, &folder.join(LOCK)) {
        let _ = disk.remove_folder(folder);
    }
}

impl<D: Disk> Leftover<D> {
    /// À qui seront ses versions. `origin` : le vrai chemin de son fichier, s'il en a un.
    pub fn owner<'a>(&'a self, origin: Option<&'a Path>) -> Owner<'a> {
        origin.map_or(Owner::Draft(&self.path), Owner::File)
    }

    /// Lit la copie. Elle est entière, à moins que le disque ne l'ait abîmée : c'est au format de le dire. Dans ce cas, elle reste.
    ///
    /// # Errors
    /// Elle n'a pas pu être lue.
    pub fn read(&self, disk: &D) -> Result<Vec<u8>, StorageError> {
        let (bytes, _guard) = disk.read(&self.path).map_err(|fault| fault.at(Step::Read))?;
        Ok(bytes)
    }

    /// Retire la copie, parce qu'elle est gardée ailleurs, à l'octet près : dans les versions (« Écarter »), ou dans la copie de
    /// reprise de cette fenêtre (« Reprendre »).
    ///
    /// # Errors
    /// Ce qui est gardé n'est pas cette copie, ou l'est en clair alors qu'elle est chiffrée, ou elle résiste : elle reste, et sera proposée de nouveau. Elle est alors rendue.
    pub fn forget(self, disk: &D, kept: &Kept) -> Result<(), (Self, StorageError)> {
        let bytes = match self.read(disk) {
            Ok(bytes) => bytes,
            Err(error) => return Err((self, error)),
        };
        let found = Fingerprint::of(&bytes);
        if found != kept.fingerprint || kept.path == self.path {
            return Err((self, Fault::new(Cause::Changed(found)).at(Step::Remove)));
        }
        if kept.secrecy < self.look.secrecy {
            return Err((self, Fault::new(Cause::RightsLost).at(Step::Remove)));
        }
        self.leave(disk)
    }

    /// Retire la copie parce que ce fichier, ouvert et lu à l'instant, dit exactement le même travail, et le protège autant qu'il le faut :
    /// c'est à l'appelant de l'avoir vérifié. Tant que `_read` est tenu, personne n'écrit dedans.
    ///
    /// # Errors
    /// Elle résiste : elle reste. Elle est alors rendue.
    pub fn forget_saved(self, disk: &D, _read: &D::Guard) -> Result<(), (Self, StorageError)> {
        self.leave(disk)
    }

    /// Retire la copie sans preuve : l'utilisateur efface son schéma pour de bon, elle comprise.
    ///
    /// # Errors
    /// Elle résiste : elle reste. Elle est alors rendue.
    pub fn erase(self, disk: &D) -> Result<(), (Self, StorageError)> {
        self.leave(disk)
    }

    fn leave(self, disk: &D) -> Result<(), (Self, StorageError)> {
        if !clear(disk, &self.path) {
            return Err((self, Fault::new(Cause::Refused).at(Step::Remove)));
        }
        if let Some(folder) = self.path.parent()
            && drafts(disk, folder).is_ok_and(|mut left| left.next().is_none())
        {
            remove_if_empty(disk, folder);
        }
        // Le verrou est tenu jusqu'ici.
        drop(self.lock);
        Ok(())
    }
}
