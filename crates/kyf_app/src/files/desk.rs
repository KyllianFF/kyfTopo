//! Ce qui se fait sur le disque, une demande à la fois : un guichet pour les fichiers, un autre pour les copies de reprise.
//!
//! Un guichet répond toujours, même si un schéma le fait échouer : sans réponse, son onglet attendrait sans fin.

use super::jobs::{
    EXTENSION, Failure, FileJob, FileReply, Found, Leftover, LeftoverId, Lock, NotOpened, Overwrite, Place,
    RecoveryJob, RecoveryReply, Spare, Unopened,
};
use super::{Foreign, Note, Saving, open};
use kyf_storage::{
    Cause, Disk, Draft, Fingerprint, OpenFile, Outside, Reason, Recovery, Saved, Secrecy, Step, StorageError,
    Versions, Work, leftovers,
};
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

/// Les noms essayés pour « Enregistrer la mienne à côté », au plus.
const BESIDE: u32 = 99;

/// Le fichier d'un travail.
struct Held {
    file: OpenFile,
    /// Son onglet est fermé : un autre peut ouvrir le même fichier.
    hidden: bool,
    /// Relu à la demande, pas encore adopté.
    theirs: Option<OpenFile>,
}

/// Le guichet des fichiers.
pub struct FileDesk<D: Disk> {
    disk: D,
    versions: Versions,
    held: HashMap<Work, Held>,
}

/// Comment finit une demande : par sa réponse, ou par un échec.
type Answer = Result<FileReply, Failure>;

impl<D: Disk> FileDesk<D> {
    /// `versions` : le dossier des versions.
    pub fn new(disk: D, versions: PathBuf) -> Self {
        Self {
            disk,
            versions: Versions::new(versions),
            held: HashMap::new(),
        }
    }

    /// Fait une demande. `None` pour celles qui n'ont pas de réponse.
    pub fn run(&mut self, work: Work, job: FileJob) -> Option<FileReply> {
        let is_open = matches!(job, FileJob::Open(_));
        let done = catch_unwind(AssertUnwindSafe(|| self.answer(work, job)));
        Some(match done {
            Ok(answer) => self.dated(work, answer?.unwrap_or_else(FileReply::Failed)),
            Err(_) if is_open => FileReply::NotOpened(Box::new(NotOpened {
                why: Unopened::Crash,
                spare: None,
            })),
            Err(_) => FileReply::Failed(Failure::Crash),
        })
    }

    /// Un fichier changé ailleurs : dit aussi depuis quand.
    fn dated(&self, work: Work, reply: FileReply) -> FileReply {
        let found = match &reply {
            FileReply::Outside(Outside::Changed(found)) => Some(*found),
            FileReply::Failed(failure) => match failure.cause() {
                Some(Cause::Changed(found)) => Some(found),
                _ => None,
            },
            _ => None,
        };
        let Some(found) = found else { return reply };
        let held = self.held.get(&work);
        let look = held.and_then(|held| self.disk.look(held.file.target()).ok());
        FileReply::Changed(found, look.map(|look| look.modified))
    }

    fn answer(&mut self, work: Work, job: FileJob) -> Option<Answer> {
        Some(match job {
            FileJob::Open(path) => self.open(work, &path),
            FileJob::Save(saving) => self.save(work, &saving),
            FileJob::SaveAs {
                path,
                saving,
                overwrite,
            } => self.save_as(work, &path, &saving, overwrite),
            FileJob::SaveBeside(saving) => self.save_beside(work, &saving),
            FileJob::KeepMine(found, saving) => {
                let held = self.of(work);
                held.map(|held| held.file.overrule(found))
                    .and_then(|()| self.save(work, &saving))
            }
            FileJob::ReadTheirs(mine) => self.read_theirs(work, mine.as_ref()),
            FileJob::Adopt(found) => {
                self.adopt(work, found);
                return None;
            }
            FileJob::Find(path, known) => self.find(work, &path, known.as_deref()),
            FileJob::Check => self.check(work),
            FileJob::Confirm(version) => {
                let disk = &self.disk;
                let held = held(&mut self.held, work);
                held.and_then(|held| Ok(held.file.confirm(disk, version.number())?))
                    .map(FileReply::Confirmed)
            }
            FileJob::Hide => {
                if let Ok(held) = self.of(work) {
                    held.hidden = true;
                }
                return None;
            }
            FileJob::Show => {
                let path = self.of(work).map(|held| held.file.target().to_owned());
                match path.map(|path| self.other_at(work, &path)) {
                    Ok(Some(other)) => Ok(FileReply::TakenBy(other)),
                    Ok(None) => {
                        let _ = self.of(work).map(|held| held.hidden = false);
                        self.check(work)
                    }
                    Err(failure) => Err(failure),
                }
            }
            FileJob::Forget => {
                self.held.remove(&work);
                return None;
            }
        })
    }

    fn of(&mut self, work: Work) -> Result<&mut Held, Failure> {
        held(&mut self.held, work)
    }

    /// L'autre onglet qui a ce fichier, par n'importe quel chemin.
    fn other_at(&self, work: Work, path: &Path) -> Option<Work> {
        let others = self
            .held
            .iter()
            .filter(|(other, held)| **other != work && !held.hidden);
        let mut same = others.filter(|(_, held)| held.file.is_at(&self.disk, path));
        same.next().map(|(other, _)| *other)
    }

    fn hold(&mut self, work: Work, file: OpenFile) -> Place {
        let place = Place::of(&file);
        let held = Held {
            file,
            hidden: false,
            theirs: None,
        };
        self.held.insert(work, held);
        place
    }

    fn open(&mut self, work: Work, path: &Path) -> Answer {
        if let Some(other) = self.other_at(work, path) {
            return Ok(FileReply::TakenBy(other));
        }
        Ok(match self.read(path, work) {
            Ok((file, found)) => {
                self.hold(work, file);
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
        let target = self.disk.resolve(path).ok().filter(|_| is_damaged);
        let spare = target.and_then(|target| {
            let mut all = self.versions.of(&self.disk, &target);
            all.find_map(|(taken, bytes)| {
                let session = read_schema(&bytes).ok()?;
                Some(Spare { session, taken })
            })
        });
        NotOpened { why, spare }
    }

    fn save(&mut self, work: Work, saving: &Saving) -> Answer {
        let bytes = saving.checked()?;
        let held = held(&mut self.held, work)?;
        let saved = held
            .file
            .save(&self.disk, &self.versions, &bytes, saving.version().number())?;
        Ok(FileReply::Saved(saved, Place::of(&held.file)))
    }

    /// Les octets d'une copie. Un schéma que nous ne savons pas réécrire se copie tel quel.
    fn copied(&mut self, work: Work, saving: &Saving) -> Result<Vec<u8>, Failure> {
        if !saving.is_locked() {
            return Ok(saving.checked()?);
        }
        let disk = &self.disk;
        let held = held(&mut self.held, work)?;
        let (now, bytes) = OpenFile::open(disk, held.file.target(), work)?;
        if now.fingerprint() != held.file.fingerprint() {
            let cause = Cause::Changed(now.fingerprint());
            return Err(refused(cause, Step::Compare));
        }
        Ok(bytes)
    }

    fn save_as(&mut self, work: Work, path: &Path, saving: &Saving, overwrite: Overwrite) -> Answer {
        if let Some(other) = self.other_at(work, path) {
            return Ok(FileReply::TakenBy(other));
        }
        let is_own = self
            .held
            .get(&work)
            .is_some_and(|held| held.file.is_at(&self.disk, path));
        if is_own {
            return self.save(work, saving);
        }
        let bytes = self.copied(work, saving)?;
        let revision = saving.version().number();
        let there = match OpenFile::open(&self.disk, path, work) {
            Ok((file, _)) => Some(file),
            Err(error) if matches!(error.cause, Cause::Missing | Cause::Unreachable) => None,
            Err(error) => return Err(error.into()),
        };
        let (file, saved) = match there {
            Some(mut file) => {
                let found = file.fingerprint();
                if !(overwrite == Overwrite::Confirmed || overwrite == Overwrite::Only(found)) {
                    return Ok(FileReply::Exists(path.to_owned(), found));
                }
                let saved = file.save(&self.disk, &self.versions, &bytes, revision)?;
                (file, saved)
            }
            None => match self.create(work, path, &bytes, revision)? {
                Some(done) => done,
                // Apparu à l'instant : personne n'a dit oui pour celui-là.
                None => {
                    let (file, _) = OpenFile::open(&self.disk, path, work)?;
                    return Ok(FileReply::Exists(path.to_owned(), file.fingerprint()));
                }
            },
        };
        Ok(FileReply::Saved(saved, self.hold(work, file)))
    }

    /// `None` si le nom est pris.
    fn create(
        &self,
        work: Work,
        path: &Path,
        bytes: &[u8],
        revision: u64,
    ) -> Result<Option<(OpenFile, Saved)>, Failure> {
        match OpenFile::create(&self.disk, path, bytes, revision, work) {
            Ok(done) => Ok(Some(done)),
            Err(error) if error.cause == Cause::Exists => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    fn save_beside(&mut self, work: Work, saving: &Saving) -> Answer {
        let target = self.of(work)?.file.target().to_owned();
        let folder = target.parent().unwrap_or(Path::new(""));
        let stem = target.file_stem().unwrap_or_default().to_string_lossy();
        let bytes = self.copied(work, saving)?;
        for number in 2..=BESIDE {
            let name = format!("{} ({number}).{EXTENSION}", unnumbered(&stem));
            let path = folder.join(name);
            // Ne pas écrire tout un temporaire pour un nom que l'on voit déjà pris.
            if self.disk.look(&path).is_ok() {
                continue;
            }
            if let Some((file, saved)) = self.create(work, &path, &bytes, saving.version().number())? {
                return Ok(FileReply::Saved(saved, self.hold(work, file)));
            }
        }
        Err(refused(Cause::Exists, Step::Create))
    }

    fn read_theirs(&mut self, work: Work, mine: Option<&Saving>) -> Answer {
        let file = &self.of(work)?.file;
        let (target, secrecy) = (file.target().to_owned(), file.secrecy());
        if let Some(mine) = mine {
            let bytes = mine.checked()?;
            self.versions
                .keep(&self.disk, Some(&target), Reason::SetAside, &bytes, secrecy)?;
        }
        match self.read(&target, work) {
            Ok((file, found)) => {
                self.of(work)?.theirs = Some(file);
                Ok(FileReply::Theirs(Box::new(found)))
            }
            Err(Unopened::Storage(error)) => Err(error.into()),
            Err(why) => {
                let spare = None;
                Ok(FileReply::NotOpened(Box::new(NotOpened { why, spare })))
            }
        }
    }

    fn adopt(&mut self, work: Work, found: Fingerprint) {
        if let Ok(held) = self.of(work)
            && let Some(file) = held.theirs.take_if(|file| file.fingerprint() == found)
        {
            held.file = file;
        }
    }

    fn find(&mut self, work: Work, path: &Path, known: Option<&str>) -> Answer {
        if let Some(other) = self.other_at(work, path) {
            return Ok(FileReply::TakenBy(other));
        }
        let (file, _) = OpenFile::open(&self.disk, path, work)?;
        let access = kyf_format::Access::Write;
        let lock = Lock::of(&access, file.obstacle(&self.disk));
        let found = file.fingerprint();
        let is_known = known.is_some_and(|known| found.to_string() == known);
        let place = self.hold(work, file);
        Ok(FileReply::Attached(place, lock, (!is_known).then_some(found)))
    }

    fn check(&mut self, work: Work) -> Answer {
        let held = held(&mut self.held, work)?;
        Ok(FileReply::Outside(held.file.check(&self.disk)?))
    }
}

/// Le fichier d'un travail. Il y en a toujours un quand on le demande : sinon, c'est un défaut du programme.
fn held(all: &mut HashMap<Work, Held>, work: Work) -> Result<&mut Held, Failure> {
    all.get_mut(&work).ok_or(Failure::Crash)
}

fn refused(cause: Cause, step: Step) -> Failure {
    Failure::Storage(StorageError {
        cause,
        step,
        system: None,
    })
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

/// Le guichet des copies de reprise. Il ne touche que les données de ce poste.
pub struct RecoveryDesk<D: Disk> {
    disk: D,
    root: PathBuf,
    versions: Versions,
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
            versions: Versions::new(versions),
            folder: None,
            drafts: HashMap::new(),
            leftovers: HashMap::new(),
            next: 0,
        }
    }

    /// Fait une demande.
    pub fn run(&mut self, work: Work, job: RecoveryJob) -> RecoveryReply {
        match job {
            RecoveryJob::Write(saving, note, secrecy) => {
                let done = guarded(|| self.write(work, &saving, note, secrecy));
                RecoveryReply::Written(saving.version(), done)
            }
            RecoveryJob::Retire(saved) => {
                let draft = self.drafts.get_mut(&work);
                RecoveryReply::Retired(draft.is_none_or(|draft| draft.retire(&self.disk, &saved)))
            }
            RecoveryJob::Leftovers => {
                let (found, unreadable) = self.look();
                RecoveryReply::Leftovers(found, unreadable)
            }
            RecoveryJob::Take(id, saving) => RecoveryReply::Taken(guarded(|| self.take(work, id, &saving))),
            RecoveryJob::SetAside(id) => RecoveryReply::SetAside(id, guarded(|| self.set_aside(id))),
        }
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

    fn look(&mut self) -> (Vec<Leftover>, usize) {
        let Ok(all) = leftovers(&self.disk, &self.root) else {
            return (Vec::new(), 1);
        };
        let mut unreadable = all.unreadable;
        let mut found = Vec::new();
        for left in all.found {
            let read = left.read(&self.disk).ok().and_then(|bytes| {
                let opened = catch_unwind(|| open(&bytes)).ok()?.ok()?;
                let note = opened.recovery.as_deref().and_then(Note::read);
                Some((opened.session, note.unwrap_or_default()))
            });
            let Some((session, note)) = read else {
                unreadable += 1;
                continue;
            };
            let id = LeftoverId(self.next);
            self.next += 1;
            let secrecy = left.look.secrecy;
            self.leftovers.insert(id, (left, note.path.clone()));
            found.push(Leftover {
                id,
                note,
                session,
                secrecy,
            });
        }
        (found, unreadable)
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
                .keep(&desk.disk, origin, Reason::SetAside, &bytes, secrecy)?)
        })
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
