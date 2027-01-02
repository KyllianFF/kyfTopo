//! Ce que la fenêtre fait des fichiers et des onglets : les touches, les questions, la fermeture, et ce qui va et vient du disque.
//! Les règles sont dans [`kyf_app::tabs`], les phrases dans [`kyf_app::file_texts`].

use super::{App, Sample, drawings, drop_objects};
use crate::asking::{self, Answer, Refused};
use crate::banner::{self, Banner};
use crate::bar::{self, Bars, EDGE, FileState};
use crate::calls::Calls;
use crate::dialogs::{Dialogs, Wanted};
use crate::exporting;
use crate::importing;
use crate::input;
use crate::meter::Meter;
use crate::search::Search;
use crate::settings::Settings;
use crate::slide::{self, Slide};
use crate::store::Store;
use crate::strip;
use crate::theme::Palette;
use crate::title::{self, Title};
use crate::widgets::announce;
use eframe::egui::{self, Context, Event, Ui, ViewportCommand};
use kyf_app::exporting::{Format, Subject, Writer, texts as export_texts};
use kyf_app::file_texts::{self, Asked, Button};
use kyf_app::files::{
    Folders, FormatError, Leaving, LeftoverId, Lock, NotOpened, RecentId, Reply, State, Unopened, Work,
    shown_path,
};
use kyf_app::settings::Change;
use kyf_app::settings::{Ending, LAST_WAIT};
use kyf_app::shortcuts::{self, Action, Chord};
use kyf_app::tabs::{Choice, Event as Told, Question, Save, Tab};
use kyf_app::texts::Notice;

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

/// Le temps laissé au disque quand la fenêtre se ferme : tout est déjà gardé, il ne reste qu'à finir.
const LAST: Duration = Duration::from_secs(2);
/// Après ce temps sans toucher au clavier, une question peut le prendre : sinon, la touche suivante y répondrait. Le second vaut dans
/// un champ.
const QUIET: [Duration; 2] = [Duration::from_secs(1), Duration::from_secs(3)];
/// Le même temps après un clic : le second d'un double clic y répondrait.
const DOUBLE: Duration = Duration::from_millis(500);
/// Après ce temps sans rien toucher, un nom ouvert ou un câble en main ne retient plus une question.
const LONG: Duration = Duration::from_secs(10);
/// Le temps, en secondes, pendant lequel un bandeau ressort.
const RECALL: f64 = 1.2;
/// Le disque répond parfois dans l'instant : on relève alors sa réponse sans attendre l'image suivante. Ce nombre de fois au plus.
const TURNS: usize = 6;

/// À quoi sert ce que l'utilisateur choisit dans la fenêtre de Windows.
#[derive(Clone, Copy, PartialEq)]
enum Purpose {
    Open,
    Import,
    SaveAs(Work),
    Find(Work),
    Export(Format),
    /// Le fichier d'une ligne des récents, qui n'est plus à sa place.
    FindRecent(RecentId),
    /// Le dossier par défaut des réglages.
    Folder,
}

/// Ce que l'utilisateur vient de faire, pour ne pas poser une question au milieu.
#[derive(Default)]
struct Hands {
    /// La dernière image lue : une fenêtre réduite rend toujours la même.
    pass: Option<u64>,
    /// La dernière fois que l'on a tapé quelque chose.
    typed: Option<Duration>,
    /// Le dernier clic.
    clicked: Option<Duration>,
    /// Le dernier signe de vie, souris comprise.
    moved: Option<Duration>,
    /// Il vient de demander quelque chose au disque, et n'a rien fait depuis : il en attend la réponse, question comprise.
    demands: bool,
    /// Depuis quand une question attend.
    waits: Option<Duration>,
}

impl Hands {
    /// À lire une fois par image, avant que chacun ne prenne ses touches.
    fn read(&mut self, ctx: &Context, now: Duration) {
        let pass = Some(ctx.cumulative_pass_nr());
        if std::mem::replace(&mut self.pass, pass) == pass {
            return;
        }
        ctx.input(|input| {
            for event in &input.events {
                self.moved = Some(now);
                match event {
                    // Un raccourci avec Ctrl ne répond à aucune question.
                    Event::Text(_) | Event::Paste(_) => self.typed = Some(now),
                    Event::Key {
                        pressed: true,
                        modifiers,
                        ..
                    } if !modifiers.command && !is_held(event) => self.typed = Some(now),
                    Event::PointerButton { pressed, .. } => {
                        self.clicked = Some(now);
                        self.demands &= !pressed;
                        continue;
                    }
                    _ => continue,
                }
                self.demands = false;
            }
        });
    }
}

/// Ce qui concerne les fichiers, d'une image à l'autre.
pub(super) struct Files {
    pub(super) dialogs: Box<dyn Dialogs>,
    /// Une fenêtre de Windows est ouverte : à quoi elle sert, et d'où viendra la réponse.
    asked: Option<(Purpose, Receiver<Vec<PathBuf>>)>,
    pub(super) title_bar: Title,
    /// Les onglets dont la vue reste à cadrer.
    fresh: Vec<Work>,
    /// Le nom à proposer pour l'export, et le dernier fichier exporté.
    export_name: String,
    exported: Option<PathBuf>,
    /// Ce qui avait le clavier avant l'import ou l'export que l'on voit.
    before_import: Option<Option<egui::Id>>,
    /// Ce qui le reprend à l'image suivante.
    keyboard_back: Option<egui::Id>,
    /// Si ce n'est plus là, il va au menu de kyfTopo.
    or_more: bool,
    /// Celui qui se voit à la dernière image.
    shown: Option<Work>,
    /// kyfTopo a le clavier.
    is_active: bool,
    /// kyfTopo se ferme dès que tout est gardé.
    is_leaving: bool,
    /// Plus rien ne retient la fenêtre.
    is_done: bool,
    /// L'heure de la dernière image.
    now: Duration,
    /// La question de la fermeture est déjà à l'écran.
    is_asking: bool,
    /// La fenêtre doit passer devant. Vrai quand, réduite, on lui a déjà dit de se rouvrir.
    comes: Option<bool>,
    hands: Hands,
    /// Ce que le disque a répondu pendant un geste, et qui montrerait un autre schéma.
    kept: VecDeque<Reply>,
    /// Les fichiers déposés pendant que l'on présente, à ouvrir ensuite.
    pub(super) dropped: Vec<PathBuf>,
    /// Ce qui est arrivé, et reste à dire.
    told: Vec<Told>,
    /// Où en étaient les onglets à la dernière image.
    looks: Vec<(Work, State, bool)>,
    /// La place faite aux bandeaux.
    slide: Slide,
    /// Le schéma en lecture seule que l'on vient d'essayer de modifier, et depuis quand son bandeau ressort.
    recalled: Option<(Work, Option<Lock>, Option<f64>)>,
    /// Le titre de la fenêtre.
    title: String,
}

impl Files {
    pub(super) fn new(dialogs: Box<dyn Dialogs>) -> Self {
        Self {
            dialogs,
            asked: None,
            title_bar: Title::default(),
            fresh: Vec::new(),
            export_name: String::new(),
            exported: None,
            before_import: None,
            keyboard_back: None,
            or_more: false,
            shown: None,
            is_active: true,
            is_leaving: false,
            is_done: false,
            now: Duration::ZERO,
            is_asking: false,
            comes: None,
            hands: Hands::default(),
            kept: VecDeque::new(),
            dropped: Vec::new(),
            told: Vec::new(),
            looks: Vec::new(),
            slide: Slide::default(),
            recalled: None,
            title: String::new(),
        }
    }

    /// Vrai pendant que le bandeau ressort. Un lecteur d'écran entend alors pourquoi rien n'a changé.
    pub(super) fn stands_out(&mut self, ui: &Ui) -> bool {
        let now = ui.input(|input| input.time);
        let shown = self.shown;
        let since = self
            .recalled
            .as_mut()
            .map(|(_, _, since)| *since.get_or_insert(now));
        let left = since.map_or(0.0, |since| since + RECALL - now);
        self.recalled
            .take_if(|(work, ..)| left <= 0.0 || Some(*work) != shown);
        let stands_out = self.recalled.is_some();
        if stands_out {
            ui.ctx().request_repaint_after_secs(left as f32);
        }
        let why = self
            .recalled
            .as_ref()
            .map(|(_, lock, _)| file_texts::read_only(*lock));
        let text = why.map_or_else(String::new, |why| why.text);
        announce(ui, "lecture seule", ui.max_rect().min, &text);
        stands_out
    }
}

impl App {
    /// Emploie un autre disque et d'autres fenêtres que ceux de Windows, pour les essais.
    pub fn with_outside(mut self, store: Box<dyn Store>, dialogs: Box<dyn Dialogs>) -> Self {
        self.open.store = store;
        self.files.dialogs = dialogs;
        self
    }

    /// La barre de titre est celle de la fenêtre, avec ses trois boutons, ou bien Windows garde la sienne.
    pub fn draw_window(&mut self, is_ours: bool) {
        self.files.title_bar.is_ours = is_ours;
    }

    /// La barre de titre, pour ce que Windows en demande.
    pub fn title_bar(&mut self) -> &mut Title {
        &mut self.files.title_bar
    }

    /// Écoute les autres lancements.
    pub fn set_calls(&mut self, calls: Calls, ctx: &Context) {
        self.calls = calls;
        self.calls.listen(ctx);
    }

    /// Emploie un autre disque, pour les essais.
    pub fn set_store(&mut self, store: Box<dyn Store>) {
        self.open.store = store;
    }

    /// Lit les dessins à importer ailleurs que sur le disque, pour les essais.
    pub fn set_drawings(&mut self, source: kyf_app::import::Source) {
        self.asking.import.set_source(source);
    }

    /// Écrit les exports autrement que sur le disque du poste, pour les essais.
    pub fn set_exports(&mut self, writer: Writer) {
        self.asking.export.set_writer(writer);
    }

    /// Lit les réglages de ces dossiers, et y garde ceux que l'on change. Avant la première image.
    pub fn set_settings(&mut self, folders: &Folders, ctx: &Context) {
        self.settings = Settings::start(folders, ctx);
        self.give_settings();
        self.say_lost_settings();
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
        self.files.now = now;
        self.settings.follow(ctx);
        self.tell_unsaved();
        self.files.hands.read(ctx, now);
        let is_active = ctx.input(|input| input.viewport().focused.unwrap_or(input.focused));
        if std::mem::replace(&mut self.files.is_active, is_active) != is_active {
            self.open.tabs.activate(is_active, now);
        }
        self.answered(ctx, now);
        self.keep_returned();
        // En pleine fermeture, un appel attend : il la retiendra au dernier moment, ou sera servi si elle s'arrête.
        if !self.files.is_leaving && !self.files.is_done && self.calls.receive() {
            self.files.comes = Some(false);
        }
        let wanted = ctx.input(|input| input.viewport().close_requested());
        if wanted && !self.files.is_done {
            self.let_gone_go();
            self.begin_leaving(ctx, now);
        }
        self.exchange(ctx, now);
        self.home.date_drafts(&self.open.tabs, || self.open.date());
        if let Some(tab) = self.open.tabs.shown().filter(|_| !self.home.is_open()) {
            self.home.come_from(tab);
        }
        // Une question ou un enregistrement ailleurs a arrêté la fermeture : la croix la redemandera.
        let all = self.open.tabs.all();
        if !all.is_empty() && !all.iter().any(|tab| tab.keeping().is_closing()) {
            self.files.is_leaving = false;
            if wanted && !self.files.is_done {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            }
        }
        if self.files.is_leaving {
            self.leave_or_wait(ctx, now, wanted);
        }
        self.settle();
        self.hear();
        self.tick_drawings(ctx, now);
        self.seek(ctx);
        if self.carries && self.tools.placing().is_none() {
            self.carries = false;
            self.catalog.close();
        }
    }

    /// À la fin de chaque image : ce qui vient de changer part tout de suite vers le disque, et se verra à la suivante.
    pub(super) fn turn_again(&mut self, ctx: &Context) {
        let now = self.open.now(ctx);
        // Le champ a déjà pris ce qui est tapé à cette image : le nom que l'on garderait maintenant l'aurait deux fois.
        ctx.input_mut(|input| {
            let is_typed =
                |event: &Event| matches!(event, Event::Text(_) | Event::Paste(_) | Event::Key { .. });
            input.events.retain(|event| !is_typed(event));
        });
        self.exchange(ctx, now);
        let is_new = self.settle() | self.hear();
        self.tick_drawings(ctx, now);
        let is_new = is_new | self.seek(ctx);
        if is_new || self.looks(now) != self.files.looks {
            ctx.request_repaint();
        }
    }

    /// Pose ce qui est à demander dès que cela ne gêne personne : une touche destinée à autre chose y répondrait. Vrai si une question
    /// vient d'arriver.
    fn seek(&mut self, ctx: &Context) -> bool {
        // Devant un public, rien ne se demande : la question reste due, et vient à la sortie.
        if self.presenting().is_some() {
            return false;
        }
        let now = self.open.now(ctx);
        let question = self.question(now);
        let waits = self.asking.waits(question.as_ref(), &self.open.tabs);
        let since = waits.then(|| *self.files.hands.waits.get_or_insert(now));
        self.files.hands.waits = since;
        let Some(since) = since else {
            return self.asking.turn(question, &self.open.tabs, false, false);
        };
        let left = self.patience(ctx, now, since);
        let is_time = left == Some(Duration::ZERO);
        let is_answer = self.files.is_leaving || self.files.hands.demands;
        let asks = is_time || is_answer && self.is_still(ctx);
        // Ce qu'un arrêt a laissé ne répond à aucune demande, et se dit une fois les fichiers ouverts.
        let is_loaded = self.open.tabs.is_opening() == 0 || now >= since + LONG;
        let resumes = is_time && is_loaded && !self.files.is_leaving;
        let is_new = self.asking.turn(question, &self.open.tabs, asks, resumes);
        if is_new {
            self.make_way(ctx);
        } else if let Some(left) = left {
            let left = if left.is_zero() {
                (since + LONG).saturating_sub(now)
            } else {
                left
            };
            if !left.is_zero() {
                ctx.request_repaint_after(left);
            }
        }
        is_new
    }

    /// La barre de titre ne se voit pas : rien n'y est à Windows, et ce qu'elle dirait ne réveille pas la fenêtre.
    pub(super) fn hide_title(&mut self, ctx: &Context) {
        self.files.looks = self.looks(self.open.now(ctx));
        self.files.title_bar.hide();
    }

    fn looks(&self, now: Duration) -> Vec<(Work, State, bool)> {
        let all = self.open.tabs.all().iter();
        all.map(|tab| (tab.work(), tab.state(now), tab.keeping().has_copy()))
            .collect()
    }

    /// Laisse le disque finir, et attend aussi les réglages : ce que font [`Self::leave_files`], puis le programme.
    pub fn finish_files(&mut self) {
        self.leave_files();
        self.ending().wait(LAST_WAIT, &|| false);
    }

    /// De quoi attendre les réglages qui restent à écrire, une fois la fenêtre partie.
    pub fn ending(&self) -> Ending {
        self.settings.ending()
    }

    /// Laisse le disque finir avec les fichiers, deux secondes au plus. Les réglages s'écrivent encore : la fenêtre ne les attend pas.
    pub(super) fn leave_files(&mut self) {
        self.settings.leave();
        let nowhere = Box::new(crate::store::Nowhere::new(false));
        let store = std::mem::replace(&mut self.open.store, nowhere);
        let (tabs, is_done, now) = (&mut self.open.tabs, self.files.is_done, self.files.now);
        // Un arrêt venu d'ailleurs, comme celui de Windows, garde toutes les copies de reprise.
        store.finish(LAST, &mut |reply| {
            if !is_done {
                return Vec::new();
            }
            tabs.receive(reply, now);
            tabs.tick(now).into_iter().collect()
        });
    }

    /// Vrai si une question ou un refus est posé : il passe avant tout le reste.
    pub(super) fn asks(&self) -> bool {
        self.asking.is_open()
    }

    /// Vrai si kyfTopo se ferme, ou l'est déjà.
    pub(super) fn leaves(&self) -> bool {
        self.files.is_leaving || self.files.is_done
    }

    /// Vrai si le schéma que l'on voit est celui de l'image d'avant.
    pub(super) fn is_same_plan(&self) -> bool {
        self.files.shown == self.open.shown()
    }

    /// Vrai si aucun geste n'est en cours, et si rien d'autre n'a la parole.
    fn is_still(&self, ctx: &Context) -> bool {
        let has_hands = self.tools.is_busy() || ctx.input(|input| input.pointer.any_down());
        !(has_hands || self.files.asked.is_some() || self.files.is_done || self.meter.running())
    }

    /// Combien de temps attendre encore pour poser une question qui attend depuis `since`. `None` : la fin du geste.
    fn patience(&self, ctx: &Context, now: Duration, since: Duration) -> Option<Duration> {
        if !self.is_still(ctx) {
            return None;
        }
        let hands = &self.files.hands;
        // Le clavier reste souvent dans la recherche : on n'y écrit pas pour autant.
        let is_field = self.keyboard.is_some_and(|(_, is_field)| is_field);
        let typed = hands.typed.map(|typed| typed + QUIET[usize::from(is_field)]);
        let clicked = hands.clicked.map(|clicked| clicked + DOUBLE);
        let holds = self.has_hands()
            || self.tools.swaps().is_some()
            || self.rename.is_open()
            || self.writing.is_open()
            || self.properties.is_typing()
            || self.relation_bar.is_typing()
            || self.insert.is_open()
            || egui::Popup::is_any_open(ctx);
        let long = hands.moved.map_or(since, |moved| moved.max(since)) + LONG;
        let until = if holds {
            long
        } else {
            typed.max(clicked).unwrap_or_default().min(long)
        };
        Some(until.saturating_sub(now))
    }

    /// Une question vient d'arriver : le nom qui s'écrivait est gardé, et rien d'ouvert ne reste sous elle.
    fn make_way(&mut self, ctx: &Context) {
        self.keep_typing(ctx);
        self.insert.close();
        self.search.close();
        egui::Popup::close_all(ctx);
    }

    /// La croix de la fenêtre. Ce qui est en train de se faire est d'abord gardé.
    pub(super) fn begin_leaving(&mut self, ctx: &Context, now: Duration) {
        if std::mem::replace(&mut self.files.is_leaving, true) {
            return;
        }
        self.files.hands.demands = true;
        self.keep_typing(ctx);
        if self.holds_window(ctx) {
            self.files.is_leaving = false;
            return;
        }
        drop_objects(ctx, &mut self.tools, self.open.desk());
        self.open.tabs.quit(now);
    }

    /// Ferme si tout est gardé. Sinon retient la fenêtre : une image de plus dira où l'on en est.
    ///
    /// Windows qui s'arrête ne passe pas par ici : il n'attend aucune réponse. Les copies de reprise sont là pour cela.
    fn leave_or_wait(&mut self, ctx: &Context, now: Duration, wanted: bool) {
        if self.open.tabs.is_ready_to_quit(now) {
            if !self.calls.leave(ctx) {
                // Un double clic au même instant : le programme lancé compte sur cette fenêtre, et s'est déjà arrêté.
                self.open.tabs.stay(now);
                (self.files.is_leaving, self.files.comes) = (false, Some(false));
                if wanted {
                    ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                }
                self.exchange(ctx, now);
                return;
            }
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
            // Demandée depuis la barre des tâches, la fenêtre est peut-être réduite, ou derrière une autre.
            self.files.comes = Some(false);
            ctx.request_repaint();
        }
        self.files.is_asking = asks;
    }

    /// La fenêtre est attendue : elle passera devant.
    pub(super) fn call_window(&mut self) {
        self.files.comes = Some(false);
    }

    /// Vrai quand c'est le moment de demander le premier plan à Windows : une fois par appel. Une fenêtre réduite se rouvre d'abord,
    /// à sa taille d'avant.
    pub fn comes(&mut self, ctx: &Context) -> bool {
        let Some(is_rising) = self.files.comes else {
            return false;
        };
        let (is_small, is_active) = ctx.input(|input| {
            let window = input.viewport();
            (window.minimized == Some(true), window.focused == Some(true))
        });
        if is_small {
            if !is_rising {
                self.files.comes = Some(true);
                ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                ctx.request_repaint();
            }
            return false;
        }
        self.files.comes = None;
        !is_active
    }

    /// Passe devant, comme on vient de le demander. Si Windows refuse, la fenêtre clignote dans la barre des tâches, sans insister.
    pub fn come(&mut self, ctx: &Context, frame: &eframe::Frame) {
        if self.comes(ctx) && !self.files.dialogs.come_front(frame) {
            let calm = egui::UserAttentionType::Informational;
            ctx.send_viewport_cmd(ViewportCommand::RequestUserAttention(calm));
        }
    }

    /// Relève les réponses du disque, et lui envoie ce qui est dû. N'attend rien.
    pub(super) fn exchange(&mut self, ctx: &Context, now: Duration) {
        // Les fichiers confiés par un autre lancement, comme ceux que l'on dépose : une question passe d'abord.
        let is_free = !self.meter.running() && !self.asks() && self.presenting().is_none();
        if !self.files.is_leaving && !self.files.is_done && is_free {
            let called = self.calls.take();
            if !called.is_empty() {
                // Personne ne vient de les demander ici : un refus attend la fin de la frappe.
                let demands = self.files.hands.demands;
                self.open_paths(called);
                self.files.hands.demands = demands;
            }
            let dropped = std::mem::take(&mut self.files.dropped);
            if !dropped.is_empty() {
                self.open_paths(dropped);
            }
        }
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
            while let Some(reply) = self.next_reply(is_free) {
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

    /// La réponse du disque à lire. Un geste tenu appartient au schéma qui se voit : ce qui en montrerait un autre attend qu'il
    /// finisse, et ce qui le suit pour le même travail aussi. Le reste passe : un travail bien gardé doit se savoir.
    fn next_reply(&mut self, is_free: bool) -> Option<Reply> {
        let kept = &mut self.files.kept;
        if is_free && let Some(reply) = kept.pop_front() {
            return Some(reply);
        }
        while let Some(reply) = self.open.store.receive() {
            let is_after = kept.iter().any(|one| one.work() == reply.work());
            if is_free || !is_after && !self.open.disturbs(&reply) {
                return Some(reply);
            }
            kept.push_back(reply);
        }
        None
    }

    /// Le schéma que l'on regarde va peut-être changer : ce qui est en main est à lui. Un nom qui s'écrit est gardé.
    pub(super) fn leave_plan(&mut self, ctx: &Context) {
        self.tidying.close();
        self.let_go();
        self.keep_typing(ctx);
        self.put_away();
        self.tools.disarm(self.open.session_mut());
        // Le menu des ports et le tiroir ont pu faire glisser le plan.
        let work = self.open.shown();
        self.ports.give_back(work, self.open.session_mut());
        self.drawer.give_back(work, self.open.session_mut());
        // L'essai mène la vue : elle est rendue au schéma que l'on quitte.
        self.finish(false);
        self.hide_history(ctx);
    }

    /// Si un autre schéma se voit depuis la dernière image, tout ce qui était à l'ancien repart de zéro. Vrai alors.
    fn settle(&mut self) -> bool {
        // Le dernier onglet fermé mène à l'accueil.
        if self.open.tabs.all().is_empty() && !self.files.is_leaving && !self.files.is_done {
            self.arrive_home(true);
        }
        let events: Vec<Told> = self.open.tabs.events().collect();
        for event in events {
            if matches!(event, Told::Said(_, kyf_app::tabs::Notice::AlreadyOpen(_))) {
                self.home.close();
                self.drop_settings();
            }
            match event {
                Told::Arrived(work) => {
                    // Un schéma qui arrive se voit. Un schéma vide, lui, se demande : voir `act_on_files`.
                    let tab = self.open.tabs.get(work);
                    if tab.is_some_and(|tab| !tab.is_blank()) {
                        self.home.close();
                        self.drop_settings();
                    }
                    self.files.fresh.push(work);
                }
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
        let has_hands = self.has_hands();
        if self.tools.is_busy() || has_hands || self.tools.swaps().is_some() {
            self.tools.reset();
        }
        self.put_away();
        self.carries = false;
        (self.drawings, self.drawn) = (drawings(self.session().document()), None);
        self.canvas.reset();
        self.search = Search::default();
        self.notices.clear();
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
                Told::Said(work, notice) => {
                    self.notices.tell(&notice, work);
                }
                Told::NotOpened(all, asked) => {
                    // Un schéma de kyfRev, de draw.io ou de Visio se reconnaît à son contenu, et s'importe. Un fichier protégé y dit quoi faire.
                    let is_drawing =
                        |(_, refused): &(PathBuf, NotOpened)| matches!(refused.why, Unopened::Foreign(_));
                    let (drawings, all): (Vec<_>, Vec<_>) = all.into_iter().partition(is_drawing);
                    let asked = asked.saturating_sub(drawings.len());
                    self.asking
                        .import
                        .read(drawings.into_iter().map(|(path, _)| path));
                    if !all.is_empty() {
                        self.asking.refuse(Refused { all, asked });
                    }
                }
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
        let (ctx, is_page) = (ui.ctx(), self.preferences.is_open());
        let is_home = self.home.is_open() && !is_page;
        let mut actions = Vec::new();
        // Ce qui suit Ctrl+F à la même image est pour le champ, qui n'est pas encore là.
        let (mut finds, mut typed) = (false, String::new());
        ctx.input_mut(|input| {
            input.events.retain(|event| {
                if let Event::Text(text) = event
                    && finds
                {
                    typed.push_str(text);
                    return false;
                }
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
                // L'accueil a sa propre recherche.
                let is_ours = |action: Action| action.is_for_files() || action == Action::Find && !is_home;
                let Some(line) = line.filter(|line| is_ours(line.action)) else {
                    return true;
                };
                finds |= line.action == Action::Find;
                if !repeat || line.repeats {
                    actions.push(line.action);
                }
                false
            });
        });
        let dropped = ctx.input(|input| input.raw.dropped_files.clone());
        if self.asks() {
            shield(ctx);
        } else if is_home || is_page {
            // Le clavier revient à une ligne quand son menu se ferme : la touche qui y a choisi ne l'ouvre pas.
            ctx.input_mut(|input| input.events.retain(|event| !is_held(event)));
        }
        let dropped: Vec<PathBuf> = dropped.iter().map(|file| file.path().to_owned()).collect();
        if !dropped.is_empty() && self.asking.import.is_choosing() {
            self.files.hands.demands = true;
            self.asking.import.read(plain(dropped).0);
            ctx.request_repaint();
            return;
        }
        // Pendant une lecture ou sur un compte rendu, il attend son tour, comme celui d'un second lancement.
        if !dropped.is_empty() && self.asking.shows_import() {
            self.open_paths(dropped);
            ctx.request_repaint();
            return;
        }
        if self.asks() || self.tools.is_busy() || self.meter.running() {
            return;
        }
        if !dropped.is_empty() {
            self.open_paths(dropped);
            ctx.request_repaint();
        }
        for action in actions {
            egui::Popup::close_all(ctx);
            if action == Action::Find && self.preferences.is_open() {
                self.preferences.find(&typed);
                ctx.request_repaint();
            } else if action == Action::Find {
                self.find(ctx, &typed);
            } else {
                self.act_on_files(action, ctx);
            }
        }
    }

    /// Ouvre ces fichiers, chacun dans son onglet.
    pub(super) fn open_paths(&mut self, paths: Vec<PathBuf>) {
        self.files.hands.demands = true;
        let asked = paths.len();
        let (paths, odd) = plain(paths);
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
        self.files.hands.demands = true;
        ctx.request_repaint();
        if action == Action::Settings {
            return self.turn_settings(ctx);
        }
        // Dans les paramètres non plus. Changer d'onglet ramène à celui que l'on regardait.
        if self.preferences.is_open() {
            match action {
                Action::Open => {}
                Action::New | Action::ReopenTab => self.drop_settings(),
                Action::NextTab | Action::PreviousTab => {
                    if self.open.shown().is_some() {
                        self.drop_settings();
                        self.home.close();
                    }
                    return;
                }
                _ => return,
            }
        }
        // Sur l'accueil, aucun schéma ne se voit : rien ne s'y enregistre, et rien ne s'y ferme.
        let is_home = self.home.is_open();
        if is_home {
            match action {
                Action::Open => {}
                Action::New | Action::ReopenTab => self.home.close(),
                Action::NextTab | Action::PreviousTab => {
                    if self.open.shown().is_some() {
                        self.home.close();
                    }
                    return;
                }
                _ => return,
            }
        }
        let shown = self.open.shown();
        match action {
            Action::Open => return self.ask_windows(Purpose::Open, ctx),
            Action::New => {
                self.leave_plan(ctx);
                self.open.tabs.add(now);
                return;
            }
            Action::ReopenTab => {
                self.leave_plan(ctx);
                self.open.tabs.reopen(now);
                return;
            }
            _ => {}
        }
        let Some(shown) = shown else {
            return;
        };
        match action {
            Action::Save => {
                self.keep_typing(ctx);
                self.rename.close();
                match self.open.tabs.save(shown, now) {
                    Save::Underway | Save::Past => {}
                    Save::Where => self.ask_windows(Purpose::SaveAs(shown), ctx),
                    Save::ReadOnly => self.stay_locked(shown, ctx),
                }
            }
            // Ce que l'on voit n'est pas ce qui s'écrirait.
            Action::SaveAs
                if self
                    .open
                    .tabs
                    .history()
                    .is_some_and(|history| history.chosen().is_some()) => {}
            Action::SaveAs => {
                self.keep_typing(ctx);
                self.rename.close();
                self.ask_windows(Purpose::SaveAs(shown), ctx);
            }
            Action::CloseTab | Action::NextTab | Action::PreviousTab => {
                self.leave_plan(ctx);
                if action == Action::CloseTab {
                    self.close_tabs(vec![shown], now, ctx);
                } else {
                    self.open.tabs.show_next(action == Action::NextTab, now);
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
        // Un schéma vide intact lui laisse sa place, comme à un fichier que l'on ouvre.
        let blank = self.open.tabs.shown().filter(|tab| tab.is_blank());
        let blank = blank.map(Tab::work);
        let tabs = &mut self.open.tabs;
        let work = tabs.add_named(sample.document(), sample.name(), now);
        if let Some(blank) = blank {
            if let Some(rank) = tabs.rank(blank) {
                tabs.place(work, rank);
            }
            tabs.close(blank, now);
        }
    }

    /// « Importer un schéma… » : la fenêtre qui fait choisir un fichier.
    pub(super) fn import(&mut self, ctx: &Context) {
        self.make_way(ctx);
        self.files.hands.demands = true;
        self.asking.import.begin();
        ctx.request_repaint();
    }

    /// « Exporter… » : le schéma que l'on regarde, tel qu'il est.
    pub(super) fn export(&mut self, ctx: &Context) {
        self.make_way(ctx);
        self.files.hands.demands = true;
        let Some(tab) = self.open.tabs.shown() else { return };
        let subject = Subject {
            saving: tab.session().saving(),
            name: tab.name(),
        };
        let today = self.open.dated(|clock| export_texts::day(clock.now));
        self.asking.export.set_day(today);
        let following = tab.session().followed();
        self.asking
            .export
            .begin(subject, tab.keeping().secrecy(), following);
        ctx.request_repaint();
    }

    /// Les fichiers des schémas ouverts, maintenant, et ceux des schémas fermés que l'on peut rouvrir.
    fn open_files(&self) -> Vec<PathBuf> {
        let tabs = &self.open.tabs;
        let open = tabs.all().iter().filter_map(|tab| tab.keeping().path());
        open.chain(tabs.closed_files()).map(PathBuf::from).collect()
    }

    /// Montre le dernier fichier exporté dans son dossier.
    pub(super) fn reveal_export(&mut self) {
        if let Some(path) = &self.files.exported {
            self.files.dialogs.reveal(&shown_path(path));
        }
    }

    /// Avance l'import et l'export, et dit ce que l'export a donné.
    fn tick_drawings(&mut self, ctx: &Context, now: Duration) {
        self.asking.import.tick(ctx, now);
        match self.asking.export.tick(ctx) {
            Some(exporting::Told::Written(path, done, kept)) => {
                self.notices.exported(export_texts::done(&path, &done));
                self.files.exported = Some(path);
                // Le papier, le cartouche, la légende et l'auteur valent pour la prochaine fois.
                if let Some(kept) = kept.filter(|kept| *kept != self.settings.now().sheets) {
                    self.change(Change::Sheets(kept), ctx);
                }
            }
            Some(exporting::Told::Lost(path)) => {
                self.notices.warn(export_texts::lost(&path));
            }
            None => {}
        }
    }

    /// Ouvre une fenêtre de Windows, si aucune ne l'est déjà.
    fn ask_windows(&mut self, purpose: Purpose, ctx: &Context) {
        if self.files.asked.is_some() {
            return;
        }
        let folder = |work| self.open.tabs.suggested(work);
        let wanted = match purpose {
            Purpose::Open => Wanted::Files,
            Purpose::Import => Wanted::Drawings,
            Purpose::Find(work) => Wanted::One(folder(work).0),
            Purpose::FindRecent(id) => {
                let recent = self.open.tabs.recents().get(id);
                Wanted::One(recent.and_then(|recent| Some(shown_path(&recent.path).parent()?.to_owned())))
            }
            Purpose::SaveAs(work) => {
                let (folder, name) = folder(work);
                Wanted::Place(folder, name)
            }
            Purpose::Export(format) => {
                let folder = self.open.shown().and_then(|work| folder(work).0);
                Wanted::Export(folder, self.files.export_name.clone(), format)
            }
            Purpose::Folder => Wanted::Folder(self.settings.now().folder.clone()),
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

    /// Fait choisir le dossier par défaut.
    pub(super) fn choose_folder(&mut self, ctx: &Context) {
        self.ask_windows(Purpose::Folder, ctx);
    }

    /// Rend le clavier à ce qui l'avait, dès que cela se dessine de nouveau. `or_more` : si ce n'est plus là, il va au menu de kyfTopo.
    pub(super) fn give_back_keyboard(&mut self, id: egui::Id, or_more: bool) {
        (self.files.keyboard_back, self.files.or_more) = (Some(id), or_more);
    }

    /// Fait chercher le fichier de cette ligne.
    pub(super) fn find_recent(&mut self, id: RecentId, ctx: &Context) {
        self.ask_windows(Purpose::FindRecent(id), ctx);
    }

    /// Ce que l'on vient de demander aura sa réponse tout de suite, question comprise.
    pub(super) fn expect_answer(&mut self) {
        self.files.hands.demands = true;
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
            Purpose::Import => {
                self.files.hands.demands = true;
                self.asking.import.read(plain(paths).0);
            }
            Purpose::SaveAs(work) => {
                if let Some(path) = paths.first() {
                    self.files.hands.demands = true;
                    self.open.tabs.save_as(work, path, now);
                    self.files.is_leaving = false;
                }
            }
            Purpose::Export(_) => {
                if let Some(path) = paths.first() {
                    self.files.hands.demands = true;
                    let open = self.open_files();
                    self.asking.export.place(ctx, path, open);
                }
            }
            Purpose::Folder => {
                let folder = paths.into_iter().next();
                if let Some(folder) = folder.filter(|folder| folder.is_absolute()) {
                    self.change(Change::Folder(Some(folder)), ctx);
                }
            }
            Purpose::Find(work) => {
                if let Some(path) = paths.into_iter().next() {
                    self.files.hands.demands = true;
                    self.open.tabs.find(work, path);
                }
            }
            Purpose::FindRecent(id) => {
                if let Some(path) = paths.into_iter().next() {
                    self.files.hands.demands = true;
                    self.open.tabs.find_recent(id, path);
                }
            }
        }
    }

    /// Le bouton d'un bandeau, d'un message ou d'un refus, pour cet onglet.
    pub(super) fn press(&mut self, button: Button, work: Work, ctx: &Context) {
        let now = self.open.now(ctx);
        self.files.hands.demands = true;
        ctx.request_repaint();
        match button {
            // Fermé depuis : le message est resté, mais il n'y a plus rien à enregistrer.
            Button::SaveAs(_) if self.open.tabs.get(work).is_none() => {}
            Button::SaveAs(_) => {
                // C'est le schéma qui s'enregistre : la version que l'on regarde lui rend sa place.
                self.hide_history(ctx);
                self.keep_typing(ctx);
                self.rename.close();
                self.ask_windows(Purpose::SaveAs(work), ctx);
            }
            Button::Retry => self.open.tabs.retry(work, now),
            Button::Choose => self.open.tabs.choose(work, Choice::Again, now),
            Button::Find => self.ask_windows(Purpose::Find(work), ctx),
            Button::Reopen => self.act_on_files(Action::ReopenTab, ctx),
            Button::Open => self.ask_windows(Purpose::Open, ctx),
            Button::Restore => self.open.tabs.restore(now),
            // Fermé depuis : il n'y a plus rien à voir.
            Button::Show if self.open.tabs.get(work).is_some() => {
                self.act_on_tabs(vec![strip::Ask::Show(work)], ctx);
            }
            Button::GoBack => {
                self.open.tabs.go_back(now);
                self.versions.note(self.open.tabs.history());
            }
            Button::OpenBeside => {
                // Avant de fermer l'écran : c'est la version que l'on regarde.
                self.open.tabs.open_beside(now);
                self.open.tabs.hide_history(now);
            }
            // Les autres répondent à une question : voir [`App::reply`].
            _ => {}
        }
    }

    /// Ce que demande la rangée des onglets.
    pub(super) fn act_on_tabs(&mut self, asks: Vec<strip::Ask>, ctx: &Context) {
        let now = self.open.now(ctx);
        for ask in asks {
            self.files.hands.demands = true;
            ctx.request_repaint();
            match ask {
                strip::Ask::Show(work) => {
                    self.drop_settings();
                    self.home.close();
                    if self.open.shown() != Some(work) {
                        self.leave_plan(ctx);
                        self.open.tabs.show(work, now);
                    }
                }
                strip::Ask::Close(work) => {
                    if self.open.shown() == Some(work) {
                        self.leave_plan(ctx);
                    }
                    self.close_tabs(vec![work], now, ctx);
                }
                strip::Ask::CloseOthers(work) => {
                    self.leave_plan(ctx);
                    self.open.tabs.show(work, now);
                    let others = self.open.tabs.all().iter().map(Tab::work);
                    let others = others.filter(|other| *other != work).collect();
                    self.close_tabs(others, now, ctx);
                }
                strip::Ask::New => self.act_on_files(Action::New, ctx),
                strip::Ask::Reopen => self.act_on_files(Action::ReopenTab, ctx),
                strip::Ask::Place(work, rank) => self.open.tabs.place(work, rank),
                strip::Ask::CopyPath(work) => {
                    let path = self.open.tabs.get(work).and_then(|tab| tab.keeping().path());
                    if let Some(path) = path.map(std::path::Path::to_owned) {
                        self.copy_path(&path, ctx);
                    }
                }
                strip::Ask::Press(button, work) => self.press(button, work, ctx),
                strip::Ask::Reveal(work) => {
                    let path = self.open.tabs.get(work).and_then(|tab| tab.keeping().path());
                    if let Some(path) = path {
                        self.files.dialogs.reveal(&shown_path(path));
                    }
                }
            }
        }
    }

    /// Copie ce chemin, et le dit.
    pub(super) fn copy_path(&mut self, path: &std::path::Path, ctx: &Context) {
        ctx.copy_text(shown_path(path).display().to_string());
        self.say(Notice {
            before: "",
            name: None,
            text: file_texts::PATH_COPIED.to_owned(),
            undoes: None,
            removes: false,
        });
    }

    /// Dit que ce schéma ne se modifie pas. Son bandeau le dit déjà, avec le même bouton : il ressort un instant.
    pub(super) fn stay_locked(&mut self, work: Work, ctx: &Context) {
        let now = self.open.now(ctx);
        let tab = self.open.tabs.get(work);
        if let Some(State::ReadOnly(lock)) = tab.map(|tab| tab.state(now)) {
            self.files.recalled = Some((work, Some(lock), None));
        } else {
            // Un autre ennui a pris la place du bandeau.
            self.notices.remind(file_texts::read_only(None), work);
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

    /// Montre la recherche sous la loupe, avec ce qui a déjà été tapé. L'écran des versions n'en a pas.
    pub(super) fn find(&mut self, ctx: &Context, typed: &str) {
        if self.open.tabs.history().is_none() {
            self.keep_typing(ctx);
            self.insert.close();
            self.search.open(typed);
            ctx.request_repaint();
        }
    }

    /// Où en est le fichier du schéma que l'on regarde, pour le menu de kyfTopo.
    pub(super) fn file_state(&self, ctx: &Context) -> FileState {
        let now = self.open.now(ctx);
        let Some(tab) = self.open.tabs.shown() else {
            return FileState::default();
        };
        FileState {
            file: self.open.dated(|clock| file_texts::line(tab, now, clock)),
            saves: [file_texts::save_line(tab), file_texts::save_as_line(tab, now)],
            has_versions: self.open.tabs.has_history(tab.work()),
            is_locked: tab.keeping().lock().is_some(),
        }
    }

    /// L'en-tête, et le titre que Windows montre ailleurs. `has_plan` : un schéma se voit, avec ses boutons. `menu` : les lignes du menu
    /// de kyfTopo. Rend ce que demandent les boutons du schéma.
    pub(super) fn show_title(
        &mut self,
        ui: &Ui,
        palette: &Palette,
        has_plan: bool,
        menu: Option<title::Lines<'_>>,
    ) -> Vec<bar::Ask> {
        let is_still = has_plan && self.tidying.holds(self.session()).is_some();
        if !has_plan || is_still || self.asks() {
            self.search.close();
        }
        let now = self.open.now(ui.ctx());
        self.files.looks = self.looks(now);
        let shown = self.open.tabs.shown();
        let saved = shown.map(|tab| self.open.dated(|clock| file_texts::short(tab, now, clock)));
        let saved = saved.unwrap_or_default();
        let (points, types) = (self.review.points(), self.is_typing());
        let open = &self.open;
        let bubble = |tab: &Tab| {
            let line = open.dated(|clock| file_texts::line(tab, now, clock));
            strip::Bubble::new(tab, line)
        };
        let see = title::See {
            strip: strip::See {
                palette,
                tabs: &open.tabs,
                now,
                bubble: &bubble,
                is_active: self.files.is_active,
            },
            plan: has_plan.then(|| title::Plan {
                session: open.session(),
                search: &mut self.search,
                saved: &saved,
                types,
                addresses: self.addressing.is_open(),
                reviews: self.review.is_open(),
                points,
                is_still,
            }),
            has_gear: self.home.is_open() && !self.preferences.is_open(),
            menu,
        };
        let asks = self.files.title_bar.show(ui, see, self.asking.is_open());
        let mut asked = Vec::new();
        for ask in asks {
            match ask {
                title::Ask::Home => self.go_home(ui.ctx()),
                title::Ask::Find if self.search.close() => ui.ctx().request_repaint(),
                title::Ask::Find | title::Ask::Search => self.find(ui.ctx(), ""),
                title::Ask::Settings => self.turn_settings(ui.ctx()),
                title::Ask::Tab(ask) => self.act_on_tabs(vec![ask], ui.ctx()),
                title::Ask::Bar(ask) => asked.push(ask),
            }
        }
        if ui.input(|input| !input.raw.hovered_files.is_empty()) {
            strip::drop_here(ui, palette);
        }
        let name = self
            .open
            .tabs
            .shown()
            .filter(|_| !self.home.is_open())
            .map(Tab::name);
        let name = if self.preferences.is_open() {
            Some(kyf_app::settings::page::NAME.to_owned())
        } else {
            name
        };
        let title = name.map_or_else(|| "kyfTopo".to_owned(), |name| format!("{name} – kyfTopo"));
        if title != self.files.title {
            ui.ctx().send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.files.title = title;
        }
        asked
    }

    /// La question ou le refus à l'écran, et ce qu'on y répond.
    pub(super) fn show_asking(&mut self, ui: &Ui, palette: &Palette) {
        let ctx = ui.ctx();
        let now = self.open.now(ctx);
        let question = self.question(now);
        let question = question.filter(|question| self.asking.poses(question));
        let asked = question.and_then(|question| {
            let asked = self.asked_text(&question)?;
            Some((question, asked))
        });
        let (open, asking) = (&self.open, &mut self.asking);
        // Le clavier revient d'où il venait, si l'import n'a mené à rien : à l'image d'après, car egui le refuse encore à ce qui était
        // derrière la fenêtre.
        if let Some(before) = self.files.keyboard_back.take()
            && !asking.is_open()
        {
            if std::mem::take(&mut self.files.or_more) && ctx.read_response(before).is_none() {
                self.files.title_bar.enters = Some(title::Enter::Menu);
                ctx.request_repaint();
            } else {
                ctx.memory_mut(|memory| memory.request_focus(before));
            }
        }
        if asking.has_file() && self.files.before_import.is_none() {
            self.files.before_import = Some(ctx.memory(|memory| memory.focused()));
        }
        let answer = open.dated(|clock| asking.show(ui, palette, asked, &open.tabs, clock));
        if !asking.has_file()
            && let Some(Some(before)) = self.files.before_import.take()
            && !matches!(answer, Some(Answer::Import(importing::Answer::Keep(_))))
            && ctx.read_response(before).is_some()
        {
            self.files.keyboard_back = Some(before);
            ctx.request_repaint();
        }
        let Some(answer) = answer else { return };
        ctx.request_repaint();
        match answer {
            Answer::Question(question, button) => self.reply(&question, button, ctx),
            Answer::Recovery(decided) => self.recover(&decided, ctx),
            Answer::Setting(button) => self.answer_setting(button, ctx),
            Answer::Import(importing::Answer::Choose) => {
                self.files.hands.demands = true;
                self.ask_windows(Purpose::Import, ctx);
            }
            Answer::Export(exporting::Answer::Place(name, format)) => {
                self.files.hands.demands = true;
                self.files.export_name = name;
                self.ask_windows(Purpose::Export(format), ctx);
            }
            Answer::Export(exporting::Answer::Again(order)) => {
                let open = self.open_files();
                self.asking.export.again(ctx, *order, open);
            }
            Answer::Import(importing::Answer::Keep(kept)) => {
                self.files.hands.demands = true;
                self.asking.export.spare(kept.path.clone());
                self.leave_plan(ctx);
                self.open.tabs.import(kept, now);
            }
            Answer::Import(importing::Answer::Stopped(others)) => {
                let notice = Notice {
                    before: "",
                    name: None,
                    text: kyf_app::import::texts::unread(others),
                    undoes: None,
                    removes: false,
                };
                let version = self.session().version();
                self.notices.say(notice, version);
            }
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
                // Les autres versions gardées restent à portée.
                let left = self.asking.refusal();
                if !left.is_some_and(|left| left.all.iter().any(|(_, one)| one.spare.is_some())) {
                    self.asking.done();
                }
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

    /// Fait ce que dit ce bouton, à cette question.
    fn reply(&mut self, question: &Question, button: Button, ctx: &Context) {
        let now = self.open.now(ctx);
        let work = question.work();
        let tabs = &mut self.open.tabs;
        match button {
            Button::Lose => {
                self.leave_plan(ctx);
                // Si rien d'autre ne la retient, la fenêtre se ferme dès l'image suivante.
                let _ = self.open.tabs.close_anyway(work, now);
            }
            Button::TextBack | Button::CopyText(_) | Button::LoseText(_) => {
                self.answer_text(button, now, ctx)
            }
            Button::Stay => {
                tabs.stay(now);
                self.files.is_leaving = false;
            }
            Button::Erase | Button::EraseKept | Button::EraseFile => {
                if let Question::Erase(doomed) = question {
                    self.notices.withdraw(RecentId::of(doomed.path()));
                }
                tabs.erase(now);
            }
            Button::KeepFile => tabs.spare(),
            Button::Cancel if matches!(question, Question::Erase(_) | Question::NoBin(_)) => tabs.spare(),
            // C'est le schéma qui s'écrit : la version que l'on regarde lui rend sa place, et sa vue.
            Button::Replace => {
                self.hide_history(ctx);
                self.open.tabs.replace(now);
            }
            Button::InClear => {
                self.hide_history(ctx);
                self.open.tabs.accept_in_clear(now);
            }
            Button::Cancel if matches!(question, Question::Unprotected(..)) => tabs.refuse_in_clear(),
            Button::Cancel => tabs.keep_other(),
            Button::Pick(choice) => tabs.choose(work, choice, now),
            // Enregistrer ailleurs, ou sous un autre nom : la question n'a plus lieu d'être.
            Button::SaveAs(_) => {
                match question {
                    Question::Leave(_) => {
                        tabs.stay(now);
                        self.files.is_leaving = false;
                    }
                    Question::Unprotected(..) => tabs.refuse_in_clear(),
                    _ => tabs.keep_other(),
                }
                self.press(button, work, ctx);
            }
            _ => {}
        }
    }

    /// Reprend, ouvre à côté ou écarte chacun de ces travaux. Le premier de la liste se voit.
    fn recover(&mut self, decided: &[(LeftoverId, Button)], ctx: &Context) {
        if decided.is_empty() {
            return;
        }
        let now = self.open.now(ctx);
        self.leave_plan(ctx);
        let tabs = &mut self.open.tabs;
        let (mut first, mut files) = (None, Vec::new());
        for (id, button) in decided {
            if *button == Button::SetAside {
                tabs.set_aside(*id);
                continue;
            }
            let is_beside = *button == Button::Both;
            let mut left = tabs.leftovers().iter();
            let path = left
                .find(|left| left.id == *id)
                .and_then(|left| left.note.path.clone());
            let work = tabs.take(*id, is_beside, now);
            first = first.or(work);
            files.extend(path.filter(|_| is_beside));
        }
        if let Some(first) = first {
            tabs.show(first, now);
        }
        // Le fichier d'à côté arrive dans son onglet. S'il y est déjà, c'est lui qui se montre.
        self.open_paths(files);
    }

    fn asked_text(&self, question: &Question) -> Option<Asked> {
        let tab = |work: &Work| self.open.tabs.get(*work);
        Some(match question {
            Question::Leave(work) => file_texts::leave(tab(work)?),
            Question::Text { .. } => self.refused_texts.asked(),
            Question::Unprotected(work, _) => file_texts::unprotected(tab(work)?),
            Question::Replace(_, path) => file_texts::replace(path),
            Question::NoBin(doomed) => file_texts::no_bin(doomed),
            Question::Erase(doomed) => file_texts::erase(doomed),
            Question::Conflict(work) => {
                let tab = tab(work)?;
                self.open.dated(|clock| file_texts::conflict(tab, clock))
            }
        })
    }

    /// Fait place au bandeau, ou reprend cette place. Vrai tant que le plan bouge pour lui.
    pub(super) fn slide(&mut self, ui: &Ui, bars: &Bars, bare: &Bars) -> bool {
        let Some(work) = self.open.shown() else {
            return false;
        };
        let now = slide::Now {
            time: ui.input(|input| input.time),
            lasts: f64::from(ui.style().animation_time) * 2.0,
            under: f64::from(bare.top() - EDGE),
            space: f64::from(bars.top() - bare.top()),
            is_held: self.tools.is_busy() || self.meter.running(),
        };
        let moves = self.files.slide.turn(work, self.open.session_mut(), &now);
        if moves {
            ui.ctx().request_repaint();
        }
        let tabs = &self.open.tabs;
        self.files.slide.keep(|work| tabs.get(work).is_some());
        moves
    }

    /// La fenêtre qui attend les réponses de celles de Windows.
    pub(super) fn stand_over(&mut self, frame: &eframe::Frame) {
        self.files.dialogs.stand_over(frame);
    }
}

/// Les fichiers, puis ce qui n'en est pas : « nom:flux » désigne un contenu caché dans un fichier, jamais un schéma.
fn plain(paths: Vec<PathBuf>) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let is_plain = |path: &PathBuf| {
        let name = path.file_name();
        path.has_root() && name.is_some_and(|name| !name.to_string_lossy().contains(':'))
    };
    paths.into_iter().partition(is_plain)
}

/// Entrée ou Espace restée enfoncée : elle a déjà fait ce qu'on lui demandait.
fn is_held(event: &Event) -> bool {
    let Event::Key {
        key, repeat: true, ..
    } = event
    else {
        return false;
    };
    matches!(key, egui::Key::Enter | egui::Key::Space)
}

/// Rien ne répond derrière une question, sauf les boutons de la fenêtre : ni ce que presse un lecteur d'écran, qui se passe de la
/// souris, ni une touche restée enfoncée depuis la question d'avant.
fn shield(ctx: &Context) {
    let mut own = asking::nodes(ctx);
    own.extend(title::nodes());
    ctx.input_mut(|input| {
        input.events.retain(|event| match event {
            Event::AccessKitActionRequest(request) => own.contains(&request.target_node),
            Event::Key {
                key: egui::Key::Enter | egui::Key::Space | egui::Key::Escape,
                repeat: true,
                ..
            } => false,
            _ => true,
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le bouton d'un message dure plus que son onglet : fermé, il n'a plus rien à enregistrer.
    #[test]
    fn enregistrer_sous_ne_fait_rien_pour_un_onglet_ferme() {
        let ctx = Context::default();
        let mut app = App::with(Sample::Siege, String::new());
        let own = app.open.shown().unwrap();
        for (work, asks) in [(Work::start(), false), (own, true)] {
            app.press(Button::SaveAs("Enregistrer sous…"), work, &ctx);
            assert_eq!(app.files.asked.is_some(), asks);
        }
    }
}
