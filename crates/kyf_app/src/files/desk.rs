//! Ce qui se fait sur le disque, une demande à la fois : un guichet par emplacement pour les fichiers, un autre pour les copies de
//! reprise.
//!
//! Un guichet répond toujours, même si un schéma le fait échouer : sans réponse, son onglet attendrait sans fin.

use super::jobs::{
    Attached, EXTENSION, Errand, Failure, FileJob, FileReply, Found, Handle, Leftover, LeftoverId, Lock,
    NotOpened, Overwrite, Place, RecoveryJob, RecoveryReply, Spare, Unopened, Written,
};
use super::registry::{Registry, Sight};
use super::unfinished::Unfinished;
use super::{Doomed, Foreign, Note, RecentId, Recycled, Removal, Removed, Saving, open};
use crate::session::Session;
use kyf_storage::{
    Cause, Disk, Draft, Fault, Fingerprint, Identity, OpenFile, Outside, Owner, Reason, Recovery, Saved,
    Secrecy, Step, StorageError, Versions, Whereabouts, Work, leftovers, openable,
};
use std::collections::{HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Les noms essayés pour « Enregistrer la mienne à côté », au plus.
const BESIDE: u32 = 99;

/// Le fichier d'un travail.
struct Held {
    file: OpenFile,
    /// Relu à la demande, pas encore adopté.
    theirs: Option<OpenFile>,
}

/// Combien de fois demander à qui est un fichier, et combien de temps attendre entre deux : un réseau a des ratés.
const TRIES: u32 = 3;
const AGAIN: Duration = Duration::from_millis(100);
/// Au-delà, ce n'est plus un raté.
const PROMPT: Duration = Duration::from_secs(1);
/// Une copie et son fichier partent ensemble, vers deux disques : leurs dates peuvent différer de cela.
const TOGETHER: Duration = Duration::from_secs(2);

/// Un guichet des fichiers.
pub struct FileDesk<D: Disk> {
    disk: D,
    versions: Versions,
    unfinished: Unfinished,
    held: HashMap<Handle, Held>,
    registry: Registry,
}

/// Ce que donne la création d'une copie.
enum Made {
    Done(Box<OpenFile>, Saved),
    /// Le nom est pris.
    Taken,
    /// Elle ne serait pas chiffrée. Rien n'est écrit.
    Unprotected,
}

/// Comment finit une demande : par sa réponse, ou par un échec.
type Answer = Result<FileReply, Failure>;

impl<D: Disk> FileDesk<D> {
    /// `versions` : le dossier des versions. `registry` : le même pour tous les guichets.
    pub fn new(disk: D, versions: PathBuf, registry: Registry) -> Self {
        Self {
            disk,
            unfinished: Unfinished::new(versions.clone()),
            versions: Versions::new(versions),
            held: HashMap::new(),
            registry,
        }
    }

    /// Fait une demande. `None` pour celles qui n'ont pas de réponse.
    pub fn run(&mut self, errand: &Errand, job: FileJob) -> Option<FileReply> {
        let is_open = matches!(job, FileJob::Open(_));
        let done = catch_unwind(AssertUnwindSafe(|| {
            let answer = self.answer(errand, job);
            if let Some(Ok(reply)) = &answer
                && !matches!(reply, FileReply::TakenBy(_))
            {
                self.refresh(errand);
            }
            answer
        }));
        if !self.held.contains_key(&errand.handle()) {
            self.registry.forget(errand.handle());
        }
        Some(match done {
            Ok(answer) => self.dated(errand, answer?.unwrap_or_else(FileReply::Failed)),
            Err(_) if is_open => FileReply::NotOpened(Box::new(NotOpened {
                why: Unopened::Crash,
                spare: None,
            })),
            Err(_) => FileReply::Failed(Failure::Crash),
        })
    }

    /// Un fichier changé ailleurs : dit aussi depuis quand.
    fn dated(&self, errand: &Errand, reply: FileReply) -> FileReply {
        let found = match &reply {
            FileReply::Outside(Outside::Changed(found)) => Some(*found),
            FileReply::Failed(failure) => match failure.cause() {
                Some(Cause::Changed(found)) => Some(found),
                _ => None,
            },
            _ => None,
        };
        let Some(found) = found else { return reply };
        let held = self.held.get(&errand.handle());
        let look = held.and_then(|held| self.disk.look(held.file.target()).ok());
        FileReply::Changed(found, look.map(|look| look.modified))
    }

    fn answer(&mut self, errand: &Errand, job: FileJob) -> Option<Answer> {
        Some(match job {
            FileJob::Open(path) => self.open(errand, &path),
            FileJob::Save(written) => self.save(errand, &written),
            FileJob::SaveAs {
                path,
                saving,
                overwrite,
                secrecy,
                in_clear,
                own,
            } => self.save_as(
                errand,
                &path,
                &saving,
                overwrite,
                (secrecy, in_clear),
                own.as_ref(),
            ),
            FileJob::SaveBeside {
                path,
                saving,
                secrecy,
            } => self.save_beside(errand, &path, &saving, secrecy),
            FileJob::KeepMine(found, written) => {
                let held = self.of(errand);
                held.map(|held| held.file.overrule(found))
                    .and_then(|()| self.save(errand, &written))
            }
            FileJob::ReadTheirs(mine) => self.read_theirs(errand, mine.as_ref()),
            FileJob::Adopt(found) => {
                self.adopt(errand, found);
                self.refresh(errand);
                return None;
            }
            FileJob::Find(path, known) => self.find(errand, &path, known.as_deref()),
            FileJob::Check => self.check(errand),
            FileJob::Confirm(version) => {
                let disk = &self.disk;
                let held = held(&mut self.held, errand);
                held.and_then(|held| Ok(held.file.confirm(disk, version.number())?))
                    .map(FileReply::Confirmed)
            }
            FileJob::Hide => {
                self.registry.hide(errand.handle());
                return None;
            }
            FileJob::Show => {
                // D'abord sans le disque : même s'il fait échouer la suite, le fichier n'est qu'à un onglet.
                let shown = self.registry.show(errand.work(), errand.handle());
                let target = self.of(errand).map(|held| held.file.target().to_owned());
                target.and_then(|target| match shown.and_then(|()| self.claim(errand, target)) {
                    Err(other) => {
                        self.registry.hide(errand.handle());
                        Ok(FileReply::TakenBy(other))
                    }
                    Ok(()) => self.check(errand),
                })
            }
            FileJob::Remove(removal) => {
                let removed = self.remove(errand, removal);
                Ok(FileReply::Removed(removed.unwrap_or_else(Removed::Failed)))
            }
            FileJob::Forget => {
                self.held.remove(&errand.handle());
                return None;
            }
        })
    }

    fn of(&mut self, errand: &Errand) -> Result<&mut Held, Failure> {
        held(&mut self.held, errand)
    }

    /// Demande encore, un peu, sauf si la réponse est qu'il n'y a rien. Un emplacement qui met longtemps à dire non ne se redemande pas.
    fn insist<T>(&self, ask: impl Fn() -> Result<T, Fault>) -> Result<T, Fault> {
        let start = self.disk.now();
        for _ in 1..TRIES {
            match ask() {
                Err(fault)
                    if fault.cause != Cause::Missing && self.disk.now().saturating_sub(start) < PROMPT =>
                {
                    self.disk.wait(AGAIN);
                }
                found => return found,
            }
        }
        ask()
    }

    /// Ce que ce disque dit d'un vrai chemin.
    fn sight(&self, target: PathBuf) -> Sight {
        let identity = self.disk.identity(&target);
        Self::seen(target, identity)
    }

    fn seen(target: PathBuf, identity: Result<Identity, Fault>) -> Sight {
        Sight {
            is_absent: matches!(&identity, Err(fault) if fault.cause == Cause::Missing),
            identity: identity.ok(),
            target,
        }
    }

    /// Redit au registre ce qu'est devenu ce fichier.
    fn refresh(&self, errand: &Errand) {
        if let Some(held) = self.held.get(&errand.handle()) {
            let sight = self.sight(held.file.target().to_owned());
            self.registry.note(errand.work(), errand.handle(), sight);
        }
    }

    /// Ce qui se trouve à ce chemin, à comparer au registre. D'abord, les fichiers de ce guichet sont revus : un autre programme a pu
    /// les remplacer. Ceux des autres guichets ne sont pas touchés : leur emplacement ne répond peut-être plus.
    ///
    /// Une erreur n'est pas « personne ne l'a » : la demande s'arrête là.
    fn seek(&self, path: &Path) -> Result<Sight, StorageError> {
        openable(path)?;
        let resolve = |path: &Path| {
            self.insist(|| self.disk.resolve(path))
                .map_err(|fault| fault.at(Step::Locate))
        };
        let target = match (resolve(path), path.parent(), path.file_name()) {
            // Un fichier disparu est peut-être encore celui d'un onglet : son nom n'est pas libre.
            (Err(error), Some(folder), Some(name)) if error.cause == Cause::Missing => {
                resolve(folder)?.join(name)
            }
            (found, ..) => found?,
        };
        for (handle, held) in &self.held {
            let sight = self.sight(held.file.target().to_owned());
            self.registry.renew(*handle, sight);
        }
        let identity = self.insist(|| self.disk.identity(&target));
        Ok(Self::seen(target, identity))
    }

    fn claim(&self, errand: &Errand, target: PathBuf) -> Result<(), Work> {
        self.registry
            .claim(errand.work(), errand.handle(), self.sight(target))
    }

    fn hold(&mut self, errand: &Errand, file: OpenFile) -> Place {
        let place = Place::of(&file);
        self.held.insert(errand.handle(), Held { file, theirs: None });
        place
    }

    /// L'autre onglet qui a ce fichier, par n'importe quel chemin.
    fn other_at(&self, errand: &Errand, path: &Path) -> Result<Option<Work>, StorageError> {
        Ok(self.registry.other(errand.work(), &self.seek(path)?))
    }

    fn open(&mut self, errand: &Errand, path: &Path) -> Answer {
        match self.other_at(errand, path) {
            Ok(None) => {}
            Ok(Some(other)) => return Ok(FileReply::TakenBy(other)),
            Err(error) => {
                let why = Unopened::Storage(error);
                return Ok(FileReply::NotOpened(Box::new(NotOpened { why, spare: None })));
            }
        }
        Ok(match self.read(path, errand.work()) {
            Ok((file, found)) => {
                if let Err(other) = self.claim(errand, file.target().to_owned()) {
                    return Ok(FileReply::TakenBy(other));
                }
                self.hold(errand, file);
                FileReply::Opened(Box::new(found))
            }
            Err(why) => FileReply::NotOpened(Box::new(self.not_opened(path, why))),
        })
    }

    /// Lit un fichier jusqu'au schéma.
    fn read(&self, path: &Path, work: Work) -> Result<(OpenFile, Found), Unopened> {
        let (file, bytes) = OpenFile::open(&self.disk, path, work).map_err(Unopened::Storage)?;
        let session = read_schema(&bytes)?;
        let lock = Lock::of(session.access(), file.obstacle(&self.disk));
        let place = Place::of(&file);
        Ok((file, Found { session, place, lock }))
    }

    /// Un fichier abîmé a peut-être une version gardée ici. Un fichier d'un autre programme, ou d'une version plus récente, n'en a pas
    /// besoin.
    fn not_opened(&self, path: &Path, why: Unopened) -> NotOpened {
        let is_damaged = match &why {
            Unopened::Format(error) => {
                use kyf_format::FormatError as Error;
                !matches!(error, Error::Newer(_) | Error::Protected)
            }
            Unopened::Crash => true,
            Unopened::Storage(_) | Unopened::Foreign(_) => false,
        };
        // Pas un regard de plus sur le disque si cela ne sert à rien.
        let target = is_damaged.then(|| self.disk.resolve(path).ok());
        let spare = target.flatten().and_then(|target| {
            let mut all = self.versions.of(&self.disk, &target);
            all.find_map(|(taken, secrecy, bytes)| {
                let session = read_schema(&bytes).ok()?;
                Some(Spare {
                    session,
                    secrecy,
                    taken,
                })
            })
        });
        NotOpened { why, spare }
    }

    fn save(&mut self, errand: &Errand, written: &Written) -> Answer {
        let bytes = written.saving.checked()?;
        let file = &mut held(&mut self.held, errand)?.file;
        file.protect(written.secrecy, written.in_clear);
        let revision = written.saving.version().number();
        match file.save(&self.disk, &self.versions, &bytes, revision) {
            Ok(saved) => Ok(FileReply::Saved(saved, Place::of(file))),
            Err(error) if error.cause == Cause::Exposed => {
                Ok(FileReply::Unprotected(file.target().to_owned()))
            }
            Err(error) => Err(error.into()),
        }
    }

    fn save_as(
        &mut self,
        errand: &Errand,
        path: &Path,
        saving: &Saving,
        overwrite: Overwrite,
        (secrecy, in_clear): (Secrecy, bool),
        own: Option<&Errand>,
    ) -> Answer {
        let sight = self.seek(path)?;
        if let Some(other) = self.registry.other(errand.work(), &sight) {
            return Ok(FileReply::TakenBy(other));
        }
        // Le sien, disparu, se recrée comme un neuf : c'est ce que l'utilisateur demande.
        if !sight.is_absent && own.is_some_and(|own| self.registry.is(own.handle(), &sight)) {
            return Ok(FileReply::Own);
        }
        let bytes = saving.copied()?;
        let revision = saving.version().number();
        let there = match OpenFile::open(&self.disk, path, errand.work()) {
            Ok((file, _)) => Some(file),
            Err(error) if matches!(error.cause, Cause::Missing | Cause::Unreachable) => None,
            Err(error) => return Err(error.into()),
        };
        let (file, saved) = match there {
            Some(mut file) => {
                if secrecy > file.secrecy() && !in_clear {
                    return Ok(FileReply::Unprotected(path.to_owned()));
                }
                file.protect(secrecy, in_clear);
                let found = file.fingerprint();
                if !(overwrite == Overwrite::Confirmed || overwrite == Overwrite::Only(found)) {
                    return Ok(FileReply::Exists(path.to_owned(), found));
                }
                if let Err(other) = self.claim(errand, file.target().to_owned()) {
                    return Ok(FileReply::TakenBy(other));
                }
                match file.save(&self.disk, &self.versions, &bytes, revision) {
                    Ok(saved) => (file, saved),
                    // Il a perdu son chiffrement à l'instant.
                    Err(error) if error.cause == Cause::Exposed => {
                        return Ok(FileReply::Unprotected(path.to_owned()));
                    }
                    Err(error) => return Err(error.into()),
                }
            }
            None => match self.create(errand, path, &bytes, revision, asked(secrecy, in_clear))? {
                Made::Done(file, saved) => (*file, saved),
                // Apparu à l'instant : personne n'a dit oui pour celui-là.
                Made::Taken => {
                    let (file, _) = OpenFile::open(&self.disk, path, errand.work())?;
                    return Ok(FileReply::Exists(path.to_owned(), file.fingerprint()));
                }
                Made::Unprotected => return Ok(FileReply::Unprotected(path.to_owned())),
            },
        };
        Ok(FileReply::Saved(saved, self.hold(errand, file)))
    }

    fn create(
        &self,
        errand: &Errand,
        path: &Path,
        bytes: &[u8],
        revision: u64,
        secrecy: Secrecy,
    ) -> Result<Made, Failure> {
        match OpenFile::create(&self.disk, path, bytes, revision, errand.work(), secrecy) {
            Ok((file, saved)) => Ok(Made::Done(Box::new(file), saved)),
            Err(error) if error.cause == Cause::Exists => Ok(Made::Taken),
            Err(error) if error.cause == Cause::RightsLost && secrecy == Secrecy::Encrypted => {
                Ok(Made::Unprotected)
            }
            Err(error) => Err(error.into()),
        }
    }

    fn save_beside(&mut self, errand: &Errand, target: &Path, saving: &Saving, secrecy: Secrecy) -> Answer {
        let folder = target.parent().unwrap_or(Path::new(""));
        let stem = target.file_stem().unwrap_or_default().to_string_lossy();
        let bytes = saving.copied()?;
        for number in 2..=BESIDE {
            let name = format!("{} ({number}).{EXTENSION}", unnumbered(&stem));
            let path = folder.join(name);
            // Ne pas écrire tout un temporaire pour un nom que l'on voit déjà pris.
            if self.disk.look(&path).is_ok() {
                continue;
            }
            match self.create(errand, &path, &bytes, saving.version().number(), secrecy)? {
                Made::Done(file, saved) => {
                    return Ok(FileReply::Saved(saved, self.hold(errand, *file)));
                }
                Made::Taken => {}
                Made::Unprotected => return Ok(FileReply::Unprotected(path)),
            }
        }
        Err(refused(Cause::Exists, Step::Create))
    }

    fn read_theirs(&mut self, errand: &Errand, mine: Option<&Written>) -> Answer {
        let file = &mut self.of(errand)?.file;
        if let Some(mine) = mine {
            file.protect(mine.secrecy, mine.in_clear);
        }
        let (target, secrecy) = (file.target().to_owned(), file.secrecy());
        if let Some(mine) = mine {
            let bytes = mine.saving.checked()?;
            self.versions.keep(
                &self.disk,
                Owner::File(&target),
                Reason::SetAside,
                &bytes,
                secrecy,
            )?;
        }
        match self.read(&target, errand.work()) {
            Ok((file, found)) => {
                self.of(errand)?.theirs = Some(file);
                Ok(FileReply::Theirs(Box::new(found)))
            }
            Err(Unopened::Storage(error)) => Err(error.into()),
            Err(why) => {
                let spare = None;
                Ok(FileReply::NotOpened(Box::new(NotOpened { why, spare })))
            }
        }
    }

    fn adopt(&mut self, errand: &Errand, found: Fingerprint) {
        if let Ok(held) = self.of(errand)
            && let Some(file) = held.theirs.take_if(|file| file.fingerprint() == found)
        {
            held.file = file;
        }
    }

    fn find(&mut self, errand: &Errand, path: &Path, known: Option<&str>) -> Answer {
        if let Some(other) = self.other_at(errand, path)? {
            return Ok(FileReply::TakenBy(other));
        }
        let (file, _) = OpenFile::open(&self.disk, path, errand.work())?;
        if let Err(other) = self.claim(errand, file.target().to_owned()) {
            return Ok(FileReply::TakenBy(other));
        }
        let access = kyf_format::Access::Write;
        let lock = Lock::of(&access, file.obstacle(&self.disk));
        let found = file.fingerprint();
        let is_known = known.is_some_and(|known| found.to_string() == known);
        let place = self.hold(errand, file);
        // Avant toute écriture : elle garderait déjà une version.
        let versions = self.versions.list(&self.disk, &place.path);
        let bare_since = versions.is_ok_and(|all| all.is_empty()).then(|| self.disk.now());
        if !is_known {
            self.of(errand)?.file.disown();
        }
        Ok(FileReply::Attached(Box::new(Attached {
            place,
            lock,
            stranger: (!is_known).then_some(found),
            bare_since,
        })))
    }

    fn remove(&self, errand: &Errand, removal: Removal) -> Result<Removed, Failure> {
        match removal {
            Removal::Recycle(path) => self.recycle(errand, &path),
            Removal::Restore(recycled) => {
                let back = self.insist(|| self.disk.restore(&recycled.binned, &recycled.path));
                back.map_err(|fault| fault.at(Step::Replace))?;
                Ok(Removed::Restored(recycled.path))
            }
            Removal::Weigh(path) => Ok(Removed::Weighed(self.weigh(errand, &path)?)),
            Removal::Erase(doomed, is_whole) => {
                let now = if doomed.is_gone() {
                    self.weigh(errand, &doomed.path)?
                } else {
                    self.aim(errand, &doomed.path)?
                };
                if !doomed.is_gone() && now.found != doomed.found {
                    // Ce n'est plus celui que la question a montré.
                    return Err(self.changed(&now.path));
                }
                let now = Doomed {
                    found: now.found,
                    versions: now.versions,
                    has_other_name: now.has_other_name,
                    ..doomed.clone()
                };
                if !now.asks_like(&doomed, is_whole) {
                    // Le oui ne valait que pour ce que la question disait.
                    return Ok(if is_whole {
                        Removed::Weighed(now)
                    } else {
                        Removed::NoBin(now)
                    });
                }
                let identity = now.found.map(|(identity, _)| identity);
                if is_whole {
                    self.unfinished.mark(&self.disk, &now.path, identity)?;
                }
                if let Some((identity, look)) = now.found {
                    let failure = match self.insist(|| self.disk.erase(&now.path, identity, look)) {
                        Ok(true) => None,
                        // Un autre programme y a écrit à l'instant : personne n'a dit oui pour cela.
                        Ok(false) => Some(self.changed(&now.path)),
                        Err(fault) => Some(fault.at(Step::Remove).into()),
                    };
                    if let Some(failure) = failure {
                        // Si elle résiste, elle porte encore son numéro : elle ne permet de rien effacer.
                        if is_whole {
                            self.unfinished.unmark(&self.disk, &now.path);
                        }
                        return Ok(Removed::Failed(failure));
                    }
                }
                let will_finish = is_whole && self.unfinished.erased(&self.disk, &now.path);
                Ok(Removed::Erased(now.path, will_finish))
            }
        }
    }

    /// Ce fichier n'est plus celui que l'on a montré.
    fn changed(&self, path: &Path) -> Failure {
        match self.disk.read(path) {
            Ok((bytes, _guard)) => refused(Cause::Changed(Fingerprint::of(&bytes)), Step::Compare),
            Err(fault) => fault.at(Step::Compare).into(),
        }
    }

    /// Ce que « Supprimer pour de bon » effacerait. Un fichier déjà parti laisse encore des copies sur ce poste.
    fn weigh(&self, errand: &Errand, path: &Path) -> Result<Doomed, Failure> {
        if !self.is_gone(path)? {
            return self.aim(errand, path);
        }
        // Un autre onglet n'a pas à être cherché : sans fichier, il aurait ce même chemin, et les onglets le savent.
        Ok(Doomed::new(
            errand.work(),
            path.to_owned(),
            None,
            self.count(path)?,
        ))
    }

    /// Vrai si ce fichier n'est sûrement plus là : son disque fixe le dit, ou le dossier de son partage répond, sans lui. Un partage coupé
    /// ne dit rien. Un lecteur amovible non plus, même s'il répond : c'en est peut-être un autre, à la même lettre. La même règle que
    /// [`crate::tabs::Recents::is_surely_missing`].
    ///
    /// Là où le disque ne prouve rien, une marque sans numéro suffit : kyfTopo a effacé ce fichier, et un arrêt l'a empêché de finir. Un
    /// fichier à cette place passe avant elle.
    fn is_gone(&self, path: &Path) -> Result<bool, Failure> {
        let is_far = match self.disk.whereabouts(path) {
            Whereabouts::Missing(_) => return Ok(true),
            Whereabouts::Here | Whereabouts::Online => return Ok(false),
            Whereabouts::Far => true,
            Whereabouts::Unsure => false,
        };
        let was_erased = self.unfinished.was_erased(&self.disk, path);
        if !is_far && !was_erased {
            return Ok(false);
        }
        match self.seek(path) {
            Ok(sight) => {
                let is_there = sight.target == path || RecentId::of(&sight.target) == RecentId::of(path);
                Ok(sight.is_absent && (is_there || was_erased))
            }
            // Ni lui, ni son dossier : la clé est débranchée, ou le partage coupé.
            Err(error) if matches!(error.cause, Cause::Missing | Cause::Unreachable) && was_erased => {
                Ok(true)
            }
            Err(error) => Err(error.into()),
        }
    }

    fn recycle(&self, errand: &Errand, path: &Path) -> Result<Removed, Failure> {
        let doomed = self.aim(errand, path)?;
        let (identity, look) = doomed
            .found
            .ok_or_else(|| refused(Cause::Missing, Step::Locate))?;
        let read = self.insist(|| self.disk.read(&doomed.path));
        let (bytes, guard) = read.map_err(|fault| fault.at(Step::Read))?;
        let (owner, secrecy) = (Owner::File(&doomed.path), look.secrecy);
        // D'abord une version : la Corbeille peut se vider, et celle d'un disque peut tout effacer sans le dire.
        self.versions
            .keep(&self.disk, owner, Reason::Removing, &bytes, secrecy)?;
        drop(guard);
        // Une vieille marque ferait effacer ces versions au lancement suivant.
        if !self.unfinished.unmark(&self.disk, &doomed.path) {
            return Err(refused(Cause::Refused, Step::Remove));
        }
        let binned = self.insist(|| self.disk.recycle(&doomed.path, identity));
        Ok(match binned.map_err(|fault| fault.at(Step::Remove))? {
            Some(binned) => Removed::Recycled(Recycled {
                path: doomed.path,
                binned,
            }),
            None => Removed::NoBin(Doomed {
                versions: self.count(&doomed.path)?,
                ..doomed
            }),
        })
    }

    /// Le fichier de ce chemin, s'il peut se retirer sans se tromper : c'est bien lui, à sa place, et aucun autre onglet ne s'en sert.
    fn aim(&self, errand: &Errand, path: &Path) -> Result<Doomed, Failure> {
        let sight = self.seek(path)?;
        // Un lien ou un dossier déplacé mène maintenant ailleurs : ce n'est pas le fichier que l'on montre.
        if sight.is_absent || RecentId::of(&sight.target) != RecentId::of(path) {
            return Err(refused(Cause::Missing, Step::Locate));
        }
        if let Some(other) = self.registry.other(errand.work(), &sight) {
            return Err(Failure::Taken(other));
        }
        let look = self.insist(|| self.disk.look(&sight.target));
        let look = look.map_err(|fault| fault.at(Step::Locate))?;
        let found = Some((sight.identity.ok_or(Failure::Unsure)?, look));
        let versions = self.count(&sight.target)?;
        Ok(Doomed {
            has_other_name: self.disk.has_other_name(&sight.target),
            ..Doomed::new(errand.work(), sight.target, found, versions)
        })
    }

    fn count(&self, path: &Path) -> Result<usize, Failure> {
        Ok(self.versions.list(&self.disk, path)?.len())
    }

    fn check(&mut self, errand: &Errand) -> Answer {
        let held = held(&mut self.held, errand)?;
        Ok(FileReply::Outside(held.file.check(&self.disk)?))
    }
}

/// Le fichier d'un travail. Il y en a toujours un quand on le demande : sinon, c'est un défaut du programme.
fn held<'a>(all: &'a mut HashMap<Handle, Held>, errand: &Errand) -> Result<&'a mut Held, Failure> {
    all.get_mut(&errand.handle()).ok_or(Failure::Crash)
}

fn refused(cause: Cause, step: Step) -> Failure {
    Failure::Storage(StorageError {
        cause,
        step,
        system: None,
    })
}

/// Ce qu'une copie neuve doit être.
fn asked(secrecy: Secrecy, in_clear: bool) -> Secrecy {
    if in_clear { Secrecy::Ordinary } else { secrecy }
}

/// Un nom sans son « (2) ».
fn unnumbered(stem: &str) -> &str {
    let inside = stem.strip_suffix(')').and_then(|rest| rest.rsplit_once(" ("));
    inside
        .filter(|(name, number)| {
            !name.is_empty() && !number.is_empty() && number.bytes().all(|one| one.is_ascii_digit())
        })
        .map_or(stem, |(name, _)| name)
}

/// Des octets au schéma, sans laisser un fichier tordu arrêter le programme.
fn read_schema(bytes: &[u8]) -> Result<crate::session::Session, Unopened> {
    match catch_unwind(|| open(bytes)) {
        Ok(Ok(opened)) => Ok(opened.session),
        Ok(Err(error)) => {
            let foreign = catch_unwind(|| Foreign::of(bytes)).ok().flatten();
            Err(foreign.map_or(Unopened::Format(error), Unopened::Foreign))
        }
        Err(_) => Err(Unopened::Crash),
    }
}

/// Le guichet des copies de reprise. Il ne touche que les données de ce poste, et n'attend jamais un partage.
pub struct RecoveryDesk<D: Disk> {
    disk: D,
    root: PathBuf,
    versions: Versions,
    unfinished: Unfinished,
    /// Le dossier de cette fenêtre. Créé avec la première copie : sans travail à garder, rien ne s'écrit.
    folder: Option<Recovery<D>>,
    drafts: HashMap<Work, Draft>,
    leftovers: HashMap<LeftoverId, (kyf_storage::Leftover<D>, Option<PathBuf>)>,
    next: u64,
}

impl<D: Disk> RecoveryDesk<D> {
    /// `recovery` : le dossier des reprises. `versions` : celui des versions.
    pub fn new(disk: D, recovery: PathBuf, versions: PathBuf) -> Self {
        Self {
            disk,
            root: recovery,
            unfinished: Unfinished::new(versions.clone()),
            versions: Versions::new(versions),
            folder: None,
            drafts: HashMap::new(),
            leftovers: HashMap::new(),
            next: 0,
        }
    }

    /// Fait une demande. Une faute du programme est un échec comme un autre : le fil continue.
    pub fn run(&mut self, work: Work, job: RecoveryJob) -> RecoveryReply {
        match job {
            RecoveryJob::Write(saving, note, secrecy) => {
                let done = guarded(|| self.write(work, &saving, note, secrecy));
                RecoveryReply::Written(saving.version(), done)
            }
            RecoveryJob::Retire(saved) => {
                RecoveryReply::Retired(self.withdraw(work, |disk, draft| draft.retire(disk, &saved)))
            }
            RecoveryJob::Discard => {
                RecoveryReply::Retired(self.withdraw(work, |disk, draft| draft.discard(disk)))
            }
            RecoveryJob::GiveUp(origin) => {
                let versions = self.versions.clone();
                RecoveryReply::Retired(self.withdraw(work, |disk, draft| {
                    draft.set_aside(disk, &versions, origin.as_deref()).is_ok()
                }))
            }
            RecoveryJob::PutAside(origin) => RecoveryReply::PutAside(guarded(|| {
                let draft = self.drafts.get_mut(&work);
                draft.map_or(Ok(()), |draft| {
                    Ok(draft.set_aside(&self.disk, &self.versions, origin.as_deref())?)
                })
            })),
            RecoveryJob::Leftovers => {
                let mut found = Vec::new();
                let looked = catch_unwind(AssertUnwindSafe(|| self.look(&mut found)));
                RecoveryReply::Leftovers(found, looked.unwrap_or(1))
            }
            RecoveryJob::Take(id, saving) => RecoveryReply::Taken(guarded(|| self.take(work, id, &saving))),
            RecoveryJob::SetAside(id) => RecoveryReply::SetAside(id, guarded(|| self.set_aside(id))),
            RecoveryJob::Erase(path, works) => {
                let erased = catch_unwind(AssertUnwindSafe(|| self.erase(&path, &works)));
                RecoveryReply::Erased(erased.unwrap_or(1))
            }
        }
    }

    /// Retire la copie de ce travail. Faux si elle reste.
    fn withdraw(&mut self, work: Work, act: impl FnOnce(&D, &mut Draft) -> bool) -> bool {
        let Some(draft) = self.drafts.get_mut(&work) else {
            return true;
        };
        catch_unwind(AssertUnwindSafe(|| act(&self.disk, draft))).unwrap_or(false)
    }

    fn write(&mut self, work: Work, saving: &Saving, note: Note, secrecy: Secrecy) -> Result<(), Failure> {
        let note = Note {
            written: self.disk.now().as_secs(),
            ..note
        };
        let content = Fingerprint::of(&saving.bytes(None)?);
        let bytes = saving.bytes(Some(&note.bytes()))?;
        self.put(work, saving, &bytes, content, secrecy)?;
        Ok(())
    }

    fn put(
        &mut self,
        work: Work,
        saving: &Saving,
        bytes: &[u8],
        content: Fingerprint,
        secrecy: Secrecy,
    ) -> Result<kyf_storage::Kept, Failure> {
        if self.folder.is_none() {
            self.folder = Some(Recovery::open(&self.disk, &self.root)?);
        }
        let folder = self.folder.as_mut().ok_or(Failure::Crash)?;
        let draft = self.drafts.entry(work).or_insert_with(|| folder.draft(work));
        Ok(draft.write(&self.disk, bytes, saving.version().number(), content, secrecy)?)
    }

    /// Retire un reste dont le fichier dit déjà tout : kyfTopo s'est arrêté entre l'enregistrement et le retrait de la copie. Le rend s'il
    /// est encore utile, et au moindre doute. Une copie plus récente que le fichier l'est : l'utilisateur voulait encore autre chose,
    /// comme un « Enregistrer sous » resté sans réponse.
    fn drop_saved(
        &self,
        left: kyf_storage::Leftover<D>,
        note: &Note,
        session: &Session,
    ) -> Option<kyf_storage::Leftover<D>> {
        // Un partage ou un lecteur amovible ne se touche pas sans un geste, et pourrait retenir ce fil.
        let Some(path) = note.path.as_deref().filter(|path| self.disk.is_at_hand(path)) else {
            return Some(left);
        };
        let whole = |session: &Session| session.saving().bytes(None).ok();
        let look = || {
            let (bytes, read) = self.disk.read(path).ok()?;
            let theirs = whole(&open(&bytes).ok()?.session)?;
            let found = self.disk.look(path).ok()?;
            let is_later = left.look.modified > found.modified + TOGETHER;
            let is_exposed = found.secrecy < note.secrecy(left.look.secrecy);
            (!is_later && !is_exposed && whole(session)? == theirs).then_some(read)
        };
        let Ok(Some(read)) = catch_unwind(AssertUnwindSafe(look)) else {
            return Some(left);
        };
        left.forget_saved(&self.disk, &read).err().map(|(left, _)| left)
    }

    /// Ajoute à `found` ce que d'autres lancements ont laissé, et rend combien de copies ne se lisent pas. Une copie d'un schéma que
    /// l'utilisateur effaçait quand kyfTopo s'est arrêté s'en va aussi.
    fn look(&mut self, found: &mut Vec<Leftover>) -> usize {
        let Ok(all) = leftovers(&self.disk, &self.root) else {
            return 1;
        };
        let mut unreadable = all.unreadable;
        // Les effacements interrompus, l'autre fil les dit.
        let gone = self.unfinished.all(&self.disk).gone;
        let gone: HashSet<RecentId> = gone.iter().map(|path| RecentId::of(path)).collect();
        for left in all.found {
            let read = || {
                let opened = open(&left.read(&self.disk).ok()?).ok()?;
                let note = opened.recovery.as_deref().and_then(Note::read);
                Some((opened.session, note.unwrap_or_default()))
            };
            let read = catch_unwind(AssertUnwindSafe(read));
            let Ok(Some((session, note))) = read else {
                unreadable += 1;
                continue;
            };
            let is_gone = note
                .path
                .as_deref()
                .is_some_and(|path| gone.contains(&RecentId::of(path)));
            let left = if is_gone {
                // Elle résiste : elle se propose, comme une autre.
                left.erase(&self.disk).err().map(|(left, _)| left)
            } else {
                self.drop_saved(left, &note, &session)
            };
            let Some(left) = left else { continue };
            let id = LeftoverId(self.next);
            self.next += 1;
            let secrecy = note.secrecy(left.look.secrecy);
            self.leftovers.insert(id, (left, note.path.clone()));
            found.push(Leftover {
                id,
                note,
                session,
                secrecy,
            });
        }
        unreadable
    }

    /// Fait quelque chose d'un reste, puis l'oublie. En cas d'échec, il est toujours là.
    fn settle(
        &mut self,
        id: LeftoverId,
        keep: impl FnOnce(
            &mut Self,
            &kyf_storage::Leftover<D>,
            Option<&Path>,
        ) -> Result<kyf_storage::Kept, Failure>,
    ) -> Result<(), Failure> {
        let (left, origin) = self.leftovers.remove(&id).ok_or(Failure::Crash)?;
        let kept = match keep(self, &left, origin.as_deref()) {
            Ok(kept) => kept,
            Err(failure) => {
                self.leftovers.insert(id, (left, origin));
                return Err(failure);
            }
        };
        if let Err((left, error)) = left.forget(&self.disk, &kept) {
            self.leftovers.insert(id, (left, origin));
            return Err(error.into());
        }
        Ok(())
    }

    fn take(&mut self, work: Work, id: LeftoverId, saving: &Saving) -> Result<(), Failure> {
        let content = Fingerprint::of(&saving.bytes(None)?);
        self.settle(id, |desk, left, _| {
            let bytes = left.read(&desk.disk)?;
            desk.put(work, saving, &bytes, content, left.look.secrecy)
        })
    }

    fn set_aside(&mut self, id: LeftoverId) -> Result<(), Failure> {
        self.settle(id, |desk, left, origin| {
            let bytes = left.read(&desk.disk)?;
            let secrecy = left.look.secrecy;
            Ok(desk
                .versions
                .keep(&desk.disk, left.owner(origin), Reason::SetAside, &bytes, secrecy)?)
        })
    }

    /// Efface les copies de ces travaux, et les restes de ce fichier. Rend combien résistent.
    fn erase(&mut self, path: &Path, works: &[Work]) -> usize {
        let resists = |work: &&Work| !self.withdraw(**work, |disk, draft| draft.discard(disk));
        let mut left = works.iter().filter(resists).count();
        let wanted = RecentId::of(path);
        let is_own =
            |origin: &Option<PathBuf>| origin.as_deref().is_some_and(|one| RecentId::of(one) == wanted);
        let own = self.leftovers.extract_if(|_, (_, origin)| is_own(origin));
        for (id, (one, origin)) in own.collect::<Vec<_>>() {
            if let Err((one, _)) = one.erase(&self.disk) {
                self.leftovers.insert(id, (one, origin));
                left += 1;
            }
        }
        // Ce fil vient peut-être d'en mettre une parmi les versions, après le passage de l'autre fil, qui les compte.
        self.versions.erase(&self.disk, path);
        left
    }

    /// kyfTopo se ferme. Ce qui reste sera retrouvé au prochain lancement ; un dossier vide s'en va.
    pub fn close(self) {
        if let Some(folder) = self.folder {
            folder.close(&self.disk);
        }
    }
}

fn guarded(act: impl FnOnce() -> Result<(), Failure>) -> Result<(), Failure> {
    catch_unwind(AssertUnwindSafe(act)).unwrap_or(Err(Failure::Crash))
}

#[cfg(test)]
mod tests {
    use super::unnumbered;

    #[test]
    fn le_numero_d_une_copie_ne_se_cumule_pas() {
        for (stem, plain) in [
            ("Siège", "Siège"),
            ("Siège (2)", "Siège"),
            ("Siège (12)", "Siège"),
            ("Siège (nord)", "Siège (nord)"),
            ("(2)", "(2)"),
            ("Siège ()", "Siège ()"),
        ] {
            assert_eq!(unnumbered(stem), plain);
        }
    }
}
