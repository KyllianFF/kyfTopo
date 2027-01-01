//! Une fenêtre simulée : des onglets, un guichet par emplacement, celui des reprises, et une horloge qui avance d'un coup jusqu'au prochain événement.

use crate::detour::{Act, Detour, Gate};
use crate::faux_disque::FakeDisk;
use kyf_app::files::{
    Demand, Errand, FileDesk, FileJob, FileReply, RecoveryDesk, RecoveryJob, RecoveryReply, Registry, Reply,
    ShelfDesk, ShelfJob, Spot, State, Work, open,
};
use kyf_app::model::{Document, Position};
use kyf_app::plan::Version;
use kyf_app::tabs::{Event, Notice, Tabs};
use kyf_app::{Command, samples};
use kyf_storage::{Disk, Fault, SystemDisk};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

pub const FOLDER: &str = "/schemas";
pub const LOCAL: &str = "/local";
pub const A: &str = "/schemas/a.kyftopo";
pub const B: &str = "/schemas/b.kyftopo";
/// Deux autres emplacements : un partage, et un disque amovible.
pub const SHARE: &str = "/partage";
pub const STICK: &str = "/usb";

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
struct Line<K, J> {
    waiting: VecDeque<(K, J)>,
    coming: Option<(Duration, Option<Reply>)>,
    /// Le temps que prend une demande, attentes du disque en plus.
    lasts: Duration,
    /// L'emplacement ne répond plus : rien ne commence, et une réponse en route n'arrive pas.
    mute: bool,
}

impl<K, J> Line<K, J> {
    fn new() -> Self {
        Self {
            waiting: VecDeque::new(),
            coming: None,
            lasts: ms(20),
            mute: false,
        }
    }

    /// Commence la demande suivante, si le fil est libre. Elle se fait tout de suite ; la réponse attend.
    fn start(&mut self, disk: &FakeDisk, now: Duration, run: impl FnOnce(K, J) -> Option<Reply>) {
        if self.coming.is_some() || self.mute {
            return;
        }
        let Some((key, job)) = self.waiting.pop_front() else {
            return;
        };
        let (before, count) = (disk.now(), disk.operations());
        let reply = run(key, job);
        // Ce qui ne touche pas au disque ne l'attend pas.
        let lasts = if reply.is_none() && disk.operations() == count {
            Duration::ZERO
        } else {
            self.lasts
        };
        self.coming = Some((now + lasts + (disk.now() - before), reply));
    }

    fn arrived(&mut self, now: Duration) -> Option<Option<Reply>> {
        if self.mute {
            return None;
        }
        let (_, reply) = self.coming.take_if(|(time, _)| *time <= now)?;
        Some(reply)
    }

    fn next(&self) -> Option<Duration> {
        let (time, _) = self.coming.as_ref().filter(|_| !self.mute)?;
        Some(*time)
    }
}

/// Un emplacement, avec son fil et son guichet.
struct Place {
    spot: Spot,
    line: Line<Errand, FileJob>,
    desk: FileDesk<Rough>,
}

pub struct World {
    pub disk: FakeDisk,
    pub weather: Rc<RefCell<Weather>>,
    pub tabs: Tabs,
    pub now: Duration,
    files: Vec<Place>,
    lasts: Duration,
    rough: Rough,
    registry: Registry,
    recovery: (Line<Work, RecoveryJob>, RecoveryDesk<Rough>),
    shelf: ShelfDesk<Rough>,
    /// Vrai : le fil des récents et des versions ne commence plus rien. Ses demandes attendent.
    pub is_shelf_mute: bool,
    shelf_waiting: VecDeque<ShelfJob>,
    /// Le temps que prend le plan de chaque version. `None` : il n'arrive jamais.
    pub plans: Option<Duration>,
    /// Le plan en calcul, et depuis quand.
    drawing: Option<(Version, Duration)>,
    /// Une modification à faire dès que la version d'un autre arrive, avant tout passage.
    pub at_theirs: Option<f64>,
    /// Ce qui est arrivé.
    pub events: Vec<Event>,
    /// Les demandes dont la réponse dit ce que le fichier contient : pour qui, et leurs opérations dans la trace du disque. Celles d'un
    /// fichier que l'onglet a quitté ne lui apprennent rien.
    pub looked: Vec<(Errand, Range<usize>)>,
    pub left: Vec<Errand>,
    /// Le nom de chaque demande partie, et son heure.
    pub sent: Vec<(Duration, &'static str)>,
}

impl World {
    pub fn new() -> Self {
        let disk = FakeDisk::default();
        for folder in [FOLDER, SHARE, STICK] {
            disk.make_folder(Path::new(folder)).unwrap();
        }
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
            files: Vec::new(),
            lasts: ms(20),
            registry: Registry::default(),
            shelf: ShelfDesk::new(
                rough.clone(),
                Path::new(LOCAL).join("recents"),
                versions.clone(),
                Path::new(LOCAL).join("reglages"),
            ),
            is_shelf_mute: false,
            shelf_waiting: VecDeque::new(),
            recovery: (Line::new(), RecoveryDesk::new(rough.clone(), recovery, versions)),
            rough,
            disk,
            weather,
            tabs: Tabs::new(),
            now: s(1),
            plans: Some(Duration::ZERO),
            drawing: None,
            at_theirs: None,
            events: Vec::new(),
            looked: Vec::new(),
            left: Vec::new(),
            sent: Vec::new(),
        }
    }

    /// Les fichiers, ou les copies de reprise, prennent ce temps-là.
    pub fn slow(&mut self, files: Duration, recovery: Duration) {
        self.lasts = files;
        for place in &mut self.files {
            place.line.lasts = files;
        }
        self.recovery.0.lasts = recovery;
    }

    /// L'emplacement de ce chemin se tait, ou parle de nouveau.
    pub fn mute(&mut self, path: &str, mute: bool) {
        self.place(&Spot::of(Path::new(path))).line.mute = mute;
    }

    fn place(&mut self, spot: &Spot) -> &mut Place {
        let rank = self.files.iter().position(|place| place.spot == *spot);
        let rank = rank.unwrap_or_else(|| {
            let versions = Path::new(LOCAL).join("versions");
            let mut line = Line::new();
            line.lasts = self.lasts;
            self.files.push(Place {
                spot: spot.clone(),
                line,
                desk: FileDesk::new(self.rough.clone(), versions, self.registry.clone()),
            });
            self.files.len() - 1
        });
        &mut self.files[rank]
    }

    /// Le plan de ce que l'on regarde, comme la fenêtre le calcule : pour la dernière version seulement.
    fn draw(&mut self) {
        let (Some(time), Some(session)) = (self.plans, self.tabs.session_mut()) else {
            self.drawing = None;
            return;
        };
        let Some(draft) = session.draft() else {
            self.drawing = None;
            return;
        };
        let started = self.drawing.filter(|(version, _)| *version == draft.version());
        let (_, since) = *self
            .drawing
            .insert(started.unwrap_or((draft.version(), self.now)));
        if self.now - since >= time {
            self.drawing = None;
            assert!(session.receive(draft.compute()));
        }
    }

    /// Vrai si toutes les demandes ont leur réponse.
    pub fn is_quiet(&self) -> bool {
        let lines = self.files.iter().map(|place| &place.line);
        let mut lines = lines.map(|line| line.waiting.is_empty() && line.coming.is_none());
        lines.all(|quiet| quiet) && self.recovery.0.waiting.is_empty() && self.recovery.0.coming.is_none()
    }

    /// Fait tout ce qui est dû maintenant.
    pub fn settle(&mut self) {
        for turn in 0.. {
            let last = &self.sent[self.sent.len().saturating_sub(8)..];
            assert!(turn < 200, "les onglets tournent sans fin : {last:?}");
            self.draw();
            // Un passage ne change jamais ce qui est à l'écran : l'utilisateur a pu agir depuis la dernière réponse.
            let states = |tabs: &Tabs| -> Vec<(Work, Version)> {
                let states = tabs.all().iter().map(|tab| (tab.work(), tab.session().version()));
                states.collect()
            };
            let before = states(&self.tabs);
            let demands = self.tabs.tick(self.now);
            for after in states(&self.tabs) {
                assert!(before.contains(&after), "un passage a remplacé un schéma");
            }
            let mut left = Vec::new();
            for demand in demands {
                match demand {
                    Demand::File(errand, job) => {
                        if matches!(job, FileJob::Forget) {
                            left.push(errand.clone());
                        }
                        self.sent.push((self.now, file_job(&job)));
                        let place = self.place(errand.spot());
                        place.line.waiting.push_back((errand, job));
                    }
                    Demand::Recovery(work, job) => {
                        self.sent.push((self.now, recovery_job(&job)));
                        self.recovery.0.waiting.push_back((work, job));
                    }
                    Demand::Shelf(job) => self.shelf_waiting.push_back(job),
                }
            }
            let mut has_told = false;
            while !self.is_shelf_mute
                && let Some(job) = self.shelf_waiting.pop_front()
            {
                if let Some(reply) = self.shelf.run(job) {
                    self.tabs.receive(Reply::Shelf(reply), self.now);
                    has_told = true;
                }
            }
            self.left.append(&mut left);
            let mut replies = Vec::new();
            for Place { line, desk, .. } in &mut self.files {
                line.start(&self.disk, self.now, |errand, job| {
                    let start = self.disk.operations();
                    let reply = desk.run(&errand, job)?;
                    let is_seen = matches!(
                        reply,
                        FileReply::Opened(_)
                            | FileReply::Saved(..)
                            | FileReply::Confirmed(_)
                            | FileReply::Outside(_)
                            | FileReply::Theirs(_)
                            | FileReply::Changed(..)
                            | FileReply::Attached(..)
                    );
                    if is_seen {
                        self.looked.push((errand.clone(), start..self.disk.operations()));
                    }
                    Some(Reply::File(errand, reply))
                });
                replies.push(line.arrived(self.now));
            }
            let (line, desk) = &mut self.recovery;
            line.start(&self.disk, self.now, |work, job| {
                Some(Reply::Recovery(work, desk.run(work, job)))
            });
            replies.push(self.recovery.0.arrived(self.now));
            let any = has_told || replies.iter().any(Option::is_some);
            for reply in replies.into_iter().flatten().flatten() {
                let is_theirs = matches!(&reply, Reply::File(_, FileReply::Theirs(_)));
                self.tabs.receive(reply, self.now);
                if is_theirs && let Some(by) = self.at_theirs.take() {
                    self.edit(by);
                }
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
        for turn in 0.. {
            let last = &self.sent[self.sent.len().saturating_sub(8)..];
            assert!(turn < 20_000, "le temps n'avance plus : {last:?}, {:?}", self.now);
            self.settle();
            check(self);
            if self.now >= until {
                return;
            }
            let files = self.files.iter().map(|place| place.line.next());
            let drawn = self
                .drawing
                .zip(self.plans)
                .map(|((_, since), time)| since + time);
            let coming = files.chain([self.recovery.0.next(), self.tabs.wake(self.now), drawn]);
            let next = coming.flatten().min().unwrap_or(until).min(until);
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

    /// Ce travail est quelque part sur le disque : fichier, copie de reprise ou version. Un aperçu ne compte pas : personne ne le rouvre.
    pub fn is_kept(&self, document: &Document) -> bool {
        let all = self.under("/").into_iter();
        let mut all = all.filter(|path| !path.starts_with("/local/recents"));
        all.any(|path| {
            let content = self.disk.content(&path);
            content
                .is_some_and(|content| open(&content).is_ok_and(|found| found.session.document() == document))
        })
    }

    /// « Enregistré » n'est jamais dit d'un fichier qui a autre chose. Seulement quand un autre n'y touche pas.
    pub fn check_saved(&self) {
        for tab in self.tabs.all() {
            if tab.state(self.now) == State::Saved {
                let path = tab.keeping().path().unwrap().to_str().unwrap();
                let content = self.disk.content(path).and_then(|content| open(&content).ok());
                let content = content.map(|found| found.session.document().clone());
                assert!(
                    content.as_ref() == Some(tab.session().document()),
                    "« enregistré » à tort, à {:?}",
                    self.now
                );
            }
        }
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

    /// Pareil, s'il se lit.
    pub fn read_any(&self, path: &str) -> Option<Document> {
        let opened = open(&self.disk.content(path)?).ok()?;
        Some(opened.session.document().clone())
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
        FileJob::SaveBeside { .. } => "beside",
        FileJob::KeepMine(..) => "mine",
        FileJob::ReadTheirs(_) => "theirs",
        FileJob::Adopt(_) => "adopt",
        FileJob::Find(..) => "find",
        FileJob::Check => "check",
        FileJob::Confirm(_) => "confirm",
        FileJob::Hide => "hide",
        FileJob::Show => "show",
        FileJob::Forget => "forget",
        FileJob::Remove(_) => "remove",
    }
}

fn recovery_job(job: &RecoveryJob) -> &'static str {
    match job {
        RecoveryJob::Write(..) => "draft",
        RecoveryJob::Retire(_) => "retire",
        RecoveryJob::Leftovers => "leftovers",
        RecoveryJob::Take(..) => "take",
        RecoveryJob::SetAside(_) => "set aside",
        RecoveryJob::Discard => "discard",
        RecoveryJob::GiveUp(_) => "give up",
        RecoveryJob::PutAside(_) => "put aside",
        RecoveryJob::Erase(..) => "erase",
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
