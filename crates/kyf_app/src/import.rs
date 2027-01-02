//! Importer le dessin d'un autre programme : le lire hors du fil de la fenêtre, dire ce qui en est repris, puis le garder.
//!
//! Un fichier donne un seul schéma, avec les pages que l'on coche. Rien n'est posé avant « Garder ». Le fichier d'origine se lit, et ne
//! s'écrit jamais. Les phrases sont dans [`texts`].

mod keep;
pub mod texts;

use crate::files::Foreign;
use crate::session::Session;
use crate::texts::named;
use keep::Keep;
use kyf_exchange::drawio::{self, ImportError, Numbers, Progress, Reason, Report, Taken};
use kyf_exchange::{kyfrev, visio};
use kyf_model::{
    Document, MAX_ALL_INTERFACES, MAX_OBJECTS, MAX_SIZE, MAX_TITLE, ObjectId, Vlan, VlanId, shorten,
};
use kyf_storage::{OpenFile, SystemDisk, Work};
pub use kyf_storage::{Secrecy, StorageError};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex, PoisonError};

/// Équipements et câbles de tous les aperçus réunis, au plus. Un petit fichier peut poser les mêmes sur deux cents pages : au-delà, une page
/// n'a plus d'aperçu, et se garde comme les autres.
const MOST_DRAWN: usize = 2 * MAX_OBJECTS;
/// Leurs interfaces, au plus.
const MOST_PORTS: usize = MAX_ALL_INTERFACES;
/// Ce qu'ils pèsent, au plus : chacun a sa copie des VLAN et de la description du schéma.
const MOST_BYTES: usize = MAX_SIZE;

/// D'où viennent les octets d'un fichier, et si le système le chiffre. Appelé hors du fil de la fenêtre.
pub type Source = Arc<dyn Fn(&Path) -> Result<(Vec<u8>, Secrecy), StorageError> + Send + Sync>;

/// Le disque de ce poste. Il lit seulement.
pub fn disk() -> Source {
    Arc::new(|path| {
        let (file, bytes) = OpenFile::open(&SystemDisk, path, Work::start())?;
        Ok((bytes, file.secrecy()))
    })
}

/// Le programme d'où vient un dessin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Program {
    /// kyfRev.
    KyfRev,
    /// draw.io.
    DrawIo,
    /// Visio.
    Visio,
}

impl Program {
    /// D'après ce qui a été reconnu dans le contenu : le nom peut mentir. Ce qui n'est à personne se lit comme un dessin de draw.io, qui dit
    /// pourquoi il refuse.
    fn of(bytes: &[u8], foreign: Option<Foreign>) -> Self {
        if Foreign::is_archive(bytes) || foreign == Some(Foreign::Visio) {
            Self::Visio
        } else if foreign == Some(Foreign::KyfRev) || Foreign::is_json(bytes) {
            Self::KyfRev
        } else {
            Self::DrawIo
        }
    }

    /// D'après le nom, quand le fichier ne se lit pas du tout.
    fn named(path: &Path) -> Self {
        let end = path.extension().unwrap_or_default();
        let visio = ["vsdx", "vsdm", "vsd", "vdx"];
        if visio.iter().any(|own| end.eq_ignore_ascii_case(own)) {
            Self::Visio
        } else if end.eq_ignore_ascii_case("json") {
            Self::KyfRev
        } else {
            Self::DrawIo
        }
    }
}

/// Pourquoi un dessin n'est pas importé. Il n'a pas été changé.
#[derive(Debug)]
pub enum Refused {
    /// Le disque refuse.
    Storage(StorageError),
    /// Son contenu.
    Content(Program, ImportError),
    /// Ce qui n'arrive qu'à un schéma de kyfRev.
    KyfRev(kyfrev::ImportError),
    /// Ce qui n'arrive qu'à un fichier de Visio.
    Visio(visio::ImportError),
    /// Office l'a protégé : ses pages sont chiffrées.
    Locked,
    /// C'est une image, peut-être exportée par draw.io.
    Picture,
    /// Il n'a aucun équipement. Son compte rendu dit ce qui s'y trouve.
    Empty(Box<Draft>),
    /// Le lire a fait échouer le programme, sans gêner les autres schémas.
    Crash,
}

/// Une lecture en cours, sur son fil. L'abandonner l'arrête.
pub struct Reading {
    path: PathBuf,
    progress: Arc<Mutex<Option<Progress>>>,
    stopped: Arc<AtomicBool>,
    answer: Receiver<Result<Draft, Refused>>,
}

impl Reading {
    /// Commence à lire. `wake` est appelé à la fin, et quand la lecture change de page.
    pub fn start(path: PathBuf, source: Source, wake: impl Fn() + Send + 'static) -> Self {
        let (sender, answer) = channel();
        let progress = Arc::default();
        let stopped = Arc::default();
        let this = Self {
            path: path.clone(),
            progress: Arc::clone(&progress),
            stopped: Arc::clone(&stopped),
            answer,
        };
        // Sans fil, la réponse est abandonnée avec lui : voir [`Self::answer`].
        let _ = std::thread::Builder::new()
            .name("importer".to_owned())
            .spawn(move || {
                let goes_on = |now: &Progress| {
                    let mut last = progress.lock().unwrap_or_else(PoisonError::into_inner);
                    if last.as_ref() != Some(now) {
                        *last = Some(now.clone());
                        drop(last);
                        wake();
                    }
                    !stopped.load(Ordering::Relaxed)
                };
                let answer = catch_unwind(AssertUnwindSafe(|| read(&path, &source, goes_on)));
                // Personne n'écoute plus si la lecture est arrêtée.
                let _ = sender.send(answer.unwrap_or(Err(Refused::Crash)));
                wake();
            });
        this
    }

    /// Le fichier que l'on lit.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Où elle en est. `None` tant que le disque n'a rien rendu.
    pub fn progress(&self) -> Option<Progress> {
        let progress = self.progress.lock();
        progress.unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Ce qu'elle a donné, une fois finie.
    pub fn answer(&self) -> Option<Result<Draft, Refused>> {
        match self.answer.try_recv() {
            Ok(answer) => Some(answer),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(Refused::Crash)),
        }
    }
}

/// Le schéma des pages cochées se refait, sur son fil : voir [`Draft::order`]. L'abandonner l'arrête.
pub struct Making {
    stopped: Arc<AtomicBool>,
    answer: Receiver<Result<Kept, Refused>>,
}

impl Making {
    /// Commence. `wake` est appelé à la fin.
    pub fn start(order: Order, wake: impl Fn() + Send + 'static) -> Self {
        let (sender, answer) = channel();
        let stopped = Arc::new(AtomicBool::new(false));
        let this = Self {
            stopped: Arc::clone(&stopped),
            answer,
        };
        // Sans fil, la réponse est abandonnée avec lui : voir [`Self::answer`].
        let _ = std::thread::Builder::new()
            .name("garder".to_owned())
            .spawn(move || {
                let goes_on = || !stopped.load(Ordering::Relaxed);
                let answer = catch_unwind(AssertUnwindSafe(|| order.make(goes_on)));
                let _ = sender.send(answer.unwrap_or(Err(Refused::Crash)));
                wake();
            });
        this
    }

    /// Ce qu'il a donné, une fois fini.
    pub fn answer(&self) -> Option<Result<Kept, Refused>> {
        match self.answer.try_recv() {
            Ok(answer) => Some(answer),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(Refused::Crash)),
        }
    }
}

impl Drop for Making {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Relaxed);
    }
}

impl Drop for Reading {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Relaxed);
    }
}

fn read(path: &Path, source: &Source, mut goes_on: impl FnMut(&Progress) -> bool) -> Result<Draft, Refused> {
    let (bytes, secrecy) = source(path).map_err(Refused::Storage)?;
    let mut last = None;
    let watch = |now: &Progress| {
        last = Some(now.clone());
        goes_on(now)
    };
    let foreign = Foreign::of(&bytes);
    if foreign == Some(Foreign::Locked) {
        return Err(Refused::Locked);
    }
    let program = Program::of(&bytes, foreign);
    let import = match program {
        Program::KyfRev => kyfrev::read_with(&bytes, watch).map_err(|error| match error {
            kyfrev::ImportError::Stopped => Refused::Content(program, ImportError::Stopped),
            kyfrev::ImportError::TooLarge => Refused::Content(program, ImportError::TooLarge),
            kyfrev::ImportError::TooManyPages(pages) => {
                Refused::Content(program, ImportError::TooManyPages(pages))
            }
            error => Refused::KyfRev(error),
        }),
        Program::DrawIo => drawio::read_with(&bytes, watch).map_err(|error| match error {
            ImportError::NotADrawing if is_picture(&bytes) => Refused::Picture,
            error => Refused::Content(program, error),
        }),
        Program::Visio => visio::read_with(&bytes, watch).map_err(|error| match error {
            visio::ImportError::Drawing(error) => Refused::Content(program, error),
            error => Refused::Visio(error),
        }),
    }?;
    drop(bytes);
    // Un schéma de kyfRev a un titre à lui ; son fichier, dans un coffre, n'a pour nom qu'un identifiant.
    let own = Some(import.document.title());
    let own = own.filter(|title| program == Program::KyfRev && *title != kyfrev::DEFAULT_TITLE);
    let title = own.map_or_else(|| shorten(&stem(path), MAX_TITLE).0, str::to_owned);
    let all = vec![true; import.pages.len()];
    let is_by_page = program != Program::KyfRev;
    let whole = Keep {
        document: &import.document,
        pages: &all,
        vlans: import.document.vlans(),
        is_by_page,
    };
    let document = whole.build(title.clone(), &HashMap::new());
    let document = document.map_err(|error| Refused::Content(program, ImportError::Model(error)))?;
    let document = Arc::new(document);
    // Le tracé des câbles prend du temps, lui aussi.
    let mut goes_on = || {
        let goes_on = last.as_ref().is_none_or(&mut goes_on);
        let stopped = || Refused::Content(program, ImportError::Stopped);
        goes_on.then_some(()).ok_or_else(stopped)
    };
    goes_on()?;
    let previews = previews(&document, &mut goes_on)?;
    goes_on()?;
    let whole = Session::new(Arc::unwrap_or_clone(document));
    let pages = import.pages.into_iter().zip(previews);
    let pages = pages.map(|(page, session)| Page {
        name: page.name,
        session,
        report: page.report,
        vlans: page.vlans,
        uses: page.uses,
        is_kept: true,
    });
    let mut draft = Draft {
        path: path.to_owned(),
        program,
        secrecy,
        title,
        is_empty: whole.document().devices().is_empty(),
        is_by_page,
        whole,
        pages: pages.collect(),
        shared: import.shared,
        apart: import.apart,
        chosen: HashMap::new(),
        shapes: Vec::new(),
        vlans: Vec::new(),
        renamed: Vec::new(),
        unkept: 0,
        twins: Vec::new(),
        unused: (0, Vec::new()),
        taken: Taken::default(),
        cut: [0; 2],
        told: Told::default(),
    };
    draft.gather();
    if draft.is_empty {
        return Err(Refused::Empty(Box::new(draft)));
    }
    Ok(draft)
}

/// Chaque page vue seule, pour son aperçu. `None` : celle d'un schéma qui n'en a qu'une, qui se voit lui-même, ou une page de trop.
fn previews(
    document: &Arc<Document>,
    goes_on: &mut dyn FnMut() -> Result<(), Refused>,
) -> Result<Vec<Option<Session>>, Refused> {
    let count = document.page_count();
    if count < 2 {
        return Ok(vec![None]);
    }
    // Ce que chaque page demande se compte avant de rien copier.
    let mut needs = vec![(0, 0); count];
    for device in document.devices() {
        for page in document.pages_of(device) {
            if let Some((objects, ports)) = needs.get_mut(page) {
                *objects += 1;
                *ports += device.interfaces.len();
            }
        }
    }
    let (mut drawn, mut ports, mut bytes) = (0, 0, 0);
    let mut all = Vec::with_capacity(count);
    for (rank, (devices, own_ports)) in needs.into_iter().enumerate() {
        goes_on()?;
        let mut session = None;
        if drawn + devices <= MOST_DRAWN && ports + own_ports <= MOST_PORTS && bytes < MOST_BYTES {
            let page = document.on_page(rank);
            let objects = devices + page.links().len();
            bytes += page.size();
            if drawn + objects <= MOST_DRAWN {
                drawn += objects;
                ports += own_ports;
                session = Some(Session::new(Arc::unwrap_or_clone(page)));
            }
        }
        all.push(session);
    }
    Ok(all)
}

/// Le nom du fichier, sans « .drawio », « .drawio.xml », « .vsdx » ni « .json ».
fn stem(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let mut name = &*name;
    for end in [".xml", ".drawio", ".vsdx", ".json"] {
        let rest = name.len().checked_sub(end.len()).filter(|rest| *rest > 0);
        if let Some((before, last)) = rest.and_then(|rest| name.split_at_checked(rest))
            && last.eq_ignore_ascii_case(end)
        {
            name = before;
        }
    }
    name.to_owned()
}

/// Un PNG, un JPEG ou un SVG.
fn is_picture(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(1024)];
    bytes.starts_with(b"\x89PNG")
        || bytes.starts_with(b"\xff\xd8\xff")
        || head.windows(4).any(|part| part == b"<svg")
}

/// Une page du dessin.
pub struct Page {
    /// Son nom dans le dessin.
    pub name: String,
    /// Elle seule, pour la regarder. Voir [`Draft::session`].
    session: Option<Session>,
    report: Report,
    /// Les VLAN qu'elle nomme, comme elle les nomme.
    vlans: Vec<Vlan>,
    /// Ceux du fichier dont elle se sert, s'il les donne pour toutes.
    uses: Numbers,
    is_kept: bool,
}

impl Page {
    /// Vrai si elle est cochée.
    pub fn is_kept(&self) -> bool {
        self.is_kept
    }
}

/// Une forme dont le type est à confirmer, toutes pages cochées réunies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shape {
    /// Son nom dans le dessin : « router icon ».
    pub name: String,
    /// Le type posé par la lecture.
    pub first: &'static str,
    /// Celui qu'elle prendra.
    pub kind: &'static str,
    /// Combien d'équipements.
    pub count: usize,
    /// Les noms des premiers.
    devices: Vec<String>,
}

/// Un dessin lu, que l'on peut encore refuser.
pub struct Draft {
    path: PathBuf,
    program: Program,
    secrecy: Secrecy,
    title: String,
    /// Aucun équipement : il ne s'importe pas.
    is_empty: bool,
    /// Le schéma, avec toutes ses pages.
    whole: Session,
    pages: Vec<Page>,
    /// Ce qui se dit d'objets de plusieurs pages, dès que l'une d'elles est cochée.
    shared: Vec<drawio::Shared>,
    /// Ce qui n'est d'aucune page, et se dit quelles que soient celles qui sont cochées.
    apart: Report,
    chosen: HashMap<(String, &'static str), &'static str>,
    shapes: Vec<Shape>,
    /// Vrai si chaque page nomme ses VLAN et dessine ses câbles à sa façon. Faux si c'est le fichier qui le dit, pour toutes.
    is_by_page: bool,
    /// Ceux des pages cochées, les autres noms qu'elles leur donnent, et combien de VLAN ne servent qu'à des pages laissées.
    vlans: Vec<Vlan>,
    renamed: Vec<String>,
    unkept: usize,
    /// Ceux du fichier que l'on garde dans le doute, si l'on laisse une page : les numéros que plusieurs portent, et ceux dont aucune ne
    /// se sert, avec le nombre de ces VLAN.
    twins: Vec<String>,
    unused: (usize, Vec<String>),
    /// Ce que gardent les pages cochées, et combien de câbles y perdent un bout.
    taken: Taken,
    /// Les câbles, puis les relations, d'un équipement gardé qui ne le sont pas.
    cut: [usize; 2],
    told: Told,
}

/// Ce que dit le compte rendu des pages cochées.
#[derive(Default)]
struct Told {
    approximate: Vec<Line>,
    left: Vec<Line>,
}

/// Une phrase du compte rendu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// Ce dont elle parle.
    pub reason: Reason,
    /// Ses mots.
    pub text: String,
    /// Combien d'objets elle compte.
    pub number: usize,
    /// Vrai si ses objets se voient sur le plan.
    pub is_shown: bool,
}

/// Ce que l'on regarde sur le plan avant de garder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seen {
    /// Les équipements dont le type est à confirmer.
    Shapes,
    /// Les objets d'une raison.
    Reason(Reason),
}

/// Un objet à regarder : sa page, par son rang, et lui.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stop {
    /// Le rang de sa page.
    pub page: usize,
    /// L'objet.
    pub id: ObjectId,
}

impl std::fmt::Debug for Draft {
    /// Sans son chemin : il porte le nom de l'utilisateur.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let pages = self.pages.len();
        f.debug_struct("Draft")
            .field("pages", &pages)
            .finish_non_exhaustive()
    }
}

/// Noms d'équipements cités sous une forme.
const CITED: usize = 2;

impl Draft {
    /// Le fichier d'origine.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Le programme d'où il vient.
    pub fn program(&self) -> Program {
        self.program
    }

    /// Ses pages, dans l'ordre du dessin.
    pub fn pages(&self) -> &[Page] {
        &self.pages
    }

    /// Les comptes rendus des pages cochées, chacun avec le rang d'une page cochée où ses objets se voient. Celui de toutes les pages
    /// n'y est pas.
    fn reports(&self) -> impl Iterator<Item = (usize, &Report)> {
        let is_kept = |rank: &usize| self.pages.get(*rank).is_some_and(Page::is_kept);
        let pages = self.pages.iter().enumerate();
        let own = pages.filter_map(|(rank, page)| page.is_kept.then_some((rank, &page.report)));
        let shared = self.shared.iter();
        let shared =
            shared.filter_map(move |one| Some((*one.pages.iter().find(|rank| is_kept(rank))?, &one.report)));
        own.chain(shared)
    }

    /// Combien de pages sont cochées.
    pub fn count(&self) -> usize {
        self.pages.iter().filter(|page| page.is_kept).count()
    }

    /// Coche ou décoche une page.
    pub fn keep(&mut self, rank: usize, is_kept: bool) {
        if let Some(page) = self.pages.get_mut(rank) {
            page.is_kept = is_kept;
        }
        self.gather();
    }

    /// Les coche toutes.
    pub fn keep_all(&mut self) {
        for page in &mut self.pages {
            page.is_kept = true;
        }
        self.gather();
    }

    /// Vrai s'il reste une page à cocher.
    pub fn can_keep_more(&self) -> bool {
        self.pages.iter().any(|page| !page.is_kept)
    }

    /// Les VLAN des pages cochées. Ceux du fichier restent s'ils leur servent, ou s'ils ne servent à personne.
    fn join(&mut self) {
        if self.is_by_page {
            let kept = self.pages.iter().filter(|page| page.is_kept);
            let joined = drawio::Joined::of(kept.map(|page| &*page.vlans));
            (self.vlans, self.renamed) = (joined.vlans, joined.renamed);
            return;
        }
        let all = self.whole.document().vlans();
        let (mut kept, mut left) = (Numbers::default(), Numbers::default());
        for page in &self.pages {
            let own = if page.is_kept { &mut kept } else { &mut left };
            own.join(&page.uses);
        }
        let stays = |vlan: &&Vlan| kept.has(vlan.number) || !left.has(vlan.number);
        self.vlans = all.iter().filter(stays).cloned().collect();
        self.unkept = all.len() - self.vlans.len();
        (self.twins, self.unused) = (Vec::new(), (0, Vec::new()));
        if self.count() == 0 {
            (self.vlans, self.unkept) = (Vec::new(), 0);
        }
        if !self.can_keep_more() {
            return;
        }
        let mut times: BTreeMap<u16, usize> = BTreeMap::new();
        for vlan in &self.vlans {
            *times.entry(vlan.number.number()).or_default() += 1;
        }
        for (number, times) in times {
            let Some(id) = VlanId::new(number) else { continue };
            if !kept.has(id) {
                self.unused.0 += times;
                self.unused.1.push(number.to_string());
            } else if left.has(id) && times > 1 {
                self.twins.push(number.to_string());
            }
        }
    }

    /// Réunit ce que donnent les pages cochées, et ce qui s'en dit.
    fn gather(&mut self) {
        self.join();
        let pages: Vec<bool> = self.pages.iter().map(Page::is_kept).collect();
        let keep = Keep {
            document: self.whole.document(),
            pages: &pages,
            vlans: &self.vlans,
            is_by_page: self.is_by_page,
        };
        (self.taken, self.cut) = keep.count();
        let mut shapes: Vec<Shape> = Vec::new();
        let mut ranks = HashMap::new();
        for (_, report) in self.reports() {
            for unsure in report.unsure() {
                let key = (unsure.name.clone(), unsure.kind);
                let rank = *ranks.entry(key).or_insert_with_key(|key| {
                    shapes.push(Shape {
                        name: unsure.name.clone(),
                        first: unsure.kind,
                        kind: self.chosen.get(key).copied().unwrap_or(unsure.kind),
                        count: 0,
                        devices: Vec::new(),
                    });
                    shapes.len() - 1
                });
                let Some(shape) = shapes.get_mut(rank) else {
                    continue;
                };
                shape.count += unsure.devices.len();
                let left = CITED.saturating_sub(shape.devices.len());
                let document = self.whole.document();
                let devices = unsure.devices.iter().take(left);
                let names = devices.filter_map(|id| Some(document.device(id)?.name.clone()));
                shape.devices.extend(names);
            }
        }
        self.shapes = shapes;
        self.told = Told {
            approximate: texts::approximate(self),
            left: texts::left(self),
        };
    }

    /// Ce qui est repris à peu près, dans les pages cochées.
    pub fn approximate(&self) -> &[Line] {
        &self.told.approximate
    }

    /// Ce qui reste dans le fichier.
    pub fn left(&self) -> &[Line] {
        &self.told.left
    }

    /// Les objets à regarder, dans l'ordre des pages cochées. Ceux d'une page sans aperçu n'y sont pas.
    pub fn stops(&self, seen: Seen) -> Vec<Stop> {
        let mut stops = Vec::new();
        for (rank, report) in self.reports().filter(|(rank, _)| self.session(*rank).is_some()) {
            let mut push = |id: &ObjectId| {
                stops.push(Stop {
                    page: rank,
                    id: id.clone(),
                });
            };
            match seen {
                Seen::Shapes => report
                    .unsure()
                    .iter()
                    .flat_map(|shape| &shape.devices)
                    .for_each(&mut push),
                Seen::Reason(reason) => {
                    let notes = report.note(reason).into_iter();
                    let objects = notes
                        .flat_map(|note| &note.items)
                        .filter_map(|item| item.object.as_ref());
                    objects.for_each(&mut push);
                }
            }
        }
        // Les objets de plusieurs pages viennent après les autres : chaque page se regarde en une fois.
        stops.sort_by_key(|stop| stop.page);
        stops
    }

    /// Le nom d'un objet : celui de l'équipement, ou des deux bouts du câble.
    pub fn name(&self, stop: &Stop) -> String {
        let document = self.whole.document();
        let name = |id: &ObjectId| document.device(id).map(|device| named(&device.name).to_owned());
        let link = || {
            let link = document.links().iter().find(|link| link.id == stop.id)?;
            Some(format!("{} – {}", name(&link.a.device)?, name(&link.b.device)?))
        };
        name(&stop.id).or_else(link).unwrap_or_default()
    }

    /// Une page vue seule. `None` si le dessin a trop d'objets pour que celle-ci ait un aperçu.
    pub fn session(&self, rank: usize) -> Option<&Session> {
        if let [_] = &self.pages[..] {
            return Some(&self.whole);
        }
        self.pages.get(rank)?.session.as_ref()
    }

    /// La même, pour en changer la vue. Son contenu, lui, ne change pas ici.
    pub fn session_mut(&mut self, rank: usize) -> Option<&mut Session> {
        if let [_] = &self.pages[..] {
            return Some(&mut self.whole);
        }
        self.pages.get_mut(rank)?.session.as_mut()
    }

    /// Les formes à confirmer, dans l'ordre du dessin.
    pub fn shapes(&self) -> &[Shape] {
        &self.shapes
    }

    /// Donne ce type à une forme, par son rang.
    pub fn choose(&mut self, rank: usize, kind: &'static str) {
        if let Some(shape) = self.shapes.get_mut(rank) {
            shape.kind = kind;
            self.chosen.insert((shape.name.clone(), shape.first), kind);
        }
    }

    /// Ce qui est repris des pages cochées.
    pub fn taken(&self) -> Taken {
        self.taken
    }

    /// Combien d'objets pour une raison, et les textes de quelques-uns, sans répétition.
    fn tally(&self, reason: Reason) -> (usize, Vec<&str>) {
        let pages = self.reports().map(|(_, report)| report);
        let reports = pages.chain([&self.apart]);
        let (mut count, mut texts) = (0, Vec::new());
        match reason {
            Reason::CableToOtherPage => count += self.cut[0],
            Reason::RelationToOtherPage => count += self.cut[1],
            Reason::VlanOfOtherPage => count += self.unkept,
            Reason::TwinVlan => {
                count += self.twins.len();
                texts.extend(self.twins.iter().map(String::as_str));
            }
            Reason::UnusedVlan => {
                count += self.unused.0;
                texts.extend(self.unused.1.iter().map(String::as_str));
            }
            Reason::OtherVlanName => {
                count += self.renamed.len();
                let mut seen = HashSet::new();
                let names = self.renamed.iter().map(String::as_str);
                texts.extend(names.filter(|name| seen.insert(*name)).take(TOLD));
            }
            _ => {}
        }
        // Un dessin sans équipement ne s'importe pas : ce qui en aurait été repris reste au fichier, et se dit aussi.
        if self.is_empty {
            match reason {
                Reason::Zone => {
                    let areas = self.whole.document().areas();
                    count += areas.len();
                    let names = areas.iter().map(|area| area.name.trim());
                    texts.extend(names.filter(|name| !name.is_empty()).take(TOLD));
                }
                Reason::FreeText => count += self.whole.document().notes().len(),
                _ => {}
            }
        }
        for note in reports.filter_map(|report| report.note(reason)) {
            count += note.count;
            for item in &note.items {
                // Les noms des données d'une forme, ou des informations d'un objet, sont réunis par la lecture.
                let is_joined = matches!(reason, Reason::Properties | Reason::Details(_));
                let parts = item.text.split(if is_joined { ", " } else { "\n" });
                for part in parts.map(str::trim).filter(|part| !part.is_empty()) {
                    if texts.len() < TOLD && !texts.contains(&part) {
                        texts.push(part);
                    }
                }
            }
        }
        (count, texts)
    }

    /// Ce qu'il faut pour refaire le schéma des pages cochées, avec les types choisis : c'est long, et se fait hors du fil de la
    /// fenêtre. `None` s'il est gardé tel quel : [`Self::finish`] le donne alors tout de suite.
    pub fn order(&self) -> Option<Order> {
        let is_other = |kind: &&'static str, first: &'static str| **kind != *first;
        let chosen: HashMap<_, _> = self
            .chosen
            .iter()
            .filter(|((_, first), kind)| is_other(kind, first))
            .collect();
        let mut kinds: HashMap<ObjectId, &'static str> = HashMap::new();
        for unsure in self.reports().flat_map(|(_, report)| report.unsure()) {
            if let Some(kind) = chosen.get(&(unsure.name.clone(), unsure.kind)) {
                kinds.extend(unsure.devices.iter().map(|id| (id.clone(), **kind)));
            }
        }
        let pages: Vec<bool> = self.pages.iter().map(Page::is_kept).collect();
        if kinds.is_empty() && !pages.contains(&false) {
            return None;
        }
        let mut kept = self.pages.iter().filter(|page| page.is_kept);
        let title = match (kept.next(), kept.next()) {
            // D'un dessin de plusieurs pages, une seule : son nom dit laquelle.
            (Some(page), None) if self.pages.len() > 1 => {
                shorten(&format!("{}, {}", self.title, page.name), MAX_TITLE).0
            }
            _ => self.title.clone(),
        };
        Some(Order {
            document: self.whole.saving().document,
            pages,
            vlans: self.vlans.clone(),
            is_by_page: self.is_by_page,
            kinds,
            program: self.program,
            path: self.path.clone(),
            title,
            secrecy: self.secrecy,
        })
    }

    /// Le schéma des pages cochées, avec les types choisis. Long si [`Self::order`] rend quelque chose.
    ///
    /// # Errors
    /// Le schéma ne tient pas dans les bornes d'un document.
    pub fn finish(self) -> Result<Kept, Refused> {
        if let Some(order) = self.order() {
            return order.make(|| true);
        }
        Ok(Kept {
            path: self.path,
            session: Box::new(self.whole),
            title: self.title,
            secrecy: self.secrecy,
        })
    }
}

/// Un schéma à refaire : ses pages gardées, ses VLAN et ses types. Ne tient plus au compte rendu, qui reste à l'écran.
pub struct Order {
    document: Arc<Document>,
    pages: Vec<bool>,
    vlans: Vec<Vlan>,
    is_by_page: bool,
    kinds: HashMap<ObjectId, &'static str>,
    program: Program,
    path: PathBuf,
    title: String,
    secrecy: Secrecy,
}

impl Order {
    /// Refait le schéma. S'il est refusé, rien n'est gardé : le schéma entier, lui, a ce que l'on a décoché.
    fn make(self, goes_on: impl Fn() -> bool) -> Result<Kept, Refused> {
        let keep = Keep {
            document: &self.document,
            pages: &self.pages,
            vlans: &self.vlans,
            is_by_page: self.is_by_page,
        };
        let refused = |error| Refused::Content(self.program, error);
        let made = keep.build(self.title.clone(), &self.kinds);
        let made = made.map_err(|error| refused(ImportError::Model(error)))?;
        if !goes_on() {
            return Err(refused(ImportError::Stopped));
        }
        Ok(Kept {
            path: self.path,
            session: Box::new(Session::new(made)),
            title: self.title,
            secrecy: self.secrecy,
        })
    }
}

/// Textes différents retenus pour une raison : au-delà, « et 200 autres » n'apprend plus rien.
const TOLD: usize = 200;

/// Ce que l'on garde d'un dessin.
pub struct Kept {
    /// Le dessin.
    pub path: PathBuf,
    /// Le nom de l'onglet.
    pub title: String,
    /// Le schéma.
    pub session: Box<Session>,
    /// Si le système chiffrait le dessin : les brouillons doivent l'être autant.
    pub secrecy: Secrecy,
}

#[cfg(test)]
mod tests;
