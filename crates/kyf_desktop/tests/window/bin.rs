//! La Corbeille des essais : un dossier à eux. Celle de Windows est à quelqu'un, et aucune demande ne doit l'atteindre.

use kyf_app::files::{
    Demand, Disks, Errand, Failure, FileJob, FileReply, Folders, Recycled, Removal, Removed, Reply,
};
use kyf_desktop::store::Store;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Le vrai disque, sans sa Corbeille. Rien n'est retiré hors du dossier de l'essai.
pub struct Binned {
    /// `None` : fini.
    disks: Option<Disks>,
    folder: PathBuf,
    /// Pas de Corbeille à cet endroit.
    lacks: Arc<AtomicBool>,
    /// Les fichiers dont on demande ce qui partirait, pour répondre « pas de Corbeille ».
    weighed: Vec<Errand>,
    replies: VecDeque<Reply>,
}

impl Binned {
    pub fn start(folder: &Path, folders: Folders, lacks: Arc<AtomicBool>) -> Self {
        Self {
            disks: Some(Disks::start(folders, || {}).unwrap()),
            folder: folder.to_owned(),
            lacks,
            weighed: Vec::new(),
            replies: VecDeque::new(),
        }
    }

    fn pass(&self, demand: Demand) {
        Disks::send(self.disks.as_ref().unwrap(), demand);
    }

    /// Ce fichier est à l'essai.
    fn check(&self, path: &Path) {
        let folder = path.parent().unwrap().canonicalize();
        assert!(folder.unwrap() == self.folder, "hors du dossier de l'essai");
    }

    fn place(&self, path: &Path) -> PathBuf {
        let name = path.file_name().unwrap().to_string_lossy();
        self.folder.join(format!("corbeille-{name}"))
    }

    fn remove(&mut self, errand: Errand, removal: Removal) {
        let moved = |from: &Path, to: &Path, done: Removed| match to.exists() {
            true => Removed::Failed(Failure::Crash),
            false => match std::fs::rename(from, to) {
                Ok(()) => done,
                Err(_) => Removed::Failed(Failure::Crash),
            },
        };
        let reply = match removal {
            Removal::Recycle(path) if self.lacks.load(Ordering::Relaxed) => {
                self.check(&path);
                self.weighed.push(errand.clone());
                return self.pass(Demand::File(errand, FileJob::Remove(Removal::Weigh(path))));
            }
            Removal::Recycle(path) => {
                self.check(&path);
                let done = Removed::Recycled(Recycled::pretend(path.clone()));
                moved(&path, &self.place(&path), done)
            }
            Removal::Restore(recycled) => {
                let path = recycled.path().to_owned();
                self.check(&path);
                moved(&self.place(&path), &path, Removed::Restored(path.clone()))
            }
            Removal::Weigh(ref path) => {
                self.check(path);
                return self.pass(Demand::File(errand, FileJob::Remove(removal)));
            }
            Removal::Erase(ref doomed, _) => {
                self.check(doomed.path());
                return self.pass(Demand::File(errand, FileJob::Remove(removal)));
            }
        };
        self.replies
            .push_back(Reply::File(errand, FileReply::Removed(reply)));
    }
}

impl Store for Binned {
    fn send(&mut self, demand: Demand) {
        match demand {
            Demand::File(errand, FileJob::Remove(removal)) => self.remove(errand, removal),
            demand => self.pass(demand),
        }
    }

    fn receive(&mut self) -> Option<Reply> {
        let reply = self
            .replies
            .pop_front()
            .or_else(|| Disks::receive(self.disks.as_ref()?))?;
        Some(match reply {
            Reply::File(errand, FileReply::Removed(Removed::Weighed(doomed)))
                if self.weighed.contains(&errand) =>
            {
                Reply::File(errand, FileReply::Removed(Removed::NoBin(doomed)))
            }
            reply => reply,
        })
    }

    fn finish(mut self: Box<Self>, limit: Duration, late: &mut dyn FnMut(Reply) -> Vec<Demand>) {
        // Un poste chargé prend son temps : ce qui compte ici est que tout finisse.
        assert!(self.disks.take().unwrap().finish(limit * 10, late));
    }
}

/// Fermée ou non, la fenêtre s'en va : ses fils finissent avant que l'essai retire son dossier. Sinon, ils le recréeraient.
impl Drop for Binned {
    fn drop(&mut self) {
        if let Some(disks) = self.disks.take() {
            disks.finish(Duration::from_secs(20), |_| Vec::new());
        }
    }
}
