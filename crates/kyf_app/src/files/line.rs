//! Les fils du disque. La fenêtre dépose une demande et s'en va ; la réponse la réveille.
//!
//! Un pour les copies de reprise, et un par emplacement pour les fichiers : un partage qui ne répond plus peut retenir le sien une
//! minute, et les autres doivent continuer. Ce qui se demande pour un même fichier passe par un même fil, donc dans l'ordre.

use super::jobs::{Handle, Hidden, Spot};
use super::{
    Demand, Errand, FileDesk, FileJob, RecentId, RecoveryDesk, RecoveryJob, Registry, Reply, ShelfDesk,
    ShelfJob,
};
use kyf_storage::{Disk, SystemDisk, Work, session};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::ffi::OsString;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// Les fils des fichiers, au plus. Un emplacement de plus partage alors l'un d'eux, pour toujours : celui qui a le moins à faire. S'ils
/// sont tous muets, les fichiers de cet emplacement attendent avec eux ; leurs copies de reprise, non.
pub const MAX_LINES: usize = 8;

/// Les dossiers de kyfTopo sur ce poste.
#[derive(Clone, PartialEq, Eq)]
pub struct Folders {
    /// Les copies de reprise.
    pub recovery: PathBuf,
    /// Les versions.
    pub versions: PathBuf,
    /// La liste des récents, et leurs aperçus.
    pub recents: PathBuf,
    /// Les réglages : [`crate::settings`].
    pub settings: PathBuf,
    /// Où les autres lancements de cette séance laissent leurs messages : [`crate::launch`]. `None` si kyfTopo ne doit pas en recevoir.
    pub calls: Option<PathBuf>,
}

/// Sans chemin entier : il porte le nom de l'utilisateur.
impl fmt::Debug for Folders {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut shown = f.debug_struct("Folders");
        shown.field("recovery", &Hidden(&self.recovery));
        shown.field("versions", &Hidden(&self.versions));
        shown.field("recents", &Hidden(&self.recents));
        shown.field("settings", &Hidden(&self.settings));
        shown.field("calls", &self.calls.as_deref().map(Hidden)).finish()
    }
}

impl Folders {
    /// Dans ce dossier-là.
    pub fn under(root: &Path) -> Self {
        Self {
            recovery: root.join("reprise"),
            versions: root.join("versions"),
            recents: root.join("recents"),
            settings: root.join("reglages"),
            calls: Some(root.join("fenetre")),
        }
    }

    /// Les vrais, dans les données locales de l'utilisateur. Le seul endroit qui les connaisse. `None` si Windows ne dit pas où elles
    /// sont, et pendant un essai : un essai donne toujours ses propres dossiers.
    pub fn local() -> Option<Self> {
        let is_trial = cfg!(test) || std::env::var_os("KYFTOPO_ESSAI_DISQUE").is_some();
        let place = if cfg!(windows) {
            std::env::var_os("LOCALAPPDATA")
        } else {
            let home = || {
                Some(
                    PathBuf::from(std::env::var_os("HOME")?)
                        .join(".local/share")
                        .into(),
                )
            };
            std::env::var_os("XDG_DATA_HOME").or_else(home)
        };
        let mut folders = Self::in_place(place.filter(|_| !is_trial))?;
        // Deux séances d'un même compte n'ont pas le même écran, et deux postes peuvent partager ce dossier : à chacune sa fenêtre.
        folders.calls = session().and_then(|session| {
            let calls = folders.calls?;
            Some(calls.with_file_name(format!("fenetre-{session}")))
        });
        Some(folders)
    }

    fn in_place(place: Option<OsString>) -> Option<Self> {
        let place = PathBuf::from(place?);
        place.is_absolute().then(|| Self::under(&place.join("kyfTopo")))
    }
}

/// Les demandes en attente.
struct Queue<K, J> {
    waiting: VecDeque<(K, J)>,
    /// Une demande est en train de se faire.
    busy: bool,
    /// Plus rien ne viendra : le fil finit ce qui attend, puis s'arrête.
    closed: bool,
    /// Le fil s'est arrêté.
    done: bool,
}

struct Shared<K, J> {
    queue: Mutex<Queue<K, J>>,
    changed: Condvar,
}

impl<K, J> Shared<K, J> {
    fn queue(&self) -> MutexGuard<'_, Queue<K, J>> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Plus rien ne viendra.
    fn close(&self) {
        self.queue().closed = true;
        self.changed.notify_all();
    }

    /// La demande suivante. Attend qu'il y en ait une ; `None` quand il n'y en aura plus.
    fn next(&self) -> Option<(K, J)> {
        let mut queue = self.queue();
        queue.busy = false;
        loop {
            if let Some(next) = queue.waiting.pop_front() {
                queue.busy = true;
                return Some(next);
            }
            if queue.closed {
                return None;
            }
            queue = self.changed.wait(queue).unwrap_or_else(PoisonError::into_inner);
        }
    }
}

/// Une demande dont une plus récente peut prendre la place.
trait Replaceable {
    /// Vrai si elle rend celle-ci inutile : la dernière du même fichier, pas encore commencée.
    fn replaces(&self, last: &Self) -> bool;
}

impl Replaceable for FileJob {
    fn replaces(&self, last: &Self) -> bool {
        matches!((self, last), (Self::Save(_), Self::Save(_)))
    }
}

impl Replaceable for RecoveryJob {
    fn replaces(&self, last: &Self) -> bool {
        matches!((self, last), (Self::Write(..), Self::Write(..)))
    }
}

/// Un schéma enregistré deux fois ne garde qu'un aperçu, et la dernière version choisie est la seule que l'on attend.
impl Replaceable for ShelfJob {
    fn replaces(&self, last: &Self) -> bool {
        matches!(
            (self, last),
            (Self::Seen(_), Self::Seen(_)) | (Self::Look(..), Self::Look(..))
        )
    }
}

/// Ce qui dit qu'une demande en remplace une autre : elles sont pour le même fichier, ou la même copie.
trait Key: Send + 'static {
    type Same: PartialEq;
    fn same(&self) -> Self::Same;
}

impl Key for Work {
    type Same = Self;
    fn same(&self) -> Self {
        *self
    }
}

/// Le fichier d'une demande sur les récents ou les versions. `None` : la liste entière.
impl Key for Option<RecentId> {
    type Same = Self;
    fn same(&self) -> Self {
        *self
    }
}

impl Key for Errand {
    type Same = Handle;
    fn same(&self) -> Handle {
        self.handle()
    }
}

/// Un fil et ses demandes.
struct Line<K, J>(Arc<Shared<K, J>>);

impl<K: Key, J: Replaceable + Send + 'static> Line<K, J> {
    /// `serve` tourne sur le fil, jusqu'à ce qu'il n'y ait plus de demandes.
    fn start(
        name: &str,
        serve: impl FnOnce(&dyn Fn() -> Option<(K, J)>) + Send + 'static,
    ) -> io::Result<Self> {
        /// Le dit même si le fil s'arrête sur une faute.
        struct End<K, J>(Arc<Shared<K, J>>);
        impl<K, J> Drop for End<K, J> {
            fn drop(&mut self) {
                self.0.queue().done = true;
                self.0.changed.notify_all();
            }
        }
        let shared = Arc::new(Shared {
            queue: Mutex::new(Queue {
                waiting: VecDeque::new(),
                busy: false,
                closed: false,
                done: false,
            }),
            changed: Condvar::new(),
        });
        let end = End(Arc::clone(&shared));
        thread::Builder::new().name(name.to_owned()).spawn(move || {
            serve(&|| end.0.next());
        })?;
        Ok(Self(shared))
    }

    /// Dépose une demande. Elle prend la place de la dernière pour le même fichier, si celle-ci n'est pas commencée et ne vaudrait plus
    /// rien : seul le dernier état compte. Jamais par-dessus une demande d'une autre sorte, dont l'ordre compte.
    fn send(&self, key: K, job: J) {
        let mut queue = self.0.queue();
        let last = queue
            .waiting
            .iter_mut()
            .rev()
            .find(|(other, _)| other.same() == key.same());
        match last {
            Some((_, last)) if job.replaces(last) => *last = job,
            _ => queue.waiting.push_back((key, job)),
        }
        drop(queue);
        self.0.changed.notify_all();
    }

    /// Combien de demandes ne sont pas finies.
    fn load(&self) -> usize {
        let queue = self.0.queue();
        queue.waiting.len() + usize::from(queue.busy)
    }

    fn close(&self) {
        self.0.close();
    }

    /// Attend que tout soit fait, jusqu'à cette heure au plus. Faux si le fil est encore retenu.
    fn wait(&self, until: Instant) -> bool {
        let mut queue = self.0.queue();
        while !queue.done {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            let woken = self.0.changed.wait_timeout(queue, left);
            queue = woken.unwrap_or_else(PoisonError::into_inner).0;
        }
        true
    }
}

/// Sans personne pour lui parler, le fil finit ce qui attend et s'arrête, même si [`Disks::finish`] n'a pas été appelé.
impl<K, J> Drop for Line<K, J> {
    fn drop(&mut self) {
        self.0.close();
    }
}

type FileLine = Line<Errand, FileJob>;

/// Les fils des fichiers, et l'emplacement de chacun.
struct Files {
    lines: Vec<FileLine>,
    /// Chaque emplacement garde le sien : le fil a les fichiers ouverts, et l'ordre de leurs demandes.
    spots: HashMap<Spot, usize>,
    start: Box<dyn Fn() -> io::Result<FileLine> + Send>,
}

impl Files {
    fn send(&mut self, errand: Errand, job: FileJob) {
        let rank = match self.spots.get(errand.spot()) {
            Some(rank) => *rank,
            None => {
                let rank = self.choose();
                self.spots.insert(errand.spot().clone(), rank);
                rank
            }
        };
        self.lines[rank].send(errand, job);
    }

    /// Le fil d'un emplacement neuf : un qui n'en a pas encore, un de plus, ou le moins chargé.
    fn choose(&mut self) -> usize {
        let taken: Vec<usize> = self.spots.values().copied().collect();
        if let Some(free) = (0..self.lines.len()).find(|rank| !taken.contains(rank)) {
            return free;
        }
        if self.lines.len() < MAX_LINES
            && let Ok(line) = (self.start)()
        {
            self.lines.push(line);
            return self.lines.len() - 1;
        }
        let load = |rank: &usize| self.lines[*rank].load();
        (0..self.lines.len()).min_by_key(load).unwrap_or_default()
    }
}

/// Le disque, vu de la fenêtre : des demandes, des réponses, et rien à attendre.
pub struct Disks {
    files: RefCell<Files>,
    recovery: Line<Work, RecoveryJob>,
    shelf: Line<Option<RecentId>, ShelfJob>,
    replies: Receiver<Reply>,
}

impl Disks {
    /// Lance les fils sur le vrai disque. `wake` est appelée à chaque réponse, depuis un autre fil : elle réveille la fenêtre.
    ///
    /// # Errors
    /// Le système ne donne pas de fil.
    pub fn start(folders: Folders, wake: impl Fn() + Send + Sync + 'static) -> io::Result<Self> {
        Self::with(SystemDisk, SystemDisk, folders, wake)
    }

    /// Avec d'autres disques, pour les essais : un pour les fichiers, un pour les reprises.
    ///
    /// # Errors
    /// Le système ne donne pas de fil.
    pub fn with<D, L>(
        files: D,
        local: D,
        folders: Folders,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> io::Result<Self>
    where
        D: Disk<Lock = L> + Clone + Send + 'static,
    {
        let (sender, replies) = channel();
        let answer = move |sender: &Sender<Reply>, reply, wake: &dyn Fn()| {
            // Plus personne n'écoute si la fenêtre s'est fermée.
            let _ = sender.send(reply);
            wake();
        };
        let wake = Arc::new(wake);
        let (own, own_wake) = (sender.clone(), Arc::clone(&wake));
        let (versions, registry) = (folders.versions.clone(), Registry::default());
        let start = move || {
            let (own, own_wake) = (own.clone(), Arc::clone(&own_wake));
            let (disk, versions, registry) = (files.clone(), versions.clone(), registry.clone());
            Line::start("fichiers", move |next| {
                let mut desk = FileDesk::new(disk, versions, registry);
                while let Some((errand, job)) = next() {
                    if let Some(reply) = desk.run(&errand, job) {
                        answer(&own, Reply::File(errand, reply), &*own_wake);
                    }
                }
            })
        };
        let (own, own_wake, own_disk) = (sender.clone(), Arc::clone(&wake), local.clone());
        let (recents, versions, settings) = (folders.recents, folders.versions.clone(), folders.settings);
        let shelf = Line::start("recents", move |next| {
            let mut desk = ShelfDesk::new(own_disk, recents, versions, settings);
            while let Some((_, job)) = next() {
                if let Some(reply) = desk.run(job) {
                    answer(&own, Reply::Shelf(reply), &*own_wake);
                }
            }
        })?;
        let recovery = Line::start("reprise", move |next| {
            let mut desk = RecoveryDesk::new(local, folders.recovery, folders.versions);
            while let Some((work, job)) = next() {
                let reply = desk.run(work, job);
                answer(&sender, Reply::Recovery(work, reply), &*wake);
            }
            desk.close();
        })?;
        // Le premier tout de suite : sans lui, rien ne marcherait, et il faut le dire.
        let files = Files {
            lines: vec![start()?],
            spots: HashMap::new(),
            start: Box::new(start),
        };
        Ok(Self {
            files: RefCell::new(files),
            recovery,
            shelf,
            replies,
        })
    }

    /// Dépose une demande. N'attend jamais le disque.
    pub fn send(&self, demand: Demand) {
        match demand {
            Demand::File(errand, job) => self.files.borrow_mut().send(errand, job),
            Demand::Recovery(work, job) => self.recovery.send(work, job),
            Demand::Shelf(job) => self.shelf.send(job.file(), job),
        }
    }

    /// La réponse suivante, s'il y en a une.
    pub fn receive(&self) -> Option<Reply> {
        self.replies.try_recv().ok()
    }

    /// kyfTopo se ferme : laisse finir ce qui est demandé, `limit` au plus. Vrai si tout est fini. Un partage muet peut retenir son fil
    /// bien plus longtemps : il s'arrête avec le programme, et le fichier reste entier.
    ///
    /// `late` reçoit les réponses que personne n'a lues, et rend ce qu'il faut encore demander : un enregistrement fini à ce moment-là
    /// doit retirer sa copie de reprise, sinon le lancement suivant la retrouverait. Plus rien ne part vers un fichier.
    pub fn finish(self, limit: Duration, mut late: impl FnMut(Reply) -> Vec<Demand>) -> bool {
        let start = Instant::now();
        let files = self.files.into_inner().lines;
        files.iter().for_each(Line::close);
        // Le dernier quart est pour les copies, même si un partage est muet.
        for line in &files {
            line.wait(start + limit * 3 / 4);
        }
        for reply in self.replies.try_iter() {
            for demand in late(reply) {
                match demand {
                    Demand::Recovery(work, job) => self.recovery.send(work, job),
                    Demand::Shelf(job) => self.shelf.send(job.file(), job),
                    Demand::File(..) => {}
                }
            }
        }
        self.recovery.close();
        self.shelf.close();
        let mut done = self.recovery.wait(start + limit) & self.shelf.wait(start + limit);
        for line in &files {
            done &= line.wait(start + limit);
        }
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Replaceable for (bool, u32) {
        fn replaces(&self, last: &Self) -> bool {
            self.0 && last.0
        }
    }

    #[test]
    fn seul_le_dernier_etat_d_un_schema_part() {
        let (gate, held) = channel::<()>();
        let (sender, done) = channel();
        let line = Line::start("essai", move |next| {
            held.recv().unwrap();
            while let Some((_, (_, number))) = next() {
                sender.send(number).unwrap();
            }
        })
        .unwrap();
        let (a, b) = (Work::start(), Work::start());
        for (work, job) in [
            (a, (true, 1)),
            (b, (true, 2)),
            (a, (true, 3)),
            (a, (false, 4)),
            // Pas à la place du 3 : le 4 est entre les deux.
            (a, (true, 5)),
            (a, (true, 6)),
        ] {
            line.send(work, job);
        }
        gate.send(()).unwrap();
        line.close();
        assert!(line.wait(Instant::now() + Duration::from_secs(20)));
        assert_eq!(done.iter().collect::<Vec<_>>(), [3, 2, 4, 6]);
    }

    /// Un emplacement garde son fil, un autre a le sien, et le neuvième partage celui qui a le moins à faire.
    #[test]
    fn un_fil_par_emplacement_et_pas_plus_que_la_borne() {
        let mut gates = Vec::new();
        let gate = Arc::new(Mutex::new(Vec::new()));
        for _ in 0..MAX_LINES {
            let (open, held) = channel::<()>();
            gates.push(open);
            gate.lock().unwrap().push(held);
        }
        let start = move || {
            let held = gate.lock().unwrap().remove(0);
            Line::start("essai", move |next| {
                let _ = held.recv();
                while next().is_some() {}
            })
        };
        let mut files = Files {
            lines: vec![start().unwrap()],
            spots: HashMap::new(),
            start: Box::new(start),
        };
        let mut send = |path: &str| {
            let errand = Errand::new(Work::start(), Path::new(path));
            let spot = errand.spot().clone();
            files.send(errand, FileJob::Check);
            (files.spots[&spot], files.lines.len())
        };
        assert_eq!(send(r"C:\a"), (0, 1));
        assert_eq!(send(r"\\serveur\plans\a"), (1, 2));
        assert_eq!(send(r"C:\b"), (0, 2));
        for (rank, drive) in ["D", "E", "F", "G", "H", "I"].into_iter().enumerate() {
            assert_eq!(send(&format!(r"{drive}:\a")), (rank + 2, rank + 3));
        }
        // C: en a deux : le moins chargé est le suivant.
        assert_eq!(send(r"J:\a"), (1, MAX_LINES));
        assert_eq!(send(r"K:\a"), (2, MAX_LINES));
        assert_eq!(send(r"J:\b"), (1, MAX_LINES));
        drop(gates);
    }

    #[test]
    fn un_fil_retenu_ne_retient_pas_la_fermeture() {
        let (_gate, held) = channel::<()>();
        let line = Line::<Work, (bool, u32)>::start("essai", move |_| {
            let _ = held.recv();
        })
        .unwrap();
        line.close();
        assert!(!line.wait(Instant::now() + Duration::from_millis(20)));
    }

    /// Un essai n'écrit jamais dans les données de l'utilisateur.
    #[test]
    fn les_vrais_dossiers_ne_se_donnent_pas_a_un_essai() {
        assert_eq!(Folders::local(), None);
        let root = std::env::temp_dir();
        let found = Folders::in_place(Some(root.clone().into())).unwrap();
        assert_eq!(found, Folders::under(&root.join("kyfTopo")));
        assert_eq!(Folders::in_place(Some("relatif".into())), None);
        assert_eq!(Folders::in_place(None), None);
    }
}
