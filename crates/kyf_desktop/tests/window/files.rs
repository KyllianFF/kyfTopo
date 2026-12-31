//! Ouvrir, enregistrer, les onglets, les bandeaux et la fermeture : le vrai disque, dans un dossier que l'essai crée et retire.

use super::add::{all_names, letters, message};
use super::modify::{at, click, drag, focused, release, sent};
use super::*;
use kyf_app::Command;
use kyf_app::files::{Demand, Disks, FileJob, Folders, RecoveryJob, Reply, State};
use kyf_app::model::{Document, Position};
use kyf_app::samples::Template;
use kyf_desktop::dialogs::{Answer, Dialogs, Wanted};
use kyf_desktop::store::{Nowhere, Store};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

const PREFIX: &str = "kyftopo-fenetre-";
const CONTROL: Modifiers = Modifiers::COMMAND;
const SHIFTED: Modifiers = Modifiers {
    shift: true,
    ..Modifiers::COMMAND
};

/// Un dossier à cet essai : là où le dit `KYFTOPO_ESSAI_DISQUE`, sinon parmi les fichiers temporaires, et jamais dans un dossier
/// synchronisé. Le même que celui des essais de `kyf_app`.
pub(super) struct Folder(PathBuf);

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
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let folder = place.join(format!("{PREFIX}{}-{number}", std::process::id()));
        assert!(folder.parent() == Some(&*place));
        std::fs::create_dir(&folder).unwrap();
        Self(folder)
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
        let path = self.0.join(name);
        assert!(path.parent() == Some(&*self.0));
        path
    }

    fn folders(&self) -> Folders {
        let folders = Folders::under(&self.at("local"));
        for folder in [&folders.recovery, &folders.versions] {
            assert!(folder.starts_with(&self.0));
        }
        folders
    }

    /// Combien de fichiers gardent les brouillons, puis les versions.
    fn kept(&self) -> (usize, usize) {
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

impl Drop for Folder {
    fn drop(&mut self) {
        let name = self.0.file_name().unwrap().to_string_lossy();
        assert!(name.starts_with(PREFIX));
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Le vrai disque, que l'essai peut retenir ou couper, et qui note ce qu'on lui demande. Coupé, il n'écrit plus : il lit et regarde
/// encore.
struct Gate {
    disks: Disks,
    broken: Nowhere,
    held: Arc<AtomicBool>,
    cut: Arc<AtomicBool>,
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
            Demand::Recovery(..) => "autre",
        };
        self.asked.lock().unwrap().push(name);
        let writes = !matches!(name, "ouvrir" | "autre");
        if writes && self.cut.load(Ordering::Relaxed) {
            self.broken.send(demand);
        } else {
            Disks::send(&self.disks, demand);
        }
    }

    fn receive(&mut self) -> Option<Reply> {
        if self.held.load(Ordering::Relaxed) {
            return None;
        }
        let broken = self.broken.receive();
        broken.or_else(|| Disks::receive(&self.disks))
    }

    fn finish(self: Box<Self>, limit: Duration) {
        assert!(self.disks.finish(limit));
    }
}

/// Les fenêtres de Windows : chacune rend tout de suite ce que l'essai a prévu.
#[derive(Clone, Default)]
struct Planned {
    answers: Arc<Mutex<VecDeque<Vec<PathBuf>>>>,
    wanted: Arc<Mutex<Vec<Wanted>>>,
    revealed: Arc<Mutex<Vec<PathBuf>>>,
}

impl Dialogs for Planned {
    fn choose(&mut self, wanted: Wanted, answer: Answer) {
        self.wanted.lock().unwrap().push(wanted);
        answer(self.answers.lock().unwrap().pop_front().unwrap_or_default());
    }

    fn reveal(&mut self, path: &Path) {
        self.revealed.lock().unwrap().push(path.to_owned());
    }
}

/// Une fenêtre, son dossier, et ce que l'essai tient de l'extérieur.
struct Bench {
    window: Window,
    folder: Folder,
    held: Arc<AtomicBool>,
    cut: Arc<AtomicBool>,
    asked: Arc<Mutex<Vec<&'static str>>>,
    planned: Planned,
}

const TODAY: Duration = Duration::from_secs(1_797_800_000);

impl Bench {
    fn new() -> Self {
        Self::with(builder(Theme::Light, [900.0, 700.0], 1.0), Sample::Empty)
    }

    fn with(builder: HarnessBuilder<App>, sample: Sample) -> Self {
        let folder = Folder::new();
        let disks = Disks::start(folder.folders(), || {}).unwrap();
        let (held, cut, asked) = (Arc::default(), Arc::default(), Arc::default());
        let gate = Gate {
            disks,
            broken: Nowhere::new(false),
            held: Arc::clone(&held),
            cut: Arc::clone(&cut),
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
            cut,
            asked,
            planned,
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
        let start = Instant::now();
        while !done(&self.window) {
            assert!(
                start.elapsed() < Duration::from_secs(30),
                "{what} : rien n'arrive. {}",
                message(&self.window)
            );
            std::thread::sleep(Duration::from_millis(1));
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

    /// Déplace le premier équipement.
    fn change(&mut self) {
        change(&mut self.window);
    }

    fn names(&self) -> Vec<String> {
        let tabs = self.window.state().tabs().all().iter();
        tabs.map(kyf_app::tabs::Tab::name).collect()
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
    let tabs = nodes.filter(|node| node.accesskit_node().role() == Role::Tab);
    tabs.filter_map(|node| node.accesskit_node().label()).collect()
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
    settle(&mut bench.window);
    assert_eq!(state(&bench.window), State::Modified);
    assert_eq!(tabs(&bench.window), ["Agence, onglet 1 sur 1, pas encore écrit"]);
    assert_eq!(read(&path), before);
    bench.key(CONTROL, Key::S);
    bench.until("enregistrer", |window| {
        message(window).contains("Agence\u{a0}» est enregistré.")
    });
    assert_eq!(read(&path), *bench.window.state().session().document());
    assert_eq!(tabs(&bench.window), ["Agence, onglet 1 sur 1, enregistré"]);
    assert_eq!(bench.folder.kept().0, 0);
    // Ctrl+S répond toujours, même s'il n'y a rien à écrire.
    wait(&mut bench.window, 10.0);
    assert!(!message(&bench.window).contains("est enregistré"));
    bench.key(CONTROL, Key::S);
    bench.until("répondre", |window| {
        message(window).contains("Agence\u{a0}» est enregistré.")
    });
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
    bench.key(CONTROL, Key::F);
    letters(&mut bench.window, "PC");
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
    bench.until("le brouillon s'en va", |window| {
        !window.state().tabs().shown().unwrap().keeping().has_copy()
    });
    assert_eq!(bench.folder.kept().0, 0);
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
            window.query_by_label("Ne pas remplacer").is_some()
        });
        bench.window.run();
        assert_eq!(focused(&bench.window).as_deref(), Some("Ne pas remplacer"));
        assert_eq!(std::fs::read(&path).unwrap(), before);
    };
    ask(&mut bench);
    bench.key(Modifiers::NONE, Key::Escape);
    bench.window.run();
    assert!(bench.window.query_by_label("Remplacer").is_none());
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert_eq!(state(&bench.window), State::NoFile);
    ask(&mut bench);
    bench.window.get_by_label("Remplacer").click();
    bench.until("remplacer", |window| state(window) == State::Saved);
    assert_eq!(read(&path), *bench.window.state().session().document());
    assert_eq!(bench.folder.kept().1, 1);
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
    bench.until("retrouver l'onglet", |window| shown(window) == other);
    assert_eq!(bench.names().len(), 2);
    assert!(message(&bench.window).contains("était déjà ouvert"));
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
    let why = kyf_app::file_texts::read_only().text;
    let answers = |bench: &mut Bench, act: &dyn Fn(&mut Window)| {
        bench.window.state_mut().session_mut().reveal(&id);
        settle(&mut bench.window);
        act(&mut bench.window);
        settle(&mut bench.window);
        assert_eq!(*bench.window.state().session().document(), document);
        assert!(
            message(&bench.window).contains(&*why),
            "{}",
            message(&bench.window)
        );
        // Le message s'en va avant l'essai suivant.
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
    let local = bench.folder.0.to_string_lossy().into_owned();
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
    bench.key(CONTROL, Key::F);
    letters(&mut bench.window, "sw");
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
    // Le dernier fermé laisse un schéma vide.
    bench.key(CONTROL, Key::W);
    bench.until("fermer", |window| window.state().tabs().all().len() == 1);
    bench.key(CONTROL, Key::W);
    bench.until("un schéma vide", |window| {
        let tabs = window.state().tabs().all();
        tabs.len() == 1 && tabs[0].is_blank()
    });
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
    bench.until("fermer", |window| window.state().tabs().all().len() == 2);
    assert_eq!(read(&paths[1]), changed);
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
    close(&mut bench.window);
    if !sent(&bench.window, &CancelClose) {
        assert!(bench.window.state().tabs().is_ready_to_quit(Duration::ZERO));
    } else {
        bench.until("se fermer", |window| sent(window, &Close));
    }
    assert!(bench.window.query_by_label("Rester").is_none());
    bench.window.state_mut().finish_files();
    for (path, wanted) in paths.iter().zip(&wanted) {
        assert_eq!(read(path), *wanted);
    }
    assert_eq!(bench.folder.kept().0, 1);
    // Au lancement d'après, le schéma sans fichier est là.
    let disks = Disks::start(bench.folder.folders(), || {}).unwrap();
    let app = App::with(Sample::Empty, "Carte d'essai".to_owned());
    let mut app = app.with_outside(Box::new(disks), Box::new(Planned::default()));
    app.launch(Vec::new());
    let next = open(builder(Theme::Light, [900.0, 700.0], 1.0), app);
    bench.window = next;
    bench.until("retrouver le schéma", |window| !all_names(window).is_empty());
    assert!(message(&bench.window).contains("Le voici, comme vous l'aviez laissé."));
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
    bench.window.run_steps(3);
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
    let cross = bench.window.get_by_label("Fermer « A »").rect().center();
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
                window.get_by_role_and_label(Role::Button, "Modèles").click();
                window.run();
                window.get_by_role_and_label(Role::MenuItem, "Lab TP").click();
                window.run();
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
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(size[0], 34.0));
            let nodes: Vec<_> = window.root().children_recursive().collect();
            let mut places: Vec<egui::Rect> = Vec::new();
            let mut is_seen = false;
            for node in &nodes {
                let own = node.accesskit_node();
                if own.role() != Role::Tab {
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
            assert_eq!(
                extra.len(),
                if places.len() < count { 2 } else { 1 },
                "{size:?} {count}"
            );
            places.extend(extra);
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

/// Des gestes, des touches et un disque capricieux, mêlés au hasard : à la fin, chaque fichier est ce que l'on voit.
#[test]
fn au_hasard_rien_ne_se_perd() {
    for seed in 1..=6_u64 {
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
        for _ in 0..4 {
            bench.key(Modifiers::NONE, Key::Escape);
        }
        for _ in 0..bench.names().len() {
            bench.key(CONTROL, Key::Tab);
            let has_file = |window: &Window| {
                let tab = window.state().tabs().shown();
                tab.is_some_and(|tab| tab.keeping().path().is_some())
            };
            if !has_file(&bench.window) {
                continue;
            }
            bench.key(CONTROL, Key::S);
            // Un onglet fermé sans écrire, puis rouvert après que son fichier a changé dans un autre : à départager.
            let asks = |window: &Window| window.query_by_label("Garder la mienne").is_some();
            bench.until("tout écrire", |window| {
                state(window) == State::Saved || asks(window)
            });
            if asks(&bench.window) {
                bench.window.get_by_label("Garder la mienne").click();
                bench.until("garder la mienne", |window| state(window) == State::Saved);
            }
        }
        for tab in bench.window.state().tabs().all() {
            let Some(path) = tab.keeping().path() else {
                continue;
            };
            assert_eq!(read(path), *tab.session().document(), "graine {seed}");
        }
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

    fn conflict(bench: &mut Bench) {
        three(bench);
        let path = bench.folder.at("Reseau du siege.kyftopo");
        let other = bench.file("autre.kyftopo", template(1));
        std::fs::copy(other, path).unwrap();
        bench.change();
        bench.key(CONTROL, Key::S);
        bench.until("le conflit", |window| {
            window.query_by_label("Garder la mienne").is_some()
        });
    }

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_garder() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        type Act = fn(&mut Bench);
        let scenes: [(&str, Act); 14] = [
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
                    window.query_by_label("Ne pas remplacer").is_some()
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
                bench.window.get_by_label("Autres commandes").click();
            }),
            ("11-modeles", |bench| {
                three(bench);
                let models = bench.window.get_by_role_and_label(Role::Button, "Modèles");
                models.click();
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
