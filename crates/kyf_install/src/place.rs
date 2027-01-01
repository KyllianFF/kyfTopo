//! Où kyfTopo peut s'installer.

use crate::inventory::{INVENTORY, Inventory, LARGEST};
use crate::{Engine, Failure, Machine, NAME, Object, Places, Step, Stop};
use kyf_storage::{Cause, Disk, Entry, Fault, Kind, Step as Act, Whereabouts, is_kept, is_temporary};
use std::path::{Path, PathBuf};

/// Plus long, un chemin gênerait encore bien des programmes.
const LONGEST: usize = 200;

/// Pourquoi un dossier ne convient pas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Ce n'est pas un chemin entier, comme `C:\Outils\kyfTopo`, ou Windows garde l'un de ses noms.
    Path,
    /// Un partage.
    Share,
    /// Un disque amovible, ou que Windows ne connaît pas.
    Drive,
    /// La racine d'un disque.
    Root,
    /// Le dossier de Windows.
    Windows,
    /// Votre dossier personnel ou « Documents » eux-mêmes.
    Personal,
    /// Là où kyfTopo garde vos réglages et vos versions.
    Data,
    /// Il contient déjà autre chose.
    Occupied,
    /// Un autre compte du poste pourrait y changer le programme.
    Exposed,
    /// Windows ne dit pas où sont les dossiers de ce compte.
    Lost,
}

/// Un dossier d'installation, vu une fois.
pub(crate) struct Site {
    /// Son vrai chemin, sans lien.
    pub folder: PathBuf,
    /// Le premier dossier qui existe : lui, ou un de ceux qui le contiennent.
    pub ground: PathBuf,
    /// Ce qu'il contient.
    pub entries: Vec<Entry>,
    /// Notre inventaire, et ses octets.
    pub inventory: Option<(Inventory, Vec<u8>)>,
}

impl Site {
    /// Vrai si une ligne de ce dossier porte ce nom, comme Windows le lit.
    pub fn has(&self, name: &str) -> Option<&Entry> {
        self.entries
            .iter()
            .find(|entry| entry.name.eq_ignore_ascii_case(name))
    }

    pub fn exists(&self) -> bool {
        self.ground == self.folder
    }
}

/// Lit un chemin entier, sur un disque à lettre. Les deux barres valent autant.
pub(crate) fn whole(text: &str) -> Result<PathBuf, Refusal> {
    let text = text.trim();
    if text.starts_with(r"\\") || text.starts_with("//") {
        let is_device = text.starts_with(r"\\?\") || text.starts_with(r"\\.\");
        return Err(if is_device { Refusal::Path } else { Refusal::Share });
    }
    let (Some((drive, rest)), true) = (text.split_at_checked(3), text.chars().count() <= LONGEST) else {
        return Err(Refusal::Path);
    };
    let mut signs = drive.chars();
    let letter = signs
        .next()
        .filter(char::is_ascii_alphabetic)
        .ok_or(Refusal::Path)?;
    if signs.next() != Some(':') || !matches!(signs.next(), Some('\\' | '/')) {
        return Err(Refusal::Path);
    }
    let mut path = PathBuf::from(format!("{letter}:\\"));
    for part in rest.split(['\\', '/']).filter(|part| !part.is_empty()) {
        // Ni « .. », ni « a:flux », ni « CON », ni un nom que Windows raccourcirait.
        if !is_kept(part) {
            return Err(Refusal::Path);
        }
        path.push(part);
    }
    if path.file_name().is_none() || path.parent().is_none_or(|above| above.as_os_str().is_empty()) {
        return Err(Refusal::Root);
    }
    Ok(path)
}

/// Vrai si ces deux chemins se lisent pareil pour Windows.
pub(crate) fn same(one: &Path, other: &Path) -> bool {
    parts(one) == parts(other)
}

/// Vrai si le premier est le second, ou dedans.
fn is_within(path: &Path, folder: &Path) -> bool {
    parts(path).starts_with(&parts(folder))
}

fn parts(path: &Path) -> Vec<String> {
    let text = path.to_string_lossy().to_lowercase();
    let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
    let parts = text.split(['\\', '/']).filter(|part| !part.is_empty());
    parts.map(str::to_owned).collect()
}

/// Les dossiers où kyfTopo ne s'installe jamais. `path` : un vrai chemin. `real` : celui de chacun, qui peut être un lien.
fn forbidden(path: &Path, places: &Places, real: impl Fn(&Path) -> PathBuf) -> Result<(), Refusal> {
    if is_within(path, &real(&places.windows)) {
        return Err(Refusal::Windows);
    }
    if is_within(path, &real(&places.data())) {
        return Err(Refusal::Data);
    }
    let mut personal = [Some(&places.profile), places.documents.as_ref()]
        .into_iter()
        .flatten();
    if personal.any(|folder| same(path, &real(folder))) {
        return Err(Refusal::Personal);
    }
    Ok(())
}

impl<D: Disk, M: Machine> Engine<'_, D, M> {
    /// Dit si kyfTopo peut s'installer dans ce dossier, et où exactement : un dossier déjà occupé reçoit un sous-dossier `kyfTopo`. Rien
    /// n'est créé.
    ///
    /// # Errors
    /// [`Stop::Refused`], ou un dossier qui ne se lit pas.
    pub fn check_folder(&self, text: &str) -> Result<PathBuf, Stop> {
        Ok(self.settle(text, &self.places()?)?.folder)
    }

    /// Le dossier où s'installer, à partir de celui que l'on demande.
    pub(crate) fn settle(&self, text: &str, places: &Places) -> Result<Site, Stop> {
        let site = self.site(text, places)?;
        let is_free = |site: &Site| {
            let ours = |entry: &Entry| entry.kind == Kind::File && is_temporary(&entry.name);
            site.inventory.is_some() || site.entries.iter().all(ours)
        };
        let site = if is_free(&site) {
            site
        } else if site
            .folder
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case(NAME))
        {
            return Err(Stop::Refused(Refusal::Occupied));
        } else {
            let inside = self.site(&site.folder.join(NAME).to_string_lossy(), places)?;
            if !is_free(&inside) {
                return Err(Stop::Refused(Refusal::Occupied));
            }
            inside
        };
        self.is_ours_alone(&site)?;
        Ok(site)
    }

    /// Regarde un dossier, tel quel.
    pub(crate) fn site(&self, text: &str, places: &Places) -> Result<Site, Stop> {
        let asked = whole(text).map_err(Stop::Refused)?;
        // Le vrai chemin du premier dossier qui existe : un lien ou un nom court y mènerait ailleurs.
        let mut above = asked.ancestors().filter(|above| !above.as_os_str().is_empty());
        let found = above.find_map(|above| {
            let rest = asked.strip_prefix(above).ok()?;
            match self.disk.resolve(above) {
                Ok(real) => Some(Ok((real, rest))),
                Err(fault) if matches!(fault.cause, Cause::Missing | Cause::Unreachable) => None,
                Err(fault) => Some(Err(fault)),
            }
        });
        let (real, rest) = found
            .ok_or(Stop::Refused(Refusal::Drive))?
            .map_err(|fault| unreadable(fault, Act::Locate))?;
        let text = real.to_string_lossy().into_owned();
        let text = match text.strip_prefix(r"\\?\UNC\") {
            Some(_) => return Err(Stop::Refused(Refusal::Share)),
            None => text.strip_prefix(r"\\?\").unwrap_or(&text),
        };
        // La racine seule est permise ici : c'est ce qui la suit qui compte.
        let ground = match whole(text) {
            Err(Refusal::Root) => PathBuf::from(text),
            whole => whole.map_err(Stop::Refused)?,
        };
        let folder = if rest.as_os_str().is_empty() {
            ground.clone()
        } else {
            ground.join(rest)
        };
        match self.disk.whereabouts(&folder) {
            Whereabouts::Far => return Err(Stop::Refused(Refusal::Share)),
            Whereabouts::Unsure => return Err(Stop::Refused(Refusal::Drive)),
            _ => {}
        }
        // Un absent, ou hors d'atteinte, n'a que son nom.
        let real = |place: &Path| self.disk.resolve(place).unwrap_or_else(|_| place.to_owned());
        forbidden(&folder, places, real).map_err(Stop::Refused)?;
        let mut site = Site {
            folder,
            ground,
            entries: Vec::new(),
            inventory: None,
        };
        if site.exists() {
            let entries = self.disk.list(&site.folder);
            site.entries = entries.map_err(|fault| unreadable(fault, Act::List))?;
            site.inventory = self.inventory(&site);
        }
        Ok(site)
    }

    /// Notre inventaire, s'il est là et se lit.
    fn inventory(&self, site: &Site) -> Option<(Inventory, Vec<u8>)> {
        let entry = site.has(INVENTORY)?;
        if entry.kind != Kind::File || entry.look.size > LARGEST {
            return None;
        }
        let path = site.folder.join(INVENTORY);
        let (bytes, _guard) = self.patiently(|| self.disk.read(&path)).ok()?;
        Some((Inventory::read(&bytes)?, bytes))
    }

    /// Aucun autre compte ne peut changer ce dossier, ni le remplacer par un autre en renommant l'un de ceux qui le contiennent.
    fn is_ours_alone(&self, site: &Site) -> Result<(), Stop> {
        let others = |folder: &Path| {
            let others = self.machine.others(folder);
            others.map_err(|fault| unreadable(fault, Act::Locate))
        };
        if site.exists() && others(&site.folder)?.change {
            return Err(Stop::Refused(Refusal::Exposed));
        }
        for above in site
            .ground
            .ancestors()
            .filter(|above| !above.as_os_str().is_empty())
        {
            if others(above)?.displace {
                return Err(Stop::Refused(Refusal::Exposed));
            }
        }
        Ok(())
    }
}

fn unreadable(fault: Fault, act: Act) -> Stop {
    Stop::Failed(Failure {
        step: Step::Room,
        object: Object::Folder,
        error: fault.at(act),
        is_restored: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_chemin_se_lit_ou_se_refuse() {
        let good = Path::new("D:\\").join("Mes outils").join("kyfTopo");
        for text in [
            r"D:\Mes outils\kyfTopo",
            "D:/Mes outils/kyfTopo/",
            r" D:\\Mes outils\kyfTopo ",
        ] {
            assert_eq!(whole(text), Ok(good.clone()), "{text}");
        }
        for (text, refusal) in [
            (r"\\serveur\partage\kyfTopo", Refusal::Share),
            ("//serveur/partage", Refusal::Share),
            (r"\\?\C:\kyfTopo", Refusal::Path),
            (r"\\.\C:\kyfTopo", Refusal::Path),
            (r"C:\", Refusal::Root),
            ("C:/", Refusal::Root),
            ("", Refusal::Path),
            ("C:", Refusal::Path),
            ("C:kyfTopo", Refusal::Path),
            (r"\kyfTopo", Refusal::Path),
            ("kyfTopo", Refusal::Path),
            (r"1:\kyfTopo", Refusal::Path),
            ("é:\\a", Refusal::Path),
            (r"C:\a\..\Windows", Refusal::Path),
            (r"C:\a\.", Refusal::Path),
            (r"C:\kyfTopo:flux", Refusal::Path),
            (r"C:\CON\kyfTopo", Refusal::Path),
            (r"C:\nul.txt", Refusal::Path),
            (r"C:\kyfTopo.", Refusal::Path),
            (r"C:\a \b", Refusal::Path),
            (r"C:\a*b", Refusal::Path),
        ] {
            assert_eq!(whole(text), Err(refusal), "{text}");
        }
        assert_eq!(whole(&format!(r"C:\{}", "a".repeat(200))), Err(Refusal::Path));
    }

    #[test]
    fn deux_chemins_se_comparent_comme_windows() {
        assert!(same(Path::new(r"C:\Users\É"), Path::new(r"\\?\c:/users/é/")));
        assert!(is_within(Path::new(r"C:\a\b"), Path::new(r"C:\A")));
        assert!(!is_within(Path::new(r"C:\ab"), Path::new(r"C:\a")));
    }
}
