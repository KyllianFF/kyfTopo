//! Une fenêtre simulée : des onglets, les deux guichets du disque, et une horloge qui avance d'un coup jusqu'au prochain événement.

use crate::detour::{Act, Detour, Gate};
use crate::faux_disque::FakeDisk;
use kyf_app::files::{
    Demand, FileDesk, FileJob, FileReply, RecoveryDesk, RecoveryJob, RecoveryReply, Reply, State, Work, open,
};
use kyf_app::model::{Document, Position};
use kyf_app::tabs::{Event, Notice, Tabs};
use kyf_app::{Command, samples};
use kyf_storage::{Disk, Fault, SystemDisk};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

pub const FOLDER: &str = "/schemas";
pub const LOCAL: &str = "/local";
pub const A: &str = "/schemas/a.kyftopo";
pub const B: &str = "/schemas/b.kyftopo";

pub const fn ms(time: u64) -> Duration {
    Duration::from_millis(time)
}

pub const fn s(time: u64) -> Duration {
    Duration::from_secs(time)
}

/// Ce que rend Windows pour tout un dossier. `None` : tout va bien.
#[derive(Default)]
pub struct Weather {
    /// Le dossier des schémas ne répond pas.
    pub away: bool,
    /// Rien ne s'y écrit, avec ce code.
    pub files: Option<u32>,
    /// Rien ne s'écrit dans les données de ce poste, avec ce code.
    pub local: Option<u32>,
}

#[derive(Clone)]
struct Sky(Rc<RefCell<Weather>>);

impl Gate for Sky {
    fn ask(&self, path: &Path, act: Act) -> Result<(), Fault> {
        let weather = self.0.borrow();
        let is_file = path.starts_with(FOLDER);
        let code = match act {
            _ if is_file && weather.away => Some(53),
            Act::Write if is_file => weather.files,
            Act::Write => weather.local,
            Act::Read => None,
        };
        code.map_or(Ok(()), |code| Err(Fault::windows(code)))
    }
}

type Rough = Detour<FakeDisk, Sky>;

/// Un fil simulé : ses demandes, et la réponse en route avec son heure d'arrivée.
struct Line<J> {
    waiting: VecDeque<(Work, J)>,
    coming: Option<(Duration, Option<Reply>)>,
    /// Le temps que prend une demande, attentes du disque en plus.
    pub lasts: Duration,
}

impl<J> Line<J> {
    fn new() -> Self {
        Self {
            waiting: VecDeque::new(),
            coming: None,
            lasts: ms(20),
        }
    }

    /// Commence la demande suivante, si le fil est libre. Elle se fait tout de suite ; la réponse attend.
    fn start(&mut self, disk: &FakeDisk, now: Duration, run: impl FnOnce(Work, J) -> Option<Reply>) {
        if self.coming.is_some() {
            return;
        }
        let Some((work, job)) = self.waiting.pop_front() else {
            return;
        };
        let before = disk.now();
        let reply = run(work, job);
        self.coming = Some((now + self.lasts + (disk.now() - before), reply));
    }

    fn arrived(&mut self, now: Duration) -> Option<Option<Reply>> {
        let (_, reply) = self.coming.take_if(|(time, _)| *time <= now)?;
        Some(reply)
    }
}

pub struct World {
    pub disk: FakeDisk,
    pub weather: Rc<RefCell<Weather>>,
    pub tabs: Tabs,
    pub now: Duration,
    files: (Line<FileJob>, FileDesk<Rough>),
    recovery: (Line<RecoveryJob>, RecoveryDesk<Rough>),
    /// Ce qui est arrivé.
    pub events: Vec<Event>,
    /// Le nom de chaque demande partie, et son heure.
    pub sent: Vec<(Duration, &'static str)>,
}

impl World {
    pub fn new() -> Self {
        let disk = FakeDisk::default();
        disk.make_folder(Path::new(FOLDER)).unwrap();
        Self::on(disk)
    }

    /// Un nouveau lancement, sur ce disque-là.
    pub fn on(disk: FakeDisk) -> Self {
        let weather = Rc::new(RefCell::new(Weather::default()));
        let rough = Detour {
            disk: disk.clone(),
            before: Sky(Rc::clone(&weather)),
        };
        let (recovery, versions) = (
            Path::new(LOCAL).join("reprise"),
            Path::new(LOCAL).join("versions"),
        );
        Self {
            files: (Line::new(), FileDesk::new(rough.clone(), versions.clone())),
            recovery: (Line::new(), RecoveryDesk::new(rough, recovery, versions)),
            disk,
            weather,
            tabs: Tabs::new(),
            now: s(1),
            events: Vec::new(),
            sent: Vec::new(),
        }
    }

    /// Les fichiers, ou les copies de reprise, prennent ce temps-là.
    pub fn slow(&mut self, files: Duration, recovery: Duration) {
        self.files.0.lasts = files;
        self.recovery.0.lasts = recovery;
    }

    /// Fait tout ce qui est dû maintenant.
    pub fn settle(&mut self) {
        for turn in 0.. {
            assert!(turn < 200, "les onglets tournent sans fin");
            for demand in self.tabs.tick(self.now) {
                match demand {
                    Demand::File(work, job) => {
                        self.sent.push((self.now, file_job(&job)));
                        self.files.0.waiting.push_back((work, job));
                    }
                    Demand::Recovery(work, job) => {
                        self.sent.push((self.now, recovery_job(&job)));
                        self.recovery.0.waiting.push_back((work, job));
                    }
                }
            }
            let (line, desk) = &mut self.files;
            line.start(&self.disk, self.now, |work, job| {
                desk.run(work, job).map(|reply| Reply::File(work, reply))
            });
            let (line, desk) = &mut self.recovery;
            line.start(&self.disk, self.now, |work, job| {
                Some(Reply::Recovery(work, desk.run(work, job)))
            });
            let replies = [self.files.0.arrived(self.now), self.recovery.0.arrived(self.now)];
            let any = replies.iter().any(Option::is_some);
            for reply in replies.into_iter().flatten().flatten() {
                self.tabs.receive(reply, self.now);
            }
            self.events.extend(self.tabs.events());
            if !any && self.tabs.wake(self.now).is_none_or(|wake| wake > self.now) {
                return;
            }
        }
    }

    /// Laisse passer du temps ; `check` voit le monde après chaque événement.
    pub fn pass_with(&mut self, time: Duration, mut check: impl FnMut(&Self)) {
        let until = self.now + time;
        loop {
            self.settle();
            check(self);
            if self.now >= until {
                return;
            }
            let coming = [
                self.files.0.coming.as_ref().map(|(time, _)| *time),
                self.recovery.0.coming.as_ref().map(|(time, _)| *time),
                self.tabs.wake(self.now),
            ];
            let next = coming.into_iter().flatten().min().unwrap_or(until).min(until);
            let next = next.max(self.now + Duration::from_nanos(1));
            self.disk.tick(next - self.now);
            self.now = next;
        }
    }

    pub fn pass(&mut self, time: Duration) {
        self.pass_with(time, |_| {});
    }

    /// Ouvre un fichier et attend.
    pub fn open(&mut self, path: &str) -> Work {
        self.tabs.open([PathBuf::from(path)]);
        self.pass(ms(100));
        self.shown()
    }

    pub fn shown(&self) -> Work {
        self.tabs.shown().unwrap().work()
    }

    /// Déplace le premier équipement du schéma que l'on regarde.
    pub fn edit(&mut self, by: f64) {
        let session = self.tabs.session_mut().unwrap();
        let objects = vec![session.document().devices()[0].id.clone()];
        let by = Position { x: by, y: 0.0 };
        session.play(&Command::Move { objects, by }).unwrap().unwrap();
    }

    pub fn undo(&mut self) {
        assert!(self.tabs.session_mut().unwrap().undo().unwrap());
    }

    pub fn document(&self) -> Document {
        self.tabs.shown().unwrap().session().document().clone()
    }

    pub fn state(&self) -> State {
        self.tabs.shown().unwrap().state(self.now)
    }

    /// Ce que contient un fichier.
    pub fn read(&self, path: &str) -> Option<Document> {
        Some(
            open(&self.disk.content(path)?)
                .unwrap()
                .session
                .document()
                .clone(),
        )
    }

    /// Les fichiers sous ce dossier de `/local`.
    pub fn local(&self, folder: &str) -> Vec<String> {
        self.under(&format!("{LOCAL}/{folder}"))
    }

    pub fn under(&self, folder: &str) -> Vec<String> {
        let names = self.disk.names();
        let mine = names.into_iter().filter(|name| name.starts_with(folder));
        mine.filter(|name| name.ends_with(".kyftopo")).collect()
    }

    /// Les phrases dites depuis le dernier appel.
    pub fn said(&mut self) -> Vec<Notice> {
        let events = std::mem::take(&mut self.events);
        let said = events.into_iter().filter_map(|event| match event {
            Event::Said(_, notice) => Some(notice),
            _ => None,
        });
        said.collect()
    }

    pub fn count(&self, job: &str) -> usize {
        self.sent.iter().filter(|(_, sent)| *sent == job).count()
    }
}

/// Les octets d'un schéma, comme kyfTopo les écrit.
pub fn bytes(document: Document) -> Vec<u8> {
    kyf_app::session::Session::new(document)
        .saving()
        .bytes(None)
        .unwrap()
}

/// Un petit schéma. Un autre par numéro.
pub fn small(number: u32) -> Document {
    let document = samples::template(samples::Template::ALL[0]).unwrap();
    let mut session = kyf_app::session::Session::new(document);
    let objects = vec![session.document().devices()[1].id.clone()];
    let by = Position {
        x: 0.0,
        y: f64::from(number) * 20.0,
    };
    let _ = session.play(&Command::Move { objects, by }).unwrap();
    session.document().clone()
}

fn file_job(job: &FileJob) -> &'static str {
    match job {
        FileJob::Open(_) => "open",
        FileJob::Save(_) => "save",
        FileJob::SaveAs { .. } => "save as",
        FileJob::SaveBeside(_) => "beside",
        FileJob::KeepMine(..) => "mine",
        FileJob::ReadTheirs(_) => "theirs",
        FileJob::Adopt(_) => "adopt",
        FileJob::Find(..) => "find",
        FileJob::Check => "check",
        FileJob::Confirm(_) => "confirm",
        FileJob::Hide => "hide",
        FileJob::Show => "show",
        FileJob::Forget => "forget",
    }
}

fn recovery_job(job: &RecoveryJob) -> &'static str {
    match job {
        RecoveryJob::Write(..) => "draft",
        RecoveryJob::Retire(_) => "retire",
        RecoveryJob::Leftovers => "leftovers",
        RecoveryJob::Take(..) => "take",
        RecoveryJob::SetAside(_) => "set aside",
    }
}

/// Les types que les fils demandent.
#[test]
fn les_guichets_partent_sur_un_autre_fil() {
    fn goes<T: Send>() {}
    goes::<FileDesk<SystemDisk>>();
    goes::<RecoveryDesk<SystemDisk>>();
    goes::<Demand>();
    goes::<FileReply>();
    goes::<RecoveryReply>();
}
