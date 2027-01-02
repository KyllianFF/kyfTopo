//! Les onglets : les schémas ouverts, et tout ce qu'on fait de leurs fichiers.
//!
//! Aucun disque ni horloge ici. La fenêtre :
//!
//! 1. dit ce que fait l'utilisateur ([`Tabs::open`], [`Tabs::save`], [`Tabs::close`]…) ;
//! 2. donne chaque réponse du disque à [`Tabs::receive`] ;
//! 3. appelle [`Tabs::tick`] ensuite, et à l'heure de [`Tabs::wake`] ; elle envoie les demandes qu'il rend ;
//! 4. montre ce que disent [`Tabs::events`], [`Tabs::question`] et [`crate::file_texts`].
//!
//! L'heure est un temps écoulé depuis un moment quelconque, toujours le même.

mod home;
mod past;
mod removal;

pub use home::{Preview, Recents};
pub use past::History;
pub use removal::Which;

use crate::clipboard::Clipboard;
use crate::file_texts::Moment;
use crate::files::{
    self, Demand, Doomed, Errand, Failure, FileJob, FileReply, Keeping, Leaving, Leftover, LeftoverId,
    NotOpened, Overwrite, RecentId, RecoveryJob, RecoveryReply, Reply, ShelfJob, ShelfReply, Spare, State,
    Work, shown_name,
};
use crate::files::{Effect, Said};
use crate::import::Kept;
use crate::plan::Version;
use crate::session::Session;
use crate::settings::NewLook;
use kyf_edit::MAX_WEIGHT;
use kyf_model::{Cabling, Document};
use kyf_storage::{Cause, Erased, Fingerprint, Secrecy, Step, StorageError, Weight, safe_stem};
use std::collections::{HashSet, VecDeque};
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Les onglets fermés dont le fichier est connu, gardés pour « Rouvrir », au plus. Ceux sans fichier le sont tous.
const CLOSED: usize = 10;
/// Le nom d'un schéma sans fichier.
const UNTITLED: &str = "Nouveau schéma";

/// Un schéma ouvert.
pub struct Tab {
    session: Session,
    /// La version que l'on regarde à sa place. Rien d'elle ne s'enregistre.
    viewed: Option<Box<Session>>,
    keeping: Keeping,
    /// L'état du document la dernière fois qu'on l'a dit à `keeping`.
    told: Version,
    /// Celui d'un schéma neuf : tant qu'il n'en a pas changé, un autre peut prendre sa place.
    blank: Option<Version>,
    /// Plus grand : regardé plus récemment.
    seen: u64,
    /// Son tour parmi les fermés : le plus grand est le dernier fermé.
    closed_at: u64,
    /// L'utilisateur accepte de perdre ce qu'il a d'autre que son fichier, si toute la fermeture se fait. D'ici là, rien n'est jeté.
    is_given_up: bool,
    /// On a dit qu'il est fermé sans être dans son fichier.
    is_told: bool,
    /// Sa première modification depuis la dernière version gardée en route.
    worked_since: Option<Duration>,
}

impl Tab {
    fn new(session: Session, keeping: Keeping) -> Self {
        Self {
            told: session.version(),
            session,
            viewed: None,
            keeping,
            blank: None,
            seen: 0,
            closed_at: 0,
            is_given_up: false,
            is_told: false,
            worked_since: None,
        }
    }

    /// Ce qui le désigne, du début à la fin.
    pub fn work(&self) -> Work {
        self.keeping.work()
    }

    /// Le schéma, ou la version que l'on regarde à sa place : voir [`Tab::is_past`].
    pub fn session(&self) -> &Session {
        self.viewed.as_deref().unwrap_or(&self.session)
    }

    /// Vrai si l'on regarde une version : rien ne se modifie, et [`Tabs::save`] répond [`Save::Past`].
    pub fn is_past(&self) -> bool {
        self.viewed.is_some()
    }

    /// Son enregistrement.
    pub fn keeping(&self) -> &Keeping {
        &self.keeping
    }

    /// Le nom à écrire dans l'onglet.
    pub fn name(&self) -> String {
        self.keeping.name()
    }

    /// Où il en est.
    pub fn state(&self, now: Duration) -> State {
        self.keeping.state(now)
    }

    /// Vrai pour un schéma neuf auquel personne n'a touché.
    pub fn is_blank(&self) -> bool {
        let is_moving = self.keeping.is_moving();
        self.blank == Some(self.session.version()) && self.keeping.path().is_none() && !is_moving
    }

    /// Dit à l'automate ce qui a changé. Pendant un déplacement, rien : la session n'a pas de nouvel état.
    fn tell(&mut self, now: Duration) {
        if self.session.version() != self.told {
            self.told = self.session.version();
            // Il a accepté de perdre un autre travail que celui-ci.
            self.is_given_up = false;
            self.worked_since.get_or_insert(now);
            self.keeping.edited(self.session.saving(), now);
        }
    }

    /// Vrai si rien ne le retient : son travail est gardé, ou l'utilisateur accepte de le perdre.
    fn may_leave(&self, now: Duration) -> bool {
        self.is_given_up || self.keeping.leaving(now) == Leaving::Ready
    }

    /// Il ne se ferme plus. Un oui donné pour cette fermeture ne vaut pas pour la suivante.
    fn stay(&mut self, now: Duration) {
        self.keeping.stay(now);
        self.is_given_up = false;
    }

    fn leave(&mut self) {
        self.session.cancel_drag();
        self.session.hover_at(None);
    }
}

/// Un fichier demandé, qui n'a pas encore répondu.
struct Opening {
    errand: Errand,
    path: PathBuf,
    group: u64,
    /// La ligne des récents d'où vient la demande.
    from: Option<home::From>,
}

/// Des fichiers demandés d'un coup : leurs refus se disent ensemble.
struct Group {
    id: u64,
    asked: usize,
    left: usize,
    refused: Vec<(PathBuf, NotOpened)>,
    /// Vrai une fois qu'un des siens se voit.
    is_shown: bool,
}

/// Ce que l'utilisateur doit apprendre, une fois.
pub enum Event {
    /// Un schéma vient d'apparaître : sa vue reste à cadrer, la première fois qu'il se voit.
    Arrived(Work),
    /// Ces fichiers ne s'ouvrent pas, sur tant de demandés. Ils n'ont pas été changés.
    NotOpened(Vec<(PathBuf, NotOpened)>, usize),
    /// Une phrase, à montrer sur le plan.
    Said(Work, Notice),
    /// Ce fichier est changé ailleurs, mais ce qu'il contient ne se lit pas.
    TheirsNotOpened(Work, Box<NotOpened>),
}

/// Une phrase. Son texte est dans [`crate::file_texts`].
#[derive(Clone, Debug, PartialEq)]
pub enum Notice {
    /// Ctrl+S : c'est enregistré.
    Saved(String),
    /// Relu : il avait changé ailleurs.
    Reloaded(String),
    /// Il était déjà ouvert.
    AlreadyOpen(String),
    /// Les versions anciennes de tous les schémas sont effacées, ou presque.
    Thinned(Erased),
    /// « Chercher le fichier… » l'a trouvé, mais ses versions sont restées à l'ancienne place. Vrai s'il était déjà ouvert : cette phrase
    /// dit aussi ce que disait [`Notice::AlreadyOpen`], et prend sa place. Le dernier champ : l'ancienne place.
    VersionsStayed(String, bool, RecentId),
    /// « Enregistrer sous » vise le fichier d'un autre onglet.
    TakenBy(String),
    /// Un onglet avait un fichier, et le laisse à un autre : il s'appelle maintenant « (reprise) ».
    LostFile {
        /// Le nom de ce fichier, dans l'autre onglet.
        name: String,
        /// Son nouveau nom, si l'on regarde un autre onglet : « ce travail-ci » parlerait de celui-là.
        away: Option<String>,
        /// Faux si l'autre vient de se fermer, et que le disque ne l'avait pas encore appris.
        is_open: bool,
        /// Vrai si le brouillon a tout ce travail.
        is_kept: bool,
    },
    /// Fermé, sans fichier. Son travail est gardé.
    ClosedWithoutFile(String),
    /// Fermé, alors que son fichier attend un choix ou n'a pas pu s'écrire. Son travail n'est que dans la copie de reprise :
    /// [`Tabs::reopen`] le rend.
    ClosedUnsaved(String, Failure),
    /// Le fichier s'ouvre, mais un onglet fermé garde un travail qui n'y est pas : [`Tabs::reopen`] le rend.
    Waiting(String),
    /// Revenu, sans fichier.
    Back(String),
    /// Un dessin d'un autre programme est devenu ce schéma.
    Imported(String),
    /// Un dessin est devenu autant de schémas.
    AllImported(usize),
    /// Une demande a échoué ; rien n'a changé.
    Failed(String, Failure),
    /// Windows refuse encore d'écrire, alors que l'utilisateur vient de le demander.
    Blocked(String),
    /// La copie n'est pas chiffrée, alors que Windows avait dit qu'elle le serait.
    InClear(String),
    /// Un reste n'a pas pu être écarté : il est toujours là.
    NotSetAside(String, Failure),
    /// Son fichier est à la Corbeille de Windows : [`Tabs::restore`] le remet. Vrai si son onglet s'est fermé.
    Recycled(String, bool),
    /// Il n'est pas à la Corbeille : son dernier travail n'a pas pu s'enregistrer d'abord. Rien n'a bougé. Vrai s'il a un onglet : celui
    /// où cela se dit.
    NotRecycled(String, bool),
    /// Rien n'a bougé : l'onglet où cela se dit a ouvert ce fichier par un autre chemin.
    OpenElsewhere(String),
    /// Il est revenu à sa place.
    Restored(String),
    /// Il est toujours à la Corbeille.
    NotRestored(String, Failure),
    /// Ni à la Corbeille, ni effacé : le fichier n'a pas bougé.
    NotRemoved(String, Failure),
    /// Le fichier est effacé. Ses versions, selon la question.
    Erased(String),
    /// Le fichier était déjà parti : ce poste n'en garde plus rien.
    Cleared(String),
    /// Le fichier est effacé, mais il en reste quelque chose sur ce poste : tant de fichiers à nous. Vrai s'ils partiront au prochain
    /// lancement.
    PartlyErased(String, usize, bool),
    /// Pareil, pour un fichier déjà parti.
    PartlyCleared(String, usize, bool),
    /// Au lancement : un arrêt a coupé son effacement, et l'on ne sait pas si le fichier est parti par là. Rien d'autre ne s'est effacé.
    /// Deux fichiers peuvent avoir ce nom : le second champ dit lequel.
    EraseCut(String, RecentId),
    /// Une version ne s'ouvre pas. Rien n'a changé.
    VersionLost(String),
    /// L'état présent n'a pas pu être gardé : on n'est pas revenu à une version. Rien n'a changé.
    NotGoneBack(String, Failure),
}

/// Un travail gardé qu'aucun onglet ne montre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeptWork {
    /// Fermé depuis le lancement.
    Closed(Work),
    /// Laissé par un autre lancement.
    Left(LeftoverId),
}

/// Un travail gardé qui a un fichier, mais qui n'y est pas en entier. Voir [`Tabs::unsaved`].
pub struct Unsaved<'a> {
    /// Pour le rouvrir.
    pub kept: KeptWork,
    /// Son fichier.
    pub file: RecentId,
    /// Le nom qu'aura son onglet.
    pub name: String,
    /// Le schéma.
    pub session: &'a Session,
    /// Sa date, s'il vient d'un autre lancement.
    pub written: Option<Duration>,
    /// Vrai s'il s'ouvre à côté, sans fichier : le sien a déjà un onglet, ou attend un travail plus récent.
    pub goes_beside: bool,
}

/// Une question qui attend une réponse.
#[derive(Clone, PartialEq, Eq)]
pub enum Question {
    /// Fermer perdrait du travail : [`Tabs::stay`], [`Tabs::close_anyway`], ou enregistrer ailleurs.
    Leave(Work),
    /// La copie d'un schéma chiffré par Windows ne le serait pas à cet endroit, ou son fichier ne l'est plus : [`Tabs::accept_in_clear`], [`Tabs::refuse_in_clear`],
    /// ou enregistrer ailleurs. Rien n'est encore écrit.
    Unprotected(Work, PathBuf),
    /// Un fichier porte déjà ce nom : [`Tabs::replace`] ou [`Tabs::keep_other`].
    Replace(Work, PathBuf),
    /// Le fichier a changé ailleurs : [`Tabs::choose`].
    Conflict(Work),
    /// Pas de Corbeille où est ce fichier, et rien n'est effacé : [`Tabs::erase`] ou [`Tabs::spare`].
    NoBin(Doomed),
    /// « Supprimer pour de bon ? » : [`Tabs::erase`] ou [`Tabs::spare`].
    Erase(Doomed),
    /// Fermer perdrait un texte que ce schéma a refusé. La fenêtre le tient et pose la question : jamais [`Tabs::question`].
    Text {
        /// Le schéma où il s'écrivait.
        work: Work,
        /// kyfTopo se ferme, et pas seulement l'onglet.
        quits: bool,
        /// On a demandé à le copier, et il ne l'est pas.
        is_stuck: bool,
    },
}

impl Question {
    /// Le travail qu'elle concerne. Celui d'un fichier qui n'est pas ouvert n'a pas d'onglet.
    pub fn work(&self) -> Work {
        match self {
            Self::Leave(work)
            | Self::Unprotected(work, _)
            | Self::Replace(work, _)
            | Self::Conflict(work)
            | Self::Text { work, .. } => *work,
            Self::NoBin(doomed) | Self::Erase(doomed) => doomed.work(),
        }
    }
}

/// Sans chemin entier : voir [`files::Place`].
impl fmt::Debug for Question {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (name, work, path) = match self {
            Self::Leave(work) => ("Leave", work, None),
            Self::Unprotected(work, path) => ("Unprotected", work, Some(path)),
            Self::Replace(work, path) => ("Replace", work, Some(path)),
            Self::Conflict(work) => ("Conflict", work, None),
            Self::NoBin(doomed) => ("NoBin", &doomed.work, Some(&doomed.path)),
            Self::Erase(doomed) => ("Erase", &doomed.work, Some(&doomed.path)),
            Self::Text { work, .. } => ("Text", work, None),
        };
        let mut shown = f.debug_tuple(name);
        shown.field(work);
        if let Some(path) = path {
            shown.field(&files::Hidden(path));
        }
        shown.finish()
    }
}

/// La réponse à [`Question::Conflict`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// « Enregistrer la mienne à côté ».
    Beside,
    /// « Garder la mienne ».
    Mine,
    /// « Prendre celle du disque ».
    Theirs,
    /// Plus tard. Le fichier n'est plus écrit ; la copie de reprise suit.
    Later,
    /// « Choisir… » : reposer la question.
    Again,
}

/// Ce que devient Ctrl+S.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Save {
    /// C'est parti : la réponse sera [`Notice::Saved`], ou l'état de l'onglet dira pourquoi pas.
    Underway,
    /// Il faut d'abord demander où : [`Tabs::suggested`], puis [`Tabs::save_as`].
    Where,
    /// On regarde seulement : proposer d'enregistrer une copie.
    ReadOnly,
    /// On regarde une version : il n'y a rien à enregistrer.
    Past,
}

/// Un nom déjà pris, en attendant oui ou non.
struct Replacing {
    work: Work,
    path: PathBuf,
    found: Fingerprint,
    /// Une copie en clair est déjà acceptée.
    in_clear: bool,
}

/// Les onglets. Il peut n'y en avoir aucun.
#[derive(Default)]
pub struct Tabs {
    /// Dans l'ordre affiché.
    all: Vec<Tab>,
    shown: Option<Work>,
    /// Les fermés, avec leur rang, le dernier à la fin.
    closed: Vec<(usize, Tab)>,
    opening: Vec<Opening>,
    groups: Vec<Group>,
    leftovers: Vec<Leftover>,
    /// Ceux que l'on vient d'écarter, tant que le disque n'a pas répondu.
    leaving: Vec<Leftover>,
    /// De même, les travaux fermés depuis le lancement, avec leur rang.
    going_aside: Vec<(usize, Tab)>,
    unreadable: usize,
    /// Ce que d'autres lancements ont laissé se lit.
    is_looking: bool,
    replacing: Option<Replacing>,
    /// La copie qui ne serait pas chiffrée.
    unprotected: Option<(Work, PathBuf)>,
    recents: Recents,
    history: Option<History>,
    /// Les fichiers retrouvés dont les versions sont en route, de cette place à cette autre.
    moving: Vec<(RecentId, RecentId)>,
    removing: removal::Removing,
    clipboard: Clipboard,
    out: Vec<Demand>,
    events: VecDeque<Event>,
    /// L'heure du poste : voir [`Tabs::set_local`].
    local: Option<fn(Duration) -> Moment>,
    /// Vrai si kyfTopo a le clavier.
    is_active: bool,
    /// Vrai si kyfTopo se ferme.
    is_leaving: bool,
    counter: u64,
    /// Ce que montre un schéma vide : le réglage.
    look: NewLook,
    kept_versions: usize,
    weight: Option<Weight>,
}

impl Tabs {
    /// Aucun onglet.
    pub fn new() -> Self {
        Self {
            is_active: true,
            ..Self::default()
        }
    }

    /// L'heure du poste, celle de [`crate::file_texts::Clock`] : les versions se gardent par jour. Sans elle, c'est celle de Greenwich.
    pub fn set_local(&mut self, local: fn(Duration) -> Moment) {
        self.local = Some(local);
    }

    /// Les onglets, dans l'ordre affiché.
    pub fn all(&self) -> &[Tab] {
        &self.all
    }

    /// L'onglet que l'on regarde.
    pub fn shown(&self) -> Option<&Tab> {
        self.get(self.shown?)
    }

    /// Un onglet.
    pub fn get(&self, work: Work) -> Option<&Tab> {
        self.all.iter().find(|tab| tab.work() == work)
    }

    /// Le schéma que l'on regarde, pour le changer.
    pub fn session_mut(&mut self) -> Option<&mut Session> {
        self.desk().map(|(session, _)| session)
    }

    /// Le même, avec la copie : ce qu'il faut aux outils.
    pub fn desk(&mut self) -> Option<(&mut Session, &mut Clipboard)> {
        let shown = self.shown?;
        let tab = self.all.iter_mut().find(|tab| tab.work() == shown)?;
        let session = match &mut tab.viewed {
            Some(viewed) => viewed,
            None => &mut tab.session,
        };
        Some((session, &mut self.clipboard))
    }

    /// Ce qui est arrivé depuis le dernier appel.
    pub fn events(&mut self) -> impl Iterator<Item = Event> + '_ {
        self.events.drain(..)
    }

    /// La question à poser, s'il y en a une. La même tant qu'elle n'a pas de réponse.
    pub fn question(&self, now: Duration) -> Option<Question> {
        let is_there = |work: Work| self.get(work).is_some();
        if let Some((work, path)) = self.unprotected() {
            return Some(Question::Unprotected(work, path.to_owned()));
        }
        if let Some(one) = self.replacing.as_ref().filter(|one| is_there(one.work)) {
            return Some(Question::Replace(one.work, one.path.clone()));
        }
        let is_asked = |tab: &&Tab| tab.keeping.is_closing() && !tab.is_given_up;
        let mut leaving = self.all.iter().filter(is_asked);
        if let Some(tab) = leaving.find(|tab| tab.keeping.leaving(now) == Leaving::Ask) {
            return Some(Question::Leave(tab.work()));
        }
        if let Some(question) = self.removing.question() {
            return Some(question.clone());
        }
        let shown = self.shown().filter(|tab| tab.keeping.asks_choice());
        let is_still = |tab: &&Tab| tab.session.dragged().is_none() && !tab.keeping.is_closing();
        shown.filter(is_still).map(|tab| Question::Conflict(tab.work()))
    }

    /// Ce qui s'écrirait en clair : une copie demandée, ou le fichier du schéma que l'on regarde.
    fn unprotected(&self) -> Option<(Work, &Path)> {
        let copy = self.unprotected.as_ref();
        if let Some((work, path)) = copy.filter(|(work, _)| self.get(*work).is_some()) {
            return Some((*work, path));
        }
        let shown = self.shown()?;
        let is_busy = shown.session.dragged().is_some() || shown.keeping.is_closing();
        let path = shown.keeping.asks_protection().filter(|_| !is_busy)?;
        Some((shown.work(), path))
    }

    /// Ce que montre un schéma vide, à partir du prochain : le réglage. Les modèles gardent ce qui a été choisi pour eux.
    pub fn set_look(&mut self, look: NewLook) {
        self.look = look;
    }

    /// « + » et Ctrl+N : un schéma vide. S'il y en a déjà un auquel personne n'a touché, y ramène ; si le réglage a changé depuis, un
    /// neuf prend sa place.
    pub fn add(&mut self, now: Duration) -> Work {
        let mut rank = self.all.len();
        let blank = self.all.iter().position(Tab::is_blank);
        if let Some(own) = blank {
            let (work, document) = (self.all[own].work(), self.all[own].session().document());
            let is_same = document.cabling().shape == self.look.shape
                && document.labels() == self.look.level.over(document.labels());
            if is_same || self.all[own].keeping.is_closing() {
                self.show(work, now);
                return work;
            }
            self.shown.take_if(|shown| *shown == work);
            self.all.remove(own);
            rank = own;
        }
        let title = self.unique(UNTITLED);
        // Un titre si court est toujours accepté.
        let document = Document::new(UNTITLED, Vec::new(), Vec::new()).unwrap_or_default();
        let (cabling, labels) = (document.cabling(), self.look.level.over(document.labels()));
        let document = document
            .with_cabling(Cabling {
                shape: self.look.shape,
                ..cabling
            })
            .with_labels(labels);
        self.start(document, title, true, rank, now)
    }

    /// Un schéma tout fait, sans fichier : un modèle, ou un exemple. Son modèle ne change jamais. Un schéma vide intact, si c'est lui que
    /// l'on regarde, lui laisse sa place et son nom.
    pub fn add_from(&mut self, document: Document, now: Duration) -> Work {
        self.add_named(document, UNTITLED, now)
    }

    /// Le même, qui porte ce nom : celui de son modèle, puis « Étage 2 » s'il est pris.
    pub fn add_named(&mut self, document: Document, name: &str, now: Duration) -> Work {
        let rank = self.make_room();
        let title = self.unique(name);
        self.start(document, title, false, rank, now)
    }

    fn start(
        &mut self,
        document: Document,
        title: String,
        is_blank: bool,
        rank: usize,
        now: Duration,
    ) -> Work {
        let session = Session::new(document);
        let work = Work::start();
        let keeping = Keeping::blank(work, title, &session);
        let mut tab = Tab::new(session, keeping);
        tab.blank = is_blank.then(|| tab.session.version());
        self.insert(rank, tab);
        self.show(work, now);
        work
    }

    /// Ce nom, ou le premier libre ensuite : « Nouveau schéma 2 ».
    fn unique(&self, title: &str) -> String {
        let is_taken = |name: &str| {
            let closed = self.closed.iter().map(|(_, tab)| tab);
            self.all.iter().chain(closed).any(|tab| tab.name() == name)
        };
        if !is_taken(title) {
            return title.to_owned();
        }
        let mut names = (2_u64..).map(|number| format!("{title} {number}"));
        names
            .find(|name| !is_taken(name))
            .unwrap_or_else(|| title.to_owned())
    }

    /// Met un onglet à ce rang, et le signale à la fenêtre.
    fn insert(&mut self, rank: usize, tab: Tab) {
        self.events.push_back(Event::Arrived(tab.work()));
        self.all.insert(rank.min(self.all.len()), tab);
    }

    /// Ouvre des fichiers, chacun dans son onglet. Un fichier déjà ouvert ramène au sien.
    pub fn open(&mut self, paths: impl IntoIterator<Item = PathBuf>) {
        self.open_from(paths, None);
    }

    fn open_from(&mut self, paths: impl IntoIterator<Item = PathBuf>, from: Option<home::From>) {
        self.counter += 1;
        let group = self.counter;
        let before = self.opening.len();
        for path in paths {
            let errand = Errand::new(Work::start(), &path);
            self.out
                .push(Demand::File(errand.clone(), FileJob::Open(path.clone())));
            self.opening.push(Opening {
                errand,
                path,
                group,
                from,
            });
        }
        let asked = self.opening.len() - before;
        if asked > 0 {
            self.groups.push(Group {
                id: group,
                asked,
                left: asked,
                refused: Vec::new(),
                is_shown: false,
            });
        }
    }

    /// Combien de fichiers s'ouvrent encore.
    pub fn is_opening(&self) -> usize {
        self.opening.len()
    }

    /// « Ouvrir cette version » : à côté, sans fichier. L'original reste où il est.
    pub fn open_spare(&mut self, path: &Path, spare: Spare, now: Duration) -> Work {
        let title = self.unique(&files::shown_name(path));
        self.add_work(spare.session, &title, spare.secrecy, now)
    }

    /// Des schémas lus dans un dessin, chacun dans son onglet et sans fichier. Le premier se voit ; un schéma vide intact, si c'est lui que
    /// l'on regarde, leur laisse sa place.
    pub fn import(&mut self, kept: Kept, now: Duration) {
        let count = kept.schemas.len();
        if count == 0 {
            return;
        }
        let rank = self.make_room();
        let mut first = None;
        for (place, (title, mut session)) in kept.schemas.into_iter().enumerate() {
            session.set_kept(None);
            let work = Work::start();
            let title = self.unique(&title);
            let keeping = Keeping::loose(work, title.clone(), &session, kept.secrecy, now);
            self.insert(rank + place, Tab::new(session, keeping));
            first = first.or(Some((work, title)));
        }
        let Some((work, title)) = first else { return };
        self.show(work, now);
        let notice = if count == 1 {
            Notice::Imported(title)
        } else {
            Notice::AllImported(count)
        };
        self.events.push_back(Event::Said(work, notice));
    }

    /// Un travail qui n'est dans aucun fichier : sa copie de reprise s'écrit tout de suite.
    fn add_work(&mut self, mut session: Session, title: &str, secrecy: Secrecy, now: Duration) -> Work {
        session.set_kept(None);
        let work = Work::start();
        let keeping = Keeping::loose(work, title.to_owned(), &session, secrecy, now);
        self.insert(self.all.len(), Tab::new(session, keeping));
        self.show(work, now);
        work
    }

    /// Montre un onglet. Celui que l'on quitte s'enregistre tout de suite.
    ///
    /// Donner d'abord [`crate::tools::Input::FocusLost`] aux outils : leur geste appartient au schéma quitté.
    pub fn show(&mut self, work: Work, now: Duration) {
        if self.get(work).is_none() {
            return;
        }
        if self.shown != Some(work)
            && let Some(left) = self.tab(self.shown)
        {
            left.leave();
            left.tell(now);
            left.keeping.flush();
            left.keeping.watch(false, now);
        }
        self.shown = Some(work);
        self.counter += 1;
        let (seen, is_active) = (self.counter, self.is_active);
        if let Some(tab) = self.tab(Some(work)) {
            tab.seen = seen;
            tab.keeping.watch(is_active, now);
        }
    }

    /// L'onglet suivant, ou précédent, dans l'ordre affiché et en boucle.
    pub fn show_next(&mut self, forward: bool, now: Duration) {
        let Some(rank) = self.shown.and_then(|work| self.rank(work)) else {
            return;
        };
        let count = self.all.len();
        let next = if forward { rank + 1 } else { rank + count - 1 } % count;
        self.show(self.all[next].work(), now);
    }

    /// Change le rang d'un onglet.
    pub fn place(&mut self, work: Work, rank: usize) {
        if let Some(from) = self.rank(work) {
            let tab = self.all.remove(from);
            self.all.insert(rank.min(self.all.len()), tab);
        }
    }

    /// Son rang, à partir de 0.
    pub fn rank(&self, work: Work) -> Option<usize> {
        self.all.iter().position(|tab| tab.work() == work)
    }

    /// kyfTopo prend ou perd le clavier. En le perdant, ce qui attend s'écrit : l'utilisateur va peut-être ouvrir le fichier ailleurs.
    pub fn activate(&mut self, active: bool, now: Duration) {
        self.is_active = active;
        if let Some(tab) = self.tab(self.shown) {
            tab.keeping.watch(active, now);
        }
        if !active {
            for tab in &mut self.all {
                tab.tell(now);
                tab.keeping.flush();
            }
        }
    }

    /// Ctrl+S.
    pub fn save(&mut self, work: Work, now: Duration) -> Save {
        let Some(tab) = self.tab(Some(work)) else {
            return Save::Underway;
        };
        if tab.is_past() {
            return Save::Past;
        }
        if tab.keeping.path().is_none() {
            return Save::Where;
        }
        if tab.keeping.lock().is_some() {
            return Save::ReadOnly;
        }
        tab.tell(now);
        tab.keeping.save(now);
        Save::Underway
    }

    /// « Réessayer ».
    pub fn retry(&mut self, work: Work, now: Duration) {
        if let Some(tab) = self.tab(Some(work)) {
            tab.tell(now);
            tab.keeping.retry(now);
        }
    }

    /// Le dossier et le nom à proposer pour « Enregistrer sous ». Sans dossier : celui de Windows.
    pub fn suggested(&self, work: Work) -> (Option<PathBuf>, String) {
        let Some(tab) = self.get(work) else {
            return (None, String::new());
        };
        let folder = tab.keeping.path().and_then(Path::parent).map(files::shown_path);
        let name = safe_stem(&tab.name());
        (folder, format!("{name}.{}", files::EXTENSION))
    }

    /// « Enregistrer sous », vers un nom que la fenêtre de Windows vient de rendre. Elle a déjà demandé s'il fallait remplacer ; mais
    /// si l'extension manquait, elle parlait d'un autre fichier : kyfTopo repose alors la question. Sans effet pendant qu'on regarde une
    /// version : voir [`Save::Past`].
    pub fn save_as(&mut self, work: Work, path: &Path, now: Duration) {
        let (path, is_added) = files::with_extension(path);
        let overwrite = if is_added {
            Overwrite::Ask
        } else {
            Overwrite::Confirmed
        };
        self.write_to(work, path, overwrite, false, now);
    }

    fn write_to(&mut self, work: Work, path: PathBuf, overwrite: Overwrite, in_clear: bool, now: Duration) {
        // Ce que l'on voit n'est pas ce qui s'écrirait.
        if self.get(work).is_some_and(Tab::is_past) {
            return;
        }
        self.is_leaving = false;
        // Une nouvelle demande répond aux questions de la précédente.
        self.replacing.take_if(|one| one.work == work);
        self.unprotected.take_if(|(one, _)| *one == work);
        if let Some(tab) = self.tab(Some(work)) {
            tab.tell(now);
            tab.keeping.save_as(path, overwrite, in_clear);
        }
        self.stay(now);
    }

    /// « Enregistrer sans protection », à [`Question::Unprotected`]. Ferme aussi ses versions. Si le nom est pris aussi, l'autre question vient ensuite.
    pub fn accept_in_clear(&mut self, now: Duration) {
        let Some((work, _)) = self.unprotected() else {
            return;
        };
        self.end_history(work);
        let is_copy = self.unprotected.take_if(|(one, _)| *one == work).is_some();
        self.is_leaving = false;
        if let Some(tab) = self.tab(Some(work)) {
            tab.tell(now);
            if is_copy {
                tab.keeping.accept_in_clear();
            } else {
                tab.keeping.accept_exposed(now);
            }
        }
        self.stay(now);
    }

    /// « Annuler » : rien n'est écrit, et le schéma garde son fichier.
    pub fn refuse_in_clear(&mut self) {
        let Some((work, _)) = self.unprotected() else {
            return;
        };
        let is_copy = self.unprotected.take_if(|(one, _)| *one == work).is_some();
        if let Some(tab) = self.tab(Some(work)) {
            if is_copy {
                tab.keeping.refuse_in_clear();
            } else {
                tab.keeping.refuse_exposed();
            }
        }
    }

    /// Oui à [`Question::Replace`]. Ferme les versions de ce schéma, si l'on en regarde une. S'il a encore changé, la question revient.
    pub fn replace(&mut self, now: Duration) {
        if let Some(one) = self.replacing.take() {
            // Une version que l'on regarde rend sa place au schéma : c'est lui qui s'écrit.
            self.end_history(one.work);
            self.write_to(one.work, one.path, Overwrite::Only(one.found), one.in_clear, now);
        }
    }

    /// Non : rien n'est écrit.
    pub fn keep_other(&mut self) {
        self.replacing = None;
    }

    /// « Chercher le fichier… ».
    pub fn find(&mut self, work: Work, path: PathBuf) {
        if let Some(tab) = self.tab(Some(work)) {
            tab.keeping.find(path);
        }
    }

    /// La réponse à [`Question::Conflict`].
    pub fn choose(&mut self, work: Work, choice: Choice, now: Duration) {
        let Some(tab) = self.tab(Some(work)) else {
            return;
        };
        tab.tell(now);
        match choice {
            Choice::Beside => tab.keeping.choose_beside(),
            Choice::Mine => tab.keeping.choose_mine(),
            Choice::Theirs => tab.keeping.choose_theirs(),
            Choice::Later => tab.keeping.postpone(true),
            Choice::Again => tab.keeping.postpone(false),
        }
    }

    /// Ferme un onglet, dès que son travail est quelque part. Sinon, [`Question::Leave`].
    pub fn close(&mut self, work: Work, now: Duration) {
        self.end_history(work);
        if let Some(tab) = self.tab(Some(work)) {
            tab.leave();
            tab.tell(now);
            tab.keeping.close(false, now);
        }
    }

    /// kyfTopo se ferme : les onglets restent là jusqu'à ce que [`Tabs::is_ready_to_quit`] le permette.
    pub fn quit(&mut self, now: Duration) {
        self.is_leaving = true;
        self.leave_with(now, |_| true);
    }

    /// Demande à ces onglets de se fermer avec kyfTopo. Le délai de ceux qui se ferment déjà continue.
    fn leave_with(&mut self, now: Duration, is_going: impl Fn(&Tab) -> bool) {
        for tab in self.all.iter_mut().filter(|tab| is_going(tab)) {
            tab.leave();
            tab.tell(now);
            tab.keeping.close(true, now);
        }
        for (_, tab) in &mut self.closed {
            tab.keeping.linger(now);
        }
    }

    /// Vrai si tout est gardé. Finir par [`Tabs::tick`], envoyer ses demandes, puis [`crate::files::Disks::finish`].
    pub fn is_ready_to_quit(&self, now: Duration) -> bool {
        let lingers = self.closed.iter().any(|(_, tab)| tab.keeping.lingers(now));
        self.is_leaving && !lingers && self.all.iter().all(|tab| tab.may_leave(now))
    }

    /// « Rester » : plus rien ne se ferme, et ce qu'on allait fermer sans garder redevient comme avant.
    pub fn stay(&mut self, now: Duration) {
        self.is_leaving = false;
        for tab in &mut self.all {
            tab.stay(now);
        }
        for (_, tab) in &mut self.closed {
            tab.keeping.stop_lingering();
        }
    }

    /// « Fermer sans garder ». Ses derniers changements seront perdus quand tout ce qui se ferme avec lui pourra le faire : d'ici là,
    /// [`Tabs::stay`] le rend. Rend vrai si kyfTopo se ferme, et que plus rien ne le retient.
    pub fn close_anyway(&mut self, work: Work, now: Duration) -> bool {
        if let Some(tab) = self.all.iter_mut().find(|tab| tab.work() == work) {
            tab.is_given_up = true;
        }
        self.drop_given_up(now);
        self.is_ready_to_quit(now)
    }

    /// Retire les onglets que l'on accepte de perdre, si plus aucun autre ne retient la fermeture. Quand kyfTopo se ferme, ils partent
    /// avec lui.
    fn drop_given_up(&mut self, now: Duration) {
        let is_held = |tab: &Tab| tab.keeping.is_closing() && !tab.may_leave(now);
        if self.is_leaving || self.all.iter().any(is_held) {
            return;
        }
        self.set_drafts_aside(now);
        while let Some(rank) = self.all.iter().position(|tab| tab.is_given_up) {
            self.drop_tab(rank, now);
        }
    }

    /// Le brouillon d'un travail que l'on accepte de perdre est plus ancien que lui : il va dans les versions, pour ne pas revenir au
    /// lancement suivant à la place de ce qui a été jeté.
    fn set_drafts_aside(&mut self, now: Duration) {
        let given_up = self.all.iter_mut().filter(|tab| tab.is_given_up);
        let works = given_up.map(|tab| {
            tab.keeping.set_draft_aside();
            tab.work()
        });
        for work in works.collect::<Vec<_>>() {
            self.follow(work, now);
        }
    }

    /// Retire un onglet pour de bon.
    fn drop_tab(&mut self, rank: usize, now: Duration) {
        let tab = self.all.remove(rank);
        self.forget(&tab);
        self.show_neighbour(rank, tab.work(), now);
    }

    fn forget(&mut self, tab: &Tab) {
        for errand in tab.keeping.errands() {
            self.out.push(Demand::File(errand.clone(), FileJob::Forget));
        }
    }

    /// Un onglet vient de partir de ce rang : s'il se voyait, son voisin de droite prend sa place ; à défaut, celui de gauche.
    fn show_neighbour(&mut self, rank: usize, gone: Work, now: Duration) {
        if self.shown == Some(gone) {
            self.shown = None;
            let next = self.all.get(rank).or_else(|| self.all.last()).map(Tab::work);
            if let Some(next) = next {
                self.show(next, now);
            }
        }
    }

    /// Ferme ceux dont le travail est gardé.
    fn close_ready(&mut self, now: Duration) {
        while !self.is_leaving {
            let is_ready = |tab: &Tab| tab.keeping.is_closing() && tab.keeping.leaving(now) == Leaving::Ready;
            let Some(rank) = self.all.iter().position(is_ready) else {
                return self.drop_given_up(now);
            };
            let mut tab = self.all.remove(rank);
            let work = tab.work();
            tab.keeping.closed();
            if tab.keeping.path().is_none() && tab.keeping.has_copy() {
                let notice = Notice::ClosedWithoutFile(tab.name());
                self.events.push_back(Event::Said(work, notice));
            }
            if !tab.is_blank() {
                self.push_closed(rank, tab);
            }
            self.show_neighbour(rank, work, now);
        }
    }

    /// Un onglet fermé dont le fichier n'a pas le travail, parce qu'il attend un choix ou ne s'écrit pas : le dit une fois, et le met en
    /// tête de « Rouvrir ». La réponse du disque peut venir après la fermeture.
    fn tell_unsaved(&mut self) {
        let is_owed = |tab: &Tab| {
            let is_only_copied = tab.keeping.has_unsaved() && tab.keeping.has_copy();
            is_only_copied && !tab.is_told && tab.keeping.path().is_some() && tab.keeping.failure().is_some()
        };
        while let Some(rank) = self.closed.iter().position(|(_, tab)| is_owed(tab)) {
            let (place, mut tab) = self.closed.remove(rank);
            tab.is_told = true;
            let (work, name, failure) = (tab.work(), tab.name(), tab.keeping.failure().cloned());
            self.push_closed(place, tab);
            if let Some(failure) = failure {
                self.say(work, Notice::ClosedUnsaved(name, failure));
            }
        }
    }

    /// Oublie les plus anciens onglets fermés dont tout est dans le fichier.
    fn forget_closed(&mut self) {
        let is_plain = |tab: &Tab| tab.keeping.is_settled();
        while self.closed.iter().filter(|(_, tab)| is_plain(tab)).count() > CLOSED {
            let Some(rank) = self.closed.iter().position(|(_, tab)| is_plain(tab)) else {
                return;
            };
            let (_, tab) = self.closed.remove(rank);
            self.forget(&tab);
        }
    }

    /// Vrai si « Rouvrir » a quelque chose à rendre.
    pub fn can_reopen(&self) -> bool {
        !self.closed.is_empty()
    }

    /// Rend le dernier onglet fermé : même schéma, même rang, mêmes annulations.
    pub fn reopen(&mut self, now: Duration) {
        if let Some(last) = self.closed.len().checked_sub(1) {
            self.reopen_at(last, now);
        }
    }

    fn reopen_at(&mut self, which: usize, now: Duration) {
        let (rank, mut tab) = self.closed.remove(which);
        tab.keeping.reopened(now);
        (tab.is_told, tab.is_given_up) = (false, false);
        let work = tab.work();
        self.all.insert(rank.min(self.all.len()), tab);
        self.show(work, now);
    }

    /// Les schémas sans fichier que l'on a fermés depuis le lancement, le dernier d'abord. L'accueil les montre avec ceux des lancements
    /// d'avant : voir [`Tabs::leftovers`].
    pub fn closed_drafts(&self) -> impl Iterator<Item = &Tab> {
        let closed = self.closed.iter().rev().map(|(_, tab)| tab);
        closed.filter(|tab| tab.keeping.path().is_none())
    }

    /// Un schéma fermé avant que son plan n'arrive, le dernier d'abord. L'accueil le montre : il lui faut le plan de son document.
    /// `has_failed` : le calcul de cet état a échoué, et un autre schéma passe.
    pub fn closed_undrawn(&mut self, has_failed: impl Fn(Version) -> bool) -> Option<&mut Session> {
        let closed = self.closed.iter_mut().rev().map(|(_, tab)| &mut tab.session);
        closed.into_iter().find(|session| {
            let draft = session.draft();
            draft.is_some_and(|draft| !has_failed(draft.version()))
        })
    }

    /// Les schémas fermés depuis le lancement dont le fichier n'a pas tout le travail, le dernier d'abord. [`Tabs::reopen_kept`] en
    /// rouvre un.
    pub fn closed_unsaved(&self) -> impl Iterator<Item = &Tab> {
        let closed = self.closed.iter().rev().map(|(_, tab)| tab);
        closed.filter(|tab| tab.keeping.path().is_some() && tab.keeping.has_unsaved())
    }

    /// Les fichiers des schémas fermés que l'on peut rouvrir.
    pub fn closed_files(&self) -> impl Iterator<Item = &Path> {
        self.closed.iter().filter_map(|(_, tab)| tab.keeping.path())
    }

    /// Tous les travaux gardés dont le fichier n'a pas tout, fermés depuis le lancement ou laissés par un autre : le plus récent d'abord.
    pub fn unsaved(&self) -> Vec<Unsaved<'_>> {
        let closed = self.closed_unsaved().filter_map(|tab| {
            Some(Unsaved {
                kept: KeptWork::Closed(tab.work()),
                file: RecentId::of(tab.keeping.path()?),
                name: tab.name(),
                session: tab.session(),
                written: None,
                goes_beside: false,
            })
        });
        let left = self.leftovers.iter().filter_map(|left| {
            Some(Unsaved {
                kept: KeptWork::Left(left.id),
                file: RecentId::of(left.note.path.as_ref()?),
                name: left.note.name.clone(),
                session: &left.session,
                written: Some(Duration::from_secs(left.note.written)),
                goes_beside: false,
            })
        });
        // Un seul par fichier peut encore y aller : celui de son onglet, ou le premier d'ici.
        let open = self.all.iter().filter_map(|tab| tab.keeping.path());
        let mut taken: HashSet<RecentId> = open.map(RecentId::of).collect();
        let mut all: Vec<_> = closed.chain(left).collect();
        for one in &mut all {
            if !taken.insert(one.file) {
                one.goes_beside = true;
                one.name = files::beside(&one.name);
            }
        }
        all
    }

    /// Vrai si ce travail s'ouvre à côté, sans fichier : voir [`Unsaved::goes_beside`].
    fn goes_beside(&self, kept: KeptWork) -> bool {
        self.unsaved()
            .iter()
            .any(|one| one.kept == kept && one.goes_beside)
    }

    /// Rouvre un travail gardé. À côté, sans fichier, si le sien a un onglet ou attend un travail plus récent : il ne l'écrasera pas.
    pub fn reopen_kept(&mut self, kept: KeptWork, now: Duration) {
        let is_beside = self.goes_beside(kept);
        match kept {
            KeptWork::Left(id) => _ = self.take(id, is_beside, now),
            KeptWork::Closed(work) => {
                let Some(rank) = self.closed.iter().position(|(_, tab)| tab.work() == work) else {
                    return;
                };
                if is_beside {
                    let title = self.unique(&files::beside(&self.closed[rank].1.name()));
                    self.closed[rank].1.keeping.leave_file(title, now);
                    self.follow(work, now);
                }
                self.reopen_at(rank, now);
            }
        }
    }

    /// « Écarter » l'un d'eux : sa copie va dans les versions. Rien si tout est dans son fichier. Si le disque refuse, il revient, et
    /// [`Notice::NotSetAside`] le dit.
    pub fn set_draft_aside(&mut self, work: Work) {
        let is_own = |(_, tab): &(usize, Tab)| {
            tab.work() == work && (tab.keeping.path().is_none() || tab.keeping.has_unsaved())
        };
        let Some(rank) = self.closed.iter().position(is_own) else {
            return;
        };
        let (place, tab) = self.closed.remove(rank);
        if !tab.keeping.has_draft() {
            return self.forget(&tab);
        }
        let origin = tab.keeping.path().map(Path::to_owned);
        self.out
            .push(Demand::Recovery(work, RecoveryJob::PutAside(origin)));
        self.going_aside.push((place, tab));
    }

    /// Vrai tant que le disque n'a pas répondu à « Écarter ».
    pub fn is_going_aside(&self, work: Work) -> bool {
        self.going_aside.iter().any(|(_, tab)| tab.work() == work)
    }

    fn put_aside(&mut self, work: Work, done: Result<(), Failure>) {
        let Some(rank) = self.going_aside.iter().position(|(_, tab)| tab.work() == work) else {
            return;
        };
        let (place, tab) = self.going_aside.remove(rank);
        let Err(failure) = done else {
            return self.forget(&tab);
        };
        self.say(work, Notice::NotSetAside(tab.name(), failure));
        // Les travaux d'un même fichier gardent leur ordre : le plus récent est le dernier fermé.
        let rank = self
            .closed
            .partition_point(|(_, other)| other.closed_at < tab.closed_at);
        self.closed.insert(rank, (place, tab));
    }

    /// Il est maintenant le dernier fermé.
    fn push_closed(&mut self, place: usize, mut tab: Tab) {
        self.counter += 1;
        tab.closed_at = self.counter;
        self.closed.push((place, tab));
    }

    /// Cherche ce que d'autres lancements ont laissé. À demander une fois, au début.
    pub fn seek_leftovers(&mut self) {
        self.is_looking = true;
        self.out
            .push(Demand::Recovery(Work::start(), RecoveryJob::Leftovers));
    }

    /// Les travaux à proposer. Ceux dont `note.closed` est vrai ont été fermés par l'utilisateur : dans l'invite d'un schéma vide, sans
    /// question. Les autres : « Reprendre votre travail ? ».
    pub fn leftovers(&self) -> &[Leftover] {
        &self.leftovers
    }

    /// Faux tant qu'ils se cherchent : on ne sait pas encore s'il y en a.
    pub fn knows_leftovers(&self) -> bool {
        !self.is_looking
    }

    /// Combien de copies n'ont pas pu être relues. Elles restent en place.
    pub fn unreadable(&self) -> usize {
        self.unreadable
    }

    /// « Reprendre ». Le fichier d'origine est cherché ; s'il a changé depuis, c'est un conflit. `beside` : « Voir les deux », dans un
    /// onglet sans fichier ; ouvrir le fichier à part.
    pub fn take(&mut self, id: LeftoverId, beside: bool, now: Duration) -> Option<Work> {
        let rank = self.leftovers.iter().position(|left| left.id == id)?;
        let Leftover {
            mut note,
            mut session,
            secrecy,
            ..
        } = self.leftovers.remove(rank);
        if note.name.is_empty() {
            note.name = UNTITLED.to_owned();
        }
        if beside {
            note.name = files::beside(&note.name);
            note.path = None;
            note.fingerprint = None;
        }
        let rank = self.make_room();
        if note.path.is_none() {
            note.name = self.unique(&note.name);
        }
        session.set_kept(None);
        let work = Work::start();
        let keeping = Keeping::resumed(work, &session, &note, secrecy, now);
        let saving = session.saving();
        self.out
            .push(Demand::Recovery(work, RecoveryJob::Take(id, saving)));
        self.insert(rank, Tab::new(session, keeping));
        self.show(work, now);
        Some(work)
    }

    /// Le rang d'un onglet de plus. Un schéma vide intact, si c'est lui que l'on regarde, s'en va et lui laisse sa place.
    fn make_room(&mut self) -> usize {
        let blank = self.all.iter().position(|other| {
            other.is_blank() && self.shown == Some(other.work()) && !other.keeping.is_closing()
        });
        if let Some(rank) = blank {
            self.shown = None;
            self.all.remove(rank);
        }
        blank.unwrap_or(self.all.len())
    }

    /// Ajoute un onglet, à la place du schéma vide que l'on regarde s'il y en a un.
    fn add_tab(&mut self, tab: Tab) {
        let rank = self.make_room();
        self.insert(rank, tab);
    }

    /// « Écarter » : ce travail va dans les versions précédentes. Il n'est plus proposé ; si le disque refuse, il revient, et
    /// [`Notice::NotSetAside`] le dit.
    pub fn set_aside(&mut self, id: LeftoverId) {
        let Some(rank) = self.leftovers.iter().position(|left| left.id == id) else {
            return;
        };
        self.leaving.push(self.leftovers.remove(rank));
        self.out
            .push(Demand::Recovery(Work::start(), RecoveryJob::SetAside(id)));
    }

    fn tab(&mut self, work: Option<Work>) -> Option<&mut Tab> {
        let closed = self.closed.iter_mut().map(|(_, tab)| tab);
        let aside = self.going_aside.iter_mut().map(|(_, tab)| tab);
        let removing = self.removing.tabs();
        let mut all = self.all.iter_mut().chain(closed).chain(aside).chain(removing);
        all.find(|tab| Some(tab.work()) == work)
    }

    fn say(&mut self, work: Work, notice: Notice) {
        self.events.push_back(Event::Said(work, notice));
    }

    /// Une réponse du disque. Ce qu'elle change se voit tout de suite : au passage suivant, l'utilisateur aurait pu modifier un schéma
    /// déjà remplacé.
    pub fn receive(&mut self, reply: Reply, now: Duration) {
        match reply {
            Reply::File(errand, reply) if self.removing.waits_for(&errand) => {
                self.removed(&errand, reply, now);
            }
            Reply::File(errand, reply) => {
                if let Some(rank) = self.opening.iter().position(|one| one.errand == errand) {
                    let opening = self.opening.remove(rank);
                    self.opened(opening, reply, now);
                } else if let Some(tab) = self.tab(Some(errand.work())) {
                    tab.tell(now);
                    let is_dragging = tab.session.dragged().is_some();
                    tab.keeping.file_reply(&errand, reply, is_dragging, now);
                    self.follow(errand.work(), now);
                }
            }
            Reply::Recovery(_, RecoveryReply::Leftovers(found, unreadable)) => {
                (self.unreadable, self.is_looking) = (unreadable, false);
                self.leftovers.extend(found);
                self.bring_back(now);
                self.out.push(Demand::Shelf(ShelfJob::Finish));
            }
            Reply::Recovery(work, RecoveryReply::SetAside(id, done)) => {
                let rank = self.leaving.iter().position(|left| left.id == id);
                let left = rank.map(|rank| self.leaving.remove(rank));
                if let (Some(left), Err(failure)) = (left, done) {
                    let name = left.note.name.clone();
                    // À sa place : ils sont numérotés dans l'ordre où ils ont été trouvés.
                    let rank = self.leftovers.partition_point(|other| other.id.0 < id.0);
                    self.leftovers.insert(rank, left);
                    self.say(work, Notice::NotSetAside(name, failure));
                }
            }
            Reply::Recovery(work, RecoveryReply::PutAside(done)) => self.put_aside(work, done),
            Reply::Recovery(work, RecoveryReply::Erased(left)) => self.cleared(work, [left, 0]),
            Reply::Recovery(work, reply) => {
                if let Some(tab) = self.tab(Some(work)) {
                    tab.tell(now);
                    tab.keeping.recovery_reply(&reply, now);
                    self.follow(work, now);
                }
            }
            Reply::Shelf(reply) => self.shelved(reply, now),
        }
    }

    fn shelved(&mut self, reply: ShelfReply, now: Duration) {
        match reply {
            ShelfReply::Recents(lines) => self.recents.arrived(lines),
            ShelfReply::Finished(lines, cut) => {
                self.recents.arrived(lines);
                for path in cut {
                    self.say(
                        Work::start(),
                        Notice::EraseCut(shown_name(&path), RecentId::of(&path)),
                    );
                }
            }
            ShelfReply::Preview(id, drawing) => self.recents.drew(id, drawing),
            ShelfReply::Versions(work, lines) => self.listed(work, lines),
            ShelfReply::Counted(work, counts) => self.counted(work, &counts),
            ShelfReply::Looked(work, id, found) => self.looked(work, id, found),
            ShelfReply::Kept(work, reason, state, kept) => self.kept(work, reason, state, kept, now),
            ShelfReply::Moved(moved) => self.moved(moved),
            ShelfReply::Weighed(weight, erased) => self.weighed(weight, erased),
            ShelfReply::Erased(work, left) => self.cleared(work, [0, left]),
        }
    }

    /// Un travail sans fichier que l'utilisateur n'avait pas fermé revient seul : il ne peut rien remplacer.
    fn bring_back(&mut self, now: Duration) {
        let is_back = |left: &&Leftover| left.note.path.is_none() && !left.note.closed;
        let ids: Vec<LeftoverId> = self
            .leftovers
            .iter()
            .filter(is_back)
            .map(|left| left.id)
            .collect();
        // Le plus récent d'abord dans la liste : il se voit à la fin.
        for id in ids.into_iter().rev() {
            if let Some(work) = self.take(id, false, now)
                && let Some(tab) = self.get(work)
            {
                let name = tab.name();
                self.say(work, Notice::Back(name));
            }
        }
    }

    fn opened(&mut self, opening: Opening, reply: FileReply, now: Duration) {
        let Opening {
            errand,
            path,
            group,
            from,
        } = opening;
        let work = errand.work();
        let Some(rank) = self.groups.iter().position(|one| one.id == group) else {
            return;
        };
        self.groups[rank].left -= 1;
        let mut found = None;
        match reply {
            FileReply::Opened(opened) => {
                let mut session = opened.session;
                session.freeze(opened.lock.is_some());
                let mut keeping = Keeping::opened(errand, &session, opened.place, opened.lock);
                keeping.show_file(session.saving());
                let place = keeping.path().map(Path::to_owned);
                let print = keeping.known().map(ToOwned::to_owned);
                self.add_tab(Tab::new(session, keeping));
                self.announce(work, place.as_deref());
                // D'abord dans la liste : c'est là que l'autre ligne lui laisse son épingle.
                self.follow(work, now);
                if let (Some(home::From::Sought(id)), Some(place)) = (from, &place) {
                    self.follow_recent(id, work, place, print, false);
                }
                found = Some(work);
            }
            FileReply::TakenBy(other) => {
                // Il se ferme peut-être. Ou il vient de se fermer, et son fil ne le sait pas encore.
                self.want(other, now);
                if let Some(which) = self.closed.iter().position(|(_, tab)| tab.work() == other) {
                    self.reopen_at(which, now);
                }
                if let Some(tab) = self.get(other) {
                    let name = tab.name();
                    let place = tab.keeping().path().map(Path::to_owned);
                    let print = tab.keeping().known().map(ToOwned::to_owned);
                    self.say(other, Notice::AlreadyOpen(name));
                    if let (Some(home::From::Sought(id)), Some(place)) = (from, &place) {
                        self.follow_recent(id, other, place, print, true);
                    }
                    found = Some(other);
                } else {
                    // Oublié ici, mais pas encore par un fil retenu ailleurs.
                    let why = files::Unopened::Storage(busy());
                    let spare = None;
                    self.groups[rank].refused.push((path, NotOpened { why, spare }));
                }
            }
            FileReply::NotOpened(refused) => {
                // La ligne le dit elle-même.
                let is_told = match (from, &refused.why) {
                    (Some(home::From::Line(id)), files::Unopened::Storage(error)) => {
                        self.recents.mark(id, error)
                    }
                    _ => false,
                };
                if !is_told {
                    self.groups[rank].refused.push((path, *refused));
                }
            }
            // Le fil a échoué sans pouvoir lire.
            _ => self.groups[rank].refused.push((
                path,
                NotOpened {
                    why: files::Unopened::Crash,
                    spare: None,
                },
            )),
        }
        // Le premier du groupe se voit ; les autres attendent dans leurs onglets.
        if let Some(found) = found
            && (!std::mem::replace(&mut self.groups[rank].is_shown, true) || self.shown.is_none())
        {
            self.show(found, now);
        }
        if self.groups[rank].left == 0 {
            let group = self.groups.remove(rank);
            if !group.refused.is_empty() {
                self.events
                    .push_back(Event::NotOpened(group.refused, group.asked));
            }
        }
    }

    /// L'utilisateur vient de redemander cet onglet : il ne se ferme plus. Si kyfTopo se ferme, il part avec lui, mais pas sans un nouveau
    /// oui s'il a un travail à perdre.
    fn want(&mut self, work: Work, now: Duration) {
        let is_leaving = self.is_leaving;
        if let Some(tab) = self.all.iter_mut().find(|tab| tab.work() == work) {
            if is_leaving {
                tab.is_given_up = false;
            } else {
                tab.stay(now);
            }
        }
    }

    /// Ce fichier vient de s'ouvrir : dit si un onglet fermé garde un autre travail sur lui, et le met en tête de « Rouvrir ».
    fn announce(&mut self, work: Work, path: Option<&Path>) {
        let is_waiting = |tab: &Tab| tab.keeping.has_unsaved() && tab.keeping.path() == path;
        let Some(which) = self.closed.iter().rposition(|(_, tab)| is_waiting(tab)) else {
            return;
        };
        let (place, tab) = self.closed.remove(which);
        let name = tab.name();
        self.push_closed(place, tab);
        self.say(work, Notice::Waiting(name));
    }

    /// Fait avancer tous les schémas, et rend ce qu'il faut envoyer au disque.
    pub fn tick(&mut self, now: Duration) -> Vec<Demand> {
        if self.is_leaving {
            // Un onglet ouvert ou rouvert depuis se ferme aussi : sans délai, il retiendrait kyfTopo sans fin.
            self.leave_with(now, |tab| !tab.keeping.is_closing());
        }
        let works: Vec<Work> = self.all.iter().map(Tab::work).collect();
        let closed = self.closed.iter().map(|(_, tab)| tab.work());
        for work in works.into_iter().chain(closed.collect::<Vec<_>>()) {
            self.advance(work, now);
        }
        self.tend_removals(now);
        self.close_ready(now);
        self.tend_history();
        if self.is_ready_to_quit(now) {
            self.set_drafts_aside(now);
            self.forget_hidden();
        }
        let closed: Vec<Work> = self.closed.iter().map(|(_, tab)| tab.work()).collect();
        for work in closed {
            self.advance(work, now);
        }
        self.tell_unsaved();
        self.forget_closed();
        self.shed_history();
        std::mem::take(&mut self.out)
    }

    fn advance(&mut self, work: Work, now: Duration) {
        let Some(tab) = self.tab(Some(work)) else {
            return;
        };
        tab.tell(now);
        for effect in tab.keeping.act(now) {
            self.apply(work, effect, now);
        }
    }

    /// Applique ce qu'une réponse vient de changer.
    fn follow(&mut self, work: Work, now: Duration) {
        let effects = self.tab(Some(work)).map(|tab| tab.keeping.effects());
        for effect in effects.into_iter().flatten() {
            self.apply(work, effect, now);
        }
    }

    fn apply(&mut self, work: Work, effect: Effect, now: Duration) {
        let Some(tab) = self.tab(Some(work)) else {
            return;
        };
        let name = tab.name();
        match effect {
            Effect::Demand(errand, job) => self.out.push(Demand::File(errand, job)),
            Effect::Recovery(job) => self.out.push(Demand::Recovery(work, job)),
            Effect::Kept(document) => tab.session.set_kept(document),
            Effect::Freeze(frozen) => {
                if frozen {
                    tab.session.cancel_drag();
                }
                tab.session.freeze(frozen);
            }
            Effect::Replace(mut session) => {
                session.look_like(&tab.session);
                tab.told = session.version();
                tab.session = *session;
            }
            Effect::Stay(is_question) => {
                let is_closing = tab.keeping.is_closing() || self.is_leaving;
                if let Some(which) = self.closed.iter().position(|(_, tab)| tab.work() == work) {
                    if is_question {
                        self.reopen_at(which, now);
                        self.stay(now);
                    }
                } else if is_closing {
                    self.stay(now);
                }
            }
            Effect::GiveWay(other) => {
                if let Some(rank) = self.rank(work) {
                    self.drop_tab(rank, now);
                }
                self.want(other, now);
                self.show(other, now);
                if let Some(tab) = self.get(other) {
                    let name = tab.name();
                    self.say(other, Notice::AlreadyOpen(name));
                }
            }
            Effect::Moved(old, new, since) => self.move_versions(work, old, new, since),
            Effect::Seen(seen) => {
                self.keep_working(work, &seen, now);
                self.recents.saw(&seen);
                self.out.push(Demand::Shelf(ShelfJob::Seen(seen)));
            }
            Effect::Say(said) => self.hear(work, name, said),
        }
    }

    fn hear(&mut self, work: Work, name: String, said: Said) {
        let notice = match said {
            Said::Saved => Notice::Saved(name),
            Said::Reloaded => Notice::Reloaded(name),
            Said::Failed(failure) => Notice::Failed(name, failure),
            Said::Blocked => Notice::Blocked(name),
            Said::InClear => Notice::InClear(name),
            Said::Exists(path, found, in_clear) => {
                self.replacing = Some(Replacing {
                    work,
                    path,
                    found,
                    in_clear,
                });
                return;
            }
            Said::Unprotected(path) => {
                self.unprotected = Some((work, path));
                return;
            }
            Said::NotOpened(refused) => {
                self.events.push_back(Event::TheirsNotOpened(work, refused));
                return;
            }
            Said::TakenBy(other) => match self.get(other) {
                Some(tab) => Notice::TakenBy(tab.name()),
                // Fermé, mais un fil retenu ne le sait pas encore : le fichier sera libre plus tard.
                None => Notice::Failed(name, Failure::Storage(busy())),
            },
            Said::LostFile(other, is_kept) => {
                let title = self.unique(&files::beside(&name));
                if let Some(tab) = self.tab(Some(work)) {
                    tab.keeping.rename(title.clone());
                }
                if self.get(work).is_none() {
                    // Fermé entre-temps : « Rouvrir » est à l'écran, et vaut mieux.
                    return;
                }
                let open = self.get(other).map(Tab::name);
                Notice::LostFile {
                    is_open: open.is_some(),
                    name: open.unwrap_or(name),
                    away: (self.shown != Some(work)).then_some(title),
                    is_kept,
                }
            }
        };
        self.say(work, notice);
    }

    /// Tous les schémas ouverts se partagent la mémoire des annulations. Les fermés cèdent d'abord, puis ceux regardés il y a le plus
    /// longtemps ; chacun garde son dernier pas.
    fn shed_history(&mut self) {
        self.shed_beyond(MAX_WEIGHT);
    }

    fn shed_beyond(&mut self, most: usize) {
        let closed = self.closed.iter_mut().map(|(_, tab)| (false, tab));
        let mut all: Vec<(bool, &mut Tab)> =
            closed.chain(self.all.iter_mut().map(|tab| (true, tab))).collect();
        let total: usize = all.iter().map(|(_, tab)| tab.session.history_weight()).sum();
        let mut excess = total.saturating_sub(most);
        if excess == 0 {
            return;
        }
        all.sort_by_key(|(is_open, tab)| (*is_open, tab.seen));
        for (_, tab) in all {
            excess = excess.saturating_sub(tab.session.shed_history(excess));
            if excess == 0 {
                return;
            }
        }
    }

    /// L'heure où rappeler [`Tabs::tick`], sans autre événement. Passée : tout de suite.
    pub fn wake(&self, now: Duration) -> Option<Duration> {
        if !self.out.is_empty() {
            return Some(now);
        }
        let closed = self.closed.iter().map(|(_, tab)| tab);
        let all = self.all.iter().chain(closed);
        let tabs = all.filter_map(|tab| tab.keeping.wake(now));
        tabs.chain(self.removing.wake()).min()
    }
}

fn busy() -> StorageError {
    StorageError {
        cause: Cause::Held,
        step: Step::Locate,
        system: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::samples;
    use kyf_edit::Command;
    use kyf_model::Position;

    /// Tous les onglets ensemble ne dépassent pas la borne : les plus anciens cèdent d'abord, et chacun garde son dernier pas.
    #[test]
    fn les_onglets_les_plus_anciens_cedent_leurs_annulations() {
        let mut tabs = Tabs::new();
        let now = Duration::ZERO;
        let works = [0, 1, 2].map(|_| tabs.add_from(samples::siege().unwrap(), now));
        for work in works {
            tabs.show(work, now);
            let session = tabs.session_mut().unwrap();
            let objects = vec![session.document().devices()[0].id.clone()];
            for _ in 0..10 {
                let by = Position { x: 20.0, y: 0.0 };
                let objects = objects.clone();
                session.play(&Command::Move { objects, by }).unwrap().unwrap();
            }
        }
        // Le premier vient d'être regardé.
        tabs.show(works[0], now);
        let weights = |tabs: &Tabs| works.map(|work| tabs.get(work).unwrap().session.history_weight());
        let before = weights(&tabs);
        let total: usize = before.iter().sum();
        tabs.shed_beyond(total);
        assert_eq!(weights(&tabs), before);
        tabs.shed_beyond(total - before[1] / 2);
        let after = weights(&tabs);
        assert!(after[1] < before[1] && after[1] > 0);
        assert_eq!((after[0], after[2]), (before[0], before[2]));
        tabs.shed_beyond(0);
        for work in works {
            let tab = tabs.tab(Some(work)).unwrap();
            assert!(tab.session.undo().unwrap());
            assert!(!tab.session.undo().unwrap());
        }
    }

    #[test]
    fn les_onglets_se_parcourent_en_boucle_et_se_deplacent() {
        let mut tabs = Tabs::new();
        let now = Duration::ZERO;
        let [a, b, c] = [0, 1, 2].map(|_| tabs.add_from(samples::siege().unwrap(), now));
        let names: Vec<String> = tabs.all().iter().map(Tab::name).collect();
        assert_eq!(names, ["Nouveau schéma", "Nouveau schéma 2", "Nouveau schéma 3"]);
        tabs.show_next(true, now);
        assert_eq!(tabs.shown().unwrap().work(), a);
        tabs.show_next(false, now);
        assert_eq!(tabs.shown().unwrap().work(), c);
        tabs.place(c, 0);
        assert_eq!([a, b, c].map(|work| tabs.rank(work).unwrap()), [1, 2, 0]);
        // Fermé, son voisin de droite prend sa place.
        tabs.close(c, now);
        let _ = tabs.tick(now);
        assert_eq!(tabs.shown().unwrap().work(), a);
    }
}
