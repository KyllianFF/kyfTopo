//! Ouvrir, enregistrer, les onglets, les bandeaux et la fermeture : le vrai disque, dans un dossier que l'essai crée et retire.

use super::add::{all_names, letters, message};
use super::modify::{at, click, drag, focused, release, sent};
use super::*;
use bin::Binned;
use kyf_app::Command;
use kyf_app::files::{
    Demand, FileJob, FileReply, Folders, Lock, RecoveryJob, RecoveryReply, Reply, ShelfReply, State,
};
use kyf_app::model::{Document, Position};
use kyf_app::samples::Template;
use kyf_desktop::calls::Calls;
use kyf_desktop::dialogs::{Answer, Dialogs, Wanted};
use kyf_desktop::store::{Nowhere, Store};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

#[path = "bin.rs"]
mod bin;
#[path = "exporting.rs"]
mod exporting;
#[path = "home.rs"]
mod home;
#[path = "importing.rs"]
mod importing;
#[path = "kept.rs"]
mod kept;
#[path = "kept_notes.rs"]
mod kept_notes;
#[path = "preferences.rs"]
mod preferences;
#[path = "presenting.rs"]
pub(super) mod presenting;
#[path = "questions.rs"]
mod questions;
#[path = "settings.rs"]
mod settings;
#[path = "title.rs"]
mod title;

const PREFIX: &str = "kyftopo-fenetre-";
const CONTROL: Modifiers = Modifiers::COMMAND;
const SHIFTED: Modifiers = Modifiers {
    shift: true,
    ..Modifiers::COMMAND
};

/// Au-delà, rien n'arrivera plus. Large : sur un poste chargé, ou sous un antivirus, un petit fichier attend parfois plus d'une minute.
pub(super) const PATIENCE: Duration = Duration::from_secs(300);

/// Un dossier à cet essai : là où le dit `KYFTOPO_ESSAI_DISQUE`, sinon parmi les fichiers temporaires, et jamais dans un dossier
/// synchronisé. Le même que celui des essais de `kyf_app`.
pub(super) struct Folder {
    path: PathBuf,
    /// Combien de temps attendre son nettoyage.
    patience: Duration,
}

#[cfg(windows)]
fn is_synced(place: &Path) -> bool {
    let marks =
        |folder| std::os::windows::fs::MetadataExt::file_attributes(&std::fs::metadata(folder).unwrap());
    place.ancestors().any(|folder| marks(folder) & 0x18_0400 != 0)
}

#[cfg(not(windows))]
fn is_synced(_place: &Path) -> bool {
    false
}

impl Folder {
    pub(super) fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let place = std::env::var_os("KYFTOPO_ESSAI_DISQUE").map_or_else(std::env::temp_dir, PathBuf::from);
        let place = std::fs::canonicalize(place).unwrap();
        assert!(!is_synced(&place), "dossier synchronisé : en choisir un autre");
        // Un essai arrêté net laisse son dossier, et Windows redonne les numéros de processus : on passe au suivant.
        loop {
            let number = NEXT.fetch_add(1, Ordering::Relaxed);
            let folder = place.join(format!("{PREFIX}{}-{number}", std::process::id()));
            assert!(folder.parent() == Some(&*place));
            match std::fs::create_dir(&folder) {
                Ok(()) => {
                    return Self {
                        path: folder,
                        patience: PATIENCE,
                    };
                }
                Err(error) => assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists),
            }
        }
    }

    /// Un nom simple, sous ce dossier : vérifié avant toute écriture.
    pub(super) fn at(&self, name: &str) -> PathBuf {
        assert!(
            !name.is_empty()
                && name
                    .bytes()
                    .all(|one| one.is_ascii_alphanumeric() || b". -".contains(&one))
        );
        assert!(!name.starts_with(['.', ' ']) && !name.ends_with(['.', ' ']));
        let path = self.path.join(name);
        assert!(path.parent() == Some(&*self.path));
        path
    }

    fn folders(&self) -> Folders {
        let folders = Folders::under(&self.at("local"));
        for folder in [&folders.recovery, &folders.versions] {
            assert!(folder.starts_with(&self.path));
        }
        folders
    }

    /// Le vrai disque, avec une Corbeille à cet essai.
    fn disks(&self, lacks_bin: &Arc<AtomicBool>) -> Binned {
        Binned::start(&self.path, self.folders(), Arc::clone(lacks_bin))
    }

    /// Combien de fichiers gardent les brouillons, puis les versions.
    fn kept(&self) -> (usize, usize) {
        let folders = self.folders();
        (count(&folders.recovery), count(&folders.versions))
    }

    /// Met l'attribut « lecture seule ».
    fn lock(&self, name: &str, locked: bool) {
        let path = self.at(name);
        let mut rights = std::fs::metadata(&path).unwrap().permissions();
        rights.set_readonly(locked);
        std::fs::set_permissions(&path, rights).unwrap();
    }
}

/// Touche à un fichier que kyfTopo lit peut-être encore : Windows refuse tant qu'il est tenu. Attend qu'il se libère.
#[track_caller]
fn once_free<T>(act: impl Fn() -> std::io::Result<T>) -> T {
    let start = Instant::now();
    loop {
        match act() {
            Ok(done) => return done,
            Err(error) => assert!(start.elapsed() < PATIENCE, "toujours tenu : {error}"),
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn count(folder: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return 0;
    };
    let count = |entry: std::io::Result<std::fs::DirEntry>| {
        let path = entry.unwrap().path();
        // « lock » : le verrou de ce programme, pas une copie.
        match path.is_dir() {
            true => count(&path),
            false => usize::from(path.file_name().is_some_and(|name| name != "lock")),
        }
    };
    entries.map(count).sum()
}

/// Les schémas que gardent les fichiers de ce dossier. Un fichier qui part ou s'écrit en ce moment n'y est pas.
fn kept_in(folder: &Path) -> Vec<Document> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(kept_in(&path));
        } else if let Ok(opened) = kyf_app::files::open(&std::fs::read(&path).unwrap_or_default()) {
            found.push(opened.session.document().clone());
        }
    }
    found
}

impl Drop for Folder {
    fn drop(&mut self) {
        let name = self.path.file_name().unwrap().to_string_lossy();
        assert!(name.starts_with(PREFIX));
        // Un fil qui finit, ou un antivirus, y tient parfois encore un fichier.
        let start = Instant::now();
        while let Err(error) = std::fs::remove_dir_all(&self.path) {
            if error.kind() == std::io::ErrorKind::NotFound {
                return;
            }
            if start.elapsed() >= self.patience {
                let why = format!("dossier d'essai resté : {} ({error})", self.path.display());
                // Un essai déjà en échec garde sa propre raison.
                assert!(std::thread::panicking(), "{why}");
                eprintln!("{why}");
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// Un fichier encore tenu retarde le nettoyage. S'il ne se libère pas, l'essai échoue au lieu de laisser son dossier sans le dire.
#[cfg(windows)]
#[test]
fn un_dossier_d_essai_ne_reste_pas_sans_le_dire() {
    use std::os::windows::fs::OpenOptionsExt;
    let hold = |folder: &Folder| {
        let path = folder.at("tenu");
        std::fs::write(&path, b"a").unwrap();
        let share_read = 1;
        std::fs::OpenOptions::new()
            .read(true)
            .share_mode(share_read)
            .open(path)
            .unwrap()
    };
    let folder = Folder::new();
    let (place, held) = (folder.path.clone(), hold(&folder));
    let later = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        drop(held);
    });
    drop(folder);
    later.join().unwrap();
    assert!(!place.exists());
    let mut folder = Folder::new();
    folder.patience = Duration::from_millis(200);
    let (place, held) = (folder.path.clone(), hold(&folder));
    let cleaning = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(folder)));
    drop(held);
    std::fs::remove_dir_all(place).unwrap();
    assert!(cleaning.is_err());
}

/// Ce qui se fait attendre au lancement.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Lag {
    #[default]
    None,
    Recents,
    Drafts,
    /// Les fichiers enregistrés.
    Saves,
}

/// Le vrai disque, que l'essai peut retenir ou couper, et qui note ce qu'on lui demande. Coupé, il n'écrit plus et ne range rien : il
/// lit et regarde encore. Coincé, il n'écrit plus que les brouillons.
struct Gate {
    disks: Binned,
    broken: Nowhere,
    held: Arc<AtomicBool>,
    /// La prochaine fois que l'on relève les réponses, il n'y en a pas encore.
    late: Arc<AtomicBool>,
    cut: Arc<AtomicBool>,
    stuck: Arc<AtomicBool>,
    /// Le prochain « Enregistrer sous » vise un endroit que Windows ne chiffre pas.
    bare: Arc<AtomicBool>,
    refused: Option<Reply>,
    /// Les fichiers répondent plus tard que le reste : leurs réponses attendent ici.
    slow: Arc<AtomicBool>,
    /// Les récents, ou les travaux gardés, répondent plus tard que le reste.
    lags: Arc<Mutex<Lag>>,
    behind: VecDeque<Reply>,
    asked: Arc<Mutex<Vec<&'static str>>>,
}

impl Store for Gate {
    fn send(&mut self, demand: Demand) {
        let name = match &demand {
            Demand::File(_, job) => match job {
                FileJob::Open(_) => "ouvrir",
                FileJob::Save(_) => "enregistrer",
                FileJob::SaveAs { .. } => "enregistrer sous",
                _ => "autre",
            },
            Demand::Recovery(_, RecoveryJob::Write(..)) => "brouillon",
            Demand::Recovery(_, RecoveryJob::SetAside(_) | RecoveryJob::PutAside(_)) => "écarter",
            Demand::Recovery(..) | Demand::Shelf(_) => "autre",
        };
        self.asked.lock().unwrap().push(name);
        if let Demand::File(errand, FileJob::SaveAs { path, .. }) = &demand
            && self.bare.swap(false, Ordering::Relaxed)
        {
            let reply = FileReply::Unprotected(path.clone());
            self.refused = Some(Reply::File(errand.clone(), reply));
            return;
        }
        let writes = !matches!(name, "ouvrir" | "autre");
        let is_file = name.starts_with("enregistrer");
        let is_stuck = is_file && self.stuck.load(Ordering::Relaxed);
        if is_stuck || writes && self.cut.load(Ordering::Relaxed) {
            self.broken.send(demand);
        } else {
            self.disks.send(demand);
        }
    }

    fn receive(&mut self) -> Option<Reply> {
        if self.held.load(Ordering::Relaxed) || self.late.swap(false, Ordering::Relaxed) {
            return None;
        }
        let (is_slow, lag) = (self.slow.load(Ordering::Relaxed), *self.lags.lock().unwrap());
        let waits = |reply: &Reply| match reply {
            Reply::File(_, reply) => is_slow || lag == Lag::Saves && matches!(reply, FileReply::Saved(..)),
            Reply::Shelf(ShelfReply::Recents(_) | ShelfReply::Finished(..) | ShelfReply::Moved(_)) => {
                lag == Lag::Recents
            }
            Reply::Recovery(_, RecoveryReply::Leftovers(..)) => lag == Lag::Drafts,
            _ => false,
        };
        if let Some(rank) = self.behind.iter().position(|reply| !waits(reply)) {
            return self.behind.remove(rank);
        }
        loop {
            let broken = self.refused.take().or_else(|| self.broken.receive());
            let reply = broken.or_else(|| self.disks.receive())?;
            if waits(&reply) {
                self.behind.push_back(reply);
            } else {
                return Some(reply);
            }
        }
    }

    fn finish(self: Box<Self>, limit: Duration, late: &mut dyn FnMut(Reply) -> Vec<Demand>) {
        Box::new(self.disks).finish(limit, late);
    }
}

/// Les fenêtres de Windows : chacune rend tout de suite ce que l'essai a prévu.
#[derive(Clone, Default)]
struct Planned {
    /// Windows laisse passer la fenêtre devant, et combien de fois on le lui a demandé.
    lets_front: Arc<AtomicBool>,
    fronts: Arc<AtomicU32>,
    answers: Arc<Mutex<VecDeque<Vec<PathBuf>>>>,
    wanted: Arc<Mutex<Vec<Wanted>>>,
    revealed: Arc<Mutex<Vec<PathBuf>>>,
    /// Un autre programme tient le presse-papiers, et ce que l'on y a mis.
    jams: Arc<AtomicBool>,
    copied: Arc<Mutex<Vec<String>>>,
}

impl Dialogs for Planned {
    fn copy(&mut self, _: &egui::Context, text: &str) -> bool {
        let is_done = !self.jams.load(Ordering::Relaxed);
        self.copied
            .lock()
            .unwrap()
            .extend(is_done.then(|| text.to_owned()));
        is_done
    }

    fn choose(&mut self, wanted: Wanted, answer: Answer) {
        self.wanted.lock().unwrap().push(wanted);
        answer(self.answers.lock().unwrap().pop_front().unwrap_or_default());
    }

    fn reveal(&mut self, path: &Path) {
        self.revealed.lock().unwrap().push(path.to_owned());
    }

    fn come_front(&mut self, _: &eframe::Frame) -> bool {
        self.fronts.fetch_add(1, Ordering::Relaxed);
        self.lets_front.load(Ordering::Relaxed)
    }
}

/// Une fenêtre, son dossier, et ce que l'essai tient de l'extérieur.
struct Bench {
    window: Window,
    folder: Folder,
    held: Arc<AtomicBool>,
    late: Arc<AtomicBool>,
    cut: Arc<AtomicBool>,
    stuck: Arc<AtomicBool>,
    bare: Arc<AtomicBool>,
    slow: Arc<AtomicBool>,
    lags: Arc<Mutex<Lag>>,
    /// Ce dossier n'a pas de Corbeille.
    lacks_bin: Arc<AtomicBool>,
    asked: Arc<Mutex<Vec<&'static str>>>,
    planned: Planned,
    /// De quoi rouvrir la même fenêtre, et si le contraste y est élevé.
    remake: Box<dyn Fn() -> HarnessBuilder<App>>,
    high: bool,
    today: Duration,
}

const MINE: &str = "Garder la mienne. Elle remplace celle du disque";
const TODAY: Duration = Duration::from_secs(1_797_800_000);

impl Bench {
    fn new() -> Self {
        Self::with(builder(Theme::Light, [900.0, 700.0], 1.0), Sample::Empty)
    }

    fn with(builder: HarnessBuilder<App>, sample: Sample) -> Self {
        let folder = Folder::new();
        let lacks_bin = Arc::default();
        let disks = folder.disks(&lacks_bin);
        let (held, cut, asked) = (Arc::default(), Arc::default(), Arc::default());
        let (late, stuck, bare) = (Arc::default(), Arc::default(), Arc::default());
        let slow = Arc::default();
        let lags = Arc::default();
        let gate = Gate {
            disks,
            broken: Nowhere::new(false),
            held: Arc::clone(&held),
            late: Arc::clone(&late),
            cut: Arc::clone(&cut),
            stuck: Arc::clone(&stuck),
            bare: Arc::clone(&bare),
            refused: None,
            slow: Arc::clone(&slow),
            lags: Arc::clone(&lags),
            behind: VecDeque::new(),
            asked: Arc::clone(&asked),
        };
        let planned = Planned::default();
        let app = App::with(sample, "Carte d'essai".to_owned());
        let mut app = app.with_outside(Box::new(gate), Box::new(planned.clone()));
        app.set_today(TODAY);
        Self {
            window: open(builder, app),
            folder,
            held,
            late,
            cut,
            stuck,
            bare,
            slow,
            lags,
            lacks_bin,
            asked,
            planned,
            remake: Box::new(normal),
            high: false,
            today: TODAY,
        }
    }

    /// Un fichier fait par kyfTopo lui-même.
    fn file(&mut self, name: &str, document: Document) -> PathBuf {
        let mut maker = Self::with(builder(Theme::Light, [900.0, 700.0], 1.0), Sample::Empty);
        maker.start_from(document);
        let made = maker.folder.at("fait.kyftopo");
        maker.save_as(&made);
        let path = self.folder.at(name);
        std::fs::copy(&made, &path).unwrap();
        path
    }

    /// Un schéma de plus, venu d'ailleurs que d'un fichier.
    fn start_from(&mut self, document: Document) {
        *self.window.state_mut().session_mut() = Session::new(document);
        self.window.run();
    }

    fn plan(&self, answer: &[&Path]) {
        let answer = answer.iter().map(|path| path.to_path_buf()).collect();
        self.planned.answers.lock().unwrap().push_back(answer);
    }

    /// Laisse vivre la fenêtre jusque-là. Le disque est vrai : il met le temps qu'il veut.
    #[track_caller]
    fn until(&mut self, what: &str, done: impl Fn(&Window) -> bool) {
        self.until_at(Duration::from_millis(1), what, done);
    }

    /// Va à l'accueil par son bouton. La barre se mesure sans se voir à la première image d'un plan : le bouton n'y est pas encore.
    #[track_caller]
    fn go_home(&mut self) {
        self.until("le bouton de l'accueil", |window| {
            window.query_by_label("Mes schémas").is_some()
        });
        self.window.get_by_label("Mes schémas").click();
    }

    /// Laisse partir le dernier brouillon. La fenêtre dit qu'il n'y en a plus dès qu'elle demande de le retirer : seul le dossier dit
    /// quand c'est fait.
    #[track_caller]
    fn until_no_draft(&mut self) {
        let folder = self.folder.folders().recovery;
        self.until("le brouillon s'en va", |window| {
            let shown = window.state().tabs().shown().unwrap();
            !shown.keeping().has_copy() && count(&folder) == 0
        });
    }

    /// La même attente, avec ce temps entre deux images. À 17 ms, l'heure de l'essai ne va pas plus vite que la vraie : il le faut
    /// là où kyfTopo n'attend le disque qu'un moment.
    #[track_caller]
    fn until_at(&mut self, pace: Duration, what: &str, done: impl Fn(&Window) -> bool) {
        let start = Instant::now();
        // Chaque message, et l'image où il est venu : celui que l'on attendait a pu passer, ou un autre venir à sa place.
        let (mut heard, mut frame) = (Vec::new(), 0);
        while !done(&self.window) {
            let now = message(&self.window);
            if heard.last().is_none_or(|(_, last)| *last != now) {
                heard.push((frame, now));
            }
            frame += 1;
            assert!(
                start.elapsed() < PATIENCE,
                "{what} : rien n'arrive en {frame} images. Messages : {heard:?}. Clavier : {:?}. Demandé à Windows : {:?}. {:?} {:?} {:?} \
                 {:?} {:?}",
                focused(&self.window),
                self.planned.wanted.lock().unwrap(),
                self.window
                    .root()
                    .children_recursive()
                    .filter(|node| node.accesskit_node().role() == Role::AlertDialog)
                    .map(|node| node.accesskit_node().label())
                    .collect::<Vec<_>>(),
                self.names(),
                self.window
                    .state()
                    .tabs()
                    .all()
                    .iter()
                    .map(kyf_app::tabs::Tab::name)
                    .collect::<Vec<_>>(),
                self.window.state().tabs().question(Duration::from_secs(3600)),
                self.asked
                    .lock()
                    .unwrap()
                    .iter()
                    .rev()
                    .take(12)
                    .collect::<Vec<_>>()
            );
            std::thread::sleep(pace);
            self.window.step();
        }
    }

    fn key(&mut self, modifiers: Modifiers, key: Key) {
        self.window.key_press_modifiers(modifiers, key);
        self.window.step();
        self.window.step();
    }

    fn open(&mut self, paths: &[&Path]) {
        self.plan(paths);
        self.key(CONTROL, Key::O);
        let names: Vec<String> = paths.iter().map(|path| stem(path)).collect();
        self.until("ouvrir", |window| {
            let tabs = window.state().tabs().all();
            let mut names = names.iter();
            names.all(|name| tabs.iter().any(|tab| tab.name() == *name))
        });
        settle(&mut self.window);
    }

    fn save_as(&mut self, path: &Path) {
        self.plan(&[path]);
        self.key(SHIFTED, Key::S);
        self.until("enregistrer sous", |window| state(window) == State::Saved);
    }

    /// Arrête kyfTopo net, puis le relance avec ces fichiers à ouvrir.
    fn crash(&mut self, paths: Vec<PathBuf>) {
        let app = self.relaunch(paths);
        self.window = open((self.remake)(), app);
        theme::set_contrast(&self.window.ctx, self.high);
    }

    /// L'arrête, et rend le suivant, qui n'a pas encore de fenêtre.
    fn relaunch(&mut self, paths: Vec<PathBuf>) -> App {
        // Le verrou part avec le programme : ici, avec ses fils. Rien de plus ne leur est demandé.
        self.window.state_mut().finish_files();
        let disks = self.folder.disks(&self.lacks_bin);
        let gate = Gate {
            disks,
            broken: Nowhere::new(false),
            held: Arc::clone(&self.held),
            late: Arc::clone(&self.late),
            cut: Arc::clone(&self.cut),
            stuck: Arc::clone(&self.stuck),
            bare: Arc::clone(&self.bare),
            refused: None,
            slow: Arc::clone(&self.slow),
            lags: Arc::clone(&self.lags),
            behind: VecDeque::new(),
            asked: Arc::clone(&self.asked),
        };
        let app = App::bare("Carte d'essai".to_owned());
        let mut app = app.with_outside(Box::new(gate), Box::new(self.planned.clone()));
        app.set_today(self.today);
        app.launch(paths);
        app
    }

    /// Modifie chacun de ces fichiers, et arrête kyfTopo quand seuls les brouillons sont écrits. Rend chaque travail.
    fn stopped(&mut self, paths: &[PathBuf]) -> Vec<Document> {
        let mut works = Vec::new();
        self.stuck.store(true, Ordering::Relaxed);
        for path in paths {
            self.open(&[path]);
            self.change();
            self.until("le brouillon", |window| {
                window.state().tabs().shown().unwrap().keeping().has_copy()
            });
            let work = self.window.state().session().document().clone();
            assert!(read(path) != work);
            works.push(work);
        }
        self.stuck.store(false, Ordering::Relaxed);
        self.crash(Vec::new());
        works
    }

    /// Met le clavier dans la recherche.
    fn search(&mut self) {
        seek(&mut self.window);
    }

    /// Laisse le temps de lire la question : avant, si elle peut faire perdre ou exposer quelque chose, aucun clic n'y répond.
    fn reads(&mut self) {
        wait(&mut self.window, 0.6);
    }

    fn asks(&mut self, what: &'static str) {
        self.until(what, |window| window.query_by_label(what).is_some());
        self.window.run();
    }

    /// Déplace le premier équipement.
    fn change(&mut self) {
        change(&mut self.window);
    }

    fn names(&self) -> Vec<String> {
        named(&self.window)
    }

    fn shown(&self) -> String {
        shown(&self.window)
    }
}

fn change(window: &mut Window) {
    let session = window.state_mut().session_mut();
    let objects = vec![session.document().devices()[0].id.clone()];
    let by = Position { x: 20.0, y: 0.0 };
    session.play(&Command::Move { objects, by }).unwrap().unwrap();
    window.step();
}

fn stem(path: &Path) -> String {
    path.file_stem().unwrap().to_string_lossy().into_owned()
}

fn shown(window: &Window) -> String {
    let tab = window.state().tabs().shown();
    tab.map(kyf_app::tabs::Tab::name).unwrap_or_default()
}

/// L'état de l'onglet que l'on regarde, tel qu'on le verrait à la même heure que la fenêtre.
fn state(window: &Window) -> State {
    let now = Duration::from_secs_f64(window.ctx.input(|input| input.time));
    window.state().tabs().shown().unwrap().state(now)
}

fn read(path: &Path) -> Document {
    let bytes = std::fs::read(path).unwrap();
    let found = kyf_app::files::open(&bytes);
    let found = found.map_err(|_| "ce fichier ne se relit pas").unwrap();
    found.session.document().clone()
}

/// Les noms accessibles des onglets, de gauche à droite.
fn tabs(window: &Window) -> Vec<String> {
    let nodes = window.root().children_recursive();
    // Les pages, dans le pied, sont aussi des onglets.
    let header = area(window, TITLE_BAR);
    let tabs =
        nodes.filter(|node| node.accesskit_node().role() == Role::Tab && header.contains_rect(node.rect()));
    tabs.filter_map(|node| node.accesskit_node().label()).collect()
}

/// Les noms des onglets, dans leur ordre.
fn named(window: &Window) -> Vec<String> {
    let all = window.state().tabs().all().iter();
    all.map(kyf_app::tabs::Tab::name).collect()
}

fn shows(window: &Window, text: &str) -> bool {
    let mut shapes = window.output().shapes.iter();
    shapes.any(|clipped| matches!(&clipped.shape, Shape::Text(own) if own.galley.text().contains(text)))
}

fn template(rank: usize) -> Document {
    Sample::Template(Template::ALL[rank]).document()
}

/// Demande la fermeture, comme la croix, sans changer de disque.
fn close(window: &mut Window) {
    let info = window.input_mut().viewports.entry(egui::ViewportId::ROOT);
    info.or_default().events.push(egui::ViewportEvent::Close);
    window.step();
}

/// Laisse passer ce temps-là pour kyfTopo.
fn wait(window: &mut Window, seconds: f32) {
    window.run_steps((seconds * 60.0) as usize);
}

#[test]
fn ouvrir_modifier_enregistrer_se_fait_au_clavier() {
    let mut bench = Bench::new();
    let path = bench.file("Agence.kyftopo", template(0));
    bench.open(&[&path]);
    // L'onglet vide du lancement a laissé sa place.
    assert_eq!(bench.names(), ["Agence"]);
    assert_eq!(tabs(&bench.window), ["Agence, onglet 1 sur 1, enregistré"]);
    let before = read(&path);
    bench.change();
    // Deux images, pas plus : sur un poste chargé, attendre le plan laisserait le temps à l'enregistrement automatique.
    bench.window.run_steps(2);
    assert_eq!(state(&bench.window), State::Modified);
    assert_eq!(tabs(&bench.window), ["Agence, onglet 1 sur 1, pas encore écrit"]);
    assert_eq!(read(&path), before);
    bench.key(CONTROL, Key::S);
    bench.until("enregistrer", |window| {
        message(window).contains("Agence\u{a0}» est enregistré.")
    });
    assert_eq!(read(&path), *bench.window.state().session().document());
    assert_eq!(tabs(&bench.window), ["Agence, onglet 1 sur 1, enregistré"]);
    bench.until_no_draft();
    // Ctrl+S répond toujours, même s'il n'y a rien à écrire.
    wait(&mut bench.window, 10.0);
    assert!(!message(&bench.window).contains("est enregistré"));
    bench.key(CONTROL, Key::S);
    bench.until("répondre", |window| {
        message(window).contains("Agence\u{a0}» est enregistré.")
    });
}

/// Le port changé dans la barre du câble, un port ajouté compris, se retrouve dans le fichier relu, avec tout le reste.
#[test]
fn un_port_change_se_retrouve_dans_le_fichier() {
    let mut bench = Bench::with(builder(Theme::Light, [1280.0, 800.0], 1.0), Sample::Siege);
    let path = bench.folder.at("Siege.kyftopo");
    let window = &mut bench.window;
    swap::choose(window, "SW-Core", "SW-Etage2");
    let before = swap::link(window);
    swap::open_ports(window, "SW-Core");
    letters(window, "1/7");
    window.run();
    // Du champ aux ports, puis le port.
    for _ in 0..2 {
        window.key_press(Key::Enter);
        window.run();
    }
    settle(window);
    swap::open_ports(window, "SW-Etage2");
    window
        .get_by_label_contains("Ajouter un port et y brancher")
        .click();
    window.run();
    settle(window);
    let added = swap::port(window, "SW-Etage2").unwrap();
    bench.save_as(&path);
    let saved = read(&path);
    assert_eq!(saved, *bench.window.state().session().document());
    let link = saved.links().iter().find(|link| link.id == before.id).unwrap();
    let port = |end: &kyf_app::model::End| {
        let mut ports = saved.device(&end.device).unwrap().interfaces.iter();
        let port = ports.find(|port| Some(&port.id) == end.interface.as_ref());
        port.unwrap().name.clone()
    };
    let mut names = [port(&link.a), port(&link.b)];
    names.sort_unstable();
    let mut wanted = ["1/7".to_owned(), added.name];
    wanted.sort_unstable();
    assert_eq!(names, wanted);
    let same = kyf_app::model::Link {
        a: before.a.clone(),
        b: before.b.clone(),
        ..link.clone()
    };
    assert_eq!(same, before);
}

/// Enregistrer garde ce qui se tape : une espace dans un champ où les deux bouts diffèrent n'en efface aucun, dans le fichier non plus.
#[test]
fn enregistrer_sur_un_champ_vide_garde_les_deux_bouts() {
    for blank in [" ", ","] {
        let mut bench = Bench::with(builder(Theme::Light, [1280.0, 800.0], 1.0), Sample::Siege);
        let path = bench.folder.at("Siege.kyftopo");
        let window = &mut bench.window;
        super::blanks::differing(window);
        let before = window.state().session().document().clone();
        super::blanks::into(window, "VLAN tagués");
        letters(window, blank);
        bench.save_as(&path);
        assert_eq!(*bench.window.state().session().document(), before, "{blank:?}");
        assert_eq!(read(&path), before, "{blank:?}");
    }
}

/// Critères 22 à 25.
#[test]
fn rien_ne_s_ecrit_sans_raison() {
    let mut bench = Bench::new();
    let path = bench.file("Agence.kyftopo", template(0));
    wait(&mut bench.window, 12.0);
    let asked = |bench: &Bench| std::mem::take(&mut *bench.asked.lock().unwrap());
    assert!(!asked(&bench).contains(&"brouillon"));
    assert_eq!(bench.folder.kept(), (0, 0));
    bench.open(&[&path]);
    asked(&bench);
    bench
        .window
        .state_mut()
        .session_mut()
        .zoom_to(1.7, Point::new(300.0, 300.0));
    letters(&mut bench.window, "1");
    bench.search();
    letters(&mut bench.window, "PC");
    assert_eq!(bench.window.state().searched(), "PC");
    bench.window.key_press(Key::Enter);
    wait(&mut bench.window, 12.0);
    assert!(!asked(&bench).iter().any(|name| *name != "autre"));
    // Un glissement en cours n'est jamais écrit.
    let start = bench.window.state().session().document().clone();
    let name = start.devices()[0].name.clone();
    let from = {
        let id = start.devices()[0].id.clone();
        bench.window.state_mut().session_mut().reveal(&id);
        settle(&mut bench.window);
        at(&bench.window, &name)
    };
    drag(&mut bench.window, from, from + vec2(60.0, 0.0));
    wait(&mut bench.window, 12.0);
    assert!(!asked(&bench).iter().any(|name| *name != "autre"));
    bench.window.key_press(Key::Escape);
    bench.window.step();
    release(&mut bench.window, from + vec2(60.0, 0.0));
    // Changer puis annuler aussitôt.
    bench.change();
    bench.key(CONTROL, Key::Z);
    assert_eq!(*bench.window.state().session().document(), start);
    wait(&mut bench.window, 12.0);
    assert!(!asked(&bench).iter().any(|name| *name != "autre"));
    assert_eq!(read(&path), start);
}

#[test]
fn un_brouillon_suit_un_schema_sans_fichier_et_ctrl_s_demande_ou_l_ecrire() {
    let mut bench = Bench::new();
    bench.start_from(template(1));
    bench.change();
    wait(&mut bench.window, 2.5);
    bench.until("le brouillon", |window| {
        window.state().tabs().shown().unwrap().keeping().has_copy()
    });
    assert_eq!(bench.folder.kept().0, 1);
    // Renoncer ne change rien.
    bench.plan(&[]);
    bench.key(CONTROL, Key::S);
    assert_eq!(state(&bench.window), State::NoFile);
    let place = bench.folder.at("plan");
    bench.plan(&[&place]);
    bench.key(CONTROL, Key::S);
    bench.until("enregistrer", |window| state(window) == State::Saved);
    // « plan » devient « plan.kyftopo » ; l'onglet en prend le nom, et le brouillon s'en va.
    assert_eq!(bench.shown(), "plan");
    let path = bench.folder.at("plan.kyftopo");
    assert_eq!(read(&path), *bench.window.state().session().document());
    bench.until_no_draft();
    let wanted = bench.planned.wanted.lock().unwrap();
    assert!(matches!(&wanted[0], Wanted::Place(None, name) if name.ends_with(".kyftopo")));
}

/// Critères 28 et 29.
#[test]
fn remplacer_un_fichier_se_demande_et_garde_l_ancien() {
    let mut bench = Bench::new();
    let path = bench.file("plan.kyftopo", template(0));
    let before = std::fs::read(&path).unwrap();
    bench.start_from(template(1));
    let bare = bench.folder.at("plan");
    let ask = |bench: &mut Bench| {
        bench.plan(&[&bare]);
        bench.key(SHIFTED, Key::S);
        bench.until("la question", |window| {
            window.query_by_label("Choisir un autre nom…").is_some()
        });
        bench.window.run();
        assert_eq!(focused(&bench.window).as_deref(), Some("Choisir un autre nom…"));
        assert_eq!(std::fs::read(&path).unwrap(), before);
    };
    ask(&mut bench);
    bench.key(Modifiers::NONE, Key::Escape);
    bench.window.run();
    assert!(bench.window.query_by_label("Remplacer").is_none());
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert_eq!(state(&bench.window), State::NoFile);
    ask(&mut bench);
    bench.reads();
    bench.window.get_by_label("Remplacer").click();
    bench.until("remplacer", |window| state(window) == State::Saved);
    assert_eq!(read(&path), *bench.window.state().session().document());
    assert_eq!(bench.folder.kept().1, 1);
}

/// Un fichier coupé net, dont une version est gardée sur ce poste.
fn damaged(bench: &mut Bench) -> PathBuf {
    let path = bench.file("Salle serveurs.kyftopo", template(4));
    bench.open(&[&path]);
    bench.change();
    bench.key(CONTROL, Key::S);
    bench.until("enregistrer", |window| state(window) == State::Saved);
    bench.key(CONTROL, Key::W);
    bench.until("fermer", |window| shown(window) != "Salle serveurs");
    let bytes = std::fs::read(&path).unwrap();
    std::fs::write(&path, &bytes[..bytes.len() / 2]).unwrap();
    path
}

fn normal() -> HarnessBuilder<App> {
    builder(Theme::Light, [900.0, 700.0], 1.0)
}

/// Critère 40 : après un arrêt brutal, un travail qui a un fichier demande ce qu'on en fait.
#[test]
fn reprendre_un_travail_se_demande_et_entree_suffit() {
    let mut bench = Bench::new();
    let path = bench.file("Siege.kyftopo", template(0));
    let before = std::fs::read(&path).unwrap();
    let works = bench.stopped(std::slice::from_ref(&path));
    bench.asks("Reprendre");
    assert!(shows(&bench.window, "Reprendre votre travail\u{a0}?"));
    assert!(shows(&bench.window, "avant d'enregistrer «\u{a0}Siege\u{a0}»."));
    assert_eq!(focused(&bench.window).as_deref(), Some("Reprendre"));
    // Rien d'autre ne répond derrière.
    bench.key(CONTROL, Key::N);
    assert!(bench.names().is_empty());
    // Renoncer ne décide rien : ni écriture, ni question de plus ici. Elle revient au lancement suivant.
    bench.key(Modifiers::NONE, Key::Escape);
    bench.window.run();
    assert!(bench.window.query_by_label("Reprendre").is_none());
    wait(&mut bench.window, 12.0);
    assert!(bench.window.query_by_label("Reprendre").is_none());
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert_eq!(bench.folder.kept().0, 1);
    bench.crash(Vec::new());
    bench.asks("Reprendre");
    bench.key(Modifiers::NONE, Key::Enter);
    bench.until("reprendre", |window| shown(window) == "Siege");
    assert_eq!(*bench.window.state().session().document(), works[0]);
    bench.key(CONTROL, Key::S);
    bench.until("enregistrer", |window| state(window) == State::Saved);
    assert_eq!(read(&path), works[0]);
    bench.until("le brouillon s'en va", |window| {
        !window.state().tabs().shown().unwrap().keeping().has_copy()
    });
    // La fenêtre le dit parti dès qu'elle le demande ; le disque suit.
    let drafts = bench.folder.folders().recovery;
    bench.until("le dossier se vide", |_| count(&drafts) == 0);
}

#[test]
fn voir_les_deux_et_ecarter_gardent_tout() {
    let mut bench = Bench::new();
    let path = bench.file("Siege.kyftopo", template(0));
    let old = read(&path);
    let works = bench.stopped(std::slice::from_ref(&path));
    bench.asks("Voir les deux");
    bench.reads();
    bench.window.get_by_label("Voir les deux").click();
    bench.until("les deux", |window| window.state().tabs().all().len() == 2);
    let names = bench.names();
    assert_eq!(names, ["Siege (reprise)", "Siege"]);
    let documents = bench.window.state().tabs().all().iter();
    let documents: Vec<_> = documents.map(|tab| tab.session().document().clone()).collect();
    assert_eq!(documents, [works[0].clone(), old.clone()]);
    assert_eq!(read(&path), old);

    let mut bench = Bench::new();
    let path = bench.file("Siege.kyftopo", template(0));
    bench.stopped(std::slice::from_ref(&path));
    bench.asks("Écarter");
    bench.reads();
    let (drafts, versions) = bench.folder.kept();
    bench.window.get_by_label("Écarter").click();
    let folder = bench.folder.folders();
    bench.until("écarter", |_| {
        (count(&folder.recovery), count(&folder.versions)) == (drafts - 1, versions + 1)
    });
    assert!(bench.window.state().tabs().leftovers().is_empty());
    assert!(bench.window.state().is_home());
    assert_eq!(read(&path), old);
}

/// Critère 41 : le fichier a changé depuis. Reprendre mène au choix entre les deux versions, et rien n'est remplacé avant.
#[test]
fn reprendre_un_fichier_change_depuis_mene_au_conflit() {
    let mut bench = Bench::new();
    let path = bench.file("Siege.kyftopo", template(0));
    let works = bench.stopped(std::slice::from_ref(&path));
    let other = bench.file("autre.kyftopo", template(1));
    once_free(|| std::fs::copy(&other, &path));
    bench.asks("Reprendre");
    bench.key(Modifiers::NONE, Key::Enter);
    let beside = "Enregistrer la mienne à côté. Les deux fichiers restent";
    bench.asks(beside);
    assert_eq!(focused(&bench.window).as_deref(), Some(beside));
    assert_eq!(read(&path), template(1));
    assert_eq!(*bench.window.state().session().document(), works[0]);
    bench.key(Modifiers::NONE, Key::Enter);
    bench.until("à côté", |window| state(window) == State::Saved);
    assert_eq!(read(&path), template(1));
    assert_eq!(read(&path.with_file_name("Siege (2).kyftopo")), works[0]);
}

/// Critère 40, pour plusieurs : un choix par ligne, au clavier.
#[test]
fn reprendre_plusieurs_travaux_en_une_question() {
    let mut bench = Bench::new();
    let paths = ["A.kyftopo", "B.kyftopo", "C.kyftopo"].map(|name| bench.file(name, template(0)));
    let old = read(&paths[0]);
    let works = bench.stopped(&paths);
    bench.asks("Continuer");
    assert_eq!(focused(&bench.window).as_deref(), Some("Continuer"));
    for name in ["A", "B", "C"] {
        let name = format!("Reprendre, {name}");
        let one = bench.window.get_by_label(&name);
        assert_eq!(
            one.accesskit_node().toggled(),
            Some(egui::accesskit::Toggled::True)
        );
    }
    // Au clavier seul : Tab mène aux choix, Espace en prend un.
    let reach = |bench: &mut Bench, wanted: &str| {
        for _ in 0..12 {
            if focused(&bench.window).as_deref() == Some(wanted) {
                return;
            }
            bench.key(Modifiers::NONE, Key::Tab);
        }
        panic!("« {wanted} » ne s'atteint pas au clavier");
    };
    reach(&mut bench, "Écarter, B");
    bench.key(Modifiers::NONE, Key::Space);
    reach(&mut bench, "Voir les deux, C");
    bench.key(Modifiers::NONE, Key::Space);
    reach(&mut bench, "Continuer");
    bench.key(Modifiers::NONE, Key::Enter);
    bench.until("reprendre", |window| {
        window.state().tabs().all().len() == 3 && window.state().tabs().leftovers().is_empty()
    });
    bench.window.run();
    let mut names = bench.names();
    names.sort();
    assert_eq!(names, ["A", "C", "C (reprise)"]);
    for tab in bench.window.state().tabs().all() {
        let wanted = match &*tab.name() {
            "A" => &works[0],
            "C" => &old,
            _ => &works[2],
        };
        assert_eq!(tab.session().document(), wanted, "{}", tab.name());
    }
    assert_eq!(read(&paths[1]), old);
    let versions = bench.folder.folders().versions;
    bench.until("la version", |_| count(&versions) >= 1);
}

/// La question attend que l'utilisateur ait fini : elle ne prend ni un geste, ni ce qu'il tape.
#[test]
fn la_reprise_n_interrompt_rien() {
    let mut bench = Bench::new();
    let path = bench.file("Siege.kyftopo", template(0));
    bench.stopped(std::slice::from_ref(&path));
    bench.held.store(true, Ordering::Relaxed);
    bench.crash(Vec::new());
    // La fenêtre est là avant la question, et l'on s'en sert déjà.
    bench.key(CONTROL, Key::N);
    bench.start_from(template(1));
    bench.search();
    letters(&mut bench.window, "sw");
    bench.held.store(false, Ordering::Relaxed);
    bench.until("le travail laissé", |window| {
        // Il écrit toujours, si longtemps que mette le disque.
        window.key_press(Key::ArrowRight);
        !window.state().tabs().leftovers().is_empty()
    });
    wait(&mut bench.window, 1.0);
    assert!(bench.window.query_by_label("Reprendre").is_none());
    letters(&mut bench.window, "itch");
    assert_eq!(bench.window.state().searched(), "switch");
    bench.key(Modifiers::NONE, Key::Escape);
    bench.key(Modifiers::NONE, Key::Escape);
    let from = pos2(300.0, 400.0);
    drag(&mut bench.window, from, from + vec2(40.0, 20.0));
    wait(&mut bench.window, 0.5);
    assert!(bench.window.query_by_label("Reprendre").is_none());
    release(&mut bench.window, from + vec2(40.0, 20.0));
    bench.asks("Reprendre");
    // La croix ferme sans rien demander, et le brouillon reste.
    close(&mut bench.window);
    bench.window.run_steps(30);
    assert!(bench.window.query_by_label("Rester").is_none());
    bench.crash(Vec::new());
    bench.asks("Reprendre");
}

/// Le fichier demandé au lancement a aussi un travail en attente : il s'ouvre, et le travail se propose à côté.
#[test]
fn un_fichier_deja_ouvert_ne_se_reprend_qu_a_cote() {
    let mut bench = Bench::new();
    let path = bench.file("Siege.kyftopo", template(0));
    let works = bench.stopped(std::slice::from_ref(&path));
    bench.crash(vec![path.clone()]);
    bench.asks("Voir les deux");
    assert!(bench.window.query_by_label("Reprendre").is_none());
    assert_eq!(focused(&bench.window).as_deref(), Some("Voir les deux"));
    bench.key(Modifiers::NONE, Key::Enter);
    bench.until("les deux", |window| window.state().tabs().all().len() == 2);
    let all = bench.window.state().tabs().all();
    assert_eq!(*all[1].session().document(), works[0]);
    assert_eq!(all[1].name(), "Siege (reprise)");
}

/// Un fichier abîmé dont une version est gardée : elle s'ouvre à côté, et le fichier ne bouge pas.
#[test]
fn un_fichier_abime_propose_sa_version() {
    let mut bench = Bench::new();
    let path = damaged(&mut bench);
    let broken = std::fs::read(&path).unwrap();
    bench.plan(&[&path]);
    bench.key(CONTROL, Key::O);
    bench.asks("Ouvrir cette version");
    assert!(shows(&bench.window, "Une version est gardée sur ce poste"));
    let button = focused(&bench.window);
    assert_eq!(button.as_deref(), Some("Ouvrir cette version"));
    bench.key(Modifiers::NONE, Key::Enter);
    bench.until("la version", |window| {
        !window.state().session().document().devices().is_empty()
    });
    assert_eq!(*bench.window.state().session().document(), template(4));
    assert_eq!(state(&bench.window), State::NoFile);
    assert_eq!(std::fs::read(&path).unwrap(), broken);
}

/// Au retour à l'accueil, le clavier attend sa ligne. Si les récents ne répondent qu'une fois une question posée, il reste à la question :
/// Entrée y répond, même à l'image où la liste arrive. La réponse donnée, il va à la ligne.
#[test]
fn des_recents_tardifs_ne_prennent_pas_le_clavier_de_la_question() {
    const OPEN: &str = "Ouvrir cette version";
    for (is_dropped, key, gap) in [
        (false, Key::Enter, 0),
        (false, Key::Enter, 1),
        (false, Key::Enter, 2),
        (true, Key::Enter, 0),
        (true, Key::Enter, 1),
        (false, Key::Escape, 1),
    ] {
        let what = format!("{is_dropped} {key:?} {gap}");
        // Le vrai disque répond quand il veut : on lui laisse le temps, sans que l'heure de l'essai passe.
        let mut patience = Duration::from_millis(100);
        let mut bench = loop {
            let mut bench = Bench::new();
            *bench.lags.lock().unwrap() = Lag::Recents;
            let path = damaged(&mut bench);
            if is_dropped {
                let dropped = Arc::new(importing::Dropped(path));
                bench.window.input_mut().dropped_files.push(dropped);
            } else {
                bench.plan(&[&path]);
                bench.key(CONTROL, Key::O);
            }
            bench.asks(OPEN);
            std::thread::sleep(patience);
            bench.window.step();
            assert_eq!(focused(&bench.window).as_deref(), Some(OPEN), "{what}");
            assert!(!bench.window.state().tabs().recents().is_known(), "{what}");
            *bench.lags.lock().unwrap() = Lag::None;
            if gap == 0 {
                bench.window.key_press(key);
            }
            bench.window.step();
            if bench.window.state().tabs().recents().is_known() {
                break bench;
            }
            patience *= 2;
            assert!(patience < Duration::from_secs(20), "{what}");
        };
        if gap > 0 {
            assert_eq!(focused(&bench.window).as_deref(), Some(OPEN), "{what}");
            bench.window.run_steps(gap - 1);
            bench.window.key_press(key);
        }
        bench.window.run_steps(3);
        assert!(bench.window.query_by_label(OPEN).is_none(), "{what}");
        if key == Key::Enter {
            assert_eq!(*bench.window.state().session().document(), template(4), "{what}");
        } else {
            let on = focused(&bench.window).unwrap_or_default();
            assert!(on.starts_with("Salle serveurs, "), "{what} {on}");
        }
    }
}

/// Critères 36 et 39 : chaque choix garde les deux contenus, et « plus tard » n'écrit rien dans le fichier.
#[test]
fn chaque_choix_d_un_conflit_garde_les_deux_versions() {
    let own = "Enregistrer la mienne à côté. Les deux fichiers restent";
    let theirs = "Prendre celle du disque. Elle remplace la vôtre dans cette fenêtre";
    for choice in [own, MINE, theirs, ""] {
        let mut bench = Bench::new();
        let path = bench.file("Siege.kyftopo", template(0));
        let other = bench.file("autre.kyftopo", template(1));
        bench.open(&[&path]);
        once_free(|| std::fs::copy(&other, &path));
        bench.change();
        let work = bench.window.state().session().document().clone();
        bench.key(CONTROL, Key::S);
        bench.asks(own);
        assert_eq!(focused(&bench.window).as_deref(), Some(own));
        assert!(!shows(&bench.window, "Plus tard"));
        if choice.is_empty() {
            bench.key(Modifiers::NONE, Key::Escape);
            bench.change();
            wait(&mut bench.window, 12.0);
            // Le temps simulé va plus vite que le disque : on attend qu'il ait répondu.
            let recovery = bench.folder.folders().recovery;
            bench.until("changé ailleurs, et un brouillon", |window| {
                tabs(window)[0].ends_with("changé ailleurs") && count(&recovery) == 1
            });
            assert_eq!(read(&path), template(1));
            assert!(
                bench.window.query_all_by_label(own).next().is_none(),
                "la question revient seule"
            );
            bench.window.get_by_label("Choisir…").click();
            bench.asks(own);
            continue;
        }
        bench.reads();
        bench.window.get_by_label(choice).click();
        bench.until("le choix", |window| state(window) == State::Saved);
        let now = bench.window.state().session().document().clone();
        let (file, versions) = (read(&path), bench.folder.kept().1);
        if choice == own {
            assert_eq!((now, file, versions), (work.clone(), template(1), 0));
            assert_eq!(read(&path.with_file_name("Siege (2).kyftopo")), work);
        } else if choice == MINE {
            assert!(now == work, "à l'écran");
            assert!(file == work, "dans le fichier");
            assert!(versions >= 1);
        } else {
            assert!(now == template(1) && file == template(1) && versions >= 1);
        }
    }
}

/// Un bandeau qui arrive ne cache pas un équipement : le plan descend, puis remonte, sauf si l'on a bougé la vue entre-temps.
#[test]
fn un_bandeau_ne_cache_pas_un_equipement() {
    let mut bench = Bench::new();
    let path = bench.file("Siege.kyftopo", template(0));
    bench.open(&[&path]);
    let animate = |bench: &Bench, time| {
        let ctx = &bench.window.ctx;
        ctx.all_styles_mut(|style| style.animation_time = time);
    };
    animate(&bench, 0.1);
    let first = bench.window.state().session().document().devices()[0].clone();
    let top = |bench: &Bench| bench.window.state().session().place(&first.id).unwrap().min.y;
    // Juste sous l'en-tête : là où le bandeau viendra.
    let raise = |bench: &mut Bench| {
        let by = 56.0 - top(bench);
        bench.window.state_mut().session_mut().pan_by(0.0, by);
        settle(&mut bench.window);
    };
    let fail = |bench: &mut Bench| {
        bench.cut.store(true, Ordering::Relaxed);
        bench.change();
        bench.key(CONTROL, Key::S);
        bench.until("le bandeau", |window| {
            shows(window, "Non enregistré") || shows(window, "gardé nulle part")
        });
    };
    let heal = |bench: &mut Bench| {
        bench.cut.store(false, Ordering::Relaxed);
        bench.key(CONTROL, Key::S);
        bench.until("revenir", |window| state(window) == State::Saved);
        bench.window.run();
    };
    raise(&mut bench);
    let view = bench.window.state().session().view();
    fail(&mut bench);
    let mut last = top(&bench);
    let mut steps = 0;
    for _ in 0..60 {
        bench.window.step();
        let now = top(&bench);
        assert!(now >= last, "le plan ne descend que dans un sens");
        steps += usize::from(now > last);
        last = now;
    }
    // En douceur, et en dessous du bandeau.
    assert!(steps > 3, "{steps}");
    let banner = bench
        .window
        .get_by_role_and_label(Role::Group, "État du fichier")
        .rect();
    assert!(last >= f64::from(banner.bottom()), "{last} {banner:?}");
    heal(&mut bench);
    bench.window.run();
    assert_eq!(bench.window.state().session().view(), view);
    // À peine caché, à peine descendu : en bas aussi, il y a des équipements.
    let near = f64::from(banner.bottom()) - 10.0;
    let by = near - top(&bench);
    bench.window.state_mut().session_mut().pan_by(0.0, by);
    settle(&mut bench.window);
    fail(&mut bench);
    bench.window.run_steps(60);
    let down = top(&bench) - near;
    assert!((10.0..20.0).contains(&down), "{down}");
    heal(&mut bench);
    bench.window.run();
    // La vue que l'on a bougée soi-même reste où elle est.
    fail(&mut bench);
    bench.window.run_steps(60);
    bench.window.state_mut().session_mut().pan_by(30.0, 0.0);
    let own = bench.window.state().session().view();
    heal(&mut bench);
    assert_eq!(bench.window.state().session().view(), own);
    // Pas pendant un geste ; et sans animation si Windows n'en veut pas.
    raise(&mut bench);
    animate(&bench, 0.0);
    let from = pos2(120.0, 620.0);
    drag(&mut bench.window, from, from + vec2(4.0, 0.0));
    let before = top(&bench);
    fail(&mut bench);
    bench.window.run_steps(30);
    assert!((top(&bench) - before).abs() < 1.0);
    release(&mut bench.window, from + vec2(4.0, 0.0));
    bench.window.run_steps(2);
    let after = top(&bench);
    assert!(after > before + 20.0, "{before} {after}");
    bench.window.run_steps(30);
    assert_eq!(top(&bench), after);
}

/// Un bandeau en haut, le catalogue ou le tiroir en bas : la légende n'a plus de place. Son titre se grise, et un clic dessus ne compte
/// pas : elle revient comme elle était.
#[test]
fn sans_hauteur_la_legende_ne_s_ouvre_pas_plus_tard() {
    use super::legend::{is_folded, open_legend, title};
    use super::properties::alt_enter;
    for (below, is_open) in [
        ("Catalogue", false),
        ("Catalogue", true),
        ("Propriétés", false),
        ("Propriétés", true),
    ] {
        // Plus basse que ce que l'application demande : Windows, lui, peut l'imposer.
        let mut bench = Bench::with(builder(Theme::Light, [470.0, 470.0], 1.0), Sample::Empty);
        let path = bench.file("Siege.kyftopo", template(0));
        bench.open(&[&path]);
        bench.cut.store(true, Ordering::Relaxed);
        bench.change();
        bench.key(CONTROL, Key::S);
        bench.until("le bandeau", |window| {
            shows(window, "Non enregistré") || shows(window, "gardé nulle part")
        });
        let window = &mut bench.window;
        open_legend(window);
        if is_open {
            title(window);
        }
        assert_eq!(is_folded(window), !is_open);
        if below == "Catalogue" {
            window.get_by_label("Ajouter").click();
        } else {
            let first = window.state().session().document().devices()[0].id.clone();
            window.state_mut().session_mut().select(Some(first));
            alt_enter(window);
        }
        settle(window);
        let what = format!(
            "{below} {is_open} {:?} {:?}",
            area(window, "Légende"),
            area(window, below)
        );
        assert!(is_shown(window, below) && is_folded(window), "{what}");
        let node = window.get_by_role_and_label(Role::Button, "Légende");
        assert!(node.accesskit_node().is_disabled(), "{what}");
        for _ in 0..3 {
            title(window);
            assert!(is_folded(window), "{what}");
        }
        window.get_by_role_and_label(Role::Button, "Légende").focus();
        window.run();
        super::ports::key(window, Key::Enter);
        if below == "Catalogue" {
            window.get_by_label("Ajouter").click();
        } else {
            window.get_by_label("Fermer les propriétés").click();
        }
        window.run();
        settle(window);
        assert!(!is_shown(window, below), "{what}");
        assert_eq!(is_folded(window), !is_open, "{what} : comme avant");
        assert!(
            !window
                .get_by_role_and_label(Role::Button, "Légende")
                .accesskit_node()
                .is_disabled()
        );
    }
}

/// Le schéma vide propose ses modèles, et ce qui a été fermé sans fichier.
#[test]
fn un_schema_vide_propose_par_ou_commencer() {
    let mut bench = Bench::new();
    bench.window.run();
    // Au clavier : le modèle prend la place du schéma vide.
    bench.window.get_by_label("Partir du modèle « Étage »").focus();
    bench.window.step();
    bench.key(Modifiers::NONE, Key::Enter);
    settle(&mut bench.window);
    assert_eq!(*bench.window.state().session().document(), template(1));
    assert_eq!(bench.names().len(), 1);
    assert!(bench.window.query_by_label("Ouvrir…").is_none());
    // Modifié puis fermé sans fichier : il attend ici, au lancement suivant aussi.
    bench.change();
    let work = bench.window.state().session().document().clone();
    bench.until("le brouillon", |window| {
        window.state().tabs().shown().unwrap().keeping().has_copy()
    });
    let name = bench.shown();
    let row = format!("{name}, Pas encore de fichier");
    for _ in 0..2 {
        bench.key(CONTROL, Key::W);
        bench.until("fermer", |window| window.state().is_home());
        bench.until("sa ligne", |window| {
            window.query_by_label_contains(&row).is_some()
        });
        wait(&mut bench.window, 1.0);
        bench.crash(Vec::new());
        bench.until("sa ligne", |window| {
            window.query_by_label_contains(&row).is_some()
        });
        assert!(bench.window.query_by_label("Reprendre").is_none());
        bench.window.run();
        bench.window.get_by_label_contains(&row).click();
        bench.until("rouvrir", |window| !window.state().is_home());
        assert_eq!(*bench.window.state().session().document(), work);
        bench.change();
        bench.key(CONTROL, Key::Z);
        bench.until("le brouillon", |window| {
            window.state().tabs().shown().unwrap().keeping().has_copy()
        });
    }
    // Fermé encore, puis écarté : il va dans les versions.
    bench.key(CONTROL, Key::W);
    bench.until("sa ligne", |window| {
        window.query_by_label_contains(&row).is_some()
    });
    let versions = bench.folder.kept().1;
    bench.window.run();
    bench.window.get_by_label_contains(&row).focus();
    bench.window.step();
    bench.key(Modifiers::NONE, Key::Delete);
    bench.window.run();
    assert!(bench.window.query_by_label_contains(&row).is_none());
    assert!(message(&bench.window).contains("écarté."));
    // Tant que « Annuler » est là, rien n'est rangé. Le message attend un geste après son temps.
    wait(&mut bench.window, 12.0);
    assert_eq!(bench.folder.kept().1, versions);
    bench.key(Modifiers::NONE, Key::A);
    bench.until("ranger", |window| window.state().tabs().leftovers().is_empty());
    wait(&mut bench.window, 1.0);
    let folder = &bench.folder;
    let count = (0..200).map(|_| {
        std::thread::sleep(Duration::from_millis(10));
        folder.kept().1
    });
    assert!(count.into_iter().any(|count| count == versions + 1));
}

/// La bulle d'un schéma sans fichier permet de lui en donner un.
#[test]
fn la_bulle_d_un_onglet_enregistre() {
    let mut bench = Bench::new();
    bench.start_from(template(0));
    bench.change();
    bench.window.run();
    let nodes = |window: &Window| {
        let mut nodes = window.root().children_recursive();
        nodes
            .find(|node| node.accesskit_node().role() == Role::Tab && node.rect().top() < 40.0)
            .unwrap()
            .rect()
    };
    let at = nodes(&bench.window).left_center() + vec2(20.0, 0.0);
    bench.window.event(Event::PointerMoved(at));
    wait(&mut bench.window, 1.0);
    let before = focused(&bench.window);
    let button = bench.window.get_by_label("Enregistrer…").rect().center();
    // La bulle reste pendant que la souris y va.
    for share in 1..=10 {
        let to = at + (button - at) * share as f32 / 10.0;
        bench.window.event(Event::PointerMoved(to));
        bench.window.step();
    }
    let path = bench.folder.at("Neuf.kyftopo");
    bench.plan(&[&path]);
    assert_eq!(focused(&bench.window), before);
    click(&mut bench.window, button, Modifiers::NONE);
    bench.until("enregistrer", |window| state(window) == State::Saved);
    assert_eq!(bench.shown(), "Neuf");
}

/// Critères 26 et 27.
#[test]
fn un_fichier_n_a_qu_un_onglet() {
    let mut bench = Bench::new();
    let one = bench.file("Un.kyftopo", template(0));
    let two = bench.file("Deux.kyftopo", template(1));
    bench.open(&[&one, &two]);
    assert_eq!(bench.names(), ["Un", "Deux"]);
    let first = bench.shown();
    let (other, path) = if first == "Un" {
        ("Deux", "DEUX.KYFTOPO")
    } else {
        ("Un", "UN.KYFTOPO")
    };
    let odd = if cfg!(windows) {
        bench.folder.at(path)
    } else {
        bench.folder.at(&format!("{other}.kyftopo"))
    };
    bench.plan(&[&odd]);
    bench.key(CONTROL, Key::O);
    // L'onglet se montre parfois une image avant que cela se dise.
    bench.until("retrouver l'onglet", |window| {
        shown(window) == other && message(window).contains("était déjà ouvert")
    });
    assert_eq!(bench.names().len(), 2);
    // Enregistrer sous le fichier de l'autre : refusé.
    let taken = if other == "Un" { &two } else { &one };
    let before = std::fs::read(taken).unwrap();
    bench.plan(&[taken]);
    bench.key(SHIFTED, Key::S);
    bench.until("le refus", |window| {
        message(window).contains("est ouvert dans un autre onglet")
    });
    assert_eq!(std::fs::read(taken).unwrap(), before);
    assert_eq!(bench.shown(), other);
}

/// Ferme « A » avec un travail que son fichier n'a pas, l'ouvre de nouveau, puis rend l'onglet fermé. Le disque n'a pas encore dit que
/// ce fichier est pris.
fn reopen_taken(bench: &mut Bench) -> PathBuf {
    let path = bench.file("A.kyftopo", Sample::Siege.document());
    bench.open(&[&path]);
    bench.stuck.store(true, Ordering::Relaxed);
    bench.change();
    bench.until("le brouillon", |window| {
        window.state().tabs().shown().unwrap().keeping().has_copy()
    });
    bench.key(CONTROL, Key::W);
    bench.until("fermer", |window| !named(window).contains(&"A".to_owned()));
    bench.stuck.store(false, Ordering::Relaxed);
    bench.open(&[&path]);
    bench.slow.store(true, Ordering::Relaxed);
    bench.key(SHIFTED, Key::T);
    bench.until("rouvrir", |window| named(window) == ["A", "A"]);
    path
}

const SAVE_AS: &str = "Enregistrer sous…";

/// Deux onglets n'écrivent pas au même endroit : celui qui laisse son fichier le dit, et change de nom. Son bouton l'enregistre, lui et
/// pas l'onglet que l'on regarde.
#[test]
fn un_onglet_qui_laisse_son_fichier_s_enregistre_depuis_son_message() {
    // Il est à l'écran, et l'on clique. Ou l'on en regarde un autre, et l'on ne prend que le clavier.
    for is_away in [false, true] {
        let mut bench = Bench::new();
        let path = reopen_taken(&mut bench);
        let before = std::fs::read(&path).unwrap();
        let mine = bench.window.state().session().document().clone();
        if is_away {
            bench.key(CONTROL, Key::Tab);
            assert_ne!(*bench.window.state().session().document(), mine);
        }
        bench.slow.store(false, Ordering::Relaxed);
        let said = if is_away {
            "«\u{a0}A (reprise)\u{a0}» n'a plus de fichier\u{a0}: son brouillon est gardé. «\u{a0}A\u{a0}» est déjà ouvert dans un \
             autre onglet."
        } else {
            "«\u{a0}A\u{a0}» est déjà ouvert dans un autre onglet. Ce travail-ci n'a plus de fichier\u{a0}: son brouillon est gardé."
        };
        bench.until("le message", |window| message(window).contains(said));
        let shown = if is_away { "A" } else { "A (reprise)" };
        assert_eq!(bench.shown(), shown);
        let copy = bench.folder.at("B.kyftopo");
        bench.plan(&[&copy]);
        bench.planned.wanted.lock().unwrap().clear();
        if is_away {
            for _ in 0..80 {
                if focused(&bench.window).as_deref() == Some(SAVE_AS) {
                    break;
                }
                bench.key(Modifiers::NONE, Key::Tab);
            }
            assert_eq!(focused(&bench.window).as_deref(), Some(SAVE_AS));
            bench.key(Modifiers::NONE, Key::Enter);
        } else {
            settle(&mut bench.window);
            bench.window.get_by_label(SAVE_AS).click();
        }
        bench.until("enregistrer", |window| named(window).contains(&"B".to_owned()));
        let wanted = bench.planned.wanted.lock().unwrap();
        assert!(matches!(&wanted[..], [Wanted::Place(None, name)] if name == "A (reprise).kyftopo"));
        drop(wanted);
        assert_eq!((read(&copy), std::fs::read(&path).unwrap()), (mine, before));
        assert_eq!(bench.shown(), if is_away { "A" } else { "B" });
        let mut names = bench.names();
        names.sort();
        assert_eq!(names, ["A", "B"]);
    }
}

/// Le message d'un onglet que l'on ferme s'en va avec lui : c'est « Rouvrir » qui se propose.
#[test]
fn fermer_un_onglet_sans_fichier_retire_son_message() {
    let mut bench = Bench::new();
    reopen_taken(&mut bench);
    bench.slow.store(false, Ordering::Relaxed);
    bench.until("le message", |window| {
        message(window).contains("n'a plus de fichier")
    });
    settle(&mut bench.window);
    assert!(shows(&bench.window, SAVE_AS));
    bench.key(CONTROL, Key::W);
    bench.until("fermer", |window| named(window) == ["A"]);
    bench.until("la suite", |window| {
        message(window).contains("(reprise)\u{a0}» fermé.")
    });
    settle(&mut bench.window);
    assert!(shows(&bench.window, "Rouvrir") && !shows(&bench.window, SAVE_AS));
    bench.window.get_by_label("Rouvrir").click();
    bench.until("rouvrir", |window| shown(window) == "A (reprise)");
}

/// Un onglet qui porte déjà une alerte fait taire « Enregistré à… » : les deux se contrediraient.
#[test]
fn une_alerte_fait_taire_l_etat_du_fichier() {
    let says_state = |window: &Window| {
        let bar = area(window, TITLE_BAR);
        let mut labels = window.query_all_by_role(Role::Label);
        labels.any(|node| bar.contains(node.rect().center()))
    };
    for is_locked in [false, true] {
        let mut bench = Bench::with(builder(Theme::Light, [1280.0, 800.0], 1.0), Sample::Empty);
        let path = bench.file("Protege.kyftopo", template(0));
        bench.folder.lock("Protege.kyftopo", is_locked);
        bench.open(&[&path]);
        settle(&mut bench.window);
        assert_eq!(says_state(&bench.window), !is_locked);
        bench.folder.lock("Protege.kyftopo", false);
    }
}

/// L'en-tête dit « Pas encore de fichier » en entier, brouillon gardé ou non : sa place ne change pas.
#[test]
fn l_en_tete_dit_en_entier_qu_il_n_y_a_pas_de_fichier() {
    let mut bench = Bench::with(builder(Theme::Light, [1280.0, 800.0], 1.0), Sample::Siege);
    bench.change();
    bench.until("le brouillon", |window| {
        window.state().tabs().shown().unwrap().keeping().has_copy()
    });
    settle(&mut bench.window);
    let bar = area(&bench.window, TITLE_BAR);
    let shapes = bench.window.output().shapes.iter();
    let mut texts = shapes.filter_map(|clipped| match &clipped.shape {
        egui::Shape::Text(text) if bar.contains(text.visual_bounding_rect().center()) => Some(text),
        _ => None,
    });
    let text = texts
        .find(|text| text.galley.text().starts_with("Pas encore"))
        .unwrap();
    assert_eq!(text.galley.text(), "Pas encore de fichier");
    assert!(!text.galley.elided);
}

/// Le brouillon se garde, puis une écriture échoue : rien ne bouge dans l'en-tête sous la souris. Ailleurs, l'onglet montre son mot.
#[test]
fn l_etat_du_fichier_ne_deplace_rien_sous_la_souris() {
    let places = |window: &Window| -> Vec<egui::Rect> {
        let bar = area(window, TITLE_BAR);
        let all = window.root().children_recursive();
        let all = all.filter(|node| {
            matches!(
                node.accesskit_node().role(),
                Role::Button | Role::Tab | Role::TextInput
            )
        });
        let all = all.map(|node| node.rect());
        all.filter(|place| bar.contains(place.center())).collect()
    };
    let mut moves = [0; 2];
    for width in [
        700.0, 820.0, 900.0, 1000.0, 1100.0, 1180.0, 1280.0, 1400.0, 1920.0,
    ] {
        for has_file in [false, true] {
            let mut bench = Bench::with(builder(Theme::Light, [width, 800.0], 1.0), Sample::Siege);
            if has_file {
                let path = bench.file("A.kyftopo", Sample::Siege.document());
                bench.open(&[&path]);
                bench.stuck.store(true, Ordering::Relaxed);
            }
            settle(&mut bench.window);
            let undo = bench.window.get_by_label("Annuler").rect().center();
            bench.window.hover_at(undo);
            bench.window.run();
            let before = places(&bench.window);
            bench.change();
            bench.until("l'état", |window| {
                let tab = window.state().tabs().shown().unwrap();
                if has_file {
                    matches!(state(window), State::Trouble(_))
                } else {
                    tab.keeping().has_copy()
                }
            });
            bench.window.hover_at(undo);
            settle(&mut bench.window);
            assert_eq!(places(&bench.window), before, "{width} {has_file}");
            bench.window.event(Event::PointerGone);
            settle(&mut bench.window);
            moves[usize::from(has_file)] += usize::from(places(&bench.window) != before);
        }
    }
    // Sans fichier, rien ne change de place, même sans la souris.
    assert!(moves[0] == 0 && moves[1] > 0, "{moves:?}");
}

/// Au doigt, il n'y a plus de souris sur la barre une fois levé : « Annuler » reste sous le second appui, et « + » n'y vient pas.
#[test]
fn un_second_appui_du_doigt_retrouve_annuler() {
    let mut moves = 0;
    for width in [790.0, 810.0, 1230.0] {
        let mut bench = Bench::with(builder(Theme::Light, [width, 800.0], 1.0), Sample::Siege);
        let path = bench.file("A.kyftopo", Sample::Siege.document());
        bench.open(&[&path]);
        bench.stuck.store(true, Ordering::Relaxed);
        settle(&mut bench.window);
        let undo = |window: &Window| window.get_by_label("Annuler").rect();
        let before = undo(&bench.window);
        bench.window.hover_at(before.center());
        bench.window.run();
        bench.change();
        bench.change();
        bench.until("l'échec", |window| matches!(state(window), State::Trouble(_)));
        let count = bench.window.state().tabs().all().len();
        for tap in 0..2 {
            for event in [
                button(PointerButton::Primary, before.center(), true),
                button(PointerButton::Primary, before.center(), false),
                Event::PointerGone,
            ] {
                bench.window.event(event);
                bench.window.step();
            }
            bench.window.run_steps(5);
            assert_eq!(undo(&bench.window), before, "{width} {tap}");
            assert_eq!(bench.window.state().tabs().all().len(), count, "{width} {tap}");
        }
        bench.window.run_steps(60);
        moves += usize::from(undo(&bench.window) != before);
    }
    assert!(moves > 0, "le mot d'alerte ne prend pas de place");
}

/// Critère 30.
#[test]
fn en_lecture_seule_rien_ne_change_et_chaque_geste_repond() {
    let mut bench = Bench::new();
    let path = bench.file("Protege.kyftopo", template(0));
    bench.folder.lock("Protege.kyftopo", true);
    bench.open(&[&path]);
    let before = std::fs::read(&path).unwrap();
    assert!(matches!(state(&bench.window), State::ReadOnly(_)));
    assert_eq!(tabs(&bench.window), ["Protege, onglet 1 sur 1, lecture seule"]);
    assert!(shows(&bench.window, "lecture seule"));
    assert!(shows(
        &bench.window,
        "Ce fichier est protégé contre les modifications."
    ));
    let document = bench.window.state().session().document().clone();
    let id = document.devices()[0].id.clone();
    let why = kyf_app::file_texts::read_only(Some(Lock::Attribute)).text;
    let answers = |bench: &mut Bench, act: &dyn Fn(&mut Window)| {
        bench.window.state_mut().session_mut().reveal(&id);
        settle(&mut bench.window);
        act(&mut bench.window);
        settle(&mut bench.window);
        assert_eq!(*bench.window.state().session().document(), document);
        // Le bandeau le dit déjà, avec son bouton : il ressort, sans second message.
        assert!(
            message(&bench.window).contains(&*why),
            "{}",
            message(&bench.window)
        );
        assert!(!shows(&bench.window, &why));
        assert_eq!(
            bench.window.query_all_by_label("Enregistrer une copie…").count(),
            1
        );
        // Il s'apaise avant l'essai suivant.
        bench.key(Modifiers::NONE, Key::Escape);
        bench.window.event(Event::PointerGone);
        wait(&mut bench.window, 12.0);
        assert!(!message(&bench.window).contains(&*why));
    };
    let name = document.devices()[0].name.clone();
    let click_it = |window: &mut Window| {
        let place = at(window, &name);
        click(window, place, Modifiers::NONE);
        window.run();
    };
    answers(&mut bench, &|window| {
        let from = at(window, &name);
        drag(window, from, from + vec2(60.0, 0.0));
        release(window, from + vec2(60.0, 0.0));
    });
    answers(&mut bench, &|window| {
        click_it(window);
        window.key_press(Key::Delete);
    });
    answers(&mut bench, &|window| {
        click_it(window);
        window.key_press(Key::ArrowRight);
    });
    answers(&mut bench, &|window| {
        window.event(Event::Cut);
        window.key_press_modifiers(CONTROL, Key::D);
    });
    answers(&mut bench, &|window| {
        window.key_press_modifiers(CONTROL, Key::S);
    });
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert!(std::fs::metadata(&path).unwrap().permissions().readonly());
    // Une copie, elle, se modifie.
    let copy = bench.folder.at("Copie.kyftopo");
    bench.plan(&[&copy]);
    bench.window.get_by_label("Enregistrer une copie…").click();
    bench.until("la copie", |window| state(window) == State::Saved);
    assert_eq!(bench.shown(), "Copie");
    bench.change();
    bench.folder.lock("Protege.kyftopo", false);
}

/// Un schéma de plusieurs pages s'ouvre sur la première, et se modifie. Ce qui est aussi sur une autre page y reste.
#[test]
fn un_schema_de_plusieurs_pages_se_modifie() {
    let pages = include_bytes!("../../../../testdata/format/format-1-pages.kyftopo");
    let mut bench = Bench::new();
    let path = bench.folder.at("Pages.kyftopo");
    std::fs::write(&path, pages).unwrap();
    bench.open(&[&path]);
    assert_eq!(state(&bench.window), State::Saved);
    let count = |bench: &Bench| {
        let session = bench.window.state().session();
        (
            session.sheet().devices().len(),
            session.document().devices().len(),
        )
    };
    let (shown, all) = count(&bench);
    assert!(shown == 3 && all > 3);
    bench.key(CONTROL, Key::A);
    bench.key(Modifiers::NONE, Key::Delete);
    bench.window.run();
    let said = message(&bench.window);
    assert!(said.contains("de cette page"), "{said}");
    let (left, rest) = count(&bench);
    assert!(left < shown && rest >= all - shown);
    bench.key(CONTROL, Key::Z);
    bench.window.run();
    assert_eq!(count(&bench), (shown, all));
}

#[test]
fn un_fichier_qui_ne_s_ouvre_pas_dit_pourquoi() {
    let mut bench = Bench::new();
    let good = bench.file("Bon.kyftopo", template(0));
    let (bad, worse) = (bench.folder.at("Abime.kyftopo"), bench.folder.at("Autre.kyftopo"));
    std::fs::write(&bad, b"rien d'un schema").unwrap();
    std::fs::write(&worse, []).unwrap();
    bench.plan(&[&bad]);
    bench.key(CONTROL, Key::O);
    bench.until("le refus", |window| window.query_by_label("Fermer").is_some());
    bench.window.run();
    assert!(shows(&bench.window, "Abime"), "le nom du fichier");
    // Aucun chemin entier : il porte le nom de l'utilisateur.
    let local = bench.folder.path.to_string_lossy().into_owned();
    assert!(!shows(&bench.window, &local));
    let button = focused(&bench.window);
    assert_eq!(button.as_deref(), Some("Choisir un autre fichier…"));
    // Rien d'autre ne répond derrière.
    let count = bench.names().len();
    bench.key(CONTROL, Key::N);
    assert_eq!(bench.names().len(), count);
    bench.key(Modifiers::NONE, Key::Escape);
    bench.window.run();
    assert!(bench.window.query_by_label("Fermer").is_none());
    // Plusieurs à la fois : les bons s'ouvrent, et un seul message dit le reste.
    bench.plan(&[&bad, &good, &worse]);
    bench.key(CONTROL, Key::O);
    bench.until("les refus", |window| window.query_by_label("Fermer").is_some());
    bench.window.run();
    assert_eq!(bench.names(), ["Bon"]);
    assert!(shows(&bench.window, "Abime") && shows(&bench.window, "Autre"));
    bench.key(Modifiers::NONE, Key::Enter);
    bench.window.run();
    assert!(bench.window.query_by_label("Fermer").is_none());
    // « a:b » désigne un contenu caché : il ne va même pas au disque.
    bench.asked.lock().unwrap().clear();
    let hidden = good.with_file_name("Bon.kyftopo:cache");
    bench.plan(&[&hidden]);
    bench.key(CONTROL, Key::O);
    bench.window.run();
    assert!(bench.window.query_by_label("Fermer").is_some());
    assert!(!bench.asked.lock().unwrap().contains(&"ouvrir"));
}

/// Critère 34, pour ce qui est de la fenêtre : un chemin est un chemin.
#[test]
fn le_lancement_ouvre_les_fichiers_donnes() {
    let mut bench = Bench::new();
    let odd = bench.file("--option.kyftopo", template(0));
    let spaced = bench.file("Mon reseau.kyftopo", template(1));
    bench.window.state_mut().launch(vec![odd, spaced]);
    bench.window.step();
    bench.until("ouvrir", |window| window.state().tabs().all().len() == 2);
    assert_eq!(bench.names(), ["--option", "Mon reseau"]);
}

/// Critère 21 : les touches des onglets, même dans un champ, et rien pendant un geste.
#[test]
fn les_touches_des_onglets() {
    let mut bench = Bench::new();
    let start = bench.window.state().tabs().shown().unwrap().work();
    // Un schéma vide suffit : le suivant attend que l'on touche à celui-ci.
    bench.key(CONTROL, Key::N);
    assert_eq!(bench.names().len(), 1);
    for count in 2..=3 {
        bench.start_from(template(0));
        bench.change();
        bench.key(CONTROL, Key::N);
        assert_eq!(bench.names().len(), count);
    }
    let works = |bench: &Bench| {
        let all = bench.window.state().tabs().all().iter();
        all.map(kyf_app::tabs::Tab::work).collect::<Vec<_>>()
    };
    let now = |bench: &Bench| bench.window.state().tabs().shown().unwrap().work();
    let all = works(&bench);
    assert_eq!((all[0], now(&bench)), (start, all[2]));
    bench.key(CONTROL, Key::Tab);
    assert_eq!(now(&bench), all[0]);
    bench.key(SHIFTED, Key::Tab);
    assert_eq!(now(&bench), all[2]);
    bench.key(SHIFTED, Key::PageUp);
    assert_eq!(works(&bench), [all[0], all[2], all[1]]);
    bench.key(SHIFTED, Key::PageDown);
    assert_eq!(works(&bench), all);
    // Dans la recherche aussi.
    bench.search();
    letters(&mut bench.window, "sw");
    assert_eq!(bench.window.state().searched(), "sw");
    bench.key(CONTROL, Key::W);
    bench.until("fermer", |window| window.state().tabs().all().len() == 2);
    assert_eq!(works(&bench), all[..2]);
    // Un geste tenu passe avant.
    bench.start_from(template(0));
    let first = bench.window.state().session().document().devices()[0].clone();
    bench.window.state_mut().session_mut().reveal(&first.id);
    settle(&mut bench.window);
    let from = at(&bench.window, &first.name);
    drag(&mut bench.window, from, from + vec2(40.0, 0.0));
    bench.key(CONTROL, Key::N);
    assert_eq!(works(&bench).len(), 2);
    release(&mut bench.window, from + vec2(40.0, 0.0));
    // Le dernier fermé mène à l'accueil, qui offre d'en rouvrir un.
    bench.key(CONTROL, Key::W);
    bench.until("fermer", |window| window.state().tabs().all().len() == 1);
    bench.key(CONTROL, Key::W);
    bench.until("l'accueil", |window| window.state().is_home());
    assert!(bench.names().is_empty());
    bench.window.run();
    bench.key(SHIFTED, Key::T);
    bench.until("rouvrir", |window| !window.state().is_home());
    assert_eq!(bench.names().len(), 1);
}

/// Critère 33.
#[test]
fn un_onglet_ferme_se_rouvre_avec_son_rang_et_ses_annulations() {
    let mut bench = Bench::new();
    let paths = ["A.kyftopo", "B.kyftopo", "C.kyftopo"].map(|name| bench.file(name, template(0)));
    for path in &paths {
        bench.open(&[path]);
    }
    let tab = bench.window.get_by_label("B, onglet 2 sur 3, enregistré");
    tab.click();
    bench.window.run();
    assert_eq!(bench.shown(), "B");
    let start = bench.window.state().session().document().clone();
    bench.change();
    let changed = bench.window.state().session().document().clone();
    bench.key(CONTROL, Key::W);
    // kyfTopo n'attend le disque qu'un moment : l'heure de l'essai ne doit pas aller plus vite que lui.
    let pace = Duration::from_millis(17);
    bench.until_at(pace, "fermer", |window| window.state().tabs().all().len() == 2);
    // L'onglet peut partir dès que la copie est gardée : le fichier suit.
    bench.until_at(pace, "écrire", |_| {
        let bytes = std::fs::read(&paths[1]).unwrap_or_default();
        kyf_app::files::open(&bytes).is_ok_and(|one| *one.session.document() == changed)
    });
    bench.key(SHIFTED, Key::T);
    bench.until("rouvrir", |window| window.state().tabs().all().len() == 3);
    assert_eq!(bench.names(), ["A", "B", "C"]);
    assert_eq!(bench.shown(), "B");
    bench.key(CONTROL, Key::Z);
    assert_eq!(*bench.window.state().session().document(), start);
}

/// Critère 35.
#[test]
fn une_ecriture_lente_ne_retient_pas_le_plan() {
    let mut bench = Bench::new();
    let path = bench.file("Lent.kyftopo", template(0));
    bench.open(&[&path]);
    bench.held.store(true, Ordering::Relaxed);
    bench.change();
    bench.key(CONTROL, Key::S);
    let first = bench.window.state().session().document().clone();
    for _ in 0..5 {
        bench.change();
        wait(&mut bench.window, 1.0);
    }
    let last = bench.window.state().session().document().clone();
    assert_ne!(first, last);
    assert!(!message(&bench.window).contains("est enregistré"));
    bench.held.store(false, Ordering::Relaxed);
    bench.key(CONTROL, Key::S);
    bench.until("tout écrire", |window| state(window) == State::Saved);
    assert_eq!(read(&path), last);
}

/// Critère 45 : la croix de la fenêtre, avec trois onglets modifiés dont un sans fichier.
#[test]
fn fermer_la_fenetre_garde_tout_sans_rien_demander() {
    use egui::ViewportCommand::{CancelClose, Close};
    let mut bench = Bench::new();
    let paths = ["A.kyftopo", "B.kyftopo"].map(|name| bench.file(name, template(0)));
    let mut wanted = Vec::new();
    for path in &paths {
        bench.open(&[path]);
        bench.change();
        wanted.push(bench.window.state().session().document().clone());
    }
    bench.key(CONTROL, Key::N);
    bench.start_from(template(1));
    bench.change();
    let time = |bench: &Bench| bench.window.ctx.input(|input| input.time);
    let since = time(&bench);
    close(&mut bench.window);
    if !sent(&bench.window, &CancelClose) {
        assert!(bench.window.state().tabs().is_ready_to_quit(Duration::ZERO));
    } else {
        let pace = Duration::from_millis(17);
        bench.until_at(pace, "se fermer", |window| sent(window, &Close));
    }
    assert!(bench.window.query_by_label("Rester").is_none());
    let took = time(&bench) - since;
    bench.window.state_mut().finish_files();
    let behind = paths
        .iter()
        .zip(&wanted)
        .filter(|(path, wanted)| read(path) != **wanted);
    let behind = behind.count();
    // Un travail est dans son fichier, ou dans un brouillon, jamais dans les deux.
    assert_eq!(bench.folder.kept().0, 1 + behind);
    // Au bout de deux secondes, kyfTopo n'attend plus un disque trop lent : le brouillon suffit.
    if behind > 0 {
        assert!(took >= 2.0, "un fichier en retard au bout de {took} s");
        return;
    }
    // Au lancement d'après, le schéma sans fichier est là.
    let disks = bench.folder.disks(&bench.lacks_bin);
    let app = App::with(Sample::Empty, "Carte d'essai".to_owned());
    let mut app = app.with_outside(Box::new(disks), Box::new(Planned::default()));
    app.launch(Vec::new());
    let next = open(builder(Theme::Light, [900.0, 700.0], 1.0), app);
    bench.window = next;
    bench.until("retrouver le schéma", |window| {
        !all_names(window).is_empty() && message(window).contains("Le voici, comme vous l'aviez laissé.")
    });
}

/// Le disque finit d'enregistrer après la fermeture : le brouillon, qui ne dit rien de plus que le fichier, s'en va quand même.
#[test]
fn un_enregistrement_fini_apres_la_fermeture_retire_son_brouillon() {
    use egui::ViewportCommand::Close;
    let mut bench = Bench::new();
    let path = bench.file("A.kyftopo", template(0));
    bench.open(&[&path]);
    let has_copy = |window: &Window| window.state().tabs().shown().unwrap().keeping().has_copy();
    // Le brouillon et le fichier répondent parfois à la même image : on recommence.
    while !has_copy(&bench.window) {
        bench.change();
        bench.until("le brouillon", |window| {
            has_copy(window) || state(window) == State::Saved
        });
    }
    let wanted = bench.window.state().session().document().clone();
    bench.held.store(true, Ordering::Relaxed);
    close(&mut bench.window);
    bench.until("se fermer", |window| sent(window, &Close));
    bench.window.state_mut().finish_files();
    assert_eq!(read(&path), wanted);
    assert_eq!(bench.folder.kept().0, 0);
}

/// Une question arrive pendant la fermeture : on reste. La croix, ensuite, ferme encore.
#[test]
fn une_fermeture_arretee_par_une_question_se_redemande() {
    use egui::ViewportCommand::{CancelClose, Close};
    let mut bench = Bench::new();
    let path = bench.file("A.kyftopo", template(0));
    bench.open(&[&path]);
    let copy = bench.folder.at("Copie.kyftopo");
    bench.held.store(true, Ordering::Relaxed);
    bench.bare.store(true, Ordering::Relaxed);
    bench.plan(&[&copy]);
    bench.key(SHIFTED, Key::S);
    let bare = Arc::clone(&bench.bare);
    bench.until("la demande", |_| !bare.load(Ordering::Relaxed));
    close(&mut bench.window);
    assert!(sent(&bench.window, &CancelClose));
    bench.held.store(false, Ordering::Relaxed);
    bench.asks("Enregistrer sans protection");
    bench.key(Modifiers::NONE, Key::Escape);
    // Rien ne se ferme tout seul après coup.
    for _ in 0..200 {
        bench.window.step();
        assert!(!sent(&bench.window, &Close));
    }
    assert_eq!(bench.names(), ["A"]);
    close(&mut bench.window);
    if sent(&bench.window, &CancelClose) {
        bench.until("se fermer", |window| sent(window, &Close));
    }
    assert!(!copy.exists());
}

/// Windows ne chiffrerait pas la copie d'un schéma chiffré : rien ne s'écrit sans un oui.
#[test]
fn une_copie_non_protegee_se_demande() {
    let mut bench = Bench::new();
    let path = bench.file("A.kyftopo", template(0));
    bench.open(&[&path]);
    let [copy, other] = ["Copie.kyftopo", "Ailleurs.kyftopo"].map(|name| bench.folder.at(name));
    let ask = |bench: &mut Bench| {
        bench.bare.store(true, Ordering::Relaxed);
        bench.plan(&[&copy]);
        bench.key(SHIFTED, Key::S);
        bench.asks("Enregistrer sans protection");
        assert_eq!(
            focused(&bench.window).as_deref(),
            Some("Choisir un autre dossier…")
        );
        assert!(!copy.exists());
    };
    ask(&mut bench);
    bench.key(Modifiers::NONE, Key::Escape);
    bench.window.run();
    assert!(
        bench
            .window
            .query_by_label("Enregistrer sans protection")
            .is_none()
    );
    assert_eq!(bench.names(), ["A"]);
    // Entrée ne lève jamais la protection : elle mène à un autre dossier.
    ask(&mut bench);
    bench.plan(&[&other]);
    bench.key(Modifiers::NONE, Key::Enter);
    bench.until("ailleurs", |window| shown(window) == "Ailleurs");
    assert!(!copy.exists());
    ask(&mut bench);
    bench.reads();
    bench.window.get_by_label("Enregistrer sans protection").click();
    bench.until("en clair", |window| shown(window) == "Copie");
    assert_eq!(read(&copy), template(0));
}

#[test]
fn si_rien_ne_se_garde_la_fermeture_le_demande_une_fois() {
    use egui::ViewportCommand::{CancelClose, Close};
    let mut bench = Bench::new();
    let path = bench.file("A.kyftopo", template(0));
    bench.open(&[&path]);
    bench.cut.store(true, Ordering::Relaxed);
    bench.change();
    close(&mut bench.window);
    assert!(sent(&bench.window, &CancelClose));
    bench.until("la question", |window| window.query_by_label("Rester").is_some());
    bench.window.run();
    assert_eq!(focused(&bench.window).as_deref(), Some("Rester"));
    bench.window.key_press(Key::Enter);
    bench.window.step();
    bench.window.run_steps(30);
    assert!(bench.window.query_by_label("Rester").is_none());
    assert_eq!(bench.names(), ["A"]);
    close(&mut bench.window);
    bench.until("la question", |window| window.query_by_label("Rester").is_some());
    bench.reads();
    bench.window.get_by_label("Fermer sans garder").click();
    bench.until("se fermer", |window| sent(window, &Close));
}

#[test]
fn un_disque_coupe_se_voit_et_revient_tout_seul() {
    let mut bench = Bench::new();
    let path = bench.file("A.kyftopo", template(0));
    bench.open(&[&path]);
    bench.cut.store(true, Ordering::Relaxed);
    bench.change();
    bench.key(CONTROL, Key::S);
    bench.window.run_steps(5);
    // Ni fichier ni brouillon : le bandeau le dit, sans prendre le clavier.
    let before = focused(&bench.window);
    wait(&mut bench.window, 11.0);
    assert_eq!(state(&bench.window), State::Unkept);
    assert!(shows(&bench.window, "Votre travail n'est gardé nulle part."));
    assert!(tabs(&bench.window)[0].ends_with("non gardé"));
    assert_eq!(focused(&bench.window), before);
    bench.cut.store(false, Ordering::Relaxed);
    bench.key(CONTROL, Key::S);
    bench.until("revenir", |window| state(window) == State::Saved);
    bench.window.run();
    assert!(!shows(&bench.window, "gardé nulle part"));
    assert_eq!(read(&path), *bench.window.state().session().document());
}

#[test]
fn la_souris_ferme_range_et_ouvre_le_menu() {
    let mut bench = Bench::new();
    let paths = ["A.kyftopo", "B.kyftopo", "C.kyftopo"].map(|name| bench.file(name, template(0)));
    for path in &paths {
        bench.open(&[path]);
    }
    let place = |bench: &Bench, name: &str| {
        let mut nodes = bench.window.root().children_recursive();
        let is_it =
            |label: Option<String>| label.is_some_and(|label| label.starts_with(&format!("{name}, onglet")));
        let node = nodes.find(|node| is_it(node.accesskit_node().label()));
        node.unwrap().rect().left_center() + vec2(20.0, 0.0)
    };
    let (from, to) = (place(&bench, "A"), place(&bench, "C") + vec2(70.0, 0.0));
    drag(&mut bench.window, from, to);
    release(&mut bench.window, to);
    bench.window.run();
    assert_eq!(bench.names(), ["B", "C", "A"]);
    let at = place(&bench, "C");
    for pressed in [true, false] {
        bench.window.event(Event::PointerMoved(at));
        bench.window.event(button(PointerButton::Middle, at, pressed));
        bench.window.step();
    }
    bench.until("fermer", |window| window.state().tabs().all().len() == 2);
    let at = place(&bench, "B");
    for pressed in [true, false] {
        bench.window.event(Event::PointerMoved(at));
        bench.window.event(button(PointerButton::Secondary, at, pressed));
        bench.window.step();
    }
    bench.window.run();
    bench.window.get_by_label("Ouvrir son dossier").click();
    bench.window.run();
    let revealed = bench.planned.revealed.lock().unwrap().clone();
    assert_eq!(revealed.len(), 1);
    assert_eq!(revealed[0].file_name(), paths[1].file_name());
    let cross = bench
        .window
        .get_by_label("Fermer «\u{a0}A\u{a0}»")
        .rect()
        .center();
    click(&mut bench.window, cross, Modifiers::NONE);
    bench.until("fermer", |window| window.state().tabs().all().len() == 1);
    assert_eq!(bench.names(), ["B"]);
}

/// Critère 32.
#[test]
fn la_rangee_tient_a_toutes_les_tailles() {
    for count in [1, 9, 30] {
        for size in [
            [470.0, 540.0],
            [620.0, 540.0],
            [980.0, 700.0],
            [1440.0, 900.0],
            [3440.0, 1440.0],
        ] {
            let mut window = build(builder(Theme::Light, size, 1.0), Sample::Siege);
            for _ in 1..count {
                start_model(&mut window, Sample::Template(Template::Lab));
            }
            for _ in 0..3 {
                window.key_press_modifiers(CONTROL, Key::Tab);
                window.step();
            }
            window.run();
            let all = window.state().tabs().all();
            assert_eq!(all.len(), count);
            let shown = window.state().tabs().shown().unwrap().work();
            let rank = window.state().tabs().rank(shown).unwrap();
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(size[0], 40.0));
            let nodes: Vec<_> = window.root().children_recursive().collect();
            let mut places: Vec<egui::Rect> = Vec::new();
            let mut is_seen = false;
            for node in &nodes {
                let own = node.accesskit_node();
                // Les pages, dans le pied, sont aussi des onglets.
                if own.role() != Role::Tab || node.rect().top() > size[1] / 2.0 {
                    continue;
                }
                let label = own.label().unwrap();
                is_seen |= label.contains(&format!("onglet {} sur {count},", rank + 1));
                assert!(
                    screen.expand(1.0).contains_rect(node.rect()),
                    "{size:?} {count} {label}"
                );
                places.push(node.rect());
            }
            assert!(is_seen, "{size:?} {count}");
            let extra: Vec<_> = nodes
                .iter()
                .filter(|node| {
                    let label = node.accesskit_node().label().unwrap_or_default();
                    label == "Nouveau schéma" || label.contains("autres fichiers ouverts")
                })
                .filter(|node| node.accesskit_node().role() == Role::Button)
                .map(|node| node.rect())
                .collect();
            // La liste des autres est là s'il en manque. Sans la place de son bouton, « Nouveau schéma » est dans le menu de kyfTopo.
            let has_list = places.len() < count;
            let has_plus = extra.len() > usize::from(has_list);
            assert!(has_plus || size[0] < 620.0, "{size:?} {count}");
            let expected = usize::from(has_list) + usize::from(has_plus);
            assert_eq!(extra.len(), expected, "{size:?} {count}");
            places.extend(extra);
            drop(nodes);
            if !has_plus {
                in_header(&mut window, "Nouveau schéma", "Nouveau schéma");
                window.get_by_role_and_label(Role::MenuItem, "Nouveau schéma");
                window.key_press(Key::Escape);
                window.run();
            }
            for (rank, one) in places.iter().enumerate() {
                assert!(screen.expand(1.0).contains_rect(*one), "{size:?} {count} {one:?}");
                for two in &places[rank + 1..] {
                    assert!(
                        !one.shrink(0.6).intersects(two.shrink(0.6)),
                        "{size:?} {count} {one:?} {two:?}"
                    );
                }
            }
        }
    }
}

/// Une fois tout écrit, la fenêtre dort.
#[test]
fn rien_ne_se_redessine_sans_raison() {
    let mut bench = Bench::new();
    let path = bench.file("A.kyftopo", template(0));
    bench.open(&[&path]);
    bench.change();
    bench.key(CONTROL, Key::S);
    bench.until("enregistrer", |window| state(window) == State::Saved);
    wait(&mut bench.window, 15.0);
    let delay = bench.window.output().viewport_output[&egui::ViewportId::ROOT].repaint_delay;
    assert!(delay >= Duration::from_secs(1), "{delay:?}");
    // Le disque muet n'y change rien.
    bench.held.store(true, Ordering::Relaxed);
    bench.change();
    wait(&mut bench.window, 15.0);
    let delay = bench.window.output().viewport_output[&egui::ViewportId::ROOT].repaint_delay;
    assert!(delay >= Duration::from_millis(400), "{delay:?}");
    bench.held.store(false, Ordering::Relaxed);
}

/// Un autre lancement de kyfTopo. Vrai si la fenêtre ouverte s'est chargée de ces fichiers.
fn relaunch(folders: &Folders, paths: &[&Path]) -> bool {
    let paths: Vec<_> = paths.iter().map(|path| path.to_path_buf()).collect();
    Calls::start(Some(folders.clone()), &paths).is_none()
}

/// Confie ces fichiers à la fenêtre ouverte. Un lancement n'attend que trois vraies secondes : sur un poste chargé à bloc, il renonce
/// parfois et ouvrirait sa fenêtre ; on relance alors, comme l'utilisateur.
#[track_caller]
fn hand(folders: &Folders, paths: &[&Path]) {
    let start = Instant::now();
    while !relaunch(folders, paths) {
        assert!(start.elapsed() < PATIENCE, "personne n'écoute");
    }
}

/// Une fenêtre qui écoute, comme au vrai lancement.
fn listening() -> Bench {
    let mut bench = Bench::new();
    let calls = Calls::start(Some(bench.folder.folders()), &[]).unwrap();
    let ctx = bench.window.ctx.clone();
    bench.window.state_mut().set_calls(calls, &ctx);
    bench
}

fn comes(bench: &mut Bench) -> bool {
    let ctx = bench.window.ctx.clone();
    bench.window.state_mut().comes(&ctx)
}

/// L'autre lancement s'arrête dès que son message est pris, un instant avant que la fenêtre le reçoive.
#[track_caller]
fn called(bench: &mut Bench) {
    let start = Instant::now();
    while !comes(bench) {
        assert!(start.elapsed() < PATIENCE, "aucun appel");
        std::thread::sleep(Duration::from_millis(1));
        bench.window.step();
    }
    assert!(!comes(bench), "une seule fois");
}

#[test]
fn un_second_lancement_ouvre_ses_fichiers_dans_la_meme_fenetre() {
    let mut bench = listening();
    let folders = bench.folder.folders();
    let [one, two] = ["A.kyftopo", "B.kyftopo"].map(|name| bench.file(name, template(0)));
    assert!(!comes(&mut bench));
    hand(&folders, &[&one, &two]);
    bench.until("ouvrir", |window| window.state().tabs().all().len() == 2);
    assert_eq!(bench.names(), ["A", "B"]);
    called(&mut bench);
    // Déjà ouvert : ramené à son onglet.
    hand(&folders, &[&one]);
    bench.until("revenir", |window| shown(window) == "A");
    assert_eq!(bench.names().len(), 2);
    called(&mut bench);
    // Sans fichier : elle passe devant, et rien d'autre.
    hand(&folders, &[]);
    called(&mut bench);
    assert_eq!(bench.names().len(), 2);
}

/// Un appel demande une fois le premier plan ; si Windows refuse, la fenêtre se signale une fois dans la barre des tâches.
#[test]
fn passer_devant_se_demande_une_fois_par_appel() {
    use egui::{UserAttentionType::Informational, ViewportCommand::RequestUserAttention};
    for is_let in [true, false] {
        let mut bench = listening();
        let folders = bench.folder.folders();
        bench.planned.lets_front.store(is_let, Ordering::Relaxed);
        hand(&folders, &[]);
        let frame = eframe::Frame::_new_kittest();
        let mut blinks = 0;
        let mut turn = |bench: &mut Bench| {
            std::thread::sleep(Duration::from_millis(1));
            let ctx = bench.window.ctx.clone();
            bench.window.state_mut().come(&ctx, &frame);
            bench.window.step();
            blinks += u32::from(sent(&bench.window, &RequestUserAttention(Informational)));
        };
        let start = Instant::now();
        while bench.planned.fronts.load(Ordering::Relaxed) == 0 {
            assert!(start.elapsed() < PATIENCE, "aucun appel");
            turn(&mut bench);
        }
        for _ in 0..60 {
            turn(&mut bench);
        }
        assert_eq!(bench.planned.fronts.load(Ordering::Relaxed), 1);
        assert_eq!(blinks, u32::from(!is_let));
    }
}

/// Une fenêtre réduite se rouvre avant de passer devant ; une fenêtre qui l'est déjà ne demande rien.
#[test]
fn une_fenetre_reduite_se_rouvre_une_fois() {
    let mut bench = listening();
    let folders = bench.folder.folders();
    let small = |bench: &mut Bench, small, focused| {
        let input = bench.window.input_mut();
        let info = input.viewports.entry(egui::ViewportId::ROOT).or_default();
        (info.minimized, info.focused) = (Some(small), Some(focused));
    };
    let rise = egui::ViewportCommand::Minimized(false);
    small(&mut bench, true, false);
    hand(&folders, &[]);
    let start = Instant::now();
    while !sent(&bench.window, &rise) {
        assert!(start.elapsed() < PATIENCE, "aucun appel");
        assert!(!comes(&mut bench));
        std::thread::sleep(Duration::from_millis(1));
        bench.window.step();
    }
    // Toujours réduite : on ne le redemande pas.
    assert!(!comes(&mut bench));
    bench.window.step();
    assert!(!sent(&bench.window, &rise));
    small(&mut bench, false, false);
    bench.window.step();
    assert!(comes(&mut bench));
    small(&mut bench, false, true);
    let two = bench.file("B.kyftopo", template(0));
    hand(&folders, &[&two]);
    bench.until("ouvrir", |window| shown(window) == "B");
    assert!(!comes(&mut bench));
}

#[test]
fn un_fichier_confie_attend_la_fin_d_une_question() {
    let mut bench = listening();
    let folders = bench.folder.folders();
    let path = bench.file("A.kyftopo", template(0));
    let odd = bench.folder.at("Abime.kyftopo");
    std::fs::write(&odd, "rien").unwrap();
    hand(&folders, &[&odd]);
    bench.asks("Choisir un autre fichier…");
    hand(&folders, &[&path]);
    wait(&mut bench.window, 1.0);
    assert_ne!(bench.names(), ["A"]);
    called(&mut bench);
    bench.key(Modifiers::NONE, Key::Escape);
    bench.until("ouvrir", |window| shown(window) == "A");
}

/// Un double clic pendant que la fenêtre se ferme : le programme lancé s'arrête en comptant sur elle, alors elle reste.
#[test]
fn un_lancement_pendant_la_fermeture_retient_la_fenetre() {
    use egui::ViewportCommand::{CancelClose, Close};
    let mut bench = listening();
    let folders = bench.folder.folders();
    let [one, two] = ["A.kyftopo", "B.kyftopo"].map(|name| bench.file(name, template(0)));
    bench.open(&[&one]);
    bench.held.store(true, Ordering::Relaxed);
    bench.change();
    close(&mut bench.window);
    assert!(sent(&bench.window, &CancelClose));
    hand(&folders, &[&two]);
    bench.held.store(false, Ordering::Relaxed);
    bench.until("ouvrir", |window| {
        assert!(!sent(window, &Close));
        shown(window) == "B"
    });
    assert_eq!(bench.names(), ["A", "B"]);
    called(&mut bench);
    // Elle écoute encore.
    hand(&folders, &[&one]);
    bench.until("revenir", |window| shown(window) == "A");
    // Cette fois, plus personne ne compte sur elle : elle se ferme, et rend sa place.
    close(&mut bench.window);
    if sent(&bench.window, &CancelClose) {
        bench.until("se fermer", |window| sent(window, &Close));
    }
    assert!(!relaunch(&folders, &[]));
}

/// 2 000 équipements enregistrés pendant que l'on déplace le plan : la plus longue image.
#[test]
#[ignore = "ne contrôle rien : une mesure, à lancer seule et en release"]
fn mesurer_l_enregistrement() {
    let mut bench = Bench::with(
        builder(Theme::Light, [1280.0, 800.0], 1.0),
        Sample::Generated(2000),
    );
    let path = bench.folder.at("Grand.kyftopo");
    bench.save_as(&path);
    settle(&mut bench.window);
    for (what, changes, saves) in [
        ("se déplacer", false, false),
        ("modifier", true, false),
        ("modifier et enregistrer", true, true),
    ] {
        bench.held.store(changes && !saves, Ordering::Relaxed);
        let mut times = Vec::new();
        for rank in 0..400 {
            let way = if rank % 40 < 20 { 2.0 } else { -2.0 };
            bench.window.state_mut().session_mut().pan_by(way, 0.0);
            if changes && rank % 50 == 10 {
                change(&mut bench.window);
            }
            if saves && rank % 50 == 10 {
                // Une seule image pour les deux événements : `key_press` en ferait une pour chacun.
                let input = bench.window.input_mut();
                for pressed in [true, false] {
                    input.events.push(Event::Key {
                        key: Key::S,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers: CONTROL,
                    });
                }
            }
            let start = Instant::now();
            bench.window.step();
            times.push((start.elapsed().as_secs_f64() * 1e3, rank % 50));
        }
        times.sort_by(|one, two| one.0.total_cmp(&two.0));
        println!(
            "{what} : médiane {:.2} ms, 95 % {:.2} ms, au plus {:.2?}",
            times[200].0,
            times[380].0,
            &times[394..]
        );
    }
}

/// Changer d'onglet avec la vraie carte : le calcul de l'image, puis sa peinture. La première peinture porte tout le plan ; les
/// suivantes disent ce que coûte la relecture de l'image, que la vraie fenêtre ne fait pas.
#[test]
#[ignore = "ne contrôle rien : une mesure, à lancer seule et en release"]
fn mesurer_la_peinture_d_un_onglet() {
    let mut bench = Bench::with(builder(Theme::Light, [1280.0, 800.0], 1.0).wgpu(), Sample::Empty);
    let document = Sample::Generated(2000).document();
    let paths = ["A.kyftopo", "B.kyftopo"].map(|name| bench.file(name, document.clone()));
    bench.open(&[&paths[0], &paths[1]]);
    let (mut firsts, mut others) = (Vec::new(), Vec::new());
    for _ in 0..30 {
        bench.window.key_press_modifiers(CONTROL, Key::Tab);
        for rank in 0..6 {
            let start = Instant::now();
            bench.window.step();
            let step = start.elapsed().as_secs_f64() * 1e3;
            let start = Instant::now();
            bench.window.render().unwrap();
            let paint = start.elapsed().as_secs_f64() * 1e3;
            if rank < 2 { &mut firsts } else { &mut others }.push((step, paint));
        }
    }
    for (what, times) in [("juste après", firsts), ("ensuite", others)] {
        let sort = |pick: fn(&(f64, f64)) -> f64| {
            let mut all: Vec<_> = times.iter().map(pick).collect();
            all.sort_by(f64::total_cmp);
            (all[all.len() / 2], all[all.len() - 1])
        };
        let (step, paint) = (sort(|time| time.0), sort(|time| time.1));
        println!(
            "{what} : calcul {:.1} ms ({:.1} au plus), peinture et relecture {:.1} ms ({:.1} au plus)",
            step.0, step.1, paint.0, paint.1
        );
    }
}

/// Où passe le temps d'une modification, image par image.
#[test]
#[ignore = "ne contrôle rien : une mesure, à lancer seule et en release"]
fn mesurer_une_modification() {
    let mut bench = Bench::with(
        builder(Theme::Light, [1280.0, 800.0], 1.0),
        Sample::Generated(2000),
    );
    settle(&mut bench.window);
    for _ in 0..6 {
        for what in ["modifier", "annuler"] {
            let start = Instant::now();
            let session = bench.window.state_mut().session_mut();
            if what == "modifier" {
                let objects = vec![session.document().devices()[0].id.clone()];
                let by = Position { x: 20.0, y: 0.0 };
                session.play(&Command::Move { objects, by }).unwrap().unwrap();
            } else {
                let _ = session.undo();
            }
            let command = start.elapsed().as_secs_f64() * 1e3;
            let mut images = Vec::new();
            for _ in 0..200 {
                let start = Instant::now();
                bench.window.step();
                images.push(start.elapsed().as_secs_f64() * 1e3);
                std::thread::sleep(Duration::from_millis(1));
            }
            let mut order: Vec<_> = (0..images.len()).collect();
            order.sort_by(|one, two| images[*two].total_cmp(&images[*one]));
            let worst: Vec<_> = order[..5]
                .iter()
                .map(|at| format!("{at}:{:.1}", images[*at]))
                .collect();
            println!(
                "{what} : commande {command:.2} ms, médiane {:.1}, pires {worst:?}",
                images[order[100]]
            );
        }
    }
}

/// Deux schémas de 2 000 équipements : chaque geste de fichier, la plus longue image, et le temps jusqu'à le voir.
#[test]
#[ignore = "ne contrôle rien : une mesure, à lancer seule et en release"]
fn mesurer_les_gestes_de_fichier() {
    let mut bench = Bench::new();
    let document = Sample::Generated(2000).document();
    let paths = ["A.kyftopo", "B.kyftopo"].map(|name| bench.file(name, document.clone()));
    let mut lines: std::collections::BTreeMap<&str, Vec<(f64, f64, usize)>> = Default::default();
    // Les images d'un geste, une par une, jusqu'à ce qu'il soit fini ; puis dix de plus.
    let mut watch = |bench: &mut Bench, what, (modifiers, key), done: &dyn Fn(&Window) -> bool| {
        for pressed in [true, false] {
            bench.window.input_mut().events.push(Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            });
        }
        let start = Instant::now();
        let (mut longest, mut late, mut seen, mut after) = (0.0_f64, 0, None, 0);
        while after < 10 {
            let image = Instant::now();
            bench.window.step();
            let time = image.elapsed().as_secs_f64() * 1e3;
            longest = longest.max(time);
            late += usize::from(time > 16.0);
            if done(&bench.window) {
                seen.get_or_insert(start.elapsed().as_secs_f64() * 1e3);
                after += 1;
            }
            assert!(start.elapsed() < PATIENCE, "{what}");
            std::thread::sleep(Duration::from_millis(1));
        }
        lines
            .entry(what)
            .or_default()
            .push((longest, seen.unwrap(), late));
        settle(&mut bench.window);
    };
    let settled = |window: &Window| window.state().is_settled();
    for _ in 0..8 {
        for (path, name) in paths.iter().zip(["A", "B"]) {
            bench.plan(&[path]);
            watch(&mut bench, "1 ouvrir", (CONTROL, Key::O), &|window| {
                shown(window) == name && settled(window)
            });
        }
        for name in ["A", "B", "A", "B"] {
            watch(&mut bench, "2 changer d'onglet", (CONTROL, Key::Tab), &|window| {
                shown(window) == name && settled(window)
            });
        }
        change(&mut bench.window);
        watch(
            &mut bench,
            "3 modifier et enregistrer",
            (CONTROL, Key::S),
            &|window| state(window) == State::Saved,
        );
        change(&mut bench.window);
        watch(&mut bench, "4 annuler", (CONTROL, Key::Z), &settled);
        let copy = bench.folder.at("Copie.kyftopo");
        let _ = std::fs::remove_file(&copy);
        bench.plan(&[&copy]);
        watch(&mut bench, "5 enregistrer sous", (SHIFTED, Key::S), &|window| {
            shown(window) == "Copie" && state(window) == State::Saved
        });
        watch(&mut bench, "6 fermer un onglet", (CONTROL, Key::W), &|window| {
            window.state().tabs().all().len() == 1
        });
        watch(
            &mut bench,
            "7 rouvrir le dernier fermé",
            (SHIFTED, Key::T),
            &|window| window.state().tabs().all().len() == 2 && settled(window),
        );
        for left in [1, 0] {
            watch(&mut bench, "8 tout fermer", (CONTROL, Key::W), &|window| {
                let tabs = window.state().tabs().all();
                tabs.len() == 1 && (left == 1 || shown(window).starts_with("Nouveau"))
            });
        }
    }
    for (what, mut times) in lines {
        let longest = times.iter().map(|time| time.0).fold(0.0, f64::max);
        let late: usize = times.iter().map(|time| time.2).sum();
        times.sort_by(|one, two| one.1.total_cmp(&two.1));
        let (_, middle, _) = times[times.len() / 2];
        println!(
            "{what} : plus longue image {longest:.1} ms, {late} au-dessus de 16 ms ; fini en {middle:.0} ms (médiane), {:.0} ms au plus",
            times[times.len() - 1].1
        );
    }
}

/// Les graines d'un essai au hasard. `KYFTOPO_GRAINES=50-80` en essaie d'autres.
fn seeds(few: u64) -> std::ops::RangeInclusive<u64> {
    let given = std::env::var("KYFTOPO_GRAINES").unwrap_or_default();
    let given = given
        .split_once('-')
        .and_then(|(from, to)| Some((from.parse().ok()?, to.parse().ok()?)));
    given.map_or(1..=few, |(from, to)| from..=to)
}

/// Des gestes, des touches et un disque capricieux, mêlés au hasard : à la fin, chaque fichier est ce que l'on voit, et le travail d'un
/// onglet sans fichier est dans son brouillon.
#[test]
fn au_hasard_rien_ne_se_perd() {
    for seed in seeds(6) {
        eprintln!("graine {seed}");
        let mut bench = Bench::new();
        let paths = ["A.kyftopo", "B.kyftopo", "C.kyftopo"].map(|name| bench.file(name, template(0)));
        bench.open(&[&paths[0], &paths[1], &paths[2]]);
        let mut state_of = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let mut pick = |most: u64| {
            state_of ^= state_of << 13;
            state_of ^= state_of >> 7;
            state_of ^= state_of << 17;
            state_of % most
        };
        for _ in 0..160 {
            match pick(16) {
                0..=3 if !bench.window.state().session().document().devices().is_empty() => bench.change(),
                4 => bench.key(CONTROL, Key::Z),
                5 => bench.key(CONTROL, Key::S),
                6 => bench.key(CONTROL, Key::Tab),
                7 => bench.key(CONTROL, Key::W),
                8 => bench.key(SHIFTED, Key::T),
                9 => bench.held.store(pick(2) == 0, Ordering::Relaxed),
                10 => bench.cut.store(pick(4) == 0, Ordering::Relaxed),
                11 => {
                    let path = &paths[pick(3) as usize];
                    bench.plan(&[path]);
                    bench.key(CONTROL, Key::O);
                }
                12 => {
                    let from = pos2(300.0 + pick(200) as f32, 300.0 + pick(100) as f32);
                    drag(&mut bench.window, from, from + vec2(40.0, 20.0));
                    wait(&mut bench.window, pick(3) as f32);
                    release(&mut bench.window, from + vec2(40.0, 20.0));
                }
                13 => letters(&mut bench.window, "a"),
                14 => bench.key(Modifiers::NONE, Key::Escape),
                _ => wait(&mut bench.window, pick(4) as f32),
            }
            std::thread::sleep(Duration::from_micros(300));
        }
        bench.held.store(false, Ordering::Relaxed);
        bench.cut.store(false, Ordering::Relaxed);
        // Ce qui s'ouvre ou se ferme encore arrive d'abord : ensuite, l'onglet que l'on enregistre reste celui que l'on voit.
        bench.until("rien en route", |window| {
            let tabs = window.state().tabs();
            tabs.is_opening() == 0 && !tabs.all().iter().any(|tab| tab.keeping().is_closing())
        });
        for _ in 0..4 {
            bench.key(Modifiers::NONE, Key::Escape);
        }
        for _ in 0..bench.names().len() {
            bench.key(CONTROL, Key::Tab);
            let file = |window: &Window| {
                let tab = window.state().tabs().shown();
                tab.and_then(|tab| tab.keeping().path().map(Path::to_owned))
            };
            let Some(path) = file(&bench.window) else {
                continue;
            };
            bench.key(CONTROL, Key::S);
            // Un onglet fermé sans écrire, puis rouvert après que son fichier a changé dans un autre : à départager.
            let asks = |window: &Window| window.query_by_label(MINE).is_some();
            bench.until("tout écrire", |window| {
                state(window) == State::Saved || asks(window) || file(window).is_none()
            });
            if file(&bench.window).is_none() {
                // Fermé sans écrire, puis rouvert alors qu'un autre onglet a ce fichier. Le disque ne le dit parfois que maintenant : il
                // le laisse à l'autre, et seulement alors.
                let mut tabs = bench.window.state().tabs().all().iter();
                let is_taken = tabs.any(|tab| tab.keeping().path() == Some(&path));
                assert!(is_taken, "graine {seed} : un onglet a perdu son fichier");
                continue;
            }
            if asks(&bench.window) {
                bench.reads();
                bench.window.get_by_label(MINE).click();
                bench.until("garder la mienne", |window| state(window) == State::Saved);
            }
        }
        for tab in bench.window.state().tabs().all() {
            let Some(path) = tab.keeping().path() else {
                continue;
            };
            let now = Duration::from_secs_f64(bench.window.ctx.input(|input| input.time));
            let is_written = read(path) == *tab.session().document();
            assert!(is_written, "graine {seed} : {}, {:?}", tab.name(), tab.state(now));
        }
        let drafts = bench.folder.folders().recovery;
        bench.until("chaque travail sans fichier dans un brouillon", |window| {
            let tabs = window.state().tabs().all().iter();
            let mut bare = tabs.filter(|tab| tab.keeping().path().is_none() && !tab.is_blank());
            let kept = kept_in(&drafts);
            bare.all(|tab| kept.contains(tab.session().document()))
        });
    }
}

/// Un arrêt brutal n'importe quand, et parfois un second pendant la question : chaque travail est dans son fichier ou revient.
#[test]
fn un_arret_au_hasard_ne_perd_rien() {
    for seed in seeds(2) {
        eprintln!("graine {seed}");
        let mut bench = Bench::new();
        let paths = ["A.kyftopo", "B.kyftopo", "C.kyftopo"].map(|name| bench.file(name, template(0)));
        bench.open(&[&paths[0], &paths[1], &paths[2]]);
        let mut state_of = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let mut pick = |most: u64| {
            state_of ^= state_of << 13;
            state_of ^= state_of >> 7;
            state_of ^= state_of << 17;
            state_of % most
        };
        for _ in 0..60 {
            match pick(10) {
                0..=3 if !bench.window.state().session().document().devices().is_empty() => bench.change(),
                4 => bench.key(CONTROL, Key::Z),
                5 => bench.key(CONTROL, Key::S),
                6 => bench.key(CONTROL, Key::Tab),
                7 => bench.stuck.store(pick(3) != 0, Ordering::Relaxed),
                8 if bench.names().len() < 6 => bench.start_from(template(pick(3) as usize)),
                _ => wait(&mut bench.window, pick(4) as f32),
            }
            std::thread::sleep(Duration::from_micros(300));
        }
        bench.key(Modifiers::NONE, Key::Escape);
        // Le temps que les brouillons partent, comme si l'on s'arrêtait un instant.
        wait(&mut bench.window, 4.0);
        bench.until("les brouillons", |window| {
            let now = Duration::from_secs_f64(window.ctx.input(|input| input.time));
            let mut tabs = window.state().tabs().all().iter();
            tabs.all(|tab| {
                let session = tab.session();
                !session.can_undo()
                    || tab.keeping().unkept_since().is_none()
                    || tab.state(now) == State::Saved
            })
        });
        let tabs = bench.window.state().tabs().all().iter();
        let works: Vec<(String, Document)> = tabs
            .filter(|tab| tab.session().can_undo())
            .map(|tab| (tab.name(), tab.session().document().clone()))
            .collect();
        bench.crash(Vec::new());
        if pick(2) == 0 {
            wait(&mut bench.window, 3.0);
            bench.crash(Vec::new());
        }
        // Entrée répond à la question, s'il y en a une ; un schéma sans fichier revient seul.
        let missing = |bench: &Bench| {
            let open = bench.window.state().tabs().all();
            let is_back = |work: &Document| open.iter().any(|tab| tab.session().document() == work);
            let is_kept = |work: &Document| paths.iter().any(|path| read(path) == *work);
            let lost = works.iter().find(|(_, work)| !is_back(work) && !is_kept(work));
            lost.map(|(name, _)| name.clone())
        };
        // Dix secondes de fenêtre, et plus si le disque n'a pas encore tout rendu.
        let start = Instant::now();
        let mut turns = 0;
        while turns < 40 || missing(&bench).is_some() && start.elapsed() < PATIENCE {
            turns += 1;
            wait(&mut bench.window, 0.25);
            std::thread::sleep(Duration::from_millis(5));
            let asks = ["Reprendre", "Continuer"];
            if asks
                .iter()
                .any(|label| bench.window.query_by_label(label).is_some())
            {
                bench.key(Modifiers::NONE, Key::Enter);
            }
        }
        assert_eq!(missing(&bench), None, "graine {seed} : {:?}", bench.names());
    }
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::sync::PoisonError;

    fn three(bench: &mut Bench) {
        let paths = [
            "Agence Est.kyftopo",
            "Reseau du siege.kyftopo",
            "Lab de TP.kyftopo",
        ]
        .map(|name| bench.file(name, Sample::Siege.document()));
        for path in &paths {
            bench.open(&[path]);
        }
        bench.key(SHIFTED, Key::Tab);
        settle(&mut bench.window);
    }

    fn unkept(bench: &mut Bench) {
        three(bench);
        bench.cut.store(true, Ordering::Relaxed);
        bench.change();
        bench.key(CONTROL, Key::S);
        wait(&mut bench.window, 12.0);
    }

    fn several(bench: &mut Bench) -> [PathBuf; 3] {
        [
            ("Reseau du siege.kyftopo", Sample::Siege.document()),
            ("Salle serveurs.kyftopo", template(4)),
            ("Etage type.kyftopo", template(1)),
        ]
        .map(|(name, document)| bench.file(name, document))
    }

    fn conflict(bench: &mut Bench) {
        three(bench);
        let path = bench.folder.at("Reseau du siege.kyftopo");
        let other = bench.file("autre.kyftopo", template(1));
        once_free(|| std::fs::copy(&other, &path));
        bench.change();
        bench.key(CONTROL, Key::S);
        bench.until("le conflit", |window| window.query_by_label(MINE).is_some());
    }

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_garder() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        type Act = fn(&mut Bench);
        let scenes: [(&str, Act); 29] = [
            ("29-pas-montre", |bench| {
                let path = bench.folder.at("Reseau.kyftopo");
                let network = include_bytes!("../../../../testdata/format/format-1-reseau-a-venir.kyftopo");
                std::fs::write(&path, network).unwrap();
                bench.open(&[&path]);
                bench.until("la phrase", |window| message(window).contains("Ils sont gardés."));
            }),
            ("01-onglets", three),
            ("02-enregistre", |bench| {
                three(bench);
                bench.change();
                bench.key(CONTROL, Key::S);
                bench.until("enregistrer", |window| message(window).contains("est enregistré"));
            }),
            ("03-lecture-seule", |bench| {
                three(bench);
                let path = bench.file("Protege.kyftopo", Sample::Siege.document());
                bench.folder.lock("Protege.kyftopo", true);
                bench.open(&[&path]);
                bench.folder.lock("Protege.kyftopo", false);
                bench.window.key_press_modifiers(CONTROL, Key::S);
            }),
            ("04-non-garde", unkept),
            ("28-legende-sans-hauteur", |bench| {
                unkept(bench);
                crate::legend::open_legend(&mut bench.window);
                bench.window.get_by_label("Ajouter").click();
                bench.window.run();
            }),
            ("05-fermer", |bench| {
                unkept(bench);
                close(&mut bench.window);
                wait(&mut bench.window, 5.0);
            }),
            ("06-conflit", conflict),
            ("07-conflit-plus-tard", |bench| {
                conflict(bench);
                bench.key(Modifiers::NONE, Key::Escape);
            }),
            ("08-remplacer", |bench| {
                three(bench);
                let bare = bench.folder.at("Agence Ouest");
                bench.file("Agence Ouest.kyftopo", template(1));
                bench.plan(&[&bare]);
                bench.key(SHIFTED, Key::S);
                bench.until("la question", |window| {
                    window.query_by_label("Choisir un autre nom…").is_some()
                });
            }),
            ("09-refus", |bench| {
                let bad = bench.folder.at("Abime.kyftopo");
                std::fs::write(&bad, b"rien d'un schema").unwrap();
                bench.plan(&[&bad]);
                bench.key(CONTROL, Key::O);
                bench.until("le refus", |window| window.query_by_label("Fermer").is_some());
            }),
            ("10-menu-fichier", |bench| {
                three(bench);
                bench.window.get_by_label("Menu de kyfTopo").click();
            }),
            ("11-modeles", |bench| {
                three(bench);
                bench.go_home();
                bench.window.run();
                bench.window.get_by_label("Menu de kyfTopo").click();
            }),
            ("12-beaucoup-d-onglets", |bench| {
                for name in [
                    "Agence Est",
                    "Agence Ouest",
                    "Baie du 2e",
                    "Coeur",
                    "Datacenter",
                    "Etage 1",
                    "Etage 2",
                    "Lab",
                ] {
                    let path = bench.file(&format!("{name}.kyftopo"), Sample::Siege.document());
                    bench.open(&[&path]);
                }
                let nodes = bench.window.root().children_recursive();
                let mut nodes = nodes.filter(|node| node.accesskit_node().role() == Role::Button);
                let label = |node: &egui_kittest::Node<'_>| node.accesskit_node().label().unwrap_or_default();
                if let Some(list) = nodes.find(|node| label(node).contains("autres fichiers ouverts")) {
                    list.click();
                }
            }),
            ("13-deposer", |bench| {
                three(bench);
                let file = egui::HoveredFile::default();
                bench.window.input_mut().hovered_files.push(file);
                bench.window.step();
            }),
            ("15-reprendre-un", |bench| {
                let path = bench.file("Reseau du siege.kyftopo", Sample::Siege.document());
                bench.stopped(&[path]);
                bench.asks("Reprendre");
            }),
            ("16-reprendre-plusieurs", |bench| {
                let paths = several(bench);
                bench.stopped(&paths);
                bench.asks("Continuer");
                bench.reads();
                bench.window.get_by_label("Voir les deux, Salle serveurs").click();
            }),
            ("17-reprendre-deja-ouvert", |bench| {
                let paths = several(bench);
                bench.stopped(&paths);
                bench.crash(vec![paths[1].clone()]);
                bench.asks("Continuer");
            }),
            ("18-refus-version", |bench| {
                let path = damaged(bench);
                bench.plan(&[&path]);
                bench.key(CONTROL, Key::O);
                bench.asks("Ouvrir cette version");
            }),
            ("19-plusieurs-refus", |bench| {
                let path = damaged(bench);
                let bad = bench.folder.at("Ancien.kyftopo");
                std::fs::write(&bad, b"rien d'un schema").unwrap();
                let good = bench.file("Etage.kyftopo", template(1));
                bench.plan(&[&path, &bad, &good]);
                bench.key(CONTROL, Key::O);
                bench.asks("Fermer");
            }),
            ("24-copie-non-protegee", |bench| {
                three(bench);
                let copy = bench.folder.at("Copie.kyftopo");
                bench.bare.store(true, Ordering::Relaxed);
                bench.plan(&[&copy]);
                bench.key(SHIFTED, Key::S);
                bench.asks("Enregistrer sans protection");
            }),
            ("20-schema-vide", |bench| {
                bench.window.run();
            }),
            ("21-schema-vide-restes", |bench| {
                for rank in [0, 3] {
                    bench.start_from(template(rank));
                    bench.change();
                    bench.until("le brouillon", |window| {
                        window.state().tabs().shown().unwrap().keeping().has_copy()
                    });
                    bench.key(CONTROL, Key::W);
                    bench.until("fermer", |window| window.state().is_home());
                    wait(&mut bench.window, 1.0);
                    bench.key(CONTROL, Key::N);
                    bench.window.run();
                }
                bench.crash(Vec::new());
                bench.until("les restes", |window| {
                    !window.state().tabs().leftovers().is_empty()
                });
                bench.key(CONTROL, Key::N);
                bench.window.run();
                bench.window.get_by_label("Partir du modèle « Étage »").focus();
            }),
            ("22-bulle-onglet", |bench| {
                let card = bench.window.get_by_label("Partir du modèle « Petit bureau »");
                card.click();
                settle(&mut bench.window);
                bench.change();
                bench.until("le brouillon", |window| {
                    window.state().tabs().shown().unwrap().keeping().has_copy()
                });
                bench.window.event(Event::PointerMoved(pos2(30.0, 17.0)));
                wait(&mut bench.window, 1.5);
            }),
            ("23-bandeau-place", |bench| {
                three(bench);
                let by = {
                    let session = bench.window.state().session();
                    let first = session.document().devices()[0].id.clone();
                    110.0 - session.place(&first).unwrap().min.y
                };
                bench.window.state_mut().session_mut().pan_by(0.0, by);
                bench.cut.store(true, Ordering::Relaxed);
                bench.change();
                bench.key(CONTROL, Key::S);
                wait(&mut bench.window, 2.0);
            }),
            ("25-fichier-laisse", |bench| {
                reopen_taken(bench);
                bench.slow.store(false, Ordering::Relaxed);
                bench.until("le message", |window| message(window).contains("est gardé"));
            }),
            ("26-fichier-laisse-non-garde", |bench| {
                reopen_taken(bench);
                bench.cut.store(true, Ordering::Relaxed);
                bench.change();
                bench.slow.store(false, Ordering::Relaxed);
                bench.until("le message", |window| message(window).contains("enregistrez-le"));
            }),
            ("27-fichier-laisse-ailleurs", |bench| {
                reopen_taken(bench);
                bench.key(CONTROL, Key::Tab);
                bench.slow.store(false, Ordering::Relaxed);
                bench.until("le message", |window| message(window).contains("(reprise)"));
            }),
            ("14-menu-onglet", |bench| {
                three(bench);
                let label = "Reseau du siege, onglet 2 sur 3, enregistré";
                let at = bench.window.get_by_label(label).rect().center();
                bench.window.event(Event::PointerMoved(at));
                for pressed in [true, false] {
                    bench.window.event(button(PointerButton::Secondary, at, pressed));
                    bench.window.step();
                }
            }),
        ];
        let wanted = std::env::var("KYFTOPO_SCENE").unwrap_or_default();
        for (name, act) in scenes.into_iter().filter(|(name, _)| name.contains(&wanted)) {
            for (tone, theme, high) in [
                ("clair", Theme::Light, false),
                ("fonce", Theme::Dark, false),
                ("contraste", Theme::Dark, true),
            ] {
                for size in [[470.0, 540.0], [1280.0, 800.0], [3440.0, 1440.0]] {
                    let mut bench = Bench::with(builder(theme, size, 1.0).wgpu(), Sample::Empty);
                    theme::set_contrast(&bench.window.ctx, high);
                    (bench.remake, bench.high) = (Box::new(move || builder(theme, size, 1.0).wgpu()), high);
                    // Ce qui vient de s'écrire est d'aujourd'hui.
                    let now = std::time::SystemTime::now();
                    bench.today = now.duration_since(std::time::UNIX_EPOCH).unwrap();
                    let today = bench.today;
                    bench.window.state_mut().set_today(today);
                    act(&mut bench);
                    if !name.contains("deposer") {
                        bench.window.run_steps(12);
                    }
                    let path = folder.join(format!("{name}-{tone}-{}.png", size[0]));
                    bench.window.render().unwrap().save(path).unwrap();
                }
            }
        }
    }
}

/// Un bandeau arrive, ou s'en va, pendant que le menu des ports est ouvert : une fois fermé, la vue est la même que sans lui.
#[test]
fn un_bandeau_menu_des_ports_ouvert_ne_decale_pas_le_plan() {
    for leaves in [true, false] {
        for animated in [false, true] {
            // Sous les barres, où le bandeau couvrirait l'équipement, puis en bas à droite.
            for place in [pos2(870.0, 125.0), pos2(860.0, 560.0)] {
                let run = |opens: bool| {
                    let mut bench = Bench::new();
                    let path = bench.file("Siege.kyftopo", template(0));
                    bench.open(&[&path]);
                    bench.window.run();
                    if animated {
                        animate(&mut bench.window);
                    }
                    let first = bench.window.state().session().document().devices()[0].id.clone();
                    let at = |bench: &Bench| {
                        let icon = bench.window.state().session().place(&first).unwrap().center();
                        pos2(icon.x as f32, icon.y as f32)
                    };
                    let by = place - at(&bench);
                    let session = bench.window.state_mut().session_mut();
                    session.pan_by(f64::from(by.x), f64::from(by.y));
                    settle(&mut bench.window);
                    let fail = |bench: &mut Bench| {
                        bench.cut.store(true, Ordering::Relaxed);
                        bench.change();
                        bench.key(CONTROL, Key::S);
                        bench.until("le bandeau", |window| {
                            shows(window, "Non enregistré") || shows(window, "gardé nulle part")
                        });
                        settle(&mut bench.window);
                    };
                    if leaves {
                        fail(&mut bench);
                    }
                    let before = bench.window.state().session().view();
                    let is_open = |bench: &Bench| {
                        let cable = bench.window.state().tools().cable();
                        cable.is_some_and(|cable| cable.asks().is_some())
                    };
                    if opens {
                        super::add::letters(&mut bench.window, "c");
                        let icon = at(&bench);
                        super::modify::click(&mut bench.window, icon, Modifiers::NONE);
                        bench.window.run();
                        assert!(is_open(&bench));
                        assert!(bench.window.state().session().view() != before, "{place:?}");
                    }
                    if leaves {
                        bench.cut.store(false, Ordering::Relaxed);
                        bench.key(CONTROL, Key::S);
                        bench.until("revenir", |window| state(window) == State::Saved);
                    } else {
                        fail(&mut bench);
                    }
                    settle(&mut bench.window);
                    if opens {
                        assert!(is_open(&bench));
                        let icon = egui::Rect::from_center_size(at(&bench), egui::Vec2::splat(40.0));
                        assert!(!area(&bench.window, "Ports").intersects(icon));
                        assert!(!bars(&bench.window).iter().any(|bar| bar.intersects(icon)));
                        let slid = bench.window.state().session().view();
                        bench.window.key_press(Key::Escape);
                        settle(&mut bench.window);
                        // Le plan a glissé juste assez pour la nouvelle place : le menu rouvert le mène au même endroit.
                        let home = bench.window.state().session().view();
                        super::add::letters(&mut bench.window, "c");
                        let icon = at(&bench);
                        super::modify::click(&mut bench.window, icon, Modifiers::NONE);
                        bench.window.run();
                        if is_open(&bench) {
                            let again = bench.window.state().session().view();
                            let off = (again.origin.x - slid.origin.x).hypot(again.origin.y - slid.origin.y);
                            assert!(off < 1.0, "{leaves} {animated} {place:?} {off}");
                        }
                        bench.window.key_press(Key::Escape);
                        settle(&mut bench.window);
                        assert_eq!(bench.window.state().session().view(), home);
                    }
                    bench.window.state().session().view()
                };
                assert_eq!(run(true), run(false), "{leaves} {animated} {place:?}");
            }
        }
    }
}

/// Le bandeau, le tiroir et le menu des ports déplacent tous les trois la vue. Ouverts puis fermés dans tous les ordres, posément ou
/// pendant que le plan glisse encore, elle revient au point de départ.
#[test]
fn bandeau_tiroir_et_ports_dans_tous_les_ordres_rendent_la_vue() {
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum One {
        Banner,
        Drawer,
        Ports,
    }
    use One::{Banner, Drawer, Ports};
    const ORDERS: [[One; 3]; 6] = [
        [Banner, Drawer, Ports],
        [Banner, Ports, Drawer],
        [Drawer, Banner, Ports],
        [Drawer, Ports, Banner],
        [Ports, Banner, Drawer],
        [Ports, Drawer, Banner],
    ];
    let mut moves = [0; 3];
    for (animated, rests) in [(false, true), (true, true), (true, false)] {
        let mut bench = Bench::new();
        let path = bench.file("Siege.kyftopo", template(0));
        bench.open(&[&path]);
        bench.window.run();
        if animated {
            animate(&mut bench.window);
        }
        // Pas le premier : chaque changement le déplace.
        let own = bench.window.state().session().document().devices()[1].id.clone();
        let at = |bench: &Bench| {
            let icon = bench.window.state().session().place(&own).unwrap().center();
            pos2(icon.x as f32, icon.y as f32)
        };
        let view = |bench: &Bench| bench.window.state().session().view();
        // Sous le bandeau et sous le tiroir à la fois.
        let by = pos2(870.0, 125.0) - at(&bench);
        let session = bench.window.state_mut().session_mut();
        session.pan_by(f64::from(by.x), f64::from(by.y));
        settle(&mut bench.window);
        let home = view(&bench);
        for opens in ORDERS {
            for closes in ORDERS {
                let what = format!("{animated} {rests} {opens:?} {closes:?}");
                for one in opens {
                    let before = view(&bench);
                    match one {
                        Banner => {
                            bench.cut.store(true, Ordering::Relaxed);
                            bench.change();
                            bench.key(CONTROL, Key::S);
                            bench.until("le bandeau", |window| {
                                shows(window, "Non enregistré") || shows(window, "gardé nulle part")
                            });
                        }
                        Drawer => {
                            let by = 900.0 - 360.0 - 12.0 - 24.0 - 26.0 - at(&bench).x;
                            let drawer = bench.window.state_mut().drawer_mut();
                            drawer.open(360.0);
                            drawer.slide(egui::vec2(by, 0.0), false);
                        }
                        Ports => {
                            // On ne clique pas sur un équipement qui bouge.
                            settle(&mut bench.window);
                            super::add::letters(&mut bench.window, "c");
                            let icon = at(&bench);
                            super::modify::click(&mut bench.window, icon, Modifiers::NONE);
                            bench.window.step();
                            let cable = bench.window.state().tools().cable();
                            assert!(cable.is_some_and(|cable| cable.asks().is_some()), "{what}");
                        }
                    }
                    if rests {
                        settle(&mut bench.window);
                    } else {
                        bench.window.run_steps(3);
                    }
                    moves[one as usize] += usize::from(view(&bench) != before);
                }
                assert!(view(&bench) != home, "{what}");
                for one in closes {
                    match one {
                        Banner => {
                            bench.cut.store(false, Ordering::Relaxed);
                            bench.key(CONTROL, Key::S);
                            bench.until("revenir", |window| state(window) == State::Saved);
                        }
                        Drawer => bench.window.state_mut().drawer_mut().close(),
                        Ports => bench.window.key_press(Key::Escape),
                    }
                    if rests {
                        settle(&mut bench.window);
                    } else {
                        bench.window.run_steps(2);
                    }
                }
                settle(&mut bench.window);
                assert!(bench.window.state().tools().cable().is_none(), "{what}");
                assert_eq!(view(&bench), home, "{what}");
            }
        }
    }
    // Chacun des trois a vraiment déplacé le plan.
    assert!(moves.iter().all(|count| *count > 30), "{moves:?}");
}

/// La première ligne de « ··· » dit où en est le fichier : elle se lit en entier, sur deux lignes s'il le faut.
#[test]
fn l_etat_du_fichier_se_lit_en_entier() {
    for size in [[470.0, 540.0], [900.0, 700.0]] {
        let mut bench = Bench::with(builder(Theme::Light, size, 1.0), Sample::Siege);
        bench.change();
        bench.until("le brouillon", |window| {
            window.state().tabs().shown().unwrap().keeping().has_copy()
        });
        bench.window.get_by_label("Menu de kyfTopo").click();
        bench.window.run();
        let said = "Pas encore de fichier, brouillon gardé";
        let row = bench.window.get_by_label(said).rect();
        let shapes = bench.window.output().shapes.iter();
        let mut text = shapes.filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) if text.galley.text() == said => Some(text),
            _ => None,
        });
        let text = text.next_back().unwrap();
        assert!(!text.galley.elided, "{size:?}");
        assert!(row.contains_rect(text.visual_bounding_rect()), "{size:?} {row:?}");
        let open = bench.window.get_by_label("Ouvrir…").rect();
        assert!(row.bottom() <= open.top(), "{size:?} {row:?} {open:?}");
    }
}

/// Un fichier qui a des réglages que cette version ne montre pas s'ouvre, le dit une fois, et se modifie.
#[test]
fn des_reglages_que_l_on_ne_montre_pas_se_disent() {
    let network = include_bytes!("../../../../testdata/format/format-1-reseau-a-venir.kyftopo");
    let mut bench = Bench::new();
    let path = bench.folder.at("Reseau.kyftopo");
    std::fs::write(&path, network).unwrap();
    bench.open(&[&path]);
    bench.until("la phrase", |window| message(window).contains("Ils sont gardés."));
    bench.change();
}
