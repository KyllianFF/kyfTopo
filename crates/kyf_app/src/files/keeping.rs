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
//! - **Une seule demande à la fois** pour son fichier. Ce qui change pendant ce temps part ensuite, dans son dernier état.
//!
//! « Enregistrer ailleurs » et « Chercher le fichier… » ont leur propre place : ils partent tout de suite, vers un autre emplacement,
//! même si le fichier d'avant ne répond plus. Le travail ne change de fichier qu'à leur réussite.

use super::jobs::{
    Attached, Errand, Failure, FileJob, FileReply, Found, Lock, NotOpened, Overwrite, Place, RecoveryJob,
    RecoveryReply, Written,
};
use super::{Note, RecentId, Saving, Seen};
use crate::plan::Version;
use crate::session::Session;
use kyf_format::Kept;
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
    Demand(Errand, FileJob),
    /// Aux copies de reprise.
    Recovery(RecoveryJob),
    /// Le fichier contient maintenant ce document, ou plus rien de ce travail : à dire à la session.
    Kept(Option<Arc<Document>>),
    /// Le schéma se modifie, ou non.
    Freeze(bool),
    /// Le fichier a une autre version : elle prend la place de celle de l'onglet, à la même vue.
    Replace(Box<Session>),
    /// L'utilisateur attend la réponse à « Enregistrer sous » : la fermeture s'arrête. Vrai si c'est une question ; un onglet déjà
    /// fermé revient alors.
    Stay(bool),
    /// Rouvert, il laisse la place à un autre onglet, qui a maintenant son fichier.
    GiveWay(Work),
    /// « Chercher le fichier… » : il était au premier chemin, il est au second. Ses versions le suivent si celui-là n'en avait
    /// aucune, à cette heure-là. `None` : il en avait.
    Moved(PathBuf, PathBuf, Option<Duration>),
    /// Son fichier vient d'être enregistré, ou relu : pour la liste des récents.
    Seen(Box<Seen>),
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
    /// Windows refuse encore d'écrire, alors que l'utilisateur vient de le demander.
    Blocked,
    /// Un fichier porte déjà ce nom. Vrai si une copie en clair est acceptée.
    Exists(PathBuf, Fingerprint, bool),
    /// La copie ne serait pas chiffrée ici, alors que l'original l'est. Rien n'est écrit.
    Unprotected(PathBuf),
    /// Un autre onglet a ce fichier.
    TakenBy(Work),
    /// Ce travail avait un fichier, et le laisse à cet onglet. Vrai si la copie de reprise l'a en entier.
    LostFile(Work, bool),
    /// La version du disque ne se lit pas.
    NotOpened(Box<NotOpened>),
    /// La copie devait être chiffrée par Windows, et ne l'est pas : il ne l'a dit qu'après.
    InClear,
}

/// Une réponse de l'utilisateur sur son fichier, donnée dès que celui-ci n'a plus de demande en route.
enum Wish {
    Mine,
    Theirs,
}

/// Un autre fichier pour ce travail.
#[derive(Clone)]
enum Goal {
    As(PathBuf, Overwrite),
    Beside,
    /// Le retrouver, avec l'empreinte qu'il doit avoir.
    Find(PathBuf, Option<String>),
}

/// La demande d'un autre fichier, en route.
struct Away {
    errand: Errand,
    goal: Goal,
    /// Ce qui s'y enregistre.
    saving: Saving,
    /// Vrai si l'utilisateur accepte une copie en clair.
    in_clear: bool,
    /// La première modification faite depuis.
    later: Option<Duration>,
}

/// Ce qu'on attend de son fichier, en plus d'une écriture.
enum Asked {
    Check,
    Confirm,
    /// Pour cette version de l'onglet. Vrai si l'utilisateur l'a choisi.
    Theirs(Version, bool),
    Show,
}

/// Une écriture en route.
struct Run {
    saving: Saving,
    /// Pour la copie de reprise : vrai si elle porte un travail remplacé depuis par celui du disque.
    is_replaced: bool,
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

    fn start(&mut self, saving: Saving, now: Duration) {
        self.pace.started(now);
        self.at_once = false;
        self.run = Some(Run {
            saving,
            is_replaced: false,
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
    /// Vrai si elle s'en va : le fichier a prouvé qu'il a ce travail-là ou un plus récent, ou plus personne n'en veut. Son retrait a pu réussir même si le disque dit non : ne
    /// plus compter sur elle.
    is_leaving: bool,
    /// Combien de fois elle a résisté.
    refusals: u32,
    /// L'heure du dernier échec.
    failed_at: Option<Duration>,
    /// Vrai si elle est partie dans les versions : l'utilisateur acceptait de perdre ce travail.
    is_given_up: bool,
}

/// L'enregistrement d'un schéma.
pub struct Keeping {
    work: Work,
    /// Le nom de l'onglet, sans fichier.
    title: String,
    place: Option<Place>,
    /// Ce qui désigne ce fichier auprès du disque.
    errand: Option<Errand>,
    /// Le fichier d'un travail repris, tant qu'il n'a pas été retrouvé.
    sought: Option<PathBuf>,
    /// L'empreinte du contenu dont ce travail est parti : ce que nous avons lu ou écrit, jamais ce qu'un autre y a mis.
    known: Option<String>,
    /// Le fichier retrouvé ailleurs a un autre contenu : l'ancienne place, dont les versions iront à la nouvelle si l'utilisateur
    /// choisit ce fichier, et l'heure où la nouvelle n'en avait aucune ; `None` si elle en avait. Vrai dès qu'il a choisi « Garder la mienne ».
    following: Option<(PathBuf, Option<Duration>, bool)>,
    /// Si le système chiffre ce travail, ou l'a chiffré un jour : son fichier et sa copie doivent l'être aussi, jusqu'à la fin.
    secrecy: Secrecy,
    /// L'utilisateur accepte que ce fichier-ci ne le soit pas. Ne vaut pour aucun autre.
    in_clear: bool,
    /// Ce fichier n'est pas chiffré, et ce travail devrait l'être : rien n'est écrit, l'utilisateur choisit.
    is_exposed: bool,
    lock: Option<Lock>,
    /// L'état de l'onglet, figé : le même part vers le fichier et vers la copie, donc les mêmes octets.
    current: Saving,
    /// Ce que contient le fichier ; sans fichier, ce qui a été ouvert.
    base: Option<(Arc<Document>, Arc<Kept>)>,
    /// Vrai si l'état de l'onglet n'est pas `base`.
    changed: bool,
    /// Vrai si une écriture sans réponse a peut-être changé le fichier : lui seul sait ce qu'il contient.
    doubt: bool,
    /// Vrai si plus aucun fichier n'a ce schéma, même sans modification : le sien a disparu, est abîmé, ou a autre chose. Il lui faut
    /// une copie de reprise.
    alone: bool,
    /// Vrai si le fichier a changé ailleurs, et rien ici : la nouvelle version est à lire.
    outdated: bool,
    file: Writer,
    draft: Writer,
    copy: Copy,
    broken: Option<Broken>,
    /// La date du fichier, la dernière fois qu'il avait changé ailleurs.
    theirs_at: Option<Duration>,
    asked: Option<Asked>,
    wish: Option<Wish>,
    /// Rouvert : savoir si un autre onglet a pris le fichier, avant toute autre demande.
    reopening: bool,
    /// L'autre fichier demandé, qui part au prochain passage. Vrai si une copie en clair est acceptée.
    goal: Option<(Goal, bool)>,
    /// Celui qui est en route.
    away: Option<Away>,
    /// Celui dont la copie ne serait pas chiffrée : rien n'est écrit, l'utilisateur choisit.
    in_doubt: Option<Goal>,
    /// Le dernier contrôle, si l'on regarde ce schéma.
    watched: Option<Duration>,
    /// Un contrôle demandé.
    look_at: Option<Duration>,
    /// Ctrl+S attend sa réponse.
    is_awaited: bool,
    /// L'utilisateur vient de redemander l'écriture : un refus se redit.
    insists: bool,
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
            errand: None,
            sought: None,
            known: None,
            following: None,
            secrecy: Secrecy::Ordinary,
            in_clear: false,
            is_exposed: false,
            lock: None,
            base: Some(current.content()),
            current,
            changed: false,
            doubt: false,
            alone: false,
            outdated: false,
            file: Writer::default(),
            draft: Writer::default(),
            copy: Copy::default(),
            broken: None,
            theirs_at: None,
            asked: None,
            wish: None,
            reopening: false,
            goal: None,
            away: None,
            in_doubt: None,
            watched: None,
            look_at: None,
            is_awaited: false,
            insists: false,
            closing: None,
            is_left: false,
            is_closed: false,
            out: Vec::new(),
        }
    }

    /// Un schéma lu dans son fichier.
    pub(crate) fn opened(errand: Errand, session: &Session, place: Place, lock: Option<Lock>) -> Self {
        let work = errand.work();
        Self {
            errand: Some(errand),
            secrecy: place.secrecy,
            known: Some(place.fingerprint.to_string()),
            following: None,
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
            this.sought = Some(path.clone());
            this.known.clone_from(&note.fingerprint);
            this.file.changed(now);
            this.goal = Some((Goal::Find(path.clone(), note.fingerprint.clone()), false));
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

    /// Si le système chiffre ce travail, ou l'a chiffré un jour.
    pub fn secrecy(&self) -> Secrecy {
        self.secrecy
    }

    /// Le chemin de son fichier, retrouvé ou non.
    pub fn path(&self) -> Option<&Path> {
        let place = self.place.as_ref().map(|place| &place.path);
        place.or(self.sought.as_ref()).map(|path| &**path)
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
        self.is_clean() && !self.copy.exists && self.is_quiet() && self.draft.run.is_none()
    }

    /// Pourquoi il ne se modifie pas, si c'est le cas.
    pub fn lock(&self) -> Option<Lock> {
        self.lock
    }

    /// Vrai s'il change de fichier : la demande attend, ou est en route.
    pub(crate) fn is_moving(&self) -> bool {
        self.goal.is_some() || self.away.is_some()
    }

    /// Vrai s'il a un travail que son fichier n'a pas.
    pub(crate) fn has_unsaved(&self) -> bool {
        !self.is_clean()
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
        matches!(&self.broken, Some(broken) if broken.kind == Trouble::Changed(false))
            && self.is_quiet()
            && self.goal.is_none()
    }

    /// Vrai si la question porte sur une copie ailleurs, et non sur son propre fichier.
    pub(crate) fn asks_for_copy(&self) -> bool {
        self.in_doubt.is_some()
    }

    /// Son fichier, si le système ne le chiffre pas alors que ce travail devrait l'être, et que rien d'autre n'est en cours.
    pub(crate) fn asks_protection(&self) -> Option<&Path> {
        let is_asked = self.is_exposed && self.needs_file() && self.is_quiet() && self.goal.is_none();
        self.path().filter(|_| is_asked && self.wish.is_none())
    }

    /// Où il en est.
    pub fn state(&self, now: Duration) -> State {
        if self.is_unkept(now) {
            return State::Unkept;
        }
        if self.path().is_none() {
            return State::NoFile;
        }
        let is_reading =
            matches!(self.asked, Some(Asked::Theirs(..))) || (self.away.is_some() && !self.saves_away());
        if let Some(broken) = self.broken.as_ref().filter(|_| !is_reading) {
            return State::Trouble(match broken.kind {
                Trouble::Held(_) => Trouble::Held(now.saturating_sub(broken.since) >= HELD_LONG),
                kind => kind,
            });
        }
        if let Some(lock) = self.lock {
            return State::ReadOnly(lock);
        }
        let is_shown_again = self.reopening || matches!(self.asked, Some(Asked::Show));
        if self.file.run.is_some() || self.away.is_some() || is_reading || self.outdated || is_shown_again {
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
        self.place.is_some() && self.lock.is_none() && !self.is_clean()
    }

    /// Vrai si le fichier a tout le travail.
    fn is_clean(&self) -> bool {
        !self.changed && !self.doubt && !self.alone
    }

    /// Vrai si son fichier n'a aucune demande en route.
    fn is_idle(&self) -> bool {
        self.file.run.is_none() && self.asked.is_none()
    }

    /// Vrai si rien n'est en route, ni vers son fichier, ni vers un autre.
    fn is_quiet(&self) -> bool {
        self.is_idle() && self.away.is_none()
    }

    /// Vrai si une copie s'écrit ailleurs, ou va le faire.
    fn saves_away(&self) -> bool {
        let goal = self.goal.as_ref().map(|(goal, _)| goal);
        let goals = goal.into_iter().chain(self.away.as_ref().map(|away| &away.goal));
        goals.into_iter().any(|goal| !matches!(goal, Goal::Find(..)))
    }

    /// Ce qui désigne ses fichiers auprès du disque.
    pub(crate) fn errands(&self) -> impl Iterator<Item = &Errand> {
        self.errand
            .iter()
            .chain(self.away.as_ref().map(|away| &away.errand))
    }

    fn compare(&mut self) {
        let (now, kept) = (&self.current.document, &self.current.kept);
        let is_same = |(base, words): &(Arc<Document>, Arc<Kept>)| {
            (Arc::ptr_eq(base, now) || base == now) && (Arc::ptr_eq(words, kept) || words == kept)
        };
        self.changed = !self.base.as_ref().is_some_and(is_same);
    }

    /// Le schéma a changé. `saving` est son nouvel état ; pendant un déplacement, il n'y en a pas de nouveau.
    pub(crate) fn edited(&mut self, saving: Saving, now: Duration) {
        self.current = saving;
        self.compare();
        if let Some(away) = &mut self.away {
            away.later.get_or_insert(now);
        }
        let is_clean = self.is_clean();
        if let Some(broken) = self.broken.as_mut().filter(|broken| broken.found.is_some()) {
            // Plus rien n'a changé ici : il n'y a plus à choisir, seulement à relire.
            broken.retry = is_clean.then_some(now);
        }
        if !is_clean || self.file.run.is_some() {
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
        if self.broken.is_none() && self.place.is_some() && self.is_quiet() && !self.needs_file() {
            self.answer();
        }
    }

    /// « Réessayer ».
    pub(crate) fn retry(&mut self, now: Duration) {
        self.insists = true;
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

    /// « Enregistrer sous ». `in_clear` : l'utilisateur accepte que la copie ne soit pas chiffrée.
    pub(crate) fn save_as(&mut self, path: PathBuf, overwrite: Overwrite, in_clear: bool) {
        self.closing = None;
        self.goal = Some((Goal::As(path, overwrite), in_clear));
    }

    pub(crate) fn find(&mut self, path: PathBuf) {
        self.goal = Some((Goal::Find(path, self.known.clone()), false));
    }

    /// « Enregistrer sans protection ».
    pub(crate) fn accept_in_clear(&mut self) {
        if let Some(goal) = self.in_doubt.take() {
            self.closing = None;
            self.goal = Some((goal, true));
        }
    }

    /// « Annuler ».
    pub(crate) fn refuse_in_clear(&mut self) {
        self.in_doubt = None;
    }

    /// « Enregistrer sans protection », pour son propre fichier. Le choix fait d'un conflit reste fait.
    pub(crate) fn accept_exposed(&mut self, now: Duration) {
        self.is_exposed = false;
        self.in_clear = true;
        if self.has_changed_outside() {
            self.wish = Some(Wish::Mine);
        } else {
            self.retry(now);
        }
    }

    /// « Annuler » : le bandeau reste, et « Réessayer » repose la question.
    pub(crate) fn refuse_exposed(&mut self) {
        self.is_exposed = false;
    }

    /// « Enregistrer la mienne à côté ». Sans effet s'il n'y a plus de question.
    pub(crate) fn choose_beside(&mut self) {
        if self.has_changed_outside() {
            self.goal = Some((Goal::Beside, false));
        }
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
        if self.has_changed_outside() {
            self.wish = Some(wish);
        }
    }

    fn has_changed_outside(&self) -> bool {
        matches!(&self.broken, Some(broken) if broken.found.is_some())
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
        if self.is_clean() {
            if self.path().is_none() {
                self.draft.nothing_left();
            } else if let Some(broken) = &mut self.broken {
                // Tout a été annulé : une dernière relecture, pour ne pas laisser sa copie au lancement suivant.
                broken.retry = Some(now);
            }
        }
        self.flush();
        self.linger(now);
        self.set_left(!is_all, now);
    }

    /// Le temps de la fermeture commence.
    pub(crate) fn linger(&mut self, now: Duration) {
        self.closing.get_or_insert(now);
    }

    pub(crate) fn stop_lingering(&mut self) {
        self.closing = None;
    }

    /// La fiche de la copie dit si l'utilisateur a fermé l'onglet : elle seule change.
    fn set_left(&mut self, left: bool, now: Duration) {
        if std::mem::replace(&mut self.is_left, left) != left && !self.is_clean() && self.copy.exists {
            self.draft.pace.changed(now);
            self.draft.at_once = true;
        }
    }

    /// On reste. Si la copie de reprise vient de partir dans les versions, ce travail, encore à l'écran, en demande une autre.
    pub(crate) fn stay(&mut self, now: Duration) {
        self.closing = None;
        self.set_left(false, now);
        if std::mem::take(&mut self.copy.is_given_up) && !self.is_clean() {
            self.draft.changed(now);
            self.draft.hurry();
        }
    }

    /// L'onglet est fermé. Rien ne part plus vers un fichier, sauf ce qui est déjà en route.
    pub(crate) fn closed(&mut self) {
        self.is_closed = true;
        self.closing = None;
        self.watched = None;
        self.wish = None;
        self.goal = None;
        self.in_doubt = None;
        self.is_awaited = false;
        self.demand(FileJob::Hide);
    }

    /// Il se rouvre, tel qu'on l'a laissé.
    pub(crate) fn reopened(&mut self, now: Duration) {
        self.is_closed = false;
        self.closing = None;
        self.set_left(false, now);
        // Une demande est peut-être encore en route : sa réponse d'abord.
        self.reopening = self.place.is_some();
    }

    /// Fermé, il perd son fichier, et prend ce nom : un travail plus récent y a droit.
    pub(crate) fn leave_file(&mut self, title: String, now: Duration) {
        self.detach(now);
        self.rename(title);
    }

    /// Si l'onglet peut se fermer. D'abord le fichier ; après deux secondes, la copie de reprise suffit ; si aucun des deux n'a le
    /// travail, c'est à l'utilisateur de décider.
    pub fn leaving(&self, now: Duration) -> Leaving {
        let time = self.closing_time(now);
        if self.is_uncertain() && (time < CLOSING || !self.alone) {
            return Leaving::Wait;
        }
        if time < CLOSING && (self.asked.is_some() || (self.is_clean() && self.copy.exists)) {
            // Le fichier est en train d'être relu : il est peut-être abîmé, et ce schéma en est la dernière bonne version. Ou rien n'est
            // à garder, et la copie s'en va d'abord : sinon le prochain lancement la proposerait.
            return Leaving::Wait;
        }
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
        // Un échec d'avant ne compte pas : la copie vient de repartir. Ensuite, la question reste posée pendant les nouveaux essais.
        let draft_is_out = self.copy.failure.is_some() && self.copy.failed_at >= self.closing;
        if (draft_is_out && (file_is_out || time >= CLOSING)) || time >= CLOSING_DRAFT {
            Leaving::Ask
        } else {
            Leaving::Wait
        }
    }

    fn closing_time(&self, now: Duration) -> Duration {
        self.closing
            .map_or(Duration::ZERO, |since| now.saturating_sub(since))
    }

    /// Vrai si l'on ne sait pas encore où finira ce travail : il s'enregistre ailleurs, ou son fichier a un autre contenu, pas encore
    /// lu.
    fn is_uncertain(&self) -> bool {
        self.saves_away() || (self.outdated && !self.is_closed)
    }

    /// Fermé, il a encore quelque chose en route que kyfTopo attend un peu avant de quitter.
    pub(crate) fn lingers(&self, now: Duration) -> bool {
        let time = self.closing_time(now);
        let is_writing = self.draft.behind.is_some() || self.draft.run.is_some();
        (self.is_uncertain() && (time < CLOSING || !self.alone))
            || (is_writing && self.copy.failure.is_none() && time < CLOSING_DRAFT)
    }

    /// Plus aucun fichier n'a ce schéma à coup sûr : il lui faut une copie, même s'il n'a pas changé.
    fn orphan(&mut self, now: Duration) {
        self.alone = true;
        self.outdated = false;
        self.file.changed(now);
        self.draft.changed(now);
        if self.is_closed || self.closing.is_some() {
            self.draft.hurry();
        }
    }

    /// Retire la copie de reprise sans preuve : ce qu'elle porte a été défait, ou remplacé à la demande de l'utilisateur.
    fn discard(&mut self) {
        if self.copy.exists && self.copy.retired_at != Some(self.copy.sent) {
            self.copy.retired_at = Some(self.copy.sent);
            self.copy.is_leaving = true;
            self.copy.works = false;
            self.out.push(Effect::Recovery(RecoveryJob::Discard));
        }
    }

    /// Vrai si une copie de reprise est là, que personne n'a encore demandé de retirer.
    pub(crate) fn has_draft(&self) -> bool {
        self.copy.exists && self.copy.retired_at != Some(self.copy.sent)
    }

    /// L'empreinte de son fichier, tel qu'on l'a vu la dernière fois.
    pub(crate) fn known(&self) -> Option<&str> {
        self.known.as_deref()
    }

    /// L'utilisateur accepte de perdre ce travail : sa copie de reprise, s'il en reste une, va dans les versions.
    pub(crate) fn set_draft_aside(&mut self) {
        if self.has_draft() {
            self.copy.retired_at = Some(self.copy.sent);
            // Une écriture encore en route ira dans les versions elle aussi.
            self.copy.is_leaving = true;
            self.copy.works = false;
            self.copy.is_given_up = true;
            let origin = self.path().map(Path::to_owned);
            self.out.push(Effect::Recovery(RecoveryJob::GiveUp(origin)));
        }
    }

    /// L'heure où il faudra repasser, sans autre événement. `None` : rien ne presse.
    pub fn wake(&self, now: Duration) -> Option<Duration> {
        let closing = self.closing.map(|since| {
            since
                + if now < since + CLOSING {
                    CLOSING
                } else {
                    CLOSING_DRAFT
                }
        });
        if self.is_closed {
            let closing = closing.filter(|time| *time > now);
            return self.draft.next().into_iter().chain(closing).min();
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
        let coming = [held, unkept, closing].into_iter().flatten();
        let coming = coming.filter(|time| *time > now);
        let due = [
            self.draft.next(),
            file,
            retry.filter(|_| is_idle && (self.place.is_some() || self.away.is_none())),
            look,
            watch.map(|last| last + WATCH),
            (self.reopening && is_idle).then_some(now),
        ];
        due.into_iter().flatten().chain(coming).min()
    }

    fn is_far(&self) -> bool {
        self.place.as_ref().is_some_and(Place::is_far)
    }

    /// Vrai si regarder le fichier a un sens : il est là, et rien d'autre n'est en cours.
    fn can_look(&self) -> bool {
        self.place.is_some() && self.broken.is_none() && !self.needs_file() && self.away.is_none()
    }

    /// Ce que l'automate demande depuis la dernière fois.
    pub(crate) fn effects(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.out)
    }

    /// Fait ce qui est dû, et rend tout ce que l'automate demande.
    pub(crate) fn act(&mut self, now: Duration) -> Vec<Effect> {
        if self.is_uncertain() && !self.alone && self.closing.is_some() && self.closing_time(now) >= CLOSING {
            // On ne l'attend plus : ce travail se retrouvera au prochain lancement.
            self.orphan(now);
        }
        if self.draft.is_due(now) {
            self.write_draft(now);
        }
        if self.closing.is_some() && self.path().is_none() && self.is_clean() && self.draft.run.is_none() {
            self.discard();
        }
        if !self.is_closed {
            if let Some((goal, in_clear)) = self.goal.take() {
                self.go(goal, in_clear);
            }
            if self.is_idle() {
                self.act_on_file(now);
            }
        }
        self.effects()
    }

    fn act_on_file(&mut self, now: Duration) {
        if std::mem::take(&mut self.reopening) {
            return self.ask(Asked::Show, FileJob::Show);
        }
        if let Some(wish) = self.wish.take() {
            return self.grant(wish, now);
        }
        if self.place.is_none() {
            // Le fichier d'un travail repris n'était pas là : on le cherche encore.
            if self.is_retry_due(now) && self.away.is_none() {
                self.seek();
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
        } else if self.away.is_some() {
            // Le travail change peut-être de fichier : celui-ci n'est plus à relire.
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

    fn demand(&mut self, job: FileJob) {
        if let Some(errand) = self.errand.clone() {
            self.out.push(Effect::Demand(errand, job));
        }
    }

    fn ask(&mut self, asked: Asked, job: FileJob) {
        self.asked = Some(asked);
        self.demand(job);
    }

    fn write_file(&mut self, now: Duration) {
        self.file.start(self.current.clone(), now);
        self.demand(FileJob::Save(self.written()));
    }

    fn written(&self) -> Written {
        Written {
            saving: self.current.clone(),
            secrecy: self.secrecy,
            in_clear: self.in_clear,
        }
    }

    /// Cherche le fichier d'un travail repris.
    fn seek(&mut self) {
        if let Some(path) = self.sought.clone() {
            self.go(Goal::Find(path, self.known.clone()), false);
        }
    }

    /// Demande un autre fichier, tout de suite. Celui qui était déjà en route ne compte plus : l'utilisateur a changé d'avis.
    fn go(&mut self, goal: Goal, in_clear: bool) {
        let saving = self.current.clone();
        let secrecy = if in_clear { Secrecy::Ordinary } else { self.secrecy };
        let (errand, job) = match &goal {
            Goal::As(path, overwrite) => {
                let job = FileJob::SaveAs {
                    path: path.clone(),
                    saving: saving.clone(),
                    overwrite: *overwrite,
                    secrecy: self.secrecy,
                    in_clear,
                    own: self.errand.clone(),
                };
                (Errand::new(self.work, path), job)
            }
            Goal::Beside => {
                let place = self.place.as_ref().filter(|_| self.has_changed_outside());
                let (Some(place), Some(errand)) = (place, &self.errand) else {
                    // La question a trouvé sa réponse entre-temps.
                    return;
                };
                let job = FileJob::SaveBeside {
                    path: place.path.clone(),
                    saving: saving.clone(),
                    secrecy,
                };
                (errand.beside(), job)
            }
            Goal::Find(path, known) => {
                let job = FileJob::Find(path.clone(), known.clone());
                (Errand::new(self.work, path), job)
            }
        };
        self.in_doubt = None;
        let before = self.away.replace(Away {
            errand: errand.clone(),
            goal,
            saving,
            in_clear,
            later: None,
        });
        if let Some(before) = before {
            self.out.push(Effect::Demand(before.errand, FileJob::Forget));
        }
        self.out.push(Effect::Demand(errand, job));
    }

    fn write_draft(&mut self, now: Duration) {
        let note = Note {
            name: self.name(),
            path: self.path().map(Path::to_owned),
            fingerprint: self.known.clone(),
            written: 0,
            closed: self.is_left,
            protected: Some(self.secrecy == Secrecy::Encrypted),
        };
        self.draft.start(self.current.clone(), now);
        self.copy.exists = true;
        self.copy.sent += 1;
        self.copy.refusals = 0;
        self.copy.holds = self.current.version().number();
        self.copy.is_leaving = false;
        self.copy.is_given_up = false;
        let job = RecoveryJob::Write(self.current.clone(), note, self.secrecy);
        self.out.push(Effect::Recovery(job));
    }

    fn grant(&mut self, wish: Wish, now: Duration) {
        let Some(found) = self.broken.as_ref().and_then(|broken| broken.found) else {
            // La question a trouvé sa réponse entre-temps.
            return;
        };
        match wish {
            Wish::Mine => {
                if let Some((.., is_chosen)) = &mut self.following {
                    *is_chosen = true;
                }
                self.file.start(self.current.clone(), now);
                self.demand(FileJob::KeepMine(found, self.written()));
            }
            Wish::Theirs => {
                let asked = Asked::Theirs(self.current.version(), true);
                self.ask(asked, FileJob::ReadTheirs(Some(self.written())));
            }
        }
    }

    /// Une réponse d'un fil des fichiers. `is_dragging` : un geste est en cours sur ce schéma.
    pub(crate) fn file_reply(&mut self, errand: &Errand, reply: FileReply, is_dragging: bool, now: Duration) {
        if let Some(away) = self.away.take_if(|away| away.errand == *errand) {
            return self.arrived(away, reply, now);
        }
        if self.errand.as_ref() != Some(errand) {
            // Un fichier abandonné depuis.
            return;
        }
        match reply {
            FileReply::Saved(proof, place) => {
                if let Some(run) = self.file.succeed() {
                    self.saved(&run.saving, proof, place, now);
                }
            }
            FileReply::Failed(failure) => self.failed(failure, now),
            FileReply::Changed(found, modified) => {
                self.theirs_at = modified;
                self.failed(changed(found), now);
            }
            FileReply::TakenBy(other) => {
                self.asked = None;
                if self.is_clean() && !self.copy.exists {
                    return self.out.push(Effect::GiveWay(other));
                }
                self.lose_file(other, now);
            }
            FileReply::Unprotected(_) => self.exposed(now),
            FileReply::Theirs(found) => self.theirs(*found, is_dragging, now),
            FileReply::NotOpened(refused) => {
                let asked = self.asked.take();
                if let Some(Asked::Theirs(_, is_chosen)) = asked {
                    if !is_chosen {
                        // Ce que montre l'onglet est peut-être la dernière bonne version.
                        self.orphan(now);
                    }
                    if !self.is_closed {
                        self.out.push(Effect::Say(Said::NotOpened(refused)));
                    }
                }
            }
            FileReply::Outside(outside) => {
                self.asked = None;
                match outside {
                    Outside::Same => {
                        self.alone = false;
                        self.outdated = false;
                        self.is_back(now);
                    }
                    Outside::Changed(found) => self.changed_outside(found, now),
                    Outside::Missing => self.failed_with(storage(Cause::Missing), now),
                }
            }
            FileReply::Confirmed(proof) => {
                self.asked = None;
                self.outdated = false;
                self.retire(proof);
                self.is_back(now);
            }
            // L'onglet n'existe qu'une fois son fichier ouvert ; les autres répondent à la demande d'un autre fichier.
            FileReply::Opened(_)
            | FileReply::Attached(..)
            | FileReply::Own
            | FileReply::Exists(..)
            | FileReply::Removed(_) => {}
        }
    }

    /// Son fichier n'est pas chiffré, et ce travail devrait l'être. La question ne revient d'elle-même que si l'écriture a marché depuis.
    fn exposed(&mut self, now: Duration) {
        let is_asked_again = std::mem::take(&mut self.insists);
        let is_known = self.failure().and_then(Failure::cause) == Some(Cause::Exposed);
        // La question répond à Ctrl+S.
        self.is_awaited = false;
        if self.has_changed_outside() {
            // « Garder la mienne » : si l'utilisateur renonce, le conflit attend toujours.
            self.file.run = None;
            self.file.pace.succeeded();
            self.is_exposed = true;
        } else {
            self.failed(storage(Cause::Exposed), now);
            self.is_exposed |= is_asked_again || !is_known;
        }
    }

    /// La réponse à la demande d'un autre fichier.
    fn arrived(&mut self, away: Away, reply: FileReply, now: Duration) {
        let is_search = matches!(away.goal, Goal::Find(..));
        let said = match reply {
            FileReply::Saved(proof, place) => {
                if !away.in_clear && self.secrecy > place.secrecy {
                    self.out.push(Effect::Say(Said::InClear));
                }
                self.move_to(away.errand);
                self.in_clear = away.in_clear;
                if let Some(later) = away.later {
                    self.file.changed(later);
                }
                self.saved(&away.saving, proof, place, now);
                if self.changed {
                    // L'ancien fichier a pu prouver ce travail, et la copie s'en aller. Le nouveau ne l'a pas encore.
                    self.draft.changed(now);
                }
                return self.hide_if_closed();
            }
            FileReply::Attached(attached) => {
                let Attached {
                    place,
                    lock,
                    stranger: found,
                    bare_since,
                } = *attached;
                let behind = self.file.behind;
                let sought = match &away.goal {
                    Goal::Find(path, _) => Some(RecentId::of(path)),
                    _ => None,
                };
                // Une recherche que personne n'a demandée va où il était déjà.
                let old = self
                    .path()
                    .filter(|old| sought.is_some_and(|sought| sought != RecentId::of(old)));
                let old = old.map(Path::to_owned);
                self.move_to(away.errand);
                if let Some(old) = old {
                    if found.is_none() {
                        self.out.push(Effect::Moved(old, place.path.clone(), bare_since));
                    } else {
                        // Peut-être le mauvais fichier : rien ne bouge avant le choix de l'utilisateur.
                        self.following = Some((old, bare_since, false));
                    }
                }
                self.secrecy = self.secrecy.max(place.secrecy);
                self.theirs_at = place.modified;
                self.outdated = false;
                if found.is_none() {
                    self.known = Some(place.fingerprint.to_string());
                    self.alone = false;
                }
                // Une lecture seule qui n'a pas tout le travail n'est pas une simple lecture : l'écriture échoue, et cela se dit.
                let lock = lock.filter(|_| found.is_none() && self.is_clean());
                self.set_place(place, lock);
                self.broken = None;
                if let Some(behind) = behind {
                    self.file.changed(behind);
                }
                match found {
                    Some(found) => {
                        self.orphan(now);
                        self.conflict(found, now);
                    }
                    // Le même contenu : ce qui attendait part.
                    None => {
                        if self.is_clean() {
                            self.show_file(self.current.clone());
                        }
                        self.resume(now);
                    }
                }
                return self.hide_if_closed();
            }
            FileReply::Own if self.lock.is_none() => {
                self.in_clear |= away.in_clear;
                return self.save(now);
            }
            FileReply::Own => Said::Failed(storage(Cause::ReadOnly)),
            FileReply::Exists(path, found) => Said::Exists(path, found, away.in_clear),
            FileReply::Unprotected(path) => {
                self.in_doubt = Some(away.goal);
                Said::Unprotected(path)
            }
            FileReply::TakenBy(other) => {
                if is_search && self.sought.is_some() {
                    return self.lose_file(other, now);
                }
                Said::TakenBy(other)
            }
            FileReply::Failed(failure) if is_search && self.sought.is_some() => {
                return self.failed_with(failure, now);
            }
            FileReply::Failed(failure) if !is_search && failure.cause() == Some(Cause::Refused) => {
                Said::Blocked
            }
            FileReply::Failed(failure) => Said::Failed(failure),
            FileReply::Changed(found, _) => Said::Failed(changed(found)),
            // Rien de cela ne répond à ces demandes.
            FileReply::Opened(_)
            | FileReply::NotOpened(_)
            | FileReply::Theirs(_)
            | FileReply::Outside(_)
            | FileReply::Confirmed(_)
            | FileReply::Removed(_) => return,
        };
        // Le schéma garde son fichier, et son état.
        if !is_search {
            let is_question = matches!(said, Said::Exists(..) | Said::Unprotected(_));
            self.out.push(Effect::Stay(is_question));
        }
        self.out.push(Effect::Say(said));
        if self.place.is_none() && self.broken.is_none() && self.goal.is_none() && !self.is_closed {
            // Cette demande avait pris la place d'une recherche.
            self.seek();
        }
    }

    /// Le travail a un autre fichier. Ce que l'ancien n'a pas encore répondu ne compte plus.
    fn move_to(&mut self, errand: Errand) {
        self.demand(FileJob::Forget);
        self.errand = Some(errand);
        self.file = Writer::default();
        self.asked = None;
        self.wish = None;
        self.following = None;
        self.reopening = false;
        self.in_clear = false;
        self.is_exposed = false;
    }

    fn hide_if_closed(&mut self) {
        if self.is_closed {
            self.demand(FileJob::Hide);
        }
    }

    fn set_place(&mut self, place: Place, lock: Option<Lock>) {
        self.place = Some(place);
        self.sought = None;
        self.lock = lock;
        self.out.push(Effect::Freeze(lock.is_some()));
    }

    /// Le conflit d'un fichier retrouvé ailleurs est tranché. `is_chosen` : l'utilisateur a pris ce fichier-là, et ses versions y vont.
    fn lead_versions(&mut self, is_chosen: bool) {
        let old = self.following.take().filter(|_| is_chosen);
        if let (Some((old, since, _)), Some(place)) = (old, &self.place) {
            self.out.push(Effect::Moved(old, place.path.clone(), since));
        }
    }

    /// Deux onglets n'écrivent pas au même endroit : ce travail-ci n'a plus de fichier.
    fn lose_file(&mut self, other: Work, now: Duration) {
        let has_all = self.copy.holds == self.current.version().number() && self.draft.behind.is_none();
        let is_kept = self.copy.works && has_all;
        self.detach(now);
        // La copie dit encore que ce fichier est à lui, et n'a pas son nouveau nom.
        self.draft.hurry();
        self.out.push(Effect::Say(Said::LostFile(other, is_kept)));
    }

    /// Le nom de l'onglet, tant qu'il n'a pas de fichier.
    pub(crate) fn rename(&mut self, title: String) {
        self.title = title;
    }

    fn detach(&mut self, now: Duration) {
        self.demand(FileJob::Forget);
        self.errand = None;
        self.title = self.name();
        self.place = None;
        self.sought = None;
        self.known = None;
        self.following = None;
        self.outdated = false;
        self.lock = None;
        self.base = None;
        self.changed = true;
        self.broken = None;
        self.in_clear = false;
        self.is_exposed = false;
        self.file = Writer::default();
        self.draft.changed(now);
        self.out.push(Effect::Kept(None));
        self.out.push(Effect::Freeze(false));
    }

    /// Son fichier a maintenant cet état.
    fn saved(&mut self, saving: &Saving, proof: Saved, place: Place, now: Duration) {
        // Une copie peut se modifier, sauf si elle a été faite à l'octet faute de savoir la réécrire.
        let lock = saving
            .is_locked()
            .then(|| saving.not_yet.map_or(Lock::Newer, Lock::NotYet));
        self.insists = false;
        self.is_exposed = false;
        self.secrecy = self.secrecy.max(place.secrecy);
        self.known = Some(place.fingerprint.to_string());
        self.set_place(place, lock);
        let is_chosen = matches!(self.following, Some((.., true)));
        self.lead_versions(is_chosen);
        self.show_file(saving.clone());
        self.base = Some(saving.content());
        self.out.push(Effect::Kept(Some(Arc::clone(saving.document()))));
        self.doubt = false;
        self.alone = false;
        self.outdated = false;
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

    /// Ce travail vient de recevoir un contenu protégé : il ne s'écrit plus en clair sans un oui.
    pub(crate) fn protect(&mut self, secrecy: Secrecy) {
        self.secrecy = self.secrecy.max(secrecy);
    }

    /// Ce que contient maintenant son fichier : pour la liste des récents.
    pub(crate) fn show_file(&mut self, saving: Saving) {
        if let Some(place) = &self.place {
            self.out.push(Effect::Seen(Box::new(Seen {
                path: place.path.clone(),
                modified: place.modified,
                // Un travail protégé un jour le reste ici, même si son fichier ne l'est plus.
                secrecy: self.secrecy.max(place.secrecy),
                saving,
            })));
        }
    }

    /// Le fichier répond de nouveau comme il faut : reprend l'écriture, s'il reste à écrire.
    fn resume(&mut self, now: Duration) {
        if self.is_clean() {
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
        self.following = None;
        self.is_exposed = false;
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

    fn failed(&mut self, failure: Failure, now: Duration) {
        if self.file.run.take().is_some() {
            self.file.pace.succeeded();
            // Le fichier a peut-être cet état, qui n'est plus forcément celui de l'onglet.
            self.doubt |= failure.is_doubtful();
        }
        match self.asked.take() {
            Some(Asked::Theirs(_, true)) => return self.out.push(Effect::Say(Said::Failed(failure))),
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
        if std::mem::take(&mut self.insists) && !is_new && failure.cause() == Some(Cause::Refused) {
            self.is_awaited = false;
            self.out.push(Effect::Say(Said::Blocked));
        }
        let since = before.map_or(now, |broken| broken.since);
        let wait = match kind {
            Trouble::Held(_) => SOON,
            Trouble::Unreachable | Trouble::Missing if now.saturating_sub(since) < PATIENCE => SOON,
            _ => LATER,
        };
        if kind == Trouble::Missing && self.place.is_some() && self.is_clean() {
            self.orphan(now);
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
        self.conflict(found, now);
        if !self.is_clean() {
            return;
        }
        // Rien n'a changé ici : la nouvelle version prend la place.
        self.outdated = true;
        if self.away.is_some() {
            // Le travail change peut-être de fichier. Sinon, on reviendra.
            if let Some(broken) = &mut self.broken {
                broken.retry = Some(now + SOON);
            }
        } else if !self.is_closed && !self.reopening {
            let asked = Asked::Theirs(self.current.version(), false);
            self.ask(asked, FileJob::ReadTheirs(None));
        }
    }

    fn conflict(&mut self, found: Fingerprint, now: Duration) {
        self.is_awaited = false;
        self.is_exposed = false;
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
        if version != self.current.version() || is_dragging || self.away.is_some() {
            // Le schéma a changé depuis la demande : rien n'est remplacé.
            if !self.is_clean() {
                self.outdated = false;
                self.conflict(print, now);
            } else {
                // Tout a été annulé entre-temps : le fichier a toujours l'autre contenu, à relire.
                self.outdated = true;
                self.broken = None;
                self.look_at = Some(now + SOON);
            }
            return;
        }
        let Found { session, place, lock } = found;
        self.demand(FileJob::Adopt(print));
        self.is_exposed = false;
        self.secrecy = self.secrecy.max(place.secrecy);
        self.current = session.saving();
        self.base = Some(self.current.content());
        self.known = Some(print.to_string());
        self.changed = false;
        self.doubt = false;
        self.alone = false;
        self.outdated = false;
        self.broken = None;
        self.file.nothing_left();
        self.draft.nothing_left();
        // S'il reste une copie, c'est celle du travail remplacé.
        self.copy.works = false;
        if let Some(run) = &mut self.draft.run {
            run.is_replaced = true;
        }
        if self.is_closed {
            self.discard();
        }
        let saving = session.saving();
        self.out.push(Effect::Replace(Box::new(session)));
        self.set_place(place, lock);
        self.lead_versions(is_chosen);
        self.show_file(saving);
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
                self.copy.works = !self.copy.is_leaving && run.is_some_and(|run| !run.is_replaced);
            }
            RecoveryReply::Written(_, Err(failure)) => {
                self.draft.run = None;
                self.draft.pace.failed(now);
                self.copy.failed_at = Some(now);
                self.copy.failure = Some(failure.clone());
                self.copy.works = false;
                if self.draft.behind.is_none() {
                    // Seule sa fiche changeait : l'ancienne copie a tout le travail.
                    self.draft.nothing_left();
                    self.copy.failure = None;
                    self.copy.works = true;
                } else if self.path().is_some() && self.is_clean() && self.file.run.is_none() {
                    // Le fichier a tout le travail. Une écriture en route peut encore y mettre un autre état.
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
            RecoveryReply::Leftovers(..)
            | RecoveryReply::SetAside(..)
            | RecoveryReply::PutAside(_)
            | RecoveryReply::Erased(_) => {}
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
