//! Le calcul de l'adressage sur un autre fil : la fenêtre ne l'attend jamais.
//!
//! Un seul à la fois, et jamais si personne ne le regarde. Il se garde tant que le schéma ne change pas.

use crate::worker::Wake;
use eframe::egui::Context;
use kyf_app::addressing::Addressing;
use kyf_app::files::Work;
use kyf_app::model::Document;
use kyf_app::plan::Version;
use kyf_app::session::Session;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;

/// Un changement attend ce temps, en secondes : le suivant arrive souvent aussitôt.
const CALM: f64 = 0.25;
/// Le premier calcul se dit s'il dure plus que cela.
const LONG: f64 = 1.0;

/// Le calcul lui-même. Un essai peut en mettre un autre, plus lent.
pub type Compute = Arc<dyn Fn(&Arc<Document>) -> Addressing + Send + Sync>;

/// Un calcul en route.
struct Run {
    version: Version,
    result: Receiver<Addressing>,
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

pub struct Reader {
    run: Option<Run>,
    /// Le dernier résultat. Il peut être celui d'avant le dernier changement, jamais celui d'un autre schéma.
    found: Option<(Version, Arc<Addressing>)>,
    /// L'état du document dont le calcul a échoué : le recommencer échouerait encore.
    failed: Option<Version>,
    seen: Option<Seen>,
    pub compute: Compute,
    /// Combien sont partis.
    pub runs: usize,
}

impl Default for Reader {
    fn default() -> Self {
        Self {
            run: None,
            found: None,
            failed: None,
            seen: None,
            compute: Arc::new(Addressing::new),
            runs: 0,
        }
    }
}

impl Reader {
    /// Ce qui se montre, s'il y a quelque chose.
    pub fn found(&self) -> Option<&Arc<Addressing>> {
        self.found.as_ref().map(|(_, found)| found)
    }

    /// Le même, seulement s'il est bien celui de ce document.
    pub fn fresh(&self, now: Version) -> Option<&Arc<Addressing>> {
        self.found
            .as_ref()
            .filter(|(own, _)| *own == now)
            .map(|(_, found)| found)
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

    /// Vrai si quelqu'un le regarde.
    pub fn is_wanted(&self) -> bool {
        self.seen.is_some()
    }

    pub fn is_settled(&self, now: Version) -> bool {
        self.failed == Some(now) || self.fresh(now).is_some()
    }

    /// À chaque image : prend le résultat qui vient d'arriver, puis lance le calcul qui manque. `is_wanted` : quelqu'un le regarde.
    pub fn turn(&mut self, ctx: &Context, work: Work, session: &Session, is_wanted: bool) {
        let (version, now) = (session.version(), ctx.input(|input| input.time));
        if let Some(run) = &self.run {
            match run.result.try_recv() {
                Ok(found) => {
                    if run.version == version {
                        self.found = Some((version, Arc::new(found)));
                    }
                    self.run = None;
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => self.fail(run.version),
            }
        }
        if !is_wanted {
            // Il garde le schéma d'où il vient : dès que celui-ci change, il ne sert plus.
            self.found.take_if(|(own, _)| *own != version);
            self.seen = None;
            return;
        }
        let seen = match self.seen {
            Some(seen) if seen.work == work && seen.version == version => seen,
            Some(seen) if seen.work == work => Seen {
                version,
                due: now + CALM,
                ..seen
            },
            _ => {
                // Un autre schéma : rien de celui d'avant ne reste, même un instant.
                self.found.take_if(|(own, _)| *own != version);
                Seen {
                    work,
                    version,
                    due: now,
                    since: now,
                }
            }
        };
        self.seen = Some(seen);
        if self.run.is_none() && !self.is_settled(version) {
            if now >= seen.due {
                self.start(ctx, version, session.shared());
            } else {
                ctx.request_repaint_after_secs((seen.due - now) as f32);
            }
        }
    }

    fn start(&mut self, ctx: &Context, version: Version, document: &Arc<Document>) {
        let (sender, result) = channel();
        let (compute, document, ctx) = (Arc::clone(&self.compute), Arc::clone(document), ctx.clone());
        let work = move || {
            // Lâché en dernier : le résultat est là, ou ne viendra plus, quand la fenêtre se réveille.
            let _wake = Wake(ctx);
            let sender = sender;
            // Plus personne n'écoute si la fenêtre s'est fermée.
            let _ = sender.send(compute(&document));
        };
        self.runs += 1;
        let thread = thread::Builder::new().name("adressage".to_owned());
        if thread.spawn(work).is_err() {
            return self.fail(version);
        }
        self.run = Some(Run { version, result });
    }

    fn fail(&mut self, version: Version) {
        (self.failed, self.found, self.run) = (Some(version), None, None);
    }
}
