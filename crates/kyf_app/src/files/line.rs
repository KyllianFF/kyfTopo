//! Les deux fils du disque. La fenêtre dépose une demande et s'en va ; la réponse la réveille.
//!
//! Deux, et pas un : un partage qui ne répond plus peut retenir le fil des fichiers une minute, et la copie de reprise doit
//! continuer.

use super::{Demand, FileDesk, FileJob, RecoveryDesk, RecoveryJob, Reply};
use kyf_storage::{Disk, SystemDisk, Work};
use std::collections::VecDeque;
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// Les dossiers de kyfTopo sur ce poste.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folders {
    /// Les copies de reprise.
    pub recovery: PathBuf,
    /// Les versions.
    pub versions: PathBuf,
}

impl Folders {
    /// Dans ce dossier-là.
    pub fn under(root: &Path) -> Self {
        Self {
            recovery: root.join("reprise"),
            versions: root.join("versions"),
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
        Self::in_place(place.filter(|_| !is_trial))
    }

    fn in_place(place: Option<OsString>) -> Option<Self> {
        let place = PathBuf::from(place?);
        place.is_absolute().then(|| Self::under(&place.join("kyfTopo")))
    }
}

/// Les demandes en attente.
struct Queue<J> {
    waiting: VecDeque<(Work, J)>,
    /// Plus rien ne viendra : le fil finit ce qui attend, puis s'arrête.
    closed: bool,
    /// Le fil s'est arrêté.
    done: bool,
}

struct Shared<J> {
    queue: Mutex<Queue<J>>,
    changed: Condvar,
}

impl<J> Shared<J> {
    fn queue(&self) -> MutexGuard<'_, Queue<J>> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// La demande suivante. Attend qu'il y en ait une ; `None` quand il n'y en aura plus.
    fn next(&self) -> Option<(Work, J)> {
        let mut queue = self.queue();
        loop {
            if let Some(next) = queue.waiting.pop_front() {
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
    fn is_replaceable(&self) -> bool;
}

impl Replaceable for FileJob {
    fn is_replaceable(&self) -> bool {
        matches!(self, Self::Save(_))
    }
}

impl Replaceable for RecoveryJob {
    fn is_replaceable(&self) -> bool {
        matches!(self, Self::Write(..))
    }
}

/// Un fil et ses demandes.
struct Line<J>(Arc<Shared<J>>);

impl<J: Replaceable + Send + 'static> Line<J> {
    /// `serve` tourne sur le fil, jusqu'à ce qu'il n'y ait plus de demandes.
    fn start(
        name: &str,
        serve: impl FnOnce(&dyn Fn() -> Option<(Work, J)>) + Send + 'static,
    ) -> io::Result<Self> {
        /// Le dit même si le fil s'arrête sur une faute.
        struct End<J>(Arc<Shared<J>>);
        impl<J> Drop for End<J> {
            fn drop(&mut self) {
                self.0.queue().done = true;
                self.0.changed.notify_all();
            }
        }
        let shared = Arc::new(Shared {
            queue: Mutex::new(Queue {
                waiting: VecDeque::new(),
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

    /// Dépose une demande. Elle prend la place de la dernière du même travail, si celle-ci n'est pas commencée et ne vaudrait plus
    /// rien : seul le dernier état compte. Jamais par-dessus une demande d'une autre sorte, dont l'ordre compte.
    fn send(&self, work: Work, job: J) {
        let mut queue = self.0.queue();
        let last = queue.waiting.iter_mut().rev().find(|(other, _)| *other == work);
        match last {
            Some((_, last)) if last.is_replaceable() && job.is_replaceable() => *last = job,
            _ => queue.waiting.push_back((work, job)),
        }
        drop(queue);
        self.0.changed.notify_all();
    }

    /// Plus rien ne viendra.
    fn close(&self) {
        self.0.queue().closed = true;
        self.0.changed.notify_all();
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

/// Le disque, vu de la fenêtre : des demandes, des réponses, et rien à attendre.
pub struct Disks {
    files: Line<FileJob>,
    recovery: Line<RecoveryJob>,
    replies: Receiver<Reply>,
}

impl Disks {
    /// Lance les deux fils sur le vrai disque. `wake` est appelée à chaque réponse, depuis un autre fil : elle réveille la fenêtre.
    ///
    /// # Errors
    /// Le système ne donne pas de fil.
    pub fn start(folders: Folders, wake: impl Fn() + Send + Sync + 'static) -> io::Result<Self> {
        Self::with(SystemDisk, SystemDisk, folders, wake)
    }

    /// Avec d'autres disques, pour les essais : un par fil.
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
        D: Disk<Lock = L> + Send + 'static,
    {
        let (sender, replies) = channel();
        let answer = move |sender: &Sender<Reply>, reply, wake: &dyn Fn()| {
            // Plus personne n'écoute si la fenêtre s'est fermée.
            let _ = sender.send(reply);
            wake();
        };
        let wake = Arc::new(wake);
        let (own, own_wake) = (sender.clone(), Arc::clone(&wake));
        let versions = folders.versions.clone();
        let files = Line::start("fichiers", move |next| {
            let mut desk = FileDesk::new(files, versions);
            while let Some((work, job)) = next() {
                if let Some(reply) = desk.run(work, job) {
                    answer(&own, Reply::File(work, reply), &*own_wake);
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
        Ok(Self {
            files,
            recovery,
            replies,
        })
    }

    /// Dépose une demande. N'attend jamais le disque.
    pub fn send(&self, demand: Demand) {
        match demand {
            Demand::File(work, job) => self.files.send(work, job),
            Demand::Recovery(work, job) => self.recovery.send(work, job),
        }
    }

    /// La réponse suivante, s'il y en a une.
    pub fn receive(&self) -> Option<Reply> {
        self.replies.try_recv().ok()
    }

    /// kyfTopo se ferme : laisse finir ce qui est demandé, `limit` au plus. Vrai si tout est fini. Un partage muet peut retenir le fil
    /// des fichiers bien plus longtemps : il s'arrête avec le programme, et le fichier reste entier.
    pub fn finish(self, limit: Duration) -> bool {
        let until = Instant::now() + limit;
        self.files.close();
        self.recovery.close();
        let kept = self.recovery.wait(until);
        self.files.wait(until) && kept
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Replaceable for (bool, u32) {
        fn is_replaceable(&self) -> bool {
            self.0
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

    #[test]
    fn un_fil_retenu_ne_retient_pas_la_fermeture() {
        let (_gate, held) = channel::<()>();
        let line = Line::<(bool, u32)>::start("essai", move |_| {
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
