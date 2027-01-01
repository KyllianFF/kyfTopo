//! Le calcul de la revue sur un autre fil : la fenêtre ne l'attend jamais.
//!
//! Un seul à la fois, et jamais quand la revue est fermée. Il part à l'ouverture, puis quand le schéma n'a pas changé depuis un instant.
//! Un résultat qui n'est plus celui du document est jeté.

use crate::worker::Wake;
use eframe::egui::Context;
use kyf_app::files::Work;
use kyf_app::model::Document;
use kyf_app::plan::Version;
use kyf_app::review::{Review, review};
use kyf_app::session::Session;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;

/// Un changement attend ce temps, en secondes : le suivant arrive souvent aussitôt.
const CALM: f64 = 0.4;
/// Le premier calcul se dit s'il dure plus que cela.
const LONG: f64 = 1.0;

/// Un calcul en route.
struct Run {
    version: Version,
    result: Receiver<Review>,
}

/// Ce que l'on regarde.
#[derive(Clone, Copy)]
struct Seen {
    work: Work,
    version: Version,
    /// Le calcul peut partir à cette heure.
    due: f64,
    /// Depuis quand il n'y a rien à montrer.
    since: f64,
}

pub struct Checker {
    run: Option<Run>,
    /// Le dernier résultat. Il peut être celui d'avant le dernier changement, jamais celui d'un autre schéma.
    found: Option<(Version, Arc<Review>)>,
    /// L'état du document dont le calcul a échoué : le recommencer échouerait encore.
    failed: Option<Version>,
    seen: Option<Seen>,
    compute: fn(&Arc<Document>) -> Review,
    /// Combien sont partis.
    pub runs: usize,
}

impl Default for Checker {
    fn default() -> Self {
        Self::with(review)
    }
}

impl Checker {
    pub fn with(compute: fn(&Arc<Document>) -> Review) -> Self {
        Self {
            run: None,
            found: None,
            failed: None,
            seen: None,
            compute,
            runs: 0,
        }
    }

    /// Ce qui se montre, s'il y a quelque chose.
    pub fn found(&self) -> Option<Arc<Review>> {
        self.found.as_ref().map(|(_, review)| Arc::clone(review))
    }

    /// Vrai si ce qui se montre date d'avant le dernier changement. `now` : la version du document à cet instant.
    /// Il a pu changer depuis le début de l'image.
    pub fn is_stale(&self, now: Version) -> bool {
        self.found.as_ref().is_some_and(|(version, _)| *version != now)
    }

    /// Vrai si le calcul de ce document a échoué.
    pub fn has_failed(&self) -> bool {
        let seen = self.seen.filter(|_| self.found.is_none());
        seen.is_some_and(|seen| self.failed == Some(seen.version))
    }

    /// Vrai si l'on attend depuis assez longtemps pour le dire. Sinon, réveille la fenêtre quand il le faudra.
    pub fn is_long(&self, ctx: &Context) -> bool {
        let Some(seen) = self.seen.filter(|_| self.found.is_none() && !self.has_failed()) else {
            return false;
        };
        let left = seen.since + LONG - ctx.input(|input| input.time);
        if left > 0.0 {
            ctx.request_repaint_after_secs(left as f32);
        }
        left <= 0.0
    }

    pub fn is_settled(&self, session: &Session) -> bool {
        let version = session.version();
        session.document().devices().is_empty()
            || self.failed == Some(version)
            || self.found.as_ref().is_some_and(|(own, _)| *own == version)
    }

    /// Oublie tout, sauf le calcul en route : un seul à la fois.
    pub fn forget(&mut self) {
        (self.found, self.seen) = (None, None);
    }

    /// À chaque image : prend le résultat qui vient d'arriver, puis lance le calcul qui manque. Vrai si ce qui se montre a changé.
    pub fn turn(&mut self, ctx: &Context, work: Work, session: &Session, is_open: bool) -> bool {
        let (version, now) = (session.version(), ctx.input(|input| input.time));
        let mut changes = false;
        if let Some(run) = &self.run {
            match run.result.try_recv() {
                Ok(review) => {
                    if is_open && run.version == version {
                        self.found = Some((version, Arc::new(review)));
                        changes = true;
                    }
                    self.run = None;
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.fail(run.version);
                    changes = true;
                }
            }
        }
        if !is_open {
            return false;
        }
        let seen = match self.seen {
            Some(seen) if seen.work == work && seen.version == version => seen,
            Some(seen) if seen.work == work => {
                // Ignorer ou reprendre un point, ou l'annuler, se voit tout de suite : rien n'est à recalculer pour cela.
                let ignored = session.document().ignored();
                if let Some((_, found)) = &mut self.found
                    && let Some(sorted) = found.sorted_out(ignored)
                {
                    *found = Arc::new(sorted);
                    changes = true;
                }
                Seen {
                    version,
                    due: now + CALM,
                    ..seen
                }
            }
            _ => {
                // Un autre schéma : rien de celui d'avant ne reste, même un instant.
                let is_known = self.found.as_ref().is_some_and(|(own, _)| *own == version);
                if !is_known && self.found.take().is_some() {
                    changes = true;
                }
                Seen {
                    work,
                    version,
                    due: now,
                    since: now,
                }
            }
        };
        self.seen = Some(seen);
        if session.document().devices().is_empty() {
            return self.found.take().is_some() || changes;
        }
        if self.run.is_none() && !self.is_settled(session) {
            if now >= seen.due {
                changes |= !self.start(ctx, version, session.shared());
            } else {
                ctx.request_repaint_after_secs((seen.due - now) as f32);
            }
        }
        changes
    }

    /// Lance le calcul. Faux s'il ne part pas.
    fn start(&mut self, ctx: &Context, version: Version, document: &Arc<Document>) -> bool {
        let (sender, result) = channel();
        let (compute, document, ctx) = (self.compute, Arc::clone(document), ctx.clone());
        let work = move || {
            // Lâché en dernier : le résultat est là, ou ne viendra plus, quand la fenêtre se réveille.
            let _wake = Wake(ctx);
            let sender = sender;
            // Plus personne n'écoute si la fenêtre s'est fermée.
            let _ = sender.send(compute(&document));
        };
        self.runs += 1;
        if thread::Builder::new()
            .name("revue".to_owned())
            .spawn(work)
            .is_err()
        {
            self.fail(version);
            return false;
        }
        self.run = Some(Run { version, result });
        true
    }

    /// Ni l'ancienne liste ni « Rien trouvé » ne se montrent.
    fn fail(&mut self, version: Version) {
        (self.failed, self.found, self.run) = (Some(version), None, None);
    }
}
