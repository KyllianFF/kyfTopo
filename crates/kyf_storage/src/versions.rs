//! Les versions : des états entiers, gardés à part avant d'être remplacés ou écartés.

use crate::write::{Kept, Patience, clear, put};
use crate::{Cause, Disk, Entry, Fault, Fingerprint, Kind, Secrecy, Step, StorageError};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Les dernières versions d'un schéma, toutes gardées.
const LAST: usize = 50;
/// Ensuite, une par jour, pendant tant de jours.
const DAYS: i64 = 30;
/// La place des versions, tous schémas réunis : voir [`Versions::trim`].
pub const VERSIONS_ROOM: u64 = 500 * 1024 * 1024;
/// Les dossiers des schémas sans fichier : `unnamed-0123456789abcdef`, un pour chacun. Seul, c'était le dossier de tous.
const UNNAMED: &str = "unnamed";

/// À qui sont des versions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner<'a> {
    /// Un fichier, par son vrai chemin : [`crate::OpenFile::target`].
    File(&'a Path),
    /// Un schéma sans fichier, par le chemin de sa copie de reprise. Il ne sert qu'une fois : ni l'un ni l'autre ne se confondent.
    Draft(&'a Path),
}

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
    const ALL: [Self; 5] = [
        Self::Opened,
        Self::SetAside,
        Self::Working,
        Self::GoingBack,
        Self::Removing,
    ];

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
    /// Vrai si elle vient d'un autre fichier, dont les versions se sont jointes à celles-ci : voir [`Versions::follow`].
    pub is_joined: bool,
}

impl Version {
    /// Ce qui la désigne, à quelque place qu'elle soit : son nom d'origine.
    pub fn first_name(&self) -> String {
        match self.name.rsplit_once(JOINED) {
            Some((start, end)) if self.is_joined => format!("{start}{end}"),
            _ => self.name.clone(),
        }
    }

    /// Son nom à sa nouvelle place.
    fn name_at(&self, is_joining: bool) -> String {
        match self.name.rsplit_once('-') {
            Some((start, end)) if is_joining && !self.is_joined => format!("{start}{JOINED}-{end}"),
            _ => self.name.clone(),
        }
    }

    /// Vrai si elle est datée d'après maintenant, plus que deux horloges ne s'écartent.
    fn is_ahead(&self, now: Duration) -> bool {
        self.taken > now + MARGIN
    }
}

/// Ce qu'a donné l'effacement des versions d'un fichier.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Erased {
    /// Combien sont parties.
    pub gone: usize,
    /// Combien sont encore là.
    pub left: usize,
}

/// Ce qu'une horloge peut avancer sur une autre, d'un poste ou d'une fenêtre à l'autre. Une version datée de plus tard que cela vient
/// d'une horloge remise à l'heure depuis. Et ce qui a moins d'une minute vient d'être gardé : le ménage n'y touche pas.
const MARGIN: Duration = Duration::from_secs(60);

/// Le mot de plus, dans le nom d'une version venue d'une autre place.
const JOINED: &str = "-joined";

/// Le dossier des versions, dans les données locales : un dossier par fichier, une copie entière par état.
///
/// Un nom de version dit sa date et sa raison : `001798700000-opened-0123456789abcdef.kyftopo`. Le dossier porte l'empreinte du
/// chemin d'origine, pas ce chemin. `-opened-joined-` : elle vient d'une autre place, et cède la sienne à celles qui étaient là.
#[derive(Clone, Debug)]
pub struct Versions {
    root: PathBuf,
}

impl Versions {
    /// Rien n'est créé avant la première version.
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    /// Garde un état. Un état déjà gardé pour la même raison ne l'est pas deux fois de suite : seule la dernière version est sûre de
    /// rester ([`Versions::trim`]). `secrecy` : celle de ce qu'on copie ([`crate::OpenFile::secrecy`], ou celle d'un reste).
    ///
    /// # Errors
    /// La version n'est pas sûre : il ne faut alors ni remplacer ni retirer ce qu'elle copiait.
    pub fn keep<D: Disk>(
        &self,
        disk: &D,
        owner: Owner<'_>,
        reason: Reason,
        bytes: &[u8],
        secrecy: Secrecy,
    ) -> Result<Kept, StorageError> {
        let folder = self.folder(owner);
        let mut patience = Patience::without_absence();
        patience.insist(disk, Step::Create, || disk.make_folder(&folder))?;
        let fingerprint = Fingerprint::of(bytes);
        let end = format!("-{}-{}.kyftopo", reason.word(), fingerprint.short());
        let entries = patience.insist(disk, Step::List, || disk.list(&folder))?;
        // Une copie en clair ne vaut pas pour un fichier chiffré, ni une copie datée d'après maintenant : elle partirait d'abord.
        let now = disk.now();
        let last = versions_in(entries)
            .into_iter()
            .find(|last| !last.is_ahead(now) && !last.is_joined);
        if let Some(last) = last.filter(|last| last.name.ends_with(&end) && last.secrecy >= secrecy) {
            // Relu en entier : une copie abîmée ne compte pas.
            let path = folder.join(&last.name);
            if disk.read(&path).is_ok_and(|(found, _)| found == bytes) {
                return Ok(Kept {
                    path,
                    fingerprint,
                    secrecy: last.secrecy,
                });
            }
        }
        let path = folder.join(format!("{:012}{end}", disk.now().as_secs()));
        let _ = crate::tidy(disk, &folder);
        put(disk, &path, bytes, secrecy)
    }

    /// Déplace un de nos fichiers parmi les versions. Rien n'est recopié : cela marche sur un disque plein, et il reste chiffré s'il
    /// l'est. En cas d'échec, il est toujours là.
    pub(crate) fn take_in<D: Disk>(
        &self,
        disk: &D,
        owner: Owner<'_>,
        reason: Reason,
        path: &Path,
    ) -> Result<(), StorageError> {
        let bytes = match disk.read(path) {
            Ok((bytes, _guard)) => bytes,
            Err(fault) if is_gone(fault) => return Ok(()),
            Err(fault) => return Err(fault.at(Step::Read)),
        };
        let folder = self.folder(owner);
        // Il existe peut-être : c'est le déplacement qui compte.
        let _ = disk.make_folder(&folder);
        let end = format!("-{}-{}.kyftopo", reason.word(), Fingerprint::of(&bytes).short());
        let to = folder.join(format!("{:012}{end}", disk.now().as_secs()));
        let mut patience = Patience::without_absence();
        let moved = patience.insist(disk, Step::Replace, || disk.place(path, &to));
        if disk.look(path).is_err_and(is_gone) {
            return Ok(());
        }
        moved
    }

    /// Relit une version, « l'état d'ouverture » par exemple.
    ///
    /// # Errors
    /// Elle a disparu, ou n'est plus ce qui avait été gardé.
    pub fn read<D: Disk>(&self, disk: &D, kept: &Kept) -> Result<Vec<u8>, StorageError> {
        let (bytes, _guard) = disk.read(&kept.path).map_err(|fault| fault.at(Step::Read))?;
        let found = Fingerprint::of(&bytes);
        if found != kept.fingerprint {
            return Err(Fault::new(Cause::Changed(found)).at(Step::Read));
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
        let origin = origin.to_owned();
        let all = self.list(disk, &origin).unwrap_or_default().into_iter();
        all.filter_map(move |version| {
            let bytes = self.read_one(disk, &origin, &version).ok()?;
            Some((version.taken, version.secrecy, bytes))
        })
    }

    /// Les versions gardées de ce fichier, la plus récente d'abord, sans en lire aucune.
    ///
    /// # Errors
    /// Leur dossier ne se laisse pas lire. S'il n'existe pas, il n'y en a aucune.
    pub fn list<D: Disk>(&self, disk: &D, origin: &Path) -> Result<Vec<Version>, StorageError> {
        let folder = self.folder(Owner::File(origin));
        let mut patience = Patience::without_absence();
        match patience.insist(disk, Step::List, || disk.list(&folder)) {
            Ok(entries) => Ok(versions_in(entries)),
            Err(error) if says_gone(error.cause, error.system) => Ok(Vec::new()),
            Err(error) => Err(error),
        }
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
        // Ce nom ne sort pas de son dossier.
        let Some(named) = Named::parse(&version.name) else {
            return Err(Fault::new(Cause::Name).at(Step::Read));
        };
        let path = self.folder(Owner::File(origin)).join(&version.name);
        let mut patience = Patience::without_absence();
        let (bytes, _guard) = patience.insist(disk, Step::Read, || disk.read(&path))?;
        let found = Fingerprint::of(&bytes);
        if found.short() != named.print {
            return Err(Fault::new(Cause::Changed(found)).at(Step::Read));
        }
        Ok(bytes)
    }

    /// Retire ce qui est de trop, pour tous les fichiers : les 50 dernières restent, puis une par jour sur 30 jours, et `room` octets en tout.
    /// Ce qui vient d'être gardé reste toujours. Une version datée d'après maintenant ne compte pas parmi les 50, et part d'abord quand la
    /// place manque : son horloge avançait. Celles qui se sont jointes aux autres n'ont que ce que les autres laissent.
    ///
    /// La dernière d'un fichier reste toujours. Celle d'un schéma sans fichier peut s'en aller, si la place manque : rien n'en limite le
    /// nombre. Ne touche qu'à des noms de versions. `day` : le numéro du jour d'une date, à l'heure du poste. Sa dernière version le
    /// représente.
    pub fn trim<D: Disk>(&self, disk: &D, room: u64, day: &dyn Fn(Duration) -> i64) {
        let now = disk.now();
        let today = day(now);
        let folders = disk.list(&self.root).unwrap_or_default().into_iter();
        let folders = folders.filter(|entry| entry.kind == Kind::Folder && is_folder(&entry.name));
        // Celles qui restent, sauf la dernière de chaque fichier : de quoi rendre de la place.
        let (mut spare, mut total) = (Vec::new(), 0);
        for folder in folders {
            let is_draft = !is_print(&folder.name);
            let folder = self.root.join(folder.name);
            let mut days = HashSet::new();
            let all = versions_in(disk.list(&folder).unwrap_or_default());
            let (ahead, mut all): (Vec<_>, Vec<_>) = all.into_iter().partition(|one| one.is_ahead(now));
            // Elles ne font partir aucune de celles qui étaient là : elles viennent après.
            all.sort_by_key(|one| one.is_joined);
            all.extend(ahead);
            for (rank, version) in all.into_iter().enumerate() {
                let is_ahead = version.is_ahead(now);
                let is_new = !is_ahead && now.saturating_sub(version.taken) < MARGIN;
                let day = day(version.taken);
                let is_first = !is_ahead && days.insert(day);
                let is_kept = is_ahead || is_new || rank < LAST || (is_first && today - day < DAYS);
                let path = folder.join(&version.name);
                if !is_kept && clear(disk, &path) {
                    continue;
                }
                total += version.size;
                if !is_new && (rank > 0 || is_draft) {
                    spare.push((!is_ahead, version.taken, version.size, path));
                }
            }
        }
        spare.sort_unstable();
        for (.., size, path) in spare {
            if total <= room {
                return;
            }
            if clear(disk, &path) {
                total -= size;
            }
        }
    }

    /// Le fichier `from` est maintenant `to` : ses versions y vont. S'il y en avait déjà là, elles s'y joignent sans rien écraser ni faire
    /// partir ; une version gardée des deux côtés n'y est qu'une fois.
    ///
    /// À n'appeler que si c'est bien le même schéma.
    ///
    /// # Errors
    /// L'une d'elles ne se déplace pas : celles qui la précèdent reviennent à l'ancienne place. Aucune n'est perdue.
    pub fn follow<D: Disk>(&self, disk: &D, from: &Path, to: &Path) -> Result<(), StorageError> {
        let (old, new) = (self.folder(Owner::File(from)), self.folder(Owner::File(to)));
        let all = self.list(disk, from)?;
        if old == new || all.is_empty() {
            return Ok(());
        }
        let is_joining = !self.list(disk, to)?.is_empty();
        let mut patience = Patience::without_absence();
        patience.insist(disk, Step::Create, || disk.make_folder(&new))?;
        let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
        for version in all {
            let here = old.join(&version.name);
            if is_joining && Self::is_same(disk, &here, &new.join(&version.name), version.secrecy) {
                clear(disk, &here);
                continue;
            }
            let there = new.join(version.name_at(is_joining));
            let done = patience.insist(disk, Step::Replace, || disk.place(&here, &there));
            match done {
                Ok(()) => moved.push((here, there)),
                // Une réponse perdue : c'était fait, ou une autre fenêtre l'a retirée.
                Err(_) if disk.look(&here).is_err_and(is_gone) => moved.push((here, there)),
                // Elle y est déjà venue.
                Err(error) if error.cause == Cause::Exists => {
                    if Self::is_same(disk, &here, &there, version.secrecy) {
                        clear(disk, &here);
                    }
                }
                Err(error) => {
                    for (here, there) in moved.iter().rev() {
                        let mut patience = Patience::without_absence();
                        let _ = patience.insist(disk, Step::Replace, || disk.place(there, here));
                    }
                    return Err(error);
                }
            }
        }
        // Vide, il ne sert plus. S'il ne l'est pas, le système le garde.
        let _ = crate::tidy(disk, &old);
        let _ = disk.remove_folder(&old);
        Ok(())
    }

    /// Vrai si la seconde a le même contenu que la première, et au moins cette protection.
    fn is_same<D: Disk>(disk: &D, here: &Path, there: &Path, secrecy: Secrecy) -> bool {
        let read = |path: &Path| disk.read(path).map(|(bytes, _guard)| bytes).ok();
        disk.look(there).is_ok_and(|look| look.secrecy >= secrecy)
            && read(here).is_some_and(|own| read(there) == Some(own))
    }

    /// « Supprimer pour de bon » : efface toutes les versions de ce fichier.
    pub fn erase<D: Disk>(&self, disk: &D, origin: &Path) -> Erased {
        let _ = (disk, self.folder(Owner::File(origin)));
        Erased::default()
    }

    /// Windows ne distingue pas les majuscules : le même fichier a toujours le même dossier.
    fn folder(&self, owner: Owner<'_>) -> PathBuf {
        let print = |path: &Path| Fingerprint::of(path.to_string_lossy().to_lowercase().as_bytes()).short();
        self.root.join(match owner {
            Owner::File(path) => print(path),
            Owner::Draft(path) => format!("{UNNAMED}-{}", print(path)),
        })
    }
}

/// Vrai si ce que l'on cherche n'est plus là. 3 : c'est ainsi que Windows dit que son dossier non plus.
fn says_gone(cause: Cause, system: Option<u32>) -> bool {
    cause == Cause::Missing || system == Some(3)
}

fn is_gone(fault: Fault) -> bool {
    says_gone(fault.cause, fault.system)
}

/// Ce que dit un nom de version.
struct Named<'a> {
    taken: u64,
    reason: &'a str,
    print: &'a str,
}

impl<'a> Named<'a> {
    /// `None` : ce fichier n'est pas une version, ou son nom sort de son dossier.
    fn parse(name: &'a str) -> Option<Self> {
        let (taken, rest) = name.strip_suffix(".kyftopo")?.split_once('-')?;
        let (reason, print) = rest.rsplit_once('-')?;
        let is_word = !reason.is_empty() && reason.bytes().all(|one| one.is_ascii_lowercase() || one == b'-');
        let is_date = taken.len() >= 12 && taken.bytes().all(|one| one.is_ascii_digit());
        (is_word && is_date && is_print(print)).then_some(())?;
        let taken = taken.parse().ok()?;
        Some(Self { taken, reason, print })
    }
}

/// Seize chiffres hexadécimaux, comme [`Fingerprint::short`].
fn is_print(text: &str) -> bool {
    text.len() == 16 && text.bytes().all(|one| matches!(one, b'0'..=b'9' | b'a'..=b'f'))
}

/// Vrai pour le nom d'un de nos dossiers.
fn is_folder(name: &str) -> bool {
    let of_draft = |rest: &str| rest.is_empty() || rest.strip_prefix('-').is_some_and(is_print);
    is_print(name) || name.strip_prefix(UNNAMED).is_some_and(of_draft)
}

/// Les versions parmi ces lignes, la plus récente d'abord.
fn versions_in(entries: Vec<Entry>) -> Vec<Version> {
    let entries = entries.into_iter().filter(|entry| entry.kind == Kind::File);
    let mut all: Vec<Version> = entries
        .filter_map(|entry| {
            let named = Named::parse(&entry.name)?;
            let own = named.reason.strip_suffix(JOINED);
            Some(Version {
                taken: Duration::from_secs(named.taken),
                reason: Reason::ALL
                    .into_iter()
                    .find(|reason| reason.word() == own.unwrap_or(named.reason)),
                size: entry.look.size,
                secrecy: entry.look.secrecy,
                is_joined: own.is_some(),
                name: entry.name,
            })
        })
        .collect();
    all.sort_unstable_by(|a, b| (b.taken, &b.name).cmp(&(a.taken, &a.name)));
    all
}

#[cfg(test)]
mod tests {
    use super::Named;

    #[test]
    fn seul_un_nom_de_version_en_est_un() {
        for good in [
            "001798700000-opened-0123456789abcdef.kyftopo",
            "001798700000-un-autre-mot-0123456789abcdef.kyftopo",
        ] {
            assert!(Named::parse(good).is_some(), "{good}");
        }
        for bad in [
            "",
            "a.kyftopo",
            "001798700000-opened-0123456789abcdef.kyftopo.tmp",
            "001798700000-opened-0123456789ABCDEF.kyftopo",
            "001798700000-opened-0123.kyftopo",
            "001798700000--0123456789abcdef.kyftopo",
            "1798700000-opened-0123456789abcdef.kyftopo",
            "+01798700000-opened-0123456789abcdef.kyftopo",
            "001798700000-../../x-0123456789abcdef.kyftopo",
            "../001798700000-opened-0123456789abcdef.kyftopo",
            "001798700000-*-0123456789abcdef.kyftopo",
            "99999999999999999999999-opened-0123456789abcdef.kyftopo",
        ] {
            assert!(Named::parse(bad).is_none(), "{bad}");
        }
    }
}
