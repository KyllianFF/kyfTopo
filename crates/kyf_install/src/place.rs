//! Où kyfTopo peut s'installer.

use crate::inventory::{INVENTORY, Inventory, LARGEST, aside_object, is_ours};
use crate::journal::Known;
use crate::{Engine, Failure, Item, Machine, NAME, Object, Places, Step, Stop};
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
    /// Le dossier des programmes de ce compte est ouvert à d'autres, ou n'est pas sur ce poste : le désinstallateur ne pourrait pas y
    /// travailler, et kyfTopo ne se retirerait plus.
    Programs,
    /// Windows ne dit pas où sont les dossiers de ce compte.
    Lost,
}

/// Un dossier d'installation, vu une fois.
pub(crate) struct Site<A> {
    /// Son vrai chemin, sans lien.
    pub folder: PathBuf,
    /// Le premier dossier qui existe : lui, ou un de ceux qui le contiennent.
    pub ground: PathBuf,
    /// Tant qu'il est tenu, ce premier dossier reste où il est.
    pub anchor: Option<A>,
    /// Ce qu'il contient.
    pub entries: Vec<Entry>,
    /// Notre inventaire, et ses octets.
    pub inventory: Option<(Inventory, Vec<u8>)>,
    /// Lequel c'était : un autre mis à sa place ne se remplace pas et ne s'efface pas.
    pub known: Option<Known>,
    /// Ceux de nos fichiers que l'inventaire reconnaît. Cherchés seulement s'il n'est pas fini.
    pub placed: Vec<Item>,
}

impl<A> Site<A> {
    /// Vrai si une ligne de ce dossier porte ce nom, comme Windows le lit.
    pub fn has(&self, name: &str) -> Option<&Entry> {
        self.entries
            .iter()
            .find(|entry| entry.name.eq_ignore_ascii_case(name))
    }

    /// Un dossier que l'on ne peut pas atteindre : on n'en sait que le nom.
    pub fn away(folder: &str) -> Self {
        Self {
            folder: PathBuf::from(folder),
            ground: PathBuf::new(),
            anchor: None,
            entries: Vec::new(),
            inventory: None,
            known: None,
            placed: Vec::new(),
        }
    }

    /// kyfTopo y est, entier ou en partie. Un inventaire seul n'installe rien : ce qui est à côté est venu depuis.
    pub fn is_installed(&self) -> bool {
        let inventory = self.inventory.as_ref();
        inventory.is_some_and(|(inventory, _)| inventory.is_finished || !self.placed.is_empty())
    }

    /// Rien, ou seulement les restes d'une installation : ses temporaires, son inventaire seul, et ce qu'elle a gardé à côté.
    pub fn is_bare(&self) -> bool {
        self.holds_only(|name| self.inventory.is_some() && name.eq_ignore_ascii_case(INVENTORY))
    }

    fn holds_only(&self, also: impl Fn(&str) -> bool) -> bool {
        self.entries.iter().all(|Entry { name, kind, .. }| {
            *kind == Kind::File && (is_temporary(name) || aside_object(name).is_some() || also(name))
        })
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
    pub(crate) fn settle(&self, text: &str, places: &Places) -> Result<Site<M::Anchor>, Stop> {
        let site = self.site(text, places)?;
        let is_named = |site: &Site<_>| {
            let name = site.folder.file_name();
            name.is_some_and(|name| name.eq_ignore_ascii_case(NAME))
        };
        // Dans un dossier à notre nom, un fichier qui porte l'un des nôtres se garde à côté. Ailleurs, ce dossier est à quelqu'un.
        let is_free = |site: &Site<_>| {
            site.is_installed() || site.is_bare() || (is_named(site) && site.holds_only(is_ours))
        };
        let site = if is_free(&site) {
            site
        } else if is_named(&site) {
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

    /// Regarde un dossier, tel quel, et le tient.
    pub(crate) fn site(&self, text: &str, places: &Places) -> Result<Site<M::Anchor>, Stop> {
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
        let anchor = self.keep(&ground).map_err(|fault| unreadable(fault, Act::Lock))?;
        let mut site = Site {
            folder,
            ground,
            anchor: Some(anchor),
            entries: Vec::new(),
            inventory: None,
            known: None,
            placed: Vec::new(),
        };
        if site.exists() {
            let entries = self.disk.list(&site.folder);
            site.entries = entries.map_err(|fault| unreadable(fault, Act::List))?;
            if let Some((inventory, bytes, known)) = self.inventory(&site) {
                if !inventory.is_finished {
                    site.placed = self.placed(&site, &inventory);
                }
                (site.inventory, site.known) = (Some((inventory, bytes)), Some(known));
            }
        }
        Ok(site)
    }

    /// Tient un dossier, puis s'assure que c'est toujours celui-là : il a pu changer juste avant.
    pub(crate) fn keep(&self, folder: &Path) -> Result<M::Anchor, Fault> {
        let anchor = self.patiently(|| self.machine.keep_folder(folder))?;
        self.is_in_place(folder)?;
        Ok(anchor)
    }

    /// Ce chemin mène encore à ce dossier, sans lien.
    pub(crate) fn is_in_place(&self, folder: &Path) -> Result<(), Fault> {
        if same(&self.disk.resolve(folder)?, folder) {
            Ok(())
        } else {
            Err(Fault::new(Cause::Unreachable))
        }
    }

    /// Le dossier où le désinstallateur posera sa copie, tenu. Derrière un lien, c'est le vrai qui compte.
    ///
    /// Pour un compte seul : « Pour tous » n'aura pas de copie.
    pub(crate) fn relay_site(&self, places: &Places) -> Result<Site<M::Anchor>, Stop> {
        let site = self.site(&places.programs().to_string_lossy(), places);
        let site = site.and_then(|site| self.is_ours_alone(&site).map(|()| site));
        site.map_err(|stop| match stop {
            Stop::Refused(_) => Stop::Refused(Refusal::Programs),
            stop => stop,
        })
    }

    /// Notre inventaire, s'il est là et se lit.
    fn inventory(&self, site: &Site<M::Anchor>) -> Option<(Inventory, Vec<u8>, Known)> {
        let entry = site.has(INVENTORY)?;
        if entry.kind != Kind::File || entry.look.size > LARGEST {
            return None;
        }
        let path = site.folder.join(INVENTORY);
        // Désigné avant d'être lu.
        let known = self.known(&path).ok()?;
        let (bytes, _guard) = self.patiently(|| self.disk.read(&path)).ok()?;
        Some((Inventory::read(&bytes)?, bytes, known))
    }

    /// Ceux de nos fichiers qui sont là. Dans le doute, celui qui ne se lit pas en est un.
    fn placed(&self, site: &Site<M::Anchor>, inventory: &Inventory) -> Vec<Item> {
        let is_placed = |item: &Item| {
            let is_file = site
                .has(item.name())
                .is_some_and(|entry| entry.kind == Kind::File);
            is_file
                && match self.patiently(|| self.disk.read(&site.folder.join(item.name()))) {
                    Ok((bytes, _guard)) => inventory.knows(*item, &bytes),
                    Err(fault) => fault.cause != Cause::Missing,
                }
        };
        Item::ALL.into_iter().filter(is_placed).collect()
    }

    /// Aucun autre compte ne peut changer ce dossier, ni le remplacer par un autre en renommant l'un de ceux qui le contiennent.
    fn is_ours_alone(&self, site: &Site<M::Anchor>) -> Result<(), Stop> {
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
        aside: Vec::new(),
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
