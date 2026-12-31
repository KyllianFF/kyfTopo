//! Le ménage des temporaires oubliés par un arrêt brutal.

use crate::write::clear;
use crate::{Disk, Fault, Kind, names};
use std::path::Path;
use std::time::Duration;

/// Plus jeune, un temporaire peut être celui d'un autre poste, en train d'écrire.
const FORGOTTEN: Duration = Duration::from_secs(24 * 60 * 60);

/// Retire d'un dossier nos temporaires vieux d'un jour, et rend leur nombre. Ni les dossiers, ni les liens, ni rien d'autre ne
/// sont touchés, et aucun sous-dossier n'est lu.
///
/// # Errors
/// Le dossier n'a pas pu être lu. Un temporaire qui résiste attend le ménage suivant.
pub fn tidy<D: Disk>(disk: &D, folder: &Path) -> Result<usize, Fault> {
    sweep(disk, folder, FORGOTTEN)
}

/// Le même ménage, avec un autre âge.
pub(crate) fn sweep<D: Disk>(disk: &D, folder: &Path, age: Duration) -> Result<usize, Fault> {
    let now = disk.now();
    let entries = disk.list(folder)?;
    let old = entries.iter().filter(|entry| {
        entry.kind == Kind::File
            && names::is_temporary(&entry.name)
            // Une date à venir donne un âge nul : l'horloge d'un des deux postes se trompe.
            && now.saturating_sub(entry.look.modified) >= age
    });
    Ok(old.filter(|entry| clear(disk, &folder.join(&entry.name))).count())
}
