//! L'enregistrement d'un schéma : quand écrire, quoi, et ce qu'on peut en dire.
//!
//! Un automate, un par schéma. Il ne touche aucun disque et n'a aucune horloge : on lui dit ce qui arrive et quand, il rend des
//! demandes et des avis. L'heure est un temps écoulé depuis un moment quelconque, toujours le même.
//!
//! Trois règles tiennent tout :
//!
//! - **« Enregistré » se prouve.** Il faut la réponse du disque, pour l'état qui est à l'écran.
//! - **Le fichier et la copie de reprise partent ensemble**, sur deux fils. La copie ne s'en va que contre la preuve que le fichier a
//!   le même travail.
//! - **Une seule demande à la fois** au fil des fichiers. Ce qui change pendant ce temps part ensuite, dans son dernier état.

use super::jobs::{
    Failure, FileJob, FileReply, Found, Lock, NotOpened, Overwrite, Place, RecoveryJob, RecoveryReply,
};
use super::{Note, Saving};
use crate::plan::Version;
use crate::session::Session;
use kyf_model::Document;
use kyf_storage::{Cause, Fingerprint, Outside, Pace, Saved, Secrecy, Work};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const fn seconds(count: u64) -> Duration {
    Duration::from_secs(count)
}

/// Entre deux essais, quand le fichier est tenu, absent ou injoignable.
const SOON: Duration = seconds(2);
/// Ensuite, s'il est absent ou injoignable depuis [`PATIENCE`] ; et toujours, si le disque est plein ou refuse.
const LATER: Duration = seconds(30);
const PATIENCE: Duration = seconds(60);
/// Un fichier tenu depuis ce temps mérite une phrase. Avant, un mot suffit.
const HELD_LONG: Duration = seconds(30);
/// Entre deux contrôles du schéma que l'on regarde.
const WATCH: Duration = seconds(10);
/// Un travail qui n'est nulle part depuis ce temps se dit, même si aucun disque n'a répondu.
const UNKEPT: Duration = seconds(10);
/// Une copie de reprise qui ne se laisse pas retirer : autant d'autres essais. Ensuite, elle attend le prochain enregistrement.
const RETIRES: u32 = 3;
/// À la fermeture, ce qu'on laisse au fichier, puis à la copie de reprise.
const CLOSING: Duration = seconds(2);
const CLOSING_DRAFT: Duration = seconds(4);

/// Où en est un schéma, pour son onglet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Pas encore de fichier.
    NoFile,
    /// Le fichier a ce qui est à l'écran : écrit et relu.
    Saved,
    /// Une modification attend d'être écrite.
    Modified,
    /// Elle s'écrit, ou le fichier se relit.
    Writing,
    /// On regarde seulement.
    ReadOnly(Lock),
    /// L'écriture n'aboutit pas.
    Trouble(Trouble),
    /// Ni le fichier ni la copie de reprise n'ont le travail.
    Unkept,
}

/// Pourquoi l'écriture n'aboutit pas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// Un autre programme tient le fichier. Vrai si cela dure.
    Held(bool),
    /// Le dossier ne répond pas.
    Unreachable,
    /// Le fichier n'est plus là. Il n'est jamais recréé.
    Missing,
    /// Il a changé ailleurs, et ici aussi. Vrai si le choix est remis à plus tard.
    Changed(bool),
    /// Le disque est plein.
    Full,
    /// Tout autre refus.
    Refused,
}

/// Si un onglet peut se fermer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leaving {
    /// Oui : son travail est dans le fichier, ou dans la copie de reprise.
    Ready,
    /// Pas encore : une écriture finit.
    Wait,
    /// Seulement si l'utilisateur accepte de tout perdre.
    Ask,
}

/// Ce que l'automate demande autour de lui.
pub(crate) enum Effect {
    /// Au disque.
    Demand(FileJob),
    /// Aux copies de reprise.
    Recovery(RecoveryJob),
    /// Le fichier contient maintenant ce document, ou plus rien de ce travail : à dire à la session.
    Kept(Option<Arc<Document>>),
    /// Le schéma se modifie, ou non.
    Freeze(bool),
    /// Le fichier a une autre version : elle prend la place de celle de l'onglet, à la même vue.
    Replace(Box<Session>),
    /// Rouvert, il laisse la place à un autre onglet, qui a maintenant son fichier.
    GiveWay(Work),
    /// À dire à l'utilisateur.
    Say(Said),
}

/// Ce qui se dit une fois.
pub(crate) enum Said {
    /// Ctrl+S a sa réponse.
    Saved,
    /// Relu : il a changé ailleurs.
    Reloaded,
    /// Une demande de l'utilisateur a échoué. Rien n'a changé.
    Failed(Failure),
    /// Un fichier porte déjà ce nom.
    Exists(PathBuf, Fingerprint),
    /// Un autre onglet a ce fichier.
    TakenBy(Work),
    /// La version du disque ne se lit pas.
    NotOpened(Box<NotOpened>),
    /// L'original était chiffré par Windows, la copie ne l'est pas.
    InClear,
}

/// Une demande de l'utilisateur, faite dès que le fil des fichiers est libre.
enum Wish {
    As(PathBuf, Overwrite),
    Beside,
    Mine,
    Theirs,
    Find(PathBuf),
}

/// Ce qu'on attend du fil des fichiers, en plus d'une écriture.
enum Asked {
    Check,
    Confirm,
    /// Pour cette version de l'onglet. Vrai si l'utilisateur l'a choisi.
    Theirs(Version, bool),
    Find,
    Show,
}

/// Une écriture en route.
struct Run {
    saving: Saving,
    /// Pour le fichier, vrai si l'utilisateur a choisi où : un échec ne touche pas celui d'avant. Pour la copie, vrai si elle porte
    /// un travail remplacé depuis par celui du disque.
    is_elsewhere: bool,
    /// La première modification faite depuis.
    later: Option<Duration>,
}

/// Une des deux écritures : le fichier, ou la copie de reprise.
#[derive(Default)]
struct Writer {
    pace: Pace,
    run: Option<Run>,
    /// La première modification qui n'est pas écrite.
    behind: Option<Duration>,
    /// Écrire sans attendre la fin du rythme.
    at_once: bool,
}

impl Writer {
    fn changed(&mut self, now: Duration) {
        self.pace.changed(now);
        self.behind.get_or_insert(now);
        if let Some(run) = &mut self.run {
            run.later.get_or_insert(now);
        }
    }

    /// Ce qui est écrit suffit.
    fn nothing_left(&mut self) {
        self.pace.nothing_left();
        self.at_once = false;
        if self.run.is_none() {
            self.behind = None;
        }
    }

    /// L'heure de la prochaine écriture. `None` s'il n'y a rien à écrire, ou si une écriture est en route.
    fn next(&self) -> Option<Duration> {
        let next = self.pace.next()?;
        Some(if self.at_once { Duration::ZERO } else { next })
    }

    fn is_due(&self, now: Duration) -> bool {
        self.next().is_some_and(|due| due <= now)
    }

    fn start(&mut self, saving: Saving, is_elsewhere: bool, now: Duration) {
        self.pace.started(now);
        self.at_once = false;
        self.run = Some(Run {
            saving,
            is_elsewhere,
            later: None,
        });
    }

    fn succeed(&mut self) -> Option<Run> {
        self.pace.succeeded();
        self.at_once &= self.pace.next().is_some();
        let run = self.run.take()?;
        self.behind = run.later;
        Some(run)
    }

    /// Ce qui attend, ou attendra la fin de l'écriture en route, part dès que possible.
    fn hurry(&mut self) {
        self.at_once = self.run.is_some() || self.pace.next().is_some();
    }
}

/// Une panne en cours, et la suite.
struct Broken {
    kind: Trouble,
    /// Ce que le fichier contient, s'il a changé ailleurs.
    found: Option<Fingerprint>,
    failure: Failure,
    since: Duration,
    /// Le prochain essai. `None` : c'est à l'utilisateur de choisir.
    retry: Option<Duration>,
}

/// La copie de reprise, telle qu'on la connaît.
#[derive(Default)]
struct Copy {
    /// Vrai s'il y en a peut-être une sur le disque.
    exists: bool,
    /// Le dernier échec, tant qu'aucune écriture n'a réussi depuis.
    failure: Option<Failure>,
    /// Vrai une fois qu'une écriture a réussi, tant qu'aucune n'a échoué et que la copie n'est pas retirée.
    works: bool,
    /// Combien d'écritures sont parties, et combien l'étaient au dernier retrait demandé.
    sent: u64,
    retired_at: Option<u64>,
    /// Le numéro du travail de la dernière écriture partie.
    holds: u64,
    /// Vrai si le fichier a prouvé qu'il a ce travail-là, ou un plus récent. Son retrait a pu réussir même si le disque dit non : ne
    /// plus compter sur elle.
    is_leaving: bool,
    /// Combien de fois elle a résisté.
    refusals: u32,
}

/// L'enregistrement d'un schéma.
pub struct Keeping {
    work: Work,
    /// Le nom de l'onglet, sans fichier.
    title: String,
    place: Option<Place>,
    /// Le fichier d'un travail repris, tant qu'il n'a pas été retrouvé, et l'empreinte qu'il doit avoir.
    sought: Option<(PathBuf, Option<String>)>,
    /// S'il est chiffré par le système : sa copie doit l'être aussi.
    secrecy: Secrecy,
    lock: Option<Lock>,
    /// L'état de l'onglet, figé : le même part vers le fichier et vers la copie, donc les mêmes octets.
    current: Saving,
    /// Ce que contient le fichier ; sans fichier, ce qui a été ouvert.
    base: Option<Arc<Document>>,
    /// Vrai si l'état de l'onglet n'est pas `base`.
    changed: bool,
    /// Vrai si une écriture sans réponse a peut-être changé le fichier : lui seul sait ce qu'il contient.
    doubt: bool,
    file: Writer,
    draft: Writer,
    copy: Copy,
    broken: Option<Broken>,
    /// La date du fichier, la dernière fois qu'il avait changé ailleurs.
    theirs_at: Option<Duration>,
    asked: Option<Asked>,
    wish: Option<Wish>,
    /// Le dernier contrôle, si l'on regarde ce schéma.
    watched: Option<Duration>,
    /// Un contrôle demandé.
    look_at: Option<Duration>,
    /// Ctrl+S attend sa réponse.
    is_awaited: bool,
    /// Le début de la fermeture.
    closing: Option<Duration>,
    /// L'utilisateur ferme cet onglet, et non kyfTopo : sans fichier, son travail attendra sans revenir de lui-même.
    is_left: bool,
    /// L'onglet est fermé : plus rien ne part vers le fichier, mais les réponses en route comptent encore.
    is_closed: bool,
    out: Vec<Effect>,
}

impl Keeping {
    /// Un schéma sans fichier. Rien ne s'écrit avant une première modification.
    pub(crate) fn blank(work: Work, title: String, session: &Session) -> Self {
        let current = session.saving();
        Self {
            work,
            title,
            place: None,
            sought: None,
            secrecy: Secrecy::Ordinary,
            lock: None,
            base: Some(Arc::clone(current.document())),
            current,
            changed: false,
            doubt: false,
            file: Writer::default(),
            draft: Writer::default(),
            copy: Copy::default(),
            broken: None,
            theirs_at: None,
            asked: None,
            wish: None,
            watched: None,
            look_at: None,
            is_awaited: false,
            closing: None,
            is_left: false,
            is_closed: false,
            out: Vec::new(),
        }
    }

    /// Un schéma lu dans son fichier.
    pub(crate) fn opened(work: Work, session: &Session, place: Place, lock: Option<Lock>) -> Self {
        Self {
            secrecy: place.secrecy,
            place: Some(place),
            lock,
            ..Self::blank(work, String::new(), session)
        }
    }

    /// Un travail qui n'est dans aucun fichier, ni encore dans aucune copie : la sienne part tout de suite.
    pub(crate) fn loose(
        work: Work,
        title: String,
        session: &Session,
        secrecy: Secrecy,
        now: Duration,
    ) -> Self {
        let mut this = Self::blank(work, title, session);
        this.secrecy = secrecy;
        this.base = None;
        this.changed = true;
        this.draft.changed(now);
        this.draft.hurry();
        this
    }

    /// Un travail repris. Sa copie est encore celle d'un autre lancement : la demande de la prendre part à côté. Un fichier d'origine
    /// n'est cherché que maintenant, sur le geste de l'utilisateur.
    pub(crate) fn resumed(
        work: Work,
        session: &Session,
        note: &Note,
        secrecy: Secrecy,
        now: Duration,
    ) -> Self {
        let mut this = Self::blank(work, note.name.clone(), session);
        this.secrecy = secrecy;
        this.base = None;
        this.changed = true;
        this.copy.exists = true;
        this.copy.works = true;
        this.copy.holds = this.current.version().number();
        // Sa fiche parle encore de l'autre lancement : elle est à refaire, même si le travail ne change pas.
        this.draft.pace.changed(now);
        if let Some(path) = &note.path {
            this.sought = Some((path.clone(), note.fingerprint.clone()));
            this.file.changed(now);
            this.wish = Some(Wish::Find(path.clone()));
        }
        this
    }

    /// Le travail : la clé de l'onglet, du début à la fin.
    pub fn work(&self) -> Work {
        self.work
    }

    /// Où est son fichier, s'il en a un.
    pub fn place(&self) -> Option<&Place> {
        self.place.as_ref()
    }

    /// Le nom de l'onglet.
    pub fn name(&self) -> String {
        self.path().map_or_else(|| self.title.clone(), super::shown_name)
    }

    /// Le chemin de son fichier, retrouvé ou non.
    pub fn path(&self) -> Option<&Path> {
        let sought = self.sought.as_ref().map(|(path, _)| path);
        self.place
            .as_ref()
            .map(|place| &place.path)
            .or(sought)
            .map(|path| &**path)
    }

    /// L'empreinte que ce fichier doit avoir.
    fn known(&self) -> Option<String> {
        let place = self.place.as_ref().map(|place| place.fingerprint.to_string());
        place.or_else(|| self.sought.as_ref()?.1.clone())
    }

    /// La date de l'autre version, quand le fichier a changé ailleurs : depuis le 1er janvier 1970.
    pub fn theirs_at(&self) -> Option<Duration> {
        self.theirs_at
    }

    /// Vrai si l'on attend de pouvoir le fermer.
    pub fn is_closing(&self) -> bool {
        self.closing.is_some()
    }

    /// Vrai si tout son travail est dans son fichier, ou s'il n'en a pas, et que plus rien n'est en route.
    pub(crate) fn is_settled(&self) -> bool {
        self.is_clean() && !self.copy.exists && self.is_idle() && self.draft.run.is_none()
    }

    /// Pourquoi il ne se modifie pas, si c'est le cas.
    pub fn lock(&self) -> Option<Lock> {
        self.lock
    }

    /// Vrai s'il y a une copie de reprise, et que la dernière s'est bien écrite : alors seulement on peut dire que le travail y est.
    pub fn has_copy(&self) -> bool {
        self.copy.works
    }

    /// Le dernier échec du fichier, tant qu'il dure.
    pub fn failure(&self) -> Option<&Failure> {
        self.broken.as_ref().map(|broken| &broken.failure)
    }

    /// Le dernier échec de la copie de reprise, tant qu'il dure.
    pub fn copy_failure(&self) -> Option<&Failure> {
        self.copy.failure.as_ref()
    }

    /// Vrai si le fichier est encore, à coup sûr, celui d'avant.
    pub fn is_intact(&self) -> bool {
        !self.doubt
    }

    /// Vrai si la question « Ce fichier a changé ailleurs » attend une réponse. Elle peut attendre la fin d'un geste.
    pub fn asks_choice(&self) -> bool {
        matches!(&self.broken, Some(broken) if broken.kind == Trouble::Changed(false)) && self.is_idle()
    }

    /// Où il en est.
    pub fn state(&self, now: Duration) -> State {
        if self.is_unkept(now) {
            return State::Unkept;
        }
        if self.path().is_none() {
            return State::NoFile;
        }
        let is_reading = matches!(self.asked, Some(Asked::Theirs(..) | Asked::Find));
        if let Some(broken) = self.broken.as_ref().filter(|_| !is_reading) {
            return State::Trouble(match broken.kind {
                Trouble::Held(_) => Trouble::Held(now.saturating_sub(broken.since) >= HELD_LONG),
                kind => kind,
            });
        }
        if let Some(lock) = self.lock {
            return State::ReadOnly(lock);
        }
        if self.file.run.is_some() || is_reading {
            State::Writing
        } else if self.needs_file() || self.place.is_none() {
            State::Modified
        } else {
            State::Saved
        }
    }

    /// Depuis quand une modification n'est ni dans le fichier, ni dans la copie de reprise.
    pub fn unkept_since(&self) -> Option<Duration> {
        let draft = self.draft.behind?;
        match self.path() {
            Some(_) => Some(draft.max(self.file.behind?)),
            None => Some(draft),
        }
    }

    fn is_unkept(&self, now: Duration) -> bool {
        let has_failed = self.copy.failure.is_some() && (self.path().is_none() || self.broken.is_some());
        self.unkept_since()
            .is_some_and(|since| has_failed || now.saturating_sub(since) >= UNKEPT)
    }

    /// Vrai s'il y a quelque chose à écrire dans le fichier.
    fn needs_file(&self) -> bool {
        self.place.is_some() && self.lock.is_none() && (self.changed || self.doubt)
    }

    /// Vrai si le fichier a tout le travail.
    fn is_clean(&self) -> bool {
        !self.changed && !self.doubt
    }

    /// Vrai si le fil des fichiers n'a rien à nous.
    fn is_idle(&self) -> bool {
        self.file.run.is_none() && self.asked.is_none()
    }

    fn compare(&mut self) {
        let now = self.current.document();
        let is_same = |base: &Arc<Document>| Arc::ptr_eq(base, now) || base == now;
        self.changed = !self.base.as_ref().is_some_and(is_same);
    }

    /// Le schéma a changé. `saving` est son nouvel état ; pendant un déplacement, il n'y en a pas de nouveau.
    pub(crate) fn edited(&mut self, saving: Saving, now: Duration) {
        self.current = saving;
        self.compare();
        let is_clean = self.is_clean();
        if let Some(broken) = self.broken.as_mut().filter(|broken| broken.found.is_some()) {
            // Plus rien n'a changé ici : il n'y a plus à choisir, seulement à relire.
            broken.retry = is_clean.then_some(now);
        }
        if self.changed || self.doubt || self.file.run.is_some() {
            self.draft.changed(now);
            if self.path().is_some() || self.file.run.is_some() {
                self.file.changed(now);
            }
        } else {
            self.file.nothing_left();
            if self.path().is_none() && self.copy.exists {
                // Sans fichier, rien ne prouve que la copie ne sert plus : elle suit.
                self.draft.changed(now);
            } else {
                self.draft.nothing_left();
            }
        }
    }

    /// Changement d'onglet, ou perte du focus : ce qui attend part tout de suite. Une panne garde son rythme.
    pub(crate) fn flush(&mut self) {
        self.draft.hurry();
        if self.broken.is_none() {
            self.file.hurry();
        }
    }

    /// Ctrl+S, avec un fichier : écrit tout de suite, même après une panne, et répond toujours.
    pub(crate) fn save(&mut self, now: Duration) {
        self.is_awaited = true;
        self.postpone(false);
        self.retry(now);
        if self.broken.is_none() && self.is_idle() && !self.needs_file() {
            self.answer();
        }
    }

    /// « Réessayer ».
    pub(crate) fn retry(&mut self, now: Duration) {
        self.flush();
        self.file.hurry();
        if let Some(retry) = self.broken.as_mut().and_then(|broken| broken.retry.as_mut()) {
            *retry = now;
        }
    }

    fn answer(&mut self) {
        if std::mem::take(&mut self.is_awaited) {
            self.out.push(Effect::Say(Said::Saved));
        }
    }

    pub(crate) fn save_as(&mut self, path: PathBuf, overwrite: Overwrite) {
        self.closing = None;
        self.wish = Some(Wish::As(path, overwrite));
    }

    pub(crate) fn find(&mut self, path: PathBuf) {
        self.wish = Some(Wish::Find(path));
    }

    /// « Enregistrer la mienne à côté ». Sans effet s'il n'y a plus de question.
    pub(crate) fn choose_beside(&mut self) {
        self.choose(Wish::Beside);
    }

    /// « Garder la mienne ».
    pub(crate) fn choose_mine(&mut self) {
        self.choose(Wish::Mine);
    }

    /// « Prendre celle du disque ».
    pub(crate) fn choose_theirs(&mut self) {
        self.choose(Wish::Theirs);
    }

    fn choose(&mut self, wish: Wish) {
        if matches!(&self.broken, Some(broken) if broken.found.is_some()) {
            self.wish = Some(wish);
        }
    }

    /// Le choix attendra, ou « Choisir… » le redemande.
    pub(crate) fn postpone(&mut self, later: bool) {
        if let Some(broken) = &mut self.broken
            && broken.found.is_some()
        {
            broken.kind = Trouble::Changed(later);
        }
    }

    /// Regarde ce schéma, ou ne le regarde plus. `now` : on vient d'y revenir, le fichier a pu changer.
    pub(crate) fn watch(&mut self, seen: bool, now: Duration) {
        if !seen {
            self.watched = None;
        } else if self.watched.is_none() {
            self.watched = Some(now);
            self.look_at = Some(now);
        }
    }

    /// L'onglet va se fermer. `is_all` : kyfTopo aussi, et un travail sans fichier reviendra de lui-même.
    pub(crate) fn close(&mut self, is_all: bool, now: Duration) {
        self.flush();
        if self.closing.is_none() {
            self.closing = Some(now);
        }
        self.set_left(!is_all, now);
    }

    /// Sans fichier, la fiche de la copie dit si le travail revient de lui-même : elle seule change.
    fn set_left(&mut self, left: bool, now: Duration) {
        if std::mem::replace(&mut self.is_left, left) != left && self.path().is_none() && self.copy.exists {
            self.draft.pace.changed(now);
            self.draft.at_once = true;
        }
    }

    /// On reste.
    pub(crate) fn stay(&mut self, now: Duration) {
        self.closing = None;
        self.set_left(false, now);
    }

    /// L'onglet est fermé. Rien ne part plus vers le fichier, sauf ce qui est déjà en route.
    pub(crate) fn closed(&mut self) {
        self.is_closed = true;
        self.closing = None;
        self.watched = None;
        self.wish = None;
        self.is_awaited = false;
        if self.place.is_some() {
            self.out.push(Effect::Demand(FileJob::Hide));
        }
    }

    /// Il se rouvre, tel qu'on l'a laissé.
    pub(crate) fn reopened(&mut self, now: Duration) {
        self.is_closed = false;
        self.set_left(false, now);
        if self.place.is_some() {
            // La réponse d'une demande encore en route viendra d'abord : l'ordre est gardé.
            self.ask(Asked::Show, FileJob::Show);
        }
    }

    /// Si l'onglet peut se fermer. D'abord le fichier ; après deux secondes, la copie de reprise suffit ; si aucun des deux n'a le
    /// travail, c'est à l'utilisateur de décider.
    pub fn leaving(&self, now: Duration) -> Leaving {
        let time = self
            .closing
            .map_or(Duration::ZERO, |since| now.saturating_sub(since));
        let file_is_out = self.place.is_none() || self.broken.is_some() || self.lock.is_some();
        if self.place.is_some() && self.file.behind.is_none() && self.is_clean() {
            return Leaving::Ready;
        }
        if self.draft.behind.is_none() {
            return if file_is_out || time >= CLOSING {
                Leaving::Ready
            } else {
                Leaving::Wait
            };
        }
        let draft_is_out = self.copy.failure.is_some() && self.draft.run.is_none();
        if (draft_is_out && (file_is_out || time >= CLOSING)) || time >= CLOSING_DRAFT {
            Leaving::Ask
        } else {
            Leaving::Wait
        }
    }

    /// L'heure où il faudra repasser, sans autre événement. `None` : rien ne presse.
    pub fn wake(&self, now: Duration) -> Option<Duration> {
        if self.is_closed {
            return self.draft.next();
        }
        let is_idle = self.is_idle();
        let retry = self.broken.as_ref().and_then(|broken| broken.retry);
        let file = self.file.next().filter(|_| {
            is_idle && self.needs_file() && self.broken.as_ref().is_none_or(Broken::heeds_changes)
        });
        let watch = self
            .watched
            .filter(|_| is_idle && self.can_look() && !self.is_far());
        let look = self.look_at.filter(|_| is_idle && self.can_look());
        let held = self.broken.as_ref().map(|broken| broken.since + HELD_LONG);
        let unkept = self.unkept_since().map(|since| since + UNKEPT);
        let closing = self.closing.map(|since| {
            since
                + if now < since + CLOSING {
                    CLOSING
                } else {
                    CLOSING_DRAFT
                }
        });
        let coming = [held, unkept, closing].into_iter().flatten();
        let coming = coming.filter(|time| *time > now);
        let due = [
            self.draft.next(),
            file,
            retry.filter(|_| is_idle),
            look,
            watch.map(|last| last + WATCH),
        ];
        due.into_iter().flatten().chain(coming).min()
    }

    fn is_far(&self) -> bool {
        self.place.as_ref().is_some_and(Place::is_far)
    }

    /// Vrai si regarder le fichier a un sens : il est là, et rien d'autre n'est en cours.
    fn can_look(&self) -> bool {
        self.place.is_some() && self.broken.is_none() && !self.needs_file()
    }

    /// Fait ce qui est dû, et rend tout ce que l'automate demande.
    pub(crate) fn act(&mut self, now: Duration) -> Vec<Effect> {
        if self.draft.is_due(now) {
            self.write_draft(now);
        }
        if !self.is_closed && self.is_idle() {
            self.act_on_file(now);
        }
        std::mem::take(&mut self.out)
    }

    fn act_on_file(&mut self, now: Duration) {
        if let Some(wish) = self.wish.take() {
            return self.grant(wish, now);
        }
        if self.place.is_none() {
            // Le fichier d'un travail repris n'était pas là : on le cherche encore.
            if self.is_retry_due(now)
                && let Some((path, known)) = self.sought.clone()
            {
                self.ask(Asked::Find, FileJob::Find(path, known));
            }
            return;
        }
        let can_look = self.look_at.is_none_or(|at| at <= now);
        if let Some(broken) = &self.broken {
            let changed = broken.heeds_changes() && self.file.is_due(now);
            if !(self.is_retry_due(now) || changed) {
                return;
            }
            if self.needs_file() {
                self.write_file(now);
            } else if self.is_clean() {
                self.ask(Asked::Confirm, FileJob::Confirm(self.current.version()));
            } else {
                self.ask(Asked::Check, FileJob::Check);
            }
        } else if self.needs_file() {
            if self.file.is_due(now) {
                self.write_file(now);
            }
        } else if can_look
            && self.is_clean()
            && self.copy.exists
            && self.draft.run.is_none()
            && self.copy.retired_at != Some(self.copy.sent)
        {
            self.look_at = None;
            self.ask(Asked::Confirm, FileJob::Confirm(self.current.version()));
        } else {
            let watch = self.watched.filter(|_| !self.is_far()).map(|last| last + WATCH);
            let due = [self.look_at, watch].into_iter().flatten().min();
            if due.is_some_and(|due| due <= now) {
                self.look_at = None;
                self.watched = self.watched.map(|_| now);
                self.ask(Asked::Check, FileJob::Check);
            }
        }
    }

    fn is_retry_due(&self, now: Duration) -> bool {
        let retry = self.broken.as_ref().and_then(|broken| broken.retry);
        retry.is_some_and(|retry| retry <= now)
    }

    fn ask(&mut self, asked: Asked, job: FileJob) {
        self.asked = Some(asked);
        self.out.push(Effect::Demand(job));
    }

    fn write_file(&mut self, now: Duration) {
        self.file.start(self.current.clone(), false, now);
        self.out.push(Effect::Demand(FileJob::Save(self.current.clone())));
    }

    fn write_draft(&mut self, now: Duration) {
        let note = Note {
            name: self.name(),
            path: self.path().map(Path::to_owned),
            fingerprint: self.known(),
            written: 0,
            closed: self.is_left,
        };
        self.draft.start(self.current.clone(), false, now);
        self.copy.exists = true;
        self.copy.sent += 1;
        self.copy.refusals = 0;
        self.copy.holds = self.current.version().number();
        self.copy.is_leaving = false;
        let job = RecoveryJob::Write(self.current.clone(), note, self.secrecy);
        self.out.push(Effect::Recovery(job));
    }

    fn grant(&mut self, wish: Wish, now: Duration) {
        let found = self.broken.as_ref().and_then(|broken| broken.found);
        let saving = self.current.clone();
        let (job, is_elsewhere) = match (wish, found) {
            (Wish::As(path, overwrite), _) => {
                let job = FileJob::SaveAs {
                    path,
                    saving: saving.clone(),
                    overwrite,
                };
                (job, true)
            }
            (Wish::Beside, Some(_)) => (FileJob::SaveBeside(saving.clone()), true),
            (Wish::Mine, Some(found)) => (FileJob::KeepMine(found, saving.clone()), false),
            (Wish::Theirs, Some(_)) => {
                let asked = Asked::Theirs(self.current.version(), true);
                return self.ask(asked, FileJob::ReadTheirs(Some(saving)));
            }
            (Wish::Find(path), _) => {
                return self.ask(Asked::Find, FileJob::Find(path, self.known()));
            }
            // La question a trouvé sa réponse entre-temps.
            (Wish::Beside | Wish::Mine | Wish::Theirs, None) => return,
        };
        self.file.start(saving, is_elsewhere, now);
        self.out.push(Effect::Demand(job));
    }

    /// Une réponse du fil des fichiers. `is_dragging` : un geste est en cours sur ce schéma.
    pub(crate) fn file_reply(&mut self, reply: FileReply, is_dragging: bool, now: Duration) {
        match reply {
            FileReply::Saved(proof, place) => self.saved(proof, place, now),
            FileReply::Failed(failure) => self.failed(failure, now),
            FileReply::Changed(found, modified) => {
                self.theirs_at = modified;
                self.failed(changed(found), now);
            }
            FileReply::Exists(path, found) => self.not_elsewhere(Said::Exists(path, found)),
            FileReply::TakenBy(other) => {
                let was_shown = matches!(self.asked, Some(Asked::Show));
                if was_shown && self.is_clean() && !self.copy.exists {
                    self.asked = None;
                    return self.out.push(Effect::GiveWay(other));
                }
                if was_shown || (self.place.is_none() && self.sought.is_some()) {
                    // Deux onglets n'écrivent pas au même endroit : ce travail-ci n'a plus de fichier.
                    self.detach(now);
                }
                self.not_elsewhere(Said::TakenBy(other));
            }
            FileReply::Theirs(found) => self.theirs(*found, is_dragging, now),
            FileReply::NotOpened(refused) => {
                let asked = self.asked.take();
                if let Some(Asked::Theirs(_, is_chosen)) = asked {
                    if is_chosen {
                        self.out.push(Effect::Say(Said::NotOpened(refused)));
                    } else if let Some(broken) = &mut self.broken {
                        broken.kind = Trouble::Changed(false);
                    }
                }
            }
            FileReply::Attached(place, lock, found) => {
                self.asked = None;
                self.secrecy = self.secrecy.max(place.secrecy);
                self.theirs_at = place.modified;
                self.set_place(place, lock);
                self.broken = None;
                match found {
                    Some(found) => self.conflict(found, now),
                    // Le même contenu : ce qui attendait part.
                    None => self.resume(now),
                }
            }
            FileReply::Outside(outside) => {
                self.asked = None;
                match outside {
                    Outside::Same => self.is_back(now),
                    Outside::Changed(found) => self.changed_outside(found, now),
                    Outside::Missing => self.failed_with(storage(Cause::Missing), now),
                }
            }
            FileReply::Confirmed(proof) => {
                self.asked = None;
                self.retire(proof);
                self.is_back(now);
            }
            // L'onglet n'existe qu'une fois son fichier ouvert.
            FileReply::Opened(_) => {}
        }
    }

    fn set_place(&mut self, place: Place, lock: Option<Lock>) {
        self.place = Some(place);
        self.sought = None;
        self.lock = lock;
        self.out.push(Effect::Freeze(lock.is_some()));
    }

    fn detach(&mut self, now: Duration) {
        self.title = self.name();
        self.place = None;
        self.sought = None;
        self.lock = None;
        self.base = None;
        self.changed = true;
        self.broken = None;
        self.file = Writer::default();
        self.draft.changed(now);
        self.out.push(Effect::Demand(FileJob::Forget));
        self.out.push(Effect::Kept(None));
        self.out.push(Effect::Freeze(false));
    }

    fn saved(&mut self, proof: Saved, place: Place, now: Duration) {
        let Some(run) = self.file.succeed() else { return };
        let before = self.place.as_ref().map(|place| place.secrecy);
        if run.is_elsewhere && before == Some(Secrecy::Encrypted) && place.secrecy == Secrecy::Ordinary {
            self.out.push(Effect::Say(Said::InClear));
        }
        // Une copie peut se modifier, sauf si elle a été faite à l'octet faute de savoir la réécrire.
        let lock = run.saving.is_locked().then_some(Lock::Newer);
        self.secrecy = place.secrecy;
        self.set_place(place, lock);
        self.base = Some(Arc::clone(run.saving.document()));
        self.out
            .push(Effect::Kept(Some(Arc::clone(run.saving.document()))));
        self.doubt = false;
        self.broken = None;
        self.look_at = None;
        self.watched = self.watched.map(|_| now);
        self.compare();
        self.retire(proof);
        self.resume(now);
        if !self.changed {
            self.answer();
        }
    }

    /// Le fichier répond de nouveau comme il faut : reprend l'écriture, s'il reste à écrire.
    fn resume(&mut self, now: Duration) {
        if !self.changed && !self.doubt {
            self.file.nothing_left();
            self.draft.nothing_left();
        } else {
            if self.file.pace.next().is_none() {
                self.file.pace.changed(now);
            }
            self.file.behind.get_or_insert(now);
            self.file.at_once |= self.is_awaited || self.closing.is_some();
        }
    }

    fn is_back(&mut self, now: Duration) {
        let was_broken = self.broken.take().is_some();
        self.resume(now);
        self.file.at_once |= was_broken;
        if !self.needs_file() {
            self.answer();
        }
    }

    /// Demande de retirer la copie de reprise. C'est l'autre fil qui juge la preuve.
    fn retire(&mut self, proof: Saved) {
        if self.copy.exists {
            self.copy.retired_at = Some(self.copy.sent);
            if proof.revision() >= self.copy.holds {
                self.copy.is_leaving = true;
                self.copy.works = false;
            }
            self.out.push(Effect::Recovery(RecoveryJob::Retire(proof)));
        }
    }

    /// Ce que l'utilisateur a choisi n'a pas pu se faire. Le schéma garde son fichier, et son état.
    fn not_elsewhere(&mut self, said: Said) {
        self.asked = None;
        self.file.pace.succeeded();
        self.file.run = None;
        self.is_awaited = false;
        self.out.push(Effect::Say(said));
        if self.changed && self.file.pace.next().is_none() && self.file.behind.is_some() {
            // Ce qui attendait l'ancien fichier attend toujours.
            self.file.pace.changed(self.file.behind.unwrap_or_default());
        }
    }

    fn failed(&mut self, failure: Failure, now: Duration) {
        if self.file.run.as_ref().is_some_and(|run| run.is_elsewhere) {
            return self.not_elsewhere(Said::Failed(failure));
        }
        if let Some(run) = self.file.run.take() {
            self.file.pace.succeeded();
            // Le fichier a peut-être cet état, qui n'est plus forcément celui de l'onglet.
            self.doubt |= failure.is_doubtful();
            drop(run);
        }
        match self.asked.take() {
            Some(Asked::Theirs(_, true)) => return self.out.push(Effect::Say(Said::Failed(failure))),
            Some(Asked::Find) if self.place.is_some() => {
                return self.out.push(Effect::Say(Said::Failed(failure)));
            }
            // Rien n'attend d'être écrit, et le fichier est là : on reviendra.
            Some(Asked::Check | Asked::Confirm | Asked::Show)
                if self.broken.is_none()
                    && !matches!(
                        failure.cause(),
                        Some(Cause::Changed(_) | Cause::Missing | Cause::Unreachable)
                    ) =>
            {
                self.look_at = Some(now + SOON);
                return self.resume(now);
            }
            _ => {}
        }
        self.failed_with(failure, now);
    }

    fn failed_with(&mut self, failure: Failure, now: Duration) {
        let kind = match failure.cause() {
            Some(Cause::Changed(found)) => return self.changed_outside(found, now),
            Some(Cause::Held) => Trouble::Held(false),
            Some(Cause::Unreachable) => Trouble::Unreachable,
            Some(Cause::Missing) => Trouble::Missing,
            Some(Cause::Full) => Trouble::Full,
            _ => Trouble::Refused,
        };
        let before = self.broken.take().filter(|broken| broken.kind == kind);
        let is_new = before.is_none();
        let since = before.map_or(now, |broken| broken.since);
        let wait = match kind {
            Trouble::Held(_) => SOON,
            Trouble::Unreachable | Trouble::Missing if now.saturating_sub(since) < PATIENCE => SOON,
            _ => LATER,
        };
        if kind == Trouble::Missing && self.place.is_some() && self.is_clean() {
            // Plus aucun disque n'a ce schéma, même s'il n'a pas changé : il lui faut une copie.
            self.doubt = true;
            self.file.changed(now);
            self.draft.changed(now);
        }
        // Tout a été annulé pendant l'essai : il ne reste qu'à vérifier le fichier.
        let is_over = is_new && !self.needs_file() && kind != Trouble::Missing;
        self.broken = Some(Broken {
            kind,
            found: None,
            failure,
            since,
            retry: Some(if is_over { now } else { now + wait }),
        });
    }

    /// Le fichier a un autre contenu que le nôtre.
    fn changed_outside(&mut self, found: Fingerprint, now: Duration) {
        if self.changed || self.doubt {
            return self.conflict(found, now);
        }
        // Rien n'a changé ici : la nouvelle version prend la place.
        self.conflict(found, now);
        if !self.is_closed {
            let asked = Asked::Theirs(self.current.version(), false);
            self.ask(asked, FileJob::ReadTheirs(None));
        }
    }

    fn conflict(&mut self, found: Fingerprint, now: Duration) {
        self.is_awaited = false;
        self.broken = Some(Broken {
            kind: Trouble::Changed(false),
            found: Some(found),
            failure: changed(found),
            since: now,
            retry: None,
        });
    }

    fn theirs(&mut self, found: Found, is_dragging: bool, now: Duration) {
        let Some(Asked::Theirs(version, is_chosen)) = self.asked.take() else {
            return;
        };
        let print = found.place.fingerprint;
        if version != self.current.version() || is_dragging {
            // Le schéma a changé depuis la demande : rien n'est remplacé.
            if self.changed || self.doubt {
                self.conflict(print, now);
            } else {
                self.broken = None;
                self.look_at = Some(now + SOON);
            }
            return;
        }
        let Found { session, place, lock } = found;
        self.out.push(Effect::Demand(FileJob::Adopt(print)));
        self.current = session.saving();
        self.base = Some(Arc::clone(self.current.document()));
        self.changed = false;
        self.doubt = false;
        self.broken = None;
        self.file.nothing_left();
        self.draft.nothing_left();
        // S'il reste une copie, c'est celle du travail remplacé.
        self.copy.works = false;
        if let Some(run) = &mut self.draft.run {
            run.is_elsewhere = true;
        }
        self.out.push(Effect::Replace(Box::new(session)));
        self.set_place(place, lock);
        if !is_chosen {
            self.out.push(Effect::Say(Said::Reloaded));
        }
    }

    /// Une réponse du fil des reprises.
    pub(crate) fn recovery_reply(&mut self, reply: &RecoveryReply, now: Duration) {
        match reply {
            RecoveryReply::Written(_, Ok(())) => {
                let run = self.draft.succeed();
                self.copy.failure = None;
                // Le retrait de cette copie est peut-être déjà fait.
                self.copy.works = !self.copy.is_leaving && run.is_some_and(|run| !run.is_elsewhere);
            }
            RecoveryReply::Written(_, Err(failure)) => {
                self.draft.run = None;
                self.draft.pace.failed(now);
                self.copy.failure = Some(failure.clone());
                self.copy.works = false;
                if self.draft.behind.is_none() {
                    // Seule sa fiche changeait : l'ancienne copie a tout le travail.
                    self.draft.nothing_left();
                    self.copy.failure = None;
                    self.copy.works = true;
                } else if self.path().is_some() && !self.changed && !self.doubt {
                    // Le fichier a tout le travail.
                    self.draft.nothing_left();
                }
            }
            RecoveryReply::Taken(Ok(())) => {}
            // Le reste est toujours là, et sera proposé de nouveau ; mais ce travail-ci n'a pas de copie à lui.
            RecoveryReply::Taken(Err(_)) => {
                self.draft.changed(now);
                self.draft.hurry();
            }
            RecoveryReply::Retired(gone) => {
                if self.copy.retired_at == Some(self.copy.sent) {
                    if *gone {
                        self.copy.exists = false;
                    } else if self.copy.refusals < RETIRES {
                        // Un antivirus la tenait, peut-être : on reviendra, avec une nouvelle preuve.
                        self.copy.refusals += 1;
                        self.look_at = Some(now + LATER);
                    } else {
                        return;
                    }
                    self.copy.retired_at = None;
                }
            }
            RecoveryReply::Leftovers(..) | RecoveryReply::SetAside(..) => {}
        }
    }
}

impl Broken {
    /// Vrai si une modification mérite un nouvel essai sans attendre l'heure prévue.
    fn heeds_changes(&self) -> bool {
        matches!(self.kind, Trouble::Full | Trouble::Refused)
    }
}

fn changed(found: Fingerprint) -> Failure {
    storage(Cause::Changed(found))
}

fn storage(cause: Cause) -> Failure {
    Failure::Storage(kyf_storage::StorageError {
        cause,
        step: kyf_storage::Step::Compare,
        system: None,
    })
}
