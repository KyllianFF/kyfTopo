//! Les pièces communes à toute écriture : la patience, le temporaire, la relecture.

use crate::{Cause, Disk, Fault, Fingerprint, MAX_FILE, Secrecy, Step, StorageError, names};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Nouvelles tentatives quand un fichier est tenu, avec une attente qui grandit : 20 ms, 40, … 200. Un peu plus d'une seconde
/// en tout. Ensuite, c'est à l'appelant de revenir.
const TRIES: u32 = 10;
const FIRST_WAIT: Duration = Duration::from_millis(20);
/// Une synchronisation retire parfois un fichier avant de poser le nouveau : on attend un peu avant de le dire introuvable.
const ABSENCE: Duration = Duration::from_secs(2);
const ABSENCE_WAIT: Duration = Duration::from_millis(100);

/// Une copie écrite, vidée sur le disque et relue. Elle prouve qu'on peut retirer ce qu'elle copie.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept {
    pub(crate) path: PathBuf,
    pub(crate) fingerprint: Fingerprint,
    pub(crate) secrecy: Secrecy,
}

impl Kept {
    /// Où elle est.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// L'empreinte de son contenu.
    pub fn fingerprint(&self) -> Fingerprint {
        self.fingerprint
    }
}

/// Ce qu'une écriture accepte encore d'attendre, toutes étapes réunies.
pub(crate) struct Patience {
    tries: u32,
    absence: Duration,
}

impl Patience {
    /// Pour un fichier qui doit être là : on lui laisse le temps de revenir.
    pub fn new() -> Self {
        Self {
            tries: 0,
            absence: Duration::ZERO,
        }
    }

    /// Un fichier absent se dit tout de suite.
    pub fn without_absence() -> Self {
        Self {
            tries: 0,
            absence: ABSENCE,
        }
    }

    /// Attend, si cet échec peut passer tout seul. Rend faux quand il ne reste rien à espérer.
    pub fn again<D: Disk>(&mut self, disk: &D, fault: Fault) -> bool {
        let time = if fault.may_pass() && self.tries < TRIES {
            self.tries += 1;
            FIRST_WAIT * self.tries
        } else if fault.cause == Cause::Missing && self.absence < ABSENCE {
            self.absence += ABSENCE_WAIT;
            ABSENCE_WAIT
        } else {
            return false;
        };
        disk.wait(time);
        true
    }

    /// Refait une opération tant qu'elle peut passer.
    pub fn insist<D: Disk, T>(
        &mut self,
        disk: &D,
        step: Step,
        mut act: impl FnMut() -> Result<T, Fault>,
    ) -> Result<T, StorageError> {
        loop {
            match act() {
                Ok(done) => return Ok(done),
                Err(fault) if self.again(disk, fault) => {}
                Err(fault) => return Err(fault.at(step)),
            }
        }
    }
}

/// Un temporaire écrit et vidé. S'il n'est pas mis en place, il s'en va avec cette valeur.
pub(crate) struct Temporary<'a, D: Disk> {
    disk: &'a D,
    pub path: PathBuf,
    placed: bool,
}

impl<'a, D: Disk> Temporary<'a, D> {
    /// Écrit ce contenu dans un fichier neuf du dossier. `like` : celui qu'il remplacera, dont il prend les droits **avant** de
    /// recevoir le contenu.
    pub fn write(
        disk: &'a D,
        folder: &Path,
        bytes: &[u8],
        like: Option<&D::Dress>,
        secrecy: Secrecy,
        patience: &mut Patience,
    ) -> Result<Self, StorageError> {
        if bytes.len() > MAX_FILE {
            return Err(Fault::new(Cause::TooLarge).at(Step::Write));
        }
        let mut clashes = 0;
        let (path, mut file) = loop {
            let path = folder.join(names::temporary());
            match disk.create(&path, secrecy) {
                Ok(file) => break (path, file),
                // Un nom déjà pris : on en tire un autre.
                Err(fault) if fault.cause == Cause::Exists && clashes < 100 => clashes += 1,
                Err(fault) if patience.again(disk, fault) => {}
                Err(mut fault) => {
                    // Le chiffrement a ses propres codes : ni clé, ni règle, ni disque pour cela.
                    if secrecy == Secrecy::Encrypted && fault.cause == Cause::Other {
                        fault.cause = Cause::RightsLost;
                    }
                    return Err(fault.at(Step::Create));
                }
            }
        };
        // À partir d'ici, tout échec le retire.
        let temporary = Self {
            disk,
            path,
            placed: false,
        };
        if let Some(dress) = like {
            let put = patience.insist(disk, Step::Dress, || {
                disk.put_on(&mut file, &temporary.path, dress)
            });
            if let Err(mut error) = put {
                if matches!(error.cause, Cause::Refused | Cause::Other) {
                    error.cause = Cause::RightsLost;
                }
                drop(file);
                return Err(error);
            }
        }
        let written = disk
            .write(&mut file, bytes)
            .map_err(|fault| fault.at(Step::Write));
        let flushed = written.and_then(|()| disk.flush(&mut file).map_err(|fault| fault.at(Step::Flush)));
        // Fermé avant d'être retiré ou renommé.
        drop(file);
        flushed.map(|()| temporary)
    }

    /// Le temporaire a pris sa place : il n'y a plus rien à retirer.
    pub fn placed(mut self) {
        self.placed = true;
    }
}

impl<D: Disk> Drop for Temporary<'_, D> {
    fn drop(&mut self) {
        if !self.placed {
            // S'il résiste, le ménage le retrouvera à son nom.
            clear(self.disk, &self.path);
        }
    }
}

/// Retire un fichier à nous. Un antivirus peut le tenir un instant.
pub(crate) fn clear<D: Disk>(disk: &D, path: &Path) -> bool {
    for turn in 0..=3 {
        match disk.remove(path) {
            Ok(()) => return true,
            Err(fault) if fault.cause == Cause::Missing => return true,
            Err(fault) if fault.may_pass() && turn < 3 => disk.wait(FIRST_WAIT),
            Err(_) => return false,
        }
    }
    false
}

/// De même, quand l'utilisateur attend qu'il parte, ou compte ce qui reste : aussi patient qu'une écriture.
pub(crate) fn erase<D: Disk>(disk: &D, path: &Path, patience: &mut Patience) -> bool {
    match patience.insist(disk, Step::Remove, || disk.remove(path)) {
        Ok(()) => true,
        Err(error) => error.cause == Cause::Missing,
    }
}

/// Écrit un fichier de nos propres dossiers, où personne d'autre n'écrit. L'ancien, s'il y en a un, est remplacé d'un coup.
pub(crate) fn put<D: Disk>(
    disk: &D,
    path: &Path,
    bytes: &[u8],
    secrecy: Secrecy,
) -> Result<Kept, StorageError> {
    let mut patience = Patience::without_absence();
    let folder = path.parent().unwrap_or(Path::new(""));
    let temporary = Temporary::write(disk, folder, bytes, None, secrecy, &mut patience)?;
    let replace = || match disk.replace(&temporary.path, path) {
        Err(fault) if fault.is_unknown() => disk.replace_closed(&temporary.path, path),
        done => done,
    };
    match patience.insist(disk, Step::Replace, replace) {
        Ok(()) => temporary.placed(),
        Err(_) if arrived(disk, path, bytes) => {}
        Err(error) => return Err(error),
    }
    let fingerprint = Fingerprint::of(bytes);
    verify(disk, path, fingerprint, &mut patience)?;
    Ok(Kept {
        path: path.to_owned(),
        fingerprint,
        secrecy,
    })
}

/// Vrai si ce fichier a ce contenu, malgré un échec annoncé. Un partage qui se coupe au dernier moment peut avoir fait ce qu'on lui
/// demandait sans pouvoir le dire.
pub(crate) fn arrived<D: Disk>(disk: &D, path: &Path, bytes: &[u8]) -> bool {
    disk.read(path).is_ok_and(|(found, _guard)| found == bytes)
}

/// Relit ce qui vient d'être écrit.
pub(crate) fn verify<D: Disk>(
    disk: &D,
    path: &Path,
    expected: Fingerprint,
    patience: &mut Patience,
) -> Result<(), StorageError> {
    let (bytes, _guard) = patience.insist(disk, Step::Verify, || disk.read(path))?;
    let found = Fingerprint::of(&bytes);
    if found == expected {
        Ok(())
    } else {
        Err(Fault::new(Cause::Changed(found)).at(Step::Verify))
    }
}
