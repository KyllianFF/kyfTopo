//! Un dossier de petits fichiers à nous, dans les données locales : la liste des récents, leurs aperçus, les réglages. Plusieurs
//! fenêtres le partagent.

use crate::write::{Patience, erase, put};
use crate::{Cause, Disk, Fault, Kind, Secrecy, Step, StorageError};
use std::path::PathBuf;
use std::time::Duration;

/// Le fichier du verrou. Il reste vide.
const LOCK: &str = "verrou";
/// Dix secondes en tout. Une autre fenêtre ne le garde que le temps d'écrire, mais un disque chargé y met parfois plus d'une seconde, et
/// passer outre lui perdrait une ligne. Personne n'attend ce fil.
const TRIES: u32 = 500;
const WAIT: Duration = Duration::from_millis(20);

/// Ce dossier. Rien n'est créé avant la première écriture.
#[derive(Clone, Debug)]
pub struct Drawer {
    root: PathBuf,
}

impl Drawer {
    /// Dans ce dossier-là.
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    /// Lit un fichier. `None` : il n'y est pas.
    ///
    /// # Errors
    /// Il y est peut-être, mais ne se lit pas : ne pas écrire par-dessus.
    pub fn read<D: Disk>(&self, disk: &D, name: &str) -> Result<Option<Vec<u8>>, StorageError> {
        let path = self.path(name, Step::Read)?;
        let mut patience = Patience::without_absence();
        match patience.insist(disk, Step::Read, || disk.read(&path)) {
            Ok((bytes, _guard)) => Ok(Some(bytes)),
            // Le fichier manque, ou son dossier.
            Err(error) if matches!(error.cause, Cause::Missing | Cause::Unreachable) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Lit un fichier qui doit être petit. `None` : il n'y est pas.
    ///
    /// # Errors
    /// [`Cause::TooLarge`] au-delà de `most` octets : il n'est alors pas lu. Sinon, comme [`Drawer::read`].
    pub fn read_at_most<D: Disk>(
        &self,
        disk: &D,
        name: &str,
        most: usize,
    ) -> Result<Option<Vec<u8>>, StorageError> {
        let path = self.path(name, Step::Read)?;
        let too_large = || Fault::new(Cause::TooLarge).at(Step::Read);
        if disk.look(&path).is_ok_and(|look| look.size > most as u64) {
            return Err(too_large());
        }
        match self.read(disk, name)? {
            // Il a pu grossir depuis.
            Some(bytes) if bytes.len() > most => Err(too_large()),
            read => Ok(read),
        }
    }

    /// Donne un autre nom à un fichier, libre : celui qu'il quitte peut être repris.
    ///
    /// # Errors
    /// [`Cause::Exists`] si ce nom est pris. Rien n'a bougé.
    pub fn set_aside<D: Disk>(&self, disk: &D, name: &str, other: &str) -> Result<(), StorageError> {
        let (from, to) = (self.path(name, Step::Keep)?, self.path(other, Step::Keep)?);
        Patience::without_absence().insist(disk, Step::Keep, || disk.place(&from, &to))
    }

    /// Le temps de lire puis d'écrire, une seule fenêtre à la fois. `None` si une autre ne le rend pas, ou si ce disque n'a pas de
    /// verrou : mieux vaut alors écrire quand même, au risque de perdre une ligne, que ne plus rien garder. Une fenêtre morte n'en
    /// retient jamais.
    pub fn hold<D: Disk>(&self, disk: &D) -> Option<D::Lock> {
        disk.make_folder(&self.root).ok()?;
        for _ in 0..TRIES {
            match disk.lock(&self.root.join(LOCK), true) {
                Ok(Some(lock)) => return Some(lock),
                Ok(None) => disk.wait(WAIT),
                Err(fault) if fault.may_pass() => disk.wait(WAIT),
                Err(_) => return None,
            }
        }
        None
    }

    /// Écrit un fichier, d'un seul coup. S'il a déjà ce contenu, rien ne change.
    ///
    /// # Errors
    /// L'ancien est intact.
    pub fn write<D: Disk>(&self, disk: &D, name: &str, bytes: &[u8]) -> Result<(), StorageError> {
        let path = self.path(name, Step::Write)?;
        if disk.read(&path).is_ok_and(|(found, _guard)| found == bytes) {
            return Ok(());
        }
        disk.make_folder(&self.root)
            .map_err(|fault| fault.at(Step::Create))?;
        put(disk, &path, bytes, Secrecy::Ordinary)?;
        Ok(())
    }

    /// Retire un fichier. Vrai s'il n'y est plus.
    pub fn remove<D: Disk>(&self, disk: &D, name: &str) -> bool {
        self.path(name, Step::Remove)
            .is_ok_and(|path| erase(disk, &path, &mut Patience::without_absence()))
    }

    /// Le nom de ses fichiers : ni les dossiers, ni les liens. Vide s'il n'existe pas encore. Les temporaires oubliés s'en vont d'abord.
    pub fn names<D: Disk>(&self, disk: &D) -> Vec<String> {
        let _ = crate::tidy(disk, &self.root);
        let entries = disk.list(&self.root).unwrap_or_default().into_iter();
        entries
            .filter(|entry| entry.kind == Kind::File && is_simple(&entry.name))
            .map(|entry| entry.name)
            .collect()
    }

    /// Retire tous nos temporaires, même récents. Une autre fenêtre est peut-être en train d'en écrire un : tenir le verrou, sauf si elle
    /// peut échouer sans rien perdre.
    pub fn sweep<D: Disk>(&self, disk: &D) {
        let _ = crate::tidy::sweep(disk, &self.root, Duration::ZERO);
    }

    /// Un nom ne sort jamais de ce dossier.
    fn path(&self, name: &str, step: Step) -> Result<PathBuf, StorageError> {
        if is_simple(name) {
            Ok(self.root.join(name))
        } else {
            Err(Fault::new(Cause::Name).at(step))
        }
    }
}

/// Des lettres et des chiffres simples, avec une extension : ni chemin, ni lecteur, ni flux.
fn is_simple(name: &str) -> bool {
    let is_word =
        |part: &str| !part.is_empty() && part.bytes().all(|one| one.is_ascii_alphanumeric() || one == b'-');
    name.split_once('.')
        .is_some_and(|(stem, end)| is_word(stem) && is_word(end))
}

#[cfg(test)]
mod tests {
    use super::is_simple;

    #[test]
    fn un_nom_ne_sort_jamais_de_son_dossier() {
        for good in ["recents.json", "0a1b2c.kyftopo", "un-nom.x"] {
            assert!(is_simple(good), "{good}");
        }
        for bad in [
            "", ".", "..", "a", "a.", ".a", "a.b.c", "../a.b", "a/b.c", r"a\b.c", "a:b.c", "C:a.b", "*.b",
            "a b.c", "é.c",
        ] {
            assert!(!is_simple(bad), "{bad}");
        }
    }
}
