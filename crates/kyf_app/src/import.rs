//! Importer le dessin d'un autre programme : le lire hors du fil de la fenêtre, dire ce qui en est repris, puis le garder.
//!
//! Rien n'est posé avant « Garder ». Le fichier d'origine se lit, et ne s'écrit jamais. Les phrases sont dans [`texts`].

pub mod texts;

use crate::files::Foreign;
use crate::session::Session;
use crate::texts::named;
use kyf_exchange::drawio::{self, ImportError, Progress, Reason, Report, Taken};
use kyf_exchange::{kyfrev, visio};
use kyf_model::{Document, MAX_TITLE, ModelError, ObjectId, shorten};
use kyf_storage::{OpenFile, SystemDisk, Work};
pub use kyf_storage::{Secrecy, StorageError};
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex, PoisonError};

/// Au-delà de ce nombre de pages avec des équipements, seule la première est cochée.
const MOST_KEPT: usize = 8;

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
    let has_devices = |page: &&drawio::Page| page.report.taken.devices > 0;
    let full = import.pages.iter().filter(has_devices).count();
    // Un schéma de kyfRev a un titre à lui ; son fichier, dans un coffre, n'a pour nom qu'un identifiant.
    let own = import.pages.first().map(|page| page.document.title());
    let own = own.filter(|title| program == Program::KyfRev && *title != kyfrev::DEFAULT_TITLE);
    let name = own.map_or_else(|| stem(path), str::to_owned);
    let mut pages = Vec::with_capacity(import.pages.len());
    for page in import.pages {
        // Le tracé des câbles prend du temps, lui aussi.
        if !last.as_ref().is_none_or(&mut goes_on) {
            return Err(Refused::Content(program, ImportError::Stopped));
        }
        let title = if full > 1 {
            format!("{name}, {}", page.name)
        } else {
            name.clone()
        };
        let title = shorten(&title, MAX_TITLE).0;
        let document = remade(&page.document, title.clone(), |_, _| None);
        let document = document.map_err(|error| Refused::Content(program, ImportError::Model(error)))?;
        pages.push(Page {
            name: page.name,
            title,
            session: Session::new(document),
            report: page.report,
            is_kept: false,
        });
    }
    let mut draft = Draft {
        path: path.to_owned(),
        program,
        secrecy,
        pages,
        apart: import.apart,
        chosen: HashMap::new(),
        shapes: Vec::new(),
        told: Told::default(),
    };
    let first = draft.pages.iter().position(Page::has_devices);
    let Some(first) = first else {
        draft.gather();
        return Err(Refused::Empty(Box::new(draft)));
    };
    if full <= MOST_KEPT {
        draft.keep_all();
    } else {
        draft.keep(first, true);
    }
    Ok(draft)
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

/// Le même schéma, sous ce titre, avec d'autres types là où `kind` en donne un.
fn remade(
    document: &Document,
    title: String,
    kind: impl Fn(&ObjectId, &str) -> Option<&'static str>,
) -> Result<Document, ModelError> {
    let mut devices = document.devices().to_vec();
    for device in &mut devices {
        if let Some(kind) = kind(&device.id, &device.kind) {
            device.kind = kind.into();
        }
    }
    let (pages, links) = (document.pages().to_vec(), document.links().to_vec());
    let made = Document::paged(title, pages, devices, links)?;
    let made = made.with_aggregates(document.aggregates().to_vec())?;
    let made = made.with_cabling(document.cabling());
    Ok(made
        .with_vlans(document.vlans().to_vec())?
        .with_description(document.description())?
        .with_ignored(document.ignored().to_vec())?
        .with_view(document.view())
        .with_labels(document.labels()))
}

/// Une page du dessin.
pub struct Page {
    /// Son nom dans le dessin.
    pub name: String,
    title: String,
    /// Son schéma.
    session: Session,
    report: Report,
    is_kept: bool,
}

impl Page {
    /// Vrai si elle peut devenir un schéma.
    pub fn has_devices(&self) -> bool {
        self.report.taken.devices > 0
    }

    /// Vrai si elle est cochée.
    pub fn is_kept(&self) -> bool {
        self.is_kept
    }

    /// Son schéma, tel que lu.
    pub fn session(&self) -> &Session {
        &self.session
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
    pages: Vec<Page>,
    /// Ce qui n'est d'aucune page, et se dit quelles que soient celles qui sont cochées.
    apart: Report,
    chosen: HashMap<(String, &'static str), &'static str>,
    shapes: Vec<Shape>,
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

    fn kept(&self) -> impl Iterator<Item = &Page> {
        self.pages.iter().filter(|page| page.is_kept)
    }

    /// Combien de pages sont cochées.
    pub fn count(&self) -> usize {
        self.kept().count()
    }

    /// Coche ou décoche une page. Une page sans équipement ne se coche pas.
    pub fn keep(&mut self, rank: usize, is_kept: bool) {
        if let Some(page) = self.pages.get_mut(rank) {
            page.is_kept = is_kept && page.has_devices();
        }
        self.gather();
    }

    /// Coche toutes celles qui ont des équipements.
    pub fn keep_all(&mut self) {
        for page in &mut self.pages {
            page.is_kept = page.has_devices();
        }
        self.gather();
    }

    /// Vrai s'il reste une page à cocher.
    pub fn can_keep_more(&self) -> bool {
        self.pages.iter().any(|page| page.has_devices() && !page.is_kept)
    }

    /// Réunit les formes à confirmer des pages cochées.
    fn gather(&mut self) {
        let mut shapes: Vec<Shape> = Vec::new();
        let mut ranks = HashMap::new();
        for page in self.kept() {
            for unsure in page.report.unsure() {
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
                let document = page.session.document();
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

    /// Les objets à regarder, dans l'ordre des pages cochées.
    pub fn stops(&self, seen: Seen) -> Vec<Stop> {
        let mut stops = Vec::new();
        for (rank, page) in self.pages.iter().enumerate().filter(|(_, page)| page.is_kept) {
            let mut push = |id: &ObjectId| {
                stops.push(Stop {
                    page: rank,
                    id: id.clone(),
                });
            };
            match seen {
                Seen::Shapes => page
                    .report
                    .unsure()
                    .iter()
                    .flat_map(|shape| &shape.devices)
                    .for_each(&mut push),
                Seen::Reason(reason) => {
                    let notes = page.report.note(reason).into_iter();
                    let objects = notes
                        .flat_map(|note| &note.items)
                        .filter_map(|item| item.object.as_ref());
                    objects.for_each(&mut push);
                }
            }
        }
        stops
    }

    /// Le nom d'un objet : celui de l'équipement, ou des deux bouts du câble.
    pub fn name(&self, stop: &Stop) -> String {
        let page = self.pages.get(stop.page);
        let Some(document) = page.map(|page| page.session.document()) else {
            return String::new();
        };
        let name = |id: &ObjectId| document.device(id).map(|device| named(&device.name).to_owned());
        let link = || {
            let link = document.links().iter().find(|link| link.id == stop.id)?;
            Some(format!("{} – {}", name(&link.a.device)?, name(&link.b.device)?))
        };
        name(&stop.id).or_else(link).unwrap_or_default()
    }

    /// Le schéma d'une page, pour en changer la vue. Son contenu, lui, ne change pas ici.
    pub fn session_mut(&mut self, rank: usize) -> Option<&mut Session> {
        self.pages.get_mut(rank).map(|page| &mut page.session)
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
        let mut all = Taken::default();
        for page in self.kept() {
            let own = page.report.taken;
            all.devices += own.devices;
            all.links += own.links;
            all.ports += own.ports;
            all.addresses += own.addresses;
            all.port_vlans += own.port_vlans;
            all.vlans += own.vlans;
        }
        if self.count() > 0 {
            // Les VLAN de kyfRev sont ceux de toutes ses pages : ils ne se comptent qu'une fois.
            all.vlans += self.apart.taken.vlans;
        }
        all
    }

    /// Combien d'objets pour une raison, et les textes de quelques-uns, sans répétition.
    fn tally(&self, reason: Reason) -> (usize, Vec<&str>) {
        // Sans page cochée, c'est un dessin sans équipement : son compte rendu parle de tout.
        let is_told = |page: &&Page| page.is_kept || !self.pages.iter().any(Page::has_devices);
        let pages = self.pages.iter().filter(is_told).map(|page| &page.report);
        let reports = pages.chain([&self.apart]);
        let (mut count, mut texts) = (0, Vec::new());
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

    /// Les pages cochées, chacune avec le nom de son onglet et les types choisis.
    pub fn finish(self) -> Kept {
        let is_other = |kind: &&'static str, first: &'static str| **kind != *first;
        let chosen: HashMap<_, _> = self
            .chosen
            .into_iter()
            .filter(|((_, first), kind)| is_other(kind, first))
            .collect();
        let kept = self.pages.into_iter().filter(|page| page.is_kept);
        let schemas = kept.map(|page| {
            let mut kinds: HashMap<&ObjectId, &'static str> = HashMap::new();
            for unsure in page.report.unsure() {
                if let Some(kind) = chosen.get(&(unsure.name.clone(), unsure.kind)) {
                    kinds.extend(unsure.devices.iter().map(|id| (id, *kind)));
                }
            }
            if kinds.is_empty() {
                return (page.title, page.session);
            }
            let document = page.session.document();
            let made = remade(document, page.title.clone(), |id, _| kinds.get(id).copied());
            // Une clé du catalogue ne peut pas faire refuser un schéma qui existe déjà.
            (page.title, made.map_or(page.session, Session::new))
        });
        Kept {
            path: self.path,
            schemas: schemas.collect(),
            secrecy: self.secrecy,
        }
    }
}

/// Textes différents retenus pour une raison : au-delà, « et 200 autres » n'apprend plus rien.
const TOLD: usize = 200;

/// Ce que l'on garde d'un dessin.
pub struct Kept {
    /// Le dessin.
    pub path: PathBuf,
    /// Le nom de chaque onglet, et son schéma.
    pub schemas: Vec<(String, Session)>,
    /// Si le système chiffrait le dessin : les brouillons doivent l'être autant.
    pub secrecy: Secrecy,
}

#[cfg(test)]
mod tests;
