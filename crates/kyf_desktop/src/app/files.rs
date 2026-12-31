//! Ce que la fenêtre fait des fichiers et des onglets : les touches, les questions, la fermeture, et ce qui va et vient du disque.
//! Les règles sont dans [`kyf_app::tabs`], les phrases dans [`kyf_app::file_texts`].

use super::{App, Sample, drawings, drop_objects, keep_name};
use crate::asking::{Answer, Refused};
use crate::banner::{self, Banner};
use crate::canvas::Canvas;
use crate::dialogs::{Dialogs, Wanted};
use crate::input;
use crate::meter::Meter;
use crate::notice::Notices;
use crate::search::Search;
use crate::store::Store;
use crate::strip::{self, Strip};
use crate::theme::Palette;
use eframe::egui::{self, Context, Event, Ui, ViewportCommand};
use kyf_app::file_texts::{self, Asked, Button};
use kyf_app::files::{FormatError, Leaving, NotOpened, State, Unopened, Work, shown_path};
use kyf_app::shortcuts::{self, Action, Chord};
use kyf_app::tabs::{Choice, Event as Told, Question, Save, Tab};
use kyf_app::texts::Notice;
use kyf_app::tools::Tools;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

/// Le temps laissé au disque quand la fenêtre se ferme : tout est déjà gardé, il ne reste qu'à finir.
const LAST: Duration = Duration::from_secs(2);
/// Le disque répond parfois dans l'instant : on relève alors sa réponse sans attendre l'image suivante. Ce nombre de fois au plus.
const TURNS: usize = 6;

/// À quoi sert ce que l'utilisateur choisit dans la fenêtre de Windows.
#[derive(Clone, Copy, PartialEq)]
enum Purpose {
    Open,
    SaveAs(Work),
    Find(Work),
}

/// Ce qui concerne les fichiers, d'une image à l'autre.
pub(super) struct Files {
    dialogs: Box<dyn Dialogs>,
    /// Une fenêtre de Windows est ouverte : à quoi elle sert, et d'où viendra la réponse.
    asked: Option<(Purpose, Receiver<Vec<PathBuf>>)>,
    pub(super) strip: Strip,
    /// Les onglets dont la vue reste à cadrer.
    fresh: Vec<Work>,
    /// Celui qui se voit à la dernière image.
    shown: Option<Work>,
    /// kyfTopo a le clavier.
    is_active: bool,
    /// kyfTopo se ferme dès que tout est gardé.
    is_leaving: bool,
    /// Plus rien ne retient la fenêtre.
    is_done: bool,
    /// La question de la fermeture est déjà à l'écran.
    is_asking: bool,
    /// Ce qui est arrivé, et reste à dire.
    told: Vec<Told>,
    /// Où en étaient les onglets à la dernière image.
    looks: Vec<(Work, State, bool)>,
    /// Le titre de la fenêtre.
    title: String,
}

impl Files {
    pub(super) fn new(dialogs: Box<dyn Dialogs>) -> Self {
        Self {
            dialogs,
            asked: None,
            strip: Strip::default(),
            fresh: Vec::new(),
            shown: None,
            is_active: true,
            is_leaving: false,
            is_done: false,
            is_asking: false,
            told: Vec::new(),
            looks: Vec::new(),
            title: String::new(),
        }
    }
}

impl App {
    /// Emploie un autre disque et d'autres fenêtres que ceux de Windows, pour les essais.
    pub fn with_outside(mut self, store: Box<dyn Store>, dialogs: Box<dyn Dialogs>) -> Self {
        self.open.store = store;
        self.files.dialogs = dialogs;
        self
    }

    /// Emploie un autre disque, pour les essais.
    pub fn set_store(&mut self, store: Box<dyn Store>) {
        self.open.store = store;
    }

    /// Fixe la date du jour, pour les essais : les heures s'écrivent alors à celle de Greenwich.
    pub fn set_today(&mut self, today: Duration) {
        self.open.today = Some(today);
    }

    /// Les onglets, en lecture.
    pub fn tabs(&self) -> &kyf_app::tabs::Tabs {
        &self.open.tabs
    }

    /// À chaque image, même fenêtre réduite : le disque, la fermeture, et ce qui répond de loin.
    pub fn turn(&mut self, ctx: &Context) {
        let now = self.open.now(ctx);
        let is_active = ctx.input(|input| input.viewport().focused.unwrap_or(input.focused));
        if std::mem::replace(&mut self.files.is_active, is_active) != is_active {
            self.open.tabs.activate(is_active, now);
        }
        self.answered(ctx, now);
        let wanted = ctx.input(|input| input.viewport().close_requested());
        if wanted && !self.files.is_done {
            self.begin_leaving(ctx, now);
        }
        self.exchange(ctx, now);
        if self.files.is_leaving {
            self.leave_or_wait(ctx, now, wanted);
        }
        self.settle(now);
        self.hear();
        if self.carries && self.tools.placing().is_none() {
            self.carries = false;
            self.catalog.close();
        }
    }

    /// À la fin de chaque image : ce qui vient de changer part tout de suite vers le disque, et se verra à la suivante.
    pub(super) fn turn_again(&mut self, ctx: &Context) {
        let now = self.open.now(ctx);
        self.exchange(ctx, now);
        let is_new = self.settle(now);
        if self.hear() || is_new || self.looks(now) != self.files.looks {
            ctx.request_repaint();
        }
    }

    fn looks(&self, now: Duration) -> Vec<(Work, State, bool)> {
        let all = self.open.tabs.all().iter();
        all.map(|tab| (tab.work(), tab.state(now), tab.keeping().has_copy()))
            .collect()
    }

    /// Laisse le disque finir, deux secondes au plus. À appeler une fois la fenêtre fermée.
    pub fn finish_files(&mut self) {
        let nowhere = Box::new(crate::store::Nowhere::new(false));
        std::mem::replace(&mut self.open.store, nowhere).finish(LAST);
    }

    /// Vrai si une question ou un refus passe avant tout le reste.
    pub(super) fn asks(&self, ctx: &Context) -> bool {
        self.asking.has_refusals() || self.open.tabs.question(self.open.now(ctx)).is_some()
    }

    /// La croix de la fenêtre. Ce qui est en train de se faire est d'abord gardé.
    fn begin_leaving(&mut self, ctx: &Context, now: Duration) {
        if std::mem::replace(&mut self.files.is_leaving, true) {
            return;
        }
        keep_name(ctx, &mut self.rename, self.open.session_mut());
        drop_objects(ctx, &mut self.tools, self.open.desk());
        self.open.tabs.quit(now);
    }

    /// Ferme si tout est gardé. Sinon retient la fenêtre : une image de plus dira où l'on en est.
    ///
    /// Windows qui s'arrête ne passe pas par ici : il n'attend aucune réponse. Les copies de reprise sont là pour cela.
    fn leave_or_wait(&mut self, ctx: &Context, now: Duration, wanted: bool) {
        if self.open.tabs.is_ready_to_quit(now) {
            (self.files.is_done, self.files.is_leaving) = (true, false);
            if !wanted {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            return;
        }
        if wanted {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        }
        let asks = matches!(self.open.tabs.question(now), Some(Question::Leave(_)));
        if asks && (wanted || !self.files.is_asking) {
            // Demandée depuis la barre des tâches, la fenêtre est peut-être réduite.
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
            ctx.request_repaint();
        }
        self.files.is_asking = asks;
    }

    /// Relève les réponses du disque, et lui envoie ce qui est dû. N'attend rien.
    pub(super) fn exchange(&mut self, ctx: &Context, now: Duration) {
        // Un geste tenu appartient au schéma qui se voit : ce qui en montrerait un autre attend qu'il finisse.
        let is_free = !self.tools.is_busy();
        let closes = |app: &Self| {
            let shown = app.open.tabs.shown();
            shown.is_some_and(|tab| tab.keeping().is_closing())
        };
        if !is_free && closes(self) && !self.files.is_leaving {
            return;
        }
        for _ in 0..TURNS {
            let mut is_quiet = true;
            while is_free && let Some(reply) = self.open.store.receive() {
                if self.open.brings(&reply) {
                    self.leave_plan(ctx);
                }
                self.open.tabs.receive(reply, now);
                is_quiet = false;
            }
            let is_going =
                |tab: &Tab| tab.keeping().is_closing() && tab.keeping().leaving(now) == Leaving::Ready;
            if !self.files.is_leaving && self.open.tabs.shown().is_some_and(is_going) {
                self.leave_plan(ctx);
            }
            for demand in self.open.tabs.tick(now) {
                self.open.store.send(demand);
                is_quiet = false;
            }
            if is_quiet {
                break;
            }
        }
        if let Some(wake) = self.open.tabs.wake(now) {
            ctx.request_repaint_after(wake.saturating_sub(now));
        }
    }

    /// Le schéma que l'on regarde va peut-être changer : ce qui est en main est à lui. Un nom qui s'écrit est gardé.
    pub(super) fn leave_plan(&mut self, ctx: &Context) {
        self.let_go();
        keep_name(ctx, &mut self.rename, self.open.session_mut());
        self.put_away();
        self.tools.disarm(self.open.session_mut());
        // L'essai mène la vue : elle est rendue au schéma que l'on quitte.
        self.finish(false);
    }

    /// Si un autre schéma se voit depuis la dernière image, tout ce qui était à l'ancien repart de zéro. Vrai alors.
    fn settle(&mut self, now: Duration) -> bool {
        if self.open.tabs.all().is_empty() && !self.files.is_leaving && !self.files.is_done {
            self.open.tabs.add(now);
        }
        let events: Vec<Told> = self.open.tabs.events().collect();
        for event in events {
            match event {
                Told::Arrived(work) => self.files.fresh.push(work),
                other => self.files.told.push(other),
            }
        }
        let shown = self.open.shown();
        if self.files.shown == shown {
            return false;
        }
        self.files.shown = shown;
        let is_fresh = |work: &Work| Some(*work) == shown;
        self.fitted = !self.files.fresh.iter().any(is_fresh);
        self.files.fresh.retain(|work| !is_fresh(work));
        if self.tools.is_busy() || self.tools.cable().is_some() || self.tools.placing().is_some() {
            self.tools = Tools::default();
        }
        self.put_away();
        self.carries = false;
        (self.drawings, self.drawn) = (drawings(self.session().document()), None);
        self.canvas = Canvas::default();
        self.search = Search::default();
        self.notices = Notices::default();
        self.meter = Meter::default();
        true
    }

    /// Dit ce qui est arrivé. Faux s'il n'y a rien.
    fn hear(&mut self) -> bool {
        let told = std::mem::take(&mut self.files.told);
        let is_new = !told.is_empty();
        for event in told {
            match event {
                Told::Arrived(_) => {}
                Told::Said(work, notice) => self.notices.tell(file_texts::notice(&notice), work),
                Told::NotOpened(all, asked) => self.asking.refuse(Refused { all, asked }),
                Told::TheirsNotOpened(work, refused) => {
                    let path = self.open.tabs.get(work).and_then(|tab| tab.keeping().path());
                    if let Some(path) = path {
                        let all = vec![(path.to_owned(), *refused)];
                        self.asking.refuse(Refused { all, asked: 1 });
                    }
                }
            }
        }
        is_new
    }

    /// Les touches des fichiers et des onglets, avant tout le monde : elles valent aussi dans un champ, et le plan ne les voit pas.
    pub(super) fn file_keys(&mut self, ui: &Ui) {
        let ctx = ui.ctx();
        let mut actions = Vec::new();
        ctx.input_mut(|input| {
            input.events.retain(|event| {
                let Event::Key {
                    key,
                    physical_key,
                    pressed: true,
                    repeat,
                    modifiers,
                } = event
                else {
                    return true;
                };
                let key = input::key(*key, *physical_key, *modifiers);
                let line = key.and_then(|key| shortcuts::find(Chord::new(input::mods(*modifiers), key)));
                let Some(line) = line.filter(|line| line.action.is_for_files()) else {
                    return true;
                };
                if !repeat || line.repeats {
                    actions.push(line.action);
                }
                false
            });
        });
        let dropped = ctx.input(|input| input.raw.dropped_files.clone());
        if self.asks(ctx) || self.tools.is_busy() || self.meter.running() {
            return;
        }
        let dropped: Vec<PathBuf> = dropped.iter().map(|file| file.path().to_owned()).collect();
        if !dropped.is_empty() {
            self.open_paths(dropped);
            ctx.request_repaint();
        }
        for action in actions {
            egui::Popup::close_all(ctx);
            self.act_on_files(action, ctx);
        }
    }

    /// Ouvre ces fichiers, chacun dans son onglet.
    pub(super) fn open_paths(&mut self, paths: Vec<PathBuf>) {
        let asked = paths.len();
        // « nom:flux » désigne un contenu caché dans un fichier, jamais un schéma.
        let is_plain = |path: &PathBuf| {
            let name = path.file_name();
            path.has_root() && name.is_some_and(|name| !name.to_string_lossy().contains(':'))
        };
        let (paths, odd): (Vec<_>, Vec<_>) = paths.into_iter().partition(is_plain);
        self.open.tabs.open(paths);
        if !odd.is_empty() {
            let refused = |path| {
                let why = Unopened::Format(FormatError::NotKyftopo);
                (path, NotOpened { why, spare: None })
            };
            let all = odd.into_iter().map(refused).collect();
            self.asking.refuse(Refused { all, asked });
        }
    }

    /// Fait une action des fichiers ou des onglets, pour l'onglet que l'on regarde.
    pub(super) fn act_on_files(&mut self, action: Action, ctx: &Context) {
        let now = self.open.now(ctx);
        ctx.request_repaint();
        let Some(shown) = self.open.shown() else {
            return;
        };
        match action {
            Action::Open => self.ask_windows(Purpose::Open, ctx),
            Action::Save => {
                keep_name(ctx, &mut self.rename, self.open.session_mut());
                self.rename.close();
                match self.open.tabs.save(shown, now) {
                    Save::Underway => {}
                    Save::Where => self.ask_windows(Purpose::SaveAs(shown), ctx),
                    Save::ReadOnly => self.notices.tell(file_texts::read_only(), shown),
                }
            }
            Action::SaveAs => {
                keep_name(ctx, &mut self.rename, self.open.session_mut());
                self.rename.close();
                self.ask_windows(Purpose::SaveAs(shown), ctx);
            }
            Action::New | Action::CloseTab | Action::ReopenTab | Action::NextTab | Action::PreviousTab => {
                self.leave_plan(ctx);
                let tabs = &mut self.open.tabs;
                match action {
                    Action::New => _ = tabs.add(now),
                    Action::CloseTab => tabs.close(shown, now),
                    Action::ReopenTab => tabs.reopen(now),
                    _ => tabs.show_next(action == Action::NextTab, now),
                }
            }
            Action::TabEarlier | Action::TabLater => {
                let Some(rank) = self.open.tabs.rank(shown) else {
                    return;
                };
                let rank = if action == Action::TabLater {
                    rank + 1
                } else {
                    rank.saturating_sub(1)
                };
                self.open.tabs.place(shown, rank);
            }
            _ => {}
        }
    }

    /// Ouvre un modèle ou un exemple dans un onglet de plus. Le modèle, lui, ne change jamais.
    pub(super) fn start_from(&mut self, sample: Sample, ctx: &Context) {
        let now = self.open.now(ctx);
        self.leave_plan(ctx);
        self.open.tabs.add_from(sample.document(), now);
    }

    /// Ouvre une fenêtre de Windows, si aucune ne l'est déjà.
    fn ask_windows(&mut self, purpose: Purpose, ctx: &Context) {
        if self.files.asked.is_some() {
            return;
        }
        let folder = |work| self.open.tabs.suggested(work);
        let wanted = match purpose {
            Purpose::Open => Wanted::Files,
            Purpose::Find(work) => Wanted::One(folder(work).0),
            Purpose::SaveAs(work) => {
                let (folder, name) = folder(work);
                Wanted::Place(folder, name)
            }
        };
        let (sender, answer) = channel();
        self.files.asked = Some((purpose, answer));
        let ctx = ctx.clone();
        self.files.dialogs.choose(
            wanted,
            Box::new(move |paths| {
                // Plus personne n'écoute si la fenêtre s'est fermée.
                let _ = sender.send(paths);
                ctx.request_repaint();
            }),
        );
    }

    /// Fait ce que dit la réponse d'une fenêtre de Windows, si elle est arrivée.
    fn answered(&mut self, ctx: &Context, now: Duration) {
        let Some((purpose, answer)) = &self.files.asked else {
            return;
        };
        let purpose = *purpose;
        let paths = match answer.try_recv() {
            Ok(paths) => paths,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Vec::new(),
        };
        self.files.asked = None;
        ctx.request_repaint();
        match purpose {
            Purpose::Open => self.open_paths(paths),
            Purpose::SaveAs(work) => {
                if let Some(path) = paths.first() {
                    self.open.tabs.save_as(work, path, now);
                    self.files.is_leaving = false;
                }
            }
            Purpose::Find(work) => {
                if let Some(path) = paths.into_iter().next() {
                    self.open.tabs.find(work, path);
                }
            }
        }
    }

    /// Le bouton d'un bandeau, d'un message ou d'un refus, pour cet onglet.
    pub(super) fn press(&mut self, button: Button, work: Work, ctx: &Context) {
        let now = self.open.now(ctx);
        ctx.request_repaint();
        match button {
            Button::SaveAs(_) => {
                keep_name(ctx, &mut self.rename, self.open.session_mut());
                self.rename.close();
                self.ask_windows(Purpose::SaveAs(work), ctx);
            }
            Button::Retry => self.open.tabs.retry(work, now),
            Button::Choose => self.open.tabs.choose(work, Choice::Again, now),
            Button::Find => self.ask_windows(Purpose::Find(work), ctx),
            Button::Reopen => self.act_on_files(Action::ReopenTab, ctx),
            Button::Open => self.ask_windows(Purpose::Open, ctx),
        }
    }

    /// Ce que demande la rangée des onglets.
    pub(super) fn act_on_tabs(&mut self, asks: Vec<strip::Ask>, ctx: &Context) {
        let now = self.open.now(ctx);
        for ask in asks {
            ctx.request_repaint();
            match ask {
                strip::Ask::Show(work) => {
                    if self.open.shown() != Some(work) {
                        self.leave_plan(ctx);
                        self.open.tabs.show(work, now);
                    }
                }
                strip::Ask::Close(work) => {
                    if self.open.shown() == Some(work) {
                        self.leave_plan(ctx);
                    }
                    self.open.tabs.close(work, now);
                }
                strip::Ask::CloseOthers(work) => {
                    self.leave_plan(ctx);
                    self.open.tabs.show(work, now);
                    let others = self.open.tabs.all().iter().map(Tab::work);
                    for other in others.filter(|other| *other != work).collect::<Vec<_>>() {
                        self.open.tabs.close(other, now);
                    }
                }
                strip::Ask::New => self.act_on_files(Action::New, ctx),
                strip::Ask::Reopen => self.act_on_files(Action::ReopenTab, ctx),
                strip::Ask::Place(work, rank) => self.open.tabs.place(work, rank),
                strip::Ask::CopyPath(work) => {
                    let path = self.open.tabs.get(work).and_then(|tab| tab.keeping().path());
                    if let Some(path) = path {
                        ctx.copy_text(shown_path(path).display().to_string());
                        self.say(Notice {
                            name: None,
                            text: "Chemin copié.".to_owned(),
                            undoes: None,
                        });
                    }
                }
                strip::Ask::Reveal(work) => {
                    let path = self.open.tabs.get(work).and_then(|tab| tab.keeping().path());
                    if let Some(path) = path {
                        self.files.dialogs.reveal(&shown_path(path));
                    }
                }
            }
        }
    }

    /// Le bandeau du schéma que l'on regarde, mis en page.
    pub(super) fn banner(&self, ui: &Ui) -> Option<Banner> {
        let now = self.open.now(ui.ctx());
        let tab = self.open.tabs.shown()?;
        let banner = self.open.dated(|clock| file_texts::banner(tab, now, clock));
        banner::say(ui, banner.as_ref());
        banner.map(|banner| Banner::new(ui, banner))
    }

    /// La rangée des onglets, et le titre de la fenêtre.
    pub(super) fn show_tabs(&mut self, ui: &Ui, palette: &Palette) {
        let now = self.open.now(ui.ctx());
        self.files.looks = self.looks(now);
        let open = &self.open;
        let bubble = |tab: &Tab| {
            let line = open.dated(|clock| file_texts::line(tab, now, clock));
            strip::bubble(tab, line)
        };
        let asks = self.files.strip.show(ui, palette, &open.tabs, now, &bubble);
        self.act_on_tabs(asks, ui.ctx());
        if ui.input(|input| !input.raw.hovered_files.is_empty()) {
            strip::drop_here(ui, palette);
        }
        let name = self.open.tabs.shown().map(Tab::name).unwrap_or_default();
        let title = format!("{name} – kyfTopo");
        if title != self.files.title {
            ui.ctx().send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.files.title = title;
        }
    }

    /// La question ou le refus à l'écran, et ce qu'on y répond.
    pub(super) fn show_asking(&mut self, ui: &Ui, palette: &Palette) {
        let ctx = ui.ctx();
        let now = self.open.now(ctx);
        let question = self.open.tabs.question(now);
        let asked = question.map(|question| {
            let asked = self.asked_text(&question);
            (question, asked)
        });
        let (open, asking) = (&self.open, &mut self.asking);
        let answer = open.dated(|clock| asking.show(ui, palette, asked, clock));
        let Some(answer) = answer else { return };
        ctx.request_repaint();
        let tabs = &mut self.open.tabs;
        match answer {
            Answer::CloseAnyway(work) => {
                self.leave_plan(ctx);
                // Si rien d'autre ne la retient, la fenêtre se ferme dès l'image suivante.
                let _ = self.open.tabs.close_anyway(work, now);
            }
            Answer::Elsewhere(work) => {
                tabs.stay(now);
                self.files.is_leaving = false;
                self.ask_windows(Purpose::SaveAs(work), ctx);
            }
            Answer::Stay => {
                tabs.stay(now);
                self.files.is_leaving = false;
            }
            Answer::Replace => tabs.replace(now),
            Answer::KeepOther => tabs.keep_other(),
            Answer::Choose(work, choice) => tabs.choose(work, choice, now),
            Answer::Spare(rank) => {
                let refused = self.asking.refusal();
                let one = refused.and_then(|refused| refused.all.get_mut(rank));
                if let Some((path, refused)) = one
                    && let Some(spare) = refused.spare.take()
                {
                    let path = path.clone();
                    self.leave_plan(ctx);
                    self.open.tabs.open_spare(&path, spare, now);
                }
                self.asking.done();
            }
            Answer::Read(button) => {
                let refused = self.asking.done();
                match button {
                    Some(Button::Retry) => {
                        let all = refused.into_iter().flat_map(|refused| refused.all);
                        let paths = all.map(|(path, _)| path).collect();
                        self.open_paths(paths);
                    }
                    Some(Button::Open) => self.ask_windows(Purpose::Open, ctx),
                    _ => {}
                }
            }
        }
    }

    fn asked_text(&self, question: &Question) -> Asked {
        let empty = Asked {
            title: String::new(),
            text: String::new(),
        };
        match question {
            Question::Leave(work) => {
                let name = self.open.tabs.get(*work).map(Tab::name).unwrap_or_default();
                file_texts::leave(&name)
            }
            Question::Replace(_, path) => file_texts::replace(path),
            Question::Conflict(work) => match self.open.tabs.get(*work) {
                Some(tab) => self.open.dated(|clock| file_texts::conflict(tab, clock)),
                None => empty,
            },
        }
    }

    /// La fenêtre qui attend les réponses de celles de Windows.
    pub(super) fn stand_over(&mut self, frame: &eframe::Frame) {
        self.files.dialogs.stand_over(frame);
    }
}
