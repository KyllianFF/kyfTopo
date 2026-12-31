//! Le disque, tel que la fenêtre le voit : elle dépose une demande, et relève les réponses. Elle n'attend jamais.

use kyf_app::files::{
    Demand, Disks, Failure, FileJob, FileReply, NotOpened, RecoveryJob, RecoveryReply, Removed, Reply,
    Unopened,
};
use std::collections::VecDeque;
use std::time::Duration;

/// Ce qui lit et écrit les fichiers. Les essais y mettent le leur.
pub trait Store {
    /// Dépose une demande.
    fn send(&mut self, demand: Demand);
    /// La réponse suivante, s'il y en a une.
    fn receive(&mut self) -> Option<Reply>;
    /// kyfTopo se ferme : laisse finir ce qui est demandé, `limit` au plus. `late` : voir [`Disks::finish`].
    fn finish(self: Box<Self>, limit: Duration, late: &mut dyn FnMut(Reply) -> Vec<Demand>);
}

impl Store for Disks {
    fn send(&mut self, demand: Demand) {
        Disks::send(self, demand);
    }

    fn receive(&mut self) -> Option<Reply> {
        Disks::receive(self)
    }

    fn finish(self: Box<Self>, limit: Duration, late: &mut dyn FnMut(Reply) -> Vec<Demand>) {
        // Ce qui n'a pas fini est entier sur le disque, et sa copie de reprise est écrite.
        let _ = Disks::finish(*self, limit, late);
    }
}

/// Aucun disque. Rien n'est lu ni écrit.
pub struct Nowhere {
    /// Vrai si les copies de reprise se disent écrites : pour un essai qui ne parle pas de fichiers. Faux quand Windows ne donne ni
    /// dossier ni fil : l'utilisateur doit savoir que rien n'est gardé.
    pub keeps: bool,
    replies: VecDeque<Reply>,
}

impl Nowhere {
    /// Aucun disque ; `keeps` : voir [`Nowhere::keeps`].
    pub fn new(keeps: bool) -> Self {
        Self {
            keeps,
            replies: VecDeque::new(),
        }
    }
}

impl Store for Nowhere {
    fn send(&mut self, demand: Demand) {
        let done = || if self.keeps { Ok(()) } else { Err(Failure::Crash) };
        let reply = match demand {
            Demand::File(_, FileJob::Hide | FileJob::Forget) => return,
            Demand::File(work, FileJob::Open(_) | FileJob::ReadTheirs(_)) => {
                let refused = NotOpened {
                    why: Unopened::Crash,
                    spare: None,
                };
                Reply::File(work, FileReply::NotOpened(Box::new(refused)))
            }
            Demand::File(work, FileJob::Remove(_)) => {
                Reply::File(work, FileReply::Removed(Removed::Failed(Failure::Crash)))
            }
            Demand::File(work, _) => Reply::File(work, FileReply::Failed(Failure::Crash)),
            Demand::Shelf(job) => match job.nowhere() {
                Some(reply) => Reply::Shelf(reply),
                None => return,
            },
            Demand::Recovery(work, job) => Reply::Recovery(
                work,
                match job {
                    RecoveryJob::Write(saving, ..) => RecoveryReply::Written(saving.version(), done()),
                    RecoveryJob::Retire(_) | RecoveryJob::Discard | RecoveryJob::GiveUp(_) => {
                        RecoveryReply::Retired(true)
                    }
                    RecoveryJob::Leftovers => RecoveryReply::Leftovers(Vec::new(), 0),
                    RecoveryJob::Take(..) => RecoveryReply::Taken(done()),
                    RecoveryJob::SetAside(id) => RecoveryReply::SetAside(id, done()),
                    RecoveryJob::PutAside(_) => RecoveryReply::PutAside(done()),
                    RecoveryJob::Erase(..) => RecoveryReply::Erased(0),
                },
            ),
        };
        self.replies.push_back(reply);
    }

    fn receive(&mut self) -> Option<Reply> {
        self.replies.pop_front()
    }

    fn finish(self: Box<Self>, _: Duration, _: &mut dyn FnMut(Reply) -> Vec<Demand>) {}
}
