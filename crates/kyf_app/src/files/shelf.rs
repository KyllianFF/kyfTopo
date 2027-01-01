//! Ce que ce poste garde des schémas, en plus de leurs fichiers : la liste des récents, leur dernier dessin, leurs versions.

use super::jobs::Hidden;
use super::recents::Recents;
use super::unfinished::Unfinished;
use super::{Failure, Saving, Work, open, shown_name, shown_path};
use crate::file_texts::Moment;
use crate::plan::Version as Revision;
use crate::session::Session;
use crate::settings::{ALL_KEPT, SettingsFile};
use kyf_storage::{
    Cause, Disk, Erased, Fingerprint, Owner, Reason, Secrecy, Step, StorageError, VERSIONS_ROOM, Version,
    Versions, Weight, Whereabouts as Found,
};
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Component, Path, PathBuf, Prefix};
use std::time::Duration;

/// Les schémas gardés dans la liste, au plus, sans compter ceux qui sont épinglés. Autant de lignes de plus, au plus, ne mènent qu'à des
/// versions restées à une ancienne place.
pub const MAX_RECENTS: usize = 30;

/// Désigne une ligne des récents : le même fichier a toujours le même, d'un lancement à l'autre.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RecentId(Fingerprint);

impl RecentId {
    /// Celui de ce fichier. Windows ne distingue pas les majuscules.
    pub fn of(path: &Path) -> Self {
        let path = shown_path(path).to_string_lossy().to_lowercase();
        Self(Fingerprint::of(path.as_bytes()))
    }
}

/// Pour un nom de fichier : 32 chiffres suffisent.
impl fmt::Display for RecentId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:.32}", self.0.to_string())
    }
}

/// Ce que l'on sait de la place d'un fichier récent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whereabouts {
    /// Rien à dire : il est sur ce poste, ou sur un lecteur amovible que l'on n'a pas regardé.
    Here,
    /// Dans un dossier partagé : lu seulement au clic.
    Shared,
    /// Dans un dossier en ligne, sans copie sur ce poste.
    Online,
    /// Il n'est plus à sa place. Vrai si son dossier manque aussi.
    Missing(bool),
    /// Sa place n'a pas répondu au dernier clic : on n'en sait rien.
    Silent,
}

impl Whereabouts {
    pub(super) fn of(found: kyf_storage::Whereabouts) -> Self {
        match found {
            Found::Here | Found::Unsure => Self::Here,
            Found::Online => Self::Online,
            Found::Missing(folder) => Self::Missing(folder),
            Found::Far => Self::Shared,
        }
    }

    /// Ce que dit un clic resté sans fichier. `None` : autre chose l'empêche de s'ouvrir.
    pub(crate) fn after(error: &StorageError) -> Option<Self> {
        match (error.cause, error.system) {
            (Cause::Missing, _) => Some(Self::Missing(false)),
            // Windows distingue le dossier absent du partage muet.
            (Cause::Unreachable, Some(3)) => Some(Self::Missing(true)),
            (Cause::Unreachable, _) => Some(Self::Silent),
            _ => None,
        }
    }
}

/// Un schéma ouvert ou enregistré il y a peu, comme on l'a vu la dernière fois.
#[derive(Clone, PartialEq, Eq)]
pub struct Recent {
    /// Ce qui le désigne. Le calculer coûte : il se garde.
    pub id: RecentId,
    /// Son vrai chemin. À montrer par [`Recent::folder`], à copier par [`shown_path`].
    pub path: PathBuf,
    /// Ses équipements. `None` si on ne le sait pas, ou s'il est protégé : le nombre ne s'écrit alors nulle part.
    pub devices: Option<usize>,
    /// La date de son fichier, depuis le 1er janvier 1970.
    pub modified: Option<Duration>,
    /// La dernière fois qu'on l'a ouvert ou enregistré ici : la liste est dans cet ordre.
    pub seen: Duration,
    /// Il reste en tête, et ne quitte pas la liste seul.
    pub is_pinned: bool,
    /// Windows le réserve à certaines personnes : pas d'aperçu.
    pub is_protected: bool,
    /// Où il est. Rien n'est lu sur un partage pour le dire : voir [`crate::tabs::Tabs::open_recent`].
    pub whereabouts: Whereabouts,
}

/// Sans chemin entier : il porte le nom de l'utilisateur.
impl fmt::Debug for Recent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Recent")
            .field("path", &Hidden(&self.path))
            .field("devices", &self.devices)
            .field("modified", &self.modified)
            .field("is_pinned", &self.is_pinned)
            .field("is_protected", &self.is_protected)
            .field("seen", &self.seen)
            .field("whereabouts", &self.whereabouts)
            .finish()
    }
}

impl Recent {
    /// Ce qui le désigne.
    pub fn id(&self) -> RecentId {
        self.id
    }

    /// Son nom, sans l'extension.
    pub fn name(&self) -> String {
        shown_name(&self.path)
    }

    /// Son dossier, tel que l'utilisateur le connaît.
    pub fn folder(&self) -> String {
        let path = shown_path(&self.path);
        path.parent()
            .map_or_else(String::new, |folder| folder.to_string_lossy().into_owned())
    }

    /// Vrai s'il n'est plus à sa place. Pour un partage, ne se sait qu'après un clic.
    pub fn is_missing(&self) -> bool {
        matches!(self.whereabouts, Whereabouts::Missing(_))
    }
}

/// Vrai si ce chemin est celui d'un partage.
pub(crate) fn is_far(path: &Path) -> bool {
    let first = path.components().next();
    matches!(first, Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::UNC(..) | Prefix::VerbatimUNC(..)))
}

/// Le dernier dessin connu d'un schéma, gardé sur ce poste.
pub struct Drawing {
    /// De quoi le peindre, dans le thème de la fenêtre. Ne se modifie ni ne s'enregistre.
    pub session: Session,
    /// La date du fichier qu'il montre, depuis le 1er janvier 1970.
    pub taken: Duration,
}

/// Désigne une version, dans la liste de son schéma.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct VersionId(Fingerprint);

impl VersionId {
    /// Celle qui porte ce nom.
    pub fn named(name: &str) -> Self {
        Self(Fingerprint::of(name.as_bytes()))
    }

    fn of(version: &Version) -> Self {
        Self::named(&version.name)
    }
}

/// Une version d'un schéma.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Past {
    /// Ce qui la désigne.
    pub id: VersionId,
    /// Sa date, depuis le 1er janvier 1970.
    pub taken: Duration,
    /// Pourquoi elle est gardée. `None` : une raison que cette version de kyfTopo ne connaît pas.
    pub reason: Option<Reason>,
    /// Ses équipements. Arrive après la liste : il faut l'ouvrir pour les compter. `None` aussi si elle ne s'ouvre pas.
    pub devices: Option<usize>,
}

/// Ce qui vient d'être ouvert ou enregistré.
pub struct Seen {
    /// Son vrai chemin.
    pub path: PathBuf,
    /// La date de son fichier.
    pub modified: Option<Duration>,
    /// S'il est protégé par le système : il n'a alors ni aperçu, ni nombre d'équipements.
    pub secrecy: Secrecy,
    /// Ce qu'il contient, pour son aperçu.
    pub saving: Saving,
}

/// Ce qui prouve qu'un fichier trouvé ailleurs est bien celui que l'on cherchait. Un mauvais choix ne doit rien mélanger.
pub enum Proof {
    /// Le même contenu, ou l'utilisateur vient de choisir ce fichier. `Some` : il n'avait aucune version à cette heure-là, et celles
    /// que son enregistrement y a mises depuis n'empêchent pas les autres de suivre. `None` : il en avait déjà.
    Given(Option<Duration>),
    /// Celui-là a cette empreinte : à comparer avec ce que ce poste sait de l'ancien.
    Content(String),
}

/// Une demande au fil des récents et des versions. Il ne touche que les données de ce poste, et ne va jamais sur un partage.
pub enum ShelfJob {
    /// Lire la liste, et regarder si les fichiers des disques fixes de ce poste sont encore là.
    Recents,
    /// Le mettre en tête, et garder son dessin.
    Seen(Box<Seen>),
    /// L'épingler, ou non.
    Pin(RecentId, bool),
    /// Le retirer de la liste, avec son aperçu. Son fichier et ses versions restent.
    Forget(RecentId),
    /// « Chercher le fichier… » : il était au premier chemin, il est au second. Ses versions le suivent, si elles le peuvent, et sa ligne
    /// de l'accueil avec elles. S'il en reste à l'ancienne place, une ligne y reste : c'est elle qui permet de les effacer. Répond
    /// toujours : un effacement attend de savoir où elles sont.
    Move {
        /// Celui qui a maintenant ce fichier.
        work: Work,
        /// L'ancienne place.
        old: PathBuf,
        /// La nouvelle.
        new: PathBuf,
        /// Ce qui prouve que c'est le même.
        proof: Proof,
        /// Vrai si le fichier retrouvé était déjà ouvert : la réponse le dit avec le reste.
        was_open: bool,
    },
    /// Donner son dernier dessin.
    Preview(RecentId),
    /// Donner la liste des versions du fichier de ce travail, sans en ouvrir aucune.
    Versions(Work, PathBuf),
    /// Compter les équipements de celles-là.
    Count(Work, PathBuf, Vec<VersionId>),
    /// Ouvrir l'une d'elles, pour la regarder.
    Look(Work, PathBuf, VersionId),
    /// Garder cet état dans les versions.
    Keep(Work, PathBuf, Reason, Saving, Secrecy),
    /// Retirer les versions de trop, pour tous les fichiers : autant restent de chacun, ou plus si le fichier des réglages le dit. Un jour se compte à cette heure-là.
    Trim(usize, fn(Duration) -> Moment),
    /// Peser toutes les versions.
    Weigh,
    /// « Effacer des versions… » : ne laisser à chaque schéma que la dernière, puis peser ce qui reste.
    Thin,
    /// « Supprimer pour de bon » : effacer la ligne, l'aperçu et les versions de ce fichier, qui n'est plus là. Les listes abîmées gardées
    /// de côté aussi : elles disent des chemins.
    Erase(Work, PathBuf),
    /// Plus rien ne parle de lui : retirer la marque qui dit de finir.
    Finished(Work, PathBuf),
    /// Au lancement, après les copies de reprise : finir ce qu'un arrêt a coupé, si le fichier était déjà effacé. Sinon, tout garder, et le
    /// dire. Un fichier revenu à sa place n'est pas concerné.
    Finish,
}

impl ShelfJob {
    /// Le fichier dont elle parle. `None` : la liste.
    pub(crate) fn file(&self) -> Option<RecentId> {
        match self {
            Self::Recents | Self::Trim(..) | Self::Weigh | Self::Thin | Self::Finish => None,
            Self::Seen(seen) => Some(RecentId::of(&seen.path)),
            Self::Pin(id, _) | Self::Forget(id) | Self::Preview(id) => Some(*id),
            // Sa nouvelle place : la liste demandée ensuite doit la suivre.
            Self::Move { new: path, .. }
            | Self::Versions(_, path)
            | Self::Count(_, path, _)
            | Self::Look(_, path, _)
            | Self::Keep(_, path, ..)
            | Self::Erase(_, path)
            | Self::Finished(_, path) => Some(RecentId::of(path)),
        }
    }

    /// Ce que répond un poste où rien n'est gardé, et où rien ne s'efface.
    pub fn nowhere(&self) -> Option<ShelfReply> {
        Some(match self {
            Self::Recents | Self::Pin(..) | Self::Forget(_) => ShelfReply::Recents(Vec::new()),
            Self::Move {
                work,
                old,
                new,
                was_open,
                ..
            } => ShelfReply::Moved(Moved {
                work: *work,
                old: RecentId::of(old),
                new: RecentId::of(new),
                has_stayed: false,
                was_open: *was_open,
                lines: None,
            }),
            Self::Seen(_) | Self::Trim(..) | Self::Finish => return None,
            Self::Weigh => ShelfReply::Weighed(Weight::default(), None),
            Self::Thin => ShelfReply::Weighed(Weight::default(), Some(Erased::default())),
            Self::Preview(id) => ShelfReply::Preview(*id, None),
            Self::Versions(work, _) => ShelfReply::Versions(*work, Err(Failure::Crash)),
            Self::Count(work, ..) => ShelfReply::Counted(*work, Vec::new()),
            Self::Look(work, _, id) => ShelfReply::Looked(*work, *id, Err(Failure::Crash)),
            Self::Keep(work, _, reason, saving, _) => {
                ShelfReply::Kept(*work, *reason, saving.version(), Err(Failure::Crash))
            }
            Self::Erase(work, _) | Self::Finished(work, _) => ShelfReply::Erased(*work, 0),
        })
    }
}

/// Ce que répond ce fil.
pub enum ShelfReply {
    /// La liste, les épinglés d'abord, puis le plus récent.
    Recents(Vec<Recent>),
    /// Pareil, après avoir fini les effacements coupés par un arrêt. Puis les fichiers dont l'effacement a été interrompu avant : rien à eux
    /// n'est parti.
    Finished(Vec<Recent>, Vec<PathBuf>),
    /// Le dernier dessin. `None` : il n'y en a pas sur ce poste.
    Preview(RecentId, Option<Box<Drawing>>),
    /// Les versions, la plus récente d'abord, sans leurs équipements. Un dossier illisible n'est pas une liste vide.
    Versions(Work, Result<Vec<Past>, Failure>),
    /// Les équipements de certaines. Une version qui ne s'ouvre pas n'y est pas.
    Counted(Work, Vec<(VersionId, usize)>),
    /// La version demandée, avec sa protection.
    Looked(Work, VersionId, Result<Box<(Session, Secrecy)>, Failure>),
    /// Cet état du schéma est gardé pour cette raison, ou ne l'est pas : il ne faut alors pas le remplacer.
    Kept(Work, Reason, Revision, Result<(), Failure>),
    /// Les versions d'un fichier retrouvé l'ont suivi, ou non.
    Moved(Moved),
    /// Combien de nos fichiers n'ont pas pu être effacés.
    Erased(Work, usize),
    /// Ce que pèsent toutes les versions, et ce qui vient d'en être effacé, si on l'avait demandé.
    Weighed(Weight, Option<Erased>),
}

/// Ce que devient ce que l'on gardait d'un fichier retrouvé ailleurs.
pub struct Moved {
    /// Celui qui l'a.
    pub work: Work,
    /// L'ancienne place.
    pub old: RecentId,
    /// La nouvelle.
    pub new: RecentId,
    /// Vrai si ses versions, ou une partie, sont encore à l'ancienne place.
    pub has_stayed: bool,
    /// Vrai si le fichier était déjà ouvert.
    pub was_open: bool,
    /// La liste, si une ligne devait le suivre.
    pub lines: Option<Vec<Recent>>,
}

/// Le guichet des récents et des versions.
pub struct ShelfDesk<D: Disk> {
    disk: D,
    recents: Recents,
    versions: Versions,
    unfinished: Unfinished,
    settings: SettingsFile,
}

impl<D: Disk> ShelfDesk<D> {
    /// `recents` : le dossier de la liste et des aperçus. `versions` : celui des versions. `settings` : celui des réglages, relus avant
    /// chaque ménage.
    pub fn new(disk: D, recents: PathBuf, versions: PathBuf, settings: PathBuf) -> Self {
        Self {
            disk,
            settings: SettingsFile::new(settings),
            recents: Recents::new(recents),
            unfinished: Unfinished::new(versions.clone()),
            versions: Versions::new(versions),
        }
    }

    /// Fait une demande. `None` pour celles qui n'ont pas de réponse.
    pub fn run(&mut self, job: ShelfJob) -> Option<ShelfReply> {
        // Après une faute du programme, mieux vaut la liste d'avant qu'une liste vide.
        let lost = job
            .nowhere()
            .filter(|reply| !matches!(reply, ShelfReply::Recents(_)));
        catch_unwind(AssertUnwindSafe(|| self.answer(job))).unwrap_or(lost)
    }

    fn answer(&mut self, job: ShelfJob) -> Option<ShelfReply> {
        let (disk, recents) = (&self.disk, &self.recents);
        // Un changement qui échoue se voit : la liste rendue est celle du disque, telle qu'elle est.
        let _ = match job {
            ShelfJob::Recents => Ok(()),
            ShelfJob::Seen(seen) => {
                self.unfinished.seen(disk, &seen.path);
                let _ = recents.saw(disk, &seen);
                return None;
            }
            ShelfJob::Pin(id, is_pinned) => recents.pin(disk, id, is_pinned),
            ShelfJob::Forget(id) => recents.forget(disk, id),
            ShelfJob::Move {
                work,
                old,
                new,
                proof,
                was_open,
            } => {
                let (from, to) = (RecentId::of(&old), RecentId::of(&new));
                let (is_proven, since) = match proof {
                    Proof::Given(since) => (true, since),
                    Proof::Content(print) => (self.is_same(&old, &new, &print), None),
                };
                if is_proven {
                    let _ = self.versions.follow(disk, &old, &new, since);
                }
                // Qu'elles n'aient pas dû suivre, ou pas pu, c'est l'ancienne place qui le dit. La même, par un autre chemin : rien à dire.
                let left = self
                    .versions
                    .list(disk, &old)
                    .map(|all| from != to && !all.is_empty());
                let lines = (from != to).then(|| {
                    // Un dossier qui ne se lit pas en a peut-être.
                    let _ = recents.follow(disk, &old, &new, left != Ok(false));
                    recents.list(disk)
                });
                return Some(ShelfReply::Moved(Moved {
                    work,
                    old: from,
                    new: to,
                    has_stayed: left == Ok(true),
                    was_open,
                    lines,
                }));
            }
            ShelfJob::Preview(id) => {
                return Some(ShelfReply::Preview(id, recents.drawing(disk, id).map(Box::new)));
            }
            ShelfJob::Versions(work, path) => return Some(ShelfReply::Versions(work, self.pasts(&path))),
            ShelfJob::Count(work, path, ids) => {
                return Some(ShelfReply::Counted(work, self.count(&path, &ids)));
            }
            ShelfJob::Look(work, path, id) => {
                return Some(ShelfReply::Looked(work, id, self.look(&path, id)));
            }
            ShelfJob::Keep(work, path, reason, saving, secrecy) => {
                let kept = self.keep(&path, reason, &saving, secrecy);
                return Some(ShelfReply::Kept(work, reason, saving.version(), kept));
            }
            ShelfJob::Trim(last, local) => {
                // Une autre fenêtre a pu demander d'en garder plus. Illisible, le réglage ne permet de rien effacer.
                let last = last.max(self.settings.read(disk).kept_versions);
                if last == ALL_KEPT {
                    return None;
                }
                self.versions
                    .trim(disk, last, VERSIONS_ROOM, &|time| local(time).days());
                return None;
            }
            ShelfJob::Weigh => return Some(ShelfReply::Weighed(self.versions.weigh(disk), None)),
            ShelfJob::Thin => {
                let erased = self.versions.thin(disk);
                return Some(ShelfReply::Weighed(self.versions.weigh(disk), Some(erased)));
            }
            ShelfJob::Erase(work, path) => {
                return Some(ShelfReply::Erased(work, self.erase(&path)));
            }
            ShelfJob::Finished(work, path) => {
                let left = usize::from(!self.unfinished.unmark(disk, &path));
                return Some(ShelfReply::Erased(work, left));
            }
            ShelfJob::Finish => {
                let left = self.unfinished.all(disk);
                if left.gone.is_empty() && left.cut.is_empty() {
                    return None;
                }
                for path in left.gone {
                    if self.erase(&path) == 0 {
                        self.unfinished.unmark(disk, &path);
                    }
                }
                // Dit une seule fois.
                for path in &left.cut {
                    self.unfinished.unmark(disk, path);
                }
                return Some(ShelfReply::Finished(recents.list(disk), left.cut));
            }
        };
        Some(ShelfReply::Recents(recents.list(disk)))
    }

    /// Efface ce que l'on garde de ce fichier. Rend combien résistent.
    fn erase(&self, path: &Path) -> usize {
        self.versions.erase(&self.disk, path).left + self.recents.erase(&self.disk, path)
    }

    /// Vrai si le nouveau fichier, qui a cette empreinte, contient ce que ce poste a vu en dernier dans l'ancien. Son aperçu seul le
    /// dit : sa dernière version est plus vieille, et une copie de sauvegarde peut l'avoir aussi. Elle ne sert que pour un schéma
    /// protégé, qui n'a pas d'aperçu. Dans le doute, faux.
    fn is_same(&self, old: &Path, new: &Path, print: &str) -> bool {
        let has_print = |bytes: &[u8]| Fingerprint::of(bytes).to_string() == print;
        let seen = |path| self.recents.seen_content(&self.disk, RecentId::of(path));
        if let Some(own) = seen(old) {
            return has_print(&own) || seen(new) == Some(own);
        }
        let all = self.versions.list(&self.disk, old).unwrap_or_default();
        let last = all.first();
        let last = last.and_then(|last| self.versions.read_one(&self.disk, old, last).ok());
        last.is_some_and(|last| has_print(&last))
    }

    fn pasts(&self, path: &Path) -> Result<Vec<Past>, Failure> {
        let all = self.versions.list(&self.disk, path)?;
        let past = |version: &Version| Past {
            id: VersionId::of(version),
            taken: version.taken,
            reason: version.reason,
            devices: None,
        };
        Ok(all.iter().map(past).collect())
    }

    fn count(&self, path: &Path, ids: &[VersionId]) -> Vec<(VersionId, usize)> {
        let all = self.versions.list(&self.disk, path).unwrap_or_default();
        let all = all.iter().map(|version| (VersionId::of(version), version));
        let wanted = all.filter(|(id, _)| ids.contains(id));
        let counted = wanted.filter_map(|(id, version)| {
            let bytes = self.versions.read_one(&self.disk, path, version).ok()?;
            Some((id, kyf_format::read(&bytes).ok()?.document.devices().len()))
        });
        counted.collect()
    }

    fn look(&self, path: &Path, id: VersionId) -> Result<Box<(Session, Secrecy)>, Failure> {
        let all = self.versions.list(&self.disk, path)?;
        let version = all.iter().find(|version| VersionId::of(version) == id);
        let version = version.ok_or(StorageError {
            cause: Cause::Missing,
            step: Step::Read,
            system: None,
        })?;
        let bytes = self.versions.read_one(&self.disk, path, version)?;
        let mut session = open(&bytes)?.session;
        session.freeze(true);
        Ok(Box::new((session, version.secrecy)))
    }

    fn keep(&self, path: &Path, reason: Reason, saving: &Saving, secrecy: Secrecy) -> Result<(), Failure> {
        let bytes = saving.copied()?;
        self.versions
            .keep(&self.disk, Owner::File(path), reason, &bytes, secrecy)?;
        Ok(())
    }
}
