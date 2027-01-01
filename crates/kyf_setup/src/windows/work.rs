//! Le moteur, sur son fil : la fenêtre ne l'attend jamais. Chaque réponse la réveille.

use super::engine;
use crate::leaving;
use crate::parcel::Contents;
use crate::recents::{self, Schemas};
use crate::setup;
use eframe::CreationContext;
use eframe::egui::Context;
use kyf_install::{Fate, Flow, Item};
use rfd::FileDialog;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

/// Entre deux regards sur kyfTopo ouvert : assez court pour que la suite ait l'air immédiate.
const GLANCE: Duration = Duration::from_millis(400);

/// Un kyfTopo toujours là après ce temps est bien ouvert.
const SETTLED: Duration = Duration::from_secs(3);

/// Ce qui relie un fil à la fenêtre.
struct Line<N> {
    ctx: Context,
    news: Sender<N>,
}

impl<N: Send + 'static> Line<N> {
    fn say(&self, news: N) {
        // La fenêtre est fermée : plus personne n'écoute.
        let _ = self.news.send(news);
        self.ctx.request_repaint();
    }

    /// Fait ce travail ailleurs, sur un fil que personne n'attend : il dit lui-même sa fin. Sans fil, `failed` le dit.
    fn start(&self, failed: N, work: impl FnOnce(&Self) + Send + 'static) {
        let own = Self {
            ctx: self.ctx.clone(),
            news: self.news.clone(),
        };
        let started = std::thread::Builder::new()
            .name("moteur".to_owned())
            .spawn(move || work(&own));
        if started.is_err() {
            self.say(failed);
        }
    }
}

/// Un guet, que le suivant remplace.
#[derive(Clone, Default)]
struct Watch(Arc<AtomicU64>);

impl Watch {
    /// Regarde jusqu'à ce que `is_open` soit faux. Rend faux si l'on n'attend plus.
    fn start(&self) -> impl FnOnce(&dyn Fn() -> bool) -> bool + Send + use<> {
        let (own, turn) = (self.0.clone(), self.stop());
        move |is_open| {
            while is_open() {
                std::thread::sleep(GLANCE);
                if own.load(Ordering::Relaxed) != turn {
                    return false;
                }
            }
            own.load(Ordering::Relaxed) == turn
        }
    }

    /// Arrête celui qui guette. Rend le tour du suivant.
    fn stop(&self) -> u64 {
        self.0.fetch_add(1, Ordering::Relaxed) + 1
    }
}

fn line<N>(context: &CreationContext<'_>) -> (Line<N>, Receiver<N>) {
    let (news, heard) = channel();
    let ctx = context.egui_ctx.clone();
    (Line { ctx, news }, heard)
}

/// Lance kyfTopo depuis son dossier. Déjà ouvert, il vient devant de lui-même, et le second s'arrête : `news` le dit alors, ou après
/// [`SETTLED`] s'il reste ouvert. Faux : il ne se lance pas, ou s'arrête sur un échec. La fenêtre qui se ferme ensuite attend cette
/// réponse : sinon, un échec ne se verrait pas.
fn run<N: Send + 'static>(line: &Line<N>, program: &Path, news: fn(bool) -> N) {
    let folder = program.parent().unwrap_or(program);
    // Sur ce fil : la fenêtre se ferme peut-être aussitôt après.
    let Ok(mut child) = Command::new(program).current_dir(folder).spawn() else {
        return line.say(news(false));
    };
    // Sans fil pour le suivre, il est lancé quand même : rien ne dit qu'il échoue.
    line.start(news(true), move |line| {
        let start = Instant::now();
        let is_done = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status.success(),
                Ok(None) if start.elapsed() < SETTLED => std::thread::sleep(GLANCE / 4),
                // Toujours là, ou Windows ne sait plus le dire : il s'est lancé.
                _ => break true,
            }
        };
        line.say(news(is_done));
    });
}

/// Le moteur de l'installateur.
pub struct Installer {
    line: Line<setup::News>,
    heard: Receiver<setup::News>,
    /// Décompressé une fois. `None` : il est abîmé.
    contents: Arc<OnceLock<Option<Contents>>>,
    /// Le programme est tenu : personne n'y écrit.
    is_held: bool,
    cancel: Arc<AtomicBool>,
    watch: Watch,
    dialog: FileDialog,
}

impl Installer {
    pub fn new(context: &CreationContext<'_>, is_held: bool) -> Self {
        let (line, heard) = line(context);
        Self {
            line,
            heard,
            contents: Arc::default(),
            is_held,
            cancel: Arc::default(),
            watch: Watch::default(),
            dialog: FileDialog::new()
                .set_title("Où installer kyfTopo")
                .set_parent(context),
        }
    }

    pub fn heard(&self) -> Option<setup::News> {
        self.heard.try_recv().ok()
    }

    pub fn take(&mut self, task: setup::Task) {
        use setup::{News, Task};
        let line = &self.line;
        match task {
            Task::Survey(order) => {
                let (contents, is_held) = (self.contents.clone(), self.is_held);
                line.start(News::Stuck, move |line| {
                    let contents = contents.get_or_init(|| Contents::open().filter(|_| is_held));
                    line.say(match contents {
                        Some(contents) => {
                            News::Surveyed(engine().survey(&contents.package(), &order), engine().location())
                        }
                        None => News::Broken,
                    });
                });
            }
            Task::Install(order) => {
                let (contents, cancel) = (self.contents.clone(), self.cancel.clone());
                cancel.store(false, Ordering::Relaxed);
                line.start(News::Stuck, move |line| {
                    let Some(Some(contents)) = contents.get() else {
                        return line.say(News::Broken);
                    };
                    let done = engine().install(&contents.package(), &order, &mut |progress| {
                        line.say(News::Moved(progress));
                        // La fin de la séance annule aussi, tant qu'il en est temps.
                        if cancel.load(Ordering::Relaxed) || kyf_windows::is_ending() {
                            Flow::Cancel
                        } else {
                            Flow::Go
                        }
                    });
                    line.say(News::Installed(done));
                });
            }
            Task::Cancel => self.cancel.store(true, Ordering::Relaxed),
            Task::Watch(folder) => {
                let wait = self.watch.start();
                line.start(News::Stuck, move |line| {
                    if wait(&|| engine().is_open(&folder)) {
                        line.say(News::Closed);
                    }
                });
            }
            Task::Unwatch => {
                self.watch.stop();
            }
            Task::ChooseFolder => {
                let dialog = self.dialog.clone();
                line.start(News::Stuck, move |line| {
                    // « Annuler » et un échec se ressemblent ici : rfd ne les sépare pas. Le dossier écrit reste, et le bouton aussi.
                    let chosen = dialog.pick_folder();
                    let chosen = chosen.map(|folder| folder.to_string_lossy().into_owned());
                    line.say(News::Chosen(chosen));
                });
            }
            Task::Run(program) => run(line, &program, News::Ran),
            Task::Forget(folder) => {
                line.start(News::Stuck, move |line| {
                    let done = engine().remove(&folder, Fate::Keep, &mut |_| {});
                    line.say(News::Forgotten(done));
                });
            }
            // Le presse-papiers peut être pris par un autre programme, et egui n'en dit rien. Le silence convient : la cause est
            // écrite sur la page, et le bouton sert encore.
            Task::Copy(text) => line.ctx.copy_text(text),
        }
    }
}

/// Le moteur du désinstallateur.
pub struct Remover {
    line: Line<leaving::News>,
    heard: Receiver<leaving::News>,
    /// Celui que l'on retire.
    folder: Arc<str>,
    watch: Watch,
}

impl Remover {
    pub fn new(context: &CreationContext<'_>, folder: String) -> Self {
        let (line, heard) = line(context);
        Self {
            line,
            heard,
            folder: folder.into(),
            watch: Watch::default(),
        }
    }

    pub fn heard(&self) -> Option<leaving::News> {
        self.heard.try_recv().ok()
    }

    pub fn take(&mut self, task: leaving::Task) {
        use leaving::{News, Task};
        let (line, folder) = (&self.line, self.folder.clone());
        match task {
            Task::Survey => line.start(News::Stuck, move |line| {
                let found = engine().survey_removal(&folder);
                line.say(News::Surveyed(found, schemas()));
            }),
            Task::Remove(fate) => line.start(News::Stuck, move |line| {
                let mut tell = |progress| line.say(News::Moved(progress));
                let done = engine().remove(&folder, fate, &mut tell);
                line.say(News::Removed(done));
            }),
            Task::Watch(with_data) => {
                let wait = self.watch.start();
                line.start(News::Stuck, move |line| {
                    let is_used = || {
                        let seen = engine().survey_removal(&folder);
                        seen.is_ok_and(|seen| seen.data.is_used)
                    };
                    if wait(&|| engine().is_open(Path::new(&*folder)) || (with_data && is_used())) {
                        line.say(News::Closed);
                    }
                });
            }
            Task::Unwatch => {
                self.watch.stop();
            }
            Task::Run => run(line, &Path::new(&*folder).join(Item::Program.name()), News::Ran),
            Task::Show(path) => line.start(News::Shown(false), move |line| {
                line.say(News::Shown(kyf_windows::show_in_folder(&path).is_ok()));
            }),
            // Le presse-papiers peut être pris par un autre programme, et egui n'en dit rien. Le silence convient : la cause est
            // écrite sur la page, et le bouton sert encore.
            Task::Copy(text) => line.ctx.copy_text(text),
        }
    }
}

/// La liste des récents, lue avant que le retrait puisse l'effacer.
fn schemas() -> Schemas {
    let read = || {
        let path = recents::LIST
            .iter()
            .fold(kyf_windows::local_data()?, |folder, name| folder.join(name));
        let is_small = std::fs::metadata(&path).ok()?.len() <= recents::LARGEST;
        is_small.then(|| std::fs::read(&path).ok()).flatten()
    };
    Schemas::read(&read().unwrap_or_default())
}
